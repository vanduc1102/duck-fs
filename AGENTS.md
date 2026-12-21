# AGENTS.md — duck-fs

`duck-fs` is a Rust (edition 2021, Tokio/Hyper 1) static file server with
WebDAV, digest/token auth, background copy/move tasks, and a single-page
web UI embedded from `assets/`. It is a **binary crate**: `src/main.rs`
declares all modules; there is no `lib.rs`.

## Build, lint, test

Always finish code changes with the full check (fmt + clippy `-D warnings`
+ all tests, with `RUSTFLAGS=--deny warnings`):

```sh
scripts/check.sh          # cargo fmt --check, clippy --all-targets --all-features, cargo test
cargo test <name>         # run a subset while iterating
```

## Development workflow (mandatory)

Follow this flow for every feature or bug-fix change — do not skip
steps, and never implement on `main` directly:

1. **Check GitHub issues for duplicates first.** Before writing any
   code, search open *and* closed issues (plus PRs) with several keyword
   variants:

   ```sh
   gh issue list --state all --search "<keywords>"
   gh pr list --state all --search "<keywords>"
   ```

   If a matching ticket exists, reuse it: read the discussion, comment
   with the implementation plan, and work against that ticket. Never
   create a duplicate.
2. **Create a new ticket only if none exists.** Open a GitHub issue
   (`gh issue create`) following the templates in
   `.github/ISSUE_TEMPLATE/` (feature: *Specific Demand* /
   *Implement Suggestion*; bug: *Problem* / *Configuration* / *Log* /
   *Environment*). The issue number (e.g. `#42`) is the **ticket code**
   used in every step below.
3. **Branch with the ticket code**, from an up-to-date `main`:
   `git switch -c feat/#42-short-slug` (`fix/#42-…` for bugs).
4. **Implement and verify** per *Build, lint, test* above;
   `scripts/check.sh` must pass before committing.
5. **Commit with the ticket code**: conventional prefix plus the
   ticket in the subject, e.g. `feat(tasks): add retry (#42)`, and
   `Closes #42` in the commit/PR body where it completes the ticket.
6. **Open a PR carrying the ticket code**: title includes `(#42)`,
   body contains `Closes #42`, a summary of the change, and the test
   report (`scripts/check.sh` result). Merge only with CI
   (`.github/workflows/ci.yaml`) green; merging auto-closes the ticket.
7. **Release in batches, never per ticket.** When a set of ticket PRs
   is merged and ready, cut *one* release including all of them,
   exactly as in `docs/releasing.md`: `scripts/bump-version.sh X.Y.Z`,
   edit the generated `CHANGELOG.md` entry to list the included
   tickets, run `scripts/check.sh`, commit `chore: release vX.Y.Z`,
   then `git tag vX.Y.Z` and push branch + tag (the
   `release.yaml` workflow builds and publishes).

Exception: if the user explicitly asks for a direct commit/push to
`main`, follow that instruction instead — but still reference the
ticket code in the commit if one exists.

## Layout

Flat modules in `src/` unless noted. Keep files under ~800 lines; split a
module into a directory (`foo/mod.rs` + submodules) when it grows past
that, and re-export the public items from `mod.rs` so paths like
`crate::auth::AccessPaths` stay stable.

| Module | Responsibility |
| --- | --- |
| `main.rs` | CLI entry: parse args, bind TCP/Unix/TLS listeners, spawn `Server` per connection (`serve`, `handle_stream`) |
| `args.rs` | `Args` struct, clap definition (`build_cli`), config-file deserialization |
| `server/mod.rs` | `Server` struct, `init`/`call`, and `handle()` — the request dispatch; listing data types (`PathItem`, `IndexData`) |
| `server/files.rs` | File serving and mutation: internal assets, send/edit files, upload, delete, hash, tokengen |
| `server/listing.rs` | Directory listing, search, zip download, SPA/index rendering, `list_dir`/`to_pathitem` |
| `server/webdav.rs` | WebDAV: PROPFIND/MKCOL/COPY/MOVE/LOCK/PROPPATCH, destination parsing |
| `server/tasks_api.rs` | HTTP API for `__duck-fs__/tasks` + self-update endpoints, cleanup endpoint |
| `server/paths.rs` | Path resolution/containment helpers shared by handlers (symlink guards, `resolve_path`) |
| `server/helpers.rs` | Shared handler helpers: JSON responses, cache/precondition checks, zip writing |
| `auth/mod.rs` | `AccessControl`: rule parsing, `guard()` (auth + permission per request), token issue/verify |
| `auth/access.rs` | `AccessPaths` permission tree, `EntryAccess`/`AccessPerm` |
| `auth/digest.rs` | Digest auth: challenge (`www_authenticate`), verification, nonce/replay protection |
| `auth/path_resolve.rs` | Resolve request paths through symlinks to a root-relative target |
| `auth/tests.rs` | Unit tests for the auth modules above |
| `tasks/mod.rs` | Task types, `TaskManager` (create/list/cancel, concurrency cap), `Task::run` dispatch |
| `tasks/copy.rs` | Internal copy/move engine and recursive source scanning used by `Info` tasks |
| `tasks/rsync.rs` | External `rsync` engine (preferred when supported) and destination probing |
| `update.rs` | Self-update from GitHub releases |
| `utils.rs`, `http_utils.rs` | URI/range/path utilities, request/response body helpers |
| `error.rs`, `logger.rs`, `http_logger.rs`, `noscript.rs` | Error codes, logging setup, per-request HTTP logging, no-JS fallback page |

### Conventions that matter when editing

- **Module visibility:** parent modules (`server/mod.rs`, `auth/mod.rs`,
  `tasks/mod.rs`) hold the shared imports and types; submodules start with
  `use super::*;` (plus `use super::helpers::*;` in `server/*`). Items
  shared between sibling submodules are `pub(super)`. Private items of a
  parent module are visible to its submodules — don't widen to `pub`.
- **Embedded assets:** `server/mod.rs` does
  `include_str!("../../assets/index.html")`; keep the `../../` depth.
- **Errors:** `anyhow::Result` internally; HTTP failures are written to the
  response via `DuckFsErrorCode` (see `error.rs`) rather than propagated.
  `todo!`/`dbg!`/`unimplemented!` and undocumented `unsafe` are denied by
  clippy config in `Cargo.toml` — don't add them.
- **Request flow:** `main.rs` → `Server::call` (logging/CORS) →
  `Server::handle` in `server/mod.rs` (dispatch by path/method to the
  `handle_*` methods in the `server/*` submodules). Auth runs inside
  `handle` via `AccessControl::guard` before most handlers.

## Tests

- Unit tests live in `#[cfg(test)]` modules inside the owning file
  (`args.rs`, `auth/tests.rs`, `utils.rs`, `error.rs`, `update.rs`).
- Integration tests are one file per feature in `tests/` (`http.rs`,
  `webdav.rs`, `auth.rs`, `tasks.rs`, …). They spawn the real binary:
  use `#[fixture] fn server(...)` from `tests/fixtures.rs` (tempdir +
  reserved port + `TestServer`) instead of hand-rolling processes/ports.
- Add integration coverage next to the closest existing test file when
  changing handler behaviour; run `cargo test --test <file>` first, then
  `scripts/check.sh`.
