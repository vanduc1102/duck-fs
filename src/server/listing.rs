use super::helpers::*;
use super::*;

use ::glob::{MatchOptions, Pattern};
use regex::Regex;

/// Maximum number of search results returned when `limit` is not given.
const DEFAULT_SEARCH_LIMIT: usize = 1000;

/// Number of entries embedded in the HTML index when the client does not
/// ask for an explicit page. JSON and no-script listings stay unlimited.
const DEFAULT_INDEX_PAGE_SIZE: usize = 200;

/// Parse an optional non-negative integer query parameter.
///
/// Negative values, empty values and values that overflow `usize` are
/// rejected by `usize::from_str`.
fn query_usize(query_params: &HashMap<String, String>, name: &str) -> Result<Option<usize>> {
    match query_params.get(name) {
        None => Ok(None),
        Some(value) => value
            .parse::<usize>()
            .map(Some)
            .map_err(|_| anyhow!("invalid {name}: {value}")),
    }
}

impl Server {
    pub(super) async fn handle_ls_dir(
        &self,
        path: &Path,
        exist: bool,
        query_params: &HashMap<String, String>,
        head_only: bool,
        user: Option<String>,
        access_paths: AccessPaths,
        res: &mut Response,
    ) -> Result<()> {
        let mut paths = vec![];
        if !head_only && exist {
            paths = match self
                .list_dir(path, path, &access_paths, user.as_deref())
                .await
            {
                Ok(paths) => paths,
                Err(_) => {
                    DuckFsErrorCode::InternalError.respond(res);
                    return Ok(());
                }
            }
        };
        self.send_index(
            path,
            paths,
            exist,
            query_params,
            head_only,
            user,
            access_paths,
            None,
            res,
        )
        .await
    }

    pub(super) async fn handle_search_dir(
        &self,
        path: &Path,
        query_params: &HashMap<String, String>,
        head_only: bool,
        user: Option<String>,
        access_paths: AccessPaths,
        res: &mut Response,
    ) -> Result<()> {
        let query = query_params.get("q").cloned().unwrap_or_default();
        if query.is_empty() {
            return self
                .handle_ls_dir(path, true, query_params, head_only, user, access_paths, res)
                .await;
        }

        let mode = match query_params.get("qmode").map(|v| v.as_str()) {
            None | Some("") => SearchMode::Substr,
            Some(value) => match SearchMode::parse(value) {
                Some(mode) => mode,
                None => {
                    DuckFsErrorCode::InvalidSearch.respond_with(
                        res,
                        &format!("Invalid search mode `{value}`: expected substr, glob or regex"),
                    );
                    return Ok(());
                }
            },
        };

        // Compile the pattern once, before walking anything.
        let matcher = match SearchMatcher::new(mode, &query) {
            Ok(matcher) => matcher,
            Err(message) => {
                DuckFsErrorCode::InvalidSearch.respond_with(res, &message);
                return Ok(());
            }
        };

        let limit = match parse_search_limit(query_params) {
            Ok(limit) => limit,
            Err(message) => {
                DuckFsErrorCode::InvalidSearch.respond_with(res, &message);
                return Ok(());
            }
        };

        let mut search = SearchInfo {
            query,
            mode,
            limit,
            truncated: false,
        };
        let mut paths: Vec<PathItem> = vec![];

        if !head_only {
            let path_buf = path.to_path_buf();
            let root = path_buf.clone();
            let args = self.args();
            let hidden = Arc::new(hidden_patterns(&args.hidden));
            let prefix = self.relative_parts(path);

            // Collect one extra entry: seeing it means the walk was cut by the
            // limit instead of ending naturally.
            let mut search_paths = tokio::spawn(collect_dir_entries(
                access_paths.clone(),
                self.running.clone(),
                path_buf,
                hidden,
                args.allow_symlink,
                args.serve_path.clone(),
                args.auth.clone(),
                user.clone(),
                Some(limit.saturating_add(1)),
                move |entry| matcher.is_match(entry, &root),
            ))
            .await?;

            search.truncated = search_paths.len() > limit;
            search_paths.truncate(limit);

            for search_path in search_paths {
                if !self.running.load(atomic::Ordering::SeqCst) {
                    break;
                }
                let Ok(Some(mut item)) = self.to_pathitem(search_path.as_path(), path).await else {
                    continue;
                };
                let Some(access) = self
                    .entry_access(
                        &access_paths,
                        &search_path,
                        &item.name,
                        &prefix,
                        user.as_deref(),
                    )
                    .await
                else {
                    continue;
                };
                self.set_item_access(&mut item, access);
                paths.push(item);
            }
        }
        self.send_index(
            path,
            paths,
            true,
            query_params,
            head_only,
            user,
            access_paths,
            Some(search),
            res,
        )
        .await
    }

    pub(super) async fn handle_archive_dir(
        &self,
        path: &Path,
        format: ArchiveFormat,
        head_only: bool,
        user: Option<String>,
        access_paths: AccessPaths,
        res: &mut Response,
    ) -> Result<()> {
        let filename = try_get_file_name(path)?;
        set_content_disposition(res, false, &format!("{filename}.{}", format.extension()))?;
        res.headers_mut().insert(
            "content-type",
            HeaderValue::from_static(format.content_type()),
        );
        if head_only {
            return Ok(());
        }
        let (writer, reader) = tokio::io::duplex(BUF_SIZE);
        let path = path.to_owned();
        let args = self.args();
        let hidden = hidden_patterns(&args.hidden);
        let running = self.running.clone();
        let compress = args.compress;
        let follow_symlinks = args.allow_symlink;
        let serve_path = args.serve_path.clone();
        let auth = args.auth.clone();
        tokio::spawn(async move {
            let result = match format {
                ArchiveFormat::Zip => {
                    let mut writer = writer;
                    zip_dir(
                        &mut writer,
                        &path,
                        access_paths,
                        &hidden,
                        compress.to_compression(),
                        follow_symlinks,
                        serve_path,
                        auth,
                        user,
                        running,
                    )
                    .await
                }
                ArchiveFormat::Tar | ArchiveFormat::TarGz => {
                    tar_dir(
                        writer,
                        &path,
                        access_paths,
                        &hidden,
                        compress.to_gzip_compression(),
                        follow_symlinks,
                        serve_path,
                        auth,
                        user,
                        running,
                        format == ArchiveFormat::TarGz,
                    )
                    .await
                }
            };
            if let Err(e) = result {
                error!("Failed to archive {}, {e}", path.display());
            }
        });
        let reader_stream = ReaderStream::with_capacity(reader, BUF_SIZE);
        let stream_body = StreamBody::new(
            reader_stream
                .map_ok(Frame::data)
                .map_err(|err| anyhow!("{err}")),
        );
        let boxed_body = stream_body.boxed();
        *res.body_mut() = boxed_body;
        Ok(())
    }

    pub(super) async fn handle_render_index(
        &self,
        path: &Path,
        query_params: &HashMap<String, String>,
        headers: &HeaderMap<HeaderValue>,
        head_only: bool,
        user: Option<String>,
        access_paths: AccessPaths,
        res: &mut Response,
    ) -> Result<()> {
        let args = self.args();
        let index_path = path.join(INDEX_NAME);
        let index_readable = if fs::metadata(&index_path)
            .await
            .ok()
            .map(|v| v.is_file())
            .unwrap_or_default()
        {
            let prefix = self.relative_parts(path);
            let access = access_paths
                .entry_access(INDEX_NAME, &prefix, Some(&args.serve_path))
                .await;
            let index_rel = self.relative_parts(&index_path).join("/");
            !access.perm.indexonly()
                && !self.guard_root_contained(&index_path).await
                && args
                    .auth
                    .can_access(user.as_deref(), &index_rel, &Method::GET, &args.serve_path)
                    .await
        } else {
            false
        };
        if index_readable {
            self.handle_send_file(&index_path, headers, head_only, res)
                .await?;
        } else if args.render_try_index {
            self.handle_ls_dir(path, true, query_params, head_only, user, access_paths, res)
                .await?;
        } else {
            self.handle_not_found(query_params, head_only, res).await?;
        }
        Ok(())
    }

    pub(super) async fn handle_file_json(
        &self,
        path: &Path,
        head_only: bool,
        access_paths: &AccessPaths,
        user: Option<&str>,
        res: &mut Response,
    ) -> Result<()> {
        let args = self.args();
        let mut pathitem = match self.to_pathitem(path, &args.serve_path).await? {
            Some(v) => v,
            None => {
                status_not_found(res);
                return Ok(());
            }
        };
        let readwrite = access_paths.perm().readwrite() && self.path_readwrite(path, user).await;
        self.set_item_access(
            &mut pathitem,
            EntryAccess {
                perm: if readwrite {
                    access_paths.perm()
                } else {
                    AccessPerm::ReadOnly
                },
                restricted: false,
            },
        );
        let output = serde_json::to_string_pretty(&pathitem)?;
        res.headers_mut()
            .typed_insert(ContentType::from(mime_guess::mime::APPLICATION_JSON));
        res.headers_mut()
            .typed_insert(ContentLength(output.len() as u64));
        if head_only {
            return Ok(());
        }
        *res.body_mut() = body_full(output);
        Ok(())
    }

    pub(super) async fn handle_render_spa(
        &self,
        path: &Path,
        query_params: &HashMap<String, String>,
        headers: &HeaderMap<HeaderValue>,
        head_only: bool,
        user: Option<String>,
        res: &mut Response,
    ) -> Result<()> {
        if path.extension().is_none() {
            let args = self.args();
            let index_path = args.serve_path.join(INDEX_NAME);
            if args
                .auth
                .can_read(user.as_deref(), INDEX_NAME, &args.serve_path)
                .await
                && !self.guard_root_contained(&index_path).await
            {
                self.handle_send_file(&index_path, headers, head_only, res)
                    .await?;
                return Ok(());
            }
        }
        self.handle_not_found(query_params, head_only, res).await?;
        Ok(())
    }

    pub(super) async fn handle_not_found(
        &self,
        query_params: &HashMap<String, String>,
        head_only: bool,
        res: &mut Response,
    ) -> Result<()> {
        let args = self.args();
        if let Some(error_page) = &args.error_page {
            if !has_query_flag(query_params, "noscript") {
                self.handle_send_error_page(error_page, head_only, res)
                    .await?;
                *res.status_mut() = StatusCode::NOT_FOUND;
                return Ok(());
            }
        }
        status_not_found(res);
        Ok(())
    }

    pub(super) async fn handle_send_error_page(
        &self,
        path: &Path,
        head_only: bool,
        res: &mut Response,
    ) -> Result<()> {
        let html = fs::read_to_string(path).await?;
        let output = self.render_html(&html);
        res.headers_mut()
            .typed_insert(ContentType::from(mime_guess::mime::TEXT_HTML_UTF_8));
        res.headers_mut()
            .typed_insert(ContentLength(output.len() as u64));
        res.headers_mut()
            .typed_insert(CacheControl::new().with_no_cache());
        res.headers_mut().insert(
            "x-content-type-options",
            HeaderValue::from_static("nosniff"),
        );
        if head_only {
            return Ok(());
        }
        *res.body_mut() = body_full(output);
        Ok(())
    }

    pub(super) fn render_html(&self, html: &str) -> String {
        let args = self.args();
        html.replace(
            "__ASSETS_PREFIX__",
            &format!("{}{}", args.uri_prefix, self.assets_prefix),
        )
        .replace("__PATH_PREFIX__", &args.uri_prefix)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn send_index(
        &self,
        path: &Path,
        mut paths: Vec<PathItem>,
        exist: bool,
        query_params: &HashMap<String, String>,
        head_only: bool,
        user: Option<String>,
        access_paths: AccessPaths,
        search: Option<SearchInfo>,
        res: &mut Response,
    ) -> Result<()> {
        if let Some(search) = &search {
            // Also visible to clients of the `simple` output, which has no
            // place for structured metadata.
            res.headers_mut().insert(
                "x-duck-fs-search-mode",
                HeaderValue::from_static(search.mode.as_str()),
            );
            res.headers_mut().insert(
                "x-duck-fs-search-limit",
                HeaderValue::from_str(&search.limit.to_string())?,
            );
            res.headers_mut().insert(
                "x-duck-fs-search-truncated",
                HeaderValue::from_static(if search.truncated { "true" } else { "false" }),
            );
        }
        if let Some(sort) = query_params.get("sort") {
            if sort == "name" {
                paths.sort_by(|v1, v2| v1.sort_by_name(v2))
            } else if sort == "mtime" {
                paths.sort_by(|v1, v2| v1.sort_by_mtime(v2))
            } else if sort == "size" {
                paths.sort_by(|v1, v2| v1.sort_by_size(v2))
            }
            if query_params
                .get("order")
                .map(|v| v == "desc")
                .unwrap_or_default()
            {
                paths.reverse();
                // keep directories grouped on top, in reverse order within the group
                paths.sort_by_key(|v| !v.path_type.is_dir());
            }
        } else {
            paths.sort_by(|v1, v2| v1.sort_by_name(v2))
        }

        // Paginate after sorting so pages are stable and `?sort=`/`?order=`
        // apply to the whole listing. Without `limit` the listing stays
        // unlimited, except for the HTML index: the web UI loads further
        // pages on demand through `?json`.
        let limit = match query_usize(query_params, "limit") {
            Ok(value) => value,
            Err(_) => {
                DuckFsErrorCode::InvalidPage.respond(res);
                return Ok(());
            }
        };
        let offset = match query_usize(query_params, "offset") {
            Ok(value) => value.unwrap_or_default(),
            Err(_) => {
                DuckFsErrorCode::InvalidPage.respond(res);
                return Ok(());
            }
        };
        let is_html_ui = !has_query_flag(query_params, "json")
            && !has_query_flag(query_params, "noscript")
            && !has_query_flag(query_params, "simple");
        let limit = limit.or(if is_html_ui {
            Some(DEFAULT_INDEX_PAGE_SIZE)
        } else {
            None
        });
        let total = paths.len();
        let start = offset.min(total);
        let end = match limit {
            Some(limit) => start.saturating_add(limit).min(total),
            None => total,
        };
        let next = if limit == Some(0) || end >= total {
            None
        } else {
            Some(end)
        };
        let page = PageInfo {
            offset: start,
            limit,
            total,
            next,
        };
        paths = paths.drain(start..end).collect();

        if has_query_flag(query_params, "simple") {
            let output = paths
                .into_iter()
                .map(|v| {
                    let displayname = escape_str_pcdata(&v.name);
                    if v.is_dir() {
                        format!("{}/\n", displayname)
                    } else {
                        format!("{}\n", displayname)
                    }
                })
                .collect::<Vec<String>>()
                .join("");
            res.headers_mut()
                .typed_insert(ContentType::from(mime_guess::mime::TEXT_HTML_UTF_8));
            res.headers_mut()
                .typed_insert(ContentLength(output.len() as u64));
            *res.body_mut() = body_full(output);
            if head_only {
                return Ok(());
            }
            return Ok(());
        }
        let args = self.args();
        let href = format!("/{}", normalize_path(path.strip_prefix(&args.serve_path)?));
        let readwrite =
            access_paths.perm().readwrite() && self.path_readwrite(path, user.as_deref()).await;
        let data = IndexData {
            kind: DataKind::Index,
            href,
            uri_prefix: args.uri_prefix.clone(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            allow_upload: args.allow_upload && readwrite,
            allow_delete: args.allow_delete && readwrite,
            allow_search: args.allow_search,
            allow_archive: args.allow_archive,
            allow_trash: args.trash,
            dir_exists: exist,
            auth: args.auth.has_users(),
            user,
            search,
            paths,
            page: Some(page),
        };
        let output = if has_query_flag(query_params, "json") {
            res.headers_mut()
                .typed_insert(ContentType::from(mime_guess::mime::APPLICATION_JSON));
            serde_json::to_string_pretty(&data)?
        } else if has_query_flag(query_params, "noscript") {
            res.headers_mut()
                .typed_insert(ContentType::from(mime_guess::mime::TEXT_HTML_UTF_8));
            generate_noscript_html(&data)?
        } else {
            res.headers_mut()
                .typed_insert(ContentType::from(mime_guess::mime::TEXT_HTML_UTF_8));

            let index_data = STANDARD.encode(serde_json::to_string(&data)?);
            self.render_html(&self.html)
                .replace("__INDEX_DATA__", &index_data)
        };
        res.headers_mut()
            .typed_insert(ContentLength(output.len() as u64));
        res.headers_mut()
            .typed_insert(CacheControl::new().with_no_cache());
        res.headers_mut().insert(
            "x-content-type-options",
            HeaderValue::from_static("nosniff"),
        );
        if head_only {
            return Ok(());
        }
        *res.body_mut() = body_full(output);
        Ok(())
    }

    pub(super) async fn list_dir(
        &self,
        entry_path: &Path,
        base_path: &Path,
        access_paths: &AccessPaths,
        user: Option<&str>,
    ) -> Result<Vec<PathItem>> {
        let mut paths: Vec<PathItem> = vec![];
        let prefix = self.relative_parts(entry_path);
        if access_paths.perm().indexonly() {
            for name in access_paths.child_names() {
                let entry_path = entry_path.join(name);
                self.add_pathitem(
                    &mut paths,
                    base_path,
                    &entry_path,
                    access_paths,
                    &prefix,
                    user,
                )
                .await;
            }
        } else {
            let mut rd = fs::read_dir(entry_path).await?;
            while let Ok(Some(entry)) = rd.next_entry().await {
                let entry_path = entry.path();
                self.add_pathitem(
                    &mut paths,
                    base_path,
                    &entry_path,
                    access_paths,
                    &prefix,
                    user,
                )
                .await;
            }
        }
        Ok(paths)
    }

    pub(super) async fn add_pathitem(
        &self,
        paths: &mut Vec<PathItem>,
        base_path: &Path,
        entry_path: &Path,
        access_paths: &AccessPaths,
        prefix: &[&str],
        user: Option<&str>,
    ) {
        let base_name = get_file_name(entry_path);
        if let Ok(Some(mut item)) = self.to_pathitem(entry_path, base_path).await {
            if self.is_hidden_entry(base_name, item.is_dir()) {
                return;
            }
            let Some(access) = self
                .entry_access(access_paths, entry_path, base_name, prefix, user)
                .await
            else {
                return;
            };
            self.set_item_access(&mut item, access);
            paths.push(item);
        }
    }

    /// Resolve the displayed access of an entry from the request path, then
    /// from its canonical target when the entry is reached through a link.
    ///
    /// Returns `None` when the target is not readable, so listings and search
    /// results hide the same entries.
    pub(super) async fn entry_access(
        &self,
        access_paths: &AccessPaths,
        entry_path: &Path,
        entry_name: &str,
        prefix: &[&str],
        user: Option<&str>,
    ) -> Option<EntryAccess> {
        let args = self.args();
        let mut access = access_paths
            .entry_access(entry_name, prefix, Some(&args.serve_path))
            .await;
        if args.auth.has_rules() && self.path_resolves_elsewhere(entry_path).await {
            // The entry is reached through a link, either as the entry itself
            // or as a parent component. Check the canonical target so a
            // listing cannot expose entries the target rule denies.
            if !self.path_can_access(entry_path, &Method::GET, user).await {
                return None;
            }
            // Display permission follows both the request path and the
            // canonical target, so write controls are not advertised for
            // entries that the target rule makes read-only.
            if access.perm.readwrite() && !self.path_readwrite(entry_path, user).await {
                access.perm = AccessPerm::ReadOnly;
            }
            // Recursive delete follows the target subtree as well, so a
            // read-only rule below the target blocks it even when the request
            // path has no such rule. A symlink entry itself can still be
            // removed, since that only unlinks it.
            if access.perm.readwrite()
                && !access.restricted
                && !self.path_is_symlink(entry_path).await
                && args
                    .auth
                    .target_has_restricted_descendant(
                        user,
                        &self.relative_parts(entry_path).join("/"),
                        &args.serve_path,
                    )
                    .await
            {
                access.restricted = true;
            }
        }
        Some(access)
    }

    pub(super) async fn to_pathitem<P: AsRef<Path>>(
        &self,
        path: P,
        base_path: P,
    ) -> Result<Option<PathItem>> {
        let path = path.as_ref();
        let args = self.args();
        let (meta, meta2) = tokio::join!(fs::metadata(&path), fs::symlink_metadata(&path));
        let (meta, meta2) = (meta?, meta2?);
        let is_symlink = meta2.is_symlink();
        if !args.allow_symlink && is_symlink && !self.is_root_contained(path).await {
            return Ok(None);
        }
        let is_dir = meta.is_dir();
        let path_type = match (is_symlink, is_dir) {
            (true, true) => PathType::SymlinkDir,
            (false, true) => PathType::Dir,
            (true, false) => PathType::SymlinkFile,
            (false, false) => PathType::File,
        };
        let mtime = match meta.modified().ok().or_else(|| meta.created().ok()) {
            Some(v) => to_timestamp(&v),
            None => 0,
        };
        let size = match path_type {
            PathType::Dir | PathType::SymlinkDir => {
                let mut count = 0;
                let mut entries = tokio::fs::read_dir(&path).await?;
                while let Some(entry) = entries.next_entry().await? {
                    let entry_path = entry.path();
                    let base_name = get_file_name(&entry_path);
                    let is_dir = entry
                        .file_type()
                        .await
                        .map(|v| v.is_dir())
                        .unwrap_or_default();
                    if self.is_hidden_entry(base_name, is_dir) {
                        continue;
                    }
                    count += 1;
                    if count >= MAX_SUBPATHS_COUNT {
                        break;
                    }
                }
                count
            }
            PathType::File | PathType::SymlinkFile => meta.len(),
        };
        let etag = match path_type {
            PathType::File | PathType::SymlinkFile => etag_from_metadata(&meta),
            PathType::Dir | PathType::SymlinkDir => None,
        };
        let rel_path = path.strip_prefix(base_path)?;
        let name = normalize_path(rel_path);
        Ok(Some(PathItem {
            path_type,
            name,
            mtime,
            size,
            etag,
            allow_upload: false,
            allow_delete: false,
            readonly_descendant: false,
        }))
    }
}

/// Parse the `limit` query parameter, defaulting to [`DEFAULT_SEARCH_LIMIT`].
fn parse_search_limit(
    query_params: &HashMap<String, String>,
) -> std::result::Result<usize, String> {
    match query_params.get("limit") {
        None => Ok(DEFAULT_SEARCH_LIMIT),
        Some(value) => match value.parse::<usize>() {
            Ok(limit) if limit > 0 => Ok(limit),
            _ => Err(format!(
                "Invalid search limit `{value}`: expected a positive integer"
            )),
        },
    }
}

/// A search query compiled once and matched against every walked entry.
enum SearchMatcher {
    /// Case-insensitive substring of the file name.
    Substr { needle: String },
    /// Glob pattern over the path relative to the search root.
    Glob {
        pattern: Pattern,
        options: MatchOptions,
    },
    /// Regular expression over the path relative to the search root.
    Regex(Regex),
}

impl SearchMatcher {
    fn new(mode: SearchMode, query: &str) -> std::result::Result<Self, String> {
        match mode {
            SearchMode::Substr => Ok(Self::Substr {
                needle: query.to_lowercase(),
            }),
            SearchMode::Glob => {
                let pattern = Pattern::new(query)
                    .map_err(|err| format!("Invalid glob pattern `{query}`: {err}"))?;
                Ok(Self::Glob {
                    pattern,
                    options: MatchOptions {
                        case_sensitive: false,
                        require_literal_separator: false,
                        require_literal_leading_dot: false,
                    },
                })
            }
            SearchMode::Regex => Regex::new(query)
                .map(Self::Regex)
                .map_err(|err| format!("Invalid regex pattern `{query}`: {err}")),
        }
    }

    fn is_match(&self, entry: &DirEntry, root: &Path) -> bool {
        match self {
            Self::Substr { needle } => get_file_name(entry.path()).to_lowercase().contains(needle),
            Self::Glob { pattern, options } => {
                pattern.matches_with(&search_relative_path(root, entry.path()), *options)
            }
            Self::Regex(regex) => regex.is_match(&search_relative_path(root, entry.path())),
        }
    }
}

/// Path of a walked entry relative to the search root, with `/` separators.
fn search_relative_path(root: &Path, path: &Path) -> String {
    normalize_path(path.strip_prefix(root).unwrap_or(path))
}
