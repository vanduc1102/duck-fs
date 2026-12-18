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
  | sudo bash -s -- --version v0.47.1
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
VERSION=v0.47.1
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
> git tag v0.47.1
> git push origin v0.47.1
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

## Update / reinstall

```sh
cargo install \
  --git https://github.com/vanduc1102/duck-fs \
  --branch improve-ui \
  --locked \
  --force
```

Or run the binary installer again to fetch the latest release.
