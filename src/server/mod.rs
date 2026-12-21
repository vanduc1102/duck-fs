#![allow(clippy::too_many_arguments)]

use crate::args::ReloadSource;
use crate::auth::{www_authenticate, AccessControl, AccessPaths, AccessPerm, EntryAccess};
use crate::error::DuckFsErrorCode;
use crate::http_utils::{body_full, IncomingStream, LengthLimitedStream, SizeLimitedStream};
use crate::metrics::Metrics;
use crate::noscript::{detect_noscript, generate_noscript_html};
use crate::tasks::{ConflictPolicy, TaskAction, TaskManager, TaskSnapshot, TaskSpec, TASKS_PATH};
use crate::trash::TRASH_PATH;
use crate::update::{self, UPGRADE_PATH, VERSION_PATH};
use crate::utils::{
    decode_uri, encode_uri, get_file_name, glob, join_within, parse_range, try_get_file_name,
};
use crate::Args;

use anyhow::{anyhow, Result};
use async_deflate_zip::{CompressionLevel, EntryOptions, ZipWriter};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use bytes::Bytes;
use chrono::{LocalResult, TimeZone, Utc};
use flate2::{write::GzEncoder, Compression};
use futures_util::{pin_mut, TryStreamExt};
use headers::{
    AcceptRanges, AccessControlAllowOrigin, CacheControl, ContentLength, ContentType, ETag,
    HeaderMap, HeaderMapExt, IfMatch, IfModifiedSince, IfNoneMatch, IfRange, IfUnmodifiedSince,
    LastModified, Range,
};
use http_body_util::{combinators::BoxBody, BodyExt, StreamBody};
use hyper::body::Frame;
use hyper::{
    body::Incoming,
    header::{
        HeaderValue, ACCEPT_ENCODING, AUTHORIZATION, CONNECTION, CONTENT_DISPOSITION,
        CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, RANGE,
    },
    Method, StatusCode, Uri,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::Metadata;
use std::io::SeekFrom;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf, MAIN_SEPARATOR};
use std::sync::atomic::{self, AtomicBool};
use std::sync::{Arc, RwLock};
use std::time::SystemTime;
use tar::{Builder as TarBuilder, EntryType as TarEntryType, Header as TarHeader};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWrite};
use tokio::{fs, io};

use tokio_util::io::{ReaderStream, StreamReader, SyncIoBridge};
use uuid::Uuid;
use walkdir::{DirEntry, WalkDir};
use xml::escape::escape_str_pcdata;

mod compression;
mod files;
mod helpers;
mod listing;
mod locks;
mod metrics;
mod paths;
mod tasks_api;
mod trash_api;
mod webdav;

use compression::*;
use helpers::*;
use locks::*;

pub type Request = hyper::Request<Incoming>;
pub type Response = hyper::Response<BoxBody<Bytes, anyhow::Error>>;

const INDEX_HTML: &str = include_str!("../../assets/index.html");
const INDEX_CSS: &str = include_str!("../../assets/index.css");
const INDEX_JS: &str = include_str!("../../assets/index.js");
const BOOTSTRAP_CSS: &str = include_str!("../../assets/bootstrap.min.css");
const BOOTSTRAP_JS: &str = include_str!("../../assets/bootstrap.bundle.min.js");
const FAVICON_ICO: &[u8] = include_bytes!("../../assets/favicon.ico");
const FAVICON_SVG: &[u8] = include_bytes!("../../assets/favicon.svg");
const INDEX_NAME: &str = "index.html";
const BUF_SIZE: usize = 65536;
const EDITABLE_TEXT_MAX_SIZE: u64 = 4194304; // 4M
const RESUMABLE_UPLOAD_MIN_SIZE: u64 = 20971520; // 20M
const HEALTH_CHECK_PATH: &str = "__duck-fs__/health";
const METRICS_PATH: &str = "__duck-fs__/metrics";
pub const MAX_SUBPATHS_COUNT: u64 = 1000;

pub struct Server {
    /// Effective configuration, replaced atomically on reload so every
    /// request sees a complete snapshot.
    args: RwLock<Arc<Args>>,
    #[cfg_attr(not(unix), allow(dead_code))]
    reload_source: ReloadSource,
    assets_prefix: String,
    html: Cow<'static, str>,
    single_file_req_paths: Vec<String>,
    running: Arc<AtomicBool>,
    tasks: Arc<TaskManager>,
    upgrading: Arc<AtomicBool>,
    locks: LockManager,
    metrics: Arc<Metrics>,
    /// Serializes restores so the occupancy check and the rename cannot
    /// interleave and overwrite an entry restored concurrently.
    trash_lock: tokio::sync::Mutex<()>,
}

impl Server {
    pub fn init(args: Args, reload_source: ReloadSource, running: Arc<AtomicBool>) -> Result<Self> {
        let assets_prefix = format!("__duck-fs_v{}__/", env!("CARGO_PKG_VERSION"));
        let single_file_req_paths = if args.path_is_file {
            vec![
                args.uri_prefix.to_string(),
                args.uri_prefix
                    .strip_suffix('/')
                    .unwrap_or(&args.uri_prefix)
                    .to_string(),
                encode_uri(&format!(
                    "{}{}",
                    args.uri_prefix,
                    get_file_name(&args.serve_path)
                )),
            ]
        } else {
            vec![]
        };
        let html = match args.assets.as_ref() {
            Some(path) => Cow::Owned(std::fs::read_to_string(path.join("index.html"))?),
            None => Cow::Borrowed(INDEX_HTML),
        };
        Ok(Self {
            args: RwLock::new(Arc::new(args)),
            reload_source,
            running,
            single_file_req_paths,
            assets_prefix,
            html,
            tasks: Arc::new(TaskManager::new(true)),
            upgrading: Arc::new(AtomicBool::new(false)),
            locks: LockManager::new(),
            metrics: Arc::new(Metrics::new()),
            trash_lock: tokio::sync::Mutex::new(()),
        })
    }

    /// Shared metrics handle, also used by the connection loop.
    pub fn metrics(&self) -> Arc<Metrics> {
        self.metrics.clone()
    }

    /// A consistent snapshot of the current configuration.
    pub fn args(&self) -> Arc<Args> {
        self.args
            .read()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }

    /// Re-read the configuration file and apply the reloadable settings.
    ///
    /// A parse error leaves the running configuration untouched.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn reload_config(&self) {
        match self.reload_source.reload() {
            Ok(new_args) => {
                let old_args = self.args();
                let merged = old_args.as_ref().clone().merge_reloadable(new_args);
                *self.args.write().unwrap_or_else(|err| err.into_inner()) = Arc::new(merged);
                info!("Configuration reloaded");
            }
            Err(err) => error!("Failed to reload configuration: {err:#}"),
        }
    }

    pub async fn call(
        self: Arc<Self>,
        req: Request,
        addr: Option<SocketAddr>,
    ) -> Result<Response, hyper::Error> {
        let uri = req.uri().clone();
        let method = req.method().clone();
        let args = self.args();
        let assets_prefix = &self.assets_prefix;
        let enable_cors = args.enable_cors;
        let accept_encoding = req.headers().get(ACCEPT_ENCODING).cloned();
        let request_has_range = req.headers().contains_key(RANGE);
        let mut http_log_data = args.http_logger.data(&req);
        if let Some(addr) = addr {
            http_log_data.insert("remote_addr".to_string(), addr.ip().to_string());
        }

        let mut res = match self.clone().handle(req).await {
            Ok(res) => {
                http_log_data.insert("status".to_string(), res.status().as_u16().to_string());
                if !uri.path().starts_with(assets_prefix) {
                    args.http_logger.log(&http_log_data, None);
                }
                res
            }
            Err(err) => {
                let mut res = Response::default();
                let status = StatusCode::INTERNAL_SERVER_ERROR;
                *res.status_mut() = status;
                http_log_data.insert("status".to_string(), status.as_u16().to_string());
                args.http_logger.log(&http_log_data, Some(err.to_string()));
                res
            }
        };

        if !args.no_compress {
            compress_response(accept_encoding.as_ref(), request_has_range, &mut res);
        }

        if enable_cors {
            add_cors(&mut res);
        }

        self.metrics
            .record_request(method.as_str(), res.status().as_u16());

        // Count body bytes as they are sent, including streamed file bodies.
        let metrics = self.metrics.clone();
        let (parts, body) = res.into_parts();
        let body = body
            .map_frame(move |frame| {
                if let Some(data) = frame.data_ref() {
                    metrics.add_response_bytes(data.len() as u64);
                }
                frame
            })
            .boxed();
        Ok(Response::from_parts(parts, body))
    }

    pub async fn handle(self: Arc<Self>, req: Request) -> Result<Response> {
        let mut res = Response::default();
        let args = self.args();

        let req_path = req.uri().path();
        let headers = req.headers();
        let method = req.method().clone();

        let relative_path = match self.resolve_path(req_path) {
            Some(v) => v,
            None => {
                DuckFsErrorCode::InvalidPath.respond(&mut res);
                return Ok(res);
            }
        };

        if (method == Method::GET || method == Method::HEAD)
            && self
                .handle_internal(&relative_path, method == Method::HEAD, headers, &mut res)
                .await?
        {
            return Ok(res);
        }

        if relative_path == VERSION_PATH || relative_path == UPGRADE_PATH {
            self.handle_update(req, &relative_path, &mut res).await?;
            return Ok(res);
        }

        let authorization = req.headers().get(AUTHORIZATION).cloned();
        let request_target = req.uri().to_string();
        let token = req.uri().query().and_then(|query| {
            form_urlencoded::parse(query.as_bytes())
                .find(|(key, _)| key == "token")
                .map(|(_, value)| value.into_owned())
        });

        if relative_path == TASKS_PATH
            || relative_path
                .strip_prefix(TASKS_PATH)
                .is_some_and(|rest| rest.starts_with('/'))
        {
            self.handle_tasks(
                req,
                &relative_path,
                authorization.as_ref(),
                &request_target,
                token.as_ref(),
                &mut res,
            )
            .await?;
            return Ok(res);
        }

        if relative_path == METRICS_PATH && !args.no_metrics {
            let authorization = req.headers().get(AUTHORIZATION).cloned();
            let request_target = req.uri().to_string();
            let token = req.uri().query().and_then(|query| {
                form_urlencoded::parse(query.as_bytes())
                    .find(|(key, _)| key == "token")
                    .map(|(_, value)| value.into_owned())
            });
            self.handle_metrics(
                req,
                &relative_path,
                authorization.as_ref(),
                &request_target,
                token.as_ref(),
                &mut res,
            )
            .await?;
            return Ok(res);
        }

        if relative_path == TRASH_PATH
            || relative_path
                .strip_prefix(TRASH_PATH)
                .is_some_and(|rest| rest.starts_with('/'))
        {
            self.handle_trash(
                req,
                &relative_path,
                authorization.as_ref(),
                &request_target,
                token.as_ref(),
                &mut res,
            )
            .await?;
            return Ok(res);
        }

        if crate::trash::is_internal_path(&relative_path) {
            // The reserved directory only holds server state (trash, ...).
            // It is never listed, searched, downloaded or written through the
            // normal file handlers.
            status_not_found(&mut res);
            return Ok(res);
        }

        let user_agent = headers
            .get("user-agent")
            .and_then(|v| v.to_str().ok())
            .map(|v| v.to_lowercase())
            .unwrap_or_default();

        let is_microsoft_webdav = user_agent.starts_with("microsoft-webdav-miniredir/");

        if is_microsoft_webdav {
            // microsoft webdav requires this.
            res.headers_mut()
                .insert(CONNECTION, HeaderValue::from_static("close"));
        }

        let authorization = authorization.as_ref();

        let query = req.uri().query().unwrap_or_default();
        let mut query_params: HashMap<String, String> = form_urlencoded::parse(query.as_bytes())
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();

        let (user, access_paths, via_token, stale) = args
            .auth
            .guard(
                &relative_path,
                &method,
                &request_target,
                authorization,
                query_params.get("token"),
                is_microsoft_webdav,
                &args.serve_path,
            )
            .await;

        let (user, access_paths) = match (user, access_paths) {
            (None, None) => {
                self.auth_reject(&mut res, stale)?;
                return Ok(res);
            }
            (Some(_), None) => {
                DuckFsErrorCode::Forbidden.respond(&mut res);
                return Ok(res);
            }
            (x, Some(y)) => (x, y),
        };

        if detect_noscript(&user_agent) {
            query_params.insert("noscript".to_string(), String::new());
        }

        if method.as_str() == "CHECKAUTH" {
            match user.clone() {
                Some(user) => {
                    *res.body_mut() = body_full(user);
                }
                None => {
                    if has_query_flag(&query_params, "login") || !access_paths.perm().readwrite() {
                        self.auth_reject(&mut res, false)?
                    } else {
                        *res.body_mut() = body_full("");
                    }
                }
            }
            return Ok(res);
        } else if method.as_str() == "LOGOUT" {
            self.auth_reject(&mut res, false)?;
            return Ok(res);
        }

        let head_only = method == Method::HEAD || method == Method::OPTIONS;
        let archive_format = ArchiveFormat::from_query(&query_params);

        if has_query_flag(&query_params, "tokengen") {
            // A share token must not be able to mint another token, otherwise a
            // short-lived link could be renewed forever regardless of expiry.
            if via_token {
                self.auth_reject(&mut res, false)?;
                return Ok(res);
            }
            self.handle_tokengen(&relative_path, user, head_only, &mut res)
                .await?;
            return Ok(res);
        }

        if args.path_is_file {
            if self
                .single_file_req_paths
                .iter()
                .any(|v| v.as_str() == req_path)
            {
                self.handle_send_file(&args.serve_path, headers, head_only, &mut res)
                    .await?;
            } else {
                self.handle_not_found(&query_params, head_only, &mut res)
                    .await?;
            }
            return Ok(res);
        }
        let path = match self.join_path(&relative_path) {
            Some(v) => v,
            None => {
                DuckFsErrorCode::Forbidden.respond(&mut res);
                return Ok(res);
            }
        };

        let path = path.as_path();

        let meta = fs::metadata(path).await.ok();
        let (is_miss, is_dir, is_file, size) = match &meta {
            Some(meta) => (false, meta.is_dir(), meta.is_file(), meta.len()),
            None => (true, false, false, 0),
        };

        let allow_upload = args.allow_upload;
        let allow_delete = args.allow_delete;
        let allow_search = args.allow_search;
        let allow_archive = args.allow_archive;
        let render_index = args.render_index;
        let render_spa = args.render_spa;
        let render_try_index = args.render_try_index;

        if self.guard_root_contained(path).await {
            self.handle_not_found(&query_params, head_only, &mut res)
                .await?;
            return Ok(res);
        }

        // A locked resource rejects writes that do not submit its lock token in
        // an `If` header. COPY checks its destination in `extract_dest`, while
        // LOCK and UNLOCK manage the lock table themselves.
        let lock_recursive = match method.as_str() {
            "PUT" | "PATCH" | "MKCOL" | "PROPPATCH" => Some(false),
            "DELETE" | "MOVE" => Some(true),
            _ => None,
        };
        if let Some(recursive) = lock_recursive {
            let if_header = headers
                .get("if")
                .and_then(|v| v.to_str().ok())
                .and_then(IfHeader::parse);
            if let Some(conflict) = self
                .locks
                .conflicts(&relative_path, if_header.as_ref(), recursive)
                .into_iter()
                .next()
            {
                respond_locked(&mut res, &conflict.root);
                return Ok(res);
            }
        }

        match method {
            Method::GET | Method::HEAD => {
                if is_dir {
                    if render_try_index {
                        if let Some(format) = archive_format.filter(|_| allow_archive) {
                            self.handle_archive_dir(
                                path,
                                format,
                                head_only,
                                user.clone(),
                                access_paths,
                                &mut res,
                            )
                            .await?;
                        } else if allow_search && query_params.contains_key("q") {
                            self.handle_search_dir(
                                path,
                                &query_params,
                                head_only,
                                user,
                                access_paths,
                                &mut res,
                            )
                            .await?;
                        } else {
                            self.handle_render_index(
                                path,
                                &query_params,
                                headers,
                                head_only,
                                user,
                                access_paths,
                                &mut res,
                            )
                            .await?;
                        }
                    } else if render_index || render_spa {
                        self.handle_render_index(
                            path,
                            &query_params,
                            headers,
                            head_only,
                            user,
                            access_paths,
                            &mut res,
                        )
                        .await?;
                    } else if let Some(format) = archive_format {
                        if !allow_archive {
                            DuckFsErrorCode::ArchiveDisabled.respond(&mut res);
                            return Ok(res);
                        }
                        self.handle_archive_dir(
                            path,
                            format,
                            head_only,
                            user.clone(),
                            access_paths,
                            &mut res,
                        )
                        .await?;
                    } else if allow_search && query_params.contains_key("q") {
                        self.handle_search_dir(
                            path,
                            &query_params,
                            head_only,
                            user,
                            access_paths,
                            &mut res,
                        )
                        .await?;
                    } else {
                        self.handle_ls_dir(
                            path,
                            true,
                            &query_params,
                            head_only,
                            user,
                            access_paths,
                            &mut res,
                        )
                        .await?;
                    }
                } else if is_file {
                    if has_query_flag(&query_params, "json") {
                        self.handle_file_json(
                            path,
                            head_only,
                            &access_paths,
                            user.as_deref(),
                            &mut res,
                        )
                        .await?;
                    } else if has_query_flag(&query_params, "edit") {
                        self.handle_edit_file(
                            path,
                            DataKind::Edit,
                            head_only,
                            user,
                            &access_paths,
                            &mut res,
                        )
                        .await?;
                    } else if has_query_flag(&query_params, "view") {
                        self.handle_edit_file(
                            path,
                            DataKind::View,
                            head_only,
                            user,
                            &access_paths,
                            &mut res,
                        )
                        .await?;
                    } else if has_query_flag(&query_params, "hash") {
                        if args.allow_hash {
                            self.handle_hash_file(path, head_only, &mut res).await?;
                        } else {
                            DuckFsErrorCode::HashDisabled.respond(&mut res);
                        }
                    } else {
                        self.handle_send_file(path, headers, head_only, &mut res)
                            .await?;
                    }
                } else if render_spa {
                    self.handle_render_spa(path, &query_params, headers, head_only, user, &mut res)
                        .await?;
                } else if allow_upload && req_path.ends_with('/') {
                    self.handle_ls_dir(
                        path,
                        false,
                        &query_params,
                        head_only,
                        user,
                        access_paths,
                        &mut res,
                    )
                    .await?;
                } else {
                    self.handle_not_found(&query_params, head_only, &mut res)
                        .await?;
                }
            }
            Method::OPTIONS => {
                set_webdav_headers(&mut res);
            }
            Method::PUT => {
                if is_dir {
                    DuckFsErrorCode::IsADirectory.respond(&mut res);
                } else if !allow_upload {
                    DuckFsErrorCode::UploadDisabled.respond(&mut res);
                } else if !allow_delete && size > 0 {
                    DuckFsErrorCode::DeleteDisabled.respond(&mut res);
                } else if check_preconditions_for_meta(headers, meta.as_ref(), &mut res) {
                    self.handle_upload(path, None, size, req, &mut res).await?;
                }
            }
            Method::PATCH => {
                if is_miss {
                    status_not_found(&mut res);
                } else if !allow_upload {
                    DuckFsErrorCode::UploadDisabled.respond(&mut res);
                } else {
                    let offset = match parse_upload_offset(headers, size) {
                        Ok(v) => v,
                        Err(err) => {
                            DuckFsErrorCode::InvalidUploadOffset
                                .respond_with(&mut res, &err.to_string());
                            return Ok(res);
                        }
                    };
                    match offset {
                        Some(offset) => {
                            if offset < size && !allow_delete {
                                DuckFsErrorCode::DeleteDisabled.respond(&mut res);
                                return Ok(res);
                            }
                            if !check_preconditions_for_meta(headers, meta.as_ref(), &mut res) {
                                return Ok(res);
                            }
                            self.handle_upload(path, Some(offset), size, req, &mut res)
                                .await?;
                        }
                        None => {
                            DuckFsErrorCode::MissingUploadOffset.respond(&mut res);
                        }
                    }
                }
            }
            Method::DELETE => {
                if !allow_delete {
                    DuckFsErrorCode::DeleteDisabled.respond(&mut res);
                } else if !is_miss {
                    if is_dir && Self::has_restricted_descendant(&access_paths) {
                        DuckFsErrorCode::ReadonlyDescendant.respond(&mut res);
                    } else if check_preconditions_for_meta(headers, meta.as_ref(), &mut res) {
                        self.handle_delete(path, is_dir, user.as_deref(), &mut res)
                            .await?;
                        if res.status().is_success() {
                            self.locks.remove_subtree(&relative_path);
                        }
                    }
                } else {
                    status_not_found(&mut res);
                }
            }
            Method::POST if query_params.contains_key("cleanup") => {
                if !allow_delete {
                    DuckFsErrorCode::DeleteDisabled.respond(&mut res);
                } else if !is_dir {
                    status_not_found(&mut res);
                } else if let Some(kinds) = query_params
                    .get("cleanup")
                    .and_then(|v| parse_cleanup_kinds(v))
                {
                    let result = self.handle_cleanup(path, &kinds, user.as_deref()).await?;
                    respond_json(&mut res, StatusCode::OK, &result, false)?;
                } else {
                    DuckFsErrorCode::InvalidCleanup.respond(&mut res);
                }
            }
            method => match method.as_str() {
                "PROPFIND" => {
                    if is_dir {
                        let access_paths =
                            if access_paths.perm().indexonly() && authorization.is_none() {
                                // see https://github.com/vanduc1102/duck-fs/issues/229
                                AccessPaths::new(AccessPerm::ReadOnly)
                            } else {
                                access_paths
                            };
                        if !check_preconditions_for_meta(headers, meta.as_ref(), &mut res) {
                            return Ok(res);
                        }
                        self.handle_propfind_dir(
                            path,
                            headers,
                            user.clone(),
                            access_paths,
                            &mut res,
                        )
                        .await?;
                    } else if is_file {
                        if !check_preconditions_for_meta(headers, meta.as_ref(), &mut res) {
                            return Ok(res);
                        }
                        self.handle_propfind_file(path, &mut res).await?;
                    } else {
                        status_not_found(&mut res);
                    }
                }
                "PROPPATCH" => {
                    if is_file {
                        if check_preconditions_for_meta(headers, meta.as_ref(), &mut res) {
                            self.handle_proppatch(req_path, &mut res).await?;
                        }
                    } else {
                        status_not_found(&mut res);
                    }
                }
                "MKCOL" => {
                    if !allow_upload {
                        DuckFsErrorCode::UploadDisabled.respond(&mut res);
                    } else if !is_miss {
                        DuckFsErrorCode::AlreadyExists.respond(&mut res);
                    } else if check_preconditions_for_meta(headers, meta.as_ref(), &mut res) {
                        self.handle_mkcol(path, &mut res).await?;
                    }
                }
                "COPY" => {
                    if !allow_upload {
                        DuckFsErrorCode::UploadDisabled.respond(&mut res);
                    } else if is_miss {
                        status_not_found(&mut res);
                    } else if check_preconditions_for_meta(headers, meta.as_ref(), &mut res) {
                        self.handle_copy(path, user.as_deref(), &req, &mut res)
                            .await?
                    }
                }
                "MOVE" => {
                    if !allow_upload {
                        DuckFsErrorCode::UploadDisabled.respond(&mut res);
                    } else if !allow_delete {
                        DuckFsErrorCode::DeleteDisabled.respond(&mut res);
                    } else if is_miss {
                        status_not_found(&mut res);
                    } else if is_dir && Self::has_restricted_descendant(&access_paths) {
                        DuckFsErrorCode::ReadonlyDescendant.respond(&mut res);
                    } else if check_preconditions_for_meta(headers, meta.as_ref(), &mut res) {
                        self.handle_move(path, &req, &mut res).await?;
                        if res.status().is_success() {
                            if let Some(dest) = self
                                .extract_destination_header(req.headers())
                                .and_then(|dest| self.resolve_path(&dest))
                            {
                                self.locks.move_subtree(&relative_path, &dest);
                            }
                        }
                    }
                }
                "LOCK" => {
                    self.handle_lock(&relative_path, path, req, &mut res)
                        .await?;
                }
                "UNLOCK" => {
                    self.handle_unlock(&relative_path, headers, &mut res);
                }
                _ => {
                    DuckFsErrorCode::MethodNotAllowed.respond(&mut res);
                }
            },
        }
        Ok(res)
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub enum DataKind {
    Index,
    Edit,
    View,
}

#[derive(Debug, Serialize)]
pub struct IndexData {
    pub href: String,
    pub kind: DataKind,
    pub uri_prefix: String,
    pub version: String,
    pub allow_upload: bool,
    pub allow_delete: bool,
    pub allow_search: bool,
    pub allow_archive: bool,
    pub allow_trash: bool,
    pub dir_exists: bool,
    pub auth: bool,
    pub user: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search: Option<SearchInfo>,
    pub paths: Vec<PathItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<PageInfo>,
}

/// Position of the returned `paths` inside the full, sorted listing.
#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
pub struct PageInfo {
    /// Index of the first returned entry in the full listing.
    pub offset: usize,
    /// Requested page size, `None` when the listing is not paginated.
    pub limit: Option<usize>,
    /// Number of entries in the full listing.
    pub total: usize,
    /// Offset of the next page, `None` when this is the last page.
    pub next: Option<usize>,
}

/// How a search query is matched against entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchMode {
    /// Case-insensitive substring of the file name (the default).
    Substr,
    /// Glob pattern matched against the path relative to the search root.
    Glob,
    /// Regular expression matched against the path relative to the search
    /// root.
    Regex,
}

impl SearchMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Substr => "substr",
            Self::Glob => "glob",
            Self::Regex => "regex",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "substr" => Some(Self::Substr),
            "glob" => Some(Self::Glob),
            "regex" => Some(Self::Regex),
            _ => None,
        }
    }
}

/// Summary of the search that produced an index page.
#[derive(Debug, Clone, Serialize)]
pub struct SearchInfo {
    pub query: String,
    pub mode: SearchMode,
    pub limit: usize,
    /// Whether the walk stopped at `limit`, so `paths` may be incomplete.
    pub truncated: bool,
}

#[derive(Debug, Serialize, Eq, PartialEq, Ord, PartialOrd)]
pub struct PathItem {
    pub path_type: PathType,
    pub name: String,
    pub mtime: u64,
    pub size: u64,
    pub etag: Option<String>,
    pub allow_upload: bool,
    pub allow_delete: bool,
    pub readonly_descendant: bool,
}

impl PathItem {
    pub fn is_dir(&self) -> bool {
        self.path_type == PathType::Dir || self.path_type == PathType::SymlinkDir
    }

    pub fn to_dav_xml(&self, prefix: &str) -> String {
        let mtime = match Utc.timestamp_millis_opt(self.mtime as i64) {
            LocalResult::Single(v) => format!("{}", v.format("%a, %d %b %Y %H:%M:%S GMT")),
            _ => String::new(),
        };
        let mut href = encode_uri(&format!("{}{}", prefix, self.name));
        if self.is_dir() && !href.ends_with('/') {
            href.push('/');
        }
        let displayname = escape_str_pcdata(self.base_name());
        let etag = self
            .etag
            .as_deref()
            .map(|etag| format!("<D:getetag>{}</D:getetag>\n", escape_str_pcdata(etag)))
            .unwrap_or_default();
        match self.path_type {
            PathType::Dir | PathType::SymlinkDir => format!(
                r#"<D:response>
<D:href>{href}</D:href>
<D:propstat>
<D:prop>
<D:displayname>{displayname}</D:displayname>
<D:getlastmodified>{mtime}</D:getlastmodified>
<D:resourcetype><D:collection/></D:resourcetype>
</D:prop>
<D:status>HTTP/1.1 200 OK</D:status>
</D:propstat>
</D:response>"#
            ),
            PathType::File | PathType::SymlinkFile => format!(
                r#"<D:response>
<D:href>{href}</D:href>
<D:propstat>
<D:prop>
<D:displayname>{displayname}</D:displayname>
{etag}<D:getcontentlength>{}</D:getcontentlength>
<D:getlastmodified>{mtime}</D:getlastmodified>
<D:resourcetype></D:resourcetype>
</D:prop>
<D:status>HTTP/1.1 200 OK</D:status>
</D:propstat>
</D:response>"#,
                self.size
            ),
        }
    }

    pub fn base_name(&self) -> &str {
        self.name.split('/').next_back().unwrap_or_default()
    }

    pub fn sort_by_name(&self, other: &Self) -> Ordering {
        match self.path_type.cmp(&other.path_type) {
            Ordering::Equal => {
                alphanumeric_sort::compare_str(self.name.to_lowercase(), other.name.to_lowercase())
                    // Keep a total order so paginated results are stable when names
                    // only differ by case or by characters the natural sort ignores.
                    .then_with(|| self.name.cmp(&other.name))
            }
            v => v,
        }
    }

    pub fn sort_by_mtime(&self, other: &Self) -> Ordering {
        match self.path_type.cmp(&other.path_type) {
            Ordering::Equal => self
                .mtime
                .cmp(&other.mtime)
                .then_with(|| self.sort_by_name(other)),
            v => v,
        }
    }

    pub fn sort_by_size(&self, other: &Self) -> Ordering {
        match self.path_type.cmp(&other.path_type) {
            Ordering::Equal => self
                .size
                .cmp(&other.size)
                .then_with(|| self.sort_by_name(other)),
            v => v,
        }
    }
}

#[derive(Debug, Serialize, Clone, Copy, Eq, PartialEq)]
pub enum PathType {
    Dir,
    SymlinkDir,
    File,
    SymlinkFile,
}

impl PathType {
    pub fn is_dir(&self) -> bool {
        matches!(self, Self::Dir | Self::SymlinkDir)
    }
}

impl Ord for PathType {
    fn cmp(&self, other: &Self) -> Ordering {
        let to_value = |t: &Self| -> u8 {
            if matches!(t, Self::Dir | Self::SymlinkDir) {
                0
            } else {
                1
            }
        };
        to_value(self).cmp(&to_value(other))
    }
}
impl PartialOrd for PathType {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
