# HTTP API

duck-fs exposes a plain HTTP API for file management, search, archives,
WebDAV, background tasks, cleanup, share links, and updates. All examples use
`http://127.0.0.1:5000` as the base URL.

Paths are relative to the served root directory. When `--path-prefix /files` is
configured, prepend `/files` to every path and reserved endpoint below.

## Contents

- [Conventions](#conventions)
- [Authentication](#authentication)
- [Reading files and directories](#reading-files-and-directories)
- [Writing and managing files](#writing-and-managing-files)
- [WebDAV](#webdav)
- [Background task API](#background-task-api)
- [Cleanup API](#cleanup-api)
- [Share tokens](#share-tokens)
- [Health, version, and self-upgrade](#health-version-and-self-upgrade)
- [Error codes](#error-codes)

## Conventions

- **Reserved paths:** `__duck-fs__/health`, `__duck-fs__/version`,
  `__duck-fs__/upgrade`, `__duck-fs__/tasks`, and the versioned UI asset prefix
  `__duck-fs_v<version>__/` are handled by duck-fs itself. Avoid creating files
  or folders with these names in the served root.
- **Authentication:** Basic and Digest auth are supported; see
  [Authentication](#authentication).
- **Global feature flags:** Uploads require `--allow-upload`, deletes require
  `--allow-delete`, search requires `--allow-search`, folder archives require
  `--allow-archive`, `?hash` requires `--allow-hash`, and following symlinks
  outside the served root requires `--allow-symlink`. Access rules (`:rw`) can
  only narrow these permissions, never widen them. `--allow-all` / `-A` enables
  all six.
- **Conditional requests:** File responses include `ETag` and `Last-Modified`,
  and honor `If-Match`, `If-None-Match`, `If-Modified-Since`,
  `If-Unmodified-Since`, `If-Range`, and `Range` headers. A `304 Not Modified`
  response preserves the `ETag` and `Cache-Control` headers. Conditional
  headers are also checked on several mutating and WebDAV methods.
- **JSON:** JSON responses use `application/json`; some endpoints pretty-print
  and others return compact JSON.
- **Plain-text errors:** Error responses generated with `DuckFsErrorCode` use
  plain-text bodies and the `X-Duck-Fs-Error-Code` header; see
  [Error codes](#error-codes).

## Authentication

Without `--auth` rules, no credentials are required and global permission flags
alone decide what is allowed. With `--auth` rules, the server advertises both
Digest and Basic challenges; if any configured password starts with `$6$`,
only Basic is advertised, and Digest does not work for hashed-password
accounts.

```sh
curl --user user:pass http://127.0.0.1:5000/file          # Basic auth
curl --user user:pass --digest http://127.0.0.1:5000/file # Digest auth
```

Digest credentials are bound to the request target, and replayed nonces are
rejected; an expired nonce returns `401` with `stale=true` so clients can retry
without re-prompting. An anonymous rule (`@/`) allows unauthenticated access
where it applies. `OPTIONS` requests without credentials receive read-only
access. See [usage.md](usage.md#access-control) for rule syntax and hashed
passwords.

## Reading files and directories

### `GET` / `HEAD` a file

Returns the file contents with its detected `Content-Type` (including a
detected charset for text files) and `Content-Disposition: inline`. `HEAD`
returns headers only.

Byte ranges are supported for single and multiple ranges (`206 Partial
Content`, including `multipart/byteranges`). Resumable downloads work with
standard tooling:

```sh
curl -C- -o file http://127.0.0.1:5000/file
```

Query parameters on a file (`?json`, `?edit`, `?view`, and `?hash` are bare
flags and are checked in that order, before a normal download):

| Query | Behavior |
| --- | --- |
| `?hash` | Returns the file's lowercase hex SHA-256 digest as `text/html; charset=utf-8`. Requires `--allow-hash`; otherwise `403` with `hash-disabled`. |
| `?json` | Returns file metadata (`PathItem` JSON, pretty-printed): `path_type`, `name`, `mtime`, `size`, `etag`, `allow_upload`, `allow_delete`, `readonly_descendant`. |
| `?view` | Opens the built-in read-only viewer HTML page. |
| `?edit` | Opens the built-in editor HTML page. The embedded data marks a file `editable` only when it is at most 4 MiB and its first 1 KiB looks like text. |

### `GET` / `HEAD` a directory

Without query parameters, returns the embedded web UI listing. Directory
responses include `Cache-Control: no-cache`. Missing paths normally return
`404`; when uploads are enabled and the request path ends in `/`, an empty
listing with `dir_exists: false` is returned instead.

| Query | Behavior |
| --- | --- |
| `?simple` | Returns names only as HTML (`text/html; charset=utf-8`), one per line; names are HTML-escaped and directories end with `/`. |
| `?json` | Returns `IndexData` listing JSON (see below). |
| `?sort=name\|mtime\|size` | Sort entries; directories stay grouped before files in every sort order. The default is by name. |
| `?order=desc` | Reverse the order within each group. Only applied when `?sort` is present. |
| `?q=<text>` | Recursively search entry names for the case-insensitive substring. Requires `--allow-search`. Combine with `?simple` or `?json` to control output; an empty `q` returns a normal listing. |
| `?zip` | Downloads the directory as a zip archive. Requires `--allow-archive`; otherwise `404` with `archive-disabled`. |

`--render-index` and `--render-spa` change directory `GET` handling: when
`index.html` is readable it is served (ignoring `?zip`, `?q`, and other listing
query options), and a missing `index.html` yields `404` unless
`--render-try-index` is also used. With `--render-try-index`, `?zip` and `?q`
still work when their flags are enabled, then `index.html` is tried, then the
normal directory listing. Otherwise `?zip` takes precedence over `?q`, which
takes precedence over the listing.

`?json` on a directory returns an `IndexData` object with directory metadata
and a `paths` array. Each path item includes:

```json
{
  "path_type": "File",
  "name": "photo.jpg",
  "mtime": 1766220000000,
  "size": 4096,
  "etag": "\"1a2b3c-4096-1766220000\"",
  "allow_upload": true,
  "allow_delete": true,
  "readonly_descendant": false
}
```

`path_type` is one of `File`, `Dir`, `SymlinkFile`, or `SymlinkDir`. For
directories, `size` is the number of visible entries (capped at 1000) and
`etag` is `null`. The top-level object contains:

```json
{
  "href": "/",
  "kind": "Index",
  "uri_prefix": "/",
  "version": "<package version>",
  "allow_upload": true,
  "allow_delete": true,
  "allow_search": true,
  "allow_archive": true,
  "dir_exists": true,
  "auth": true,
  "user": "admin",
  "paths": []
}
```

`allow_upload` and `allow_delete` require both the global flag and write
permission on the directory for the current user; `allow_search` and
`allow_archive` reflect the global flags. `auth` is `true` when at least one
named account is configured, and `user` is the authenticated account name or
`null`.

Search results are recursive, exclude hidden paths (`--hidden`), and omit
entries the caller cannot read.

### Download a folder as zip

```sh
curl -o path-to-folder.zip 'http://127.0.0.1:5000/path-to-folder?zip'
```

The archive streams as `application/zip` with
`Content-Disposition: attachment; filename="<folder>.zip"`. Compression level
is set with `--compress none|low|medium|high` (default `low`). Entries the
caller cannot read and hidden paths are omitted.

## Writing and managing files

### Upload with `PUT`

Creates or replaces a file and creates missing parent directories.

```sh
curl -T path-to-file http://127.0.0.1:5000/new-path/file
```

- Requires `--allow-upload`.
- Returns `201 Created` on success.
- A directory target returns `403` with `is-a-directory`.
- Replacing an existing non-empty file also requires `--allow-delete`; if
  allowed by access rules but `--allow-delete` is off, the response is `403`
  `delete-disabled`.
- Each access rule must allow write access to the target path.
- Conditional headers are checked against the existing file when present.

### Resumable upload with `PATCH`

Append to or overwrite part of an existing file by sending `X-Update-Range`:

```sh
# Append to the current end of the file
printf 'more data' | curl -X PATCH -H 'X-Update-Range: append' \
  --data-binary @- http://127.0.0.1:5000/file

# Start writing at a byte offset
printf 'prefix' | curl -X PATCH -H 'X-Update-Range: bytes=0-' \
  --data-binary @- http://127.0.0.1:5000/file
```

- Requires `--allow-upload`.
- The file must already exist; a missing path returns plain `404`.
- Returns `204 No Content` on success.
- Writing at an offset below the current file size also requires
  `--allow-delete` (`403` `delete-disabled`).
- `X-Update-Range` accepts `append` or a byte range such as `bytes=0-`; the
  first range's start is used. A missing header returns `405` with
  `missing-upload-offset`; an invalid value returns `400` with
  `invalid-upload-offset`.

The common resume-upload helper from curl:

```sh
upload_offset=$(curl -I -s http://127.0.0.1:5000/file | tr -d '\r' | sed -n 's/^content-length: //Ip')
dd if=file skip="$upload_offset" status=none bs=1 | \
  curl -X PATCH -H 'X-Update-Range: append' --data-binary @- http://127.0.0.1:5000/file
```

> `status=none` is a GNU `dd` option; omit it or use the equivalent on macOS
> or BSD systems.

### `DELETE`

Deletes a file or directory recursively.

```sh
curl -X DELETE http://127.0.0.1:5000/path-to-file-or-folder
```

- Requires `--allow-delete` and write permission on the target.
- Returns `204 No Content`; a missing path returns plain `404`.
- Refuses a directory whose subtree contains stricter access rules (`403` with
  `readonly-descendant`).
- Conditional headers are checked against the target.

### `MKCOL`

Creates a directory (including missing parent directories).

```sh
curl -X MKCOL http://127.0.0.1:5000/path-to-folder
```

- Requires `--allow-upload`.
- Returns `201 Created`; if the path already exists, returns `405` with
  `already-exists`.

### `COPY` and `MOVE`

WebDAV-style copy and move with a `Destination` header:

```sh
curl -X MOVE http://127.0.0.1:5000/path \
  -H 'Destination: http://127.0.0.1:5000/new-path'

curl -X COPY http://127.0.0.1:5000/file.txt \
  -H 'Destination: http://127.0.0.1:5000/copy.txt' \
  -H 'Overwrite: F'
```

- `COPY` copies a single file (`403` `is-a-directory` for directories) and
  requires `--allow-upload` plus write permission on the source and
  destination paths.
- `MOVE` moves a file or directory and requires `--allow-upload`,
  `--allow-delete`, and write permission on the involved paths. It uses
  `fs::rename`, so it may fail across filesystems; use the background task API
  for cross-device moves.
- `Destination` may be an absolute URL or a path; only its path component is
  used. It must be a valid destination under the served root (subject to
  symlink rules) and pass auth checks (`400` `invalid-destination` or `403`
  `forbidden`). Source conditional headers are checked before the operation.
- `Overwrite: F` (exact) refuses to replace an existing destination (`412` with
  `destination-exists`). Replacing an existing destination requires
  `--allow-delete` (`403` `delete-disabled`).
- Returns `204 No Content` on success.
- Moving directories with stricter descendants is refused with
  `403 readonly-descendant`. With auth rules enabled, moving a symlink or a
  tree containing symlinks to a different parent directory is refused with
  `403 forbidden`.

For large folders or progress reporting, prefer the
[background task API](#background-task-api).

## WebDAV

duck-fs supports the WebDAV methods below. `OPTIONS` returns `DAV: 1, 2, 3`
and `Allow: GET,HEAD,PUT,OPTIONS,DELETE,PATCH,PROPFIND,COPY,MOVE,CHECKAUTH,LOGOUT`.
Basic and Digest authentication are supported.

| Method | Support |
| --- | --- |
| `OPTIONS` | Returns DAV headers and allowed methods. |
| `PROPFIND` | `Depth: 0` and `Depth: 1` on files and directories; the default depth is 1. `Depth: infinity` is rejected with `403` and a DAV XML `<D:propfind-finite-depth/>` body; other invalid values return `400 invalid-depth`; a missing path returns `404`. Returns `207 Multi-Status` XML with `displayname`, `getlastmodified`, `resourcetype`, and for files `getcontentlength` and `getetag`. |
| `PROPPATCH` | Files only (directories and missing paths return `404`). Accepted for compatibility but dead properties are not persisted; returns a `207` response with an empty `<D:prop>` and `403 Forbidden` propstat. |
| `MKCOL` | Creates a collection and missing parents (`201`). Existing paths return `405 already-exists`; requires `--allow-upload`. |
| `COPY` | Copies files only (directory copy returns `403 is-a-directory`) and requires `--allow-upload`. Honors `Destination` and `Overwrite: F`. |
| `MOVE` | Moves files and directories using `fs::rename`, honoring `Destination` and `Overwrite: F`. Requires `--allow-upload` and `--allow-delete`. |
| `LOCK` / `UNLOCK` | Compatibility stubs. `LOCK` works on files only (directories/missing paths return `404`) and returns a synthetic DAV XML response with a `Lock-Token` (`opaquelocktoken:<uuid>` when an `Authorization` header is present, otherwise a timestamp string). Locks are not enforced against other clients; `UNLOCK` returns `404` for a missing path and otherwise succeeds without changing state. Do not rely on WebDAV locking for concurrency control. |
| `PUT` / `DELETE` | Same behavior as the HTTP file API above. |

WebDAV error responses follow normal HTTP status codes and DAV XML
conventions; some failures also use duck-fs error bodies, but applications
should not depend on `X-Duck-Fs-Error-Code` for WebDAV methods.

## Background task API

The web UI uses a server-side task queue for recursive copy/move operations and
recursive folder information. Tasks run asynchronously, report progress, can be
canceled, and are scoped to the user who created them (or to anonymous access
when anonymous rules apply).

Base path: `__duck-fs__/tasks` (respecting `--path-prefix`).

### Create a task

`POST /__duck-fs__/tasks` with a JSON body:

```json
{
  "action": "copy",
  "source": "/photos",
  "destination": "/backup/photos",
  "conflict": "overwrite"
}
```

| Field | Description |
| --- | --- |
| `action` | Required: `copy`, `move`, or `info`. |
| `source` | Required path under the served root, with a leading `/`. |
| `destination` | Destination path for `copy` and `move`; omit for `info`. |
| `conflict` | Optional policy for existing destinations: `overwrite` (default), `skip` (keep only missing entries), `newer` (replace when the source is newer), `different-size` (replace when sizes differ), `newer-or-different-size` (replace when newer or a different size). |

Requirements:

- The JSON body may be at most 64 KiB. An oversized body, malformed JSON,
  unknown actions/conflict policies, invalid task ids, and overlapping
  source/destination paths return `400` with `invalid-task`.
- `source` and `destination` must be non-root paths without `.`/`..` segments;
  invalid values return `400` `invalid-path` or `invalid-destination`. A
  missing source returns plain `404`.
- `copy` requires `--allow-upload` (`403 upload-disabled`) and write permission
  on both source and destination; when the destination exists and `conflict`
  is not `skip`, `--allow-delete` is also required (`403 delete-disabled`).
  `move` requires `--allow-upload` and `--allow-delete`, write permission on
  source and destination, and refuses a source directory with stricter
  descendants (`403 readonly-descendant`). An existing destination directory
  with stricter descendants is refused the same way. With auth rules, moving a
  symlink-containing tree across parent directories returns `403 forbidden`.
  `info` scans a file or folder recursively for the info modal; it skips the
  global upload flag check, requires read permission on the source, and returns
  aggregates in `info`. For `info` tasks the snapshot's `destination` mirrors
  the source.
- Copies prefer `rsync` when it is installed, the conflict policy is
  `overwrite`, and the destination supports metadata updates; otherwise they
  use the internal copy engine. Moves try an atomic `rename` first and fall
  back to copy plus source removal across filesystems. Directory moves onto an
  existing directory merge entries using the internal engine.
- The response is `201 Created` with the initial task snapshot. At most 4 tasks
  run concurrently, up to 64 unfinished tasks may be queued/running, and up to
  200 task snapshots are retained (oldest finished snapshots are evicted
  first). When the queue or task store is full the server returns `429` with
  `too-many-tasks`.

Example:

```sh
curl -u admin:secret -X POST http://127.0.0.1:5000/__duck-fs__/tasks \
  -H 'Content-Type: application/json' \
  -d '{"action":"copy","source":"/photos","destination":"/backup/photos","conflict":"skip"}'
```

### List, inspect, and cancel tasks

| Request | Behavior |
| --- | --- |
| `GET /__duck-fs__/tasks` | Lists the caller's task snapshots in creation order. |
| `GET /__duck-fs__/tasks/{id}` | Returns one task snapshot. |
| `DELETE /__duck-fs__/tasks/{id}` | Cancels the task (`202 Accepted` with snapshot). |
| `POST /__duck-fs__/tasks/{id}/cancel` | Same as `DELETE`. |

Invalid task ids return `400 invalid-task`; unknown tasks or tasks owned by
another user return `404 task-not-found`. Canceling a queued task marks it
`canceled` immediately; a running task observes cancellation at its next
cancellation check.

A snapshot includes:

```json
{
  "id": 1,
  "action": "copy",
  "source": "/photos",
  "destination": "/backup/photos",
  "conflict": "overwrite",
  "status": "running",
  "engine": "rsync",
  "bytes_done": 1048576,
  "bytes_total": 5242880,
  "files_done": 12,
  "files_total": 50,
  "skipped": 0,
  "percent": 20,
  "created_at": 1766220000000,
  "started_at": 1766220000100
}
```

`status` is one of `queued`, `running`, `completed`, `failed`, or `canceled`.
Optional fields include `engine` (present once a copy/move/info task starts
running: `rename`, `rsync`, or `internal`; absent while queued), `finished_at`,
`percent`, `info`, and `error`. Completed `info` tasks include an `info` object
with fields such as `kind` (`file`, `dir`, `symlink`), `size_bytes`,
`total_size_bytes`, `file_count`, `dir_count`, `symlink_count`, `total_count`,
`direct_children`, `max_depth`, `largest_file`, `modified_ms`, `created_ms`,
`newest_mtime_ms`, `oldest_mtime_ms`, `mime`, `symlink_target`, `mode_octal`,
`readonly`, `link_count`, `uid`, and `gid`. Failed tasks include an `error`
string.

Task API calls authenticate with Basic/Digest credentials (or anonymous access
when an anonymous rule applies). Read-only share tokens are only checked for
`GET` requests and are not a usable substitute for task API credentials.

## Cleanup API

Remove common temporary files recursively from a directory.

```sh
curl -u admin:secret -X POST 'http://127.0.0.1:5000/?cleanup=macos,windows'
```

- Request: `POST /<path>?cleanup=<kinds>`, where `<kinds>` is a comma-separated
  list of `macos`, `windows`, and `linux` (case-sensitive, duplicates ignored,
  surrounding whitespace trimmed).
- Requires `--allow-delete` (`403 delete-disabled`) and write permission on
  the target directory; each candidate entry must be deletable by the caller,
  otherwise it is skipped. Candidate directories with stricter descendants are
  also skipped.
- An empty or invalid kind list returns `400` with `invalid-cleanup`. A
  missing path or non-directory target returns plain `404`.
- Returns `200 OK` with JSON counts:

```json
{"deleted": 4, "skipped": 1, "failed": 0}
```

- Match patterns are case-insensitive on entry names and include:
  - **macos:** `._*`, `.DS_Store`, `__MACOSX`, `.Spotlight-V100`,
    `.fseventsd`, `.Trashes`, `.TemporaryItems`, `.AppleDouble`, `.AppleDB`,
    `.AppleDesktop`.
  - **windows:** `~$*`, `*.tmp`, `*.temp`, `Thumbs.db`, `ehthumbs.db`,
    `desktop.ini`, `$RECYCLE.BIN`, `System Volume Information`.
  - **linux:** `*~`, `*.tmp`, `*.swp`, `*.swo`, `*.swn`, `.#*`, `.Trash-*`,
    `.nfs*`, `.fuse_hidden*`, `.directory`, `#*#`, `.~lock.*#`.

## Share tokens

Create an expiring, read-only link for a path:

```sh
TOKEN=$(curl -s -u admin:secret 'http://127.0.0.1:5000/photos/photo.jpg?tokengen')
curl "http://127.0.0.1:5000/photos/photo.jpg?token=$TOKEN"
```

- `GET <path>?tokengen` (or `HEAD`) requires an authenticated, non-anonymous
  account with read access to `<path>`; the response body is the lowercase hex
  token as `text/plain; charset=utf-8`.
- Tokens are valid for `GET` requests to the **same path** for **3 days**, and
  inherit that account's permissions on the path.
- A token cannot mint another token (`?token=...&tokengen` is rejected with
  `401`), so an expiring link cannot renew itself.
- Tokens are not accepted for write operations or any non-`GET` request.
- For accounts using SHA-512 hashed passwords, the token signing key is
  derived from the stored hash. See
  [SECURITY.md](../SECURITY.md#share-tokens-for-hashed-password-accounts).

## Health, version, and self-upgrade

### Health check

```sh
curl http://127.0.0.1:5000/__duck-fs__/health
# {"status":"OK"}
```

Available to unauthenticated clients (and `HEAD`), including under a path
prefix.

### Version and upgrade endpoints

The web UI's About dialog calls these endpoints:

- `GET /__duck-fs__/version` (and `HEAD`) returns the current version and
  latest GitHub release status as JSON (`current_version`, `latest_version`,
  `update_available`, `can_upgrade`, `platform_supported`, `release_url`,
  `error`). It is available without authentication. The release API URL
  defaults to the latest GitHub release API and can be overridden with
  `DUCK_FS_RELEASE_API_URL`. Other methods return `405 method-not-allowed`.
- `POST /__duck-fs__/upgrade` downloads the latest release asset for the
  current platform, replaces the running binary on disk, and reports
  `{"status":"upgraded","current_version":"...","version":"...","restart_required":true}`
  (or `status: "up-to-date"` with `restart_required: false`). With no access
  rules it works without authentication; with access rules the caller must be
  an identified account (or match an anonymous rule) with read-write access to
  the served root. An unauthenticated request without an anonymous rule gets
  `401`; an identified caller without write access gets `403 forbidden`.
  Concurrent upgrades return `409` with `{"error":"An upgrade is already in progress."}`;
  failures return `500` with `{"error":"..."}`. Other methods return `405`
  `method-not-allowed`.

The running process keeps using the old binary until it is restarted. This
requires `tar` on the host and write access to the directory containing the
binary; see [linux-install.md](linux-install.md#self-upgrade-permissions).
Containers and read-only filesystems should be upgraded by pulling a newer
release/image instead.

## Error codes

Responses produced through `DuckFsErrorCode` include an `X-Duck-Fs-Error-Code`
header with a machine-readable reason. Several failures share an HTTP status,
so prefer this header over parsing response bodies. The header only appears on
responses that use this mechanism: authentication failures and plain `404 Not
Found` responses may not include it, and it is not applicable to WebDAV
responses, which report errors through DAV XML bodies.

| HTTP | Error code | Meaning |
| --- | --- | --- |
| 400 | `invalid-path` | Path is invalid or outside the allowed root/prefix. |
| 400 | `invalid-upload-offset` | `X-Update-Range` header is malformed. |
| 400 | `invalid-depth` | `PROPFIND Depth` is not 0 or 1. |
| 400 | `invalid-destination` | `Destination` or task destination is invalid. |
| 400 | `invalid-task` | Task request is malformed or has overlapping paths. |
| 400 | `invalid-cleanup` | Cleanup request has no valid kinds. |
| 403 | `forbidden` | Authentication passed but the operation is not allowed. |
| 403 | `readonly-descendant` | Recursive operation would affect a read-only subtree. |
| 403 | `upload-disabled` | Uploads are disabled globally or by permission. |
| 403 | `delete-disabled` | Deletes/overwrites are disabled globally or by permission. |
| 403 | `hash-disabled` | `?hash` is disabled (`--allow-hash` not set). |
| 403 | `is-a-directory` | Target is a directory where a file is required. |
| 403 | `internal-error` | Directory or file could not be accessed. |
| 404 | `archive-disabled` | `?zip` is disabled (`--allow-archive` not set). |
| 404 | `task-not-found` | Task does not exist or belongs to another user. |
| 405 | `missing-upload-offset` | `PATCH` request is missing `X-Update-Range`. |
| 405 | `already-exists` | `MKCOL` target already exists. |
| 405 | `method-not-allowed` | Method is not supported for this resource. |
| 412 | `precondition-failed` | Conditional request header did not match current state. |
| 412 | `destination-exists` | `COPY`/`MOVE` with `Overwrite: F` found an existing destination. |
| 429 | `too-many-tasks` | Background task queue is full. |
