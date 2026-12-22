//! Graceful shutdown support.
//!
//! Connections are tracked with a counter so the process can wait for
//! in-flight requests after a shutdown signal instead of cutting downloads,
//! uploads and archive streams off. A timeout bounds the wait.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::Notify;

/// Counts the connections currently being served.
///
/// Every spawned connection task owns a [`ConnectionGuard`]; when the last
/// guard is dropped, waiters of [`ConnectionTracker::wait_idle`] are woken.
#[derive(Debug, Default)]
pub struct ConnectionTracker {
    active: AtomicUsize,
    idle: Notify,
}

impl ConnectionTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register one more in-flight connection.
    pub fn track(self: &Arc<Self>) -> ConnectionGuard {
        self.active.fetch_add(1, Ordering::SeqCst);
        ConnectionGuard {
            tracker: self.clone(),
        }
    }

    /// Number of connections currently being served.
    pub fn active(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }

    /// Resolve once every tracked connection has finished.
    pub async fn wait_idle(&self) {
        loop {
            let notified = self.idle.notified();
            tokio::pin!(notified);
            // Register before checking the counter, otherwise a guard dropped
            // between the check and the await would leave us waiting forever.
            notified.as_mut().enable();
            if self.active() == 0 {
                return;
            }
            notified.await;
        }
    }
}

/// Keeps a connection counted until it is dropped.
#[derive(Debug)]
pub struct ConnectionGuard {
    tracker: Arc<ConnectionTracker>,
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        if self.tracker.active.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.tracker.idle.notify_waiters();
        }
    }
}

/// Resolve on Ctrl+C, or on SIGTERM on Unix (systemd, Docker and friends send
/// SIGTERM to ask a service to stop).
pub async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut terminate = match signal(SignalKind::terminate()) {
            Ok(terminate) => Some(terminate),
            Err(err) => {
                error!("Failed to install SIGTERM handler, {err}");
                None
            }
        };
        tokio::select! {
            ret = tokio::signal::ctrl_c() => {
                if let Err(err) = ret {
                    error!("Failed to install CTRL+C signal handler, {err}");
                }
            }
            _ = async {
                match terminate.as_mut() {
                    Some(terminate) => {
                        terminate.recv().await;
                    }
                    // No SIGTERM handler: wait forever so ctrl_c decides.
                    None => std::future::pending::<()>().await,
                }
            } => {}
        }
    }
    #[cfg(not(unix))]
    {
        if let Err(err) = tokio::signal::ctrl_c().await {
            error!("Failed to install CTRL+C signal handler, {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn wait_idle_returns_immediately_without_connections() {
        let tracker = ConnectionTracker::new();
        tracker.wait_idle().await;
    }

    #[tokio::test]
    async fn wait_idle_waits_for_every_guard() {
        let tracker = Arc::new(ConnectionTracker::new());
        let first = tracker.track();
        let second = tracker.track();
        assert_eq!(tracker.active(), 2);

        let waiting = {
            let tracker = tracker.clone();
            tokio::spawn(async move { tracker.wait_idle().await })
        };
        drop(first);
        assert_eq!(tracker.active(), 1);
        drop(second);
        waiting.await.unwrap();
        assert_eq!(tracker.active(), 0);
    }

    #[tokio::test]
    async fn wait_idle_stays_pending_while_connection_is_open() {
        let tracker = Arc::new(ConnectionTracker::new());
        let guard = tracker.track();
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(20), tracker.wait_idle())
                .await
                .is_err()
        );
        drop(guard);
        tracker.wait_idle().await;
    }
}
