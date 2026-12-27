# duck-fs

[![CI](https://github.com/vanduc1102/duck-fs/actions/workflows/ci.yaml/badge.svg)](https://github.com/vanduc1102/duck-fs/actions/workflows/ci.yaml)
[![Release](https://img.shields.io/github/v/release/vanduc1102/duck-fs?sort=semver)](https://github.com/vanduc1102/duck-fs/releases/latest)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

duck-fs is a fast, self-contained file server written in Rust. It serves static
files and folders through a modern web UI or WebDAV, with uploads, search,
fine-grained access control, expiring share links, background copy/move tasks,
and a single binary you can run almost anywhere.

## Screenshots

<table>
  <tr>
    <td align="center"><img src="docs/screenshots/main-view.jpg" width="280" alt="duck-fs folder view with list layout and action icons"><br><sub>Folder view</sub></td>
    <td align="center"><img src="docs/screenshots/paste-conflicts.jpg" width="280" alt="duck-fs paste conflict resolution dialog"><br><sub>Paste conflict resolution</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/task-status-bar.jpg" width="280" alt="duck-fs folder view with background task status bar"><br><sub>Background task status bar</sub></td>
    <td align="center"><img src="docs/screenshots/background-tasks-panel.jpg" width="280" alt="duck-fs background tasks panel"><br><sub>Background tasks panel</sub></td>
  </tr>
</table>

## Features

- **Web UI** — list and grid views, light/dark themes, responsive layout,
  multi-select, context menus, rename (including regex bulk rename), text
  editor/viewer with syntax highlighting, item information modal, paste
  conflict policies, background task panel, temporary-file cleanup, an About
  dialog with one-click self-upgrade, in-listing preview lightbox, Explorer-style
  keyboard shortcuts, drag-and-drop move, an opt-in trash panel, and a
  selection bucket with review modal.
- **File serving** — static files, directory listings, `index.html` / SPA
  fallbacks, byte ranges, resumable downloads, ETags and conditional requests,
  SHA-256 hashes, and folder downloads as zip, tar, and tar.gz archives, with
  gzip/Brotli compression for text responses.
- **Upload and manage** — drag-and-drop uploads, resumable uploads (`PUT` /
  `PATCH`), search with substring/glob/regex modes, result limits, and
  cancellation, create, edit, copy, move, delete, and an opt-in trash with
  restore and purge.
- **Access control** — per-path read-only/read-write rules, Basic and Digest
  authentication, SHA-512 hashed passwords, symlink-aware authorization, and
  expiring read-only share links.
- **WebDAV** — `OPTIONS`, `PROPFIND`, `PROPPATCH`, `MKCOL`, `COPY`, `MOVE`,
  `LOCK` / `UNLOCK` with lock enforcement, `PUT`, and `DELETE`.
- **Background tasks** — copy and move tasks with progress, cancellation,
  conflict policies, optional `rsync`, and Server-Sent Events updates.
- **Observability and operations** — Prometheus metrics endpoint, graceful
  shutdown, connection and upload limits, SIGHUP configuration reload, and
  self-update.
- **Deployment** — Linux, macOS, and Windows binaries, TLS/HTTPS, Unix sockets,
  path prefixes, CORS, configurable HTTP logs, YAML config files, environment
  variables, and shell completions.

> Security behavior and known limitations are documented in
> [SECURITY.md](SECURITY.md).

## Install

Prebuilt binaries for Linux, macOS, and Windows are attached to every
[GitHub Release](https://github.com/vanduc1102/duck-fs/releases).

### Linux install script

Install the latest release to `/usr/local/bin`:

```sh
curl -fsSL https://raw.githubusercontent.com/vanduc1102/duck-fs/main/scripts/install-linux.sh | sudo bash
```

See the [Linux installation guide](docs/linux-install.md) for specific
versions, custom install directories, systemd, mounted shares, and
self-upgrade permissions.

### Build from source

Requires Rust and a C compiler. `rsync` is optional and speeds up background
copy/move tasks when available.

```sh
cargo install --git https://github.com/vanduc1102/duck-fs --locked --force
```

### Install from crates.io

Once published, you can install the latest release with Cargo:

```sh
cargo install duck-fs --locked
```

### Run with Docker

A container image is published to GitHub Container Registry:

```sh
docker run --rm -p 8080:8080 ghcr.io/vanduc1102/duck-fs:latest /data
```

Mount a host directory to `/data` and add flags as needed, for example:

```sh
docker run --rm -p 8080:8080 -v "$PWD:/data" ghcr.io/vanduc1102/duck-fs:latest -A /data
```

### Download a binary

Download the archive for your platform from
[GitHub Releases](https://github.com/vanduc1102/duck-fs/releases), extract it,
and add `duck-fs` to your `PATH`. Archives are named
`duck-fs-<tag>-<target>.tar.gz` (`.zip` on Windows), for example
`duck-fs-v1.0.31-x86_64-unknown-linux-musl.tar.gz`.

### Container

No prebuilt Docker image is currently published. The repository includes
[`Dockerfile`](Dockerfile) and [`Dockerfile-release`](Dockerfile-release) if you
want to build a container image yourself.

> No crates.io package or Homebrew formula is published at this time. Use the
> release binaries, the Linux installer, or build from source.

## Quick start

```sh
duck-fs
# serves the current directory on port 5000 (read-only)
```

Enable every operation (uploads, deletes, search, symlink following, folder
archives, and hashes) on a directory:

```sh
duck-fs -A /path/to/share
```

Require an account with read-write access everywhere:

```sh
duck-fs -A -a 'admin:secret@/:rw'
```

Serve on all interfaces with HTTPS:

```sh
duck-fs -b 0.0.0.0 -p 8443 --tls-cert cert.pem --tls-key key.pem /path/to/share
```

See [docs/usage.md](docs/usage.md) for all CLI flags, access-control syntax,
environment variables, configuration files, and log formats.

## HTTP API at a glance

The examples below assume the relevant `--allow-*` flags (for example
`duck-fs -A`); the task and share-link examples also assume an `admin` account
from `--auth 'admin:secret@/:rw'`.

```sh
# Download a file
curl http://127.0.0.1:5000/report.pdf -o report.pdf

# Upload a file
curl -T report.pdf http://127.0.0.1:5000/uploads/report.pdf

# Download a folder as a zip archive
curl -o photos.zip 'http://127.0.0.1:5000/photos?zip'

# Search file names
curl 'http://127.0.0.1:5000/?q=report&simple'

# Health check
curl http://127.0.0.1:5000/__duck-fs__/health
```

Start a background copy task:

```sh
curl -u admin:secret -X POST http://127.0.0.1:5000/__duck-fs__/tasks \
  -H 'Content-Type: application/json' \
  -d '{"action":"copy","source":"/photos","destination":"/backup/photos"}'
```

Create a read-only share link that expires after 3 days:

```sh
token=$(curl -s -u admin:secret 'http://127.0.0.1:5000/photos/photo.jpg?tokengen')
curl "http://127.0.0.1:5000/photos/photo.jpg?token=$token"
```

See [docs/api.md](docs/api.md) for the complete HTTP API, WebDAV support,
resumable uploads, background tasks, cleanup, share tokens, update endpoints,
and error codes.

## Documentation

| Document | Contents |
| --- | --- |
| [docs/usage.md](docs/usage.md) | CLI reference, examples, access control, hidden paths, log formats, environment variables, configuration file, custom UI |
| [docs/api.md](docs/api.md) | HTTP API, WebDAV, background tasks, cleanup, share links, health/version/upgrade endpoints, error codes |
| [docs/linux-install.md](docs/linux-install.md) | Linux installation, systemd service, network shares, updates |
| [docs/releasing.md](docs/releasing.md) | Release and publishing process |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Development setup, checks, and contribution workflow |
| [SECURITY.md](SECURITY.md) | Security policy, supported versions, and known limitations |
| [CHANGELOG.md](CHANGELOG.md) | Release history |
| [AGENTS.md](AGENTS.md) | Repository conventions and contributor workflow for coding agents |

## Local development server

Run the server from the repository root:

```sh
cargo run -- . -b 127.0.0.1 -p 8080 -A --trash
```

- `.` serves the current directory.
- `-A` enables all operations (uploads, deletes, search, archives, hashes).
- `--trash` enables the trash panel.
- `-p 8080` sets the port (default is `5000`).

Or use the already-built binary:

```sh
./target/debug/duck-fs . -b 127.0.0.1 -p 8080 -A --trash
```

## Development

Install Rust components and run all local quality checks:

```sh
rustup component add rustfmt clippy
scripts/check.sh
```

`scripts/check.sh` runs:

- `cargo fmt --all --check`
- `cargo clippy --locked --all --all-targets --all-features -- -D warnings`
- `cargo test --locked --all --all-features`

Formatting and lint configuration lives in `rustfmt.toml`, `clippy.toml`,
`.editorconfig`, and the `[lints]` section of `Cargo.toml`. CI runs the same
checks on Linux, macOS, and Windows. See [CONTRIBUTING.md](CONTRIBUTING.md) for
the full workflow.

## License

Copyright (c) 2022-2026 duck-fs developers.

duck-fs is available under the terms of either the MIT License or the Apache
License 2.0, at your option.

See [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE) for details.
