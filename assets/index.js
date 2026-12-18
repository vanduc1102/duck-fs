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
 * @property {string} sort
 * @property {string} order
 */
const PARAMS = Object.fromEntries(new URLSearchParams(window.location.search).entries());

const IFRAME_FORMATS = [
  ".pdf",
  ".jpg", ".jpeg", ".png", ".gif", ".bmp", ".svg",
  ".mp4", ".mov", ".avi", ".wmv", ".flv", ".webm",
  ".mp3", ".ogg", ".wav", ".m4a",
];

const MAX_SUBPATHS_COUNT = 1000;
const VIEW_STORAGE_KEY = "duck-fs-view-mode";
const SESSION_FINISHED_KEY = "duck-fs-session-finished";
const TASKS_POLL_INTERVAL = 1000;

const ICONS = {
  dir: `<svg height="16" viewBox="0 0 14 16" width="14"><path fill-rule="evenodd" d="M13 4H7V3c0-.66-.31-1-1-1H1c-.55 0-1 .45-1 1v10c0 .55.45 1 1 1h12c.55 0 1-.45 1-1V5c0-.55-.45-1-1-1zM6 4H1V3h5v1z"></path></svg>`,
  symlinkFile: `<svg height="16" viewBox="0 0 12 16" width="12"><path fill-rule="evenodd" d="M8.5 1H1c-.55 0-1 .45-1 1v12c0 .55.45 1 1 1h10c.55 0 1-.45 1-1V4.5L8.5 1zM11 14H1V2h7l3 3v9zM6 4.5l4 3-4 3v-2c-.98-.02-1.84.22-2.55.7-.71.48-1.19 1.25-1.45 2.3.02-1.64.39-2.88 1.13-3.73.73-.84 1.69-1.27 2.88-1.27v-2H6z"></path></svg>`,
  symlinkDir: `<svg height="16" viewBox="0 0 14 16" width="14"><path fill-rule="evenodd" d="M13 4H7V3c0-.66-.31-1-1-1H1c-.55 0-1 .45-1 1v10c0 .55.45 1 1 1h12c.55 0 1-.45 1-1V5c0-.55-.45-1-1-1zM1 3h5v1H1V3zm6 9v-2c-.98-.02-1.84.22-2.55.7-.71.48-1.19 1.25-1.45 2.3.02-1.64.39-2.88 1.13-3.73C4.86 8.43 5.82 8 7.01 8V6l4 3-4 3H7z"></path></svg>`,
  file: `<svg height="16" viewBox="0 0 12 16" width="12"><path fill-rule="evenodd" d="M6 5H2V4h4v1zM2 8h7V7H2v1zm0 2h7V9H2v1zm0 2h7v-1H2v1zm10-7.5V14c0 .55-.45 1-1 1H1c-.55 0-1-.45-1-1V2c0-.55.45-1 1-1h7.5L12 4.5zM11 5L8 2H1v12h10V5z"></path></svg>`,
  download: `<svg width="16" height="16" viewBox="0 0 16 16"><path d="M.5 9.9a.5.5 0 0 1 .5.5v2.5a.5.5 0 0 0 1 1h12a.5.5 0 0 0 1-1v-2.5a.5.5 0 0 1 1 0v2.5a2 2 0 0 1-2 2H2a2 2 0 0 1-2-2v-2.5a.5.5 0 0 1 .5-.5z"/><path d="M7.646 11.854a.5.5 0 0 0 .708 0l3-3a.5.5 0 0 0-.708-.708L8.5 10.293V1.5a.5.5 0 0 0-1 0v8.793L5.354 8.146a.5.5 0 1 0-.708.708l3 3z"/></svg>`,
  move: `<svg width="16" height="16" viewBox="0 0 16 16"><path fill-rule="evenodd" d="M1.5 1.5A.5.5 0 0 0 1 2v4.8a2.5 2.5 0 0 0 2.5 2.5h9.793l-3.347 3.346a.5.5 0 0 0 .708.708l4.2-4.2a.5.5 0 0 0 0-.708l-4-4a.5.5 0 0 0-.708.708L13.293 8.3H3.5A1.5 1.5 0 0 1 2 6.8V2a.5.5 0 0 0-.5-.5z"/></svg>`,
  copy: `<svg width="16" height="16" viewBox="0 0 16 16"><path d="M4 1.5H3a2 2 0 0 0-2 2V14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V3.5a2 2 0 0 0-2-2h-1v1h1a1 1 0 0 1 1 1V14a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1h1v-1z"/><path d="M9.5 1a.5.5 0 0 1 .5.5v1a.5.5 0 0 1-.5.5h-3a.5.5 0 0 1-.5-.5v-1a.5.5 0 0 1 .5-.5h3zm-3-1A1.5 1.5 0 0 0 5 1.5v1A1.5 1.5 0 0 0 6.5 4h3A1.5 1.5 0 0 0 11 2.5v-1A1.5 1.5 0 0 0 9.5 0h-3z"/></svg>`,
  edit: `<svg width="16" height="16" viewBox="0 0 16 16"><path d="M12.146.146a.5.5 0 0 1 .708 0l3 3a.5.5 0 0 1 0 .708l-10 10a.5.5 0 0 1-.168.11l-5 2a.5.5 0 0 1-.65-.65l2-5a.5.5 0 0 1 .11-.168l10-10zM11.207 2.5 13.5 4.793 14.793 3.5 12.5 1.207 11.207 2.5zm1.586 3L10.5 3.207 4 9.707V10h.5a.5.5 0 0 1 .5.5v.5h.5a.5.5 0 0 1 .5.5v.5h.293l6.5-6.5zm-9.761 5.175-.106.106-1.528 3.821 3.821-1.528.106-.106A.5.5 0 0 1 5 12.5V12h-.5a.5.5 0 0 1-.5-.5V11h-.5a.5.5 0 0 1-.468-.325z"/></svg>`,
  delete: `<svg width="16" height="16" viewBox="0 0 16 16"><path d="M6.854 7.146a.5.5 0 1 0-.708.708L7.293 9l-1.147 1.146a.5.5 0 0 0 .708.708L8 9.707l1.146 1.147a.5.5 0 0 0 .708-.708L8.707 9l1.147-1.146a.5.5 0 0 0-.708-.708L8 8.293 6.854 7.146z"/><path d="M14 14V4.5L9.5 0H4a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2zM9.5 3A1.5 1.5 0 0 0 11 4.5h2V14a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1h5.5v2z"/></svg>`,
  view: `<svg width="16" height="16" viewBox="0 0 16 16"><path d="M4 0a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2V2a2 2 0 0 0-2-2zm0 1h8a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V2a1 1 0 0 1 1-1"/></svg>`,
  check: `<svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor"><path d="M16 8A8 8 0 1 1 0 8a8 8 0 0 1 16 0zm-3.97-3.03a.75.75 0 0 0-1.08.022L7.477 9.417 5.384 7.323a.75.75 0 0 0-1.06 1.061L6.97 11.03a.75.75 0 0 0 1.079-.02l3.992-4.99a.75.75 0 0 0-.01-1.05z"/></svg>`,
  error: `<svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor"><path d="M8 15A7 7 0 1 0 8 1a7 7 0 0 0 0 14zm-2.354-4.646a.5.5 0 0 1 0-.708L7.293 8 5.646 6.354a.5.5 0 1 1 .708-.708L8 7.293l1.646-1.647a.5.5 0 1 1 .708.708L8.707 8l1.647 1.646a.5.5 0 0 1-.708.708L8 8.707l-1.646 1.647a.5.5 0 0 1-.708 0z"/></svg>`,
  cancel: `<svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor"><path d="M8 15A7 7 0 1 0 8 1a7 7 0 0 0 0 14zm0 1A8 8 0 1 0 8 0a8 8 0 0 0 0 16z"/><path d="M4.646 4.646a.5.5 0 0 1 .708 0l6 6a.5.5 0 0 1-.708.708l-6-6a.5.5 0 0 1 0-.708z"/></svg>`,
}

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
let $toastContainer;

let viewMode = "list";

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

// manage unload event to prevent leaving with uploads in progress
const beforeUnloadHandler = (event) => {
  if (Uploader.queues.length > 0 || Uploader.runnings > 0) {
    event.preventDefault();
    event.returnValue = '';
    return ''; // for some browsers
  }
};

async function initialize() {
  const $indexData = document.getElementById('index-data');
  if (!$indexData) {
    alert("No data");
    return;
  }

  DATA = JSON.parse(decodeBase64($indexData.innerHTML));
  DIR_EMPTY_NOTE = PARAMS.q ? 'No results' : DATA.dir_exists ? 'Empty folder' : 'Folder will be created when a file is uploaded';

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
  $emptyFolder = document.querySelector(".empty-folder");
  $editor = document.querySelector(".editor");
  $loginBtn = document.querySelector(".login-btn");
  $logoutBtn = document.querySelector(".logout-btn");
  $userName = document.querySelector(".user-name");
  $taskStatusBar = document.querySelector(".status-bar");
  $taskStatusIcon = document.getElementById("taskStatusIcon");
  $taskStatusSummary = document.getElementById("taskStatusSummary");
  $taskList = document.getElementById("taskList");
  $taskClearBtn = document.getElementById("taskClearBtn");
  $toastContainer = document.getElementById("toastContainer");

  viewMode = loadViewMode();
  sessionFinished = loadSessionFinished();
  setupTaskUI();
  setupThemeWatcher();

  window.addEventListener('beforeunload', beforeUnloadHandler);

  addBreadcrumb(DATA.href, DATA.uri_prefix);

  if (DATA.kind === "Index") {
    document.title = `Index of ${DATA.href} - Duck-fs`;
    document.querySelector(".index-page").classList.remove("hidden");

    await setupIndexPage();
  } else if (DATA.kind === "Edit") {
    document.title = `Edit ${DATA.href} - Duck-fs`;
    document.querySelector(".editor-page").classList.remove("hidden");

    await setupEditorPage();
  } else if (DATA.kind === "View") {
    document.title = `View ${DATA.href} - Duck-fs`;
    document.querySelector(".editor-page").classList.remove("hidden");

    await setupEditorPage();
  }

  startTaskPolling();
}

function setupThemeWatcher() {
  if (!window.matchMedia) return;
  const media = window.matchMedia("(prefers-color-scheme: dark)");
  const apply = () => {
    document.documentElement.setAttribute("data-bs-theme", media.matches ? "dark" : "light");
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
  } catch { }
  return "list";
}

function saveViewMode(mode) {
  try {
    localStorage.setItem(VIEW_STORAGE_KEY, mode);
  } catch { }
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
    sessionStorage.setItem(SESSION_FINISHED_KEY, JSON.stringify([...sessionFinished]));
  } catch { }
}

function markTaskFinished(id) {
  sessionFinished.add(id);
  saveSessionFinished();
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
    $uploadersBody.insertAdjacentHTML("beforeend", `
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
  </tr>`);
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
    this.$status.addEventListener("click", e => {
      const nodeId = e.target.id;
      const matches = /^retry(\d+)$/.exec(nodeId);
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
    this.$status.textContent = "↑";

    const ajax = new XMLHttpRequest();
    ajax.upload.addEventListener("progress", e => this.progress(e), false);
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
    })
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
    this.$status.textContent = "↑";
    this.$percent.textContent = formatPercent((uploadedSize / this.file.size) * 100);
    this.$size.textContent = formatUploadSize(uploadedSize, this.file.size);
    this.$speed.textContent = `${speedValue} ${speedUnit}/s`;
    this.$eta.textContent = formatDuration(this.currentSpeed > 0 ? (event.total - event.loaded) / this.currentSpeed : Infinity);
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
    this.currentSpeed = duration > 0 ? delta / duration * 1000 : 0;
  }

  complete() {
    this.$status.textContent = "✓";
    this.$percent.textContent = formatPercent(100);
    this.$size.textContent = formatUploadSize(this.file.size, this.file.size);
    this.$speed.textContent = "";
    this.$eta.textContent = "";
    failUploaders.delete(this.idx);
    Uploader.runnings--;
    Uploader.runQueue();
  }

  fail(reason = "") {
    this.$status.innerHTML = `<span title="${escapeHtml(reason)}">✗</span><span class="retry-btn" id="retry${this.idx}" title="Retry">↻</span>`;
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
}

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
      $breadcrumb.insertAdjacentHTML("beforeend", `<a href="${path}" title="Root"><svg width="16" height="16" viewBox="0 0 16 16"><path d="M6.5 14.5v-3.505c0-.245.25-.495.5-.495h2c.25 0 .5.25.5.5v3.5a.5.5 0 0 0 .5.5h4a.5.5 0 0 0 .5-.5v-7a.5.5 0 0 0-.146-.354L13 5.793V2.5a.5.5 0 0 0-.5-.5h-1a.5.5 0 0 0-.5.5v1.293L8.354 1.146a.5.5 0 0 0-.708 0l-6 6A.5.5 0 0 0 1.5 7.5v7a.5.5 0 0 0 .5.5h4a.5.5 0 0 0 .5-.5z"/></svg></a>`);
    } else if (i === len - 1) {
      $breadcrumb.insertAdjacentHTML("beforeend", `<b>${encodedName}</b>`);
    } else {
      $breadcrumb.insertAdjacentHTML("beforeend", `<a href="${path}">${encodedName}</a>`);
    }
    if (i !== len - 1) {
      $breadcrumb.insertAdjacentHTML("beforeend", `<span class="separator">/</span>`);
    }
  }
}

async function setupIndexPage() {
  if (DATA.allow_archive) {
    const $download = document.querySelector(".download");
    $download.href = baseUrl() + "?zip";
    $download.title = "Download folder as a .zip file";
    $download.classList.add("dlwt");
    $download.classList.remove("hidden");
  }

  if (DATA.allow_upload) {
    setupDropzone();
    setupUploadFile();
    setupNewFolder();
    setupNewFile();
  }

  if (DATA.auth) {
    await setupAuth();
  }

  if (DATA.allow_search) {
    setupSearch();
  }

  setupViewToggle();
  renderPathsTableHead();
  renderPathsTableBody();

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
      props: `colspan="2"`,
      text: "Name",
    },
    {
      name: "mtime",
      props: `class="d-none d-md-table-cell"`,
      text: "Last Modified",
    },
    {
      name: "size",
      props: ``,
      text: "Size",
    }
  ];
  $pathsTableHead.insertAdjacentHTML("beforeend", `
    <tr>
      ${headerItems.map(item => {
    let svg = `<svg width="12" height="12" viewBox="0 0 16 16"><path fill-rule="evenodd" d="M11.5 15a.5.5 0 0 0 .5-.5V2.707l3.146 3.147a.5.5 0 0 0 .708-.708l-4-4a.5.5 0 0 0-.708 0l-4 4a.5.5 0 1 0 .708.708L11 2.707V14.5a.5.5 0 0 0 .5.5zm-7-14a.5.5 0 0 1 .5.5v11.793l3.146-3.147a.5.5 0 0 1 .708.708l-4 4a.5.5 0 0 1-.708 0l-4-4a.5.5 0 0 1 .708-.708L4 13.293V1.5a.5.5 0 0 1 .5-.5z"/></svg>`;
    let order = "desc";
    if (PARAMS.sort === item.name) {
      if (PARAMS.order === "desc") {
        order = "asc";
        svg = `<svg width="12" height="12" viewBox="0 0 16 16"><path fill-rule="evenodd" d="M8 1a.5.5 0 0 1 .5.5v11.793l3.146-3.147a.5.5 0 0 1 .708.708l-4 4a.5.5 0 0 1-.708 0l-4-4a.5.5 0 0 1 .708-.708L7.5 13.293V1.5A.5.5 0 0 1 8 1z"/></svg>`
      } else {
        svg = `<svg width="12" height="12" viewBox="0 0 16 16"><path fill-rule="evenodd" d="M8 15a.5.5 0 0 0 .5-.5V2.707l3.146 3.147a.5.5 0 0 0 .708-.708l-4-4a.5.5 0 0 0-.708 0l-4 4a.5.5 0 1 0 .708.708L7.5 2.707V14.5a.5.5 0 0 0 .5.5z"/></svg>`
      }
    }
    const qs = new URLSearchParams({ ...PARAMS, order, sort: item.name }).toString();
    const icon = `<span>${svg}</span>`
    return `<th class="cell-${item.name}" ${item.props}><a href="?${qs}">${item.text}${icon}</a></th>`
  }).join("\n")}
      <th class="cell-actions">Actions</th>
    </tr>
  `);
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

/**
 * Render an action button that the current account cannot use.
 * @param {string} icon
 * @param {string} title
 */
function disabledAction(icon, title) {
  return `<span class="action-btn disabled" title="${escapeHtml(title)}" aria-disabled="true">${icon}</span>`;
}

/**
 * Explain why an entry cannot be modified by the current account.
 * @param {PathItem} file
 * @param {"copy" | "move" | "delete" | "edit"} action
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
      <a class="action-btn dlwt" href="${url}?zip" title="Download folder as a .zip file" download>${ICONS.download}</a>`;
    }
  } else {
    actionDownload = `
      <a class="action-btn dlwt" href="${url}" title="Download file" download>${ICONS.download}</a>`;
  }
  const canMove = file.allow_upload && file.allow_delete;
  const canCopy = file.allow_upload;
  const canEdit = !isDir && canMove;
  if (showCopy) {
    if (canCopy) {
      actionCopy = `<button type="button" onclick="copyPath(${index})" class="action-btn" title="Copy">${ICONS.copy}</button>`;
    } else {
      actionCopy = disabledAction(ICONS.copy, `Cannot copy: ${deniedReason(file, "copy")}`);
    }
  }
  if (showMove) {
    if (canMove) {
      actionMove = `<button type="button" onclick="movePath(${index})" class="action-btn" title="Move & Rename">${ICONS.move}</button>`;
    } else {
      actionMove = disabledAction(ICONS.move, `Cannot move: ${deniedReason(file, "move")}`);
    }
    if (!isDir) {
      if (canEdit) {
        actionEdit = `<a class="action-btn" title="Edit file" target="_blank" rel="noopener" href="${url}?edit">${ICONS.edit}</a>`;
      } else {
        actionEdit = disabledAction(ICONS.edit, `Cannot edit: ${deniedReason(file, "edit")}`);
      }
    }
  }
  if (showDelete) {
    if (file.allow_delete) {
      actionDelete = `<button type="button" onclick="deletePath(${index})" class="action-btn" title="Delete">${ICONS.delete}</button>`;
    } else {
      actionDelete = disabledAction(ICONS.delete, `Cannot delete: ${deniedReason(file, "delete")}`);
    }
  }
  if (!canEdit && !isDir) {
    actionView = `<a class="action-btn" title="View file" target="_blank" rel="noopener" href="${url}?view">${ICONS.view}</a>`;
  }
  let actionButtons = `
    ${actionDownload}
    ${actionView}
    ${actionCopy}
    ${actionMove}
    ${actionDelete}
    ${actionEdit}`;

  let sizeDisplay = isDir ? formatDirSize(file.size).trim() : formatFileSize(file.size).join(" ");

  $pathsTableBody.insertAdjacentHTML("beforeend", `
<tr id="addPath${index}">
  <td class="path cell-icon">
    ${getPathSvg(file.path_type)}
  </td>
  <td class="path cell-name">
    <a href="${url}" ${isDir ? "" : `target="_blank" rel="noopener"`}>${encodedName}</a>
  </td>
  <td class="cell-mtime d-none d-md-table-cell">${formatMtime(file.mtime)}</td>
  <td class="cell-size">${sizeDisplay}</td>
  <td class="cell-actions">${actionButtons}</td>
</tr>`);

  $pathsGrid.insertAdjacentHTML("beforeend", `
<div class="path-card" id="gridPath${index}">
  <div class="card-main">
    <div class="path-icon">${getPathSvg(file.path_type)}</div>
    <a class="path-name" href="${url}" ${isDir ? "" : `target="_blank" rel="noopener"`}>${encodedName}</a>
    <div class="path-meta">
      <span>${isDir ? sizeDisplay : formatFileSize(file.size).join(" ")}</span>
      <span>${formatMtime(file.mtime)}</span>
    </div>
  </div>
  <div class="path-actions">${actionButtons}</div>
</div>`);
}

function setupDropzone() {
  ["drag", "dragstart", "dragend", "dragover", "dragenter", "dragleave", "drop"].forEach(name => {
    document.addEventListener(name, e => {
      e.preventDefault();
      e.stopPropagation();
    });
  });
  document.addEventListener("drop", async e => {
    if (!e.dataTransfer.items[0].webkitGetAsEntry) {
      const files = Array.from(e.dataTransfer.files).filter(v => v.size > 0);
      for (const file of files) {
        new Uploader(file, []).upload();
      }
    } else {
      const entries = [];
      const len = e.dataTransfer.items.length;
      for (let i = 0; i < len; i++) {
        entries.push(e.dataTransfer.items[i].webkitGetAsEntry());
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
      } catch { }
      location.reload();
    });
  }
}

function setupDownloadWithToken() {
  document.querySelectorAll("a.dlwt").forEach(link => {
    link.addEventListener("click", async e => {
      e.preventDefault();
      try {
        const link = e.currentTarget || e.target;
        const originalHref = link.getAttribute("href");
        const tokengenUrl = new URL(originalHref);
        tokengenUrl.searchParams.set("tokengen", "");
        const res = await fetch(tokengenUrl);
        if (!res.ok) throw new Error("Failed to fetch token");
        const token = await res.text();
        const downloadUrl = new URL(originalHref);
        downloadUrl.searchParams.set("token", token);
        const tempA = document.createElement("a");
        tempA.href = downloadUrl.toString();
        tempA.download = "";
        document.body.appendChild(tempA);
        tempA.click();
        document.body.removeChild(tempA);
      } catch (err) {
        alert(`Failed to download, ${err.message}`);
      }
    });
  });
}

function setupSearch() {
  const $searchbar = document.querySelector(".searchbar");
  $searchbar.classList.remove("hidden");
  $searchbar.addEventListener("submit", event => {
    event.preventDefault();
    const formData = new FormData($searchbar);
    const q = formData.get("q");
    let href = baseUrl();
    if (q) {
      href += "?q=" + q;
    }
    location.href = href;
  });
  if (PARAMS.q) {
    document.getElementById('search').value = PARAMS.q;
  }
}

function setupUploadFile() {
  document.querySelector(".upload-file").classList.remove("hidden");
  document.getElementById("file").addEventListener("change", async e => {
    const files = e.target.files;
    for (let file of files) {
      new Uploader(file, []).upload();
    }
  });
}

function setupNewFolder() {
  const $newFolder = document.querySelector(".new-folder");
  $newFolder.classList.remove("hidden");
  $newFolder.addEventListener("click", () => {
    const name = prompt("Enter folder name");
    if (name) createFolder(name);
  });
}

function setupNewFile() {
  const $newFile = document.querySelector(".new-file");
  $newFile.classList.remove("hidden");
  $newFile.addEventListener("click", () => {
    const name = prompt("Enter file name");
    if (name) createFile(name);
  });
}

async function setupEditorPage() {
  const url = baseUrl();

  const $download = document.querySelector(".download");
  $download.classList.remove("hidden");
  $download.href = url;

  if (DATA.kind == "Edit") {
    if (DATA.allow_upload && DATA.allow_delete) {
      const $moveFile = document.querySelector(".move-file");
      $moveFile.classList.remove("hidden");
      $moveFile.addEventListener("click", async () => {
        const query = location.href.slice(url.length);
        const newFileUrl = await doMovePath(url);
        if (newFileUrl) {
          location.href = newFileUrl + query;
        }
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
    $editor.readonly = true;
  }

  if (!DATA.editable) {
    const $notEditable = document.querySelector(".not-editable");
    const url = baseUrl();
    const ext = extName(baseName(url));
    if (IFRAME_FORMATS.find(v => v === ext)) {
      $notEditable.insertAdjacentHTML("afterend", `<iframe src="${url}" sandbox width="100%" height="${window.innerHeight - 100}px"></iframe>`);
    } else {
      $notEditable.classList.remove("hidden");
      $notEditable.textContent = "Cannot edit because file is too large or binary.";
    }
    return;
  }

  $editor.classList.remove("hidden");
  $editor.readonly = DATA.kind == "View" || !DATA.allow_upload;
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
    updatePathsVisibility();
  });
}

async function doDeletePath(name, url, cb) {
  if (!confirm(`Delete \`${name}\`?`)) return;
  try {
    await checkAuth();
    const res = await fetch(url, {
      method: "DELETE",
    });
    await assertResOK(res);
    cb();
  } catch (err) {
    if (err.code === "readonly-descendant") {
      alert(`Cannot delete \`${name}\`: the directory contains read-only entries`);
    } else if (err.code === "delete-disabled") {
      alert(`Cannot delete \`${name}\`: delete is disabled`);
    } else {
      alert(`Cannot delete \`${name}\`, ${err.message}`);
    }
  }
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
  const parts = rootPath.split("/").filter(v => v.length > 0);
  return DATA.uri_prefix + parts.map(encodeURIComponent).join("/");
}

/**
 * Copy path in background
 * @param {number} index
 */
async function copyPath(index) {
  const file = DATA.paths[index];
  if (!file) return;
  const sourcePath = joinRootPath(DATA.href, file.name);
  await startRemotePathTask("copy", sourcePath, `${sourcePath} copy`);
}

/**
 * Move path in background
 * @param {number} index
 */
async function movePath(index) {
  const file = DATA.paths[index];
  if (!file) return;
  const sourcePath = joinRootPath(DATA.href, file.name);
  await startRemotePathTask("move", sourcePath, sourcePath);
}

async function startRemotePathTask(action, sourcePath, defaultDest) {
  let newPath = prompt(action === "copy" ? "Enter copy destination path" : "Enter new path", defaultDest);
  if (!newPath) return;
  newPath = newPath.trim();
  if (!newPath) return;
  if (!newPath.startsWith("/")) newPath = "/" + newPath;
  if (newPath === sourcePath) {
    if (action === "move") return;
    alert("Source and destination must be different");
    return;
  }
  try {
    await checkAuth();
    const destUrl = rootPathToUrl(newPath);
    const res1 = await fetch(destUrl, {
      method: "HEAD",
    });
    if (res1.status === 200) {
      if (!confirm("Override existing file or folder?")) {
        return;
      }
    }
    const task = await startTask(action, sourcePath, newPath);
    if (task && isActiveStatus(task.status)) {
      showToast(`${capitalize(action)} started in the background`, "primary");
    }
  } catch (err) {
    reportTaskError(action, sourcePath, newPath, err);
  }
}

async function startTask(action, source, destination) {
  const res = await fetch(tasksUrl(), {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
    },
    body: JSON.stringify({ action, source, destination }),
  });
  await assertResOK(res);
  const task = await res.json();
  registerTask(task);
  pollTasks().catch(() => { });
  return task;
}

function reportTaskError(action, source, destination, err) {
  const verb = action === "copy" ? "copy" : "move";
  const gerund = action === "copy" ? "copying" : "moving";
  if (err.code === "readonly-descendant") {
    alert(`Cannot ${verb} \`${source}\`: the directory contains read-only entries`);
  } else if (err.code === "upload-disabled" || err.code === "delete-disabled") {
    alert(`Cannot ${verb} \`${source}\`: ${gerund} is disabled`);
  } else if (err.code === "too-many-tasks") {
    alert(`Cannot ${verb} \`${source}\`: too many background tasks are already pending`);
  } else if (err.code === "invalid-task" || err.code === "invalid-path" || err.code === "invalid-destination") {
    alert(`Cannot ${verb} \`${source}\` to \`${destination}\`: ${err.message}`);
  } else if (err.code === "forbidden") {
    alert(`Cannot ${verb} \`${source}\`: ${err.message}`);
  } else {
    alert(`Cannot ${verb} \`${source}\` to \`${destination}\`, ${err.message}`);
  }
}

async function doMovePath(fileUrl) {
  const fileUrlObj = new URL(fileUrl);

  const prefix = DATA.uri_prefix.slice(0, -1);

  const filePath = decodeURIComponent(fileUrlObj.pathname.slice(prefix.length));

  let newPath = prompt("Enter new path", filePath);
  if (!newPath) return;
  if (!newPath.startsWith("/")) newPath = "/" + newPath;
  if (filePath === newPath) return;
  const newFileUrl = fileUrlObj.origin + prefix + newPath.split("/").map(encodeURIComponent).join("/");

  try {
    await checkAuth();
    const res1 = await fetch(newFileUrl, {
      method: "HEAD",
    });
    if (res1.status === 200) {
      if (!confirm("Override existing file?")) {
        return;
      }
    }
    const res2 = await fetch(fileUrl, {
      method: "MOVE",
      headers: {
        "Destination": newFileUrl,
      }
    });
    await assertResOK(res2);
    return newFileUrl;
  } catch (err) {
    if (err.code === "readonly-descendant") {
      alert(`Cannot move \`${filePath}\`: the directory contains read-only entries`);
    } else if (err.code === "upload-disabled" || err.code === "delete-disabled") {
      alert(`Cannot move \`${filePath}\`: moving is disabled`);
    } else {
      alert(`Cannot move \`${filePath}\` to \`${newPath}\`, ${err.message}`);
    }
  }
}


/**
 * Save editor change
 */
async function saveChange() {
  try {
    await fetch(baseUrl(), {
      method: "PUT",
      body: $editor.value,
    });
    location.reload();
  } catch (err) {
    alert(`Failed to save file, ${err.message}`);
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
  }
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
    if (err.code === "already-exists") {
      alert(`Cannot create folder \`${name}\`: it already exists`);
    } else if (err.code === "upload-disabled") {
      alert(`Cannot create folder \`${name}\`: upload is disabled`);
    } else {
      alert(`Cannot create folder \`${name}\`, ${err.message}`);
    }
  }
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
      entry.file(file => {
        new Uploader(file, dirs).upload();
      });
    } else if (entry.isDirectory) {
      const dirReader = entry.createReader();

      const successCallback = entries => {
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

function startTaskPolling() {
  pollTasks().catch(() => { });
  if (taskPollTimer) clearInterval(taskPollTimer);
  taskPollTimer = setInterval(() => {
    if (!document.hidden) {
      pollTasks().catch(() => { });
    }
  }, TASKS_POLL_INTERVAL);
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) {
      pollTasks().catch(() => { });
    }
  });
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
  pollTasks().catch(() => { });
}

function handleTaskFinished(task) {
  const action = capitalize(task.action);
  let message = `${action} ${task.status}: ${task.source} → ${task.destination}`;
  if (task.status === "completed") {
    showToast(`${action} completed: ${task.source} → ${task.destination}`, "success");
  } else if (task.status === "failed") {
    showToast(`${action} failed: ${task.error || `${task.source} → ${task.destination}`}`, "danger");
  } else {
    showToast(`${action} canceled: ${task.source}`, "secondary");
  }
  if (task.status === "completed" && DATA.kind === "Index" && isTaskInCurrentDir(task)) {
    setTimeout(() => {
      location.reload();
    }, 600);
  }
}

function isTaskInCurrentDir(task) {
  const current = normalizeHref(DATA.href);
  const currentPrefix = current === "/" ? "/" : `${current}/`;
  const sourcePrefix = task.source === "/" ? "/" : `${task.source}/`;
  const destinationPrefix = task.destination === "/" ? "/" : `${task.destination}/`;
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
    return Math.max(0, Math.min(100, (task.bytes_done / task.bytes_total) * 100));
  }
  if (task.files_total > 0) {
    return Math.max(0, Math.min(100, (task.files_done / task.files_total) * 100));
  }
  if (task.status === "completed") return 100;
  return null;
}

function taskStatusLabel(status) {
  switch (status) {
    case "queued": return "Queued";
    case "running": return "Running";
    case "completed": return "Completed";
    case "failed": return "Failed";
    case "canceled": return "Canceled";
    default: return capitalize(status || "");
  }
}

function taskStatusBadgeClass(status) {
  switch (status) {
    case "completed": return "text-bg-success";
    case "failed": return "text-bg-danger";
    case "canceled": return "text-bg-secondary";
    case "running": return "text-bg-primary";
    default: return "text-bg-secondary";
  }
}

function taskActionBadgeClass(action) {
  return action === "copy" ? "text-bg-primary" : "text-bg-warning";
}

function taskMetaText(task) {
  const parts = [taskStatusLabel(task.status)];
  if (task.engine) parts.push(task.engine);
  if (task.files_total > 0) parts.push(`${task.files_done}/${task.files_total} files`);
  if (task.bytes_total > 0) {
    const unit = formatFileSize(task.bytes_total)[1];
    const [done] = formatFileSize(Math.min(task.bytes_done, task.bytes_total), unit);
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
  const active = allTasks.filter((task) => isActiveStatus(task.status));
  const finished = allTasks.filter((task) => !isActiveStatus(task.status) && sessionFinished.has(task.id) && !ignoredTaskIds.has(task.id));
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
    const overall = overview.length > 0 ? overview.reduce((a, b) => a + b, 0) / overview.length : null;
    const more = active.length > 1 ? ` (+${active.length - 1} more)` : "";
    const title = `${capitalize(primary.action)} · ${primary.source} → ${primary.destination}${more}`;
    const subtitle = taskMetaText(primary);
    const progressClass = overall == null
      ? "progress-bar progress-bar-striped progress-bar-animated"
      : "progress-bar";
    const progressWidth = overall == null ? 100 : overall;
    if ($taskStatusIcon) {
      $taskStatusIcon.innerHTML = statusIconHtml(primary.status);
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
      $taskStatusIcon.innerHTML = statusIconHtml(latest.status);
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
  const sorted = [...allTasks].sort((a, b) => {
    const aActive = isActiveStatus(a.status) ? 0 : 1;
    const bActive = isActiveStatus(b.status) ? 0 : 1;
    if (aActive !== bActive) return aActive - bActive;
    return b.id - a.id;
  });
  if (sorted.length === 0) {
    $taskList.innerHTML = `<div class="text-secondary small text-center py-4">No background tasks</div>`;
    return;
  }
  $taskList.innerHTML = sorted.slice(0, 100).map((task) => {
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
    return `
      <div class="task-card" data-task-id="${task.id}">
        <div class="d-flex align-items-start gap-2">
          <span class="badge task-badge ${taskActionBadgeClass(task.action)} flex-shrink-0">${escapeHtml(task.action)}</span>
          <div class="flex-grow-1 min-w-0">
            <div class="task-route">${escapeHtml(task.source)} <span class="text-secondary">→</span> ${escapeHtml(task.destination)}</div>
            <div class="task-meta mt-1">${escapeHtml(taskMetaText(task))}</div>
          </div>
          <span class="badge task-badge ${taskStatusBadgeClass(task.status)} flex-shrink-0">${escapeHtml(taskStatusLabel(task.status))}</span>
          ${cancelBtn}
        </div>
        <div class="progress mt-2" role="progressbar" aria-label="Task progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(width)}">
          <div class="${progressClass}" style="width: ${width}%"></div>
        </div>
        ${errorHtml}
      </div>`;
  }).join("");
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
  const toast = new bootstrap.Toast(el, { delay: 4000 });
  toast.show();
}

function capitalize(value) {
  if (!value) return "";
  return value.charAt(0).toUpperCase() + value.slice(1);
}

function escapeHtml(value) {
  return String(value).replace(/[&<>"']/g, (char) => ({
    "&": "&amp;",
    "<": "&lt;",
    ">": "&gt;",
    '"': "&quot;",
    "'": "&#39;",
  }[char]));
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
  return decodeURIComponent(url.split("/").filter(v => v.length > 0).slice(-1)[0]);
}

function extName(filename) {
  const dotIndex = filename.lastIndexOf('.');

  if (dotIndex === -1 || dotIndex === 0 || dotIndex === filename.length - 1) {
    return '';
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
  const num = size >= MAX_SUBPATHS_COUNT ? `>${MAX_SUBPATHS_COUNT - 1}` : `${size}`;
  return ` ${num} ${unit}`;
}

function formatFileSize(size, unit) {
  const sizes = ['B', 'KB', 'MB', 'GB', 'TB'];
  const i = Math.max(0, unit ? sizes.indexOf(unit) : (size > 0 ? parseInt(Math.floor(Math.log(size) / Math.log(1024))) : 0));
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
    return '&#' + i.charCodeAt(0) + ';';
  });
}

async function assertResOK(res) {
  if (!(res.status >= 200 && res.status < 300)) {
    const err = new Error(await res.text() || `Invalid status ${res.status}`);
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
  return 'utf-8';
}

// Parsing base64 strings with Unicode characters
function decodeBase64(base64String) {
  const binString = atob(base64String);
  const len = binString.length;
  const bytes = new Uint8Array(len);
  const arr = new Uint32Array(bytes.buffer, 0, Math.floor(len / 4));
  let i = 0;
  for (; i < arr.length; i++) {
    arr[i] = binString.charCodeAt(i * 4) |
      (binString.charCodeAt(i * 4 + 1) << 8) |
      (binString.charCodeAt(i * 4 + 2) << 16) |
      (binString.charCodeAt(i * 4 + 3) << 24);
  }
  for (i = i * 4; i < len; i++) {
    bytes[i] = binString.charCodeAt(i);
  }
  return new TextDecoder().decode(bytes);
}
