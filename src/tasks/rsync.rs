use super::*;

const CANCEL_POLL: Duration = Duration::from_millis(250);

/// Whether this rsync understands `--info=progress2` (rsync 3+).
pub(super) fn detect_rsync() -> bool {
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

/// Outcome of probing the effective destination directory before a
/// transfer starts.
pub(super) enum DestinationProbe {
    /// Entries can be created and metadata updates succeed.
    MetadataSupported,
    /// Entries can be created, but metadata updates (times/permissions)
    /// are rejected — for example on mounts presenting a mapped owner
    /// different from this process. Transfers must avoid metadata.
    MetadataUnsupported,
}

/// Verify the effective destination directory accepts new entries by
/// creating and removing a temporary subdirectory containing a file. This
/// mirrors what a transfer needs (create directories, create temp files)
/// and fails fast on unwritable destinations. Also checks whether metadata
/// updates (file times/permissions, directory permissions) are accepted,
/// so destinations that reject them can use the metadata-tolerant internal
/// engine instead of failing after data has been streamed.
pub(super) async fn probe_destination(dir: &Path) -> Result<DestinationProbe> {
    let unique = format!(
        "{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or_default()
    );
    let probe_dir = dir.join(format!(".duckfs-probe-{unique}"));
    let probe_file = probe_dir.join("probe");
    let created = match tokio::fs::create_dir(&probe_dir).await {
        Ok(()) => tokio::fs::File::create(&probe_file)
            .await
            .map_err(anyhow::Error::from),
        Err(err) => Err(err.into()),
    };
    let file = match created {
        Ok(file) => file,
        Err(err) => {
            let _ = tokio::fs::remove_file(&probe_file).await;
            let _ = tokio::fs::remove_dir(&probe_dir).await;
            return Err(err).with_context(|| {
                format!("destination directory {} is not writable", dir.display())
            });
        }
    };
    let std_file = file.into_std().await;
    #[cfg(unix)]
    let metadata_ok = {
        use std::os::unix::fs::PermissionsExt;
        std_file.set_modified(SystemTime::now()).is_ok()
            && tokio::fs::set_permissions(&probe_file, std::fs::Permissions::from_mode(0o644))
                .await
                .is_ok()
            && tokio::fs::set_permissions(&probe_dir, std::fs::Permissions::from_mode(0o755))
                .await
                .is_ok()
    };
    #[cfg(not(unix))]
    let metadata_ok = std_file.set_modified(SystemTime::now()).is_ok();
    drop(std_file);
    let _ = tokio::fs::remove_file(&probe_file).await;
    let _ = tokio::fs::remove_dir(&probe_dir).await;
    Ok(if metadata_ok {
        DestinationProbe::MetadataSupported
    } else {
        DestinationProbe::MetadataUnsupported
    })
}

pub(super) async fn run_rsync(task: &Task, src: &Path, dst: &Path, is_dir: bool) -> Result<()> {
    let mut command = Command::new("rsync");
    // Transfer contents and symlinks only; preserve no metadata at all.
    // Setting owner/group, permissions, or even file times fails with EPERM
    // on filesystems that present a mapped owner different from this
    // process (for example SMB/NFS mounts) — and only after the receiver
    // has streamed the file data to a temporary file. The internal engine
    // already treats metadata updates as best-effort.
    command
        .arg("-rl")
        .arg("--no-owner")
        .arg("--no-group")
        .arg("--no-perms")
        .arg("--no-times")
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

pub(super) fn is_unsupported_option(err: &anyhow::Error) -> bool {
    let message = err.to_string();
    message.contains("unrecognized option") || message.contains("unknown option")
}
