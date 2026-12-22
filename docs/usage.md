# Usage and Configuration

This guide covers the duck-fs command line, access control, logging, and
configuration files. For HTTP endpoints and background tasks see
[api.md](api.md); for Linux service setup see [linux-install.md](linux-install.md).

## Contents

- [Command-line interface](#command-line-interface)
- [Examples](#examples)
- [Access control](#access-control)
- [Hide paths](#hide-paths)
- [Log format](#log-format)
- [Environment variables](#environment-variables)
- [Configuration file](#configuration-file)
- [Customize the UI](#customize-the-ui)

## Command-line interface

```text
A fast, self-contained file server with a web UI, WebDAV, access control, and background tasks - https://github.com/vanduc1102/duck-fs

Usage: duck-fs [OPTIONS] [serve-path]

Arguments:
  [serve-path]  Specific path to serve [default: .]

Options:
  -c, --config <file>        Specify configuration file
  -b, --bind <addrs>         Specify bind address or unix socket
  -p, --port <port>          Specify port to listen on [default: 5000]
      --path-prefix <path>   Specify a path prefix
      --hidden <value>       Hide paths from directory listings, e.g. tmp,*.log,*.lock
  -a, --auth <rules>         Add auth roles, e.g. user:pass@/dir1:rw,/dir2
  -A, --allow-all            Allow all operations
      --allow-upload         Allow upload files/folders
      --allow-delete         Allow delete files/folders
      --allow-search         Allow search files/folders
      --allow-symlink        Allow symlink to files/folders outside root directory
      --allow-archive        Allow download folders as archive file
      --allow-hash           Allow ?hash query to get file sha256 hash
      --enable-cors          Enable CORS, sets `Access-Control-Allow-Origin: *`
      --render-index         Serve index.html when requesting a directory, returns 404 if not found index.html
      --render-try-index     Serve index.html when requesting a directory, returns directory listing if not found index.html
      --render-spa           Serve SPA(Single Page Application)
      --assets <path>        Set the path to the assets directory for overriding the built-in assets
      --log-format <format>  Customize http log format
      --log-file <file>      Specify the file to save logs to, other than stdout/stderr
      --compress <level>     Set zip compress level [default: low] [possible values: none, low, medium, high]
      --completions <shell>  Print shell completion script for <shell> [possible values: bash, elvish, fish, powershell, zsh]
      --tls-cert <path>      Path to an SSL/TLS certificate to serve with HTTPS
      --tls-key <path>       Path to the SSL/TLS certificate's private key
  -h, --help                 Print help
  -V, --version              Print version
```

`serve-path` can be a directory or a single file. A single file is served at
`/` and `/<file-name>` (also under the configured path prefix). Paths outside
`serve-path` are never served unless they are reached through an allowed
symlink and `--allow-symlink` is set.

`--allow-upload`, `--allow-delete`, `--allow-search`, `--allow-archive`, and
`--allow-hash` enable the corresponding server-wide capabilities.
`--allow-all` / `-A` enables all of them as well as `--allow-symlink`; read
[Access control](#access-control) and [SECURITY.md](../SECURITY.md) before
exposing a writable instance.

## Examples

Serve the current directory in read-only mode:

```sh
duck-fs
```

Allow all operations (upload, delete, search, archive, hash, symlinks):

```sh
duck-fs -A
```

Allow uploads only:

```sh
duck-fs --allow-upload
```

Serve a specific directory:

```sh
duck-fs Downloads
```

Serve a single file:

```sh
duck-fs linux-distro.iso
```

Serve a single-page application (falls back to `index.html`):

```sh
duck-fs --render-spa
```

Serve a static site that requires `index.html` in directories:

```sh
duck-fs --render-index
```

Serve `index.html` when present, otherwise show the directory listing:

```sh
duck-fs --render-try-index
```

Require a username and password:

```sh
duck-fs -a 'admin:123@/:rw'
```

Listen on a specific address and port:

```sh
duck-fs -b 127.0.0.1 -p 80
```

Listen on a Unix socket:

```sh
duck-fs -b /tmp/duck-fs.socket
```

Serve under a path prefix (for example behind a reverse proxy at `/files`):

```sh
duck-fs --path-prefix /files
```

Use HTTPS:

```sh
duck-fs --tls-cert my.crt --tls-key my.key
```

Load a YAML configuration file:

```sh
duck-fs --config config.yaml
```

## Access control

duck-fs supports account-based access control with `--auth` / `-a`. The option
may be repeated and rules use the form `user:pass@path:perm,path:perm`.

```sh
duck-fs -a 'admin:admin@/:rw' -a 'guest:guest@/'
duck-fs -a 'user:pass@/:rw,/dir1' -a '@/'
```

1. `@` separates the account from the paths. An empty account (`@/`) defines
   anonymous access.
2. `:` separates the username and password (or password hash).
3. `,` separates paths for the same account.
4. Paths may end in `:rw` (read-write) or `:ro` (read-only). `:ro` is the
   default when omitted.

Examples:

- `-a admin:admin@/:rw` — `admin` has complete permissions on all paths.
- `-a guest:guest@/` — `guest` has read-only access to all paths.
- `-a user:pass@/:rw,/dir1` — `user` has read-write access under `/`, except
  `/dir1` which is read-only.
- `-a @/` — all paths are publicly accessible (everyone can view/download).
- `-a user:pass@/:rw -a @/public:ro` — anonymous access to `/public` alongside
  the account rules.

More specific path rules override parent rules for that subtree. Recursive
operations respect nested rules: deleting a directory with `DELETE`, or moving
it with WebDAV `MOVE` or a `move` task, is refused when its subtree contains a
path with stricter permissions. An account with `:rw` on `/` therefore cannot
remove or relocate a restricted child through a recursive operation. These
refusals return `403 Forbidden` with
`X-Duck-Fs-Error-Code: readonly-descendant`. A plain permission denial returns
`403 Forbidden` with `X-Duck-Fs-Error-Code: forbidden`; a recursive write whose
canonical symlink target has a stricter descendant is also refused with `403`
`forbidden`.

**Auth permissions are restricted by duck-fs global permissions.** If duck-fs
does not enable upload permission via `--allow-upload`, an account will not
have upload permission even if it is granted `:rw`.

Permissions are evaluated against both the request path and the canonical path
it resolves to through symbolic links; a link cannot grant more access than its
target. See [SECURITY.md](../SECURITY.md) for the detailed rules, symlink
behavior, and known limitations.

### Hashed passwords

duck-fs supports SHA-512 crypt (`$6$`) hashed passwords. Create one with
`openssl` or `mkpasswd`:

```sh
openssl passwd -6 123456
# or
mkpasswd -m sha-512 123456
# $6$tWMB51u6Kb2ui3wd$5gVHP92V9kZcMwQeKTjyTRgySsYJu471Jb1I6iHQ8iZ6s07GgCIO69KcPBRuwPE5tDq05xMAzye0NxVKuJdYs/
```

Use the hash in an auth rule:

```sh
duck-fs -a 'admin:$6$tWMB51u6Kb2ui3wd$5gVHP92V9kZcMwQeKTjyTRgySsYJu471Jb1I6iHQ8iZ6s07GgCIO69KcPBRuwPE5tDq05xMAzye0NxVKuJdYs/@/:rw'
```

> The hashed password contains `$6`, which shells may expand as a variable, so
> wrap the rule in **single quotes**.

Three limitations apply to hashed passwords:

1. duck-fs only supports SHA-512 crypt hashes, so the password string must
   start with `$6$`.
2. Digest authentication does not work with hashed passwords; use Basic
   authentication (or HTTPS to protect Basic credentials). When any configured
   password starts with `$6$`, the server advertises only Basic authentication.
3. Share-token signing keys are derived from the stored password. Treat a
   stored hash as sensitive as the account's read credential; see
   [SECURITY.md](../SECURITY.md#share-tokens-for-hashed-password-accounts).

### Share links

Authenticated users can mint expiring, GET-only share tokens for a path with
`?tokengen`. The token is passed as `?token=<token>` on the same path and
expires after 3 days. See [api.md](api.md#share-tokens) for details and the
hashed-password caveat above.

## Hide paths

Hide entries from directory listings with `--hidden <glob>,...`. Repeat the
flag or use commas:

```sh
duck-fs --hidden '.git,.DS_Store,tmp'
```

> `--hidden` patterns are matched against each entry's file or directory name,
> not its full path, so `--hidden dir1/file` will not match anything. Use
> `--hidden file`. A trailing `/` restricts a pattern to directories.

```sh
duck-fs --hidden '.*'                  # all dotfiles
duck-fs --hidden '*/'                  # all folders
duck-fs --hidden '*.log,*.lock'        # hide by extension
duck-fs --hidden '*.log' --hidden '*.lock'
```

Hidden paths are omitted from listings and search results; they are not an
access-control mechanism.

## Log format

Customize HTTP access logs with `--log-format`. The format string can contain
literals and the following variables:

| Variable | Description |
| --- | --- |
| `$remote_addr` | Client IP address |
| `$remote_user` | User name from the `Authorization` header when present (or `-`) |
| `$request` | Request method and decoded URI (path and query) |
| `$request_method` | Request method |
| `$request_uri` | Decoded request URI (path and query) |
| `$status` | Response status code |
| `$time_local` | Local time in RFC 3339 format, including the local UTC offset |
| `$time_iso8601` | UTC time in RFC 3339 format (`Z`) |
| `$msec` | Seconds since the Unix epoch with millisecond precision |
| `$log_level` | `INFO` or `ERROR` |
| `$http_<name>` | Request header, e.g. `$http_user_agent`, `$http_referer`, `$http_x_forwarded_for` (underscores become `-`) |

Request values are sanitized for logging (`\`, `"`, and control characters are
escaped), and missing values are written as `-`.

The default log format is:

```text
$time_iso8601 $log_level - $remote_addr "$request" $status
```

Example output (UTC `Z` timestamp from `$time_iso8601`):

```text
2022-08-06T06:59:31Z INFO - 127.0.0.1 "GET /" 200
```

Log in JSON:

```sh
duck-fs --log-format '{"time":"$time_local","addr":"$remote_addr","uri":"$request_uri","method":"$request_method","status":$status}'
```

```json
{"time":"2022-08-06T06:59:31+08:00","addr":"127.0.0.1","uri":"/","method":"GET","status":200}
```

Disable HTTP logging:

```sh
duck-fs --log-format=''
```

Log the user agent:

```sh
duck-fs --log-format '$remote_addr "$request" $status $http_user_agent'
```

Log the user name supplied by authentication:

```sh
duck-fs --log-format '$remote_addr $remote_user "$request" $status' -a 'admin:admin@/:rw' -a 'user1:pass1@/folder1'
```

Write logs to a file instead of stdout/stderr:

```sh
duck-fs --log-file ./duck-fs.log
```

## Environment variables

All options can be set with environment variables prefixed with `DUCK_FS_`.
Command-line arguments take precedence over environment variables, which take
precedence over values from a configuration file.

| Option | Environment variable |
| --- | --- |
| `[serve-path]` | `DUCK_FS_SERVE_PATH` |
| `--config <file>` | `DUCK_FS_CONFIG` |
| `-b, --bind <addrs>` | `DUCK_FS_BIND` |
| `-p, --port <port>` | `DUCK_FS_PORT` |
| `--path-prefix <path>` | `DUCK_FS_PATH_PREFIX` |
| `--hidden <value>` | `DUCK_FS_HIDDEN` |
| `-a, --auth <rules>` | `DUCK_FS_AUTH` (separate multiple rules with `\|`) |
| `-A, --allow-all` | `DUCK_FS_ALLOW_ALL=true` |
| `--allow-upload` | `DUCK_FS_ALLOW_UPLOAD=true` |
| `--allow-delete` | `DUCK_FS_ALLOW_DELETE=true` |
| `--allow-search` | `DUCK_FS_ALLOW_SEARCH=true` |
| `--allow-symlink` | `DUCK_FS_ALLOW_SYMLINK=true` |
| `--allow-archive` | `DUCK_FS_ALLOW_ARCHIVE=true` |
| `--allow-hash` | `DUCK_FS_ALLOW_HASH=true` |
| `--enable-cors` | `DUCK_FS_ENABLE_CORS=true` |
| `--render-index` | `DUCK_FS_RENDER_INDEX=true` |
| `--render-try-index` | `DUCK_FS_RENDER_TRY_INDEX=true` |
| `--render-spa` | `DUCK_FS_RENDER_SPA=true` |
| `--assets <path>` | `DUCK_FS_ASSETS=./assets` |
| `--log-format <format>` | `DUCK_FS_LOG_FORMAT` |
| `--log-file <file>` | `DUCK_FS_LOG_FILE=./duck-fs.log` |
| `--compress <level>` | `DUCK_FS_COMPRESS=low` |
| `--tls-cert <path>` | `DUCK_FS_TLS_CERT=cert.pem` |
| `--tls-key <path>` | `DUCK_FS_TLS_KEY=key.pem` |

Example:

```sh
DUCK_FS_AUTH='admin:admin@/:rw|@/' \
DUCK_FS_ALLOW_UPLOAD=true \
DUCK_FS_ALLOW_SEARCH=true \
duck-fs /srv/share
```

The self-upgrade release check also honors `DUCK_FS_RELEASE_API_URL`; see
[api.md](api.md#health-version-and-self-upgrade).

## Configuration file

Select a YAML configuration file with `--config` / `-c` or `DUCK_FS_CONFIG`.
Command-line arguments and environment variables override values from the file.

```yaml
serve-path: "."
bind: 0.0.0.0
port: 5000
path-prefix: /duck-fs
hidden:
  - tmp
  - "*.log"
  - "*.lock"
auth:
  - admin:admin@/:rw
  - user:pass@/src:rw,/share
  - "@/" # Quote entries starting with @ in YAML
allow-all: false
allow-upload: true
allow-delete: true
allow-search: true
allow-symlink: false
allow-archive: true
allow-hash: true
enable-cors: true
render-index: false
render-try-index: false
render-spa: false
assets: ./assets/
# error-page: ./404.html
log-format: '$remote_addr "$request" $status $http_user_agent'
log-file: ./duck-fs.log
compress: low
# tls-cert: cert.pem
# tls-key: key.pem
```

Notes:

- `hidden` may be a YAML list or a comma-separated string.
- `auth` entries starting with `@` must be quoted in YAML (`"@/"`).
- `bind` accepts a single IP address or Unix socket path, or a YAML list of
  them. On the command line, `--bind` may be repeated or given comma-separated
  addresses.
- `error-page` is optional; `404.html` inside the `--assets` directory is used
  automatically when present.
- `compress` accepts `none`, `low`, `medium`, or `high` and controls zip
  compression.

## Customize the UI

duck-fs serves its web UI from embedded assets. Override them with your own
directory:

```sh
duck-fs --assets my-assets-dir/
```

Your assets folder must contain an `index.html` file. To make small changes,
copy the repository's [`assets/`](../assets) directory and edit it; the built-in
UI is plain HTML, CSS, and JavaScript with vendored Bootstrap assets.

`index.html` can use these placeholder variables:

- `__INDEX_DATA__` — base64-encoded directory listing data
- `__ASSETS_PREFIX__` — assets URL prefix (includes `--path-prefix`)
- `__PATH_PREFIX__` — configured path prefix

A custom `404.html` in the assets directory is also supported. It can use
`__ASSETS_PREFIX__` and `__PATH_PREFIX__`; `__INDEX_DATA__` is not provided on
the error page.

Community assets projects built for the original `dufs` UI may be useful as a
starting point:

- <https://github.com/TransparentLC/dufs-material-assets>
- <https://github.com/cercky/dufs_web>
- <https://github.com/52funny/dufs-tabler-web>
- <https://github.com/mikigo/dufs-shadcn-assets>
