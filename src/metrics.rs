//! Process metrics exposed in the Prometheus text exposition format.
//!
//! Counters are plain atomics with a fixed set of label values: HTTP methods
//! and status classes are mapped into bounded buckets so a client cannot grow
//! the metric cardinality by sending arbitrary methods or paths.

use crate::tasks::{TaskAction, TaskStatus};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// HTTP methods that get their own `method` label value; anything else is
/// reported as `other`.
const METHODS: [&str; 17] = [
    "GET",
    "HEAD",
    "POST",
    "PUT",
    "PATCH",
    "DELETE",
    "OPTIONS",
    "PROPFIND",
    "PROPPATCH",
    "MKCOL",
    "COPY",
    "MOVE",
    "LOCK",
    "UNLOCK",
    "CHECKAUTH",
    "LOGOUT",
    "other",
];

/// Buckets of the `status` label: the status class plus a catch-all.
const STATUS_CLASSES: [&str; 6] = ["1xx", "2xx", "3xx", "4xx", "5xx", "other"];

const OTHER_METHOD: usize = METHODS.len() - 1;
const OTHER_STATUS: usize = STATUS_CLASSES.len() - 1;

const TASK_STATUSES: [TaskStatus; 5] = [
    TaskStatus::Queued,
    TaskStatus::Running,
    TaskStatus::Completed,
    TaskStatus::Failed,
    TaskStatus::Canceled,
];

const TASK_ACTIONS: [TaskAction; 3] = [TaskAction::Copy, TaskAction::Move, TaskAction::Info];

/// Server-wide metrics shared by every connection.
pub struct Metrics {
    start: Instant,
    active_connections: AtomicU64,
    uploads_in_progress: AtomicU64,
    http_requests: [[AtomicU64; STATUS_CLASSES.len()]; METHODS.len()],
    http_response_bytes: AtomicU64,
}

impl Default for Metrics {
    fn default() -> Self {
        Self::new()
    }
}

impl Metrics {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            active_connections: AtomicU64::new(0),
            uploads_in_progress: AtomicU64::new(0),
            http_requests: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU64::new(0))),
            http_response_bytes: AtomicU64::new(0),
        }
    }

    pub fn connection_open(&self) {
        self.active_connections.fetch_add(1, Ordering::Relaxed);
    }

    pub fn connection_closed(&self) {
        self.active_connections.fetch_sub(1, Ordering::Relaxed);
    }

    /// Count an upload for as long as the returned guard lives.
    pub fn upload_started(&self) -> UploadGuard<'_> {
        self.uploads_in_progress.fetch_add(1, Ordering::Relaxed);
        UploadGuard {
            gauge: &self.uploads_in_progress,
        }
    }

    pub fn record_request(&self, method: &str, status: u16) {
        let method = method_index(method);
        let status = status_index(status);
        self.http_requests[method][status].fetch_add(1, Ordering::Relaxed);
    }

    pub fn add_response_bytes(&self, len: u64) {
        self.http_response_bytes.fetch_add(len, Ordering::Relaxed);
    }

    /// Render every metric family, including the current background tasks.
    pub fn render(&self, tasks: &[(TaskStatus, TaskAction)]) -> String {
        let mut out = String::new();

        write_family(
            &mut out,
            "duck_fs_build_info",
            "Build information about duck-fs.",
            "gauge",
        );
        out.push_str(&format!(
            "duck_fs_build_info{{version=\"{}\"}} 1\n",
            escape_label(env!("CARGO_PKG_VERSION"))
        ));

        write_family(
            &mut out,
            "duck_fs_uptime_seconds",
            "Seconds since duck-fs started.",
            "gauge",
        );
        out.push_str(&format!(
            "duck_fs_uptime_seconds {:.3}\n",
            self.start.elapsed().as_secs_f64()
        ));

        write_family(
            &mut out,
            "duck_fs_active_connections",
            "HTTP connections currently being served.",
            "gauge",
        );
        out.push_str(&format!(
            "duck_fs_active_connections {}\n",
            self.active_connections.load(Ordering::Relaxed)
        ));

        write_family(
            &mut out,
            "duck_fs_uploads_in_progress",
            "Uploads currently being written.",
            "gauge",
        );
        out.push_str(&format!(
            "duck_fs_uploads_in_progress {}\n",
            self.uploads_in_progress.load(Ordering::Relaxed)
        ));

        write_family(
            &mut out,
            "duck_fs_http_requests_total",
            "HTTP requests served, by method and status class.",
            "counter",
        );
        for (method, row) in METHODS.iter().zip(self.http_requests.iter()) {
            for (status_class, counter) in STATUS_CLASSES.iter().zip(row.iter()) {
                let count = counter.load(Ordering::Relaxed);
                if count > 0 {
                    out.push_str(&format!(
                        "duck_fs_http_requests_total{{method=\"{method}\",status=\"{status_class}\"}} {count}\n"
                    ));
                }
            }
        }

        write_family(
            &mut out,
            "duck_fs_http_response_bytes_total",
            "HTTP response body bytes sent.",
            "counter",
        );
        out.push_str(&format!(
            "duck_fs_http_response_bytes_total {}\n",
            self.http_response_bytes.load(Ordering::Relaxed)
        ));

        write_family(
            &mut out,
            "duck_fs_tasks",
            "Background tasks kept by the server, by status and action.",
            "gauge",
        );
        let mut counts = [[0u64; TASK_ACTIONS.len()]; TASK_STATUSES.len()];
        for (status, action) in tasks {
            let status = TASK_STATUSES
                .iter()
                .position(|v| v == status)
                .expect("all task statuses are listed");
            let action = TASK_ACTIONS
                .iter()
                .position(|v| v == action)
                .expect("all task actions are listed");
            counts[status][action] += 1;
        }
        for (status, row) in TASK_STATUSES.iter().zip(counts.iter()) {
            for (action, count) in TASK_ACTIONS.iter().zip(row.iter()) {
                out.push_str(&format!(
                    "duck_fs_tasks{{status=\"{}\",action=\"{}\"}} {count}\n",
                    status.as_str(),
                    action.as_str()
                ));
            }
        }

        out
    }
}

/// Decrements the upload gauge when the upload finishes or fails.
pub struct UploadGuard<'a> {
    gauge: &'a AtomicU64,
}

impl Drop for UploadGuard<'_> {
    fn drop(&mut self) {
        self.gauge.fetch_sub(1, Ordering::Relaxed);
    }
}

fn method_index(method: &str) -> usize {
    METHODS
        .iter()
        .position(|known| *known == method)
        .unwrap_or(OTHER_METHOD)
}

fn status_index(status: u16) -> usize {
    match (status / 100) as usize {
        class @ 1..=5 => class - 1,
        _ => OTHER_STATUS,
    }
}

fn write_family(out: &mut String, name: &str, help: &str, kind: &str) {
    out.push_str(&format!("# HELP {name} {help}\n# TYPE {name} {kind}\n"));
}

/// Escape a Prometheus label value (backslash, double quote, line feed).
fn escape_label(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_families_with_bounded_labels() {
        let metrics = Metrics::new();
        metrics.record_request("GET", 200);
        metrics.record_request("GET", 404);
        metrics.record_request("FROB", 500);
        metrics.add_response_bytes(123);

        let output = metrics.render(&[(TaskStatus::Running, TaskAction::Copy)]);

        assert!(output.contains(&format!(
            "duck_fs_build_info{{version=\"{}\"}} 1",
            env!("CARGO_PKG_VERSION")
        )));
        assert!(output.contains("duck_fs_uptime_seconds "));
        assert!(output.contains("duck_fs_active_connections 0"));
        assert!(output.contains("duck_fs_uploads_in_progress 0"));
        assert!(output.contains("duck_fs_http_requests_total{method=\"GET\",status=\"2xx\"} 1"));
        assert!(output.contains("duck_fs_http_requests_total{method=\"GET\",status=\"4xx\"} 1"));
        assert!(output.contains("duck_fs_http_requests_total{method=\"other\",status=\"5xx\"} 1"));
        assert!(!output.contains("FROB"));
        assert!(output.contains("duck_fs_http_response_bytes_total 123"));
        assert!(output.contains("duck_fs_tasks{status=\"running\",action=\"copy\"} 1"));
        assert!(output.contains("duck_fs_tasks{status=\"queued\",action=\"copy\"} 0"));
    }

    #[test]
    fn status_index_is_bounded() {
        assert_eq!(status_index(101), 0);
        assert_eq!(status_index(200), 1);
        assert_eq!(status_index(304), 2);
        assert_eq!(status_index(404), 3);
        assert_eq!(status_index(503), 4);
        assert_eq!(status_index(0), OTHER_STATUS);
        assert_eq!(status_index(700), OTHER_STATUS);
    }

    #[test]
    fn method_index_is_bounded() {
        assert_eq!(METHODS[method_index("GET")], "GET");
        assert_eq!(METHODS[method_index("PROPFIND")], "PROPFIND");
        assert_eq!(METHODS[method_index("FROB")], "other");
    }

    #[test]
    fn upload_guard_tracks_the_gauge() {
        let metrics = Metrics::new();
        {
            let _guard = metrics.upload_started();
            assert_eq!(metrics.uploads_in_progress.load(Ordering::Relaxed), 1);
        }
        assert_eq!(metrics.uploads_in_progress.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn label_values_are_escaped() {
        assert_eq!(escape_label("a\"b\\c\nd"), "a\\\"b\\\\c\\nd");
    }
}
