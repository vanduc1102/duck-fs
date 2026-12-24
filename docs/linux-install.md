# Linux Installation Guide

Duck-fs can be installed on Linux either from a prebuilt GitHub release binary or by compiling directly from the public GitHub repository.

## Check your architecture

```sh
uname -m
```

Prebuilt targets:

| `uname -m` | Release target |
| --- | --- |
| `aarch64` / `arm64` | `aarch64-unknown-linux-musl` |
| `armv7l` / `armv7*` | `armv7-unknown-linux-musleabihf` |
| `armv6l` / `armv6*` | `arm-unknown-linux-musleabihf` |
| `x86_64` / `amd64` | `x86_64-unknown-linux-musl` |

ARM64 (`aarch64`) is verified for this project.

## Option 1: Download the prebuilt binary from GitHub

Prebuilt binaries are attached to GitHub Releases by the release workflow.

### Automated installer

The installer detects your Linux architecture, downloads the latest release, and installs it to `/usr/local/bin`:

```sh
curl -fsSL https://raw.githubusercontent.com/vanduc1102/duck-fs/main/scripts/install-linux.sh | sudo bash
```

Install a specific release or directory:

```sh
curl -fsSL https://raw.githubusercontent.com/vanduc1102/duck-fs/main/scripts/install-linux.sh \
  | sudo bash -s -- --version v1.0.26
```

```sh
curl -fsSL https://raw.githubusercontent.com/vanduc1102/duck-fs/main/scripts/install-linux.sh \
  | bash -s -- --dir "$HOME/.local/bin"
```

Or download and inspect the script first:

```sh
curl -fsSL -o install-linux.sh \
  https://raw.githubusercontent.com/vanduc1102/duck-fs/main/scripts/install-linux.sh
chmod +x install-linux.sh
./install-linux.sh
```

### Manual download

Choose the target matching your architecture. This example is for ARM64:

```sh
VERSION=v1.0.26
TARGET=aarch64-unknown-linux-musl

curl -fLO "https://github.com/vanduc1102/duck-fs/releases/download/${VERSION}/duck-fs-${VERSION}-${TARGET}.tar.gz"
tar -xzf "duck-fs-${VERSION}-${TARGET}.tar.gz"
sudo install -m 0755 duck-fs /usr/local/bin/duck-fs
duck-fs --version
```

The release assets are named:

```text
duck-fs-<version>-<target>.tar.gz
```

> If no release has been published yet, the release download will fail. Use Option 2 below, or as a maintainer publish a version tag to trigger the GitHub release workflow:
>
> ```sh
> git tag v1.0.26
> git push origin v1.0.26
> ```

## Option 2: Build and install directly from GitHub

This works without a published crate or release binary. The server needs Rust and a C compiler (used by the TLS dependency).

### Debian / Ubuntu

```sh
sudo apt update
sudo apt install -y build-essential git curl

# Optional: faster background copy/move with progress
sudo apt install -y rsync

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
source "$HOME/.cargo/env"

cargo install \
  --git https://github.com/vanduc1102/duck-fs \
  --locked \
  --force

export PATH="$HOME/.cargo/bin:$PATH"
duck-fs --version
```

### Alpine Linux

```sh
sudo apk add --no-cache build-base git cargo rust
cargo install \
  --git https://github.com/vanduc1102/duck-fs \
  --locked \
  --force
```

### Build from a downloaded source archive

If `git` is unavailable on the server:

```sh
curl -fL https://github.com/vanduc1102/duck-fs/archive/refs/heads/main.tar.gz | tar -xz
cd duck-fs-main
cargo install --path . --locked --force
```

## Verify and run

```sh
duck-fs --version
duck-fs -A -b 0.0.0.0 -p 8080 /path/to/share
```

Add `~/.cargo/bin` to your shell profile if `duck-fs` is not found after a fresh login:

```sh
echo 'export PATH="$HOME/.cargo/bin:$PATH"' >> ~/.bashrc
source ~/.bashrc
```

## Run as a daemon (systemd)

On a Linux server with systemd, run duck-fs as a dedicated unprivileged service so it starts at boot and restarts automatically after failures.

### 1. Create the service user and data directory

```sh
sudo useradd --system --user-group --no-create-home --shell /usr/sbin/nologin duck-fs
sudo mkdir -p /etc/duck-fs /srv/duck-fs /opt/duck-fs
sudo chown duck-fs:duck-fs /srv/duck-fs /opt/duck-fs
```

Place the files you want to serve in `/srv/duck-fs`, or change `serve-path` and `ReadWritePaths` below to match your own directory. `/opt/duck-fs` holds the real binary so the in-app self-upgrade can replace it.

### 2. Create the configuration file

```sh
sudo tee /etc/duck-fs/config.yaml >/dev/null <<'EOF'
serve-path: /srv/duck-fs
bind: 0.0.0.0
port: 8080
auth:
  - "admin:change-this-password@/:rw"
allow-upload: true
allow-delete: true
allow-search: true
EOF
sudo chown root:duck-fs /etc/duck-fs/config.yaml
sudo chmod 0640 /etc/duck-fs/config.yaml
```

Replace `change-this-password` before exposing the server. Use `-A` / `allow-all: true` only if you really want unauthenticated read-write access. See the [configuration reference](usage.md#configuration-file) and [usage guide](usage.md) for all options.

### 3. Create the systemd service

Install the binary in the service user's directory and link it into `PATH`:

```sh
# Skip the copy if duck-fs already runs from /opt/duck-fs/duck-fs.
BIN="$(readlink -f "$(command -v duck-fs)")"
if [ "$BIN" != /opt/duck-fs/duck-fs ]; then
  sudo install -m 0755 "$BIN" /opt/duck-fs/duck-fs
  sudo chown duck-fs:duck-fs /opt/duck-fs/duck-fs
fi
sudo ln -sfn /opt/duck-fs/duck-fs /usr/local/bin/duck-fs
```

```sh
sudo tee /etc/systemd/system/duck-fs.service >/dev/null <<'EOF'
[Unit]
Description=duck-fs file server
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=duck-fs
Group=duck-fs
WorkingDirectory=/srv/duck-fs
ExecStart=/opt/duck-fs/duck-fs --config /etc/duck-fs/config.yaml
Restart=on-failure
RestartSec=5
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/opt/duck-fs /srv/duck-fs

[Install]
WantedBy=multi-user.target
EOF
```

A copy of this unit file is also available at [`scripts/duck-fs.service`](../scripts/duck-fs.service). If you serve a different directory, update both `serve-path` in the config and `ReadWritePaths` in the unit file, and set `WorkingDirectory` if needed.

### 4. Start and enable the service

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now duck-fs
sudo systemctl status duck-fs
```

Check the health endpoint and follow logs:

```sh
curl http://127.0.0.1:8080/__duck-fs__/health
journalctl -u duck-fs -f
```

To expose the port, allow it in your firewall, for example:

```sh
sudo ufw allow 8080/tcp
# or
sudo firewall-cmd --permanent --add-port=8080/tcp && sudo firewall-cmd --reload
```

### Manage the service

```sh
sudo systemctl restart duck-fs   # restart after config or binary changes
sudo systemctl stop duck-fs      # stop
sudo systemctl disable duck-fs   # disable at boot
```

To update the binary, reinstall it with the installer or `cargo install`, then run `sudo systemctl restart duck-fs`.

### Serving a mounted shared folder

If duck-fs should serve a shared folder mounted at, for example, `/mnt/shared`, update the config and unit file to use that mount point:

1. Set `serve-path: /mnt/shared` in `/etc/duck-fs/config.yaml`.
2. Make sure the share is mounted at boot with `_netdev` in `/etc/fstab`. For example:

```text
# SMB/CIFS
//server/share /mnt/shared cifs credentials=/etc/duck-fs/smb.credentials,uid=duck-fs,gid=duck-fs,file_mode=0660,dir_mode=0770,_netdev,nofail 0 0

# NFS
server:/export/share /mnt/shared nfs4 _netdev,nofail 0 0
```

Keep `/etc/duck-fs/smb.credentials` owned by root with mode `0600`. Prefer mounting under `/mnt` or `/srv`; `ProtectHome=true` blocks paths under `/home`, `/root`, and `/run/user`.

3. Update the systemd unit so it waits for the mount and allows writes to that path:

```ini
[Unit]
Description=duck-fs file server
After=network-online.target remote-fs.target
Wants=network-online.target remote-fs.target
RequiresMountsFor=/mnt/shared

[Service]
Type=simple
User=duck-fs
Group=duck-fs
WorkingDirectory=/mnt/shared
ExecStart=/opt/duck-fs/duck-fs --config /etc/duck-fs/config.yaml
Restart=on-failure
RestartSec=5
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/opt/duck-fs /mnt/shared
# Optional: grant access through a local supplementary group.
# SupplementaryGroups=shared

[Install]
WantedBy=multi-user.target
```

`ReadWritePaths` must contain the actual share mount point; under `ProtectSystem=strict`, duck-fs cannot write anywhere else. Keep `/opt/duck-fs` in the list so the in-app self-upgrade can still replace the binary. If the share should be read-only, use `ReadOnlyPaths=/mnt/shared` instead and disable uploads/deletes in the config.

4. Grant the `duck-fs` user access to the share. On a local filesystem or SMB/CIFS mount this can be done with the `uid=`/`gid=` mount options above. For a group-based share, add the service user to the group and make sure the share is readable/writable by that group:

```sh
sudo usermod -aG shared duck-fs
sudo chgrp shared /mnt/shared
sudo chmod 2775 /mnt/shared
```

For NFS, UID/GID mapping must also allow `duck-fs` to access the exported files (matching UID/GID or server-side identity mapping).

5. Verify the mount before starting the service, then restart it:

```sh
findmnt /mnt/shared
sudo systemctl daemon-reload
sudo systemctl restart duck-fs
```

`RequiresMountsFor=/mnt/shared` makes systemd wait for the mount and bind the service to it, avoiding the service serving an empty directory before the network share is mounted.

## Update / reinstall

From the web UI, open the **About** modal (info icon in the topbar) and click **Upgrade to vX.Y.Z**. This downloads the latest platform release, replaces the binary on disk, and asks you to restart duck-fs.

### Binary installer

```sh
curl -fsSL https://raw.githubusercontent.com/vanduc1102/duck-fs/main/scripts/install-linux.sh | sudo bash
sudo systemctl restart duck-fs   # if running as a systemd service
```

### Cargo

```sh
cargo install \
  --git https://github.com/vanduc1102/duck-fs \
  --locked \
  --force
```

### Self-upgrade permissions

The quick-start unit is already upgrade-ready: the real binary lives in `/opt/duck-fs`, owned by the `duck-fs` user, and `/usr/local/bin/duck-fs` links to it. The in-app upgrade replaces the running binary, so the service user needs write access to that directory. With `NoNewPrivileges=true` and `ProtectSystem=strict`, elevation cannot prompt for a password, so the binary directory must be writable by `duck-fs` and listed in `ReadWritePaths`.

If you keep the binary somewhere else, make that directory writable by the service user and add it to the unit, for example:

```ini
ExecStart=/opt/duck-fs/duck-fs --config /etc/duck-fs/config.yaml
ReadWritePaths=/opt/duck-fs /srv/duck-fs
```

Reload and restart the service:

```sh
sudo systemctl daemon-reload
sudo systemctl restart duck-fs
```

Docker images should be updated by pulling a newer image tag instead of upgrading inside the container.
