//! Background copy/move tasks.
//!
//! The web UI can hand a copy or move over to the server instead of keeping an
//! HTTP request open. Tasks run on the server, are reported through
//! `__duck-fs__/tasks` and can be canceled.
//!
//! A task prefers `rsync` when the installed rsync understands
//! `--info=progress2` (rsync 3+). Otherwise it falls back to an internal copy
//! that reports progress itself. Moves try `rename(2)` first, which is atomic
//! and instant within one filesystem; a cross-device move falls back to a copy
//! plus source removal.

use anyhow::{anyhow, Context, Result};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::Semaphore;
use walkdir::WalkDir;

/// Path of the task API relative to the served root.
pub const TASKS_PATH: &str = "__duck-fs__/tasks";

/// Finished tasks kept around so the UI can report their outcome.
const MAX_TASKS: usize = 200;
/// Unfinished tasks accepted before new requests are rejected.
const MAX_PENDING: usize = 64;
/// Tasks allowed to work at the same time.
const MAX_CONCURRENT: usize = 4;
const BUF_SIZE: usize = 65536;
const CANCEL_POLL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskAction {
    Copy,
    Move,
}

/// How copy/move tasks treat destinations that already exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConflictPolicy {
    /// Replace existing destinations.
    #[default]
    Overwrite,
    /// Keep existing destinations and copy/move only missing entries.
    Skip,
    /// Replace only when the source was modified more recently.
    Newer,
    /// Replace only when source and destination sizes differ.
    DifferentSize,
    /// Replace when the source is newer or its size differs.
    NewerOrDifferentSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Canceled,
}

impl TaskStatus {
    fn finished(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Canceled)
    }
}

/// Snapshot of a task, serialized for the task API.
#[derive(Debug, Clone, Serialize)]
pub struct TaskSnapshot {
    pub id: u64,
    pub action: TaskAction,
    pub source: String,
    pub destination: String,
    pub conflict: ConflictPolicy,
    pub status: TaskStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<&'static str>,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub files_done: u64,
    pub files_total: u64,
    pub skipped: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub created_at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<u64>,
}

/// A validated copy/move request.
pub struct TaskSpec {
    pub action: TaskAction,
    /// Path shown to clients, relative to the served root, with a leading `/`.
    pub source: String,
    pub destination: String,
    pub source_abs: PathBuf,
    pub destination_abs: PathBuf,
    /// Authenticated user that created the task, or `None` for anonymous access.
    pub owner: Option<String>,
    pub conflict: ConflictPolicy,
}

#[derive(Default)]
struct TaskState {
    status: Option<TaskStatus>,
    engine: Option<&'static str>,
    bytes_done: u64,
    bytes_total: u64,
    files_done: u64,
    files_total: u64,
    skipped: u64,
    percent: Option<u8>,
    error: Option<String>,
    started_at: Option<u64>,
    finished_at: Option<u64>,
}

pub struct Task {
    pub id: u64,
    pub action: TaskAction,
    pub source: String,
    pub destination: String,
    pub conflict: ConflictPolicy,
    source_abs: PathBuf,
    destination_abs: PathBuf,
    owner: Option<String>,
    created_at: u64,
    state: Mutex<TaskState>,
    canceled: AtomicBool,
}

impl Task {
    fn new(id: u64, spec: TaskSpec) -> Self {
        Self {
            id,
            action: spec.action,
            source: spec.source,
            destination: spec.destination,
            conflict: spec.conflict,
            source_abs: spec.source_abs,
            destination_abs: spec.destination_abs,
            owner: spec.owner,
            created_at: now_ms(),
            state: Mutex::new(TaskState::default()),
            canceled: AtomicBool::new(false),
        }
    }

    fn state(&self) -> MutexGuard<'_, TaskState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn snapshot(&self) -> TaskSnapshot {
        let state = self.state();
        TaskSnapshot {
            id: self.id,
            action: self.action,
            source: self.source.clone(),
            destination: self.destination.clone(),
            conflict: self.conflict,
            status: state.status.unwrap_or(TaskStatus::Queued),
            engine: state.engine,
            bytes_done: state.bytes_done,
            bytes_total: state.bytes_total,
            files_done: state.files_done,
            files_total: state.files_total,
            skipped: state.skipped,
            percent: state.percent,
            error: state.error.clone(),
            created_at: self.created_at,
            started_at: state.started_at,
            finished_at: state.finished_at,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.state()
            .status
            .map(TaskStatus::finished)
            .unwrap_or_default()
    }

    pub fn is_canceled(&self) -> bool {
        self.canceled.load(Ordering::SeqCst)
    }

    pub fn is_owned_by(&self, user: Option<&str>) -> bool {
        self.owner.as_deref() == user
    }

    /// Ask the worker to stop. A queued task never starts; a running task stops
    /// at its next cancellation check.
    pub fn cancel(&self) {
        self.canceled.store(true, Ordering::SeqCst);
        let mut state = self.state();
        if state.status.is_none() {
            state.status = Some(TaskStatus::Canceled);
            state.finished_at = Some(now_ms());
        }
    }

    fn set_running(&self, engine: Option<&'static str>) {
        let mut state = self.state();
        if state.status.is_none() {
            state.status = Some(TaskStatus::Running);
            state.started_at = Some(now_ms());
        }
        if engine.is_some() {
            state.engine = engine;
        }
    }

    fn set_engine(&self, engine: Option<&'static str>) {
        self.state().engine = engine;
    }

    fn set_totals(&self, bytes_total: u64, files_total: u64) {
        let mut state = self.state();
        state.bytes_total = bytes_total;
        state.files_total = files_total;
        state.percent = percent_of(state.bytes_done, bytes_total)
            .or_else(|| percent_of(state.files_done, files_total));
    }

    fn add_bytes(&self, count: u64) {
        let mut state = self.state();
        state.bytes_done = state.bytes_done.saturating_add(count);
        state.percent = percent_of(state.bytes_done, state.bytes_total)
            .or_else(|| percent_of(state.files_done, state.files_total));
    }

    fn add_files(&self, count: u64) {
        let mut state = self.state();
        state.files_done = state.files_done.saturating_add(count);
        if state.bytes_total == 0 {
            state.percent = percent_of(state.files_done, state.files_total);
        }
    }

    fn add_skipped(&self, files: u64, bytes: u64) {
        let mut state = self.state();
        state.skipped = state.skipped.saturating_add(files);
        state.bytes_done = state.bytes_done.saturating_add(bytes);
        state.files_done = state.files_done.saturating_add(files);
        state.percent = percent_of(state.bytes_done, state.bytes_total)
            .or_else(|| percent_of(state.files_done, state.files_total));
    }

    fn set_files(&self, done: u64, total: u64) {
        let mut state = self.state();
        state.files_done = done;
        state.files_total = total;
    }

    fn set_percent(&self, percent: u8) {
        let mut state = self.state();
        state.percent = Some(percent.min(100));
    }

    fn complete(&self) {
        let mut state = self.state();
        state.status = Some(TaskStatus::Completed);
        state.percent = Some(100);
        if state.bytes_total > 0 {
            state.bytes_done = state.bytes_total;
        }
        if state.files_total > 0 {
            state.files_done = state.files_total;
        }
        state.finished_at = Some(now_ms());
    }

    fn fail(&self, status: TaskStatus, error: Option<String>) {
        let mut state = self.state();
        state.status = Some(status);
        state.error = error;
        state.finished_at = Some(now_ms());
    }
}

pub struct TaskManager {
    tasks: Mutex<IndexMap<u64, Arc<Task>>>,
    sem: Arc<Semaphore>,
    next_id: AtomicU64,
    rsync: bool,
}

impl TaskManager {
    pub fn new(allow_rsync: bool) -> Self {
        Self {
            tasks: Mutex::new(IndexMap::new()),
            sem: Arc::new(Semaphore::new(MAX_CONCURRENT)),
            next_id: AtomicU64::new(0),
            rsync: allow_rsync && detect_rsync(),
        }
    }

    /// Schedule a task. Returns `None` when too many tasks are already pending.
    pub fn create(self: &Arc<Self>, spec: TaskSpec) -> Option<Arc<Task>> {
        let mut tasks = self.lock();
        if tasks.values().filter(|task| !task.is_finished()).count() >= MAX_PENDING {
            return None;
        }
        if tasks.len() >= MAX_TASKS {
            let finished: Vec<u64> = tasks
                .iter()
                .filter(|(_, task)| task.is_finished())
                .map(|(id, _)| *id)
                .collect();
            for id in finished {
                if tasks.len() < MAX_TASKS {
                    break;
                }
                tasks.shift_remove(&id);
            }
            if tasks.len() >= MAX_TASKS {
                return None;
            }
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let task = Arc::new(Task::new(id, spec));
        tasks.insert(id, task.clone());
        drop(tasks);

        spawn(self.clone(), task.clone());
        Some(task)
    }

    pub fn list(&self) -> Vec<Arc<Task>> {
        self.lock().values().cloned().collect()
    }

    pub fn get(&self, id: u64) -> Option<Arc<Task>> {
        self.lock().get(&id).cloned()
    }

    fn lock(&self) -> MutexGuard<'_, IndexMap<u64, Arc<Task>>> {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl std::fmt::Debug for TaskManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TaskManager")
            .field("rsync", &self.rsync)
            .finish()
    }
}

fn spawn(manager: Arc<TaskManager>, task: Arc<Task>) {
    tokio::spawn(async move {
        let Ok(permit) = manager.sem.clone().acquire_owned().await else {
            return;
        };
        if task.is_canceled() {
            task.fail(TaskStatus::Canceled, None);
            return;
        }
        let result = manager.run(&task).await;
        match result {
            Ok(()) => task.complete(),
            Err(_) if task.is_canceled() => task.fail(TaskStatus::Canceled, None),
            Err(err) => task.fail(TaskStatus::Failed, Some(err.to_string())),
        }
        drop(permit);
    });
}

impl TaskManager {
    async fn run(&self, task: &Task) -> Result<()> {
        let src = task.source_abs.clone();
        let dst = task.destination_abs.clone();
        let meta = tokio::fs::symlink_metadata(&src)
            .await
            .with_context(|| format!("source {} is not readable", task.source))?;
        let is_dir = meta.is_dir();
        let dest_meta = tokio::fs::symlink_metadata(&dst).await.ok();
        let dest_existed = dest_meta.is_some();

        if let Some(parent) = dst.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }

        // Moving a directory onto an existing directory merges entry by
        // entry (like copy): each entry is checked against the conflict
        // policy, moved entries leave the source, and skipped entries stay.
        // Deciding the whole tree at the top level (or renaming it onto the
        // existing directory) would skip it wholesale or fail.
        if task.action == TaskAction::Move
            && is_dir
            && dest_meta.as_ref().is_some_and(|meta| meta.is_dir())
        {
            task.set_running(Some("internal"));
            let (bytes, files) = compute_totals(&src).await.unwrap_or_default();
            task.set_totals(bytes, files);
            move_entry(task, &src, &dst).await?;
            return Ok(());
        }

        if task.action == TaskAction::Move {
            if let Some(dest_meta) = dest_meta.as_ref() {
                if !conflict_allows_overwrite(task, &meta, dest_meta) {
                    task.add_skipped(1, copied_entry_bytes(&meta));
                    return Ok(());
                }
            }
            task.set_running(Some("rename"));
            match tokio::fs::rename(&src, &dst).await {
                Ok(()) => return Ok(()),
                Err(err) if is_cross_device(&err) => {}
                Err(err) => return Err(err).context("failed to rename"),
            }
        }
        if is_dir {
            if let Some(dest_meta) = dest_meta.as_ref() {
                if !dest_meta.is_dir() && task.conflict != ConflictPolicy::Overwrite {
                    task.add_skipped(1, 0);
                    return Ok(());
                }
            }
            tokio::fs::create_dir_all(&dst)
                .await
                .with_context(|| format!("failed to create {}", dst.display()))?;
        } else if dest_meta.as_ref().is_some_and(|meta| meta.is_dir())
            && task.conflict == ConflictPolicy::Overwrite
        {
            return Err(anyhow!("destination is a directory"));
        }

        let use_rsync = self.rsync && task.conflict == ConflictPolicy::Overwrite;
        let result = if use_rsync {
            task.set_running(Some("rsync"));
            match run_rsync(task, &src, &dst, is_dir).await {
                Ok(()) => Ok(()),
                Err(err) if is_unsupported_option(&err) => {
                    task.set_engine(Some("internal"));
                    run_internal(task, &src, &dst, is_dir).await
                }
                Err(err) => Err(err),
            }
        } else {
            task.set_running(Some("internal"));
            run_internal(task, &src, &dst, is_dir).await
        };

        if let Err(err) = result {
            if !dest_existed {
                let _ = remove_path(&dst).await;
            }
            return Err(err);
        }

        if task.action == TaskAction::Move {
            if task.is_canceled() {
                if !dest_existed {
                    let _ = remove_path(&dst).await;
                }
                return Err(canceled());
            }
            if let Err(err) = remove_path(&src).await {
                return Err(err)
                    .with_context(|| format!("failed to remove source {}", task.source));
            }
        }
        Ok(())
    }
}

/// Whether this rsync understands `--info=progress2` (rsync 3+).
fn detect_rsync() -> bool {
    if cfg!(windows) {
        // rsync on Windows is unusual and interprets `C:` paths as remote hosts.
        return false;
    }
    let output = std::process::Command::new("rsync")
        .arg("--info=progress2")
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .output();
    output.map(|out| out.status.success()).unwrap_or_default()
}

async fn run_rsync(task: &Task, src: &Path, dst: &Path, is_dir: bool) -> Result<()> {
    let mut command = Command::new("rsync");
    command
        .arg("-a")
        .arg("--info=progress2")
        .arg("--no-inc-recursive")
        .arg("--");
    if is_dir {
        command.arg(dir_arg(src)).arg(dir_arg(dst));
    } else {
        command.arg(src).arg(dst);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = command.spawn().context("failed to start rsync")?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow!("missing rsync stdout"))?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| anyhow!("missing rsync stderr"))?;
    let stderr_task = tokio::spawn(async move {
        let mut output = String::new();
        let _ = stderr.read_to_string(&mut output).await;
        output
    });

    let mut buf = vec![0u8; 8192];
    let mut pending = String::new();
    let mut killed = false;
    loop {
        tokio::select! {
            _ = tokio::time::sleep(CANCEL_POLL) => {
                if task.is_canceled() && !killed {
                    killed = true;
                    let _ = child.kill().await;
                }
            }
            read = stdout.read(&mut buf) => {
                let count = read.context("failed to read rsync output")?;
                if count == 0 {
                    break;
                }
                pending.push_str(&String::from_utf8_lossy(&buf[..count]));
                while let Some(index) = pending.find(['\r', '\n']) {
                    let line: String = pending.drain(..=index).collect();
                    parse_progress(&line, task);
                }
            }
        }
    }
    parse_progress(&pending, task);
    let status = child.wait().await.context("failed to wait for rsync")?;
    let stderr = stderr_task.await.unwrap_or_default();
    if !status.success() {
        let message = stderr
            .lines()
            .filter(|line| !line.trim().is_empty())
            .take(4)
            .collect::<Vec<_>>()
            .join("; ");
        if message.is_empty() {
            return Err(anyhow!("rsync exited with {status}"));
        }
        return Err(anyhow!("{message}"));
    }
    Ok(())
}

fn dir_arg(path: &Path) -> OsString {
    let mut arg = path.as_os_str().to_owned();
    arg.push("/");
    arg
}

/// Parse one `--info=progress2` record, e.g.
/// `  1.05M  45%   12.34MB/s    0:00:01 (xfr#3, to-chk=12/20)`.
fn parse_progress(line: &str, task: &Task) {
    let line = line.trim_matches(['\r', '\n']);
    if line.is_empty() {
        return;
    }
    for token in line.split_whitespace() {
        if let Some(raw) = token.strip_suffix('%') {
            if let Ok(percent) = raw.parse::<u8>() {
                task.set_percent(percent);
                break;
            }
        }
    }
    if let Some(index) = line.find("to-chk=") {
        let rest = &line[index + "to-chk=".len()..];
        if let Some((remain, total)) = rest.split_once('/') {
            let remain = leading_u64(remain);
            let total = leading_u64(total);
            if let (Some(remain), Some(total)) = (remain, total) {
                task.set_files(total.saturating_sub(remain), total);
            }
        }
    }
}

fn leading_u64(value: &str) -> Option<u64> {
    let digits: String = value.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn is_unsupported_option(err: &anyhow::Error) -> bool {
    let message = err.to_string();
    message.contains("unrecognized option") || message.contains("unknown option")
}

async fn run_internal(task: &Task, src: &Path, dst: &Path, is_dir: bool) -> Result<()> {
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

async fn compute_totals(src: &Path) -> Result<(u64, u64)> {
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

fn copied_entry_bytes(meta: &Metadata) -> u64 {
    if meta.is_file() {
        meta.len()
    } else {
        0
    }
}

fn conflict_allows_overwrite(task: &Task, src_meta: &Metadata, dst_meta: &Metadata) -> bool {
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
fn move_entry<'a>(task: &'a Task, src: &'a Path, dst: &'a Path) -> MoveFuture<'a> {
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

async fn remove_path(path: &Path) -> Result<()> {
    match tokio::fs::symlink_metadata(path).await {
        Ok(meta) if meta.is_dir() => tokio::fs::remove_dir_all(path).await.map_err(Into::into),
        Ok(_) => tokio::fs::remove_file(path).await.map_err(Into::into),
        Err(_) => Ok(()),
    }
}

fn percent_of(done: u64, total: u64) -> Option<u8> {
    done.min(total)
        .saturating_mul(100)
        .checked_div(total)
        .map(|value| value as u8)
}

fn is_cross_device(err: &std::io::Error) -> bool {
    #[cfg(unix)]
    {
        err.raw_os_error() == Some(18) // EXDEV
    }
    #[cfg(windows)]
    {
        err.raw_os_error() == Some(17) // ERROR_NOT_SAME_DEVICE
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = err;
        false
    }
}

fn canceled() -> anyhow::Error {
    anyhow!("canceled")
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or_default()
}
