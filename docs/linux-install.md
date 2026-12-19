# Linux Installation Guide

Duck-fs can be installed on Linux either from a prebuilt GitHub release binary or by compiling directly from the public GitHub repository.

> The current UI/feature work is on the `improve-ui` branch. The `main` branch may be older until `improve-ui` is merged.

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
curl -fsSL https://raw.githubusercontent.com/vanduc1102/duck-fs/improve-ui/scripts/install-linux.sh | sudo bash
```

Install a specific release or directory:

```sh
curl -fsSL https://raw.githubusercontent.com/vanduc1102/duck-fs/improve-ui/scripts/install-linux.sh \
  | sudo bash -s -- --version v1.0.2
```

```sh
curl -fsSL https://raw.githubusercontent.com/vanduc1102/duck-fs/improve-ui/scripts/install-linux.sh \
  | bash -s -- --dir "$HOME/.local/bin"
```

Or download and inspect the script first:

```sh
curl -fsSL -o install-linux.sh \
  https://raw.githubusercontent.com/vanduc1102/duck-fs/improve-ui/scripts/install-linux.sh
chmod +x install-linux.sh
./install-linux.sh
```

### Manual download

Choose the target matching your architecture. This example is for ARM64:

```sh
VERSION=v1.0.2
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
> git tag v1.0.2
> git push origin v1.0.2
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
  --branch improve-ui \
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
  --branch improve-ui \
  --locked \
  --force
```

### Build from a downloaded source archive

If `git` is unavailable on the server:

```sh
curl -fL https://github.com/vanduc1102/duck-fs/archive/refs/heads/improve-ui.tar.gz | tar -xz
cd duck-fs-improve-ui
cargo install --path . --locked --force
```

After `improve-ui` is merged into `main`, the branch flag is no longer needed:

```sh
cargo install --git https://github.com/vanduc1102/duck-fs --locked --force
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
sudo mkdir -p /etc/duck-fs /srv/duck-fs
sudo chown duck-fs:duck-fs /srv/duck-fs
```

Place the files you want to serve in `/srv/duck-fs`, or change `serve-path` and `ReadWritePaths` below to match your own directory.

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

Replace `change-this-password` before exposing the server. Use `-A` / `allow-all: true` only if you really want unauthenticated read-write access. See the [configuration file](../README.md#configuration-file) docs for all options.

### 3. Create the systemd service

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
ExecStart=/usr/local/bin/duck-fs --config /etc/duck-fs/config.yaml
Restart=on-failure
RestartSec=5
NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/srv/duck-fs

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

## Update / reinstall

```sh
cargo install \
  --git https://github.com/vanduc1102/duck-fs \
  --branch improve-ui \
  --locked \
  --force
```

Or run the binary installer again to fetch the latest release.
