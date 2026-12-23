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

use crate::auth::AccessControl;
use anyhow::{anyhow, Context, Result};
use hyper::Method;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs::Metadata;
use std::path::{Component, Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio::sync::{broadcast, Notify, Semaphore};
use walkdir::WalkDir;

/// Path of the task API relative to the served root.
pub const TASKS_PATH: &str = "__duck-fs__/tasks";

/// Finished tasks kept around so the UI can report their outcome.
const MAX_TASKS: usize = 200;
/// Unfinished tasks accepted before new requests are rejected.
const MAX_PENDING: usize = 64;
/// Tasks allowed to work at the same time.
const MAX_CONCURRENT: usize = 4;
/// Task updates buffered for event subscribers; a subscriber that falls
/// further behind is resynchronized with a fresh snapshot.
const EVENT_BUFFER: usize = 256;

mod copy;
mod rsync;

use copy::{
    compute_totals, conflict_allows_overwrite, copied_entry_bytes, move_entry, remove_path,
    run_internal, scan_info,
};
use rsync::{detect_rsync, is_unsupported_option, probe_destination, run_rsync, DestinationProbe};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskAction {
    Copy,
    Move,
    /// Compute information about the source entry; for folders the
    /// recursive aggregates are calculated in the background.
    Info,
}

impl TaskAction {
    /// Stable label value used by the API and metrics.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Move => "move",
            Self::Info => "info",
        }
    }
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

    /// Stable label value used by the API and metrics.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Canceled => "canceled",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LargestFile {
    /// Path relative to the scanned root (just the name for a root file).
    pub path: String,
    pub size_bytes: u64,
}

/// Details computed by an `info` task. For folders the counts and sizes
/// describe the contents (the root folder itself is not counted); symlinks
/// are counted but never followed.
#[derive(Debug, Clone, Serialize)]
pub struct ItemInfo {
    /// `file`, `dir`, or `symlink`.
    pub kind: &'static str,
    /// Length of the entry itself (file or symlink); 0 for folders.
    pub size_bytes: u64,
    /// Sum of regular file sizes in the tree (the file itself for files).
    pub total_size_bytes: u64,
    pub file_count: u64,
    pub dir_count: u64,
    pub symlink_count: u64,
    /// Total counted entries below the root (1 for a lone file/symlink).
    pub total_count: u64,
    /// Direct children of a folder root; 0 otherwise.
    pub direct_children: u64,
    /// Deepest entry below the root (direct children are depth 1).
    pub max_depth: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub largest_file: Option<LargestFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modified_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newest_mtime_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oldest_mtime_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symlink_target: Option<String>,
    /// Permission bits (`0o7777` mask) where the platform exposes them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode_octal: Option<u32>,
    pub readonly: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gid: Option<u32>,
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
    /// Computed details, present on completed `info` tasks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info: Option<ItemInfo>,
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

/// A task state change, published to event subscribers.
#[derive(Debug, Clone)]
pub struct TaskEvent {
    /// Owner of the task, so streams can filter updates per user.
    pub owner: Option<String>,
    pub task: TaskSnapshot,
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
    /// Access rules and served root, used by `info` scans to skip entries
    /// the creating user may not read.
    pub auth: AccessControl,
    pub serve_root: PathBuf,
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
    info: Option<ItemInfo>,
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
    auth: AccessControl,
    serve_root: PathBuf,
    created_at: u64,
    state: Mutex<TaskState>,
    canceled: AtomicBool,
    events: broadcast::Sender<TaskEvent>,
}

impl Task {
    fn new(id: u64, spec: TaskSpec, events: broadcast::Sender<TaskEvent>) -> Self {
        Self {
            id,
            action: spec.action,
            source: spec.source,
            destination: spec.destination,
            conflict: spec.conflict,
            source_abs: spec.source_abs,
            destination_abs: spec.destination_abs,
            owner: spec.owner,
            auth: spec.auth,
            serve_root: spec.serve_root,
            created_at: now_ms(),
            state: Mutex::new(TaskState::default()),
            canceled: AtomicBool::new(false),
            events,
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
            info: state.info.clone(),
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
        self.update(|state| {
            if state.status.is_none() {
                state.status = Some(TaskStatus::Canceled);
                state.finished_at = Some(now_ms());
            }
        });
    }

    /// Apply a state change and publish the resulting snapshot.
    fn update(&self, change: impl FnOnce(&mut TaskState)) {
        {
            let mut state = self.state();
            change(&mut state);
        }
        self.publish();
    }

    /// Send the current snapshot to event subscribers, if any are listening.
    fn publish(&self) {
        if self.events.receiver_count() == 0 {
            return;
        }
        let _ = self.events.send(TaskEvent {
            owner: self.owner.clone(),
            task: self.snapshot(),
        });
    }

    fn set_running(&self, engine: Option<&'static str>) {
        self.update(|state| {
            if state.status.is_none() {
                state.status = Some(TaskStatus::Running);
                state.started_at = Some(now_ms());
            }
            if engine.is_some() {
                state.engine = engine;
            }
        });
    }

    fn set_engine(&self, engine: Option<&'static str>) {
        self.update(|state| state.engine = engine);
    }

    fn set_info(&self, info: ItemInfo) {
        self.update(|state| state.info = Some(info));
    }

    fn set_totals(&self, bytes_total: u64, files_total: u64) {
        self.update(|state| {
            state.bytes_total = bytes_total;
            state.files_total = files_total;
            state.percent = percent_of(state.bytes_done, bytes_total)
                .or_else(|| percent_of(state.files_done, files_total));
        });
    }

    fn add_bytes(&self, count: u64) {
        self.update(|state| {
            state.bytes_done = state.bytes_done.saturating_add(count);
            state.percent = percent_of(state.bytes_done, state.bytes_total)
                .or_else(|| percent_of(state.files_done, state.files_total));
        });
    }

    fn add_files(&self, count: u64) {
        self.update(|state| {
            state.files_done = state.files_done.saturating_add(count);
            if state.bytes_total == 0 {
                state.percent = percent_of(state.files_done, state.files_total);
            }
        });
    }

    fn add_skipped(&self, files: u64, bytes: u64) {
        self.update(|state| {
            state.skipped = state.skipped.saturating_add(files);
            state.bytes_done = state.bytes_done.saturating_add(bytes);
            state.files_done = state.files_done.saturating_add(files);
            state.percent = percent_of(state.bytes_done, state.bytes_total)
                .or_else(|| percent_of(state.files_done, state.files_total));
        });
    }

    fn set_files(&self, done: u64, total: u64) {
        self.update(|state| {
            state.files_done = done;
            state.files_total = total;
        });
    }

    fn set_percent(&self, percent: u8) {
        self.update(|state| state.percent = Some(percent.min(100)));
    }

    fn complete(&self) {
        self.update(|state| {
            state.status = Some(TaskStatus::Completed);
            state.percent = Some(100);
            if state.bytes_total > 0 {
                state.bytes_done = state.bytes_total;
            }
            if state.files_total > 0 {
                state.files_done = state.files_total;
            }
            state.finished_at = Some(now_ms());
        });
    }

    fn fail(&self, status: TaskStatus, error: Option<String>) {
        self.update(|state| {
            state.status = Some(status);
            state.error = error;
            state.finished_at = Some(now_ms());
        });
    }
}

pub struct TaskManager {
    tasks: Mutex<IndexMap<u64, Arc<Task>>>,
    sem: Arc<Semaphore>,
    next_id: AtomicU64,
    rsync: bool,
    finished: Notify,
    events: broadcast::Sender<TaskEvent>,
}

impl TaskManager {
    pub fn new(allow_rsync: bool) -> Self {
        let (events, _) = broadcast::channel(EVENT_BUFFER);
        Self {
            tasks: Mutex::new(IndexMap::new()),
            sem: Arc::new(Semaphore::new(MAX_CONCURRENT)),
            next_id: AtomicU64::new(0),
            rsync: allow_rsync && detect_rsync(),
            finished: Notify::new(),
            events,
        }
    }

    /// Subscribe to task state changes.
    ///
    /// Subscribe before taking a snapshot so no update can fall between the
    /// initial state and the events that follow it.
    pub fn subscribe(&self) -> broadcast::Receiver<TaskEvent> {
        self.events.subscribe()
    }

    /// Snapshots of the tasks `user` may see, oldest first.
    pub fn visible_snapshots(&self, user: Option<&str>) -> Vec<TaskSnapshot> {
        self.list()
            .into_iter()
            .filter(|task| task.is_owned_by(user))
            .map(|task| task.snapshot())
            .collect()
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
        let task = Arc::new(Task::new(id, spec, self.events.clone()));
        tasks.insert(id, task.clone());
        drop(tasks);

        // Announce the queued task before the worker can publish its first
        // state change.
        task.publish();
        spawn(self.clone(), task.clone());
        Some(task)
    }

    pub fn list(&self) -> Vec<Arc<Task>> {
        self.lock().values().cloned().collect()
    }

    pub fn get(&self, id: u64) -> Option<Arc<Task>> {
        self.lock().get(&id).cloned()
    }

    /// Ask every unfinished task to stop. Returns how many were still pending.
    ///
    /// Queued tasks are marked canceled right away; running tasks stop at
    /// their next cancellation check (between copied chunks, or by killing
    /// the rsync child).
    pub fn cancel_all(&self) -> usize {
        let mut pending = 0;
        for task in self.lock().values() {
            if !task.is_finished() {
                task.cancel();
                pending += 1;
            }
        }
        pending
    }

    /// Resolve once every task has reached a finished state.
    pub async fn wait_idle(&self) {
        loop {
            let notified = self.finished.notified();
            tokio::pin!(notified);
            // Register before checking, otherwise a task finishing between the
            // check and the await would leave us waiting forever.
            notified.as_mut().enable();
            if self.lock().values().all(|task| task.is_finished()) {
                return;
            }
            notified.await;
        }
    }

    fn lock(&self) -> MutexGuard<'_, IndexMap<u64, Arc<Task>>> {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Run a copy or move spec to completion on the caller's task instead of
    /// registering it. WebDAV `COPY` uses this so a small collection copy can
    /// reuse the copy engine and still answer within the request, while large
    /// ones go through [`Self::create`] and are reported through the task API.
    pub async fn run_inline(&self, spec: TaskSpec) -> Result<()> {
        // Inline work is not registered in the task list, so it must not be
        // announced to event subscribers either: give it a private channel
        // that nobody can subscribe to.
        let (events, _) = broadcast::channel(1);
        let task = Task::new(0, spec, events);
        self.run(&task).await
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
        manager.finished.notify_waiters();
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

        if task.action == TaskAction::Info {
            let (bytes, files) = if is_dir {
                compute_totals(&src).await.unwrap_or_default()
            } else {
                (copied_entry_bytes(&meta), 1)
            };
            task.set_running(Some("internal"));
            task.set_totals(bytes, files);
            let info = scan_info(task, &src, &meta).await?;
            task.set_info(info);
            return Ok(());
        }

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
        // Fail before transferring any data when the destination directory
        // cannot accept new entries (for example a read-only share), instead
        // of discovering it partway through a long copy.
        let probe_dir = if is_dir {
            dst.as_path()
        } else {
            dst.parent().unwrap_or_else(|| Path::new("."))
        };
        let probe_result = probe_destination(probe_dir).await;
        let result = match probe_result {
            Err(err) => Err(err),
            // Destinations that reject metadata updates (for example
            // mapped-owner SMB/NFS mounts) cannot use rsync reliably: it
            // fails setting times/permissions after file data has already
            // been streamed to a temporary file. The internal engine
            // treats metadata as best-effort, so prefer it there.
            Ok(DestinationProbe::MetadataUnsupported) => {
                task.set_running(Some("internal"));
                run_internal(task, &src, &dst, is_dir).await
            }
            Ok(DestinationProbe::MetadataSupported) if use_rsync => {
                task.set_running(Some("rsync"));
                match run_rsync(task, &src, &dst, is_dir).await {
                    Ok(()) => Ok(()),
                    Err(err) if is_unsupported_option(&err) => {
                        task.set_engine(Some("internal"));
                        run_internal(task, &src, &dst, is_dir).await
                    }
                    Err(err) => Err(err),
                }
            }
            Ok(DestinationProbe::MetadataSupported) => {
                task.set_running(Some("internal"));
                run_internal(task, &src, &dst, is_dir).await
            }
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

fn percent_of(done: u64, total: u64) -> Option<u8> {
    done.min(total)
        .saturating_mul(100)
        .checked_div(total)
        .map(|value| value as u8)
}

pub(crate) fn is_cross_device(err: &std::io::Error) -> bool {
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

pub(super) fn canceled() -> anyhow::Error {
    anyhow!("canceled")
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or_default()
}
