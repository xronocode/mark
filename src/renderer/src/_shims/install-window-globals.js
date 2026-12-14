// START_MODULE_CONTRACT
//   PURPOSE: Install the v1.2.3 window.* contextBridge surface (electron,
//            fileUtils, path, commandExists, i18nUtils) by
//            proxying through M-013-B @/ipc/runtime so renderer code
//            ported from mark-electron@v1.2.3 transfers without changes.
//            This is the closing piece of F-MAIN-ENTRY-DISABLED.
//   SCOPE:   side-effect module — installs globals when imported. MUST
//            be the FIRST import in main.js so any subsequent v1
//            renderer file reading window.fileUtils.X / window.electron.X
//            resolves correctly.
//   DEPENDS: @/ipc/runtime (ipc namespace), path-browserify (already
//            aliased in vite.config.js), @tauri-apps/api/* for clipboard
//            / shell / process compatibility.
//   LINKS:   .grace/graph/runtime.xml M-013 F-MAIN-ENTRY-DISABLED;
//            v1.2.3 src/preload/index.js (the API shape this shim
//            emulates).
//   STATUS:  Phase-B-MAIN-ENTRY-WIRING shipped 2026-04-29.
//
// CHANGE_SUMMARY:
//   - 2026-04-29 close F-MAIN-ENTRY-DISABLED: install window.* shim.
//   - 2026-10-14 i18nUtils.loadTranslations bundles the locale tables
//     via import.meta.glob; the fetch path 404'd in every Tauri build, so
//     non-English UI languages never loaded. (2026-10-28 the bundled set
//     is the full static/locales/*.json tables — the compact twins were
//     removed by C-LOCALE-MIN-TWIN-REMOVAL.)
//   - 2026-10-15 C-41 T-001: the boot theme URL param resolves
//     followSystemTheme users to the lightModeTheme/darkModeTheme member for
//     the current prefers-color-scheme, so Auto users on a dark OS open on
//     ink instead of flashing the stale persisted light theme.
//   - 2026-10-15 C-41 T-002: the boot theme param runs through
//     util/themeMigration.js so a retired theme id (13 ids dropped with the
//     family model) resolves to its kept family member for the flash — the
//     store's ASK_FOR_USER_PREFERENCE migration persists the rewrite later.
//   - 2026-10-15 C-46 review: the drag-drop bridge re-broadcasts every
//     native webview drag phase on the renderer bus as 'mt::native-drag'
//     ({ type: 'enter'|'over'|'drop'|'leave', paths }) so the welcome
//     screen can drive its drop-zone highlight; HTML5 file drags never
//     carry an OS path in a Tauri webview, so the bridge stays the only
//     drop → open path.
//   - 2026-10-16 C-52 T-001: a dropped FOLDER now opens as the workspace
//     (replace) through projectStore.OPEN_FOLDER_AS_WORKSPACE (R-4 —
//     previously every non-Markdown, non-image path was skipped); the
//     Markdown branch moved to util/clipboardPath.openMarkdownFileTab so
//     the clipboard resolver and the drop share one tab-open flow, and
//     dropped Markdown/images keep today's behaviour.
//   - 2026-10-17 C-52 gate fix: the openMarkdownFileTab edge became a
//     DYNAMIC import inside the drop handler — the static import pulled
//     the shared renderer chunk (import-time window.electron.process
//     readers like @/util/index.js) into the entry chunk, which
//     evaluates BEFORE this shim installs window.electron, so the
//     app failed to boot (every e2e red; pinned by
//     tests/renderer/_shims/install-window-globals.test.js).
//   - 2026-11-21 C-SEARCH-ERROR-VISIBILITY: the mt::search-event branch
//     forwards the backend's additive optional partial flag
//     (partial: m.partial === true) on terminal envelopes only so the
//     store keeps already-streamed hits honestly marked partial.
//   - 2026-11-22 C-SEARCH-RESULT-CONTRACT T-003: the mt::search-event
//     payload translation moved into the pure zero-import sibling
//     search-event-translation.js (behavior-tested under jsdom; the
//     static import here is boot-safe because the helper has no imports
//     of its own). Match rows now carry the honest array-pair range
//     from the backend's matchStart/matchEnd bounds; the fabricated
//     "column + snippet.length" end is gone.

//   - 2026-12-13 Retry incomplete local PNG reads before creating a blob URL.
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   MAP_MODE: SIDE_EFFECT — installs window.* globals on import; exports nothing.
//   window.electron / window.fileUtils / window.path / window.commandExists / window.i18nUtils — the installed surface.
//   window.__markImageLoader — read local image bytes and return a blob URL.
// END_MODULE_MAP
//
import * as posixPath from 'path-browserify'
import win32Path from 'path-win32' // CJS port — named exports live on .default
import { ipc } from '@/ipc/runtime'
import { appLocalDataDir } from '@tauri-apps/api/path'
import { loadLocaleTable } from '@/i18n/localeLoader'
import { migrateThemeId } from '@/util/themeMigration'
import bus from '@/bus'
// C-52 modules (@/util/clipboardPath, ../store/project) are imported
// DYNAMICALLY inside the drop handler ONLY: this shim is the first
// import of main.js and installs window.electron at the END of its own
// body, so every STATIC import here evaluates BEFORE window.electron
// exists. A static clipboardPath edge pulled the shared renderer chunk
// (with import-time window.electron.process readers such as
// @/util/index.js) into the entry chunk and the app failed to boot
// (pinned by tests/renderer/_shims/install-window-globals.test.js).
// Pre-import the event/core modules statically so ipcRenderer.on /
// .invoke / .send paths don't have to await dynamic imports — that
// async boundary races with backend emit-on-spawn (renderer subscribes
// AFTER backend has already fired the response, event is missed).
import { invoke as _tauriInvoke } from '@tauri-apps/api/core'
import { listen as _tauriListen, once as _tauriOnce, emit as _tauriEmit } from '@tauri-apps/api/event'
// C-SEARCH-RESULT-CONTRACT: the mt::search-event payload translation is
// a PURE zero-dependency sibling — a static edge here is boot-safe
// precisely because the helper has no imports of its own (the C-52
// chunk-pull failure mode is pinned to clipboard modules with
// import-time window.electron readers; pinned by
// tests/renderer/_shims/install-window-globals.test.js).
import { translateSearchEvent } from './search-event-translation'
import { listenEditorEvent, PRIVATE_EDITOR_CHANNELS } from '@/ipc/contract/listener'

// ─── URL args parity with v1.2.3 main process ─────────────────────────
// In Electron, the main process appended `?udp=<path>&wid=0&type=editor`
// to the renderer URL so bootstrap.js → parseUrlArgs() could read them
// synchronously. Tauri loads a static index.html, so we synthesize the
// same query string here using Tauri's appLocalDataDir() before any
// downstream module reads window.location.search. Top-level await runs
// before main.js continues with createApp().
{
  const search = new URLSearchParams(window.location.search)
  // Only synthesize defaults that are missing — preserve params the
  // window URL already specified (e.g. ?type=settings on the second
  // window spawned by mt::open-setting-window).
  let mutated = false
  if (!search.has('udp')) {
    search.set('udp', await appLocalDataDir())
    mutated = true
  }
  if (!search.has('wid')) {
    search.set('wid', '0')
    mutated = true
  }
  if (!search.has('type')) {
    search.set('type', 'editor')
    mutated = true
  }
  if (!search.has('debug')) {
    search.set('debug', '0')
    mutated = true
  }
  // F-THEME-BOOT-RACE (B4-pre-alpha smoke fix 2026-05-09): inject the
  // persisted theme value into URL params BEFORE bootstrap.js reads
  // them. Otherwise app.vue's onMounted calls addStyles({theme:null})
  // which falls back to DEFAULT_STYLE.theme — user sees a dark flash
  // on cold boot even when their persisted theme is light. The async
  // mt::user-preference broadcast that arrives ~50ms later DOES set
  // the right theme, but the visual flash is jarring.
  if (!search.has('theme')) {
    try {
      const allPrefs = await _tauriInvoke('mt_prefs_get_all')
      let persistedTheme = allPrefs?.theme
      // C-41 T-001: Auto users open on the member the CURRENT OS appearance
      // picks, not the stale persisted `theme` (a dark-OS Auto user would
      // otherwise flash paper before hydration re-resolves to ink).
      if (allPrefs?.followSystemTheme === true && typeof window.matchMedia === 'function') {
        const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches
        persistedTheme = prefersDark ? allPrefs?.darkModeTheme : allPrefs?.lightModeTheme
      }
      if (typeof persistedTheme === 'string' && persistedTheme.length) {
        // C-41 T-002: a retired id must not flash an unthemed window —
        // map it to its kept family member here (pure resolution; the
        // store's boot hydration owns persisting the migrated
        // preferences). Only a REAL stored value reaches this branch, so
        // a fresh profile keeps falling through to DEFAULT_STYLE.
        persistedTheme = migrateThemeId(
          persistedTheme,
          persistedTheme === allPrefs?.darkModeTheme ? 'dark' : 'light'
        )
        search.set('theme', persistedTheme)
        mutated = true
      }
    } catch (e) {
      // Non-fatal; renderer will fall back to DEFAULT_STYLE then
      // re-paint when mt::user-preference broadcast arrives.
      console.warn('[boot] persisted theme read failed:', e)
    }
  }
  if (mutated) {
    const next = `${window.location.pathname}?${search.toString()}${window.location.hash}`
    history.replaceState(null, '', next)
  }
}

// ─── Drag-drop bridge ───────────────────────────────────────────────
// Tauri 2 with dragDropEnabled:true intercepts OS drag-drop and emits
// its own structured event. The v1.2.3 renderer's HTML5 dropHandler
// expected Electron's non-standard File.path attribute to recover
// the OS path; in a standard webview that attribute doesn't exist.
//
// Rather than fight the synthesis path, we bypass renderer drop
// handlers entirely: read each dropped path's content via M-013-B
// fs.read and emit `mt::open-new-tab` directly to the renderer. The
// editor store's LISTEN_FOR_NEW_TAB picks it up and creates the tab
// with content. (See store/editor.js:634.)
const _droppedFilePaths = new WeakMap()
const MARKDOWN_DROP_EXTS = ['md', 'markdown', 'mmd', 'mkd', 'mkdn', 'mdown', 'mdtxt', 'mdtext', 'mdx', 'text', 'txt']
const IMAGE_DROP_EXTS = ['jpeg', 'jpg', 'png', 'gif', 'svg', 'webp', 'bmp', 'ico', 'tif', 'tiff']
{
  const { getCurrentWebview } = await import('@tauri-apps/api/webview')
  const { emit: tauriEmit } = await import('@tauri-apps/api/event')
  const webview = getCurrentWebview()

  const isMarkdownPath = (p) => {
    const lower = p.toLowerCase()
    return MARKDOWN_DROP_EXTS.some((e) => lower.endsWith('.' + e))
  }

  const isImagePath = (p) => {
    const lower = p.toLowerCase()
    return IMAGE_DROP_EXTS.some((e) => lower.endsWith('.' + e))
  }

  const openDroppedPath = async (filePath) => {
    if (isImagePath(filePath)) {
      await tauriEmit('mt::drop-image', { path: filePath })
      return
    }
    if (isMarkdownPath(filePath)) {
      // Same fs.read → 'mt::open-new-tab' flow the clipboard resolver's
      // .md branch uses (C-52 extracted it to util/clipboardPath).
      // Dynamic import — see the note above the import block: a static
      // edge here breaks boot (chunk evaluates before this shim
      // installs window.electron). Drops happen long after boot, so the
      // lazy import costs nothing.
      const { openMarkdownFileTab } = await import('@/util/clipboardPath')
      await openMarkdownFileTab(filePath)
      return
    }
    // START_BLOCK_DROP_FOLDER_WORKSPACE
    // C-52 R-4: a dropped folder opens as the workspace, REPLACING any
    // open roots (same store path as Open Folder / the clipboard
    // resolver). A drop grants sandbox access in every build, so the
    // direct path is correct even for App Store (R-5). The store is
    // imported lazily here — the shim runs BEFORE createApp, but drops
    // happen long after Pinia is active.
    let stat = null
    try {
      stat = await ipc.fs.stat(filePath)
    } catch (e) {
      stat = null
    }
    if (stat?.isDirectory) {
      // Bus event, not a store import: any import of the store graph from
      // this shim lands in the boot chunk, whose modules read
      // window.electron before the shim has installed it (C-52 boot fix).
      // pages/app.vue owns the project store and opens the folder.
      try {
        bus.emit('mt::open-folder-as-workspace', filePath)
      } catch (e) {
        console.error('[Shim][openDroppedPath][BLOCK_DROP_FOLDER_OPEN_FAILED]', e)
      }
      return
    }
    // END_BLOCK_DROP_FOLDER_WORKSPACE
    console.warn(`[drop] non-markdown path skipped: ${filePath}`)
  }

  // START_BLOCK_NATIVE_DRAG_BROADCAST
  // Every phase is mirrored on the renderer bus first (C-46 welcome
  // drop-zone highlight); 'over' carries no paths in Tauri 2.
  await webview.onDragDropEvent(async (event) => {
    const payload = event.payload || {}
    try {
      bus.emit('mt::native-drag', {
        type: payload.type,
        paths: Array.isArray(payload.paths) ? payload.paths : []
      })
    } catch (e) {
      console.warn('[Shim][onDragDropEvent][BLOCK_NATIVE_DRAG_BROADCAST] listener failed', e)
    }
    // END_BLOCK_NATIVE_DRAG_BROADCAST
    if (payload.type === 'drop') {
      const paths = payload.paths || []
      for (const p of paths) {
        await openDroppedPath(p)
      }
    }
  })
}

// ─── window.fileUtils ───────────────────────────────────────────────
// v1.2.3 preload exposed a 13-method fileUtils API. Most map cleanly
// to ipc.fs / ipc.workspace; the few that don't (sync isImageFile,
// MARKDOWN_INCLUSIONS const) are pure-renderer pure-JS — inline them
// here so renderer code keeps working without an IPC roundtrip.

const MARKDOWN_EXTENSIONS = ['md', 'markdown', 'mmd', 'mkd', 'mkdn', 'mdown', 'mdtxt', 'mdtext', 'mdx', 'text', 'txt']
const IMAGE_EXTENSIONS = ['jpeg', 'jpg', 'png', 'gif', 'svg', 'webp', 'bmp', 'ico', 'tif', 'tiff']

function hasExt(filename, exts) {
  if (typeof filename !== 'string') return false
  const lower = filename.toLowerCase()
  return exts.some((e) => lower.endsWith('.' + e))
}

const fileUtils = {
  // sync utilities first — pure JS, no IPC
  hasMarkdownExtension: (filename) => hasExt(filename, MARKDOWN_EXTENSIONS),
  isImageFile: (filepath) => hasExt(filepath, IMAGE_EXTENSIONS),
  isChildOfDirectory: (parent, child) => {
    if (typeof parent !== 'string' || typeof child !== 'string') return false
    const p = path.normalize(parent).replace(/\/$/, '') + '/'
    const c = path.normalize(child)
    return c.startsWith(p)
  },
  isSamePathSync: (a, b) => {
    if (typeof a !== 'string' || typeof b !== 'string') return false
    return path.normalize(a) === path.normalize(b)
  },
  MARKDOWN_INCLUSIONS: Object.freeze(MARKDOWN_EXTENSIONS.map((x) => '*.' + x)),

  // async — route to M-013-B
  readFile: async (filePath, _encoding) => ipc.fs.read(filePath),
  writeFile: async (filePath, data, _options) => {
    if (data instanceof Uint8Array || data instanceof ArrayBuffer) {
      const bytes = data instanceof ArrayBuffer ? new Uint8Array(data) : data
      return ipc.fs.writeBinary(filePath, bytes)
    }
    return ipc.fs.write(filePath, typeof data === 'string' ? data : new TextDecoder().decode(data))
  },
  outputFile: async (filePath, data) => {
    if (data instanceof Uint8Array || data instanceof ArrayBuffer) {
      const bytes = data instanceof ArrayBuffer ? new Uint8Array(data) : data
      return ipc.fs.writeBinary(filePath, bytes)
    }
    return ipc.fs.write(filePath, typeof data === 'string' ? data : new TextDecoder().decode(data))
  },
  readdir: async (dirPath) => ipc.fs.readdir(dirPath),
  stat: async (filePath) => ipc.fs.stat(filePath),
  unlink: async (filePath) => ipc.fs.unlink(filePath),
  isFile: async (filePath) => {
    try {
      const s = await ipc.fs.stat(filePath)
      return s.isFile
    } catch {
      return false
    }
  },
  isDirectory: async (filePath) => {
    try {
      const s = await ipc.fs.stat(filePath)
      return s.isDirectory
    } catch {
      return false
    }
  },
  pathExistsSync: () => false, // sync FS ops are not available; renderer should be using async
  ensureDirSync: () => {}, // no-op — mt_fs_write does create_dir_all internally

  ensureDir: async (dirPath) => ipc.fs.mkdir(dirPath),
  copy: async (src, dest) => ipc.fs.copy(src, dest),
  move: async (src, dest) => ipc.fs.move(src, dest),
  emptyDir: async (_path) => {
    console.warn('[shim] emptyDir not implemented — no callers expected')
  }
}

// ─── window.electron ────────────────────────────────────────────────
// v1.2.3 preload exposed @electron-toolkit/preload's electronAPI
// (ipcRenderer / process / webFrame / webUtils) plus our custom
// extensions (clipboard, shell, fonts, tmpDir, resourcesPath).
// Tauri equivalent surfaces:
//   - ipcRenderer.invoke / send / on → @tauri-apps/api/core invoke +
//     @tauri-apps/api/event listen. M-013-A contract ipcInvoke /
//     useIpcListener already provide typed access; THIS shim provides
//     the lower-level untyped calls v1 renderer uses.
//   - shell.openExternal / openPath → @tauri-apps/plugin-shell (TODO:
//     add plugin dep; for now stub with window.open fallback)
//   - clipboard.read/write → navigator.clipboard (web standard, works
//     in WKWebView)
//   - fonts.list → ipc.fonts.list
//   - tmpDir / resourcesPath → static lookups; OS.tempdir() via
//     @tauri-apps/plugin-os when wired

let editorSessionRevision = 0

const electron = {
  commitEditorSession: snapshot => _tauriInvoke('mt_commit_editor_session', {
    revision: ++editorSessionRevision, snapshot
  }),
  reopenClosedFiles: (entries) => _tauriInvoke('mt_reopen_closed_files', { entries }),
  // ipcRenderer surface — minimal compat with v1 raw access
  ipcRenderer: {
    invoke: async (channel, ...args) => {
      // v1 channels use mt::xxx-yyy::zzz; Tauri commands cannot contain
      // hyphens (Rust identifier rules), so we map '::' AND '-' to '_'.
      const invoke = _tauriInvoke
      if (channel === 'mt::fs-trash-item') {
        return invoke('mt_fs_trash_item', { path: args[0] })
      }
      const tauriCmd = channel.replace(/::/g, '_').replace(/-/g, '_')
      // Tauri 2 invoke requires the body to be a JSON OBJECT (named
      // params). v1 IPC convention sent positional args. Wrap in
      // { args: [...] } for multi-arg AND single-array calls so
      // backend commands can declare `args: Vec<Value>` uniformly.
      // Single-OBJECT callers keep their object-shape payload so
      // backends that declare named params still work unchanged.
      const payload =
        args.length === 1
          ? Array.isArray(args[0])
            ? { args: args[0] }
            : args[0]
          : { args }
      try {
        return await invoke(tauriCmd, payload)
      } catch (e) {
        const msg = String(e || '')
        // F-V1-IPC-COMPAT-STUBS: many v1 channels are not yet ported to
        // Rust commands. Degrade silently with a console warning so the
        // renderer's `.then(state => state && ...)` pattern resolves to
        // undefined instead of throwing an unhandled rejection.
        if (msg.includes('not found') || msg.includes('not allowed by ACL')) {
          console.warn(`[ipc-shim] ${channel} (→ ${tauriCmd}): ${msg} — returning undefined`)
          return undefined
        }
        throw e
      }
    },
    send: async (channel, ...args) => {
      // Fire-and-forget — same as invoke but ignore result.
      try {
        await electron.ipcRenderer.invoke(channel, ...args)
      } catch {
        // best-effort
      }
    },
    on: (channel, handler) => {
      const listen = _tauriListen
      let wrappedListener
      if (channel === 'mt::search-event') {
        wrappedListener = listenEditorEvent(channel, (event) => {
          const m = event.payload
          if (!m) return
          // C-SEARCH-RESULT-CONTRACT: the payload translation lives in
          // the pure zero-dependency sibling (per-path grouping, honest
          // array-pair ranges from matchStart/matchEnd, terminal shapes
          // with the additive partial flag) and is behavior-tested under
          // jsdom there.
          for (const d of translateSearchEvent(m)) handler(event, d)
        })
      } else if (PRIVATE_EDITOR_CHANNELS.has(channel)) {
        // Tauri delivers addressed events to Any listeners too.
        wrappedListener = listenEditorEvent(channel, (event) => handler(event, event.payload))
      } else {
        wrappedListener = listen(channel, (event) => handler(event, event.payload))
      }
      return () => { wrappedListener.then(fn => fn()) }
    },
    once: (channel, handler) => {
      const once = _tauriOnce
      const p = once(channel, (event) => handler(event, event.payload))
      return () => { p.then(fn => fn()) }
    },
    removeListener: () => {},
    removeAllListeners: () => {}
  },

  // Web Standard clipboard — works in WKWebView without any plugin
  clipboard: {
    readText: async () => {
      try {
        return await navigator.clipboard.readText()
      } catch {
        return ''
      }
    },
    writeText: async (text) => {
      try {
        await navigator.clipboard.writeText(text)
      } catch {
        // ignore
      }
    },
    read: async (format) => {
      if (typeof format === 'string') return ''
      try {
        const items = await navigator.clipboard.read()
        return items
      } catch {
        return []
      }
    },
    has: () => false,
    write: async () => {
      // image+html clipboard write — not currently used by muya since
      // muya uses execCommand for paste; leave stub.
    }
  },

  // shell.open — Tauri plugin-shell gives proper safe routing through
  // the OS; until that's wired, fall back to window.open for http(s)
  // URLs only (everything else returns rejected promise so caller
  // surfaces an error toast).
  shell: {
    openExternal: async (url) => {
      const { openUrl } = await import('@tauri-apps/plugin-opener')
      await openUrl(url)
    },
    openPath: async (p) => {
      const { openPath } = await import('@tauri-apps/plugin-opener')
      await openPath(p)
    },
    showItemInFolder: async (p) => {
      const { revealItemInDir } = await import('@tauri-apps/plugin-opener')
      await revealItemInDir(p)
    }
  },

  // process — v1 reads version + platform fields from preload. Tauri has
  // no preload; the vite `process.platform` define (vite.config.js)
  // substitutes the BUILD HOST platform string here, so Windows builds
  // correctly report 'win32'. Unit tests never load this shim —
  // tests/renderer/setup.ts installs its own deterministic double pinned
  // to 'darwin' (platform-specific tests override per-case).
  process: {
    platform: process.platform,
    versions: {
      node: '0.0.0',
      electron: '0.0.0',
      chrome: '',
      v8: ''
    },
    env: {
      MARKTEXT_VERSION_STRING: __APP_VERSION__
    }
  },

  // M-008 frontend facade
  fonts: {
    list: async () => ipc.fonts.list()
  },

  // webFrame — v1 zoom controls; WKWebView has different APIs.
  // Stubs so renderer doesn't crash; wire real zoom in F-ZOOM-WIRE.
  webFrame: {
    setZoomLevel: () => {},
    getZoomLevel: () => 0,
    setZoomFactor: () => {},
    getZoomFactor: () => 1
  },

  // webUtils — v1 file-drop path resolution. Tauri intercepts OS-level
  // drag-drop and emits its own event (dragDropEnabled: true), so the
  // standard HTML5 drop event's File.path attribute is unavailable.
  // Renderer drop handlers call getPathForFile(file) expecting a real
  // path; we keep a session-bound WeakMap populated by the Tauri
  // drag-drop bridge below so this lookup returns the actual path.
  webUtils: {
    getPathForFile: (file) => {
      if (!file) return ''
      return _droppedFilePaths.get(file) || ''
    }
  },

  // Static surface
  resourcesPath: '',
  tmpDir: '/tmp'
}

// ─── window.path ────────────────────────────────────────────────────
// path-browserify is the POSIX port and CANNOT parse drive-letter paths
// ("C:\a\b".isAbsolute() === false) — on Windows the project tree Ctrl
// rejected every file as out-of-tree (Windows folder-import regression).
// path-win32 is the win32 sibling port. The vite
// process.platform define folds this ternary at build time, so only the
// matching implementation ships.
const path = process.platform === 'win32' ? win32Path : posixPath
const _path = { ...path, default: path }

// ─── window.commandExists ───────────────────────────────────────────
// v1 used command-exists to detect picgo / pandoc binaries on PATH.
// Tauri side: M-015 exposes mt_pandoc_status; for everything else we
// answer false so renderer disables the affected feature.
const commandExists = {
  exists: async (cmd) => {
    if (cmd === 'pandoc') {
      try {
        const status = await ipc.pandoc.status()
        return status.available
      } catch {
        return false
      }
    }
    return false
  }
}

// ─── window.i18nUtils ───────────────────────────────────────────────
// v1 exposed loadTranslations(locale) returning the JSON map. Renderer
// reads it once at boot to populate vue-i18n. Tables come from the
// bundle via i18n/localeLoader (import.meta.glob over static/locales):
// the old fetch(`/locales/${locale}`) table request never resolved in the
// Tauri build, so every non-English UI language fell back to English.
const i18nUtils = {
  loadTranslations: (locale) => loadLocaleTable(locale)
}

// ─── image loader (blob: URL bridge) ────────────────────────────────
// CSP blocks file:// in img-src. Read image bytes via IPC, return a
// blob: URL the webview can display. Consumed by muya's loadImageAsync.
const MIME_BY_EXT = {
  png: 'image/png',
  jpg: 'image/jpeg',
  jpeg: 'image/jpeg',
  gif: 'image/gif',
  svg: 'image/svg+xml',
  webp: 'image/webp',
  bmp: 'image/bmp',
  ico: 'image/x-icon',
  tif: 'image/tiff',
  tiff: 'image/tiff'
}

// WebKit fires load even for a PNG prefix, leaving the remaining rows
// transparent in Muya's cache. Skip chunk payloads to find a complete IEND.
const pngSignature = [137, 80, 78, 71, 13, 10, 26, 10]
const isIncompletePng = (bytes, ext) => {
  if (bytes.length < pngSignature.length) return ext === 'png'
  if (!pngSignature.every((byte, i) => bytes[i] === byte)) return false

  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  let offset = pngSignature.length
  while (offset + 12 <= bytes.length) {
    const length = view.getUint32(offset)
    if (length === 0 && view.getUint32(offset + 4) === 0x49454e44) return false // IEND
    offset += 12 + length // length, type, payload, CRC
  }
  return true
}

const __markImageLoader = async (filePath) => {
  const ext = (filePath.split('.').pop() || '').toLowerCase()
  const mime = MIME_BY_EXT[ext] || 'application/octet-stream'
  // A generator may still be writing the image when the document opens.
  for (const delay of [0, 100, 200, 400, 800]) {
    if (delay) await new Promise(resolve => setTimeout(resolve, delay))
    const raw = await ipc.fs.readBinary(filePath)
    const bytes = raw instanceof Uint8Array ? raw : new Uint8Array(raw)
    if (!isIncompletePng(bytes, ext)) {
      return URL.createObjectURL(new Blob([bytes], { type: mime }))
    }
  }
  throw new Error('Incomplete PNG')
}

// ─── install ────────────────────────────────────────────────────────
if (typeof window !== 'undefined') {
  // eslint-disable-next-line no-undef
  window.fileUtils = fileUtils
  // eslint-disable-next-line no-undef
  window.electron = electron
  // eslint-disable-next-line no-undef
  window.path = _path
  // eslint-disable-next-line no-undef
  window.commandExists = commandExists
  // eslint-disable-next-line no-undef
  window.i18nUtils = i18nUtils
  // eslint-disable-next-line no-undef
  window.__markImageLoader = __markImageLoader
  // eslint-disable-next-line no-console
  console.info('[Shim][window-globals][BLOCK_SHIM_INSTALLED]')
}

export {} // ensure ES module
