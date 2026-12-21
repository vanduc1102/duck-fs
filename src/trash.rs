//! Opt-in trash for deleted entries.
//!
//! With `--trash`, a `DELETE` moves the entry to
//! `<root>/__duck-fs__/.trash/<id>/payload` and writes a `manifest.json`
//! next to it instead of removing it. The trash API (`__duck-fs__/trash`)
//! lists, restores and purges entries. The internal directory is reserved:
//! it is hidden from listings and never served by the normal file handlers.

use crate::tasks::is_cross_device;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::fs;
use uuid::Uuid;

/// HTTP API path for the trash, relative to the served root.
pub const TRASH_PATH: &str = "__duck-fs__/trash";

/// Reserved directory holding internal state. It is never exposed through
/// the normal file handlers and is hidden from listings and search.
pub const INTERNAL_DIR_NAME: &str = "__duck-fs__";

const MANIFEST_NAME: &str = "manifest.json";
const PAYLOAD_NAME: &str = "payload";

/// What a trashed entry was when it was deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrashKind {
    File,
    Dir,
    Symlink,
}

/// Metadata stored next to a trashed payload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrashManifest {
    /// Original path relative to the served root, without a leading `/`.
    pub original_path: String,
    /// Owner of the entry: the authenticated user, or `None` for anonymous.
    #[serde(default)]
    pub user: Option<String>,
    /// Deletion time in milliseconds since the Unix epoch.
    pub deleted_at: u64,
    pub kind: TrashKind,
}

/// A trashed entry as reported by the trash API.
#[derive(Debug, Clone, Serialize)]
pub struct TrashEntry {
    pub id: String,
    /// Original path with a leading `/`.
    pub path: String,
    pub user: Option<String>,
    pub deleted_at: u64,
    pub kind: TrashKind,
    /// Whether the requesting user may restore it right now.
    pub can_restore: bool,
}

/// A stored entry read from disk, before permission checks.
#[derive(Debug, Clone)]
pub struct StoredEntry {
    pub id: String,
    pub manifest: TrashManifest,
}

impl TrashManifest {
    pub fn entry(&self, id: String, can_restore: bool) -> TrashEntry {
        TrashEntry {
            id,
            path: format!("/{}", self.original_path),
            user: self.user.clone(),
            deleted_at: self.deleted_at,
            kind: self.kind,
            can_restore,
        }
    }
}

/// Whether a request path belongs to the reserved internal directory.
pub fn is_internal_path(relative_path: &str) -> bool {
    match relative_path.strip_prefix(INTERNAL_DIR_NAME) {
        Some(rest) => rest.is_empty() || rest.starts_with('/'),
        None => false,
    }
}

/// Root of the trash storage for a served directory.
pub fn trash_root(serve_root: &Path) -> PathBuf {
    serve_root.join(INTERNAL_DIR_NAME).join(".trash")
}

fn entry_dir(serve_root: &Path, id: &str) -> PathBuf {
    trash_root(serve_root).join(id)
}

pub fn payload_path(serve_root: &Path, id: &str) -> PathBuf {
    entry_dir(serve_root, id).join(PAYLOAD_NAME)
}

fn manifest_path(serve_root: &Path, id: &str) -> PathBuf {
    entry_dir(serve_root, id).join(MANIFEST_NAME)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or_default()
}

/// Validate an entry id from a request path.
pub fn parse_id(value: &str) -> Option<String> {
    Uuid::parse_str(value).ok().map(|id| id.to_string())
}

fn kind_of(meta: &std::fs::Metadata) -> TrashKind {
    if meta.file_type().is_symlink() {
        TrashKind::Symlink
    } else if meta.is_dir() {
        TrashKind::Dir
    } else {
        TrashKind::File
    }
}

/// Create the trash directory, refusing to follow a link out of the root.
async fn ensure_trash_root(serve_root: &Path) -> Result<PathBuf> {
    let internal = serve_root.join(INTERNAL_DIR_NAME);
    match fs::symlink_metadata(&internal).await {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => {
            bail!("reserved path `{}` is not a directory", internal.display());
        }
        Ok(_) => {}
        Err(_) => fs::create_dir_all(&internal).await?,
    }
    let root = trash_root(serve_root);
    fs::create_dir_all(&root).await?;
    let canonical = fs::canonicalize(&root).await?;
    if !canonical.starts_with(serve_root) {
        bail!("trash directory escapes the served root");
    }
    Ok(root)
}

async fn read_manifest(serve_root: &Path, id: &str) -> Option<TrashManifest> {
    let data = fs::read(manifest_path(serve_root, id)).await.ok()?;
    serde_json::from_slice(&data).ok()
}

async fn write_manifest(serve_root: &Path, id: &str, manifest: &TrashManifest) -> Result<()> {
    let data = serde_json::to_vec_pretty(manifest)?;
    fs::write(manifest_path(serve_root, id), data).await?;
    Ok(())
}

/// Move `src` to `dst`, falling back to copy + remove across devices.
async fn move_entry(src: &Path, dst: &Path) -> Result<()> {
    match fs::rename(src, dst).await {
        Ok(()) => Ok(()),
        Err(err) if is_cross_device(&err) => {
            let src = src.to_path_buf();
            let dst = dst.to_path_buf();
            tokio::task::spawn_blocking(move || -> Result<()> {
                if let Err(err) = copy_entry_blocking(&src, &dst) {
                    let _ = remove_entry_blocking(&dst);
                    return Err(err);
                }
                remove_entry_blocking(&src)
            })
            .await
            .context("trash move task failed")??;
            Ok(())
        }
        Err(err) => Err(err.into()),
    }
}

fn copy_entry_blocking(src: &Path, dst: &Path) -> Result<()> {
    let meta = std::fs::symlink_metadata(src)?;
    let file_type = meta.file_type();
    if file_type.is_symlink() {
        let target = std::fs::read_link(src)?;
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, dst)?;
        #[cfg(windows)]
        {
            if target.is_dir() {
                std::os::windows::fs::symlink_dir(target, dst)?;
            } else {
                std::os::windows::fs::symlink_file(target, dst)?;
            }
        }
        #[cfg(not(any(unix, windows)))]
        bail!("cannot copy a symbolic link on this platform");
    } else if file_type.is_dir() {
        std::fs::create_dir_all(dst)?;
        for entry in std::fs::read_dir(src)? {
            let entry = entry?;
            copy_entry_blocking(&entry.path(), &dst.join(entry.file_name()))?;
        }
    } else {
        std::fs::copy(src, dst)?;
    }
    Ok(())
}

fn remove_entry_blocking(path: &Path) -> Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        std::fs::remove_dir_all(path)?;
    } else {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

/// Move a deleted entry into the trash and record its manifest.
///
/// `original_path` is root-relative without a leading `/`. Returns the entry
/// id.
pub async fn move_to_trash(
    serve_root: &Path,
    path: &Path,
    original_path: &str,
    user: Option<&str>,
) -> Result<String> {
    if original_path.is_empty() || is_internal_path(original_path) {
        bail!("cannot trash the served root or internal state");
    }
    let meta = fs::symlink_metadata(path).await?;
    ensure_trash_root(serve_root).await?;
    let id = Uuid::new_v4().to_string();
    let dir = entry_dir(serve_root, &id);
    fs::create_dir_all(&dir).await?;
    let payload = dir.join(PAYLOAD_NAME);
    if let Err(err) = move_entry(path, &payload).await {
        let _ = fs::remove_dir_all(&dir).await;
        return Err(err);
    }
    let manifest = TrashManifest {
        original_path: original_path.to_string(),
        user: user.map(str::to_string),
        deleted_at: now_ms(),
        kind: kind_of(&meta),
    };
    if let Err(err) = write_manifest(serve_root, &id, &manifest).await {
        // Do not lose the entry just because its manifest could not be
        // written: put the payload back where it came from.
        let _ = move_entry(&payload, path).await;
        let _ = fs::remove_dir_all(&dir).await;
        return Err(err);
    }
    Ok(id)
}

/// List stored entries owned by `user`, newest first.
pub async fn list(serve_root: &Path, user: Option<&str>) -> Vec<StoredEntry> {
    let mut entries = vec![];
    let mut rd = match fs::read_dir(trash_root(serve_root)).await {
        Ok(rd) => rd,
        Err(_) => return entries,
    };
    while let Ok(Some(entry)) = rd.next_entry().await {
        let id = entry.file_name().to_string_lossy().to_string();
        if Uuid::parse_str(&id).is_err() {
            continue;
        }
        let Some(manifest) = read_manifest(serve_root, &id).await else {
            continue;
        };
        if manifest.original_path.is_empty()
            || is_internal_path(&manifest.original_path)
            || fs::symlink_metadata(payload_path(serve_root, &id))
                .await
                .is_err()
        {
            continue;
        }
        if manifest.user.as_deref() == user {
            entries.push(StoredEntry { id, manifest });
        }
    }
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.manifest.deleted_at));
    entries
}

/// Read one entry, returning it only when it belongs to `user`.
pub async fn get(serve_root: &Path, id: &str, user: Option<&str>) -> Option<StoredEntry> {
    let manifest = read_manifest(serve_root, id).await?;
    if manifest.user.as_deref() != user {
        return None;
    }
    if fs::symlink_metadata(payload_path(serve_root, id))
        .await
        .is_err()
    {
        return None;
    }
    Some(StoredEntry {
        id: id.to_string(),
        manifest,
    })
}

/// Outcome of a restore request.
pub enum RestoreOutcome {
    Restored,
    /// The original path is already occupied; nothing is overwritten.
    Occupied,
}

/// Restore an entry to its original path without ever overwriting.
///
/// Authorization is checked by the caller before this runs.
pub async fn restore(serve_root: &Path, entry: &StoredEntry) -> Result<RestoreOutcome> {
    let id = &entry.id;
    let dst = crate::utils::join_within(serve_root, &entry.manifest.original_path)
        .ok_or_else(|| anyhow::anyhow!("invalid original path"))?;
    if fs::symlink_metadata(&dst).await.is_ok() {
        return Ok(RestoreOutcome::Occupied);
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).await?;
    }
    move_entry(&payload_path(serve_root, id), &dst).await?;
    let _ = fs::remove_file(manifest_path(serve_root, id)).await;
    let _ = fs::remove_dir(entry_dir(serve_root, id)).await;
    Ok(RestoreOutcome::Restored)
}

/// Permanently remove one entry.
pub async fn purge(serve_root: &Path, id: &str) -> Result<()> {
    let dir = entry_dir(serve_root, id);
    let meta = fs::symlink_metadata(&dir).await?;
    if !meta.is_dir() {
        bail!("not a trash entry");
    }
    fs::remove_dir_all(&dir).await?;
    Ok(())
}

/// Permanently remove every entry owned by `user`. Returns the count.
pub async fn empty(serve_root: &Path, user: Option<&str>) -> usize {
    let entries = list(serve_root, user).await;
    let mut removed = 0;
    for entry in entries {
        if purge(serve_root, &entry.id).await.is_ok() {
            removed += 1;
        }
    }
    removed
}
