use super::*;

const BUF_SIZE: usize = 65536;

pub(super) async fn run_internal(task: &Task, src: &Path, dst: &Path, is_dir: bool) -> Result<()> {
    if !is_dir {
        let size = tokio::fs::metadata(src)
            .await
            .map(|meta| meta.len())
            .unwrap_or_default();
        task.set_totals(size, 1);
        copy_entry(task, src, dst).await?;
        return Ok(());
    }
    let (bytes, files) = compute_totals(src).await.unwrap_or_default();
    task.set_totals(bytes, files);
    copy_dir(task, src, dst).await
}

pub(super) async fn compute_totals(src: &Path) -> Result<(u64, u64)> {
    let src = src.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let mut bytes = 0u64;
        let mut files = 0u64;
        for entry in WalkDir::new(&src).follow_links(false).into_iter().flatten() {
            let file_type = entry.file_type();
            if file_type.is_dir() {
                continue;
            }
            files += 1;
            if file_type.is_file() {
                if let Ok(meta) = entry.metadata() {
                    bytes = bytes.saturating_add(meta.len());
                }
            }
        }
        (bytes, files)
    })
    .await
    .context("failed to inspect source")
}

fn time_ms(time: std::io::Result<SystemTime>) -> Option<u64> {
    time.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
}

#[cfg(unix)]
fn platform_meta(meta: &Metadata) -> (Option<u32>, Option<u64>, Option<u32>, Option<u32>) {
    use std::os::unix::fs::MetadataExt;
    (
        Some(meta.mode() & 0o7777),
        Some(meta.nlink()),
        Some(meta.uid()),
        Some(meta.gid()),
    )
}

#[cfg(not(unix))]
fn platform_meta(_meta: &Metadata) -> (Option<u32>, Option<u64>, Option<u32>, Option<u32>) {
    (None, None, None, None)
}

fn relative_slash(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .filter_map(|component| match component {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Compute `ItemInfo` for `root`: instant metadata for the entry itself,
/// plus a recursive scan for folders. Symlinks are counted but never
/// followed; entries the task owner may not read, and entries that cannot
/// be inspected, are reported through the task's skipped count.
pub(super) async fn scan_info(task: &Task, root: &Path, root_meta: &Metadata) -> Result<ItemInfo> {
    let kind = if root_meta.is_dir() {
        "dir"
    } else if root_meta.is_symlink() {
        "symlink"
    } else {
        "file"
    };
    let (mode_octal, link_count, uid, gid) = platform_meta(root_meta);
    let symlink_target = if root_meta.is_symlink() {
        tokio::fs::read_link(root)
            .await
            .ok()
            .map(|target| target.to_string_lossy().into_owned())
    } else {
        None
    };
    let mime = if kind == "file" {
        Some(
            mime_guess::from_path(root)
                .first_or_octet_stream()
                .to_string(),
        )
    } else {
        None
    };
    let mut info = ItemInfo {
        kind,
        size_bytes: if root_meta.is_dir() {
            0
        } else {
            root_meta.len()
        },
        total_size_bytes: 0,
        file_count: 0,
        dir_count: 0,
        symlink_count: 0,
        total_count: 0,
        direct_children: 0,
        max_depth: 0,
        largest_file: None,
        modified_ms: time_ms(root_meta.modified()),
        created_ms: time_ms(root_meta.created()),
        newest_mtime_ms: None,
        oldest_mtime_ms: None,
        mime,
        symlink_target,
        mode_octal,
        readonly: root_meta.permissions().readonly(),
        link_count,
        uid,
        gid,
    };

    if !root_meta.is_dir() {
        info.total_count = 1;
        if kind == "file" {
            info.file_count = 1;
            info.total_size_bytes = root_meta.len();
            info.largest_file = Some(LargestFile {
                path: root
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                size_bytes: root_meta.len(),
            });
            task.add_bytes(root_meta.len());
        } else {
            info.symlink_count = 1;
        }
        task.add_files(1);
        return Ok(info);
    }

    let mut stack: Vec<(PathBuf, u64)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, dir_depth)) = stack.pop() {
        let mut entries = match tokio::fs::read_dir(&dir).await {
            Ok(entries) => entries,
            Err(_) => {
                task.add_skipped(1, 0);
                continue;
            }
        };
        loop {
            if task.is_canceled() {
                return Err(canceled());
            }
            let entry = match entries.next_entry().await {
                Ok(Some(entry)) => entry,
                Ok(None) => break,
                Err(_) => {
                    task.add_skipped(1, 0);
                    break;
                }
            };
            let path = entry.path();
            let meta = match tokio::fs::symlink_metadata(&path).await {
                Ok(meta) => meta,
                Err(_) => {
                    task.add_skipped(1, 0);
                    continue;
                }
            };
            if task.auth.has_rules() {
                let rel = relative_slash(&task.serve_root, &path);
                let allowed = task
                    .auth
                    .can_access(task.owner.as_deref(), &rel, &Method::GET, &task.serve_root)
                    .await;
                if !allowed {
                    task.add_skipped(1, copied_entry_bytes(&meta));
                    continue;
                }
            }
            let depth = dir_depth + 1;
            if depth == 1 {
                info.direct_children += 1;
            }
            info.max_depth = info.max_depth.max(depth);
            info.total_count += 1;
            if let Some(ms) = time_ms(meta.modified()) {
                info.newest_mtime_ms = Some(info.newest_mtime_ms.map_or(ms, |v| v.max(ms)));
                info.oldest_mtime_ms = Some(info.oldest_mtime_ms.map_or(ms, |v| v.min(ms)));
            }
            let file_type = meta.file_type();
            if file_type.is_dir() {
                info.dir_count += 1;
                stack.push((path, depth));
            } else if file_type.is_symlink() {
                info.symlink_count += 1;
                task.add_files(1);
            } else {
                info.file_count += 1;
                task.add_files(1);
                if file_type.is_file() {
                    let len = meta.len();
                    info.total_size_bytes = info.total_size_bytes.saturating_add(len);
                    task.add_bytes(len);
                    let is_larger = info
                        .largest_file
                        .as_ref()
                        .is_none_or(|largest| len > largest.size_bytes);
                    if is_larger {
                        info.largest_file = Some(LargestFile {
                            path: relative_slash(root, &path),
                            size_bytes: len,
                        });
                    }
                }
            }
        }
    }
    Ok(info)
}

type CopyFuture<'a> = Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'a>>;
/// `true` when the source entry was fully moved and no longer exists.
type MoveFuture<'a> = Pin<Box<dyn std::future::Future<Output = Result<bool>> + Send + 'a>>;

fn copy_entry<'a>(task: &'a Task, src: &'a Path, dst: &'a Path) -> CopyFuture<'a> {
    Box::pin(async move {
        if task.is_canceled() {
            return Err(canceled());
        }
        let meta = tokio::fs::symlink_metadata(src).await?;
        if meta.is_dir() {
            if let Ok(dest_meta) = tokio::fs::symlink_metadata(dst).await {
                if !dest_meta.is_dir() {
                    if task.conflict == ConflictPolicy::Overwrite {
                        return Err(anyhow!("destination is not a directory"));
                    }
                    task.add_skipped(1, 0);
                    return Ok(());
                }
            }
            copy_dir(task, src, dst).await
        } else {
            if let Ok(dest_meta) = tokio::fs::symlink_metadata(dst).await {
                if dest_meta.is_dir() {
                    if task.conflict == ConflictPolicy::Overwrite {
                        return Err(anyhow!("destination is a directory"));
                    }
                    task.add_skipped(1, copied_entry_bytes(&meta));
                    return Ok(());
                }
                if !conflict_allows_overwrite(task, &meta, &dest_meta) {
                    task.add_skipped(1, copied_entry_bytes(&meta));
                    return Ok(());
                }
            }
            if meta.is_symlink() {
                copy_symlink(task, src, dst).await
            } else {
                copy_file(task, src, dst).await
            }
        }
    })
}

pub(super) fn copied_entry_bytes(meta: &Metadata) -> u64 {
    if meta.is_file() {
        meta.len()
    } else {
        0
    }
}

pub(super) fn conflict_allows_overwrite(
    task: &Task,
    src_meta: &Metadata,
    dst_meta: &Metadata,
) -> bool {
    match task.conflict {
        ConflictPolicy::Overwrite => true,
        ConflictPolicy::Skip => false,
        ConflictPolicy::Newer => {
            same_entry_kind(src_meta, dst_meta) && is_source_newer(src_meta, dst_meta)
        }
        ConflictPolicy::DifferentSize => {
            same_entry_kind(src_meta, dst_meta) && source_size_differs(src_meta, dst_meta)
        }
        ConflictPolicy::NewerOrDifferentSize => {
            same_entry_kind(src_meta, dst_meta)
                && (is_source_newer(src_meta, dst_meta) || source_size_differs(src_meta, dst_meta))
        }
    }
}

fn same_entry_kind(src_meta: &Metadata, dst_meta: &Metadata) -> bool {
    src_meta.is_dir() == dst_meta.is_dir()
}

fn is_source_newer(src_meta: &Metadata, dst_meta: &Metadata) -> bool {
    let src_time = src_meta.modified().ok().or_else(|| src_meta.created().ok());
    let dst_time = dst_meta.modified().ok().or_else(|| dst_meta.created().ok());
    matches!((src_time, dst_time), (Some(src), Some(dst)) if src > dst)
}

fn source_size_differs(src_meta: &Metadata, dst_meta: &Metadata) -> bool {
    !src_meta.is_dir() && !dst_meta.is_dir() && src_meta.len() != dst_meta.len()
}

fn copy_dir<'a>(task: &'a Task, src: &'a Path, dst: &'a Path) -> CopyFuture<'a> {
    Box::pin(async move {
        tokio::fs::create_dir_all(dst).await?;
        let mut entries = tokio::fs::read_dir(src).await?;
        while let Some(entry) = entries.next_entry().await? {
            if task.is_canceled() {
                return Err(canceled());
            }
            copy_entry(task, &entry.path(), &dst.join(entry.file_name())).await?;
        }
        Ok(())
    })
}

/// Move one entry onto `dst`, recursing into directories that already exist
/// on both sides so the conflict policy is applied per entry instead of to
/// the whole subtree. Returns `true` when nothing of the source entry
/// remains (moved or merged away), `false` when it was skipped and stays.
pub(super) fn move_entry<'a>(task: &'a Task, src: &'a Path, dst: &'a Path) -> MoveFuture<'a> {
    Box::pin(async move {
        if task.is_canceled() {
            return Err(canceled());
        }
        let meta = tokio::fs::symlink_metadata(src).await?;
        if meta.is_dir() {
            if let Ok(dest_meta) = tokio::fs::symlink_metadata(dst).await {
                if !dest_meta.is_dir() {
                    if task.conflict == ConflictPolicy::Overwrite {
                        return Err(anyhow!("destination is not a directory"));
                    }
                    task.add_skipped(1, 0);
                    return Ok(false);
                }
            }
            tokio::fs::create_dir_all(dst).await?;
            // Collect first: entries move out of `src` (and emptied
            // subdirectories are removed) while iterating.
            let mut paths = Vec::new();
            {
                let mut entries = tokio::fs::read_dir(src).await?;
                while let Some(entry) = entries.next_entry().await? {
                    paths.push(entry.path());
                }
            }
            let mut remaining = false;
            for path in paths {
                if task.is_canceled() {
                    return Err(canceled());
                }
                let Some(file_name) = path.file_name() else {
                    continue;
                };
                if !move_entry(task, &path, &dst.join(file_name)).await? {
                    remaining = true;
                }
            }
            if remaining {
                return Ok(false);
            }
            tokio::fs::remove_dir(src).await?;
            Ok(true)
        } else {
            if let Ok(dest_meta) = tokio::fs::symlink_metadata(dst).await {
                if dest_meta.is_dir() {
                    if task.conflict == ConflictPolicy::Overwrite {
                        return Err(anyhow!("destination is a directory"));
                    }
                    task.add_skipped(1, copied_entry_bytes(&meta));
                    return Ok(false);
                }
                if !conflict_allows_overwrite(task, &meta, &dest_meta) {
                    task.add_skipped(1, copied_entry_bytes(&meta));
                    return Ok(false);
                }
            }
            match tokio::fs::rename(src, dst).await {
                Ok(()) => {
                    task.add_bytes(copied_entry_bytes(&meta));
                    task.add_files(1);
                    Ok(true)
                }
                Err(err) if is_cross_device(&err) => {
                    if meta.is_symlink() {
                        copy_symlink(task, src, dst).await?;
                    } else {
                        copy_file(task, src, dst).await?;
                    }
                    tokio::fs::remove_file(src).await?;
                    Ok(true)
                }
                Err(err) => Err(err.into()),
            }
        }
    })
}

async fn copy_file(task: &Task, src: &Path, dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let mut reader = tokio::fs::File::open(src).await?;
    let mut writer = tokio::fs::File::create(dst).await?;
    let mut buf = vec![0u8; BUF_SIZE];
    loop {
        if task.is_canceled() {
            return Err(canceled());
        }
        let count = reader.read(&mut buf).await?;
        if count == 0 {
            break;
        }
        writer.write_all(&buf[..count]).await?;
        task.add_bytes(count as u64);
    }
    writer.flush().await?;
    let std_file = writer.into_std().await;
    if let Ok(meta) = tokio::fs::metadata(src).await {
        let _ = tokio::fs::set_permissions(dst, meta.permissions()).await;
        if let Ok(modified) = meta.modified() {
            let _ = std_file.set_modified(modified);
        }
    }
    task.add_files(1);
    Ok(())
}

async fn copy_symlink(task: &Task, src: &Path, dst: &Path) -> Result<()> {
    let target = tokio::fs::read_link(src).await?;
    if let Some(parent) = dst.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let _ = tokio::fs::remove_file(dst).await;

    #[cfg(unix)]
    {
        let dst = dst.to_path_buf();
        tokio::task::spawn_blocking(move || std::os::unix::fs::symlink(&target, &dst))
            .await
            .context("failed to copy symlink")??;
    }
    #[cfg(windows)]
    {
        let is_dir = tokio::fs::metadata(src)
            .await
            .map(|meta| meta.is_dir())
            .unwrap_or_default();
        let dst = dst.to_path_buf();
        tokio::task::spawn_blocking(move || {
            if is_dir {
                std::os::windows::fs::symlink_dir(&target, &dst)
            } else {
                std::os::windows::fs::symlink_file(&target, &dst)
            }
        })
        .await
        .context("failed to copy symlink")??;
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (&target, dst);
        return Err(anyhow!("symlinks are not supported on this platform"));
    }

    task.add_files(1);
    Ok(())
}

pub(super) async fn remove_path(path: &Path) -> Result<()> {
    match tokio::fs::symlink_metadata(path).await {
        Ok(meta) if meta.is_dir() => tokio::fs::remove_dir_all(path).await.map_err(Into::into),
        Ok(_) => tokio::fs::remove_file(path).await.map_err(Into::into),
        Err(_) => Ok(()),
    }
}
