/**
 * @typedef {object} PathItem
 * @property {"Dir"|"SymlinkDir"|"File"|"SymlinkFile"} path_type
 * @property {string} name
 * @property {number} mtime
 * @property {number} size
 * @property {string|null} etag
 * @property {boolean} allow_upload
 * @property {boolean} allow_delete
 * @property {boolean} readonly_descendant
 */

/**
 * @typedef {object} DATA
 * @property {string} href
 * @property {string} uri_prefix
 * @property {string} version
 * @property {"Index" | "Edit" | "View"} kind
 * @property {PathItem[]} paths
 * @property {boolean} allow_upload
 * @property {boolean} allow_delete
 * @property {boolean} allow_search
 * @property {boolean} allow_archive
 * @property {boolean} auth
 * @property {string} user
 * @property {boolean} dir_exists
 * @property {string} editable
 * @property {{query: string, mode: "substr"|"glob"|"regex", limit: number, truncated: boolean}} [search]
 */

/**
 * @typedef {object} TaskSnapshot
 * @property {number} id
 * @property {"copy" | "move"} action
 * @property {string} source
 * @property {string} destination
 * @property {"queued" | "running" | "completed" | "failed" | "canceled"} status
 * @property {"rsync" | "internal" | "rename"} [engine]
 * @property {number} bytes_done
 * @property {number} bytes_total
 * @property {number} files_done
 * @property {number} files_total
 * @property {number} [percent]
 * @property {string} [error]
 * @property {number} created_at
 * @property {number} [started_at]
 * @property {number} [finished_at]
 */

var DUCK_FS_MAX_UPLOADINGS = 1;

/**
 * @type {DATA} DATA
 */
var DATA;

/**
 * @type {string}
 */
var DIR_EMPTY_NOTE;

/**
 * @type {PARAMS}
 * @typedef {object} PARAMS
 * @property {string} q
 * @property {"substr"|"glob"|"regex"} [qmode]
 * @property {string} [limit]
 * @property {string} sort
 * @property {string} order
 */
const PARAMS = Object.fromEntries(
  new URLSearchParams(window.location.search).entries(),
);

const IFRAME_FORMATS = [
  ".pdf",
  ".jpg",
  ".jpeg",
  ".png",
  ".gif",
  ".bmp",
  ".svg",
  ".mp4",
  ".mov",
  ".avi",
  ".wmv",
  ".flv",
  ".webm",
  ".mp3",
  ".ogg",
  ".wav",
  ".m4a",
];

/**
 * File extensions that can be shown in the preview lightbox, grouped by the
 * element used to render them. Anything else is not previewable.
 */
const PREVIEW_FORMATS = {
  image: [
    ".jpg",
    ".jpeg",
    ".png",
    ".gif",
    ".bmp",
    ".svg",
    ".webp",
    ".avif",
    ".ico",
  ],
  audio: [".mp3", ".ogg", ".oga", ".wav", ".m4a", ".flac", ".aac", ".opus"],
  video: [".mp4", ".webm", ".mov", ".m4v", ".ogv"],
  pdf: [".pdf"],
  text: [
    ".txt",
    ".md",
    ".markdown",
    ".json",
    ".jsonl",
    ".js",
    ".mjs",
    ".cjs",
    ".ts",
    ".jsx",
    ".tsx",
    ".css",
    ".scss",
    ".html",
    ".htm",
    ".xml",
    ".yaml",
    ".yml",
    ".toml",
    ".ini",
    ".conf",
    ".cfg",
    ".log",
    ".csv",
    ".tsv",
    ".rs",
    ".go",
    ".py",
    ".rb",
    ".php",
    ".java",
    ".c",
    ".h",
    ".cpp",
    ".hpp",
    ".sh",
    ".bash",
    ".zsh",
    ".fish",
    ".sql",
  ],
};

const PREVIEW_TEXT_MAX = 1024 * 1024;

const MAX_SUBPATHS_COUNT = 1000;
const VIEW_STORAGE_KEY = "duck-fs-view-mode";
const SESSION_FINISHED_KEY = "duck-fs-session-finished";
const CLIPBOARD_STORAGE_KEY = "duck-fs-clipboard";
const NAV_HISTORY_STORAGE_KEY = "duck-fs-nav-history";
const TASKS_POLL_INTERVAL = 1000;
const TASKS_SSE_RECONNECT_DELAY = 1000;
const TASKS_SSE_MAX_RECONNECT_DELAY = 30000;

const TEMP_CLEANUP_GROUPS = [
  {
    id: "macos",
    label: "macOS",
    patterns: [
      ".DS_Store",
      "._*",
      "__MACOSX/",
      ".Spotlight-V100/",
      ".fseventsd/",
      ".Trashes/",
      ".TemporaryItems/",
      ".AppleDouble/",
      ".AppleDB/",
      ".AppleDesktop/",
    ],
  },
  {
    id: "windows",
    label: "Windows",
    patterns: [
      "Thumbs.db",
      "ehthumbs.db",
      "Desktop.ini",
      "$RECYCLE.BIN/",
      "System Volume Information/",
      "~$*",
      "*.tmp",
      "*.temp",
    ],
  },
  {
    id: "linux",
    label: "Linux / Unix",
    patterns: [
      "*~",
      "*.swp",
      "*.swo",
      "*.swn",
      ".#*",
      "#*#",
      ".Trash-*",
      ".directory",
      ".nfs*",
      ".fuse_hidden*",
      ".~lock.*#",
      "*.tmp",
    ],
  },
];

/**
 * Inline Bootstrap Icons v1.13.2 (MIT) SVG markup.
 * @param {string} name
 * @param {string} body
 * @param {number} [size]
 */
function bootstrapIcon(name, body, size = 16) {
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" fill="currentColor" class="bi bi-${name}" viewBox="0 0 16 16" aria-hidden="true">${body}</svg>`;
}

const ICONS = {
  dir: bootstrapIcon(
    "folder-fill",
    `<path d="M9.828 3h3.982a2 2 0 0 1 1.992 2.181l-.637 7A2 2 0 0 1 13.174 14H2.825a2 2 0 0 1-1.991-1.819l-.637-7a2 2 0 0 1 .342-1.31L.5 3a2 2 0 0 1 2-2h3.672a2 2 0 0 1 1.414.586l.828.828A2 2 0 0 0 9.828 3m-8.322.12q.322-.119.684-.12h5.396l-.707-.707A1 1 0 0 0 6.172 2H2.5a1 1 0 0 0-1 .981z"/>`,
  ),
  symlinkFile: bootstrapIcon(
    "file-earmark-symlink",
    `<path d="M14 4.5V14a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V2a2 2 0 0 1 2-2h5.5zm-3 0A1.5 1.5 0 0 1 9.5 3V1H4a1 1 0 0 0-1 1v12a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1V4.5z"/><g transform="translate(8 8) scale(0.5)"><path d="M4.715 6.542 3.343 7.914a3 3 0 1 0 4.243 4.243l1.828-1.829A3 3 0 0 0 8.586 5.5L8 6.086a1 1 0 0 0-.154.199 2 2 0 0 1 .861 3.337L6.88 11.45a2 2 0 1 1-2.83-2.83l.793-.792a4 4 0 0 1-.128-1.287z"/><path d="M6.586 4.672A3 3 0 0 0 7.414 9.5l.775-.776a2 2 0 0 1-.896-3.346L9.12 3.55a2 2 0 1 1 2.83 2.83l-.793.792c.112.42.155.855.128 1.287l1.372-1.372a3 3 0 1 0-4.243-4.243z"/></g>`,
  ),
  symlinkDir: bootstrapIcon(
    "folder-symlink-fill",
    `<path d="M13.81 3H9.828a2 2 0 0 1-1.414-.586l-.828-.828A2 2 0 0 0 6.172 1H2.5a2 2 0 0 0-2 2l.04.87a2 2 0 0 0-.342 1.311l.637 7A2 2 0 0 0 2.826 14h10.348a2 2 0 0 0 1.991-1.819l.637-7A2 2 0 0 0 13.81 3M2.19 3q-.362.002-.683.12L1.5 2.98a1 1 0 0 1 1-.98h3.672a1 1 0 0 1 .707.293L7.586 3zm9.608 5.271-3.182 1.97c-.27.166-.616-.036-.616-.372V9.1s-2.571-.3-4 2.4c.571-4.8 3.143-4.8 4-4.8v-.769c0-.336.346-.538.616-.371l3.182 1.969c.27.166.27.576 0 .742"/>`,
  ),
  file: bootstrapIcon(
    "file-earmark-text",
    `<path d="M5.5 7a.5.5 0 0 0 0 1h5a.5.5 0 0 0 0-1zM5 9.5a.5.5 0 0 1 .5-.5h5a.5.5 0 0 1 0 1h-5a.5.5 0 0 1-.5-.5m0 2a.5.5 0 0 1 .5-.5h2a.5.5 0 0 1 0 1h-2a.5.5 0 0 1-.5-.5"/><path d="M9.5 0H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V4.5zm0 1v2A1.5 1.5 0 0 0 11 4.5h2V14a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1z"/>`,
  ),
  download: bootstrapIcon(
    "download",
    `<path d="M.5 9.9a.5.5 0 0 1 .5.5v2.5a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-2.5a.5.5 0 0 1 1 0v2.5a2 2 0 0 1-2 2H2a2 2 0 0 1-2-2v-2.5a.5.5 0 0 1 .5-.5"/><path d="M7.646 11.854a.5.5 0 0 0 .708 0l3-3a.5.5 0 0 0-.708-.708L8.5 10.293V1.5a.5.5 0 0 0-1 0v8.793L5.354 8.146a.5.5 0 1 0-.708.708z"/>`,
  ),
  move: bootstrapIcon(
    "scissors",
    `<path d="M3.5 3.5c-.614-.884-.074-1.962.858-2.5L8 7.226 11.642 1c.932.538 1.472 1.616.858 2.5L8.81 8.61l1.556 2.661a2.5 2.5 0 1 1-.794.637L8 9.73l-1.572 2.177a2.5 2.5 0 1 1-.794-.637L7.19 8.61zm2.5 10a1.5 1.5 0 1 0-3 0 1.5 1.5 0 0 0 3 0m7 0a1.5 1.5 0 1 0-3 0 1.5 1.5 0 0 0 3 0"/>`,
  ),
  copy: bootstrapIcon(
    "copy",
    `<path fill-rule="evenodd" d="M4 2a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2zm2-1a1 1 0 0 0-1 1v8a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1V2a1 1 0 0 0-1-1zM2 5a1 1 0 0 0-1 1v8a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1v-1h1v1a2 2 0 0 1-2 2H2a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h1v1z"/>`,
  ),
  edit: bootstrapIcon(
    "pencil-square",
    `<path d="M15.502 1.94a.5.5 0 0 1 0 .706L14.459 3.69l-2-2L13.502.646a.5.5 0 0 1 .707 0l1.293 1.293zm-1.75 2.456-2-2L4.939 9.21a.5.5 0 0 0-.121.196l-.805 2.414a.25.25 0 0 0 .316.316l2.414-.805a.5.5 0 0 0 .196-.12l6.813-6.814z"/><path fill-rule="evenodd" d="M1 13.5A1.5 1.5 0 0 0 2.5 15h11a1.5 1.5 0 0 0 1.5-1.5v-6a.5.5 0 0 0-1 0v6a.5.5 0 0 1-.5.5h-11a.5.5 0 0 1-.5-.5v-11a.5.5 0 0 1 .5-.5H9a.5.5 0 0 0 0-1H2.5A1.5 1.5 0 0 0 1 2.5z"/>`,
  ),
  rename: bootstrapIcon(
    "pencil",
    `<path d="M12.146.146a.5.5 0 0 1 .708 0l3 3a.5.5 0 0 1 0 .708l-10 10a.5.5 0 0 1-.168.11l-5 2a.5.5 0 0 1-.65-.65l2-5a.5.5 0 0 1 .11-.168zM11.207 2.5 13.5 4.793 14.793 3.5 12.5 1.207zm1.586 3L10.5 3.207 4 9.707V10h.5a.5.5 0 0 1 .5.5v.5h.5a.5.5 0 0 1 .5.5v.5h.293zm-9.761 5.175-.106.106-1.528 3.821 3.821-1.528.106-.106A.5.5 0 0 1 5 12.5V12h-.5a.5.5 0 0 1-.5-.5V11h-.5a.5.5 0 0 1-.468-.325"/>`,
  ),
  delete: bootstrapIcon(
    "trash",
    `<path d="M5.5 5.5A.5.5 0 0 1 6 6v6a.5.5 0 0 1-1 0V6a.5.5 0 0 1 .5-.5m2.5 0a.5.5 0 0 1 .5.5v6a.5.5 0 0 1-1 0V6a.5.5 0 0 1 .5-.5m3 .5a.5.5 0 0 0-1 0v6a.5.5 0 0 0 1 0z"/><path d="M14.5 3a1 1 0 0 1-1 1H13v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V4h-.5a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1H6a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1h3.5a1 1 0 0 1 1 1zM4.118 4 4 4.059V13a1 1 0 0 0 1 1h6a1 1 0 0 0 1-1V4.059L11.882 4zM2.5 3h11V2h-11z"/>`,
  ),
  view: bootstrapIcon(
    "eye",
    `<path d="M16 8s-3-5.5-8-5.5S0 8 0 8s3 5.5 8 5.5S16 8 16 8M1.173 8a13 13 0 0 1 1.66-2.043C4.12 4.668 5.88 3.5 8 3.5s3.879 1.168 5.168 2.457A13 13 0 0 1 14.828 8q-.086.13-.195.288c-.335.48-.83 1.12-1.465 1.755C11.879 11.332 10.119 12.5 8 12.5s-3.879-1.168-5.168-2.457A13 13 0 0 1 1.172 8z"/><path d="M8 5.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5M4.5 8a3.5 3.5 0 1 1 7 0 3.5 3.5 0 0 1-7 0"/>`,
  ),
  info: bootstrapIcon(
    "info-circle",
    `<path d="M8 15A7 7 0 1 1 8 1a7 7 0 0 1 0 14m0 1A8 8 0 1 0 8 0a8 8 0 0 0 0 16"/><path d="M7.3 6.8h1.4v5H7.3zm.7-2.95a1 1 0 1 1 0 2 1 1 0 0 1 0-2z"/>`,
  ),
  open: bootstrapIcon(
    "box-arrow-up-right",
    `<path fill-rule="evenodd" d="M8.636 3.5a.5.5 0 0 0-.5-.5H1.5A1.5 1.5 0 0 0 0 4.5v10A1.5 1.5 0 0 0 1.5 16h10a1.5 1.5 0 0 0 1.5-1.5V7.864a.5.5 0 0 0-1 0V14.5a.5.5 0 0 1-.5.5h-10a.5.5 0 0 1-.5-.5v-10a.5.5 0 0 1 .5-.5h6.636a.5.5 0 0 0 .5-.5"/><path fill-rule="evenodd" d="M16 .5a.5.5 0 0 0-.5-.5h-5a.5.5 0 0 0 0 1h3.793L6.146 9.146a.5.5 0 1 0 .708.708L15 1.707V5.5a.5.5 0 0 0 1 0z"/>`,
  ),
  newFolder: bootstrapIcon(
    "folder-plus",
    `<path d="m.5 3 .04.87a2 2 0 0 0-.342 1.311l.637 7A2 2 0 0 0 2.826 14H9v-1H2.826a1 1 0 0 1-.995-.91l-.637-7A1 1 0 0 1 2.19 4h11.62a1 1 0 0 1 .996 1.09L14.54 8h1.005l.256-2.819A2 2 0 0 0 13.81 3H9.828a2 2 0 0 1-1.414-.586l-.828-.828A2 2 0 0 0 6.172 1H2.5a2 2 0 0 0-2 2m5.672-1a1 1 0 0 1 .707.293L7.586 3H2.19q-.362.002-.683.12L1.5 2.98a1 1 0 0 1 1-.98z"/><path d="M13.5 9a.5.5 0 0 1 .5.5V11h1.5a.5.5 0 1 1 0 1H14v1.5a.5.5 0 1 1-1 0V12h-1.5a.5.5 0 0 1 0-1H13V9.5a.5.5 0 0 1 .5-.5"/>`,
  ),
  newFile: bootstrapIcon(
    "file-earmark-plus",
    `<path d="M8 6.5a.5.5 0 0 1 .5.5v1.5H10a.5.5 0 0 1 0 1H8.5V11a.5.5 0 0 1-1 0V9.5H6a.5.5 0 0 1 0-1h1.5V7a.5.5 0 0 1 .5-.5"/><path d="M14 4.5V14a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V2a2 2 0 0 1 2-2h5.5zm-3 0A1.5 1.5 0 0 1 9.5 3V1H4a1 1 0 0 0-1 1v12a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1V4.5z"/>`,
  ),
  paste: bootstrapIcon(
    "clipboard",
    `<path d="M4 1.5H3a2 2 0 0 0-2 2V14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V3.5a2 2 0 0 0-2-2h-1v1h1a1 1 0 0 1 1 1V14a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1h1z"/><path d="M9.5 1a.5.5 0 0 1 .5.5v1a.5.5 0 0 1-.5.5h-3a.5.5 0 0 1-.5-.5v-1a.5.5 0 0 1 .5-.5zm-3-1A1.5 1.5 0 0 0 5 1.5v1A1.5 1.5 0 0 0 6.5 4h3A1.5 1.5 0 0 0 11 2.5v-1A1.5 1.5 0 0 0 9.5 0z"/>`,
  ),
  cleanup: bootstrapIcon(
    "eraser",
    `<path d="M8.086 2.207a2 2 0 0 1 2.828 0l3.879 3.879a2 2 0 0 1 0 2.828l-5.5 5.5A2 2 0 0 1 7.879 15H5.12a2 2 0 0 1-1.414-.586l-2.5-2.5a2 2 0 0 1 0-2.828zm2.121.707a1 1 0 0 0-1.414 0L4.16 7.547l5.293 5.293 4.633-4.633a1 1 0 0 0 0-1.414zM8.746 13.547 3.453 8.254 1.914 9.793a1 1 0 0 0 0 1.414l2.5 2.5a1 1 0 0 0 .707.293H7.88a1 1 0 0 0 .707-.293z"/>`,
  ),
  select: bootstrapIcon(
    "check2-square",
    `<path d="M3 14.5A1.5 1.5 0 0 1 1.5 13V3A1.5 1.5 0 0 1 3 1.5h8a.5.5 0 0 1 0 1H3a.5.5 0 0 0-.5.5v10a.5.5 0 0 0 .5.5h10a.5.5 0 0 0 .5-.5V8a.5.5 0 0 1 1 0v5a1.5 1.5 0 0 1-1.5 1.5z"/><path d="m8.354 10.354 7-7a.5.5 0 0 0-.708-.708L8 9.293 5.354 6.646a.5.5 0 1 0-.708.708l3 3a.5.5 0 0 0 .708 0"/>`,
  ),
  refresh: bootstrapIcon(
    "arrow-clockwise",
    `<path fill-rule="evenodd" d="M8 3a5 5 0 1 0 4.546 2.914.5.5 0 0 1 .908-.417A6 6 0 1 1 8 2z"/><path d="M8 4.466V.534a.25.25 0 0 1 .41-.192l2.36 1.966c.12.1.12.284 0 .384L8.41 4.658A.25.25 0 0 1 8 4.466"/>`,
  ),
  check: bootstrapIcon(
    "check-circle-fill",
    `<path d="M16 8A8 8 0 1 1 0 8a8 8 0 0 1 16 0m-3.97-3.03a.75.75 0 0 0-1.08.022L7.477 9.417 5.384 7.323a.75.75 0 0 0-1.06 1.06L6.97 11.03a.75.75 0 0 0 1.079-.02l3.992-4.99a.75.75 0 0 0-.01-1.05"/>`,
  ),
  error: bootstrapIcon(
    "x-circle-fill",
    `<path d="M16 8A8 8 0 1 1 0 8a8 8 0 0 1 16 0M5.354 4.646a.5.5 0 1 0-.708.708L7.293 8l-2.647 2.646a.5.5 0 0 0 .708.708L8 8.707l2.646 2.647a.5.5 0 0 0 .708-.708L8.707 8l2.647-2.646a.5.5 0 0 0-.708-.708L8 7.293z"/>`,
  ),
  cancel: bootstrapIcon(
    "slash-circle",
    `<path d="M8 15A7 7 0 1 1 8 1a7 7 0 0 1 0 14m0 1A8 8 0 1 0 8 0a8 8 0 0 0 0 16"/><path d="M11.354 4.646a.5.5 0 0 0-.708 0l-6 6a.5.5 0 0 0 .708.708l6-6a.5.5 0 0 0 0-.708"/>`,
  ),
  upload: bootstrapIcon(
    "upload",
    `<path d="M.5 9.9a.5.5 0 0 1 .5.5v2.5a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-2.5a.5.5 0 0 1 1 0v2.5a2 2 0 0 1-2 2H2a2 2 0 0 1-2-2v-2.5a.5.5 0 0 1 .5-.5"/><path d="M7.646 1.146a.5.5 0 0 1 .708 0l3 3a.5.5 0 0 1-.708.708L8.5 2.707V11.5a.5.5 0 0 1-1 0V2.707L5.354 4.854a.5.5 0 1 1-.708-.708z"/>`,
  ),
  uploading: bootstrapIcon(
    "arrow-up",
    `<path fill-rule="evenodd" d="M8 15a.5.5 0 0 0 .5-.5V2.707l3.146 3.147a.5.5 0 0 0 .708-.708l-4-4a.5.5 0 0 0-.708 0l-4 4a.5.5 0 1 0 .708.708L7.5 2.707V14.5a.5.5 0 0 0 .5.5"/>`,
  ),
  retry: bootstrapIcon(
    "arrow-clockwise",
    `<path fill-rule="evenodd" d="M8 3a5 5 0 1 0 4.546 2.914.5.5 0 0 1 .908-.417A6 6 0 1 1 8 2z"/><path d="M8 4.466V.534a.25.25 0 0 1 .41-.192l2.36 1.966c.12.1.12.284 0 .384L8.41 4.658A.25.25 0 0 1 8 4.466"/>`,
  ),
  sort: bootstrapIcon(
    "arrow-down-up",
    `<path fill-rule="evenodd" d="M11.5 15a.5.5 0 0 0 .5-.5V2.707l3.146 3.147a.5.5 0 0 0 .708-.708l-4-4a.5.5 0 0 0-.708 0l-4 4a.5.5 0 1 0 .708.708L11 2.707V14.5a.5.5 0 0 0 .5.5m-7-14a.5.5 0 0 1 .5.5v11.793l3.146-3.147a.5.5 0 0 1 .708.708l-4 4a.5.5 0 0 1-.708 0l-4-4a.5.5 0 0 1 .708-.708L4 13.293V1.5a.5.5 0 0 1 .5-.5"/>`,
    12,
  ),
  sortAsc: bootstrapIcon(
    "arrow-up",
    `<path fill-rule="evenodd" d="M8 15a.5.5 0 0 0 .5-.5V2.707l3.146 3.147a.5.5 0 0 0 .708-.708l-4-4a.5.5 0 0 0-.708 0l-4 4a.5.5 0 1 0 .708.708L7.5 2.707V14.5a.5.5 0 0 0 .5.5"/>`,
    12,
  ),
  sortDesc: bootstrapIcon(
    "arrow-down",
    `<path fill-rule="evenodd" d="M8 1a.5.5 0 0 1 .5.5v11.793l3.146-3.147a.5.5 0 0 1 .708.708l-4 4a.5.5 0 0 1-.708 0l-4-4a.5.5 0 0 1 .708-.708L7.5 13.293V1.5A.5.5 0 0 1 8 1"/>`,
    12,
  ),
  home: bootstrapIcon(
    "house-door-fill",
    `<path d="M6.5 14.5v-3.505c0-.245.25-.495.5-.495h2c.25 0 .5.25.5.5v3.5a.5.5 0 0 0 .5.5h4a.5.5 0 0 0 .5-.5v-7a.5.5 0 0 0-.146-.354L13 5.793V2.5a.5.5 0 0 0-.5-.5h-1a.5.5 0 0 0-.5.5v1.293L8.354 1.146a.5.5 0 0 0-.708 0l-6 6A.5.5 0 0 0 1.5 7.5v7a.5.5 0 0 0 .5.5h4a.5.5 0 0 0 .5-.5"/>`,
  ),
};

/**
 * @type Map<string, Uploader>
 */
const failUploaders = new Map();

/**
 * @type Element
 */
let $pathsTable;
/**
 * @type Element
 */
let $pathsTableHead;
/**
 * @type Element
 */
let $pathsTableBody;
/**
 * @type Element
 */
let $pathsGrid;
/**
 * @type Element
 */
let $uploadersTable;
/**
 * @type Element
 */
let $uploadersBody;
/**
 * @type Element
 */
let $emptyFolder;
/**
 * @type Element
 */
let $editor;
/**
 * @type {Element}
 */
let $editorShell;
/**
 * @type {Element}
 */
let $editorHighlight;
/**
 * @type Element
 */
let $loginBtn;
/**
 * @type Element
 */
let $logoutBtn;
/**
 * @type Element
 */
let $userName;
/**
 * @type Element
 */
let $taskStatusBar;
/**
 * @type Element
 */
let $taskStatusIcon;
/**
 * @type Element
 */
let $taskStatusSummary;
/**
 * @type Element
 */
let $taskList;
/**
 * @type Element
 */
let $taskClearBtn;
/**
 * @type Element
 */
let $trashList;
/**
 * @type Element
 */
let $trashEmptyBtn;
/**
 * @type Element
 */
let $toastContainer;
/**
 * @type Element
 */
let $selectToggle;
/**
 * @type Element
 */
let $selectionBar;
/**
 * @type Element
 */
let $selectAllCheckbox;
/**
 * @type Element
 */
let $selectionCount;
/**
 * @type Element
 */
let $selectionDoneBtn;

let viewMode = "list";

/** @type {{ action: "copy" | "move", sources: string[] } | null} */
let clipboardState = null;

/** @type {{ index: number, max: number }} */
let navHistory = { index: 0, max: 0 };

let selectionMode = false;
/** @type {Set<number>} */
const selectedIndexes = new Set();

/** @type {TaskSnapshot[]} */
let allTasks = [];
/** @type {Map<number, string>} */
let lastTaskStatus = new Map();
/** @type {Set<number>} */
let sessionFinished = new Set();
/** @type {Set<number>} */
let ignoredTaskIds = new Set();
let taskPollInFlight = false;
let taskPollTimer = null;
let taskEventSource = null;
let taskReconnectTimer = null;
let taskReconnectDelay = TASKS_SSE_RECONNECT_DELAY;

/** @type {{ path: string, dir: boolean }[]} */
let bucketItems = [];
try {
  const raw = JSON.parse(localStorage.getItem("duck-fs-bucket") || "[]");
  bucketItems = Array.isArray(raw)
    ? raw
        .map((item) => {
          if (typeof item === "string") return { path: item, dir: false };
          if (item && typeof item.path === "string")
            return { path: item.path, dir: !!item.dir };
          return null;
        })
        .filter(Boolean)
    : [];
} catch {
  bucketItems = [];
}

let bucketViewMode = "list";
try {
  bucketViewMode = localStorage.getItem("duck-fs-bucket-view") || "list";
} catch {
  bucketViewMode = "list";
}
if (bucketViewMode !== "grid") bucketViewMode = "list";
let bucketFilterText = "";

/** @type {TrashEntry[]} */
let trashEntries = [];

// manage unload event to prevent leaving with unsaved changes or uploads in progress
const beforeUnloadHandler = (event) => {
  if (editorDirty || Uploader.queues.length > 0 || Uploader.runnings > 0) {
    event.preventDefault();
    event.returnValue = "";
    return ""; // for some browsers
  }
};

async function initialize() {
  const $indexData = document.getElementById("index-data");
  if (!$indexData) {
    alert("No data");
    return;
  }

  DATA = JSON.parse(decodeBase64($indexData.innerHTML));
  DIR_EMPTY_NOTE = PARAMS.q
    ? "No results"
    : DATA.dir_exists
      ? "Empty folder"
      : "Folder will be created when a file is uploaded";

  await ready();
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", initialize, {
    once: true,
  });
} else {
  queueMicrotask(initialize);
}

async function ready() {
  $pathsTable = document.querySelector(".paths-table");
  $pathsTableHead = document.querySelector(".paths-table thead");
  $pathsTableBody = document.querySelector(".paths-table tbody");
  $pathsGrid = document.querySelector(".paths-grid");
  $uploadersTable = document.querySelector(".uploaders-table");
  $uploadersBody = $uploadersTable.querySelector("tbody");
  document.querySelector(".uploaders-close")?.addEventListener("click", () => {
    $uploadersTable.classList.add("hidden");
  });
  $emptyFolder = document.querySelector(".empty-folder");
  $editor = document.querySelector(".editor");
  $editorShell = document.querySelector(".editor-shell");
  $editorHighlight = document.querySelector(".editor-highlight");
  $loginBtn = document.querySelector(".login-btn");
  $logoutBtn = document.querySelector(".logout-btn");
  $userName = document.querySelector(".user-name");
  $taskStatusBar = document.querySelector(".status-bar");
  $taskStatusIcon = document.getElementById("taskStatusIcon");
  $taskStatusSummary = document.getElementById("taskStatusSummary");
  $taskList = document.getElementById("taskList");
  $taskClearBtn = document.getElementById("taskClearBtn");
  $trashList = document.getElementById("trashList");
  $trashEmptyBtn = document.getElementById("trashEmptyBtn");
  $toastContainer = document.getElementById("toastContainer");

  viewMode = loadViewMode();
  sessionFinished = loadSessionFinished();
  clipboardState = loadClipboard();
  setupTaskUI();
  setupTrashUI();
  setupBucketUI();
  setupConflictModal();
  setupInfoModal();
  setupRenameModal();
  setupBulkRenameModal();
  setupUnsavedModal();
  setupNavigationButtons();
  setupThemeWatcher();

  window.addEventListener("beforeunload", beforeUnloadHandler);

  addBreadcrumb(DATA.href, DATA.uri_prefix);
  setupAbout();

  if (DATA.kind === "Index") {
    document.title = `Index of ${DATA.href} - duck-fs`;
    document.querySelector(".index-page").classList.remove("hidden");

    await setupIndexPage();
  } else if (DATA.kind === "Edit") {
    document.title = `Edit ${DATA.href} - duck-fs`;
    document.querySelector(".editor-page").classList.remove("hidden");

    await setupEditorPage();
  } else if (DATA.kind === "View") {
    document.title = `View ${DATA.href} - duck-fs`;
    document.querySelector(".editor-page").classList.remove("hidden");

    await setupEditorPage();
  }

  startTaskUpdates();
}

let aboutCheckSeq = 0;
let aboutLatestStatus = null;
let aboutUpgradeInFlight = false;

function setupAbout() {
  const currentEl = document.getElementById("appVersion");
  if (currentEl && DATA.version) currentEl.textContent = `v${DATA.version}`;
  const aboutBtn = document.getElementById("aboutBtn");
  const modalEl = document.getElementById("aboutModal");
  const upgradeBtn = document.getElementById("aboutUpgradeBtn");
  if (!modalEl || !upgradeBtn) {
    aboutBtn?.addEventListener("click", () => {
      alert(`duck-fs v${DATA.version || ""}`);
    });
    return;
  }
  aboutBtn?.addEventListener("click", openAboutModal);
  upgradeBtn.addEventListener("click", upgradeAboutApplication);
  modalEl.addEventListener("hidden.bs.modal", () => {
    if (!aboutUpgradeInFlight) resetAboutModal();
  });
}

function aboutUrl(path) {
  return `${DATA.uri_prefix}__duck-fs__/${path}`;
}

function openAboutModal() {
  const modalEl = document.getElementById("aboutModal");
  if (!modalEl || !window.bootstrap?.Modal) {
    alert(`duck-fs v${DATA.version || ""}`);
    return;
  }
  const modal = window.bootstrap.Modal.getOrCreateInstance(modalEl);
  if (!aboutUpgradeInFlight) {
    resetAboutModal();
    modal.show();
    loadAboutVersionInfo();
  } else {
    modal.show();
  }
}

function resetAboutModal() {
  aboutCheckSeq++;
  aboutLatestStatus = null;
  setAboutError("");
  setAboutStatus("");
  const latestEl = document.getElementById("aboutLatestVersion");
  if (latestEl) latestEl.textContent = "Checking…";
  const upgradeBtn = document.getElementById("aboutUpgradeBtn");
  if (upgradeBtn) {
    upgradeBtn.disabled = true;
    upgradeBtn.textContent = "Upgrade";
  }
  const currentEl = document.getElementById("appVersion");
  if (currentEl && DATA.version) currentEl.textContent = `v${DATA.version}`;
}

function setAboutError(message) {
  const el = document.getElementById("aboutError");
  if (!el) return;
  el.textContent = message || "";
  el.classList.toggle("hidden", !message);
}

function setAboutStatus(message, variant = "") {
  const el = document.getElementById("aboutStatus");
  if (!el) return;
  el.textContent = message || "";
  el.classList.toggle("hidden", !message);
  el.classList.remove("text-success", "text-secondary", "text-danger");
  if (variant) el.classList.add(`text-${variant}`);
}

async function readJsonResponse(res) {
  const text = await res.text();
  let data = null;
  try {
    data = text ? JSON.parse(text) : null;
  } catch {}
  if (!res.ok) {
    const message =
      data?.error ||
      data?.message ||
      text ||
      `Request failed with status ${res.status}`;
    const err = new Error(message);
    err.code = res.headers.get("x-duck-fs-error-code");
    throw err;
  }
  return data || {};
}

async function loadAboutVersionInfo() {
  const seq = ++aboutCheckSeq;
  const latestEl = document.getElementById("aboutLatestVersion");
  const upgradeBtn = document.getElementById("aboutUpgradeBtn");
  setAboutError("");
  setAboutStatus("");
  if (latestEl) latestEl.textContent = "Checking…";
  if (upgradeBtn) {
    upgradeBtn.disabled = true;
    upgradeBtn.textContent = "Upgrade";
  }
  try {
    const res = await fetch(aboutUrl("version"));
    const data = await readJsonResponse(res);
    if (seq !== aboutCheckSeq) return;
    applyAboutUpdateStatus(data);
  } catch (err) {
    if (seq !== aboutCheckSeq) return;
    if (latestEl) latestEl.textContent = "Unavailable";
    if (upgradeBtn) {
      upgradeBtn.disabled = true;
      upgradeBtn.textContent = "Upgrade";
    }
    setAboutError(`Could not check for updates: ${err.message}`);
  }
}

function applyAboutUpdateStatus(data) {
  aboutLatestStatus = data;
  const latestEl = document.getElementById("aboutLatestVersion");
  const upgradeBtn = document.getElementById("aboutUpgradeBtn");
  const currentEl = document.getElementById("appVersion");
  const releaseLink = document.getElementById("aboutReleaseLink");
  if (data.current_version && currentEl) {
    currentEl.textContent = `v${data.current_version}`;
  }
  if (data.release_url && releaseLink) releaseLink.href = data.release_url;
  if (!data.latest_version) {
    if (latestEl) latestEl.textContent = "Unavailable";
    if (upgradeBtn) {
      upgradeBtn.disabled = true;
      upgradeBtn.textContent = "Upgrade";
    }
    setAboutError(data.error || "Could not check for updates.");
    return;
  }
  if (latestEl) latestEl.textContent = `v${data.latest_version}`;
  if (!data.update_available) {
    setAboutStatus("You are running the latest version.", "success");
    if (upgradeBtn) {
      upgradeBtn.disabled = true;
      upgradeBtn.textContent = "Up to date";
    }
    return;
  }
  if (!data.can_upgrade) {
    setAboutError(
      data.error || "Self-upgrade is not available for this build.",
    );
    if (upgradeBtn) {
      upgradeBtn.disabled = true;
      upgradeBtn.textContent = "Upgrade unavailable";
    }
    return;
  }
  setAboutStatus(`Version v${data.latest_version} is available.`, "secondary");
  if (upgradeBtn) {
    upgradeBtn.disabled = false;
    upgradeBtn.textContent = `Upgrade to v${data.latest_version}`;
  }
}

function setAboutDismissDisabled(disabled) {
  const closeBtn = document.getElementById("aboutCloseBtn");
  if (closeBtn) closeBtn.disabled = disabled;
  document
    .querySelectorAll("#aboutModal [data-bs-dismiss='modal']")
    .forEach((el) => {
      if (el.id !== "aboutCloseBtn") el.disabled = disabled;
    });
}

async function upgradeAboutApplication() {
  if (aboutUpgradeInFlight) return;
  aboutUpgradeInFlight = true;
  setAboutError("");
  setAboutStatus("");
  const upgradeBtn = document.getElementById("aboutUpgradeBtn");
  if (upgradeBtn) {
    upgradeBtn.disabled = true;
    upgradeBtn.textContent = "Upgrading…";
  }
  setAboutDismissDisabled(true);
  try {
    await checkAuth();
    const res = await fetch(aboutUrl("upgrade"), { method: "POST" });
    const data = await readJsonResponse(res);
    if (data.status === "up-to-date") {
      if (data.version) {
        const latestEl = document.getElementById("aboutLatestVersion");
        if (latestEl) latestEl.textContent = `v${data.version}`;
      }
      setAboutStatus("You are already running the latest version.", "success");
      if (upgradeBtn) upgradeBtn.textContent = "Up to date";
    } else {
      const nextVersion = String(data.version || "").replace(/^v/i, "");
      const currentVersion = data.current_version || DATA.version;
      const currentEl = document.getElementById("appVersion");
      if (currentVersion && currentEl) {
        currentEl.textContent = `v${currentVersion}`;
      }
      setAboutStatus(
        `Upgraded to v${nextVersion}. Restart duck-fs to use the new version.`,
        "success",
      );
      if (upgradeBtn) {
        upgradeBtn.disabled = true;
        upgradeBtn.textContent = "Restart required";
      }
      aboutLatestStatus = null;
    }
  } catch (err) {
    setAboutError(`Upgrade failed: ${err.message}`);
    if (upgradeBtn) {
      upgradeBtn.disabled = false;
      upgradeBtn.textContent = "Retry upgrade";
    }
  } finally {
    aboutUpgradeInFlight = false;
    setAboutDismissDisabled(false);
  }
}

function setupThemeWatcher() {
  if (!window.matchMedia) return;
  const media = window.matchMedia("(prefers-color-scheme: dark)");
  const apply = () => {
    document.documentElement.setAttribute(
      "data-bs-theme",
      media.matches ? "dark" : "light",
    );
  };
  if (media.addEventListener) {
    media.addEventListener("change", apply);
  } else if (media.addListener) {
    media.addListener(apply);
  }
}

function loadViewMode() {
  try {
    const value = localStorage.getItem(VIEW_STORAGE_KEY);
    if (value === "grid" || value === "list") return value;
  } catch {}
  return "list";
}

function getNavHistoryIndex() {
  const state = window.history.state;
  if (
    state &&
    typeof state === "object" &&
    Number.isInteger(state.duckFsIndex) &&
    state.duckFsIndex >= 0
  ) {
    return state.duckFsIndex;
  }
  return null;
}

function readStoredNavHistory() {
  try {
    const raw = sessionStorage.getItem(NAV_HISTORY_STORAGE_KEY);
    if (!raw) return null;
    const value = JSON.parse(raw);
    if (
      Number.isInteger(value?.index) &&
      Number.isInteger(value?.max) &&
      value.index >= 0 &&
      value.max >= value.index
    ) {
      return value;
    }
  } catch {}
  return null;
}

function saveStoredNavHistory() {
  try {
    sessionStorage.setItem(NAV_HISTORY_STORAGE_KEY, JSON.stringify(navHistory));
  } catch {}
}

function initializeNavHistory() {
  const entryIndex = getNavHistoryIndex();
  if (entryIndex !== null) {
    const stored = readStoredNavHistory();
    navHistory = {
      index: entryIndex,
      max: Math.max(entryIndex, stored ? stored.max : entryIndex),
    };
  } else {
    const stored = readStoredNavHistory();
    const index = stored && window.history.length > 1 ? stored.index + 1 : 0;
    navHistory = { index, max: index };
    const state =
      window.history.state && typeof window.history.state === "object"
        ? { ...window.history.state, duckFsIndex: index }
        : { duckFsIndex: index };
    try {
      window.history.replaceState(state, "");
    } catch {}
  }
  saveStoredNavHistory();
}

function syncNavHistoryFromEntry() {
  const entryIndex = getNavHistoryIndex();
  if (entryIndex === null) {
    initializeNavHistory();
  } else {
    const stored = readStoredNavHistory();
    navHistory = {
      index: entryIndex,
      max: Math.max(entryIndex, stored ? stored.max : entryIndex),
    };
    saveStoredNavHistory();
  }
  updateNavigationButtons();
}

function updateNavigationButtons() {
  const $back = document.getElementById("navBackBtn");
  const $forward = document.getElementById("navForwardBtn");
  if (!$back || !$forward) return;
  const canGoBack =
    navHistory.index > 0 || (navHistory.max === 0 && window.history.length > 1);
  const canGoForward = navHistory.index < navHistory.max;
  $back.disabled = !canGoBack;
  $forward.disabled = !canGoForward;
}

function setupNavigationButtons() {
  initializeNavHistory();
  const $back = document.getElementById("navBackBtn");
  const $forward = document.getElementById("navForwardBtn");
  if ($back) {
    $back.addEventListener("click", async () => {
      if ($back.disabled || !(await guardEditorLeave())) return;
      window.history.back();
    });
  }
  if ($forward) {
    $forward.addEventListener("click", async () => {
      if ($forward.disabled || !(await guardEditorLeave())) return;
      window.history.forward();
    });
  }
  window.addEventListener("popstate", syncNavHistoryFromEntry);
  window.addEventListener("pageshow", syncNavHistoryFromEntry);
  updateNavigationButtons();
}

function saveViewMode(mode) {
  try {
    localStorage.setItem(VIEW_STORAGE_KEY, mode);
  } catch {}
}

function loadSessionFinished() {
  try {
    const raw = sessionStorage.getItem(SESSION_FINISHED_KEY);
    if (!raw) return new Set();
    const ids = JSON.parse(raw);
    if (!Array.isArray(ids)) return new Set();
    return new Set(ids.filter((id) => Number.isInteger(id)));
  } catch {
    return new Set();
  }
}

function saveSessionFinished() {
  try {
    sessionStorage.setItem(
      SESSION_FINISHED_KEY,
      JSON.stringify([...sessionFinished]),
    );
  } catch {}
}

function markTaskFinished(id) {
  sessionFinished.add(id);
  saveSessionFinished();
}

function loadClipboard() {
  try {
    const raw = sessionStorage.getItem(CLIPBOARD_STORAGE_KEY);
    if (!raw) return null;
    const value = JSON.parse(raw);
    if (!value || (value.action !== "copy" && value.action !== "move"))
      return null;
    const rawSources = Array.isArray(value.sources)
      ? value.sources
      : typeof value.source === "string"
        ? [value.source]
        : [];
    const sources = [];
    for (const source of rawSources) {
      if (typeof source !== "string" || !source.startsWith("/")) continue;
      if (!sources.includes(source)) sources.push(source);
    }
    if (sources.length === 0) return null;
    return { action: value.action, sources };
  } catch {
    return null;
  }
}

function clipboardSources() {
  return clipboardState ? clipboardState.sources : [];
}

function saveClipboard() {
  try {
    if (clipboardState && clipboardState.sources.length > 0) {
      const value =
        clipboardState.sources.length === 1
          ? { action: clipboardState.action, source: clipboardState.sources[0] }
          : { action: clipboardState.action, sources: clipboardState.sources };
      sessionStorage.setItem(CLIPBOARD_STORAGE_KEY, JSON.stringify(value));
    } else {
      sessionStorage.removeItem(CLIPBOARD_STORAGE_KEY);
    }
  } catch {}
}

function setClipboard(action, source) {
  const rawSources = Array.isArray(source) ? source : [source];
  const sources = [];
  for (const item of rawSources) {
    if (typeof item !== "string" || !item.startsWith("/")) continue;
    if (!sources.includes(item)) sources.push(item);
  }
  if (sources.length === 0) {
    clearClipboard();
    return;
  }
  clipboardState = { action, sources };
  saveClipboard();
  updatePasteButton();
}

function clearClipboard() {
  clipboardState = null;
  saveClipboard();
  updatePasteButton();
}

function removeClipboardSources(removedSources) {
  if (!clipboardState) return;
  const remaining = clipboardState.sources.filter(
    (source) => !removedSources.includes(source),
  );
  if (remaining.length === 0) {
    clearClipboard();
    return;
  }
  clipboardState = { action: clipboardState.action, sources: remaining };
  saveClipboard();
  updatePasteButton();
}

function rootPathBaseName(path) {
  const parts = String(path)
    .split("/")
    .filter((part) => part.length > 0);
  return parts.length > 0 ? parts[parts.length - 1] : "";
}

function updatePasteButton() {
  const $pasteBtn = document.querySelector(".paste");
  if (!$pasteBtn) return;
  const isIndex = !!DATA && DATA.kind === "Index";
  const sources = clipboardSources();
  const hasClipboard = sources.length > 0;
  const action = clipboardState?.action === "move" ? "move" : "copy";
  $pasteBtn.classList.toggle(
    "btn-outline-warning",
    clipboardState?.action === "move",
  );
  $pasteBtn.classList.toggle(
    "btn-outline-primary",
    clipboardState?.action !== "move",
  );
  $pasteBtn.classList.toggle("severity-warning", clipboardState?.action === "move");
  $pasteBtn.classList.toggle("severity-primary", clipboardState?.action !== "move");
  const canPaste = isIndex && hasClipboard && !!DATA.allow_upload;
  $pasteBtn.disabled = !canPaste;
  if (!canPaste) {
    if (!isIndex || !hasClipboard) {
      $pasteBtn.title = "Nothing to paste. Use Copy or Move on an item first.";
      $pasteBtn.setAttribute("aria-label", "Paste");
    } else {
      $pasteBtn.title = "Cannot paste into a read-only folder";
      $pasteBtn.setAttribute("aria-label", "Paste");
    }
    return;
  }
  if (sources.length === 1) {
    const name = rootPathBaseName(sources[0]) || sources[0];
    $pasteBtn.title = `Paste ${action} of ${sources[0]} into this folder`;
    $pasteBtn.setAttribute("aria-label", `Paste ${action} ${name}`);
  } else {
    $pasteBtn.title = `Paste ${action} of ${sources.length} items into this folder`;
    $pasteBtn.setAttribute(
      "aria-label",
      `Paste ${action} ${sources.length} items`,
    );
  }
}

function setupPaste() {
  const $pasteBtn = document.querySelector(".paste");
  if (!$pasteBtn) return;
  $pasteBtn.classList.remove("hidden");
  $pasteBtn.addEventListener("click", pasteClipboard);
  updatePasteButton();
}

/* Multiple selection mode */

/**
 * Mirror the sticky header's height into `--duck-fs-head-height` so the
 * selection bar can stick to its bottom edge while scrolling a long list.
 * The header height varies (it wraps on narrow screens and grows as
 * controls appear), so track it with a ResizeObserver.
 */
function setupStickySelectionBar() {
  const head = document.querySelector(".head");
  if (!head) return;
  const syncHeadHeight = () => {
    document.documentElement.style.setProperty(
      "--duck-fs-head-height",
      `${head.offsetHeight}px`,
    );
  };
  syncHeadHeight();
  if (typeof ResizeObserver !== "undefined") {
    new ResizeObserver(syncHeadHeight).observe(head);
  } else {
    window.addEventListener("resize", syncHeadHeight);
  }
}

function setupSelectionMode() {
  setupStickySelectionBar();
  $selectToggle = document.querySelector(".select-toggle");
  $selectionBar = document.getElementById("selectionBar");
  $selectAllCheckbox = document.getElementById("selectAllCheckbox");
  $selectionCount = document.getElementById("selectionCount");
  $selectionDoneBtn = document.getElementById("selectionDoneBtn");
  if (
    !$selectToggle ||
    !$selectionBar ||
    !$selectAllCheckbox ||
    !$selectionDoneBtn
  )
    return;

  const hasSelectable =
    Array.isArray(DATA.paths) &&
    DATA.paths.some((file) => file && (file.allow_upload || file.allow_delete));
  $selectToggle.classList.remove("hidden");
  $selectToggle.disabled = !hasSelectable;
  $selectToggle.title = hasSelectable
    ? "Select items"
    : "No selectable items in this folder";
  $selectToggle.setAttribute("aria-label", "Select items");
  $selectToggle.addEventListener("click", () => {
    if (!$selectToggle.disabled) setSelectionMode(!selectionMode);
  });
  $selectionDoneBtn.addEventListener("click", () => setSelectionMode(false));
  $selectAllCheckbox.addEventListener("change", () => {
    selectedIndexes.clear();
    if ($selectAllCheckbox.checked && DATA.paths) {
      for (let i = 0; i < DATA.paths.length; i++) {
        if (DATA.paths[i]) selectedIndexes.add(i);
      }
    }
    syncSelectionDom();
  });
  $selectionBar.querySelectorAll("[data-selection-action]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const action = btn.dataset.selectionAction;
      if (action === "copy") copySelectedPaths();
      else if (action === "move") moveSelectedPaths();
      else if (action === "rename") renameSelectedPaths();
      else if (action === "delete") deleteSelectedPaths();
      else if (action === "bucket") addSelectedToBucket();
    });
  });
  $pathsTableBody.addEventListener("change", handlePathSelectionChange);
  $pathsGrid.addEventListener("change", handlePathSelectionChange);
  $pathsTableBody.addEventListener("click", handlePathSelectionClick);
  $pathsGrid.addEventListener("click", handlePathSelectionClick);
  updateSelectionUI();
}

function selectedEntries() {
  if (!DATA || !DATA.paths) return [];
  const entries = [];
  for (const index of [...selectedIndexes].sort((a, b) => a - b)) {
    const file = DATA.paths[index];
    if (file) entries.push({ index, file });
  }
  return entries;
}

function setSelectionMode(enabled) {
  selectionMode = !!enabled && !!DATA && DATA.kind === "Index";
  if (!selectionMode) selectedIndexes.clear();
  const $indexPage = document.querySelector(".index-page");
  if ($indexPage) $indexPage.classList.toggle("selection-mode", selectionMode);
  if ($selectionBar) $selectionBar.classList.toggle("hidden", !selectionMode);
  if ($selectToggle) {
    $selectToggle.classList.toggle("active", selectionMode);
    $selectToggle.setAttribute(
      "aria-pressed",
      selectionMode ? "true" : "false",
    );
    $selectToggle.title = selectionMode
      ? "Exit selection mode"
      : "Select items";
    $selectToggle.setAttribute(
      "aria-label",
      selectionMode ? "Exit selection mode" : "Select items",
    );
  }
  syncSelectionDom();
}

function syncSelectionDom() {
  document.querySelectorAll(".path-select-checkbox").forEach((checkbox) => {
    const index = Number(checkbox.dataset.pathIndex);
    const checked = selectedIndexes.has(index);
    checkbox.checked = checked;
    const container = checkbox.closest(
      "tr[data-path-index], .path-card[data-path-index]",
    );
    if (container) container.classList.toggle("selected", checked);
  });
  updateSelectionUI();
}

function handlePathSelectionChange(event) {
  const checkbox = event.target.closest(".path-select-checkbox");
  if (!checkbox) return;
  const index = Number(checkbox.dataset.pathIndex);
  if (!Number.isInteger(index) || !DATA.paths || !DATA.paths[index]) return;
  if (checkbox.checked) selectedIndexes.add(index);
  else selectedIndexes.delete(index);
  syncSelectionDom();
}

function handlePathSelectionClick(event) {
  if (!selectionMode) return;
  if (event.target.closest(".path-select-checkbox")) return;
  const container = event.target.closest(
    "tr[data-path-index], .path-card[data-path-index]",
  );
  if (!container) return;
  event.preventDefault();
  const index = Number(container.dataset.pathIndex);
  if (!Number.isInteger(index) || !DATA.paths || !DATA.paths[index]) return;
  if (selectedIndexes.has(index)) selectedIndexes.delete(index);
  else selectedIndexes.add(index);
  syncSelectionDom();
}

function updateSelectionUI() {
  if (!$selectionBar) return;
  const entries = selectedEntries();
  const total = DATA.paths ? DATA.paths.filter((file) => !!file).length : 0;
  if ($selectionCount)
    $selectionCount.textContent = `${entries.length} selected`;
  if ($selectAllCheckbox) {
    $selectAllCheckbox.disabled = total === 0;
    $selectAllCheckbox.checked = total > 0 && entries.length === total;
    $selectAllCheckbox.indeterminate =
      entries.length > 0 && entries.length < total;
  }
  const canCopy =
    entries.length > 0 && entries.every(({ file }) => file.allow_upload);
  const canMove =
    entries.length > 0 &&
    entries.every(({ file }) => file.allow_upload && file.allow_delete);
  const canRename =
    entries.length > 0 && entries.every(({ file }) => canRenameFile(file));
  const canDelete =
    entries.length > 0 && entries.every(({ file }) => file.allow_delete);
  setBulkActionState("copy", canCopy, entries.length);
  setBulkActionState("move", canMove, entries.length);
  setBulkActionState("rename", canRename, entries.length);
  setBulkActionState("delete", canDelete, entries.length);
  setBulkActionState("bucket", entries.length > 0, entries.length);
}

function setBulkActionState(action, enabled, count) {
  if (!$selectionBar) return;
  const btn = $selectionBar.querySelector(
    `[data-selection-action="${action}"]`,
  );
  if (!btn) return;
  btn.disabled = !enabled;
  let title;
  if (count === 0) {
    title = `Select items to ${action}`;
  } else if (!enabled) {
    title = `Cannot ${action}: some selected items are read-only`;
  } else {
    title = `${capitalize(action)} ${count} selected item${count === 1 ? "" : "s"}`;
  }
  btn.title = title;
  btn.setAttribute("aria-label", `${capitalize(action)} selected`);
}

function selectedRootPaths() {
  return selectedEntries().map(({ file }) =>
    joinRootPath(DATA.href, file.name),
  );
}

function addSelectedToBucket() {
  addToBucket(
    selectedEntries().map(({ file }) => ({
      path: joinRootPath(DATA.href, file.name),
      dir: isDirectoryPathType(file.path_type),
    })),
  );
}

function copySelectedPaths() {
  const entries = selectedEntries();
  if (entries.length === 0 || !entries.every(({ file }) => file.allow_upload))
    return;
  const sources = selectedRootPaths();
  setClipboard("copy", sources);
  if (sources.length === 1) {
    showToast(
      `Copied ${sources[0]}. Navigate to a destination folder and click Paste.`,
      "primary",
    );
  } else {
    showToast(
      `Copied ${sources.length} items. Navigate to a destination folder and click Paste.`,
      "primary",
    );
  }
  setSelectionMode(false);
}

function moveSelectedPaths() {
  const entries = selectedEntries();
  if (
    entries.length === 0 ||
    !entries.every(({ file }) => file.allow_upload && file.allow_delete)
  )
    return;
  const sources = selectedRootPaths();
  setClipboard("move", sources);
  if (sources.length === 1) {
    showToast(
      `Ready to move ${sources[0]}. Navigate to a destination folder and click Paste.`,
      "primary",
    );
  } else {
    showToast(
      `Ready to move ${sources.length} items. Navigate to a destination folder and click Paste.`,
      "primary",
    );
  }
  setSelectionMode(false);
}

function renameSelectedPaths() {
  const entries = selectedEntries();
  if (entries.length === 0 || !entries.every(({ file }) => canRenameFile(file)))
    return;
  if (entries.length === 1) {
    openRenameModal(entries[0].index);
    return;
  }
  openBulkRenameModal();
}

/* Drag and drop move */

const PATH_DRAG_MIME = "application/x-duck-fs-paths";
const PATH_DRAG_TEXT_MIME = "text/plain";

/** @type {{ sources: string[], action: "move" } | null} */
let pathDragState = null;
/** @type {Element|null} */
let pathDropTarget = null;
/** @type {HTMLElement|null} */
let pathDragGhost = null;

function canMovePathItem(file) {
  return !!(file && file.allow_upload && file.allow_delete);
}

/**
 * True while one of our own path drags is in progress. Used to keep the
 * upload dropzone from hijacking (or cancelling) the internal drag.
 */
function isInternalPathDrag() {
  return !!pathDragState;
}

/**
 * Whether `child` is `parent` itself or lives below it.
 * @param {string} parent
 * @param {string} child
 */
function pathIsSameOrInside(parent, child) {
  const parentPath = normalizeHref(parent);
  const childPath = normalizeHref(child);
  if (parentPath === "/") return true;
  return childPath === parentPath || childPath.startsWith(`${parentPath}/`);
}

/**
 * Build move jobs for a drop, skipping no-ops and drops into the dragged
 * folder itself or one of its descendants.
 * @param {string[]} sources
 * @param {string} destinationDir
 */
function buildMoveJobs(sources, destinationDir) {
  const dir = normalizeHref(destinationDir);
  const jobs = [];
  for (const source of sources) {
    const name = rootPathBaseName(source);
    if (!name) continue;
    if (pathIsSameOrInside(source, dir)) continue;
    const destination = joinRootPath(dir, name);
    if (destination === source) continue;
    jobs.push({ source, destination });
  }
  return jobs;
}

/**
 * Paths to drag for a row: the whole selection when the row is selected,
 * otherwise just the row. Read-only entries never start a drag.
 * @param {number} index
 */
function dragSourcesForIndex(index) {
  const file = DATA.paths && DATA.paths[index];
  if (!file) return [];
  if (selectedIndexes.has(index)) {
    const entries = selectedEntries();
    if (
      entries.length > 0 &&
      entries.every((entry) => canMovePathItem(entry.file))
    ) {
      return entries.map((entry) => joinRootPath(DATA.href, entry.file.name));
    }
    return [];
  }
  if (!canMovePathItem(file)) return [];
  return [joinRootPath(DATA.href, file.name)];
}

function pathRowFromEvent(event) {
  return event.target.closest("tr[data-path-index], .path-card[data-path-index]");
}

/**
 * The folder a row can receive drops into, or null when it is not a folder
 * the current account may write to.
 * @param {Element|null} row
 */
function rowDropDestination(row) {
  if (!row || !DATA.paths) return null;
  const file = DATA.paths[Number(row.dataset.pathIndex)];
  if (!file || !isDirectoryPathType(file.path_type)) return null;
  if (!file.allow_upload) return null;
  return joinRootPath(DATA.href, file.name);
}

function writePathDragData(dataTransfer, sources) {
  if (!dataTransfer) return;
  dataTransfer.effectAllowed = "move";
  dataTransfer.setData(
    PATH_DRAG_MIME,
    JSON.stringify({ action: "move", sources }),
  );
  dataTransfer.setData(PATH_DRAG_TEXT_MIME, sources.join("\n"));
}

/**
 * Read the dragged paths back from a drop. Prefers the JSON payload and
 * falls back to newline separated absolute paths in text/plain.
 * @param {DataTransfer|null} dataTransfer
 */
function readPathDragData(dataTransfer) {
  if (!dataTransfer) return null;
  const types = Array.from(dataTransfer.types || []);
  const hasPathType = types.includes(PATH_DRAG_MIME);
  /** @type {string[]} */
  let sources = [];
  const raw = hasPathType ? dataTransfer.getData(PATH_DRAG_MIME) : "";
  if (raw) {
    try {
      const parsed = JSON.parse(raw);
      if (parsed && Array.isArray(parsed.sources)) sources = parsed.sources;
    } catch {}
  }
  if (sources.length === 0 && hasPathType) {
    const text = dataTransfer.getData(PATH_DRAG_TEXT_MIME);
    if (text) {
      const lines = text
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean);
      if (lines.length > 0 && lines.every((line) => line.startsWith("/"))) {
        sources = lines;
      }
    }
  }
  sources = sources.filter(
    (source) => typeof source === "string" && source.startsWith("/"),
  );
  if (sources.length === 0) return null;
  return { action: "move", sources };
}

function droppedPathSources(event) {
  if (pathDragState) return pathDragState.sources;
  const payload = readPathDragData(event.dataTransfer);
  return payload ? payload.sources : [];
}

function showPathDragGhost(dataTransfer, sources) {
  clearPathDragGhost();
  if (!dataTransfer || typeof dataTransfer.setDragImage !== "function") return;
  const ghost = document.createElement("div");
  ghost.className = "path-drag-ghost";
  const label =
    sources.length === 1
      ? escapeHtml(rootPathBaseName(sources[0]))
      : `<span class="path-drag-ghost-label">Move</span><span class="path-drag-ghost-count">${sources.length}</span>`;
  ghost.innerHTML = `<span class="path-drag-ghost-icon">${ICONS.move}</span>${sources.length === 1 ? `<span class="path-drag-ghost-label">${label}</span>` : label}`;
  document.body.appendChild(ghost);
  pathDragGhost = ghost;
  try {
    dataTransfer.setDragImage(ghost, 12, 12);
  } catch {}
}

function clearPathDragGhost() {
  if (pathDragGhost && pathDragGhost.parentNode) {
    pathDragGhost.parentNode.removeChild(pathDragGhost);
  }
  pathDragGhost = null;
}

function markDraggingSources(sources) {
  clearDraggingSources();
  document
    .querySelectorAll("tr[data-path-index], .path-card[data-path-index]")
    .forEach((el) => {
      const file = DATA.paths && DATA.paths[Number(el.dataset.pathIndex)];
      if (!file) return;
      if (sources.includes(joinRootPath(DATA.href, file.name))) {
        el.classList.add("path-dragging");
      }
    });
}

function clearDraggingSources() {
  document.querySelectorAll(".path-dragging").forEach((el) => {
    el.classList.remove("path-dragging");
  });
}

function setPathDropTarget(target) {
  if (pathDropTarget === target) return;
  clearPathDropTarget();
  pathDropTarget = target || null;
  if (pathDropTarget) pathDropTarget.classList.add("path-drop-target");
}

function clearPathDropTarget() {
  if (pathDropTarget) pathDropTarget.classList.remove("path-drop-target");
  pathDropTarget = null;
}

function handlePathDragStart(event) {
  if (!DATA || DATA.kind !== "Index" || !event.dataTransfer) return;
  const row = pathRowFromEvent(event);
  if (!row) return;
  const index = Number(row.dataset.pathIndex);
  const sources = dragSourcesForIndex(index);
  if (sources.length === 0) {
    event.preventDefault();
    if (selectedIndexes.has(index)) {
      showToast("Cannot move: some selected items are read-only", "warning");
    }
    return;
  }
  pathDragState = { sources, action: "move" };
  writePathDragData(event.dataTransfer, sources);
  markDraggingSources(sources);
  showPathDragGhost(event.dataTransfer, sources);
  clearPathDropTarget();
}

function handlePathDragEnd() {
  pathDragState = null;
  clearPathDropTarget();
  clearPathDragGhost();
  clearDraggingSources();
}

function handlePathDragKeydown(event) {
  if (event.key !== "Escape" || !pathDragState) return;
  pathDragState = null;
  clearPathDropTarget();
  clearPathDragGhost();
  clearDraggingSources();
}

function handlePathDragOver(event) {
  if (!pathDragState) return;
  const row = pathRowFromEvent(event);
  const destinationDir = rowDropDestination(row);
  if (
    !destinationDir ||
    buildMoveJobs(pathDragState.sources, destinationDir).length === 0
  ) {
    if (pathDropTarget && (!row || pathDropTarget === row)) {
      clearPathDropTarget();
    }
    return;
  }
  event.preventDefault();
  event.stopPropagation();
  if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
  setPathDropTarget(row);
}

function handlePathDragLeave(event) {
  if (!pathDropTarget) return;
  if (pathDropTarget.contains(event.relatedTarget)) return;
  clearPathDropTarget();
}

/**
 * Swallow drops outside row/breadcrumb targets so the browser never falls
 * back to its own drop action (e.g. navigating to a dragged link).
 */
function handleDocumentPathDragOver(event) {
  if (!pathDragState) return;
  event.preventDefault();
  if (event.dataTransfer) event.dataTransfer.dropEffect = "none";
}

function handleDocumentPathDrop(event) {
  if (!pathDragState) return;
  event.preventDefault();
}

async function handlePathDrop(event) {
  const row = pathRowFromEvent(event);
  const destinationDir = rowDropDestination(row);
  if (!destinationDir) return;
  const jobs = buildMoveJobs(droppedPathSources(event), destinationDir);
  if (jobs.length === 0) return;
  event.preventDefault();
  event.stopPropagation();
  clearPathDropTarget();
  await runTransferJobs("move", jobs);
}

function breadcrumbDropLink(event) {
  return event.target.closest(".breadcrumb > a[data-drop-path]");
}

function handleBreadcrumbDragOver(event) {
  if (!pathDragState) return;
  const link = breadcrumbDropLink(event);
  if (!link) return;
  const jobs = buildMoveJobs(pathDragState.sources, link.dataset.dropPath);
  if (jobs.length === 0) {
    if (pathDropTarget === link) clearPathDropTarget();
    return;
  }
  event.preventDefault();
  event.stopPropagation();
  if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
  setPathDropTarget(link);
}

function handleBreadcrumbDragLeave(event) {
  if (!pathDropTarget || !pathDropTarget.matches(".breadcrumb > a")) return;
  if (pathDropTarget.contains(event.relatedTarget)) return;
  clearPathDropTarget();
}

async function handleBreadcrumbDrop(event) {
  const link = breadcrumbDropLink(event);
  if (!link) return;
  const jobs = buildMoveJobs(droppedPathSources(event), link.dataset.dropPath);
  if (jobs.length === 0) return;
  event.preventDefault();
  event.stopPropagation();
  clearPathDropTarget();
  await runTransferJobs("move", jobs);
}

function setupPathDragAndDrop() {
  if (!DATA || DATA.kind !== "Index") return;
  for (const container of [$pathsTableBody, $pathsGrid]) {
    if (!container) continue;
    container.addEventListener("dragstart", handlePathDragStart);
    container.addEventListener("dragover", handlePathDragOver);
    container.addEventListener("dragleave", handlePathDragLeave);
    container.addEventListener("drop", handlePathDrop);
  }
  document.addEventListener("dragend", handlePathDragEnd);
  document.addEventListener("keydown", handlePathDragKeydown);
  document.addEventListener("dragover", handleDocumentPathDragOver);
  document.addEventListener("drop", handleDocumentPathDrop);
  const $breadcrumb = document.querySelector(".breadcrumb");
  if ($breadcrumb) {
    $breadcrumb.addEventListener("dragover", handleBreadcrumbDragOver);
    $breadcrumb.addEventListener("dragleave", handleBreadcrumbDragLeave);
    $breadcrumb.addEventListener("drop", handleBreadcrumbDrop);
  }
}

/* Context menu */

const CONTEXT_MENU_MARGIN = 8;

/** @type {Element|null} */
let $contextMenu = null;
/** @type {{ kind: "item" | "selection" | "background", index?: number } | null} */
let contextMenuTarget = null;
/** @type {Element|null} */
let contextMenuOpener = null;

function setupContextMenu() {
  $contextMenu = document.getElementById("contextMenu");
  const $indexPage = document.querySelector(".index-page");
  if (!$contextMenu || !$indexPage) return;

  document.addEventListener("contextmenu", handleContextMenuOpen);
  $contextMenu.addEventListener("click", handleContextMenuClick);
  $contextMenu.addEventListener("keydown", handleContextMenuNavigation);
  document.addEventListener(
    "pointerdown",
    handleContextMenuOutsidePointer,
    true,
  );
  document.addEventListener("keydown", handleContextMenuShortcut);
  document.addEventListener(
    "scroll",
    (event) => {
      if (
        isContextMenuOpen() &&
        event.target instanceof Node &&
        $contextMenu.contains(event.target)
      )
        return;
      closeContextMenu();
    },
    true,
  );
  window.addEventListener("resize", () => closeContextMenu());
  window.addEventListener("blur", () => closeContextMenu());
}

function isContextMenuOpen() {
  return !!$contextMenu && !$contextMenu.classList.contains("hidden");
}

function handleContextMenuOpen(event) {
  if (!DATA || DATA.kind !== "Index") return;
  const target = event.target;
  if (!(target instanceof Element)) return;
  if (
    target.closest(
      "textarea, select, [contenteditable='true'], input:not([type='checkbox']):not([type='radio']), .head, .selection-bar, .uploaders-wrapper, .modal, .offcanvas, .toast-container, .status-bar, .editor-page",
    )
  )
    return;
  const container = target.closest(
    "tr[data-path-index], .path-card[data-path-index]",
  );
  if (container) {
    const index = Number(container.dataset.pathIndex);
    if (!Number.isInteger(index) || !DATA.paths || !DATA.paths[index]) return;
    event.preventDefault();
    openItemOrSelectionContextMenu(index, event.clientX, event.clientY);
    return;
  }
  event.preventDefault();
  openContextMenu(
    backgroundContextMenuHtml(),
    { kind: "background" },
    event.clientX,
    event.clientY,
  );
}

function handleContextMenuShortcut(event) {
  if (!DATA || DATA.kind !== "Index") return;
  if (event.defaultPrevented) return;
  if (event.key === "Escape" && isContextMenuOpen()) {
    event.preventDefault();
    closeContextMenu(true);
    return;
  }
  const isMenuKey =
    event.key === "ContextMenu" || (event.shiftKey && event.key === "F10");
  if (!isMenuKey) return;
  const active = document.activeElement;
  if (!(active instanceof Element)) return;
  if (
    active.closest(
      ".head, .selection-bar, .modal, .offcanvas, .toast-container",
    )
  )
    return;

  const container = active.closest(
    "tr[data-path-index], .path-card[data-path-index]",
  );
  if (container) {
    const index = Number(container.dataset.pathIndex);
    if (!Number.isInteger(index) || !DATA.paths || !DATA.paths[index]) return;
    event.preventDefault();
    const rect = container.getBoundingClientRect();
    openItemOrSelectionContextMenu(
      index,
      rect.left + 16,
      rect.bottom,
      active,
    );
    return;
  }

  if (
    active.closest(
      ".paths-table-wrapper, .paths-grid, .empty-folder, .index-page, .main",
    )
  ) {
    event.preventDefault();
    const rect = active.getBoundingClientRect();
    openContextMenu(
      backgroundContextMenuHtml(),
      { kind: "background" },
      rect.left + 16,
      rect.bottom,
      active,
    );
  }
}

function openItemOrSelectionContextMenu(index, x, y, opener = null) {
  if (selectionMode) {
    if (!selectedIndexes.has(index)) {
      selectedIndexes.clear();
      selectedIndexes.add(index);
      syncSelectionDom();
    }
    openContextMenu(
      selectionContextMenuHtml(index),
      { kind: "selection", index },
      x,
      y,
      opener,
    );
    return;
  }
  openContextMenu(
    itemContextMenuHtml(index),
    { kind: "item", index },
    x,
    y,
    opener,
  );
}

function openContextMenu(html, target, x, y, opener = null) {
  if (!$contextMenu) return;
  if (isContextMenuOpen()) closeContextMenu();
  contextMenuTarget = target;
  const active = opener || document.activeElement;
  contextMenuOpener =
    active && active !== document.body && active !== document.documentElement
      ? active
      : null;
  $contextMenu.innerHTML = html;
  $contextMenu.classList.remove("hidden");
  $contextMenu.style.left = `${CONTEXT_MENU_MARGIN}px`;
  $contextMenu.style.top = `${CONTEXT_MENU_MARGIN}px`;
  const rect = $contextMenu.getBoundingClientRect();
  const maxX = Math.max(
    CONTEXT_MENU_MARGIN,
    window.innerWidth - rect.width - CONTEXT_MENU_MARGIN,
  );
  const maxY = Math.max(
    CONTEXT_MENU_MARGIN,
    window.innerHeight - rect.height - CONTEXT_MENU_MARGIN,
  );
  $contextMenu.style.left = `${Math.min(Math.max(CONTEXT_MENU_MARGIN, x), maxX)}px`;
  $contextMenu.style.top = `${Math.min(Math.max(CONTEXT_MENU_MARGIN, y), maxY)}px`;
  focusFirstContextMenuItem();
}

function closeContextMenu(restoreFocus = false) {
  if (!isContextMenuOpen()) return;
  $contextMenu.classList.add("hidden");
  $contextMenu.innerHTML = "";
  contextMenuTarget = null;
  const opener = contextMenuOpener;
  contextMenuOpener = null;
  if (restoreFocus && opener && document.contains(opener)) {
    opener.focus({ preventScroll: true });
  }
}

function handleContextMenuOutsidePointer(event) {
  if (!isContextMenuOpen()) return;
  if ($contextMenu.contains(event.target)) return;
  closeContextMenu();
}

function contextMenuNavigableItems() {
  if (!$contextMenu) return [];
  return [
    ...$contextMenu.querySelectorAll(
      '.context-menu-item:not([aria-disabled="true"])',
    ),
  ];
}

function focusFirstContextMenuItem() {
  if (!$contextMenu) return;
  const items = contextMenuNavigableItems();
  const target = items[0] || $contextMenu;
  target.focus({ preventScroll: true });
}

function handleContextMenuNavigation(event) {
  if (!isContextMenuOpen()) return;
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    closeContextMenu(true);
    return;
  }
  if (event.key === "Tab") {
    closeContextMenu();
    return;
  }
  if (
    event.key !== "ArrowDown" &&
    event.key !== "ArrowUp" &&
    event.key !== "Home" &&
    event.key !== "End"
  )
    return;
  event.preventDefault();
  const items = contextMenuNavigableItems();
  if (items.length === 0) return;
  const current = items.indexOf(document.activeElement);
  let next;
  if (event.key === "Home") {
    next = 0;
  } else if (event.key === "End") {
    next = items.length - 1;
  } else if (event.key === "ArrowDown") {
    next = current < 0 ? 0 : (current + 1) % items.length;
  } else {
    next = current <= 0 ? items.length - 1 : current - 1;
  }
  items[next].focus({ preventScroll: true });
}

function handleContextMenuClick(event) {
  if (!$contextMenu) return;
  const button = event.target.closest(".context-menu-item");
  if (!button || !$contextMenu.contains(button)) return;
  if (button.classList.contains("context-menu-summary")) return;
  if (button.getAttribute("aria-disabled") === "true") return;
  const action = button.dataset.contextAction;
  const target = contextMenuTarget;
  closeContextMenu(true);
  if (action && target) runContextMenuAction(action, target);
}

function runContextMenuAction(action, target) {
  const index = target.index;
  switch (action) {
    case "open":
      openPath(index);
      break;
    case "download":
      downloadItem(index);
      break;
    case "download-tar":
      downloadItem(index, "tar");
      break;
    case "download-tar-gz":
      downloadItem(index, "tar.gz");
      break;
    case "view":
      openPathWithQuery(index, "view");
      break;
    case "edit":
      openPathWithQuery(index, "edit");
      break;
    case "copy":
      copyPath(index);
      break;
    case "move":
      movePath(index);
      break;
    case "rename":
      openRenameModal(index);
      break;
    case "delete":
      deletePath(index);
      break;
    case "info":
      showItemInfo(index);
      break;
    case "copy-selected":
      copySelectedPaths();
      break;
    case "move-selected":
      moveSelectedPaths();
      break;
    case "rename-selected":
      renameSelectedPaths();
      break;
    case "delete-selected":
      deleteSelectedPaths();
      break;
    case "select-items":
      setSelectionMode(true);
      break;
    case "select-all":
      selectAllPaths();
      break;
    case "deselect-all":
      deselectAllPaths();
      break;
    case "done-selecting":
      setSelectionMode(false);
      break;
    case "paste":
      pasteClipboard();
      break;
    case "new-folder":
      promptNewFolder();
      break;
    case "new-folder-selection":
      promptNewFolderWithSelection();
      break;
    case "new-file":
      promptNewFile();
      break;
    case "bucket-add": {
      const file = DATA.paths && DATA.paths[target.index];
      if (file)
        addToBucket([
          {
            path: joinRootPath(DATA.href, file.name),
            dir: isDirectoryPathType(file.path_type),
          },
        ]);
      break;
    }
    case "bucket-add-selected": {
      addToBucket(
        selectedEntries().map(({ file }) => ({
          path: joinRootPath(DATA.href, file.name),
          dir: isDirectoryPathType(file.path_type),
        })),
      );
      break;
    }
    case "upload":
      document.getElementById("file")?.click();
      break;
    case "download-folder":
      downloadCurrentFolder();
      break;
    case "download-folder-tar":
      downloadCurrentFolder("tar");
      break;
    case "download-folder-tar-gz":
      downloadCurrentFolder("tar.gz");
      break;
    case "cleanup":
      document.querySelector(".cleanup-temp")?.click();
      break;
    case "refresh":
      location.reload();
      break;
  }
}

function openPath(index) {
  const file = DATA.paths && DATA.paths[index];
  if (!file) return;
  const isDir = isDirectoryPathType(file.path_type);
  const url = newUrl(file.name) + (isDir ? "/" : "");
  if (isDir) {
    window.location.href = url;
  } else {
    window.open(url, "_blank", "noopener");
  }
}

function openPathWithQuery(index, query) {
  const file = DATA.paths && DATA.paths[index];
  if (!file) return;
  window.open(`${newUrl(file.name)}?${query}`, "_blank", "noopener");
}

async function downloadItem(index, format = "zip") {
  const file = DATA.paths && DATA.paths[index];
  if (!file) return;
  const isDir = isDirectoryPathType(file.path_type);
  if (isDir && !DATA.allow_archive) return;
  const url = newUrl(file.name) + (isDir ? `/?${format}` : "");
  try {
    const downloadUrl = await withDownloadToken(url);
    triggerDownload(downloadUrl, isDir ? `${file.name}.${format}` : file.name);
  } catch (err) {
    alert(`Failed to download, ${err.message}`);
  }
}

async function downloadCurrentFolder(format = "zip") {
  if (!DATA || !DATA.allow_archive) return;
  try {
    const downloadUrl = await withDownloadToken(baseUrl() + `?${format}`);
    const name = rootPathBaseName(DATA.href) || "download";
    triggerDownload(downloadUrl, `${name}.${format}`);
  } catch (err) {
    alert(`Failed to download, ${err.message}`);
  }
}

function selectAllPaths() {
  if (!DATA.paths) return;
  if (!selectionMode) setSelectionMode(true);
  selectedIndexes.clear();
  for (let i = 0; i < DATA.paths.length; i++) {
    if (DATA.paths[i]) selectedIndexes.add(i);
  }
  syncSelectionDom();
}

function deselectAllPaths() {
  selectedIndexes.clear();
  syncSelectionDom();
}

function contextMenuHeader(text) {
  return `<div class="context-menu-header" role="presentation">${escapeHtml(text)}</div>`;
}

function contextMenuSeparator() {
  return `<div class="context-menu-separator" role="separator"></div>`;
}

function contextMenuItem(action, icon, label, options = {}) {
  const { disabled = false, title = "", danger = false } = options;
  const classes = ["context-menu-item"];
  if (danger) classes.push("context-menu-danger");
  const attrs = [
    `type="button"`,
    `class="${classes.join(" ")}"`,
    `role="menuitem"`,
    `data-context-action="${action}"`,
    `title="${escapeHtml(title || label)}"`,
  ];
  if (disabled) attrs.push(`aria-disabled="true"`, `tabindex="-1"`);
  return `<button ${attrs.join(" ")}>${icon}<span class="context-menu-label">${escapeHtml(label)}</span></button>`;
}

function itemContextMenuHtml(index) {
  const file = DATA.paths && DATA.paths[index];
  if (!file) return "";
  const isDir = isDirectoryPathType(file.path_type);
  const canCopy = !!file.allow_upload;
  const canMove = !!file.allow_upload && !!file.allow_delete;
  const canDelete = !!file.allow_delete;
  const canEdit = !isDir && canMove;
  const canWrite = !!DATA.allow_upload;
  const parts = [contextMenuHeader(file.name)];
  parts.push(
    contextMenuItem(
      "open",
      ICONS.open,
      isDir ? "Open" : "Open in new tab",
    ),
  );
  if (isDir) {
    if (DATA.allow_archive) {
      parts.push(`
        <details class="context-menu-group">
          <summary class="context-menu-item context-menu-summary">
            ${ICONS.download}<span class="context-menu-label">Download as…</span>
            <span class="context-menu-caret">▸</span>
          </summary>
          <div class="context-menu-submenu">
            ${contextMenuItem("download", ICONS.download, "Download as .zip")}
            ${contextMenuItem("download-tar", ICONS.download, "Download as .tar")}
            ${contextMenuItem("download-tar-gz", ICONS.download, "Download as .tar.gz")}
          </div>
        </details>
      `);
    }
  } else {
    parts.push(contextMenuItem("download", ICONS.download, "Download"));
    if (canEdit) {
      parts.push(contextMenuItem("edit", ICONS.edit, "Edit"));
    } else {
      parts.push(contextMenuItem("view", ICONS.view, "View"));
    }
  }
  parts.push(
    contextMenuItem("rename", ICONS.rename, "Rename…", {
      disabled: !canMove,
      title: canMove
        ? `Rename ${file.name}`
        : `Cannot rename: ${deniedReason(file, "rename")}`,
    }),
  );
  parts.push(contextMenuSeparator());
  parts.push(
    contextMenuItem("new-folder", ICONS.newFolder, "New folder", {
      disabled: !canWrite,
      title: canWrite
        ? "Create a new folder in this folder"
        : "New folder is unavailable in this folder",
    }),
    contextMenuItem("new-file", ICONS.newFile, "New file", {
      disabled: !canWrite,
      title: canWrite ? "New file" : "New file is unavailable in this folder",
    }),
    contextMenuItem("bucket-add", ICONS.copy, "Add to bucket", {
      title: `Add ${file.name} to selection bucket`,
    }),
  );
  parts.push(contextMenuSeparator());
  parts.push(
    contextMenuItem("copy", ICONS.copy, "Copy", {
      disabled: !canCopy,
      title: canCopy
        ? `Copy ${file.name}`
        : `Cannot copy: ${deniedReason(file, "copy")}`,
    }),
  );
  parts.push(
    contextMenuItem("move", ICONS.move, "Move", {
      disabled: !canMove,
      title: canMove
        ? `Move ${file.name}`
        : `Cannot move: ${deniedReason(file, "move")}`,
    }),
  );
  parts.push(
    contextMenuItem("delete", ICONS.delete, "Delete", {
      disabled: !canDelete,
      title: canDelete
        ? `Delete ${file.name}`
        : `Cannot delete: ${deniedReason(file, "delete")}`,
      danger: true,
    }),
  );
  parts.push(contextMenuSeparator());
  parts.push(contextMenuItem("info", ICONS.info, "Information"));
  return parts.join("");
}

function selectionContextMenuHtml(index) {
  const entries = selectedEntries();
  if (entries.length === 0) return itemContextMenuHtml(index);
  const canCopy = entries.every(({ file }) => file.allow_upload);
  const canMove = entries.every(
    ({ file }) => file.allow_upload && file.allow_delete,
  );
  const canRename = entries.every(({ file }) => canRenameFile(file));
  const canDelete = entries.every(({ file }) => file.allow_delete);
  const canWrite = !!DATA.allow_upload;
  const canGroupIntoFolder = canWrite && canMove;
  const total = DATA.paths ? DATA.paths.filter((file) => !!file).length : 0;
  const allSelected = total > 0 && entries.length === total;
  const parts = [contextMenuHeader(`${entries.length} selected`)];
  parts.push(
    contextMenuItem("copy-selected", ICONS.copy, "Copy selected", {
      disabled: !canCopy,
      title: canCopy
        ? `Copy ${entries.length} selected item${entries.length === 1 ? "" : "s"}`
        : "Cannot copy: some selected items are read-only",
    }),
  );
  parts.push(
    contextMenuItem("move-selected", ICONS.move, "Move selected", {
      disabled: !canMove,
      title: canMove
        ? `Move ${entries.length} selected item${entries.length === 1 ? "" : "s"}`
        : "Cannot move: some selected items are read-only",
    }),
  );
  parts.push(
    contextMenuItem(
      "rename-selected",
      ICONS.rename,
      entries.length === 1 ? "Rename…" : `Rename ${entries.length} items…`,
      {
        disabled: !canRename,
        title: canRename
          ? entries.length === 1
            ? `Rename ${entries[0].file.name}`
            : `Rename ${entries.length} selected items`
          : "Cannot rename: some selected items are read-only",
      },
    ),
  );
  parts.push(
    contextMenuItem("delete-selected", ICONS.delete, "Delete selected", {
      disabled: !canDelete,
      title: canDelete
        ? `Delete ${entries.length} selected item${entries.length === 1 ? "" : "s"}`
        : "Cannot delete: some selected items are read-only",
      danger: true,
    }),
  );
  parts.push(
    contextMenuItem("bucket-add-selected", ICONS.copy, "Add selected to bucket", {
      title: `Add ${entries.length} selected item${entries.length === 1 ? "" : "s"} to bucket`,
    }),
  );
  parts.push(contextMenuSeparator());
  parts.push(
    contextMenuItem("new-folder", ICONS.newFolder, "New folder", {
      disabled: !canWrite,
      title: canWrite
        ? "Create a new folder in this folder"
        : "New folder is unavailable in this folder",
    }),
    contextMenuItem("new-file", ICONS.newFile, "New file", {
      disabled: !canWrite,
      title: canWrite ? "New file" : "New file is unavailable in this folder",
    }),
  );
  const groupLabel =
    entries.length === 1
      ? "New folder with selected item…"
      : "New folder with selected items…";
  let groupTitle = `Create a new folder and move ${entries.length} selected item${entries.length === 1 ? "" : "s"} into it`;
  if (!canWrite) {
    groupTitle = "New folder is unavailable in this folder";
  } else if (!canMove) {
    groupTitle =
      "Cannot move selected items into a new folder: some selected items are read-only";
  }
  parts.push(
    contextMenuItem("new-folder-selection", ICONS.newFolder, groupLabel, {
      disabled: !canGroupIntoFolder,
      title: groupTitle,
    }),
  );
  parts.push(contextMenuSeparator());
  parts.push(
    contextMenuItem("select-all", ICONS.select, "Select all", {
      disabled: allSelected,
      title: allSelected ? "All items are already selected" : "Select all items",
    }),
  );
  parts.push(
    contextMenuItem("deselect-all", ICONS.select, "Deselect all", {
      title: "Clear the selection",
    }),
  );
  parts.push(
    contextMenuItem("done-selecting", ICONS.select, "Done selecting", {
      title: "Exit multi-select mode",
    }),
  );
  if (entries.length === 1) {
    parts.push(contextMenuSeparator());
    parts.push(contextMenuItem("info", ICONS.info, "Information"));
  }
  return parts.join("");
}

function backgroundContextMenuHtml() {
  const canWrite = !!DATA.allow_upload;
  const sources = clipboardSources();
  const hasClipboard = sources.length > 0;
  const canPaste = canWrite && hasClipboard;
  const pasteAction = clipboardState?.action === "move" ? "move" : "copy";
  let pasteTitle;
  if (!hasClipboard) {
    pasteTitle = "Nothing to paste. Use Copy or Move on an item first.";
  } else if (!canWrite) {
    pasteTitle = "Cannot paste into a read-only folder";
  } else if (sources.length === 1) {
    pasteTitle = `Paste ${pasteAction} of ${sources[0]} into this folder`;
  } else {
    pasteTitle = `Paste ${pasteAction} of ${sources.length} items into this folder`;
  }
  const total = DATA.paths ? DATA.paths.filter((file) => !!file).length : 0;
  const selectable =
    !!DATA.paths &&
    DATA.paths.some((file) => file && (file.allow_upload || file.allow_delete));
  const allSelected =
    selectionMode && total > 0 && selectedIndexes.size === total;
  const parts = [
    contextMenuItem("paste", ICONS.paste, "Paste", {
      disabled: !canPaste,
      title: pasteTitle,
    }),
    contextMenuSeparator(),
    contextMenuItem("new-folder", ICONS.newFolder, "New folder", {
      disabled: !canWrite,
      title: canWrite
        ? "New folder"
        : "New folder is unavailable in this folder",
    }),
    contextMenuItem("new-file", ICONS.newFile, "New file", {
      disabled: !canWrite,
      title: canWrite ? "New file" : "New file is unavailable in this folder",
    }),
    contextMenuItem("upload", ICONS.upload, "Upload files…", {
      disabled: !canWrite,
      title: canWrite ? "Upload files/folders" : "Upload is disabled in this folder",
    }),
    contextMenuSeparator(),
  ];
  if (!selectionMode) {
    parts.push(
      contextMenuItem("select-items", ICONS.select, "Select items", {
        disabled: !selectable,
        title: selectable
          ? "Enter multi-select mode"
          : "No selectable items in this folder",
      }),
    );
  } else {
    parts.push(
      contextMenuItem("select-all", ICONS.select, "Select all", {
        disabled: !selectable || allSelected,
        title: allSelected ? "All items are already selected" : "Select all items",
      }),
      contextMenuItem("deselect-all", ICONS.select, "Deselect all", {
        title: "Clear the selection",
      }),
      contextMenuItem("done-selecting", ICONS.select, "Done selecting", {
        title: "Exit multi-select mode",
      }),
    );
  }
  parts.push(contextMenuSeparator());
  if (DATA.allow_archive) {
    parts.push(
      contextMenuItem(
        "download-folder",
        ICONS.download,
        "Download folder as .zip",
      ),
      contextMenuItem(
        "download-folder-tar",
        ICONS.download,
        "Download folder as .tar",
      ),
      contextMenuItem(
        "download-folder-tar-gz",
        ICONS.download,
        "Download folder as .tar.gz",
      ),
    );
  }
  if (DATA.allow_delete) {
    parts.push(
      contextMenuItem("cleanup", ICONS.cleanup, "Clean up temporary files"),
    );
  }
  parts.push(contextMenuItem("refresh", ICONS.refresh, "Refresh"));
  return parts.join("");
}

/* Keyboard shortcuts */

const SHORTCUT_TYPING_SELECTOR =
  "textarea, select, [contenteditable=''], [contenteditable='true'], [contenteditable='plaintext-only'], input:not([type='checkbox']):not([type='radio'])";

/**
 * Whether the event target is a field that consumes plain keystrokes.
 * @param {EventTarget|null} target
 */
function isTypingTarget(target) {
  if (!(target instanceof Element)) return false;
  if (target.isContentEditable) return true;
  return !!target.closest(SHORTCUT_TYPING_SELECTOR);
}

function isOverlayOpen() {
  return (
    isContextMenuOpen() ||
    !!document.querySelector(".modal.show, .offcanvas.show")
  );
}

function selectablePathsExist() {
  return (
    Array.isArray(DATA.paths) &&
    DATA.paths.some((file) => file && (file.allow_upload || file.allow_delete))
  );
}

/**
 * Row/card elements of the listing currently on screen, in DOM order.
 * @returns {Element[]}
 */
function visiblePathContainers() {
  if (viewMode === "grid") {
    return $pathsGrid
      ? [...$pathsGrid.querySelectorAll(".path-card[data-path-index]")]
      : [];
  }
  return $pathsTableBody
    ? [...$pathsTableBody.querySelectorAll("tr[data-path-index]")]
    : [];
}

function focusedPathContainer() {
  const active = document.activeElement;
  if (!(active instanceof Element)) return null;
  return active.closest("tr[data-path-index], .path-card[data-path-index]");
}

/**
 * Index of the entry holding keyboard focus, or null.
 * @returns {number|null}
 */
function focusedPathIndex() {
  const container = focusedPathContainer();
  if (!container || !DATA.paths) return null;
  const index = Number(container.dataset.pathIndex);
  return Number.isInteger(index) && DATA.paths[index] ? index : null;
}

function setupKeyboardShortcuts() {
  document.addEventListener("keydown", handleKeyboardShortcut);
}

function handleKeyboardShortcut(event) {
  if (!DATA || DATA.kind !== "Index") return;
  if (event.defaultPrevented || event.isComposing) return;
  if (event.altKey || isOverlayOpen()) return;
  if (isTypingTarget(event.target)) return;
  if (event.ctrlKey || event.metaKey) {
    if (event.shiftKey) return;
    switch (event.key.toLowerCase()) {
      case "a":
        return handleSelectAllShortcut(event);
      case "c":
        return handleCopyShortcut(event);
      case "x":
        return handleCutShortcut(event);
      case "v":
        return handlePasteShortcut(event);
      default:
        return;
    }
  }
  switch (event.key) {
    case "Delete":
    case "Backspace":
      return handleDeleteShortcut(event);
    case "F2":
      return handleRenameShortcut(event);
    case "Enter":
      return handleOpenShortcut(event);
    case "b":
    case "B":
      return handleBucketAddShortcut(event);
    case "Escape":
      return handleEscapeShortcut(event);
    case "ArrowDown":
    case "ArrowUp":
    case "ArrowLeft":
    case "ArrowRight":
      return handleArrowShortcut(event);
  }
}

function handleSelectAllShortcut(event) {
  if (!selectablePathsExist()) return;
  event.preventDefault();
  selectAllPaths();
}

function handleCopyShortcut(event) {
  if (selectionMode && selectedIndexes.size > 0) {
    const entries = selectedEntries();
    if (!entries.every(({ file }) => file.allow_upload)) return;
    event.preventDefault();
    copySelectedPaths();
    return;
  }
  const index = focusedPathIndex();
  if (index == null || !DATA.paths[index].allow_upload) return;
  event.preventDefault();
  copyPath(index);
}

function handleCutShortcut(event) {
  if (selectionMode && selectedIndexes.size > 0) {
    const entries = selectedEntries();
    if (!entries.every(({ file }) => file.allow_upload && file.allow_delete))
      return;
    event.preventDefault();
    moveSelectedPaths();
    return;
  }
  const index = focusedPathIndex();
  if (index == null) return;
  const file = DATA.paths[index];
  if (!file.allow_upload || !file.allow_delete) return;
  event.preventDefault();
  movePath(index);
}

function handlePasteShortcut(event) {
  if (!DATA.allow_upload || clipboardSources().length === 0) return;
  event.preventDefault();
  pasteClipboard();
}

function handleDeleteShortcut(event) {
  if (selectionMode && selectedIndexes.size > 0) {
    const entries = selectedEntries();
    if (!entries.every(({ file }) => file.allow_delete)) return;
    event.preventDefault();
    deleteSelectedPaths();
    return;
  }
  const index = focusedPathIndex();
  if (index == null || !DATA.paths[index].allow_delete) return;
  event.preventDefault();
  deletePath(index);
}

function handleRenameShortcut(event) {
  if (selectionMode && selectedIndexes.size > 0) {
    const entries = selectedEntries();
    if (!entries.every(({ file }) => canRenameFile(file))) return;
    event.preventDefault();
    renameSelectedPaths();
    return;
  }
  const index = focusedPathIndex();
  if (index == null || !canRenameFile(DATA.paths[index])) return;
  event.preventDefault();
  openRenameModal(index);
}

function handleOpenShortcut(event) {
  const container = focusedPathContainer();
  if (!container || document.activeElement !== container) return;
  const index = focusedPathIndex();
  if (index == null) return;
  event.preventDefault();
  openPath(index);
}

function handleEscapeShortcut(event) {
  if (selectionMode) {
    event.preventDefault();
    if (selectedIndexes.size > 0) deselectAllPaths();
    else setSelectionMode(false);
    return;
  }
  const container = focusedPathContainer();
  if (container) {
    event.preventDefault();
    container.blur();
  }
}

function gridColumnCount() {
  if (!$pathsGrid) return 1;
  const template = getComputedStyle($pathsGrid).gridTemplateColumns;
  const count = template
    .split(" ")
    .filter((value) => value && value !== "none").length;
  return Math.max(1, count);
}

function handleArrowShortcut(event) {
  const containers = visiblePathContainers();
  if (containers.length === 0) return;
  const current = containers.indexOf(focusedPathContainer());
  let step = 0;
  if (viewMode === "grid") {
    const columns = gridColumnCount();
    if (event.key === "ArrowRight") step = 1;
    else if (event.key === "ArrowLeft") step = -1;
    else if (event.key === "ArrowDown") step = columns;
    else if (event.key === "ArrowUp") step = -columns;
  } else if (event.key === "ArrowDown") {
    step = 1;
  } else if (event.key === "ArrowUp") {
    step = -1;
  }
  if (step === 0) return;
  event.preventDefault();
  const next =
    current < 0
      ? step > 0
        ? 0
        : containers.length - 1
      : Math.min(containers.length - 1, Math.max(0, current + step));
  containers[next].focus();
}

class Uploader {
  /**
   *
   * @param {File} file
   * @param {string[]} pathParts
   */
  constructor(file, pathParts) {
    /**
     * @type Element
     */
    this.$status = null;
    /**
     * @type Element
     */
    this.$size = null;
    /**
     * @type Element
     */
    this.$percent = null;
    /**
     * @type Element
     */
    this.$speed = null;
    /**
     * @type Element
     */
    this.$eta = null;
    // speed ring buffer, mirrors curl's progress meter (6 records, one per
    // second, giving a 5-second window) so the displayed speed stays stable
    this.startTime = 0;
    this.speedRecords = 0;
    this.speedAmounts = [];
    this.speedTimes = [];
    this.currentSpeed = 0;
    this.uploadOffset = 0;
    this.lastUptime = 0;
    this.name = [...pathParts, file.name].join("/");
    this.idx = Uploader.globalIdx++;
    this.file = file;
    this.url = newUrl(this.name);
  }

  upload() {
    const { idx, name, url } = this;
    const encodedName = encodedStr(name);
    $uploadersBody.insertAdjacentHTML(
      "beforeend",
      `
  <tr id="upload${idx}" class="uploader">
    <td class="path cell-icon">
      ${getPathSvg()}
    </td>
    <td class="path cell-name">
      <a href="${url}">${encodedName}</a>
    </td>
    <td class="cell-status" id="uploadStatus${idx}"></td>
    <td class="cell-size" id="uploadSize${idx}"></td>
    <td class="cell-percent" id="uploadPercent${idx}"></td>
    <td class="cell-speed d-none d-md-table-cell" id="uploadSpeed${idx}"></td>
    <td class="cell-eta d-none d-md-table-cell" id="uploadEta${idx}"></td>
  </tr>`,
    );
    $uploadersTable.classList.remove("hidden");
    $emptyFolder.classList.add("hidden");
    this.$status = document.getElementById(`uploadStatus${idx}`);
    this.$percent = document.getElementById(`uploadPercent${idx}`);
    this.$size = document.getElementById(`uploadSize${idx}`);
    this.$speed = document.getElementById(`uploadSpeed${idx}`);
    this.$eta = document.getElementById(`uploadEta${idx}`);
    this.$status.textContent = "-";
    this.$percent.textContent = formatPercent(0);
    this.$size.textContent = formatUploadSize(0, this.file.size);
    this.$status.addEventListener("click", (e) => {
      const retryBtn = e.target.closest(".retry-btn");
      if (!retryBtn) return;
      const matches = /^retry(\d+)$/.exec(retryBtn.id);
      if (matches) {
        const id = parseInt(matches[1]);
        let uploader = failUploaders.get(id);
        if (uploader) uploader.retry();
      }
    });
    Uploader.queues.push(this);
    Uploader.runQueue();
  }

  ajax() {
    const { url } = this;

    this.startTime = Date.now();
    this.lastUptime = this.startTime;
    this.speedRecords = 1;
    this.speedAmounts = [0];
    this.speedTimes = [0];
    this.currentSpeed = 0;
    this.$status.innerHTML = ICONS.uploading;

    const ajax = new XMLHttpRequest();
    ajax.upload.addEventListener("progress", (e) => this.progress(e), false);
    ajax.addEventListener("readystatechange", () => {
      if (ajax.readyState === 4) {
        if (ajax.status >= 200 && ajax.status < 300) {
          this.complete();
        } else {
          if (ajax.status != 0) {
            const code = ajax.getResponseHeader("x-duck-fs-error-code");
            if (code === "upload-disabled") {
              this.fail("upload is disabled");
            } else if (code === "delete-disabled") {
              this.fail("overwriting is disabled");
            } else if (code === "readonly-descendant") {
              this.fail("directory contains read-only entries");
            } else {
              this.fail(`${ajax.status} ${ajax.statusText}`);
            }
          }
        }
      }
    });
    ajax.addEventListener("error", () => this.fail(), false);
    ajax.addEventListener("abort", () => this.fail(), false);
    if (this.uploadOffset > 0) {
      ajax.open("PATCH", url);
      ajax.setRequestHeader("X-Update-Range", "append");
      ajax.send(this.file.slice(this.uploadOffset));
    } else {
      ajax.open("PUT", url);
      ajax.send(this.file);
      // setTimeout(() => ajax.abort(), 3000);
    }
  }

  async retry() {
    const { url } = this;
    let res = await fetch(url, {
      method: "HEAD",
    });
    let uploadOffset = 0;
    if (res.status == 200) {
      let value = res.headers.get("content-length");
      uploadOffset = parseInt(value) || 0;
    }
    this.uploadOffset = uploadOffset;
    this.ajax();
  }

  progress(event) {
    const now = Date.now();
    this.calcSpeed(now - this.startTime, event.loaded);
    if (now - this.lastUptime < 300) return; // throttle update for safari
    this.lastUptime = now;
    const uploadedSize = event.loaded + this.uploadOffset;
    const [speedValue, speedUnit] = formatFileSize(this.currentSpeed);
    this.$status.innerHTML = ICONS.uploading;
    this.$percent.textContent = formatPercent(
      (uploadedSize / this.file.size) * 100,
    );
    this.$size.textContent = formatUploadSize(uploadedSize, this.file.size);
    this.$speed.textContent = `${speedValue} ${speedUnit}/s`;
    this.$eta.textContent = formatDuration(
      this.currentSpeed > 0
        ? (event.total - event.loaded) / this.currentSpeed
        : Infinity,
    );
  }

  /**
   * Update the smoothed speed using curl's progress meter algorithm: keep a
   * 6-record ring buffer (one record per second, a 5-second window), add a
   * record at most once per second, and average over the buffered window.
   * @param {number} elapsed milliseconds since the transfer started
   * @param {number} amount bytes transferred so far
   */
  calcSpeed(elapsed, amount) {
    const records = 6;
    const iNext = this.speedRecords % records;
    let iLatest = iNext > 0 ? iNext - 1 : records - 1;
    if (elapsed - this.speedTimes[iLatest] < 1000) return;
    this.speedRecords++;
    iLatest = iNext;
    this.speedAmounts[iLatest] = amount;
    this.speedTimes[iLatest] = elapsed;
    const iOldest = this.speedRecords < records ? 0 : (iLatest + 1) % records;
    const duration = this.speedTimes[iLatest] - this.speedTimes[iOldest];
    const delta = this.speedAmounts[iLatest] - this.speedAmounts[iOldest];
    this.currentSpeed = duration > 0 ? (delta / duration) * 1000 : 0;
  }

  complete() {
    this.$status.innerHTML = `<span class="text-success">${ICONS.check}</span>`;
    this.$percent.textContent = formatPercent(100);
    this.$size.textContent = formatUploadSize(this.file.size, this.file.size);
    this.$speed.textContent = "";
    this.$eta.textContent = "";
    failUploaders.delete(this.idx);
    Uploader.runnings--;
    Uploader.runQueue();
  }

  fail(reason = "") {
    this.$status.innerHTML = `<span class="text-danger" title="${escapeHtml(reason)}">${ICONS.error}</span><span class="retry-btn text-primary" id="retry${this.idx}" title="Retry" role="button" aria-label="Retry">${ICONS.retry}</span>`;
    this.$speed.textContent = "";
    this.$eta.textContent = "";
    failUploaders.set(this.idx, this);
    Uploader.runnings--;
    Uploader.runQueue();
  }
}

Uploader.globalIdx = 0;

Uploader.runnings = 0;

Uploader.auth = false;

/**
 * @type Uploader[]
 */
Uploader.queues = [];

Uploader.runQueue = async () => {
  if (Uploader.runnings >= DUCK_FS_MAX_UPLOADINGS) return;
  if (Uploader.queues.length == 0) return;
  Uploader.runnings++;
  let uploader = Uploader.queues.shift();
  if (!Uploader.auth) {
    Uploader.auth = true;
    try {
      await checkAuth();
    } catch {
      Uploader.auth = false;
    }
  }
  uploader.ajax();
};

/**
 * Add breadcrumb
 * @param {string} href
 * @param {string} uri_prefix
 */
function addBreadcrumb(href, uri_prefix) {
  const $breadcrumb = document.querySelector(".breadcrumb");
  let parts = [];
  if (href === "/") {
    parts = [""];
  } else {
    parts = href.split("/");
  }
  const len = parts.length;
  let path = uri_prefix;
  for (let i = 0; i < len; i++) {
    const name = parts[i];
    if (i > 0) {
      if (!path.endsWith("/")) {
        path += "/";
      }
      path += encodeURIComponent(name);
    }
    const encodedName = encodedStr(name);
    if (i === 0) {
      $breadcrumb.insertAdjacentHTML(
        "beforeend",
        `<a href="${path}" title="Root" data-drop-path="/">${ICONS.home}</a>`,
      );
    } else if (i === len - 1) {
      $breadcrumb.insertAdjacentHTML("beforeend", `<b>${encodedName}</b>`);
    } else {
      const dropPath = `/${parts.slice(1, i + 1).join("/")}`;
      $breadcrumb.insertAdjacentHTML(
        "beforeend",
        `<a href="${path}" data-drop-path="${escapeHtml(dropPath)}">${encodedName}</a>`,
      );
    }
    if (i !== len - 1) {
      $breadcrumb.insertAdjacentHTML(
        "beforeend",
        `<span class="separator">/</span>`,
      );
    }
  }
}

async function setupIndexPage() {
  setupIndexDownload();
  setupUploadFile();
  setupNewFolder();
  setupCleanup();
  if (DATA.allow_upload) {
    setupDropzone();
  }

  if (DATA.auth) {
    await setupAuth();
  }

  if (DATA.allow_search) {
    setupSearch();
    setupSearchNotice();
  }

  setupViewToggle();
  setupPaste();
  renderPathsTableHead();
  renderPathsTableBody();
  setupSelectionMode();
  setupPathDragAndDrop();
  setupContextMenu();
  setupPreview();
  setupKeyboardShortcuts();

  if (DATA.user) {
    setupDownloadWithToken();
  }
}

function setupViewToggle() {
  const toggle = document.querySelector(".view-toggle");
  const $listBtn = document.getElementById("viewListBtn");
  const $gridBtn = document.getElementById("viewGridBtn");
  if (!toggle || !$listBtn || !$gridBtn) return;
  toggle.classList.remove("hidden");
  $listBtn.addEventListener("click", () => {
    viewMode = "list";
    saveViewMode(viewMode);
    updatePathsVisibility();
  });
  $gridBtn.addEventListener("click", () => {
    viewMode = "grid";
    saveViewMode(viewMode);
    updatePathsVisibility();
  });
}

/**
 * Render path table thead
 */
function renderPathsTableHead() {
  const headerItems = [
    {
      name: "name",
      className: "",
      text: "Name",
    },
    {
      name: "mtime",
      className: "d-none d-md-table-cell",
      text: "Last Modified",
    },
    {
      name: "size",
      className: "",
      text: "Size",
    },
  ];
  $pathsTableHead.insertAdjacentHTML(
    "beforeend",
    `
    <tr>
      <th class="cell-select" aria-label="Select"></th>
      <th class="cell-icon" aria-hidden="true"></th>
      ${headerItems
        .map((item) => {
          let svg = ICONS.sort;
          let order = "desc";
          if (PARAMS.sort === item.name) {
            if (PARAMS.order === "desc") {
              order = "asc";
              svg = ICONS.sortDesc;
            } else {
              svg = ICONS.sortAsc;
            }
          }
          const qs = new URLSearchParams({
            ...PARAMS,
            order,
            sort: item.name,
          }).toString();
          const icon = `<span>${svg}</span>`;
          const className = item.className ? ` ${item.className}` : "";
          return `<th class="cell-${item.name}${className}"><a href="?${qs}">${item.text}${icon}</a></th>`;
        })
        .join("\n")}
      <th class="cell-actions">Actions</th>
    </tr>
  `,
  );
}

/**
 * Render path table tbody and grid
 */
function renderPathsTableBody() {
  if (DATA.paths && DATA.paths.length > 0) {
    const len = DATA.paths.length;
    // Show an action column when it is available for the current directory or
    // at least one entry. Rows without permission render the action disabled.
    const showCopy =
      DATA.allow_upload || DATA.paths.some((p) => p?.allow_upload);
    const showMove =
      (DATA.allow_upload && DATA.allow_delete) ||
      DATA.paths.some((p) => p?.allow_upload && p?.allow_delete);
    const showDelete =
      DATA.allow_delete || DATA.paths.some((p) => p?.allow_delete);
    for (let i = 0; i < len; i++) {
      addPath(DATA.paths[i], i, showMove, showCopy, showDelete);
    }
    updatePathsVisibility();
  } else {
    updatePathsVisibility();
  }
}

function updatePathsVisibility() {
  const $listBtn = document.getElementById("viewListBtn");
  const $gridBtn = document.getElementById("viewGridBtn");
  if ($listBtn && $gridBtn) {
    $listBtn.classList.toggle("active", viewMode === "list");
    $gridBtn.classList.toggle("active", viewMode === "grid");
  }
  const hasPaths = DATA.paths && DATA.paths.some((p) => !!p);
  if (!hasPaths) {
    $pathsTable.classList.add("hidden");
    $pathsGrid.classList.add("hidden");
    $emptyFolder.textContent = DIR_EMPTY_NOTE;
    $emptyFolder.classList.remove("hidden");
    return;
  }
  $emptyFolder.classList.add("hidden");
  if (viewMode === "grid") {
    $pathsTable.classList.add("hidden");
    $pathsGrid.classList.remove("hidden");
  } else {
    $pathsGrid.classList.add("hidden");
    $pathsTable.classList.remove("hidden");
  }
}

const ACTION_VARIANTS = {
  download: "success",
  view: "success",
  copy: "primary",
  edit: "primary",
  move: "warning",
  delete: "danger",
};

function actionBtnClass(action) {
  const variant = ACTION_VARIANTS[action] || "secondary";
  return `action-btn action-${variant}`;
}

/**
 * Render an action button that the current account cannot use.
 * @param {string} icon
 * @param {string} title
 * @param {string} action
 */
function disabledAction(icon, title, action) {
  return `<span class="${actionBtnClass(action)} disabled" title="${escapeHtml(title)}" aria-disabled="true">${icon}</span>`;
}

/**
 * Explain why an entry cannot be modified by the current account.
 * @param {PathItem} file
 * @param {"copy" | "move" | "rename" | "delete" | "edit"} action
 */
function deniedReason(file, action) {
  if (file.readonly_descendant) {
    return "the directory contains read-only entries";
  }
  if (action === "edit") {
    return "the file is read-only";
  }
  return "the entry is read-only";
}

/**
 * Add pathitem
 * @param {PathItem} file
 * @param {number} index
 * @param {boolean} showMove
 * @param {boolean} showCopy
 * @param {boolean} showDelete
 */
function addPath(file, index, showMove, showCopy, showDelete) {
  if (!file) return;
  const encodedName = encodedStr(file.name);
  let url = newUrl(file.name);
  let actionDelete = "";
  let actionDownload = "";
  let actionMove = "";
  let actionCopy = "";
  let actionEdit = "";
  let actionView = "";
  let isDir = file.path_type.endsWith("Dir");
  if (isDir) {
    url += "/";
    if (DATA.allow_archive) {
      actionDownload = `
      <a class="${actionBtnClass("download")} dlwt" href="${url}?zip" title="Download folder as a .zip file" download>${ICONS.download}</a>`;
    }
  } else {
    actionDownload = `
      <a class="${actionBtnClass("download")} dlwt" href="${url}" title="Download file" download>${ICONS.download}</a>`;
  }
  const canMove = file.allow_upload && file.allow_delete;
  const canCopy = file.allow_upload;
  const canEdit = !isDir && canMove;
  if (showCopy) {
    if (canCopy) {
      actionCopy = `<button type="button" onclick="copyPath(${index})" class="${actionBtnClass("copy")}" title="Copy" aria-label="Copy">${ICONS.copy}</button>`;
    } else {
      actionCopy = disabledAction(
        ICONS.copy,
        `Cannot copy: ${deniedReason(file, "copy")}`,
        "copy",
      );
    }
  }
  if (showMove) {
    if (canMove) {
      actionMove = `<button type="button" onclick="movePath(${index})" class="${actionBtnClass("move")}" title="Move" aria-label="Move">${ICONS.move}</button>`;
    } else {
      actionMove = disabledAction(
        ICONS.move,
        `Cannot move: ${deniedReason(file, "move")}`,
        "move",
      );
    }
    if (!isDir) {
      if (canEdit) {
        actionEdit = `<a class="${actionBtnClass("edit")}" title="Edit file" target="_blank" rel="noopener" href="${url}?edit">${ICONS.edit}</a>`;
      } else {
        actionEdit = disabledAction(
          ICONS.edit,
          `Cannot edit: ${deniedReason(file, "edit")}`,
          "edit",
        );
      }
    }
  }
  if (showDelete) {
    if (file.allow_delete) {
      actionDelete = `<button type="button" onclick="deletePath(${index})" class="${actionBtnClass("delete")}" title="Delete" aria-label="Delete">${ICONS.delete}</button>`;
    } else {
      actionDelete = disabledAction(
        ICONS.delete,
        `Cannot delete: ${deniedReason(file, "delete")}`,
        "delete",
      );
    }
  }
  if (!canEdit && !isDir) {
    actionView = `<a class="${actionBtnClass("view")}" title="View file" target="_blank" rel="noopener" href="${url}?view">${ICONS.view}</a>`;
  }
  const gridActionButtons = `
    ${actionDownload}
    ${actionView}
    ${actionCopy}
    ${actionMove}
    ${actionDelete}
    ${actionEdit}`;
  const listActionButtons = `
    ${actionEdit}
    ${actionView}
    ${actionDownload}
    ${actionCopy}
    ${actionMove}
    ${actionDelete}`;

  let sizeDisplay = isDir
    ? formatDirSize(file.size).trim()
    : formatFileSize(file.size).join(" ");

  const selectLabel = escapeHtml(file.name);
  const gridIcon =
    previewKind(file) === "image"
      ? `<div class="path-icon path-thumb" data-path-type="${escapeHtml(file.path_type)}"><img class="path-thumb-img" src="${escapeHtml(url)}" alt="" loading="lazy" decoding="async"></div>`
      : `<div class="path-icon">${getPathSvg(file.path_type)}</div>`;
  const draggableAttr = canMove ? ' draggable="true"' : "";

  $pathsTableBody.insertAdjacentHTML(
    "beforeend",
    `
<tr id="addPath${index}" data-path-index="${index}" tabindex="0"${draggableAttr}>
  <td class="cell-select">
    <input type="checkbox" class="form-check-input path-select-checkbox" data-path-index="${index}" aria-label="Select ${selectLabel}">
  </td>
  <td class="path cell-icon">
    ${getPathSvg(file.path_type)}
  </td>
  <td class="path cell-name">
    <a href="${url}" ${isDir ? "" : `target="_blank" rel="noopener"`}>${encodedName}</a>
  </td>
  <td class="cell-mtime d-none d-md-table-cell">${formatMtime(file.mtime)}</td>
  <td class="cell-size">${sizeDisplay}</td>
  <td class="cell-actions">${listActionButtons}</td>
</tr>`,
  );

  $pathsGrid.insertAdjacentHTML(
    "beforeend",
    `
<div class="path-card" id="gridPath${index}" data-path-index="${index}" tabindex="0"${draggableAttr}>
  <div class="path-card-select">
    <input type="checkbox" class="form-check-input path-select-checkbox" data-path-index="${index}" aria-label="Select ${selectLabel}">
  </div>
  <div class="card-main">
    ${gridIcon}
    <a class="path-name" href="${url}" ${isDir ? "" : `target="_blank" rel="noopener"`}>${encodedName}</a>
    <div class="path-meta">
      <span>${isDir ? sizeDisplay : formatFileSize(file.size).join(" ")}</span>
      <span>${formatMtime(file.mtime)}</span>
    </div>
  </div>
  <div class="path-actions">${gridActionButtons}</div>
</div>`,
  );
}

/* Preview lightbox */

let $previewModal = null;
let $previewStage = null;
let $previewTitle = null;
let $previewCounter = null;
let $previewOpenLink = null;
let $previewPrevBtn = null;
let $previewNextBtn = null;
let $previewDeleteBtn = null;
let $previewBucketBtn = null;

/** @type {number[]} indexes into DATA.paths of the previewable entries */
let previewEntries = [];
let previewPosition = -1;
let previewOpener = null;
let previewRenderSeq = 0;

/**
 * Classify a path item by the preview it supports.
 * @param {PathItem} file
 * @returns {"image"|"audio"|"video"|"pdf"|"text"|null}
 */
function previewKind(file) {
  if (!file || isDirectoryPathType(file.path_type)) return null;
  const ext = extName(file.name).toLowerCase();
  for (const [kind, formats] of Object.entries(PREVIEW_FORMATS)) {
    if (formats.includes(ext)) return kind;
  }
  return null;
}

function setupPreview() {
  $previewModal = document.getElementById("previewModal");
  $previewStage = document.getElementById("previewStage");
  $previewTitle = document.getElementById("previewModalLabel");
  $previewCounter = document.getElementById("previewCounter");
  $previewOpenLink = document.getElementById("previewOpenLink");
  $previewPrevBtn = document.getElementById("previewPrevBtn");
  $previewNextBtn = document.getElementById("previewNextBtn");
  $previewDeleteBtn = document.getElementById("previewDeleteBtn");
  $previewBucketBtn = document.getElementById("previewBucketBtn");
  if (!$previewModal || !$previewStage || !$previewPrevBtn || !$previewNextBtn)
    return;
  $pathsTableBody.addEventListener("click", handlePreviewClick);
  $pathsGrid.addEventListener("click", handlePreviewClick);
  $pathsTableBody.addEventListener("keydown", handlePreviewRowKeydown);
  $pathsGrid.addEventListener("keydown", handlePreviewRowKeydown);
  $pathsGrid.addEventListener("error", handleGridThumbError, true);
  $previewPrevBtn.addEventListener("click", () => stepPreview(-1));
  $previewNextBtn.addEventListener("click", () => stepPreview(1));
  if ($previewDeleteBtn) {
    $previewDeleteBtn.addEventListener("click", () => deletePreviewItem());
  }
  if ($previewBucketBtn) {
    $previewBucketBtn.addEventListener("click", () => {
      const file = currentPreviewFile();
      if (!file) return;
      const index = previewEntries[previewPosition];
      addToBucket([joinRootPath(DATA.href, file.name)]);
    });
  }
  $previewModal.addEventListener("keydown", handlePreviewModalKeydown);
  $previewModal.addEventListener("hidden.bs.modal", teardownPreview);
}

/**
 * Find the path row/card a click or key press belongs to.
 * @param {EventTarget|null} target
 * @returns {{ index: number, container: Element } | null}
 */
function previewTargetFrom(target) {
  if (!(target instanceof Element)) return null;
  const container = target.closest(
    "tr[data-path-index], .path-card[data-path-index]",
  );
  if (!container) return null;
  const index = Number(container.dataset.pathIndex);
  if (!Number.isInteger(index) || !DATA.paths || !DATA.paths[index]) return null;
  return { index, container };
}

function handlePreviewClick(event) {
  if (selectionMode || event.defaultPrevented) return;
  // Leave modified clicks (new tab/window) and non-primary buttons alone.
  if (
    event.button !== 0 ||
    event.metaKey ||
    event.ctrlKey ||
    event.shiftKey ||
    event.altKey
  )
    return;
  const target = event.target;
  if (!(target instanceof Element)) return;
  if (
    target.closest(
      "button, input, label, select, textarea, .action-btn, .path-actions, .path-card-select",
    )
  )
    return;
  // A link activated from the keyboard (Enter) keeps its default action;
  // only pointer clicks are turned into previews.
  if (target.closest("a") && event.detail === 0) return;
  const hit = previewTargetFrom(target);
  if (!hit || !previewKind(DATA.paths[hit.index])) return;
  event.preventDefault();
  openPreview(hit.index, hit.container);
}

function handlePreviewRowKeydown(event) {
  if (event.key !== " " && event.key !== "Spacebar") return;
  if (
    event.defaultPrevented ||
    event.metaKey ||
    event.ctrlKey ||
    event.shiftKey ||
    event.altKey
  )
    return;
  const target = event.target;
  if (!(target instanceof Element)) return;
  if (target.closest("a, button, input, label, select, textarea")) return;
  const hit = previewTargetFrom(target);
  if (!hit || !previewKind(DATA.paths[hit.index])) return;
  event.preventDefault();
  openPreview(hit.index, hit.container);
}

/**
 * Open the preview lightbox for a path index.
 * @param {number} index
 * @param {Element|null} opener element to restore focus to on close
 */
function openPreview(index, opener = null) {
  if (!DATA || !DATA.paths) return;
  const file = DATA.paths[index];
  if (!previewKind(file)) return;
  previewEntries = [];
  for (let i = 0; i < DATA.paths.length; i++) {
    if (previewKind(DATA.paths[i])) previewEntries.push(i);
  }
  previewPosition = previewEntries.indexOf(index);
  if (previewPosition === -1) return;
  previewOpener =
    opener ||
    (document.activeElement instanceof Element ? document.activeElement : null);
  if (!window.bootstrap?.Modal || !$previewModal) {
    window.open(newUrl(file.name), "_blank", "noopener");
    return;
  }
  renderPreview();
  window.bootstrap.Modal.getOrCreateInstance($previewModal).show();
}

function currentPreviewFile() {
  if (previewPosition < 0 || previewPosition >= previewEntries.length)
    return null;
  const index = previewEntries[previewPosition];
  const file = DATA.paths && DATA.paths[index];
  return file || null;
}

/**
 * Move to the previous/next previewable entry, wrapping around the listing.
 * @param {number} delta
 */
function stepPreview(delta) {
  const total = previewEntries.length;
  if (total < 2) return;
  previewPosition = (previewPosition + delta + total) % total;
  renderPreview();
}

function renderPreview() {
  if (!$previewStage) return;
  const file = currentPreviewFile();
  const seq = ++previewRenderSeq;
  resetPreviewStage();
  if (!file) return;
  const url = newUrl(file.name);
  const kind = previewKind(file);
  if ($previewTitle) $previewTitle.textContent = file.name;
  if ($previewCounter) {
    $previewCounter.textContent = `${previewPosition + 1} / ${previewEntries.length}`;
  }
  if ($previewOpenLink) $previewOpenLink.href = url;
  if ($previewPrevBtn) $previewPrevBtn.disabled = previewEntries.length < 2;
  if ($previewNextBtn) $previewNextBtn.disabled = previewEntries.length < 2;
  if ($previewDeleteBtn) {
    const canDelete = !!(file && file.allow_delete);
    $previewDeleteBtn.classList.toggle("hidden", !canDelete);
    $previewDeleteBtn.disabled = !canDelete;
  }

  if (kind === "image") {
    const img = document.createElement("img");
    img.className = "preview-media";
    img.alt = file.name;
    img.src = url;
    img.addEventListener("error", () => {
      if (seq !== previewRenderSeq) return;
      showPreviewFallback(file, "This image could not be loaded.");
    });
    $previewStage.appendChild(img);
  } else if (kind === "audio") {
    const audio = document.createElement("audio");
    audio.className = "preview-audio";
    audio.controls = true;
    audio.preload = "metadata";
    audio.src = url;
    $previewStage.appendChild(audio);
  } else if (kind === "video") {
    const video = document.createElement("video");
    video.className = "preview-media";
    video.controls = true;
    video.preload = "metadata";
    video.src = url;
    $previewStage.appendChild(video);
  } else if (kind === "pdf") {
    const frame = document.createElement("iframe");
    frame.className = "preview-frame";
    frame.src = url;
    frame.title = file.name;
    frame.setAttribute("sandbox", "");
    $previewStage.appendChild(frame);
  } else if (kind === "text") {
    renderPreviewText(file, url, seq);
  }
}

/**
 * Fetch a text/JSON file the same way the View page does and render it
 * read-only. `textContent` keeps the contents escaped and inert.
 * @param {PathItem} file
 * @param {string} url
 * @param {number} seq render sequence to ignore stale responses
 */
async function renderPreviewText(file, url, seq) {
  if (!$previewStage) return;
  const loading = document.createElement("div");
  loading.className = "preview-loading text-secondary";
  loading.textContent = "Loading preview…";
  $previewStage.appendChild(loading);
  try {
    const res = await fetch(url);
    if (!res.ok) throw new Error(`Invalid status ${res.status}`);
    if (seq !== previewRenderSeq) return;
    const declaredLength = Number(res.headers.get("content-length") || 0);
    if (declaredLength > PREVIEW_TEXT_MAX) {
      loading.remove();
      showPreviewFallback(
        file,
        `File is too large to preview (${formatFileSize(declaredLength).join(" ")}).`,
      );
      return;
    }
    const encoding = getEncoding(res.headers.get("content-type"));
    let text;
    if (encoding === "utf-8") {
      text = await res.text();
    } else {
      text = new TextDecoder(encoding).decode(await res.arrayBuffer());
    }
    if (seq !== previewRenderSeq) return;
    loading.remove();
    if (text.length > PREVIEW_TEXT_MAX) {
      text = `${text.slice(0, PREVIEW_TEXT_MAX)}\n\n… preview truncated …`;
    }
    const contentType = res.headers.get("content-type") || "";
    if (extName(file.name).toLowerCase() === ".json" || /json/i.test(contentType)) {
      try {
        text = JSON.stringify(JSON.parse(text), null, 2);
      } catch {}
    }
    const pre = document.createElement("pre");
    pre.className = "preview-text";
    pre.textContent = text;
    $previewStage.appendChild(pre);
  } catch (err) {
    if (seq !== previewRenderSeq) return;
    loading.remove();
    showPreviewFallback(file, `Could not load preview: ${err.message}`);
  }
}

function showPreviewFallback(file, message) {
  if (!$previewStage) return;
  const wrap = document.createElement("div");
  wrap.className = "preview-fallback text-secondary";
  const icon = document.createElement("div");
  icon.className = "preview-fallback-icon";
  icon.innerHTML = getPathSvg(file?.path_type || "File");
  const text = document.createElement("div");
  text.textContent = message;
  wrap.append(icon, text);
  $previewStage.replaceChildren(wrap);
}

function resetPreviewStage() {
  if (!$previewStage) return;
  $previewStage.querySelectorAll("audio, video").forEach((media) => {
    media.pause();
    media.removeAttribute("src");
    media.load();
  });
  $previewStage.replaceChildren();
}

async function deletePreviewItem() {
  const file = currentPreviewFile();
  if (!file || !file.allow_delete) return;
  const index = previewEntries[previewPosition];
  const verb = DATA.allow_trash ? "Move to trash" : "Delete";
  if (!confirm(`${verb} \`${file.name}\`?`)) return;
  try {
    await checkAuth();
    const res = await fetch(newUrl(file.name), { method: "DELETE" });
    await assertResOK(res);
    document.getElementById(`addPath${index}`)?.remove();
    document.getElementById(`gridPath${index}`)?.remove();
    if (DATA.paths) DATA.paths[index] = null;
    previewEntries.splice(previewPosition, 1);
    if (previewEntries.length === 0) {
      window.bootstrap?.Modal?.getInstance($previewModal)?.hide();
      updatePathsVisibility();
      if (DATA.paths && !DATA.paths.some((item) => !!item))
        setSelectionMode(false);
      return;
    }
    if (previewPosition >= previewEntries.length)
      previewPosition = previewEntries.length - 1;
    renderPreview();
    updatePathsVisibility();
  } catch (err) {
    alert(deleteErrorText(file.name, err));
  }
}

function handlePreviewModalKeydown(event) {
  if (event.defaultPrevented) return;
  const target = event.target;
  if (event.key === "b" || event.key === "B") {
    const file = currentPreviewFile();
    if (file) {
      event.preventDefault();
      addToBucket([
        {
          path: joinRootPath(DATA.href, file.name),
          dir: isDirectoryPathType(file.path_type),
        },
      ]);
      if ($previewBucketBtn) {
        const original = $previewBucketBtn.innerHTML;
        $previewBucketBtn.innerHTML =
          '<span class="d-none d-sm-inline">Added</span>';
        $previewBucketBtn.classList.add("btn-success");
        $previewBucketBtn.classList.remove("btn-outline-primary");
        window.setTimeout(() => {
          $previewBucketBtn.innerHTML = original;
          $previewBucketBtn.classList.remove("btn-success");
          $previewBucketBtn.classList.add("btn-outline-primary");
        }, 1000);
      }
    }
    return;
  }
  // Let native media controls and embedded documents keep their own keys.
  if (target instanceof Element && target.closest("audio, video, iframe"))
    return;
  if (event.key === "Delete" || event.key === "Backspace") {
    const file = currentPreviewFile();
    if (file && file.allow_delete) {
      event.preventDefault();
      deletePreviewItem();
    }
  } else if (event.key === "ArrowLeft") {
    event.preventDefault();
    stepPreview(-1);
  } else if (event.key === "ArrowRight") {
    event.preventDefault();
    stepPreview(1);
  }
}

function teardownPreview() {
  previewRenderSeq++;
  resetPreviewStage();
  if ($previewTitle) $previewTitle.textContent = "Preview";
  if ($previewCounter) $previewCounter.textContent = "";
  previewEntries = [];
  previewPosition = -1;
  const opener = previewOpener;
  previewOpener = null;
  if (opener && document.contains(opener)) {
    opener.focus({ preventScroll: true });
  }
}

/**
 * Swap a broken grid thumbnail back to the regular file icon.
 * @param {Event} event
 */
function handleGridThumbError(event) {
  const img = event.target;
  if (!(img instanceof HTMLImageElement)) return;
  if (!img.classList.contains("path-thumb-img")) return;
  const holder = img.closest(".path-thumb");
  if (!holder) return;
  holder.classList.remove("path-thumb");
  holder.innerHTML = getPathSvg(holder.dataset.pathType || "File");
  holder.removeAttribute("data-path-type");
}

function setupDropzone() {
  [
    "drag",
    "dragstart",
    "dragend",
    "dragover",
    "dragenter",
    "dragleave",
    "drop",
  ].forEach((name) => {
    document.addEventListener(name, (e) => {
      if (isInternalPathDrag()) return;
      e.preventDefault();
      e.stopPropagation();
    });
  });
  document.addEventListener("drop", async (e) => {
    if (isInternalPathDrag()) return;
    const items = e.dataTransfer ? e.dataTransfer.items : null;
    if (!items || items.length === 0) return;
    if (!items[0].webkitGetAsEntry) {
      const files = Array.from(e.dataTransfer.files).filter((v) => v.size > 0);
      for (const file of files) {
        new Uploader(file, []).upload();
      }
    } else {
      const entries = [];
      const len = items.length;
      for (let i = 0; i < len; i++) {
        entries.push(items[i].webkitGetAsEntry());
      }
      addFileEntries(entries, []);
    }
  });
}

async function setupAuth() {
  if (DATA.user) {
    $logoutBtn.classList.remove("hidden");
    $logoutBtn.addEventListener("click", logout);
    $userName.textContent = DATA.user;
  } else {
    $loginBtn.classList.remove("hidden");
    $loginBtn.addEventListener("click", async () => {
      try {
        await checkAuth("login");
      } catch {}
      location.reload();
    });
  }
}

function triggerDownload(url, filename = "") {
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  link.rel = "noopener";
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
}

async function withDownloadToken(url) {
  if (!DATA.user) return url;
  const tokengenUrl = new URL(url, location.href);
  tokengenUrl.searchParams.set("tokengen", "");
  const res = await fetch(tokengenUrl);
  if (!res.ok) throw new Error("Failed to fetch token");
  const token = await res.text();
  const downloadUrl = new URL(url, location.href);
  downloadUrl.searchParams.set("token", token);
  return downloadUrl.toString();
}

function setupDownloadWithToken() {
  document.querySelectorAll("a.dlwt").forEach((link) => {
    link.addEventListener("click", async (e) => {
      e.preventDefault();
      try {
        const target = e.currentTarget || e.target;
        const originalHref = target.getAttribute("href");
        const downloadUrl = await withDownloadToken(originalHref);
        triggerDownload(downloadUrl);
      } catch (err) {
        alert(`Failed to download, ${err.message}`);
      }
    });
  });
}

function setupSearch() {
  const $searchbar = document.querySelector(".searchbar");
  const $search = document.getElementById("search");
  const $mode = document.getElementById("searchMode");
  const $clear = document.getElementById("searchClearBtn");
  $searchbar.classList.remove("hidden");

  const placeholders = {
    substr: "Search",
    glob: "Glob, e.g. *.rs",
    regex: "Regex, e.g. \\.rs$",
  };
  const titles = {
    substr: "Searching for folders or files",
    glob: "Glob pattern, matched against paths, e.g. *.rs or src/**",
    regex: "Regular expression, matched against paths, e.g. ^src/.*\\.rs$",
  };
  const syncMode = () => {
    if (!$search) return;
    const mode = $mode ? $mode.value : "substr";
    $search.placeholder = placeholders[mode] || "Search";
    $search.title = titles[mode] || titles.substr;
  };
  if ($mode) {
    if (PARAMS.qmode && placeholders[PARAMS.qmode] !== undefined) {
      $mode.value = PARAMS.qmode;
    }
    $mode.addEventListener("change", syncMode);
  }
  syncMode();

  const updateClearState = () => {
    if (!$clear) return;
    const hasText = !!($search && $search.value.trim());
    const hasQuery = new URLSearchParams(window.location.search).has("q");
    $clear.disabled = !hasText && !hasQuery;
    $clear.title = $clear.disabled ? "No search to clear" : "Clear search";
  };

  const clearSearch = () => {
    if ($search) $search.value = "";
    const url = new URL(window.location.href);
    let changed = false;
    for (const key of ["q", "qmode", "limit"]) {
      if (url.searchParams.has(key)) {
        url.searchParams.delete(key);
        changed = true;
      }
    }
    if (changed) {
      location.href = url.toString();
      return;
    }
    updateClearState();
    $search?.focus();
  };

  $searchbar.addEventListener("submit", (event) => {
    event.preventDefault();
    const formData = new FormData($searchbar);
    const q = formData.get("q");
    const url = new URL(baseUrl());
    if (q) {
      url.searchParams.set("q", q);
      const qmode = formData.get("qmode");
      if (qmode && qmode !== "substr") {
        url.searchParams.set("qmode", qmode);
      }
      if (PARAMS.limit) {
        url.searchParams.set("limit", PARAMS.limit);
      }
    }
    location.href = url.toString();
  });

  if (PARAMS.q) {
    $search.value = PARAMS.q;
  }
  $search?.addEventListener("input", updateClearState);
  $clear?.addEventListener("click", clearSearch);
  updateClearState();
}

/**
 * Explain when a search stopped at its result limit.
 */
function setupSearchNotice() {
  const $notice = document.getElementById("searchNotice");
  if (!$notice || !DATA.search || !DATA.search.truncated) return;
  const limit = DATA.search.limit;
  $notice.textContent = `Showing the first ${limit} results. Refine the search to see more.`;
  $notice.classList.remove("hidden");
}

function setupIndexDownload() {
  const $download = document.querySelector(".download");
  if (!$download) return;
  $download.classList.remove("hidden");
  const $toggle = $download.querySelector(".dropdown-toggle");
  const $items = $download.querySelectorAll("[data-download-format]");
  if (DATA.allow_archive) {
    if ($toggle) {
      $toggle.disabled = false;
      $toggle.title = "Download archive";
    }
    $items.forEach((item) => {
      item.href = `${baseUrl()}?${item.dataset.downloadFormat}`;
    });
  } else {
    if ($toggle) {
      $toggle.disabled = true;
      $toggle.title = "Archive download is disabled";
    }
    $items.forEach((item) => item.removeAttribute("href"));
  }
}

function setupUploadFile() {
  const $upload = document.querySelector(".upload-file");
  const $input = document.getElementById("file");
  if (!$upload || !$input) return;
  const $label = $upload.querySelector("label");
  $upload.classList.remove("hidden");
  const enabled = !!DATA.allow_upload;
  $input.disabled = !enabled;
  if ($label) {
    $label.classList.toggle("disabled", !enabled);
    $label.setAttribute("aria-disabled", enabled ? "false" : "true");
    $label.title = enabled
      ? "Upload files/folders"
      : "Upload is disabled in this folder";
  }
  if (!enabled) return;
  $input.addEventListener("change", async (e) => {
    const files = e.target.files;
    for (let file of files) {
      new Uploader(file, []).upload();
    }
  });
}

function setupNewFolder() {
  const $newFolder = document.querySelector(".new-folder");
  $newFolder.classList.remove("hidden");
  const enabled = !!DATA.allow_upload;
  $newFolder.disabled = !enabled;
  $newFolder.title = enabled
    ? "New folder"
    : "New folder is unavailable in this folder";
  if (!enabled) return;
  $newFolder.addEventListener("click", promptNewFolder);
}

function promptNewFolder() {
  if (!DATA || !DATA.allow_upload) return;
  const name = prompt("Enter folder name");
  if (name) createFolder(name);
}

function promptNewFolderWithSelection() {
  if (!DATA || !DATA.allow_upload) return;
  const entries = selectedEntries();
  if (
    entries.length === 0 ||
    !entries.every(({ file }) => file.allow_upload && file.allow_delete)
  )
    return;
  const name = prompt("Enter folder name");
  if (!name) return;
  if (
    !name.trim() ||
    name === "." ||
    name === ".." ||
    name.includes("/") ||
    name.includes("\\")
  ) {
    alert(`Cannot create folder \`${name}\`: invalid folder name`);
    return;
  }
  createFolderWithSelection(name, entries);
}

function promptNewFile() {
  if (!DATA || !DATA.allow_upload) return;
  const name = prompt("Enter file name");
  if (name) createFile(name);
}

/* ------------------------------------------------------------------------- */
/* Editor enhancements: line-number gutter, syntax highlighting, dirty guard */
/* ------------------------------------------------------------------------- */

/** Above this size the editor skips tokenizing and only shows plain text. */
const EDITOR_HIGHLIGHT_MAX_CHARS = 200000;
const EDITOR_INDENT = "  ";

/** @type {Record<string, string>} */
const EDITOR_LANGUAGE_BY_EXTENSION = {
  ".json": "json",
  ".jsonc": "json",
  ".json5": "json",
  ".yaml": "yaml",
  ".yml": "yaml",
  ".toml": "toml",
  ".rs": "rust",
  ".js": "javascript",
  ".mjs": "javascript",
  ".cjs": "javascript",
  ".jsx": "javascript",
  ".ts": "javascript",
  ".tsx": "javascript",
  ".mts": "javascript",
  ".cts": "javascript",
  ".md": "markdown",
  ".markdown": "markdown",
  ".mdown": "markdown",
  ".mkd": "markdown",
  ".sh": "shell",
  ".bash": "shell",
  ".zsh": "shell",
  ".ksh": "shell",
  ".fish": "shell",
};

let editorLanguage = "";
let editorOriginalValue = "";
let editorDirty = false;
let editorSaving = false;
let editorHighlightTimer = null;
let editorInitialized = false;
let editorBaseTitle = "";
let unsavedModalResolver = null;
let unsavedModalPromise = null;

/**
 * Build a sticky regex rule for the tiny tokenizer.
 * @param {string} type Token type, or "" for uncoloured text.
 * @param {string} pattern Regular expression source.
 * @param {string} [flags] Extra regex flags (g/y are stripped).
 */
function tokenRule(type, pattern, flags = "") {
  const cleanFlags = flags.replace(/[gy]/g, "");
  return { type, regex: new RegExp(pattern, `${cleanFlags}y`) };
}

const PLAIN_TOKEN_RULES = [
  tokenRule("", String.raw`[A-Za-z_$][\w$]*`),
  tokenRule("", String.raw`[ \t]+`),
];

/**
 * Lightweight, dependency-free token rules per language. Each rule is tried in
 * order at the current offset, so more specific patterns come first.
 * @type {Record<string, Array<{ type: string, regex: RegExp }>>}
 */
const TOKEN_RULES = {
  json: [
    tokenRule("comment", String.raw`//[^\n]*|/\*[\s\S]*?\*/`),
    tokenRule("key", String.raw`"(?:[^"\\\n]|\\.)*"(?=\s*:)`),
    tokenRule("string", String.raw`"(?:[^"\\\n]|\\.)*"`),
    tokenRule("number", String.raw`-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?`),
    tokenRule("keyword", String.raw`\b(?:true|false|null)\b`),
    tokenRule("punct", String.raw`[{}\[\],:]`),
  ],
  yaml: [
    tokenRule("comment", String.raw`#[^\n]*`),
    tokenRule("string", String.raw`"(?:[^"\\\n]|\\.)*"|'(?:[^'\n]|'')*'`),
    tokenRule(
      "key",
      String.raw`^[ \t]*(?:-[ \t]+)?[\w.$/-][^#\n:]*?(?=[ \t]*:(?:[ \t]|$))`,
      "m",
    ),
    tokenRule("anchor", String.raw`[&*][\w-]+`),
    tokenRule("tag", String.raw`!!?[\w:/.-]+`),
    tokenRule("meta", String.raw`^%[A-Z]+[^\n]*|^---[ \t]*$|^\.\.\.[ \t]*$`, "m"),
    tokenRule(
      "keyword",
      String.raw`\b(?:true|false|null|yes|no|on|off)\b`,
      "i",
    ),
    tokenRule("number", String.raw`-?\b\d[\d_]*(?:\.\d+)?\b`),
    tokenRule("punct", String.raw`[-:,\[\]{}>|]`),
  ],
  toml: [
    tokenRule("comment", String.raw`#[^\n]*`),
    tokenRule(
      "string",
      String.raw`"""[\s\S]*?"""|'''[\s\S]*?'''|"(?:[^"\\\n]|\\.)*"|'[^'\n]*'`,
    ),
    tokenRule("section", String.raw`^[ \t]*\[\[?[^\]\n]+\]\]?`, "m"),
    tokenRule(
      "key",
      String.raw`^[ \t]*(?:[\w.-]+|"[^"\n]+")(?:[ \t]*\.[ \t]*(?:[\w.-]+|"[^"\n]+"))*(?=[ \t]*=)`,
      "m",
    ),
    tokenRule("keyword", String.raw`\b(?:true|false)\b`),
    tokenRule(
      "number",
      String.raw`\b\d{4}-\d{2}-\d{2}(?:[Tt ][\d:.]+(?:Z|[+-]\d{2}:?\d{2})?)?\b|\b\d[\d_]*(?:\.[\d_]+)?(?:[eE][+-]?\d+)?\b`,
    ),
    tokenRule("punct", String.raw`[\[\]{}.,=]`),
  ],
  rust: [
    tokenRule("comment", String.raw`//[^\n]*`),
    tokenRule("comment", String.raw`/\*[\s\S]*?\*/`),
    tokenRule("string", String.raw`r#*"[\s\S]*?"#*`),
    tokenRule("string", String.raw`b?"(?:[^"\\\n]|\\.)*"`),
    tokenRule("string", String.raw`b?'(?:[^'\\\n]|\\.)'`),
    tokenRule("type", String.raw`'[a-zA-Z_]\w*`),
    tokenRule("attribute", String.raw`#!?\[[^\]\n]*\]`),
    tokenRule(
      "keyword",
      String.raw`\b(?:as|async|await|break|const|continue|crate|dyn|else|enum|extern|false|fn|for|if|impl|in|let|loop|match|mod|move|mut|pub|ref|return|self|Self|static|struct|super|trait|true|type|unsafe|use|where|while|yield)\b`,
    ),
    tokenRule(
      "type",
      String.raw`\b(?:bool|char|str|String|u8|u16|u32|u64|u128|usize|i8|i16|i32|i64|i128|isize|f32|f64|Vec|Option|Result|Box|Rc|Arc)\b`,
    ),
    tokenRule("macro", String.raw`\b[a-zA-Z_]\w*!`),
    tokenRule(
      "number",
      String.raw`\b\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?(?:[iuf](?:8|16|32|64|128|size))?\b`,
    ),
    tokenRule("punct", String.raw`[{}()\[\];:,.<>=+\-*/&|!?@#$~^%]`),
  ],
  javascript: [
    tokenRule("comment", String.raw`//[^\n]*`),
    tokenRule("comment", String.raw`/\*[\s\S]*?\*/`),
    tokenRule("string", String.raw`\x60(?:[^\x60\\]|\\.)*\x60`),
    tokenRule("string", String.raw`"(?:[^"\\\n]|\\.)*"`),
    tokenRule("string", String.raw`'(?:[^'\\\n]|\\.)*'`),
    tokenRule(
      "keyword",
      String.raw`\b(?:async|await|break|case|catch|class|const|continue|debugger|default|delete|do|else|export|extends|finally|for|from|function|get|if|import|in|instanceof|let|new|of|return|set|static|super|switch|this|throw|try|typeof|var|void|while|with|yield|type|interface|enum|implements|namespace|declare|readonly|private|protected|public|abstract|as|satisfies|keyof|infer|is|asserts|unknown|never|any)\b`,
    ),
    tokenRule(
      "keyword",
      String.raw`\b(?:true|false|null|undefined|NaN|Infinity)\b`,
    ),
    tokenRule("function", String.raw`\b[A-Za-z_$][\w$]*(?=\s*\()`),
    tokenRule(
      "number",
      String.raw`\b(?:0[xX][\da-fA-F_]+|0[bB][01_]+|0[oO][0-7_]+|\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?n?)\b`,
    ),
    tokenRule("punct", String.raw`[{}()\[\];:,.<>=+\-*/%!&|?^~@]`),
  ],
  markdown: [
    tokenRule("comment", String.raw`<!--[\s\S]*?-->`),
    tokenRule(
      "code",
      String.raw`^\x60{3}[^\n]*\n[\s\S]*?^\x60{3}[ \t]*$`,
      "m",
    ),
    tokenRule("heading", String.raw`^#{1,6}[ \t]+[^\n]*`, "m"),
    tokenRule("quote", String.raw`^[ \t]*>[^\n]*`, "m"),
    tokenRule("code", String.raw`\x60[^\x60\n]+\x60`),
    tokenRule("link", String.raw`!?\[[^\]\n]*\]\([^)\n]*\)`),
    tokenRule("link", String.raw`^[ \t]*\[[^\]\n]+\]:[^\n]*`, "m"),
    tokenRule("bold", String.raw`\*\*[^*\n]+\*\*|__[^_\n]+__`),
    tokenRule("italic", String.raw`\*[^*\n]+\*|_[^_\n]+_`),
    tokenRule("meta", String.raw`^[ \t]*(?:[-*+]|\d+\.)[ \t]+`, "m"),
    tokenRule("meta", String.raw`^[ \t]*(?:-{3,}|\*{3,}|_{3,})[ \t]*$`, "m"),
  ],
  shell: [
    tokenRule("comment", String.raw`#[^\n]*`),
    tokenRule("string", String.raw`\$?"(?:[^"\\]|\\.)*"`),
    tokenRule("string", String.raw`\$?'(?:[^'\\]|\\.)*'`),
    tokenRule(
      "variable",
      String.raw`\$\{[^}\n]*\}|\$[A-Za-z_]\w*|\$[0-9@#?$!*-]`,
    ),
    tokenRule(
      "keyword",
      String.raw`\b(?:if|then|else|elif|fi|for|while|until|do|done|case|esac|in|function|select|time|return|exit|break|continue|local|export|readonly|declare|typeset|unset|shift|source|alias|trap|set|eval|exec)\b`,
    ),
    tokenRule("function", String.raw`^[ \t]*[A-Za-z_][\w-]*(?=[ \t]*\(\))`, "m"),
    tokenRule("number", String.raw`\b\d+\b`),
    tokenRule("punct", String.raw`[{}()\[\];|&<>!=+\-*/%^~]`),
  ],
};

/**
 * @param {string} filename
 * @returns {string} Language id understood by {@link TOKEN_RULES}, or "".
 */
function editorLanguageFor(filename) {
  return EDITOR_LANGUAGE_BY_EXTENSION[extName(filename).toLowerCase()] || "";
}

/**
 * Split text into typed tokens. Unmatched text is returned as plain tokens.
 * @param {string} code
 * @param {string} language
 * @returns {Array<{ type: string, text: string }>}
 */
function tokenizeCode(code, language) {
  const languageRules = TOKEN_RULES[language];
  if (!languageRules) return [{ type: "", text: code }];
  const rules = languageRules.concat(PLAIN_TOKEN_RULES);
  /** @type {Array<{ type: string, text: string }>} */
  const tokens = [];
  let pos = 0;
  let plainStart = 0;
  while (pos < code.length) {
    let matchedRule = null;
    let matchedText = "";
    for (const rule of rules) {
      rule.regex.lastIndex = pos;
      const match = rule.regex.exec(code);
      if (match && match[0].length > 0) {
        matchedRule = rule;
        matchedText = match[0];
        break;
      }
    }
    if (!matchedRule) {
      pos++;
      continue;
    }
    if (pos > plainStart) {
      tokens.push({ type: "", text: code.slice(plainStart, pos) });
    }
    tokens.push({ type: matchedRule.type, text: matchedText });
    pos += matchedText.length;
    plainStart = pos;
  }
  if (plainStart < code.length) {
    tokens.push({ type: "", text: code.slice(plainStart) });
  }
  return tokens;
}

/**
 * Turn tokens into one HTML fragment per logical line so the gutter can use
 * CSS counters (and stay aligned when a line wraps).
 * @param {Array<{ type: string, text: string }>} tokens
 * @returns {string[]}
 */
function renderTokenLines(tokens) {
  /** @type {string[]} */
  const lines = [];
  let parts = [];
  for (const token of tokens) {
    const pieces = token.text.split("\n");
    for (let i = 0; i < pieces.length; i++) {
      if (i > 0) {
        lines.push(parts.join(""));
        parts = [];
      }
      if (!pieces[i]) continue;
      const html = escapeHtml(pieces[i]);
      parts.push(
        token.type ? `<span class="tok-${token.type}">${html}</span>` : html,
      );
    }
  }
  lines.push(parts.join(""));
  return lines;
}

function renderEditorHighlight() {
  if (!$editor || !$editorHighlight) return;
  const value = $editor.value;
  let lines;
  if (editorLanguage && value.length <= EDITOR_HIGHLIGHT_MAX_CHARS) {
    lines = renderTokenLines(tokenizeCode(value, editorLanguage));
  } else {
    lines = value.split("\n").map((line) => escapeHtml(line));
  }
  $editorHighlight.innerHTML = lines
    .map((line) => `<span class="ln">${line || "&#8203;"}</span>`)
    .join("");
  const digits = Math.max(2, String(lines.length).length);
  $editorShell?.style.setProperty("--gutter-digits", String(digits));
  syncEditorScroll();
}

function scheduleEditorHighlight() {
  if (editorHighlightTimer !== null) window.clearTimeout(editorHighlightTimer);
  editorHighlightTimer = window.setTimeout(() => {
    editorHighlightTimer = null;
    window.requestAnimationFrame(renderEditorHighlight);
  }, 120);
}

function syncEditorScroll() {
  if (!$editor || !$editorHighlight) return;
  $editorHighlight.scrollTop = $editor.scrollTop;
  $editorHighlight.scrollLeft = $editor.scrollLeft;
}

function updateEditorDirtyState() {
  editorDirty = !!$editor && $editor.value !== editorOriginalValue;
  document
    .querySelector(".save-btn")
    ?.classList.toggle("editor-dirty", editorDirty);
  if (editorBaseTitle) {
    document.title = editorDirty ? `● ${editorBaseTitle}` : editorBaseTitle;
  }
}

function editorCanSave() {
  return (
    !!DATA &&
    DATA.kind === "Edit" &&
    !!DATA.editable &&
    !!DATA.allow_upload &&
    !!$editor &&
    !$editor.readOnly
  );
}

function setupEditorEnhancements() {
  if (editorInitialized || !$editor) return;
  editorInitialized = true;
  $editor.addEventListener("input", () => {
    updateEditorDirtyState();
    scheduleEditorHighlight();
  });
  $editor.addEventListener("scroll", syncEditorScroll, { passive: true });
  $editor.addEventListener("keydown", handleEditorKeydown);
  window.addEventListener("resize", scheduleEditorHighlight);
}

function handleEditorKeydown(event) {
  if (
    (event.ctrlKey || event.metaKey) &&
    !event.altKey &&
    event.key.toLowerCase() === "s"
  ) {
    event.preventDefault();
    if (editorCanSave()) saveChange();
    return;
  }
  if ($editor.readOnly) return;
  if (event.key === "Tab") {
    event.preventDefault();
    handleEditorTab(event.shiftKey);
    return;
  }
  if (
    event.key === "Enter" &&
    !event.shiftKey &&
    !event.ctrlKey &&
    !event.metaKey
  ) {
    handleEditorEnter(event);
  }
}

/**
 * Insert text while keeping the native undo stack when possible.
 * @param {string} text
 */
function insertEditorText(text) {
  $editor.focus();
  let inserted = false;
  try {
    inserted = document.execCommand("insertText", false, text);
  } catch {
    inserted = false;
  }
  if (inserted) return;
  const start = $editor.selectionStart;
  const end = $editor.selectionEnd;
  $editor.setRangeText(text, start, end, "end");
  $editor.dispatchEvent(new Event("input", { bubbles: true }));
}

/**
 * Tab indents the selected lines (or inserts indentation at the caret);
 * Shift+Tab removes one indentation level.
 * @param {boolean} dedent
 */
function handleEditorTab(dedent) {
  const value = $editor.value;
  const start = $editor.selectionStart;
  const end = $editor.selectionEnd;
  const selected = value.slice(start, end);
  if (selected.includes("\n")) {
    const blockStart = value.lastIndexOf("\n", start - 1) + 1;
    const nextBreak = value.indexOf("\n", end);
    const blockEnd = nextBreak === -1 ? value.length : nextBreak;
    const changed = value
      .slice(blockStart, blockEnd)
      .split("\n")
      .map((line) => {
        if (!dedent) return EDITOR_INDENT + line;
        const match = line.match(/^(?:\t| {1,2})/);
        return match ? line.slice(match[0].length) : line;
      });
    $editor.setRangeText(changed.join("\n"), blockStart, blockEnd, "select");
    $editor.dispatchEvent(new Event("input", { bubbles: true }));
    return;
  }
  if (!dedent) {
    insertEditorText(EDITOR_INDENT);
    return;
  }
  const lineStart = value.lastIndexOf("\n", start - 1) + 1;
  const match = value.slice(lineStart).match(/^(?:\t| {1,2})/);
  if (!match) return;
  const removeEnd = lineStart + match[0].length;
  const caret = Math.max(lineStart, start - match[0].length);
  $editor.setRangeText("", lineStart, removeEnd, "end");
  $editor.selectionStart = caret;
  $editor.selectionEnd = caret;
  $editor.dispatchEvent(new Event("input", { bubbles: true }));
}

/**
 * Enter keeps the current indentation and adds one level after an opening
 * bracket.
 * @param {KeyboardEvent} event
 */
function handleEditorEnter(event) {
  if ($editor.selectionStart !== $editor.selectionEnd) return;
  const value = $editor.value;
  const caret = $editor.selectionStart;
  const lineStart = value.lastIndexOf("\n", caret - 1) + 1;
  const line = value.slice(lineStart, caret);
  const indent = (line.match(/^[ \t]*/) || [""])[0];
  const extra = /[{\[(]$/.test(line.trimEnd()) ? EDITOR_INDENT : "";
  event.preventDefault();
  insertEditorText(`\n${indent}${extra}`);
}

function setupUnsavedModal() {
  const modalEl = document.getElementById("unsavedModal");
  if (!modalEl) return;
  document
    .getElementById("unsavedDiscardBtn")
    ?.addEventListener("click", () => finishUnsavedModal("discard"));
  document
    .getElementById("unsavedSaveBtn")
    ?.addEventListener("click", () => finishUnsavedModal("save"));
  modalEl.addEventListener("hidden.bs.modal", () =>
    finishUnsavedModal("cancel", true),
  );
}

/**
 * Ask what to do with unsaved editor changes.
 * @returns {Promise<"save" | "discard" | "cancel">}
 */
function confirmUnsavedChanges() {
  if (!editorDirty) return Promise.resolve("discard");
  if (unsavedModalPromise) return unsavedModalPromise;
  const modalEl = document.getElementById("unsavedModal");
  if (!modalEl || !window.bootstrap?.Modal) {
    return Promise.resolve(
      window.confirm("Discard unsaved changes?") ? "discard" : "cancel",
    );
  }
  const textEl = document.getElementById("unsavedModalText");
  if (textEl) {
    textEl.textContent = `"${baseName(baseUrl())}" has changes that have not been saved yet. What do you want to do?`;
  }
  unsavedModalPromise = new Promise((resolve) => {
    unsavedModalResolver = resolve;
    window.bootstrap.Modal.getOrCreateInstance(modalEl).show();
  });
  return unsavedModalPromise;
}

function finishUnsavedModal(action, fromHide = false) {
  const resolve = unsavedModalResolver;
  if (!resolve) return;
  unsavedModalResolver = null;
  unsavedModalPromise = null;
  if (!fromHide) {
    const modalEl = document.getElementById("unsavedModal");
    const instance = modalEl && window.bootstrap?.Modal?.getInstance(modalEl);
    instance?.hide();
  }
  resolve(action);
}

/**
 * Resolve pending editor changes before leaving the editor page.
 * @returns {Promise<boolean>} true when navigation may continue.
 */
async function guardEditorLeave() {
  if (!editorDirty) return true;
  const action = await confirmUnsavedChanges();
  if (action === "cancel") return false;
  if (action === "save") return saveChange({ silent: true });
  $editor.value = editorOriginalValue;
  updateEditorDirtyState();
  renderEditorHighlight();
  return true;
}

async function setupEditorPage() {
  const url = baseUrl();

  const $download = document.querySelector(".download");
  $download.classList.remove("hidden");
  $download.href = url;

  const $closeBtn = document.querySelector(".close-btn");
  if ($closeBtn) {
    $closeBtn.classList.remove("hidden");
    $closeBtn.addEventListener("click", closeEditorView);
  }

  if (DATA.kind == "Edit") {
    if (DATA.allow_upload && DATA.allow_delete) {
      const $moveFile = document.querySelector(".move-file");
      $moveFile.classList.remove("hidden");
      $moveFile.addEventListener("click", () => {
        const sourcePath = normalizeHref(DATA.href);
        setClipboard("move", sourcePath);
        showToast(
          `Ready to move ${sourcePath}. Navigate to a destination folder and click Paste.`,
          "primary",
        );
      });
    }

    if (DATA.allow_delete) {
      const $deleteFile = document.querySelector(".delete-file");
      $deleteFile.classList.remove("hidden");
      $deleteFile.addEventListener("click", async () => {
        const url = baseUrl();
        const name = baseName(url);
        await doDeletePath(name, url, () => {
          location.href = location.href.split("/").slice(0, -1).join("/");
        });
      });
    }

    if (DATA.editable && DATA.allow_upload) {
      const $saveBtn = document.querySelector(".save-btn");
      $saveBtn.classList.remove("hidden");
      $saveBtn.addEventListener("click", saveChange);
    }
  } else if (DATA.kind == "View") {
    $editor.readOnly = true;
  }

  if (!DATA.editable) {
    const $notEditable = document.querySelector(".not-editable");
    const url = baseUrl();
    const ext = extName(baseName(url));
    if (IFRAME_FORMATS.find((v) => v === ext)) {
      $notEditable.insertAdjacentHTML(
        "afterend",
        `<iframe src="${url}" sandbox width="100%" height="${window.innerHeight - 100}px"></iframe>`,
      );
    } else {
      $notEditable.classList.remove("hidden");
      $notEditable.textContent =
        "Cannot edit because file is too large or binary.";
    }
    return;
  }

  $editorShell.classList.remove("hidden");
  $editor.readOnly = DATA.kind == "View" || !DATA.allow_upload;
  editorBaseTitle = document.title;
  try {
    const res = await fetch(baseUrl());
    await assertResOK(res);
    const encoding = getEncoding(res.headers.get("content-type"));
    if (encoding === "utf-8") {
      $editor.value = await res.text();
    } else {
      const bytes = await res.arrayBuffer();
      const dataView = new DataView(bytes);
      const decoder = new TextDecoder(encoding);
      $editor.value = decoder.decode(dataView);
    }
  } catch (err) {
    alert(`Failed to get file, ${err.message}`);
  }
  editorLanguage = editorLanguageFor(baseName(url));
  editorOriginalValue = $editor.value;
  setupEditorEnhancements();
  renderEditorHighlight();
  updateEditorDirtyState();
}

/**
 * Delete path
 * @param {number} index
 * @returns
 */
async function deletePath(index) {
  const file = DATA.paths[index];
  if (!file) return;
  await doDeletePath(file.name, newUrl(file.name), () => {
    document.getElementById(`addPath${index}`)?.remove();
    document.getElementById(`gridPath${index}`)?.remove();
    DATA.paths[index] = null;
    selectedIndexes.delete(index);
    updatePathsVisibility();
    if (selectionMode) syncSelectionDom();
  });
}

function deleteErrorText(name, err) {
  if (err.code === "readonly-descendant") {
    return `Cannot delete \`${name}\`: the directory contains read-only entries`;
  }
  if (err.code === "delete-disabled") {
    return `Cannot delete \`${name}\`: delete is disabled`;
  }
  return `Cannot delete \`${name}\`, ${err.message}`;
}

async function doDeletePath(name, url, cb) {
  const verb = DATA.allow_trash ? "Move to trash" : "Delete";
  if (!confirm(`${verb} \`${name}\`?`)) return;
  try {
    await checkAuth();
    const res = await fetch(url, {
      method: "DELETE",
    });
    await assertResOK(res);
    cb();
  } catch (err) {
    alert(deleteErrorText(name, err));
  }
}

async function deleteSelectedPaths() {
  const entries = selectedEntries();
  if (entries.length === 0 || !entries.every(({ file }) => file.allow_delete))
    return;
  const verb = DATA.allow_trash ? "Move to trash" : "Delete";
  const prompt =
    entries.length === 1
      ? `${verb} \`${entries[0].file.name}\`?`
      : `${verb} ${entries.length} selected items?`;
  if (!confirm(prompt)) return;
  try {
    await checkAuth();
  } catch (err) {
    alert(
      entries.length === 1
        ? deleteErrorText(entries[0].file.name, err)
        : `Cannot delete selected items: ${err.message}`,
    );
    return;
  }

  let deleted = 0;
  const failures = [];
  for (const { index, file } of entries) {
    try {
      const res = await fetch(newUrl(file.name), {
        method: "DELETE",
      });
      await assertResOK(res);
      document.getElementById(`addPath${index}`)?.remove();
      document.getElementById(`gridPath${index}`)?.remove();
      DATA.paths[index] = null;
      selectedIndexes.delete(index);
      deleted++;
    } catch (err) {
      failures.push({ file, err });
    }
  }
  updatePathsVisibility();
  if (!DATA.paths.some((file) => !!file)) {
    setSelectionMode(false);
  } else {
    syncSelectionDom();
  }
  if (deleted > 0) {
    showToast(`Deleted ${deleted} item${deleted === 1 ? "" : "s"}`, "success");
  }
  if (failures.length > 0) {
    alert(
      failures
        .map(({ file, err }) => deleteErrorText(file.name, err))
        .join("\n"),
    );
  }
}

function setupCleanup() {
  const btn = document.querySelector(".cleanup-temp");
  const modalEl = document.getElementById("cleanupModal");
  if (!btn || !modalEl || !DATA.allow_delete) return;
  const optionsEl = document.getElementById("cleanupOptions");
  const summaryEl = document.getElementById("cleanupSummary");
  const progressEl = document.getElementById("cleanupProgress");
  const confirmBtn = document.getElementById("cleanupConfirmBtn");
  const cancelBtn = document.getElementById("cleanupCancelBtn");
  if (!optionsEl || !confirmBtn || !summaryEl || !progressEl) return;

  optionsEl.innerHTML = TEMP_CLEANUP_GROUPS.map(
    (group) => `
      <label class="conflict-option cleanup-option">
        <input class="form-check-input cleanup-checkbox" type="checkbox" value="${escapeHtml(group.id)}">
        <span class="conflict-option-text">
          <span class="conflict-option-title">${escapeHtml(group.label)}</span>
          <span class="conflict-option-desc">${group.patterns
            .map((pattern) => `<code>${escapeHtml(pattern)}</code>`)
            .join("")}</span>
        </span>
      </label>`,
  ).join("");

  let running = false;
  const selectedKinds = () =>
    Array.from(optionsEl.querySelectorAll("input:checked")).map(
      (input) => input.value,
    );
  const syncConfirmState = () => {
    confirmBtn.disabled = running || selectedKinds().length === 0;
  };

  optionsEl.addEventListener("change", syncConfirmState);
  modalEl.addEventListener("hidden.bs.modal", () => {
    running = false;
    if (cancelBtn) cancelBtn.disabled = false;
    confirmBtn.textContent = "Clean up";
    progressEl.classList.add("hidden");
    progressEl.textContent = "";
    progressEl.classList.remove("text-danger");
    syncConfirmState();
  });

  btn.classList.remove("hidden");
  btn.addEventListener("click", () => {
    summaryEl.textContent = `Choose temporary file types to remove recursively from ${DATA.href}.`;
    progressEl.classList.add("hidden");
    progressEl.textContent = "";
    progressEl.classList.remove("text-danger");
    syncConfirmState();
    window.bootstrap?.Modal?.getOrCreateInstance(modalEl).show();
  });

  confirmBtn.addEventListener("click", async () => {
    const kinds = selectedKinds();
    if (kinds.length === 0 || running) return;
    running = true;
    confirmBtn.disabled = true;
    if (cancelBtn) cancelBtn.disabled = true;
    confirmBtn.textContent = "Cleaning...";
    progressEl.classList.remove("hidden", "text-danger");
    progressEl.textContent =
      "Scanning folder recursively and removing matching temporary files...";
    try {
      await checkAuth();
      const url = new URL(baseUrl(), window.location.href);
      url.search = "";
      url.searchParams.set("cleanup", kinds.join(","));
      const res = await fetch(url, {
        method: "POST",
      });
      await assertResOK(res);
      const result = await res.json();
      running = false;
      if (cancelBtn) cancelBtn.disabled = false;
      confirmBtn.textContent = "Clean up";
      window.bootstrap?.Modal?.getOrCreateInstance(modalEl).hide();
      const parts = [];
      if (result.deleted > 0) {
        parts.push(
          `Removed ${result.deleted} temporary item${result.deleted === 1 ? "" : "s"}`,
        );
      }
      if (result.skipped > 0) {
        parts.push(`skipped ${result.skipped} without permission`);
      }
      if (result.failed > 0) parts.push(`${result.failed} failed`);
      if (parts.length === 0) {
        showToast("No matching temporary files found", "secondary");
      } else {
        const variant =
          result.failed > 0 || (result.skipped > 0 && result.deleted === 0)
            ? "warning"
            : "success";
        showToast(parts.join(" · "), variant);
        if (result.deleted > 0) {
          setTimeout(() => location.reload(), 600);
        }
      }
    } catch (err) {
      running = false;
      if (cancelBtn) cancelBtn.disabled = false;
      confirmBtn.disabled = false;
      confirmBtn.textContent = "Clean up";
      progressEl.textContent = `Cleanup failed: ${err.message}`;
      progressEl.classList.add("text-danger");
    }
  });
}

/**
 * Join the current directory href with an entry name to a root-relative path.
 * @param {string} href
 * @param {string} name
 */
function joinRootPath(href, name) {
  const base = href === "/" ? "" : href.replace(/\/+$/, "");
  const relative = name.replace(/^\/+/, "");
  return `${base}/${relative}`;
}

function rootPathToUrl(rootPath) {
  const parts = rootPath.split("/").filter((v) => v.length > 0);
  return DATA.uri_prefix + parts.map(encodeURIComponent).join("/");
}

/**
 * Copy path to the paste buffer.
 * @param {number} index
 */
function copyPath(index) {
  const file = DATA.paths[index];
  if (!file) return;
  const sourcePath = joinRootPath(DATA.href, file.name);
  setClipboard("copy", sourcePath);
  showToast(
    `Copied ${sourcePath}. Navigate to a destination folder and click Paste.`,
    "primary",
  );
}

/**
 * Move path to the paste buffer.
 * @param {number} index
 */
function movePath(index) {
  const file = DATA.paths[index];
  if (!file) return;
  const sourcePath = joinRootPath(DATA.href, file.name);
  setClipboard("move", sourcePath);
  showToast(
    `Ready to move ${sourcePath}. Navigate to a destination folder and click Paste.`,
    "primary",
  );
}

/* Rename dialog */

let renameTarget = null;
let renameInFlight = false;

function canRenameFile(file) {
  return !!(file && file.allow_upload && file.allow_delete);
}

function setupRenameModal() {
  const modalEl = document.getElementById("renameModal");
  const form = document.getElementById("renameForm");
  if (!modalEl || !form) return;
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    await submitRenameModal();
  });
  document
    .getElementById("renameRegexEnabled")
    ?.addEventListener("change", () => {
      syncRenameRegexFields();
      applyRenameRegexPreview();
    });
  for (const id of [
    "renameRegexFind",
    "renameRegexFlags",
    "renameRegexReplaceWith",
  ]) {
    document
      .getElementById(id)
      ?.addEventListener("input", applyRenameRegexPreview);
  }
  modalEl.addEventListener("hidden.bs.modal", () => {
    if (renameInFlight) return;
    renameTarget = null;
    resetRenameRegexFields();
    setRenameError("");
    resetRenameButtons();
  });
}

function compileRegexPattern(pattern, rawFlags) {
  const flags = (rawFlags || "").trim();
  for (const flag of flags) {
    if (!"imsu".includes(flag)) {
      return {
        error: `Unsupported regex flag \`${flag}\`. Use i, m, s, or u.`,
      };
    }
  }
  if (new Set(flags).size !== flags.length) {
    return { error: "Regex flags cannot contain duplicates." };
  }
  try {
    return { regex: new RegExp(pattern, `${flags}g`) };
  } catch (err) {
    return { error: `Invalid regular expression: ${err.message}` };
  }
}

function syncRenameRegexFields() {
  const enabled = !!document.getElementById("renameRegexEnabled")?.checked;
  document
    .getElementById("renameRegexFields")
    ?.classList.toggle("hidden", !enabled);
  const input = document.getElementById("renameInput");
  if (input) input.readOnly = enabled;
}

function resetRenameRegexFields() {
  const setValue = (id, value) => {
    const el = document.getElementById(id);
    if (!el) return;
    if (el.type === "checkbox") el.checked = !!value;
    else el.value = value;
  };
  setValue("renameRegexEnabled", false);
  setValue("renameRegexFind", "");
  setValue("renameRegexFlags", "");
  setValue("renameRegexReplaceWith", "");
  syncRenameRegexFields();
}

function computeRenameRegexResult(file) {
  const find = document.getElementById("renameRegexFind")?.value || "";
  const flags = document.getElementById("renameRegexFlags")?.value || "";
  const replaceWith =
    document.getElementById("renameRegexReplaceWith")?.value || "";
  if (!find) {
    return { emptyPattern: true, error: "Enter a regular expression to find." };
  }
  const compiled = compileRegexPattern(find, flags);
  if (compiled.error) return { error: compiled.error };
  return { name: file.name.replace(compiled.regex, replaceWith) };
}

function applyRenameRegexPreview() {
  if (!document.getElementById("renameRegexEnabled")?.checked) return;
  const file = DATA && DATA.paths ? DATA.paths[renameTarget] : null;
  const input = document.getElementById("renameInput");
  if (!file || !input) return;
  const result = computeRenameRegexResult(file);
  if (result.emptyPattern) {
    setRenameError("");
    return;
  }
  if (result.error) {
    setRenameError(result.error);
    return;
  }
  setRenameError("");
  input.value = result.name;
}

function resetRenameButtons() {
  const confirmBtn = document.getElementById("renameConfirmBtn");
  const cancelBtn = document.getElementById("renameCancelBtn");
  const closeBtn = document.querySelector("#renameModal .btn-close");
  if (confirmBtn) {
    confirmBtn.disabled = false;
    confirmBtn.textContent = "Rename";
  }
  if (cancelBtn) cancelBtn.disabled = false;
  if (closeBtn) closeBtn.disabled = false;
}

function setRenameButtonsDisabled(disabled) {
  const confirmBtn = document.getElementById("renameConfirmBtn");
  const cancelBtn = document.getElementById("renameCancelBtn");
  const closeBtn = document.querySelector("#renameModal .btn-close");
  if (confirmBtn) {
    confirmBtn.disabled = disabled;
    confirmBtn.textContent = disabled ? "Renaming…" : "Rename";
  }
  if (cancelBtn) cancelBtn.disabled = disabled;
  if (closeBtn) closeBtn.disabled = disabled;
}

function setRenameError(message) {
  const el = document.getElementById("renameError");
  if (!el) return;
  el.textContent = message || "";
  el.classList.toggle("hidden", !message);
}

function openRenameModal(index) {
  const file = DATA && DATA.paths ? DATA.paths[index] : null;
  if (!file || !canRenameFile(file)) return;
  const modalEl = document.getElementById("renameModal");
  const input = document.getElementById("renameInput");
  if (!modalEl || !input || !window.bootstrap?.Modal) {
    const name = prompt(`Rename ${file.name} to`, file.name);
    if (name == null) return;
    const message = validateRenameName(file.name, name);
    if (message) {
      alert(message);
      return;
    }
    renamePath(index, name)
      .then(() => location.reload())
      .catch((err) => alert(renameErrorText(file.name, name, err)));
    return;
  }
  renameTarget = index;
  renameInFlight = false;
  resetRenameRegexFields();
  input.value = file.name;
  setRenameError("");
  resetRenameButtons();
  const modal = window.bootstrap.Modal.getOrCreateInstance(modalEl);
  modalEl.addEventListener(
    "shown.bs.modal",
    () => {
      input.focus();
      const ext = isDirectoryPathType(file.path_type) ? "" : extName(file.name);
      if (ext) input.setSelectionRange(0, file.name.length - ext.length);
      else input.select();
    },
    { once: true },
  );
  modal.show();
}

function closeRenameModal() {
  const modalEl = document.getElementById("renameModal");
  if (!modalEl) return;
  const modal = window.bootstrap?.Modal?.getInstance(modalEl);
  if (modal) modal.hide();
}

function validateRenameName(oldName, newName) {
  if (!newName || !newName.trim()) return "Name cannot be empty.";
  if (newName === "." || newName === "..") {
    return "Name cannot be '.' or '..'.";
  }
  if (newName.includes("/") || newName.includes("\\")) {
    return "Name cannot contain '/' or '\\'.";
  }
  if (newName === oldName) return "Enter a different name.";
  return "";
}

async function renamePath(index, newName) {
  const file = DATA && DATA.paths ? DATA.paths[index] : null;
  if (!file) throw new Error("Item no longer exists");
  await checkAuth();
  const res = await fetch(newUrl(file.name), {
    method: "MOVE",
    headers: {
      Destination: newUrl(newName),
      Overwrite: "F",
    },
  });
  await assertResOK(res);
}

function renameErrorText(oldName, newName, err) {
  switch (err.code) {
    case "destination-exists":
      return `Cannot rename \`${oldName}\`: \`${newName}\` already exists.`;
    case "readonly-descendant":
      return `Cannot rename \`${oldName}\`: the directory contains read-only entries.`;
    case "upload-disabled":
      return `Cannot rename \`${oldName}\`: upload is disabled.`;
    case "delete-disabled":
      return `Cannot rename \`${oldName}\`: delete is disabled.`;
    case "forbidden":
      return `Cannot rename \`${oldName}\`: forbidden.`;
    case "invalid-destination":
      return `Cannot rename \`${oldName}\`: invalid name.`;
    default:
      return `Cannot rename \`${oldName}\`, ${err.message}`;
  }
}

async function submitRenameModal() {
  if (renameInFlight || renameTarget == null) return;
  const file = DATA && DATA.paths ? DATA.paths[renameTarget] : null;
  const input = document.getElementById("renameInput");
  if (!file || !input) {
    closeRenameModal();
    return;
  }
  let newName = input.value;
  if (document.getElementById("renameRegexEnabled")?.checked) {
    const result = computeRenameRegexResult(file);
    if (result.error) {
      setRenameError(result.error);
      document.getElementById("renameRegexFind")?.focus();
      return;
    }
    newName = result.name;
    input.value = newName;
  }
  const message = validateRenameName(file.name, newName);
  if (message) {
    setRenameError(message);
    input.focus();
    return;
  }
  renameInFlight = true;
  setRenameError("");
  setRenameButtonsDisabled(true);
  try {
    await renamePath(renameTarget, newName);
    renameInFlight = false;
    closeRenameModal();
    location.reload();
  } catch (err) {
    renameInFlight = false;
    setRenameButtonsDisabled(false);
    setRenameError(renameErrorText(file.name, newName, err));
    input.focus();
  }
}

/* Bulk rename dialog */

let bulkRenameEntries = [];
let bulkRenameInFlight = false;

function setupBulkRenameModal() {
  const modalEl = document.getElementById("bulkRenameModal");
  const form = document.getElementById("bulkRenameForm");
  if (!modalEl || !form) return;
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    await submitBulkRenameModal();
  });
  form.querySelectorAll("input, select").forEach((el) => {
    el.addEventListener("input", handleBulkRenameFieldChange);
    el.addEventListener("change", handleBulkRenameFieldChange);
  });
  modalEl.addEventListener("hidden.bs.modal", () => {
    if (bulkRenameInFlight) return;
    bulkRenameEntries = [];
    setBulkRenameError("");
    resetBulkRenameButtons();
  });
}

function handleBulkRenameFieldChange() {
  syncBulkRenameModeFields();
  updateBulkRenamePreview();
}

function syncBulkRenameModeFields() {
  const mode = document.getElementById("bulkRenameMode")?.value || "format";
  const groups = [
    ["replace", "bulkRenameReplaceFields"],
    ["add", "bulkRenameAddFields"],
    ["format", "bulkRenameFormatFields"],
  ];
  for (const [value, id] of groups) {
    document.getElementById(id)?.classList.toggle("hidden", mode !== value);
  }
  const useRegex = !!document.getElementById("bulkRenameRegex")?.checked;
  document
    .getElementById("bulkRenameRegexFlagsWrap")
    ?.classList.toggle("hidden", !useRegex);
  const hint = document.getElementById("bulkRenameReplaceHint");
  if (hint) {
    hint.textContent = useRegex
      ? "Replaces all regex matches in the name. Supports capture groups like $1, $2, $&, and $$ for a literal $. File extensions stay unchanged."
      : "Replaces all occurrences in the name. File extensions stay unchanged.";
  }
}

function resetBulkRenameFields() {
  const setValue = (id, value) => {
    const el = document.getElementById(id);
    if (!el) return;
    if (el.type === "checkbox") el.checked = !!value;
    else el.value = value;
  };
  setValue("bulkRenameMode", "format");
  setValue("bulkRenameFind", "");
  setValue("bulkRenameReplaceWith", "");
  setValue("bulkRenameRegex", false);
  setValue("bulkRenameRegexFlags", "");
  setValue("bulkRenameAddText", "");
  setValue("bulkRenameAddPosition", "prefix");
  setValue("bulkRenamePattern", "{name} {n}");
  setValue("bulkRenameStart", "1");
  setValue("bulkRenameDigits", "1");
}

function setBulkRenameError(message) {
  const el = document.getElementById("bulkRenameError");
  if (!el) return;
  el.textContent = message || "";
  el.classList.toggle("hidden", !message);
}

function resetBulkRenameButtons() {
  const confirmBtn = document.getElementById("bulkRenameConfirmBtn");
  const cancelBtn = document.getElementById("bulkRenameCancelBtn");
  const closeBtn = document.querySelector("#bulkRenameModal .btn-close");
  if (confirmBtn) confirmBtn.disabled = false;
  if (cancelBtn) cancelBtn.disabled = false;
  if (closeBtn) closeBtn.disabled = false;
}

function setBulkRenameButtonsDisabled(disabled) {
  const confirmBtn = document.getElementById("bulkRenameConfirmBtn");
  const cancelBtn = document.getElementById("bulkRenameCancelBtn");
  const closeBtn = document.querySelector("#bulkRenameModal .btn-close");
  if (confirmBtn) confirmBtn.disabled = disabled;
  if (cancelBtn) cancelBtn.disabled = disabled;
  if (closeBtn) closeBtn.disabled = disabled;
}

function closeBulkRenameModal() {
  const modalEl = document.getElementById("bulkRenameModal");
  if (!modalEl) return;
  const modal = window.bootstrap?.Modal?.getInstance(modalEl);
  if (modal) modal.hide();
}

function openBulkRenameModal() {
  const entries = selectedEntries();
  if (
    entries.length < 2 ||
    !entries.every(({ file }) => canRenameFile(file))
  )
    return;
  const modalEl = document.getElementById("bulkRenameModal");
  if (!modalEl || !window.bootstrap?.Modal) return;
  bulkRenameEntries = entries;
  bulkRenameInFlight = false;
  const title = document.getElementById("bulkRenameModalLabel");
  if (title) title.textContent = `Rename ${entries.length} items`;
  resetBulkRenameFields();
  syncBulkRenameModeFields();
  resetBulkRenameButtons();
  updateBulkRenamePreview();
  const modal = window.bootstrap.Modal.getOrCreateInstance(modalEl);
  modalEl.addEventListener(
    "shown.bs.modal",
    () => {
      const mode = document.getElementById("bulkRenameMode")?.value;
      const id =
        mode === "replace"
          ? "bulkRenameFind"
          : mode === "add"
            ? "bulkRenameAddText"
            : "bulkRenamePattern";
      const input = document.getElementById(id);
      input?.focus();
      input?.select?.();
    },
    { once: true },
  );
  modal.show();
}

function splitBulkRenameName(file) {
  const name = file.name;
  if (isDirectoryPathType(file.path_type)) {
    return { stem: name, ext: "" };
  }
  const ext = extName(name);
  return {
    stem: ext ? name.slice(0, name.length - ext.length) : name,
    ext,
  };
}

function bulkRenameDateString() {
  const now = new Date();
  return `${now.getFullYear()}-${padZero(now.getMonth() + 1, 2)}-${padZero(now.getDate(), 2)}`;
}

function bulkRenameNameError(oldName, newName) {
  if (!newName || !newName.trim()) {
    return `\`${oldName}\` would have an empty name.`;
  }
  if (newName === "." || newName === "..") {
    return `\`${oldName}\` cannot be renamed to \`${newName}\`.`;
  }
  if (newName.includes("/") || newName.includes("\\")) {
    return `\`${oldName}\` would contain a path separator.`;
  }
  return "";
}

function computeBulkRenamePlan() {
  const entries = bulkRenameEntries;
  const mode = document.getElementById("bulkRenameMode")?.value || "format";
  let start = 1;
  let digits = 1;
  let pattern = "";
  let find = "";
  let replaceWith = "";
  let regex = null;
  let addText = "";
  let addPosition = "prefix";
  if (mode === "replace") {
    find = document.getElementById("bulkRenameFind")?.value || "";
    replaceWith = document.getElementById("bulkRenameReplaceWith")?.value || "";
    const useRegex = !!document.getElementById("bulkRenameRegex")?.checked;
    if (!find) {
      return {
        ok: false,
        error: useRegex
          ? "Enter a regular expression to find."
          : "Enter text to find.",
      };
    }
    if (useRegex) {
      const flags = document.getElementById("bulkRenameRegexFlags")?.value || "";
      const compiled = compileRegexPattern(find, flags);
      if (compiled.error) return { ok: false, error: compiled.error };
      regex = compiled.regex;
    }
  } else if (mode === "add") {
    addText = document.getElementById("bulkRenameAddText")?.value || "";
    addPosition =
      document.getElementById("bulkRenameAddPosition")?.value || "prefix";
    if (!addText) return { ok: false, error: "Enter text to add." };
  } else {
    pattern = document.getElementById("bulkRenamePattern")?.value || "";
    if (!pattern) return { ok: false, error: "Pattern cannot be empty." };
    start = Number.parseInt(
      document.getElementById("bulkRenameStart")?.value,
      10,
    );
    digits = Number.parseInt(
      document.getElementById("bulkRenameDigits")?.value,
      10,
    );
    if (!Number.isInteger(start) || start < 0) {
      return { ok: false, error: "Start number must be 0 or greater." };
    }
    if (!Number.isInteger(digits) || digits < 1 || digits > 6) {
      return { ok: false, error: "Digits must be between 1 and 6." };
    }
  }
  const date = bulkRenameDateString();
  const entriesOut = [];
  for (let i = 0; i < entries.length; i++) {
    const { index, file } = entries[i];
    const oldName = file.name;
    const { stem, ext } = splitBulkRenameName(file);
    let newName = oldName;
    if (mode === "replace") {
      if (regex) {
        regex.lastIndex = 0;
        newName = stem.replace(regex, replaceWith) + ext;
      } else {
        newName = stem.split(find).join(replaceWith) + ext;
      }
    } else if (mode === "add") {
      newName =
        (addPosition === "prefix" ? addText + stem : stem + addText) + ext;
    } else {
      const tokens = {
        name: stem,
        n: String(start + i).padStart(digits, "0"),
        ext,
        date,
      };
      newName = pattern.replace(
        /\{(name|n|ext|date)\}/g,
        (_, key) => tokens[key],
      );
      if (!pattern.includes("{ext}") && ext) newName += ext;
    }
    const error = bulkRenameNameError(oldName, newName);
    if (error) return { ok: false, error };
    entriesOut.push({
      index,
      file,
      oldName,
      newName,
      changed: newName !== oldName,
    });
  }
  const changes = entriesOut.filter((entry) => entry.changed);
  if (changes.length === 0) {
    return { ok: false, error: "No names will change." };
  }
  const seen = new Map();
  for (const change of changes) {
    if (seen.has(change.newName)) {
      return {
        ok: false,
        error: `\`${seen.get(change.newName)}\` and \`${change.oldName}\` would both become \`${change.newName}\`.`,
      };
    }
    seen.set(change.newName, change.oldName);
  }
  const existing = new Set(
    (DATA.paths || []).filter(Boolean).map((file) => file.name),
  );
  for (const change of changes) {
    if (existing.has(change.newName)) {
      return {
        ok: false,
        error: `\`${change.newName}\` already exists in this folder.`,
      };
    }
  }
  return { ok: true, plan: { entries: entriesOut, changes } };
}

function updateBulkRenamePreview() {
  const preview = document.getElementById("bulkRenamePreview");
  const confirmBtn = document.getElementById("bulkRenameConfirmBtn");
  if (!preview || !confirmBtn) return;
  if (bulkRenameEntries.length === 0) {
    preview.innerHTML = "";
    return;
  }
  const result = computeBulkRenamePlan();
  if (!result.ok) {
    setBulkRenameError(result.error);
    preview.innerHTML = `<div class="bulk-rename-empty">No preview available.</div>`;
    confirmBtn.disabled = true;
    confirmBtn.textContent = "Rename";
    return;
  }
  setBulkRenameError("");
  const { entries, changes } = result.plan;
  const shown = entries.slice(0, 8);
  const rows = shown
    .map(
      (entry) => `
    <div class="bulk-rename-row${entry.changed ? "" : " unchanged"}">
      <span class="old-name" title="${escapeHtml(entry.oldName)}">${escapeHtml(entry.oldName)}</span>
      <span class="rename-arrow" aria-hidden="true">→</span>
      <span class="new-name" title="${escapeHtml(entry.newName)}">${escapeHtml(entry.newName)}</span>
    </div>`,
    )
    .join("");
  const more =
    entries.length > shown.length
      ? `<div class="bulk-rename-more">…and ${entries.length - shown.length} more</div>`
      : "";
  const unchangedCount = entries.length - changes.length;
  const unchanged =
    unchangedCount > 0
      ? `<div class="bulk-rename-more">${unchangedCount} unchanged item${unchangedCount === 1 ? "" : "s"} will be skipped.</div>`
      : "";
  preview.innerHTML = rows + more + unchanged;
  confirmBtn.disabled = false;
  confirmBtn.textContent = `Rename ${changes.length} item${changes.length === 1 ? "" : "s"}`;
}

async function submitBulkRenameModal() {
  if (bulkRenameInFlight) return;
  const result = computeBulkRenamePlan();
  if (!result.ok) {
    setBulkRenameError(result.error);
    return;
  }
  const changes = result.plan.changes;
  bulkRenameInFlight = true;
  setBulkRenameError("");
  setBulkRenameButtonsDisabled(true);
  try {
    await checkAuth();
  } catch (err) {
    bulkRenameInFlight = false;
    setBulkRenameButtonsDisabled(false);
    setBulkRenameError(`Cannot rename: ${err.message}`);
    return;
  }
  let renamed = 0;
  let failure = null;
  for (const change of changes) {
    try {
      const res = await fetch(newUrl(change.oldName), {
        method: "MOVE",
        headers: {
          Destination: newUrl(change.newName),
          Overwrite: "F",
        },
      });
      await assertResOK(res);
      renamed++;
    } catch (err) {
      failure = { change, err };
      break;
    }
  }
  bulkRenameInFlight = false;
  setBulkRenameButtonsDisabled(false);
  if (failure) {
    const message = renameErrorText(
      failure.change.oldName,
      failure.change.newName,
      failure.err,
    );
    if (renamed > 0) {
      alert(
        `${message}\n${renamed} item${renamed === 1 ? "" : "s"} renamed before the failure.`,
      );
      closeBulkRenameModal();
      setSelectionMode(false);
      location.reload();
    } else {
      setBulkRenameError(message);
    }
    return;
  }
  closeBulkRenameModal();
  setSelectionMode(false);
  showToast(`Renamed ${renamed} item${renamed === 1 ? "" : "s"}`, "success");
  setTimeout(() => location.reload(), 400);
}

/* Item info modal */

let infoTaskId = null;
let infoPollTimer = null;
let infoSnapshot = null;
let infoPath = null;
let infoFile = null;

function setupInfoModal() {
  const modalEl = document.getElementById("infoModal");
  if (!modalEl) return;
  modalEl.addEventListener("hidden.bs.modal", () => {
    const wasActive =
      infoTaskId != null &&
      infoSnapshot &&
      isActiveStatus(infoSnapshot.status);
    stopInfoPolling();
    const id = infoTaskId;
    infoTaskId = null;
    infoSnapshot = null;
    if (wasActive && id != null) {
      fetch(`${tasksUrl()}/${id}/cancel`, { method: "POST" }).catch(() => {});
    }
  });
  document
    .getElementById("infoCancelBtn")
    ?.addEventListener("click", cancelInfoScan);
  document
    .getElementById("infoHashBtn")
    ?.addEventListener("click", computeInfoHash);
}

function stopInfoPolling() {
  if (infoPollTimer) {
    clearInterval(infoPollTimer);
    infoPollTimer = null;
  }
}

async function showItemInfo(index) {
  const file = DATA.paths[index];
  if (!file) return;
  stopInfoPolling();
  infoFile = file;
  infoPath = joinRootPath(DATA.href, file.name);
  infoSnapshot = null;
  infoTaskId = null;

  const title = document.getElementById("infoModalLabel");
  if (title) title.textContent = `Information — ${file.name}`;

  const hashWrap = document.getElementById("infoHashWrap");
  const hashText = document.getElementById("infoHashText");
  const hashBtn = document.getElementById("infoHashBtn");
  const showHash = !isDirectoryPathType(file.path_type);
  hashWrap?.classList.toggle("hidden", !showHash);
  if (hashText) hashText.textContent = "SHA-256 not computed yet.";
  if (hashBtn) hashBtn.disabled = false;

  const isDir = isDirectoryPathType(file.path_type);
  const scanEl = document.getElementById("infoScan");
  scanEl?.classList.toggle("hidden", !isDir);
  setInfoScanText("Starting scan…", 0);
  renderInfoDetails(file, null, null);

  const modalEl = document.getElementById("infoModal");
  const modal =
    modalEl && window.bootstrap?.Modal
      ? bootstrap.Modal.getOrCreateInstance(modalEl)
      : null;
  modal?.show();

  try {
    const res = await fetch(tasksUrl(), {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ action: "info", source: infoPath }),
    });
    await assertResOK(res);
    const task = await res.json();
    infoTaskId = task.id;
    infoSnapshot = task;
    updateInfoScan(task);
    if (isFinishedStatus(task.status)) {
      finishInfoTask(task);
    } else {
      infoPollTimer = setInterval(() => {
        pollInfoTask().catch(() => {});
      }, 500);
    }
  } catch (err) {
    setInfoScanText(`Could not start scan: ${err.message}`, 0);
    document.getElementById("infoCancelBtn")?.classList.add("hidden");
  }
}

async function pollInfoTask() {
  if (infoTaskId == null) return;
  const res = await fetch(`${tasksUrl()}/${infoTaskId}`);
  if (!res.ok) return;
  const task = await res.json();
  infoSnapshot = task;
  if (isFinishedStatus(task.status)) {
    stopInfoPolling();
    finishInfoTask(task);
  } else {
    updateInfoScan(task);
  }
}

function finishInfoTask(task) {
  if (task.status === "completed" && task.info && infoFile) {
    document.getElementById("infoScan")?.classList.add("hidden");
    renderInfoDetails(infoFile, task.info, task.skipped || 0);
  } else if (task.status === "failed") {
    setInfoScanText(`Scan failed: ${task.error || "unknown error"}`, 0);
    document.getElementById("infoCancelBtn")?.classList.add("hidden");
  } else if (task.status === "canceled") {
    setInfoScanText("Scan canceled.", 0);
    document.getElementById("infoCancelBtn")?.classList.add("hidden");
  }
}

function updateInfoScan(task) {
  const scanned = task.files_done || 0;
  const text =
    task.files_total > 0
      ? `Scanning… ${scanned} of ${task.files_total} files`
      : `Scanning… ${scanned} files scanned`;
  setInfoScanText(text, taskPercent(task) ?? 0);
}

function setInfoScanText(text, percent) {
  const textEl = document.getElementById("infoScanText");
  if (textEl) textEl.textContent = text;
  const bar = document.getElementById("infoScanBar");
  if (bar) {
    bar.style.width = `${percent}%`;
    bar.parentElement?.setAttribute("aria-valuenow", `${Math.round(percent)}`);
  }
}

async function cancelInfoScan() {
  if (infoTaskId == null) return;
  try {
    const res = await fetch(`${tasksUrl()}/${infoTaskId}/cancel`, {
      method: "POST",
    });
    await assertResOK(res);
  } catch {
    // The next poll still reports the task state.
  }
  await pollInfoTask().catch(() => {});
}

async function computeInfoHash() {
  const hashText = document.getElementById("infoHashText");
  const hashBtn = document.getElementById("infoHashBtn");
  if (!infoPath || !hashText) return;
  if (hashBtn) hashBtn.disabled = true;
  hashText.textContent = "Computing SHA-256…";
  try {
    const res = await fetch(`${rootPathToUrl(infoPath)}?hash`);
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const hash = (await res.text()).trim();
    hashText.textContent = hash ? `SHA-256: ${hash}` : "SHA-256 unavailable.";
  } catch {
    hashText.textContent =
      "SHA-256 unavailable (hashing may not be enabled on this server).";
  }
}

function infoRow(label, value) {
  if (value === null || value === undefined || value === "") return "";
  return `<div class="info-row"><dt>${escapeHtml(label)}</dt><dd>${escapeHtml(String(value))}</dd></div>`;
}

function formatBytes(bytes) {
  return `${formatFileSize(bytes).join(" ")} (${Number(bytes).toLocaleString()} bytes)`;
}

function permissionText(modeOctal, readonly) {
  const mode = `0${modeOctal.toString(8).padStart(3, "0")}`;
  const letters = "rwxrwxrwx";
  let rwx = "";
  for (let i = 0; i < 9; i++) {
    rwx += modeOctal & (1 << (8 - i)) ? letters[i] : "-";
  }
  return `${mode} (${rwx})${readonly ? " · read-only" : ""}`;
}

function infoTypeLabel(file, info) {
  const labels = {
    Dir: "Folder",
    SymlinkDir: "Symlink to folder",
    File: "File",
    SymlinkFile: "Symlink to file",
  };
  let label = labels[file.path_type] || file.path_type;
  if (info?.symlink_target) label += ` → ${info.symlink_target}`;
  return label;
}

function renderInfoDetails(file, info, skipped) {
  const el = document.getElementById("infoDetails");
  if (!el) return;
  const rows = [];
  rows.push(infoRow("Name", file.name));
  rows.push(infoRow("Path", infoPath));
  rows.push(infoRow("Type", infoTypeLabel(file, info)));
  if (info && info.kind === "dir") {
    rows.push(infoRow("Total size", formatBytes(info.total_size_bytes)));
  } else if (info) {
    rows.push(infoRow("Size", formatBytes(info.size_bytes)));
  } else if (isDirectoryPathType(file.path_type)) {
    rows.push(
      infoRow("Direct items", formatDirSize(file.size).trim()),
    );
  } else {
    rows.push(infoRow("Size", formatBytes(file.size)));
  }
  rows.push(
    infoRow("Modified", formatMtime(info?.modified_ms ?? file.mtime)),
  );
  if (info?.created_ms) rows.push(infoRow("Created", formatMtime(info.created_ms)));
  if (info?.mime) rows.push(infoRow("Content type", info.mime));
  if (info && info.mode_octal != null) {
    rows.push(
      infoRow("Permissions", permissionText(info.mode_octal, info.readonly)),
    );
  } else if (info && info.readonly) {
    rows.push(infoRow("Permissions", "Read-only"));
  }
  if (info && info.uid != null && info.gid != null) {
    rows.push(infoRow("Owner", `uid ${info.uid} · gid ${info.gid}`));
  }
  if (info?.link_count > 1) {
    rows.push(infoRow("Hard links", `${info.link_count}`));
  }
  if (file.etag) rows.push(infoRow("ETag", file.etag));
  if (file.readonly_descendant) {
    rows.push(infoRow("Access", "Contains read-only entries"));
  }

  let html = `<div class="info-section-title">Item</div><dl class="info-details">${rows.join("")}</dl>`;

  if (isDirectoryPathType(file.path_type)) {
    let contents;
    if (info) {
      const contentRows = [
        infoRow("Total size", formatBytes(info.total_size_bytes)),
        infoRow("Files", Number(info.file_count).toLocaleString()),
        infoRow("Folders", Number(info.dir_count).toLocaleString()),
        infoRow("Symlinks", Number(info.symlink_count).toLocaleString()),
        infoRow("Total items", Number(info.total_count).toLocaleString()),
        infoRow(
          "Direct items",
          Number(info.direct_children).toLocaleString(),
        ),
        infoRow("Maximum depth", `${info.max_depth}`),
        infoRow("Newest modified", formatMtime(info.newest_mtime_ms ?? 0)),
        infoRow("Oldest modified", formatMtime(info.oldest_mtime_ms ?? 0)),
      ];
      if (info.largest_file) {
        contentRows.push(
          infoRow(
            "Largest file",
            `${info.largest_file.path} (${formatBytes(info.largest_file.size_bytes)})`,
          ),
        );
      }
      if (skipped > 0) {
        contentRows.push(
          infoRow("Skipped entries", `${skipped} (not readable)`),
        );
      }
      contents = contentRows.join("");
    } else {
      contents = infoRow("Contents", "Scanning…");
    }
    html += `<div class="info-section-title">Contents</div><dl class="info-details">${contents}</dl>`;
  }
  el.innerHTML = html;
}

let conflictModalResolver = null;

function setupConflictModal() {
  const modalEl = document.getElementById("conflictModal");
  if (!modalEl) return;
  modalEl.addEventListener("hidden.bs.modal", () => {
    if (conflictModalResolver) {
      const resolve = conflictModalResolver;
      conflictModalResolver = null;
      resolve(null);
    }
  });
  modalEl.addEventListener("shown.bs.modal", () => {
    const selected = modalEl.querySelector(
      'input[name="conflictPolicy"]:checked',
    );
    if (selected) selected.focus();
  });
  const confirmBtn = document.getElementById("conflictConfirmBtn");
  if (confirmBtn) {
    confirmBtn.addEventListener("click", () => {
      const selected = modalEl.querySelector(
        'input[name="conflictPolicy"]:checked',
      );
      finishConflictModal(selected ? selected.value : null);
    });
  }
  modalEl.addEventListener("keydown", (event) => {
    if (
      event.key === "Enter" &&
      event.target instanceof HTMLInputElement &&
      event.target.name === "conflictPolicy"
    ) {
      event.preventDefault();
      confirmBtn?.click();
    }
  });
}

function finishConflictModal(policy) {
  if (!conflictModalResolver) return;
  const resolve = conflictModalResolver;
  conflictModalResolver = null;
  const modalEl = document.getElementById("conflictModal");
  const instance = modalEl && window.bootstrap?.Modal?.getInstance(modalEl);
  if (instance) instance.hide();
  resolve(policy);
}

function isDirectoryPathType(pathType) {
  return pathType === "Dir" || pathType === "SymlinkDir";
}

async function fetchDirItemMap(rootDir) {
  const dir = rootDir === "/" ? "/" : rootDir.replace(/\/+$/, "") + "/";
  let url = rootPathToUrl(dir);
  if (!url.endsWith("/")) url += "/";
  url += "?json";
  const res = await fetch(url, {
    headers: {
      Accept: "application/json",
    },
  });
  if (!res.ok) return null;
  const data = await res.json();
  const map = new Map();
  for (const item of data.paths || []) {
    if (item && item.name) map.set(item.name, item);
  }
  return map;
}

async function collectPasteConflicts(jobs) {
  const conflicting = [];
  for (const job of jobs) {
    const res = await fetch(rootPathToUrl(job.destination), {
      method: "HEAD",
    });
    if (res.status === 200) conflicting.push(job);
  }
  if (conflicting.length === 0) return [];

  const dirCache = new Map();
  const getDirMap = (dir) => {
    if (!dirCache.has(dir)) {
      dirCache.set(
        dir,
        fetchDirItemMap(dir).catch(() => null),
      );
    }
    return dirCache.get(dir);
  };
  const conflicts = [];
  for (const job of conflicting) {
    const name = rootPathBaseName(job.source);
    const [sourceMap, destMap] = await Promise.all([
      getDirMap(dirOfPath(job.source)),
      getDirMap(dirOfPath(job.destination)),
    ]);
    conflicts.push({
      ...job,
      name,
      sourceMeta: sourceMap?.get(name) || null,
      destMeta: destMap?.get(name) || null,
    });
  }
  return conflicts;
}

function formatConflictMeta(meta) {
  if (!meta) return "Metadata unavailable";
  const isDir = isDirectoryPathType(meta.path_type);
  const size = isDir
    ? `${meta.size || 0} item${meta.size === 1 ? "" : "s"}`
    : formatFileSize(meta.size || 0).join(" ");
  const mtime = formatMtime(meta.mtime);
  return [size, mtime].filter(Boolean).join(" · ");
}

function conflictBadgesHtml(conflict) {
  const src = conflict.sourceMeta;
  const dst = conflict.destMeta;
  const badges = [];
  if (!src || !dst) {
    badges.push(`<span class="badge text-bg-secondary">Already exists</span>`);
    return badges.join("");
  }
  const srcDir = isDirectoryPathType(src.path_type);
  const dstDir = isDirectoryPathType(dst.path_type);
  if (srcDir !== dstDir) {
    badges.push(`<span class="badge text-bg-danger">Type differs</span>`);
    return badges.join("");
  }
  if (srcDir && dstDir) {
    badges.push(`<span class="badge text-bg-secondary">Folder exists</span>`);
    if ((src.mtime || 0) > (dst.mtime || 0)) {
      badges.push(`<span class="badge text-bg-info">Source newer</span>`);
    }
    if ((src.size || 0) !== (dst.size || 0)) {
      badges.push(
        `<span class="badge text-bg-warning">Item count differs</span>`,
      );
    }
    return badges.join("");
  }
  if ((src.mtime || 0) > (dst.mtime || 0)) {
    badges.push(`<span class="badge text-bg-info">Source newer</span>`);
  }
  if ((src.size || 0) !== (dst.size || 0)) {
    badges.push(`<span class="badge text-bg-warning">Size differs</span>`);
  }
  if (badges.length === 0) {
    badges.push(
      `<span class="badge text-bg-secondary">Same size and date</span>`,
    );
  }
  return badges.join("");
}

function renderConflictModal(conflicts) {
  const summary = document.getElementById("conflictSummary");
  const list = document.getElementById("conflictList");
  if (summary) {
    const count = conflicts.length;
    summary.textContent = `${count} ${count === 1 ? "item already exists" : "items already exist"} in the destination folder. Choose how to handle the conflict${count === 1 ? "" : "s"}:`;
  }
  if (!list) return;
  const shown = conflicts.slice(0, 5);
  const items = shown
    .map((conflict) => {
      const label = conflict.name || conflict.source;
      const srcText = formatConflictMeta(conflict.sourceMeta);
      const dstText = formatConflictMeta(conflict.destMeta);
      return `
      <div class="conflict-item">
        <div class="conflict-name">${escapeHtml(label)}</div>
        <div class="conflict-compare">
          <div class="conflict-side"><strong>Source</strong>${escapeHtml(srcText)}</div>
          <div class="conflict-side"><strong>Existing</strong>${escapeHtml(dstText)}</div>
        </div>
        <div class="conflict-badges">${conflictBadgesHtml(conflict)}</div>
      </div>`;
    })
    .join("");
  const more =
    conflicts.length > shown.length
      ? `<div class="text-secondary small">…and ${conflicts.length - shown.length} more</div>`
      : "";
  list.innerHTML = items + more;
}

function askConflictPolicy(conflicts) {
  const modalEl = document.getElementById("conflictModal");
  if (!modalEl || !window.bootstrap?.Modal) {
    const prompt =
      conflicts.length === 1
        ? "Override existing file or folder?"
        : `Override ${conflicts.length} existing files or folders?`;
    return Promise.resolve(confirm(prompt) ? "overwrite" : null);
  }
  renderConflictModal(conflicts);
  const defaultRadio = modalEl.querySelector(
    'input[name="conflictPolicy"][value="newer-or-different-size"]',
  );
  if (defaultRadio) defaultRadio.checked = true;
  if (conflictModalResolver) {
    const previous = conflictModalResolver;
    conflictModalResolver = null;
    previous(null);
  }
  return new Promise((resolve) => {
    conflictModalResolver = resolve;
    const modal = bootstrap.Modal.getOrCreateInstance(modalEl, {
      backdrop: "static",
      keyboard: true,
    });
    modal.show();
  });
}

/**
 * Paste the copied or moved paths into the current folder as background tasks.
 */
async function pasteClipboard() {
  if (!clipboardState || !DATA || DATA.kind !== "Index") return;
  const action = clipboardState.action;
  const sources = clipboardSources();
  if (sources.length === 0) return;

  const jobs = [];
  for (const source of sources) {
    const name = rootPathBaseName(source);
    if (!name) continue;
    const destination = joinRootPath(DATA.href, name);
    if (destination === source) continue;
    jobs.push({ source, destination });
  }
  if (jobs.length === 0) {
    showToast("Source and destination are the same folder", "secondary");
    return;
  }

  await runTransferJobs(action, jobs);
}

/**
 * Run copy/move jobs as background tasks. Asks for a conflict policy first
 * when any destination already exists, and reports per-item failures.
 * @param {"copy" | "move"} action
 * @param {{ source: string, destination: string }[]} jobs
 */
async function runTransferJobs(action, jobs) {
  try {
    await checkAuth();
    const conflicts = await collectPasteConflicts(jobs);
    let conflictPolicy = "overwrite";
    if (conflicts.length > 0) {
      const chosenPolicy = await askConflictPolicy(conflicts);
      if (!chosenPolicy) return;
      conflictPolicy = chosenPolicy;
    }
    let started = 0;
    const startedSources = [];
    const failures = [];
    for (const job of jobs) {
      try {
        const task = await startTask(
          action,
          job.source,
          job.destination,
          conflictPolicy,
        );
        if (task && isActiveStatus(task.status)) started++;
        startedSources.push(job.source);
      } catch (err) {
        failures.push({ job, err });
      }
    }
    if (
      action === "move" &&
      clipboardState?.action === "move" &&
      startedSources.length > 0
    ) {
      removeClipboardSources(startedSources);
    }
    if (started > 0) {
      if (jobs.length === 1) {
        showToast(`${capitalize(action)} started in the background`, "primary");
      } else {
        showToast(
          `${capitalize(action)} started for ${started} item${started === 1 ? "" : "s"} in the background`,
          "primary",
        );
      }
    }
    if (failures.length > 0) {
      alert(
        failures
          .map(({ job, err }) =>
            taskErrorText(action, job.source, job.destination, err),
          )
          .join("\\n"),
      );
    }
  } catch (err) {
    if (jobs.length === 1) {
      alert(taskErrorText(action, jobs[0].source, jobs[0].destination, err));
    } else {
      alert(`Failed to ${action} selected items: ${err.message}`);
    }
  }
}

async function startTask(action, source, destination, conflict = "overwrite") {
  const res = await fetch(tasksUrl(), {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
    },
    body: JSON.stringify({ action, source, destination, conflict }),
  });
  await assertResOK(res);
  const task = await res.json();
  registerTask(task);
  if (!taskEventSource) pollTasks().catch(() => {});
  return task;
}

function taskErrorText(action, source, destination, err) {
  const verb = action === "copy" ? "copy" : "move";
  const gerund = action === "copy" ? "copying" : "moving";
  if (err.code === "readonly-descendant") {
    return `Cannot ${verb} \`${source}\`: the directory contains read-only entries`;
  } else if (err.code === "upload-disabled" || err.code === "delete-disabled") {
    return `Cannot ${verb} \`${source}\`: ${gerund} is disabled`;
  } else if (err.code === "too-many-tasks") {
    return `Cannot ${verb} \`${source}\`: too many background tasks are already pending`;
  } else if (
    err.code === "invalid-task" ||
    err.code === "invalid-path" ||
    err.code === "invalid-destination"
  ) {
    return `Cannot ${verb} \`${source}\` to \`${destination}\`: ${err.message}`;
  } else if (err.code === "forbidden") {
    return `Cannot ${verb} \`${source}\`: ${err.message}`;
  } else {
    return `Cannot ${verb} \`${source}\` to \`${destination}\`, ${err.message}`;
  }
}

/**
 * Close the editor view and return to the file's folder.
 */
async function closeEditorView() {
  if (!(await guardEditorLeave())) return;
  const url = baseUrl();
  const withoutTrailingSlash = url.endsWith("/") ? url.slice(0, -1) : url;
  const slash = withoutTrailingSlash.lastIndexOf("/");
  const parentUrl = slash >= 0 ? withoutTrailingSlash.slice(0, slash + 1) : "/";
  if (window.opener) {
    window.close();
    window.setTimeout(() => {
      if (!window.closed) location.href = parentUrl;
    }, 100);
    return;
  }
  location.href = parentUrl;
}

/**
 * Save editor change
 * @param {{ silent?: boolean }} [options]
 * @returns {Promise<boolean>} whether the file was saved.
 */
async function saveChange(options = {}) {
  if (!editorCanSave() || editorSaving) return false;
  editorSaving = true;
  const $saveBtn = document.querySelector(".save-btn");
  $saveBtn?.classList.add("editor-saving");
  try {
    const res = await fetch(baseUrl(), {
      method: "PUT",
      body: $editor.value,
    });
    await assertResOK(res);
    editorOriginalValue = $editor.value;
    updateEditorDirtyState();
    if (!options.silent) showToast("File saved", "success");
    return true;
  } catch (err) {
    alert(`Failed to save file, ${err.message}`);
    return false;
  } finally {
    editorSaving = false;
    $saveBtn?.classList.remove("editor-saving");
  }
}

async function checkAuth(variant) {
  if (!DATA.auth) return;
  const qs = variant ? `?${variant}` : "";
  const res = await fetch(baseUrl() + qs, {
    method: "CHECKAUTH",
  });
  await assertResOK(res);
  $loginBtn.classList.add("hidden");
  $logoutBtn.classList.remove("hidden");
  $userName.textContent = await res.text();
}

function logout() {
  if (!DATA.auth) return;
  const url = baseUrl();
  const xhr = new XMLHttpRequest();
  xhr.open("LOGOUT", url, true, DATA.user);
  xhr.onload = () => {
    location.href = url;
  };
  xhr.send();
}

/**
 * Create a folder
 * @param {string} name
 */
async function createFolder(name) {
  const url = newUrl(name);
  try {
    await checkAuth();
    const res = await fetch(url, {
      method: "MKCOL",
    });
    await assertResOK(res);
    location.href = url;
  } catch (err) {
    alert(createFolderErrorText(name, err));
  }
}

function createFolderErrorText(name, err) {
  if (err.code === "already-exists") {
    return `Cannot create folder \`${name}\`: it already exists`;
  }
  if (err.code === "upload-disabled") {
    return `Cannot create folder \`${name}\`: upload is disabled`;
  }
  return `Cannot create folder \`${name}\`, ${err.message}`;
}

async function createFolderWithSelection(name, entries) {
  const folderUrl = newUrl(name);
  try {
    await checkAuth();
    const res = await fetch(folderUrl, {
      method: "MKCOL",
    });
    await assertResOK(res);
  } catch (err) {
    alert(createFolderErrorText(name, err));
    return;
  }
  let moved = 0;
  const failures = [];
  for (const { file } of entries) {
    try {
      const res = await fetch(newUrl(file.name), {
        method: "MOVE",
        headers: {
          Destination: newUrl(`${name}/${file.name}`),
          Overwrite: "F",
        },
      });
      await assertResOK(res);
      moved++;
    } catch (err) {
      failures.push({ file, err });
    }
  }
  setSelectionMode(false);
  if (failures.length > 0) {
    alert(
      failures
        .map(
          ({ file, err }) =>
            `Cannot move \`${file.name}\` into \`${name}\`, ${err.message}`,
        )
        .join("\n"),
    );
  }
  if (moved > 0) {
    showToast(
      `Created \`${name}\` with ${moved} item${moved === 1 ? "" : "s"}`,
      "success",
    );
  }
  setTimeout(() => location.reload(), moved > 0 ? 400 : 0);
}

async function createFile(name) {
  const url = newUrl(name);
  try {
    await checkAuth();
    const res = await fetch(url, {
      method: "PUT",
      body: "",
    });
    await assertResOK(res);
    location.href = url + "?edit";
  } catch (err) {
    if (err.code === "upload-disabled") {
      alert(`Cannot create file \`${name}\`: upload is disabled`);
    } else if (err.code === "delete-disabled") {
      alert(`Cannot create file \`${name}\`: delete is disabled`);
    } else {
      alert(`Cannot create file \`${name}\`, ${err.message}`);
    }
  }
}

async function addFileEntries(entries, dirs) {
  for (const entry of entries) {
    if (entry.isFile) {
      entry.file((file) => {
        new Uploader(file, dirs).upload();
      });
    } else if (entry.isDirectory) {
      const dirReader = entry.createReader();

      const successCallback = (entries) => {
        if (entries.length > 0) {
          addFileEntries(entries, [...dirs, entry.name]);
          dirReader.readEntries(successCallback);
        }
      };

      dirReader.readEntries(successCallback);
    }
  }
}

/* Background tasks UI */

function tasksUrl() {
  return `${DATA.uri_prefix}__duck-fs__/tasks`;
}

function setupTaskUI() {
  if ($taskList) {
    $taskList.addEventListener("click", async (event) => {
      const btn = event.target.closest(".task-cancel-btn");
      if (!btn) return;
      const id = Number(btn.dataset.taskId);
      if (!id) return;
      btn.disabled = true;
      try {
        await cancelTask(id);
      } catch (err) {
        btn.disabled = false;
        showToast(`Failed to cancel task: ${err.message}`, "danger");
      }
    });
  }
  if ($taskClearBtn) {
    $taskClearBtn.addEventListener("click", () => {
      for (const id of sessionFinished) {
        ignoredTaskIds.add(id);
      }
      sessionFinished.clear();
      saveSessionFinished();
      renderTasksUI();
    });
  }
}

function supportsEventSource() {
  return typeof EventSource !== "undefined";
}

function startTaskUpdates() {
  if (supportsEventSource()) {
    connectTaskStream();
  } else {
    startTaskPolling();
  }
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) return;
    if (supportsEventSource()) {
      if (!taskEventSource && !taskReconnectTimer) connectTaskStream();
    } else {
      pollTasks().catch(() => {});
    }
  });
  window.addEventListener("pagehide", stopTaskStream);
  window.addEventListener("pageshow", () => {
    if (supportsEventSource() && !taskEventSource && !taskReconnectTimer) {
      connectTaskStream();
    }
  });
}

function connectTaskStream() {
  if (taskEventSource) return;
  const source = new EventSource(`${tasksUrl()}/events`);
  taskEventSource = source;
  source.addEventListener("snapshot", (event) => {
    let tasks;
    try {
      tasks = JSON.parse(event.data);
    } catch {
      return;
    }
    if (Array.isArray(tasks)) processTaskUpdate(tasks);
  });
  source.addEventListener("task", (event) => {
    let task;
    try {
      task = JSON.parse(event.data);
    } catch {
      return;
    }
    if (task && task.id != null) registerTask(task);
  });
  source.onopen = () => {
    taskReconnectDelay = TASKS_SSE_RECONNECT_DELAY;
  };
  source.onerror = () => {
    source.close();
    if (taskEventSource === source) taskEventSource = null;
    scheduleTaskReconnect();
  };
}

function scheduleTaskReconnect() {
  if (taskReconnectTimer || document.hidden) return;
  taskReconnectTimer = setTimeout(() => {
    taskReconnectTimer = null;
    connectTaskStream();
  }, taskReconnectDelay);
  taskReconnectDelay = Math.min(
    taskReconnectDelay * 2,
    TASKS_SSE_MAX_RECONNECT_DELAY,
  );
}

function stopTaskStream() {
  if (taskEventSource) {
    taskEventSource.close();
    taskEventSource = null;
  }
  if (taskReconnectTimer) {
    clearTimeout(taskReconnectTimer);
    taskReconnectTimer = null;
  }
}

function startTaskPolling() {
  pollTasks().catch(() => {});
  if (taskPollTimer) clearInterval(taskPollTimer);
  taskPollTimer = setInterval(() => {
    if (!document.hidden) {
      pollTasks().catch(() => {});
    }
  }, TASKS_POLL_INTERVAL);
}

async function pollTasks() {
  if (taskPollInFlight) return;
  taskPollInFlight = true;
  try {
    const res = await fetch(tasksUrl());
    if (!res.ok) return;
    const tasks = await res.json();
    if (!Array.isArray(tasks)) return;
    processTaskUpdate(tasks);
  } finally {
    taskPollInFlight = false;
  }
}

function processTaskUpdate(tasks) {
  const prevStatus = new Map(lastTaskStatus);
  allTasks = tasks;
  for (const task of tasks) {
    const prev = prevStatus.get(task.id);
    if (prev && isActiveStatus(prev) && isFinishedStatus(task.status)) {
      markTaskFinished(task.id);
      handleTaskFinished(task);
    }
    if (isActiveStatus(task.status)) {
      lastTaskStatus.set(task.id, task.status);
    } else if (prev && isActiveStatus(prev)) {
      lastTaskStatus.delete(task.id);
    }
  }
  renderTasksUI();
}

function registerTask(task) {
  const existing = allTasks.findIndex((item) => item.id === task.id);
  if (existing >= 0) {
    allTasks[existing] = task;
  } else {
    allTasks.push(task);
  }
  if (isActiveStatus(task.status)) {
    lastTaskStatus.set(task.id, task.status);
  } else {
    lastTaskStatus.delete(task.id);
    if (!sessionFinished.has(task.id)) {
      markTaskFinished(task.id);
      handleTaskFinished(task);
    }
  }
  renderTasksUI();
}

async function cancelTask(id) {
  const res = await fetch(`${tasksUrl()}/${id}/cancel`, {
    method: "POST",
  });
  await assertResOK(res);
  const task = await res.json();
  const existing = allTasks.findIndex((item) => item.id === task.id);
  if (existing >= 0) {
    allTasks[existing] = task;
  } else {
    allTasks.push(task);
  }
  if (isFinishedStatus(task.status)) {
    lastTaskStatus.delete(task.id);
    markTaskFinished(task.id);
  }
  renderTasksUI();
  if (!taskEventSource) pollTasks().catch(() => {});
}

function handleTaskFinished(task) {
  // Info scans report inside their own modal, not the task panel/toasts.
  if (task.action === "info") return;
  const action = capitalize(task.action);
  let message = `${action} ${task.status}: ${task.source} → ${task.destination}`;
  if (task.status === "completed") {
    const skipped = task.skipped > 0 ? ` (${task.skipped} skipped)` : "";
    showToast(
      `${action} completed: ${task.source} → ${task.destination}${skipped}`,
      "success",
    );
  } else if (task.status === "failed") {
    showToast(
      `${action} failed: ${task.error || `${task.source} → ${task.destination}`}`,
      "danger",
    );
  } else {
    showToast(`${action} canceled: ${task.source}`, "secondary");
  }
  if (
    task.status === "completed" &&
    DATA.kind === "Index" &&
    isTaskInCurrentDir(task)
  ) {
    setTimeout(() => {
      location.reload();
    }, 600);
  }
}

function isTaskInCurrentDir(task) {
  const current = normalizeHref(DATA.href);
  const currentPrefix = current === "/" ? "/" : `${current}/`;
  const sourcePrefix = task.source === "/" ? "/" : `${task.source}/`;
  const destinationPrefix =
    task.destination === "/" ? "/" : `${task.destination}/`;
  return (
    dirOfPath(task.source) === current ||
    dirOfPath(task.destination) === current ||
    `${task.source}/`.startsWith(currentPrefix) ||
    `${task.destination}/`.startsWith(currentPrefix) ||
    `${current}/`.startsWith(sourcePrefix) ||
    `${current}/`.startsWith(destinationPrefix)
  );
}

function normalizeHref(href) {
  if (!href || href === "/") return "/";
  return href.replace(/\/+$/, "");
}

function dirOfPath(path) {
  const idx = path.lastIndexOf("/");
  if (idx <= 0) return "/";
  return path.slice(0, idx);
}

function isActiveStatus(status) {
  return status === "queued" || status === "running";
}

function isFinishedStatus(status) {
  return status === "completed" || status === "failed" || status === "canceled";
}

function taskPercent(task) {
  if (typeof task.percent === "number") {
    return Math.max(0, Math.min(100, task.percent));
  }
  if (task.bytes_total > 0) {
    return Math.max(
      0,
      Math.min(100, (task.bytes_done / task.bytes_total) * 100),
    );
  }
  if (task.files_total > 0) {
    return Math.max(
      0,
      Math.min(100, (task.files_done / task.files_total) * 100),
    );
  }
  if (task.status === "completed") return 100;
  return null;
}

function taskStatusLabel(status) {
  switch (status) {
    case "queued":
      return "Queued";
    case "running":
      return "Running";
    case "completed":
      return "Completed";
    case "failed":
      return "Failed";
    case "canceled":
      return "Canceled";
    default:
      return capitalize(status || "");
  }
}

function taskStatusBadgeClass(status) {
  switch (status) {
    case "completed":
      return "text-bg-success";
    case "failed":
      return "text-bg-danger";
    case "canceled":
      return "text-bg-secondary";
    case "running":
      return "text-bg-primary";
    default:
      return "text-bg-secondary";
  }
}

function taskActionBadgeClass(action) {
  return action === "copy" ? "text-bg-primary" : "text-bg-warning";
}

function taskMetaText(task) {
  const parts = [taskStatusLabel(task.status)];
  if (task.engine) parts.push(task.engine);
  if (task.files_total > 0)
    parts.push(`${task.files_done}/${task.files_total} files`);
  if (task.skipped > 0) parts.push(`${task.skipped} skipped`);
  if (task.bytes_total > 0) {
    const unit = formatFileSize(task.bytes_total)[1];
    const [done] = formatFileSize(
      Math.min(task.bytes_done, task.bytes_total),
      unit,
    );
    const [total] = formatFileSize(task.bytes_total, unit);
    parts.push(`${done}/${total} ${unit}`);
  }
  const pct = taskPercent(task);
  if (pct != null) parts.push(formatPercent(pct));
  return parts.join(" · ");
}

function statusIconHtml(status) {
  switch (status) {
    case "completed":
      return `<span class="text-success d-inline-flex">${ICONS.check}</span>`;
    case "failed":
      return `<span class="text-danger d-inline-flex">${ICONS.error}</span>`;
    case "canceled":
      return `<span class="text-secondary d-inline-flex">${ICONS.cancel}</span>`;
    case "running":
    case "queued":
    default:
      return `<span class="spinner-border spinner-border-sm text-primary" role="status" aria-hidden="true"></span>`;
  }
}

function renderTasksUI() {
  renderStatusBar();
  renderTaskList();
}

function renderStatusBar() {
  if (!$taskStatusBar) return;
  const visibleTasks = allTasks.filter((task) => task.action !== "info");
  const active = visibleTasks.filter((task) => isActiveStatus(task.status));
  const finished = visibleTasks.filter(
    (task) =>
      !isActiveStatus(task.status) &&
      sessionFinished.has(task.id) &&
      !ignoredTaskIds.has(task.id),
  );
  const hasVisible = active.length > 0 || finished.length > 0;
  $taskStatusBar.classList.toggle("hidden", !hasVisible);
  document.body.classList.toggle("has-status-bar", hasVisible);
  if (!hasVisible) {
    if ($taskStatusIcon) $taskStatusIcon.innerHTML = "";
    if ($taskStatusSummary) $taskStatusSummary.innerHTML = "";
    if ($taskClearBtn) $taskClearBtn.classList.add("hidden");
    return;
  }

  if (active.length > 0) {
    const primary = active[0];
    const overview = active.map(taskPercent).filter((v) => v != null);
    const overall =
      overview.length > 0
        ? overview.reduce((a, b) => a + b, 0) / overview.length
        : null;
    const more = active.length > 1 ? ` (+${active.length - 1} more)` : "";
    const title = `${capitalize(primary.action)} · ${primary.source} → ${primary.destination}${more}`;
    const subtitle = taskMetaText(primary);
    const progressClass =
      overall == null
        ? "progress-bar progress-bar-striped progress-bar-animated"
        : "progress-bar";
    const progressWidth = overall == null ? 100 : overall;
    if ($taskStatusIcon) {
      const iconHtml = statusIconHtml(primary.status);
      if ($taskStatusIcon.innerHTML.trim() !== iconHtml.trim()) {
        $taskStatusIcon.innerHTML = iconHtml;
      }
    }
    if ($taskStatusSummary) {
      $taskStatusSummary.innerHTML = `
        <div class="status-title" title="${escapeHtml(title)}">${escapeHtml(title)}</div>
        <div class="d-flex align-items-center gap-2">
          <div class="progress flex-grow-1" role="progressbar" aria-label="Task progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(progressWidth)}">
            <div class="${progressClass}" style="width: ${progressWidth}%"></div>
          </div>
          <span class="status-subtitle flex-shrink-0">${escapeHtml(subtitle)}</span>
        </div>`;
    }
    if ($taskClearBtn) $taskClearBtn.classList.add("hidden");
  } else {
    const latest = finished[finished.length - 1];
    const more = finished.length > 1 ? ` (+${finished.length - 1} more)` : "";
    const action = capitalize(latest.action);
    let title;
    if (latest.status === "completed") {
      title = `${action} completed · ${latest.source} → ${latest.destination}${more}`;
    } else if (latest.status === "failed") {
      title = `${action} failed · ${latest.error || latest.source}${more}`;
    } else {
      title = `${action} canceled · ${latest.source}${more}`;
    }
    const subtitle = taskMetaText(latest);
    if ($taskStatusIcon) {
      const iconHtml = statusIconHtml(latest.status);
      if ($taskStatusIcon.innerHTML.trim() !== iconHtml.trim()) {
        $taskStatusIcon.innerHTML = iconHtml;
      }
    }
    if ($taskStatusSummary) {
      $taskStatusSummary.innerHTML = `
        <div class="status-title" title="${escapeHtml(title)}">${escapeHtml(title)}</div>
        <div class="status-subtitle">${escapeHtml(subtitle)}</div>`;
    }
    if ($taskClearBtn) $taskClearBtn.classList.remove("hidden");
  }
}

function renderTaskList() {
  if (!$taskList) return;
  const sorted = allTasks
    .filter((task) => task.action !== "info")
    .sort((a, b) => {
    const aActive = isActiveStatus(a.status) ? 0 : 1;
    const bActive = isActiveStatus(b.status) ? 0 : 1;
    if (aActive !== bActive) return aActive - bActive;
    return b.id - a.id;
  });
  if (sorted.length === 0) {
    $taskList.innerHTML = `<div class="text-secondary small text-center py-4">No background tasks</div>`;
    return;
  }
  $taskList.innerHTML = sorted
    .slice(0, 100)
    .map((task) => {
      const pct = taskPercent(task);
      const width = pct == null ? 0 : pct;
      const active = isActiveStatus(task.status);
      const progressClass = active
        ? `progress-bar progress-bar-striped${task.status === "running" ? " progress-bar-animated" : ""}`
        : `progress-bar${task.status === "completed" ? " bg-success" : task.status === "failed" ? " bg-danger" : ""}`;
      const cancelBtn = active
        ? `<button type="button" class="btn btn-sm btn-outline-danger task-cancel-btn flex-shrink-0" data-task-id="${task.id}">Cancel</button>`
        : "";
      const errorHtml = task.error
        ? `<div class="task-error mt-1">${escapeHtml(task.error)}</div>`
        : "";
      const source = escapeHtml(task.source);
      const destination = escapeHtml(task.destination);
      const percentText = pct == null ? "—" : formatPercent(pct);
      return `
      <div class="task-card" data-task-id="${task.id}">
        <div class="task-card-head d-flex align-items-center gap-2">
          <span class="badge task-badge ${taskActionBadgeClass(task.action)} flex-shrink-0">${escapeHtml(task.action)}</span>
          <span class="badge task-badge ${taskStatusBadgeClass(task.status)} flex-shrink-0 ms-auto">${escapeHtml(taskStatusLabel(task.status))}</span>
          ${cancelBtn}
        </div>
        <div class="task-route">
          <div class="task-route-line" title="${source}">
            <span class="task-route-label">From</span>
            <span class="task-route-text">${source}</span>
          </div>
          <div class="task-route-line" title="${destination}">
            <span class="task-route-label">To</span>
            <span class="task-route-text">${destination}</span>
          </div>
        </div>
        <div class="task-progress-row">
          <div class="progress" role="progressbar" aria-label="Task progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(width)}" aria-valuetext="${percentText}">
            <div class="${progressClass}" style="width: ${width}%"></div>
          </div>
          <span class="task-percent">${percentText}</span>
        </div>
        <div class="task-meta mt-1">${escapeHtml(taskMetaText(task))}</div>
        ${errorHtml}
      </div>`;
    })
    .join("");
}

/* Trash UI */

function trashUrl() {
  return `${DATA.uri_prefix}__duck-fs__/trash`;
}

function setupTrashUI() {
  const $trashBtn = document.getElementById("trashBtn");
  const $trashOffcanvas = document.getElementById("trashOffcanvas");
  if (!DATA.allow_trash || !$trashBtn || !$trashOffcanvas) return;
  $trashBtn.classList.remove("hidden");
  $trashOffcanvas.addEventListener("shown.bs.offcanvas", () => {
    loadTrash().catch(() => {});
  });
  $trashList?.addEventListener("click", async (event) => {
    const restoreBtn = event.target.closest(".trash-restore-btn");
    if (restoreBtn) {
      restoreBtn.disabled = true;
      try {
        await restoreTrashEntry(restoreBtn.dataset.trashId);
      } finally {
        loadTrash().catch(() => {});
      }
      return;
    }
    const purgeBtn = event.target.closest(".trash-purge-btn");
    if (purgeBtn) {
      purgeBtn.disabled = true;
      try {
        await purgeTrashEntry(purgeBtn.dataset.trashId);
      } finally {
        loadTrash().catch(() => {});
      }
    }
  });
  $trashEmptyBtn?.addEventListener("click", async () => {
    if (trashEntries.length === 0) return;
    const items =
      trashEntries.length === 1 ? "1 trashed item" : `${trashEntries.length} trashed items`;
    if (!confirm(`Permanently delete ${items}?`)) return;
    $trashEmptyBtn.disabled = true;
    try {
      await emptyTrash();
    } finally {
      loadTrash().catch(() => {});
    }
  });
}

async function loadTrash() {
  if (!DATA.allow_trash) return;
  const res = await fetch(trashUrl());
  if (!res.ok) {
    renderTrashError(
      res.status === 401 ? "Login required to see the trash" : "Failed to load the trash",
    );
    return;
  }
  const entries = await res.json();
  trashEntries = Array.isArray(entries) ? entries : [];
  renderTrashUI();
}

function renderTrashError(message) {
  trashEntries = [];
  if ($trashEmptyBtn) $trashEmptyBtn.classList.add("hidden");
  if ($trashList) {
    $trashList.innerHTML = `<div class="text-secondary small text-center py-4">${escapeHtml(message)}</div>`;
  }
}

function trashKindLabel(kind) {
  switch (kind) {
    case "dir":
      return "Folder";
    case "symlink":
      return "Symlink";
    default:
      return "File";
  }
}

function renderTrashUI() {
  if (!$trashList) return;
  if ($trashEmptyBtn) {
    $trashEmptyBtn.classList.toggle("hidden", trashEntries.length === 0);
  }
  if (trashEntries.length === 0) {
    $trashList.innerHTML = `<div class="text-secondary small text-center py-4">Trash is empty</div>`;
    return;
  }
  $trashList.innerHTML = trashEntries
    .map((entry) => {
      const id = escapeHtml(entry.id);
      const path = escapeHtml(entry.path);
      const restoreBtn = entry.can_restore
        ? `<button type="button" class="btn btn-sm btn-outline-primary trash-restore-btn flex-shrink-0" data-trash-id="${id}">Restore</button>`
        : `<button type="button" class="btn btn-sm btn-outline-secondary flex-shrink-0" disabled title="No write access to the original path">Restore</button>`;
      const owner = entry.user
        ? `<div class="task-route-line"><span class="task-route-label">Owner</span> <span class="task-route-text">${escapeHtml(entry.user)}</span></div>`
        : "";
      return `
      <div class="task-card" data-trash-id="${id}">
        <div class="task-card-head d-flex align-items-center gap-2">
          <span class="badge task-badge text-bg-warning flex-shrink-0">${escapeHtml(trashKindLabel(entry.kind))}</span>
          <span class="badge task-badge text-bg-secondary flex-shrink-0 ms-auto">${escapeHtml(formatMtime(entry.deleted_at))}</span>
        </div>
        <div class="task-route">
          <div class="task-route-line" title="${path}">
            <span class="task-route-label">Path</span>
            <span class="task-route-text">${path}</span>
          </div>
          ${owner}
        </div>
        <div class="d-flex justify-content-end gap-1 mt-2">
          ${restoreBtn}
          <button type="button" class="btn btn-sm btn-outline-danger trash-purge-btn flex-shrink-0" data-trash-id="${id}">Delete</button>
        </div>
      </div>`;
    })
    .join("");
}

async function restoreTrashEntry(id) {
  try {
    const res = await fetch(`${trashUrl()}/${encodeURIComponent(id)}/restore`, {
      method: "POST",
    });
    await assertResOK(res);
    const entry = await res.json();
    showToast(`Restored \`${entry.path}\``, "success");
    if (DATA.kind === "Index" && dirOfPath(entry.path) === normalizeHref(DATA.href)) {
      setTimeout(() => location.reload(), 600);
    }
  } catch (err) {
    showToast(`Failed to restore: ${err.message}`, "danger");
  }
}

async function purgeTrashEntry(id) {
  try {
    const res = await fetch(`${trashUrl()}/${encodeURIComponent(id)}`, {
      method: "DELETE",
    });
    await assertResOK(res);
    showToast("Trashed item permanently deleted", "secondary");
  } catch (err) {
    showToast(`Failed to delete: ${err.message}`, "danger");
  }
}

async function emptyTrash() {
  try {
    const res = await fetch(trashUrl(), { method: "DELETE" });
    await assertResOK(res);
    const result = await res.json();
    showToast(
      `Emptied trash (${result.deleted} item${result.deleted === 1 ? "" : "s"})`,
      "secondary",
    );
  } catch (err) {
    showToast(`Failed to empty trash: ${err.message}`, "danger");
  }
}

function setupBucketUI() {
  const $btn = document.getElementById("bucketBtn");
  const $badge = document.getElementById("bucketBadge");
  const $modal = document.getElementById("bucketModal");
  if (!$btn || !$badge || !$modal) return;
  $btn.classList.remove("hidden");
  updateBucketBadge();
  $btn.addEventListener("click", () => {
    renderBucketList();
    updateBucketViewButtons();
    window.bootstrap?.Modal?.getOrCreateInstance($modal).show();
  });
  document.querySelectorAll(".bucket-view-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      bucketViewMode = btn.dataset.view === "grid" ? "grid" : "list";
      try {
        localStorage.setItem("duck-fs-bucket-view", bucketViewMode);
      } catch {}
      updateBucketViewButtons();
      renderBucketList();
    });
  });
  updateBucketViewButtons();
  document.getElementById("bucketFilter")?.addEventListener("input", (event) => {
    bucketFilterText = String(event.target.value || "");
    renderBucketList();
  });
  document.getElementById("bucketClearBtn")?.addEventListener("click", () => {
    bucketItems = [];
    bucketSave();
    updateBucketBadge();
    renderBucketList();
  });
  document.getElementById("bucketDeleteBtn")?.addEventListener("click", async () => {
    await bucketDelete();
  });
  document.getElementById("bucketCutBtn")?.addEventListener("click", () => {
    bucketCut();
  });
  document.getElementById("bucketCopyBtn")?.addEventListener("click", () => {
    bucketCopy();
  });
  document.getElementById("bucketRenameBtn")?.addEventListener("click", async () => {
    await bucketRenameAll();
  });
  renderBucketList();
}

function bucketSave() {
  try {
    localStorage.setItem("duck-fs-bucket", JSON.stringify(bucketItems));
  } catch {}
}

function updateBucketBadge() {
  const $badge = document.getElementById("bucketBadge");
  const $btn = document.getElementById("bucketBtn");
  if (!$badge || !$btn) return;
  const count = bucketItems.length;
  $badge.textContent = String(count);
  $badge.classList.toggle("hidden", count === 0);
  $btn.classList.toggle("btn-outline-primary", count === 0);
}

function addToBucket(entries) {
  let added = 0;
  for (const entry of entries || []) {
    const path =
      typeof entry === "string" ? entry : entry && entry.path;
    const dir = typeof entry === "string" ? false : !!(entry && entry.dir);
    if (!path || bucketItems.some((item) => item.path === path)) continue;
    bucketItems.push({ path, dir });
    added++;
  }
  if (added > 0) {
    bucketSave();
    updateBucketBadge();
    showToast(
      `Added ${added} item${added === 1 ? "" : "s"} to bucket`,
      "primary",
    );
  }
}

function removeFromBucket(path) {
  bucketItems = bucketItems.filter((item) => item.path !== path);
  bucketSave();
  updateBucketBadge();
  renderBucketList();
}

function updateBucketViewButtons() {
  document.querySelectorAll(".bucket-view-btn").forEach((btn) => {
    const active = btn.dataset.view === bucketViewMode;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-pressed", active ? "true" : "false");
  });
}

function renderBucketList() {
  const $list = document.getElementById("bucketList");
  const $empty = document.getElementById("bucketEmpty");
  if (!$list) return;
  const filter = bucketFilterText.trim().toLowerCase();
  const visible = bucketItems
    .map((item, idx) => ({ item, idx }))
    .filter(({ item }) => !filter || item.path.toLowerCase().includes(filter));
  if (bucketItems.length === 0) {
    $list.innerHTML = "";
    $list.className = "list-group";
    if ($empty) {
      $empty.textContent = "Bucket is empty.";
      $empty.classList.remove("hidden");
    }
    return;
  }
  if ($empty) $empty.classList.add("hidden");
  if (visible.length === 0) {
    $list.innerHTML = "";
    $list.className = "list-group";
    if ($empty) {
      $empty.textContent = "No matching items.";
      $empty.classList.remove("hidden");
    }
    return;
  }
  const removeBtn = (idx) =>
    `<button type="button" class="btn btn-sm btn-outline-danger bucket-remove-btn" data-index="${idx}" aria-label="Remove">×</button>`;
  if (bucketViewMode === "grid") {
    $list.className = "row g-2 list-unstyled mb-0";
    $list.innerHTML = visible
      .map(({ item, idx }) => {
        const path = item.path;
        const kind = previewKind({ path_type: item.dir ? "Dir" : "File", name: path });
        const thumb =
          kind === "image"
            ? `<img class="bucket-thumb rounded" src="${escapeHtml(pathUrl(path))}" alt="" loading="lazy" decoding="async">`
            : `<span class="bucket-icon">${getPathSvg(item.dir ? "Dir" : "File")}</span>`;
        return `
      <div class="col-6 col-md-4 col-lg-3">
        <div class="card h-100 bucket-card">
          <div class="card-body p-2 d-flex flex-column gap-2">
            <a class="bucket-preview" href="${escapeHtml(pathUrl(path))}" target="_blank" rel="noopener">
              ${thumb}
            </a>
            <div class="small text-truncate" title="${escapeHtml(path)}">${escapeHtml(path)}</div>
            ${removeBtn(idx)}
          </div>
        </div>
      </div>`;
      })
      .join("");
  } else {
    $list.className = "list-group";
    $list.innerHTML = visible
      .map(({ item, idx }) => {
        const path = item.path;
        const kind = previewKind({ path_type: item.dir ? "Dir" : "File", name: path });
        const thumb =
          kind === "image"
            ? `<img class="bucket-thumb-sm rounded" src="${escapeHtml(pathUrl(path))}" alt="" loading="lazy" decoding="async">`
            : getPathSvg(item.dir ? "Dir" : "File");
        return `
      <li class="list-group-item d-flex align-items-center gap-2">
        ${thumb}
        <span class="text-truncate flex-grow-1" title="${escapeHtml(path)}">${escapeHtml(path)}</span>
        ${removeBtn(idx)}
      </li>`;
      })
      .join("");
  }
  $list.querySelectorAll(".bucket-remove-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const index = Number(btn.dataset.index);
      if (Number.isInteger(index) && bucketItems[index]) {
        removeFromBucket(bucketItems[index].path);
      }
    });
  });
}

async function bucketDelete() {
  if (bucketItems.length === 0) return;
  if (!confirm(`Delete ${bucketItems.length} bucket item(s)?`)) return;
  try {
    await checkAuth();
  } catch (err) {
    alert(err.message);
    return;
  }
  const failures = [];
  const removed = [];
  for (const item of [...bucketItems]) {
    const path = item.path;
    try {
      const res = await fetch(pathUrl(path), { method: "DELETE" });
      await assertResOK(res);
      removed.push(path);
    } catch (err) {
      failures.push(`${path}: ${err.message}`);
    }
  }
  bucketItems = bucketItems.filter((item) => !removed.includes(item.path));
  bucketSave();
  updateBucketBadge();
  renderBucketList();
  if (failures.length > 0) alert(failures.join("\\n"));
  if (removed.length > 0) {
    showToast(
      `Deleted ${removed.length} item${removed.length === 1 ? "" : "s"}`,
      "success",
    );
  }
}

function pathUrl(path) {
  let base = location.origin;
  const prefix = (DATA && DATA.uri_prefix) || "";
  if (prefix && prefix !== "/") base += prefix;
  if (!base.endsWith("/")) base += "/";
  return base + path.split("/").map(encodeURIComponent).join("/");
}

async function bucketMoveToNewFolder() {
  if (bucketItems.length === 0) return;
  const name = prompt("New folder name");
  if (!name) return;
  const folderUrl = newUrl(name);
  try {
    await checkAuth();
    const res = await fetch(folderUrl, { method: "MKCOL" });
    await assertResOK(res);
  } catch (err) {
    alert(createFolderErrorText(name, err));
    return;
  }
  const jobs = bucketItems.map((item) => ({
    source: item.path,
    destination: `${joinRootPath(DATA.href, name)}/${rootPathBaseName(item.path)}`,
  }));
  for (const job of jobs) {
    job.destination = job.destination.replace(/\/\//g, "/");
  }
  await runTransferJobs("move", jobs);
  bucketItems = [];
  bucketSave();
  updateBucketBadge();
  renderBucketList();
}

async function bucketCopyToNewFolder() {
  if (bucketItems.length === 0) return;
  const name = prompt("New folder name");
  if (!name) return;
  const folderUrl = newUrl(name);
  try {
    await checkAuth();
    const res = await fetch(folderUrl, { method: "MKCOL" });
    await assertResOK(res);
  } catch (err) {
    alert(createFolderErrorText(name, err));
    return;
  }
  const jobs = bucketItems.map((item) => ({
    source: item.path,
    destination: `${joinRootPath(DATA.href, name)}/${rootPathBaseName(item.path)}`,
  }));
  for (const job of jobs) {
    job.destination = job.destination.replace(/\/\//g, "/");
  }
  await runTransferJobs("copy", jobs);
  bucketItems = [];
  bucketSave();
  updateBucketBadge();
  renderBucketList();
}

function bucketCut() {
  const sources = bucketItems.map((item) => item.path);
  setClipboard("move", sources);
  bucketItems = [];
  bucketSave();
  updateBucketBadge();
  renderBucketList();
  showToast(
    `Cut ${sources.length} item${sources.length === 1 ? "" : "s"}. Navigate to a destination and click Paste.`,
    "primary",
  );
  window.bootstrap?.Modal?.getInstance(document.getElementById("bucketModal"))?.hide();
}

function bucketCopy() {
  const sources = bucketItems.map((item) => item.path);
  setClipboard("copy", sources);
  bucketItems = [];
  bucketSave();
  updateBucketBadge();
  renderBucketList();
  showToast(
    `Copied ${sources.length} item${sources.length === 1 ? "" : "s"}. Navigate to a destination and click Paste.`,
    "primary",
  );
  window.bootstrap?.Modal?.getInstance(document.getElementById("bucketModal"))?.hide();
}

async function bucketRenameAll() {
  if (bucketItems.length === 0) return;
  const find = prompt("Find text in names (leave blank to add a prefix)");
  if (find === null) return;
  const replace = prompt("Replace with") || "";
  const jobs = [];
  for (const item of bucketItems) {
    const path = item.path;
    const dir = path.substring(0, path.lastIndexOf("/") + 1);
    const base = rootPathBaseName(path);
    let newBase = base;
    if (find === "") {
      newBase = replace + base;
    } else {
      newBase = base.split(find).join(replace);
    }
    if (!newBase || newBase === base) continue;
    jobs.push({ source: path, destination: `${dir}${newBase}` });
  }
  if (jobs.length === 0) {
    alert("No items would be renamed");
    return;
  }
  await runTransferJobs("move", jobs);
  bucketItems = [];
  bucketSave();
  updateBucketBadge();
  renderBucketList();
}

function handleBucketAddShortcut(event) {
  if (!DATA || DATA.kind !== "Index") return;
  if (selectionMode && selectedIndexes.size > 0) {
    const sources = selectedRootPaths();
    if (sources.length === 0) return;
    event.preventDefault();
    addToBucket(sources);
    return;
  }
  let index = focusedPathIndex();
  if (index == null) {
    const first = visiblePathContainers()[0];
    if (first) {
      first.focus({ preventScroll: true });
      index = focusedPathIndex();
    }
  }
  if (index == null) return;
  const file = DATA.paths && DATA.paths[index];
  if (!file) return;
  event.preventDefault();
  addToBucket([joinRootPath(DATA.href, file.name)]);
}

function showToast(message, variant = "primary") {
  if (!$toastContainer || !window.bootstrap?.Toast) return;
  const el = document.createElement("div");
  el.className = `toast align-items-center text-bg-${variant} border-0`;
  el.setAttribute("role", "alert");
  el.setAttribute("aria-live", "assertive");
  el.setAttribute("aria-atomic", "true");
  el.innerHTML = `
    <div class="d-flex">
      <div class="toast-body">${escapeHtml(message)}</div>
      <button type="button" class="btn-close ${variant === "light" || variant === "warning" ? "" : "btn-close-white"} me-2 m-auto" data-bs-dismiss="toast" aria-label="Close"></button>
    </div>`;
  $toastContainer.appendChild(el);
  el.addEventListener("hidden.bs.toast", () => el.remove());
  const toast = new bootstrap.Toast(el, { delay: 2000 });
  toast.show();
}

function capitalize(value) {
  if (!value) return "";
  return value.charAt(0).toUpperCase() + value.slice(1);
}

function escapeHtml(value) {
  return String(value).replace(
    /[&<>"']/g,
    (char) =>
      ({
        "&": "&amp;",
        "<": "&lt;",
        ">": "&gt;",
        '"': "&quot;",
        "'": "&#39;",
      })[char],
  );
}

function newUrl(name) {
  let url = baseUrl();
  if (!url.endsWith("/")) url += "/";
  url += name.split("/").map(encodeURIComponent).join("/");
  return url;
}

function baseUrl() {
  return location.href.split(/[?#]/)[0];
}

function baseName(url) {
  return decodeURIComponent(
    url
      .split("/")
      .filter((v) => v.length > 0)
      .slice(-1)[0],
  );
}

function extName(filename) {
  const dotIndex = filename.lastIndexOf(".");

  if (dotIndex === -1 || dotIndex === 0 || dotIndex === filename.length - 1) {
    return "";
  }

  return filename.substring(dotIndex);
}

function getPathSvg(path_type) {
  switch (path_type) {
    case "Dir":
      return ICONS.dir;
    case "SymlinkFile":
      return ICONS.symlinkFile;
    case "SymlinkDir":
      return ICONS.symlinkDir;
    default:
      return ICONS.file;
  }
}

function formatMtime(mtime) {
  if (!mtime) return "";
  const date = new Date(mtime);
  const year = date.getFullYear();
  const month = padZero(date.getMonth() + 1, 2);
  const day = padZero(date.getDate(), 2);
  const hours = padZero(date.getHours(), 2);
  const minutes = padZero(date.getMinutes(), 2);
  return `${year}-${month}-${day} ${hours}:${minutes}`;
}

function padZero(value, size) {
  return ("0".repeat(size) + value).slice(-1 * size);
}

function formatDirSize(size) {
  const unit = size === 1 ? "item" : "items";
  const num =
    size >= MAX_SUBPATHS_COUNT ? `>${MAX_SUBPATHS_COUNT - 1}` : `${size}`;
  return ` ${num} ${unit}`;
}

function formatFileSize(size, unit) {
  const sizes = ["B", "KB", "MB", "GB", "TB"];
  const i = Math.max(
    0,
    unit
      ? sizes.indexOf(unit)
      : size > 0
        ? parseInt(Math.floor(Math.log(size) / Math.log(1024)))
        : 0,
  );
  const raw = size > 0 ? size / Math.pow(1024, i) : 0;
  if (i === 0) return [Math.round(raw), "B"];
  return [raw.toFixed(1), sizes[i]];
}

function formatDuration(seconds) {
  if (!isFinite(seconds) || seconds <= 0) return "--:--";
  seconds = Math.ceil(seconds);
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds - h * 3600) / 60);
  const s = seconds - h * 3600 - m * 60;
  if (h > 0) return `${padZero(h, 2)}:${padZero(m, 2)}:${padZero(s, 2)}`;
  return `${padZero(m, 2)}:${padZero(s, 2)}`;
}

function formatUploadSize(uploaded, total) {
  const unit = formatFileSize(total)[1];
  const [uploadedValue] = formatFileSize(uploaded, unit);
  const [totalValue] = formatFileSize(total, unit);
  return `${uploadedValue}/${totalValue} ${unit}`;
}

function formatPercent(percent) {
  return Math.round(percent) + "%";
}

function encodedStr(rawStr) {
  return rawStr.replace(/[\u00A0-\u9999<>\&]/g, function (i) {
    return "&#" + i.charCodeAt(0) + ";";
  });
}

async function assertResOK(res) {
  if (!(res.status >= 200 && res.status < 300)) {
    const err = new Error((await res.text()) || `Invalid status ${res.status}`);
    err.code = res.headers.get("x-duck-fs-error-code");
    throw err;
  }
}

function getEncoding(contentType) {
  const charset = contentType?.split(";")[1];
  if (/charset/i.test(charset)) {
    let encoding = charset.split("=")[1];
    if (encoding) {
      return encoding.toLowerCase();
    }
  }
  return "utf-8";
}

// Parsing base64 strings with Unicode characters
function decodeBase64(base64String) {
  const binString = atob(base64String);
  const len = binString.length;
  const bytes = new Uint8Array(len);
  const arr = new Uint32Array(bytes.buffer, 0, Math.floor(len / 4));
  let i = 0;
  for (; i < arr.length; i++) {
    arr[i] =
      binString.charCodeAt(i * 4) |
      (binString.charCodeAt(i * 4 + 1) << 8) |
      (binString.charCodeAt(i * 4 + 2) << 16) |
      (binString.charCodeAt(i * 4 + 3) << 24);
  }
  for (i = i * 4; i < len; i++) {
    bytes[i] = binString.charCodeAt(i);
  }
  return new TextDecoder().decode(bytes);
}
