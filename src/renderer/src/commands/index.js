// FILE: src/renderer/src/commands/index.js
// VERSION: 2.9.0
// START_MODULE_CONTRACT
//   PURPOSE: Register renderer commands and route each command to its typed store, event-bus, or Tauri integration.
//   SCOPE: Static command definitions, platform-gated commands, and user-visible command outcomes; backend implementation is out of scope.
//   DEPENDS: renderer bus/stores, Tauri core, M-016 updater plugin, notification service.
//   LINKS: .grace/graph/runtime.xml M-009,M-013-A,M-016; .grace/verification/runtime.xml V-M-016.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   RootCommand - Command-palette root and subcommand coordinator.
//   file.open-from-clipboard - File › Open from Clipboard (⌥⌘V): resolver opens a clipboard folder as the workspace (replace) or a Markdown file in a tab (C-52).
//   file.check-update - Checks the signed feed and applies an available update entirely in app.
//   installSignedUpdate - Shared signed install flow (C-66): rollback-snapshot prepare → plugin check → downloadAndInstall → relaunch, with fresh-recheck toasts, localized failure/in-progress notices and the module-scope single-flight guard; used by file.check-update and the autoUpdates notice (C-UPDATER-ROLLBACK adds the fail-closed prepare step; C-UPDATER-NET-BOUNDS adds the deadlines, the guard and the fresh-data toasts).
//   help.rollback - Opens the rollback confirmation card when a valid snapshot exists (C-UPDATER-ROLLBACK; desktop builds only).
//   edit.copy-as-html - Copies selection (or whole document) as rich text/html for email paste (C-3).
//   edit.copy-as-plain-text - Copies selection (or whole document) as markup-free plain text (C-12).
//   edit.copy-as-structured-text - Copies selection (or whole document) as structure-preserving plain text (C-32).
//   edit.copy-as-markdown - Copies selection (or whole document) as raw Markdown text (C-40 T-004).
//   view.zoom-in / view.zoom-out / view.actual-size - Unified zoom via preferences ZOOM_STEP/ZOOM_ACTUAL_SIZE (C-49).
//   view.page-width.compact / .standard / .wide / .full / .custom - View › Page Width presets writing the per-document entry (titled) or the global editorLineWidth (untitled) and the Custom… row opening the quick-settings panel (C-PAGE-WIDTH-TABLES T-010).
//   view.open-documents - Opens or refocuses the editor-window document list.
//   view.command-palette - FIX-010 macOS root-palette command (Shift+Command+P); emits the existing show-command-palette route.
//   help.guide - Opens the localized Mark Guide as a temporary untitled tab (C-40 G-3).
//   view.outline - Toggles the «On this page» outline rail via the persisted outlineRailVisible preference (C-40 T-003).
//   view.status-bar - Toggles the optional status bar via the persisted statusBarVisibility preference (C-40 T-004).
//   view.lock-document - Toggles the per-tab read-only lock via editorStore.TOGGLE_LOCK_DOCUMENT (C-40 T-004).
//   help.whats-new - Reopens the C-48 What's New sheet (whatsNewDialog bus event; falls back to the newest release with content).
//   help.rate - Opens the App Store write-review page (C-48, review capability only).
//   help.support - Opens the Ko-fi support page in the browser (C-57, desktop builds only — support capability).
//   RATE_MARK_URL - https App Store write-review URL opened by help.rate (opener:default scope).
//   SUPPORT_MARK_URL - https Ko-fi URL opened by help.support (C-57; same URL as the README support line).
//   FileEncodingCommand - GRACE 4 synchronized symbol
//   LineEndingCommand - GRACE 4 synchronized symbol
//   QuickOpenCommand - GRACE 4 synchronized symbol
//   HeadingSearchCommand - C-19 barrel export (runtime palette command)
//   SpellcheckerLanguageCommand - GRACE 4 synchronized symbol
//   TrailingNewlineCommand - GRACE 4 synchronized symbol
//   default - GRACE 4 synchronized symbol
//   getCommandsWithDescriptions - GRACE 4 synchronized symbol
//   applyCapabilityGate - T-M5 build-mode gate: prunes disabled commands from the registry at boot.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-12-04 C-EDITOR-TAB-STRIP-DEFAULT: dispatch View Open Documents through the editor document-list event.
//   - 2026-11-23 v2.9.0 C-UPDATER-NET-BOUNDS T-002: the shared install
//     flow (START_BLOCK_INSTALL_SIGNED_UPDATE) carries named deadlines
//     through the plugin's own timeout seams — check({
//     timeout: UPDATER_CHECK_TIMEOUT_MS }) with 15000 ms (metadata-only
//     feed, per-request bound, rollback connect-deadline mirror) and
//     downloadAndInstall(undefined, { timeout:
//     UPDATER_DOWNLOAD_TIMEOUT_MS }) with 300000 ms (whole-request
//     bound; measured v2.8.2 artifacts 14.4 MB / 9.5 MB at ≈ 1 Mbit/s ≈
//     120 s — the ROLLBACK_FETCH_DEADLINE_SECS parity); a module-scope
//     single-flight guard (installInFlight) makes a second overlapping
//     invocation a localized refusal that invokes nothing and re-arms
//     after the live attempt settles; the progress toast names
//     update.version from the flow's own fresh re-check and
//     the stale snapshot's version field reaches no user-visible string; the terminal
//     failure surfaces exactly one localized notice
//     (updater.failureTitle/Body) with the raw error demoted to the
//     console marker (BLOCK_INSTALL_FAILED). F-008's renderer half
//     (single-flight) discharged; the m068 prepare_inner half lands in
//     the same change's Rust tasks.
//   - 2026-11-12 C-EXPORT-SETTINGS-SECTION: PDF/HTML commands dispatch current remembered options directly to Save.
//   - 2026-11-09 C-STABILIZE-SPLIT-DUAL-EDIT: Preserve the remembered focused split pane through a synchronous owner request; ordinary command timers stay unchanged.
//   - 2026-11-02 C-PAGE-WIDTH-TABLES T-010: the View › Page Width
//     commands (view.page-width.compact/standard/wide/full/custom) — the
//     R-13 menu surfacing. The four presets ride setPageWidthPreset (the
//     Page tab's default-tier write: per-document entry + host
//     announcement for titled documents, the global editorLineWidth for
//     untitled tabs); Custom… emits quick-settings:open so the panel
//     opens on its Page tab. No accelerators (the native menu claims
//     none for the submenu).
//   - 2026-10-30 FIX-021: view.standard-mode — the native View › Standard
//     View row and the palette route to the chip menu's one-click full
//     reset; the execute re-dispatches only the active flags through the
//     five shipped view.* toggles (no new ids, no new end states).
//   - 2026-10-28 C-UPDATER-ROLLBACK T-005: installSignedUpdate gains the
//     fail-closed prepare step — mt_rollback_prepare runs before the
//     plugin check/downloadAndInstall, and a prepare failure cancels the
//     update with a clear toast (an update is never applied without a
//     restorable snapshot); promotion of the staged snapshot to the live
//     set happens at the next boot (main.rs reconcile_at_boot), which
//     honors promote-only-after-success even across a crash between
//     install and relaunch. New help.rollback command (desktop builds
//     only) opens the rollback confirmation card via the autoUpdates
//     store.
//   - 2026-10-21 C-FIX-009-RECENTLY-CLOSED: new file.reopen-closed-tab
//     command (File › Reopen Closed Tab, Shift+Cmd/Ctrl+T) reopens the
//     newest closed-tab history entry through the
//     mt::editor-reopen-closed-tab bus event; empty history is a quiet
//     no-op.
//   - 2026-10-20 FIX-010: add the macOS-only view.command-palette
//     registry command and canonical Shift+Command+P display chord. The
//     command opens the existing root palette through its established bus
//     listener; app.vue owns the browser/global key fallback and the
//     native View menu owns the packaged accelerator.
//   - 2026-10-20 FIX-005/FIX-006: the paragraph commands gain their
//     canonical palette shortcuts — edit.duplicate ⇧⌘D (moved off ⇧⌘P,
//     which UC-025 reserves for the Command Palette),
//     edit.create-paragraph ⇧⌘N, edit.delete-paragraph ⇧⌘⌫ and
//     paragraph.heading-1..6 ⌘1..6 (visual-regression-plan 13C). The
//     desktop keydown layer lives in editor.vue
//     BLOCK_PARAGRAPH_SHORTCUTS; these arrays are the palette display
//     and must stay in sync with it (pinned by
//     tests/renderer/commands/paragraph-shortcuts.test.js).
//   - 2026-10-19 C-68 T-001: the view.diff-mode untitled pre-check calms
//     down — an info notice («Nothing to compare yet») instead of the old
//     warning that told the user to save first; diff mode is still never
//     entered for a pathname-less tab.
//   - 2026-10-19 C-66 T-002: the signed install half of file.check-update
//     is extracted into the exported installSignedUpdate (identical
//     behaviour: updater toast, downloadAndInstall, relaunch, up-to-date
//     fallback, «Update failed» catch) so the automatic-check notice
//     (store/autoUpdates INSTALL_UPDATE) runs the very same flow instead
//     of a copy; the manual command keeps its own feed pre-check and
//     never consults the C-66 skip key (that gate lives only in
//     store/autoUpdates; pinned by a source scan in
//     tests/renderer/commands/updater.test.js).
//   - 2026-10-18 C-61 T-002: ⌘P routes to editorStore.PRINT_DOCUMENT
//     which renders the print container with the remembered export
//     options and opens the native panel directly (no settings dialog).
//   - 2026-10-16 C-52 T-001: add file.open-from-clipboard (File › Open
//     from Clipboard, Alt+CmdOrCtrl+V — mirrors the native menu item
//     added in m009) routing to util/clipboardOpen.openFromClipboard.
//   - 2026-10-16 C-51 T-007: window.change-theme gains the Docs and macOS
//     family members (docs, docs-dark, macos, macos-dark); the native
//     View › Theme menu mirrors the same list (menu-consistency).
//   - 2026-10-15 C-40 T-004: add view.status-bar (View › Status Bar —
//     persisted statusBarVisibility toggle for the optional status bar),
//     view.lock-document (View › Lock Document / palette / tab context
//     menu — editorStore.TOGGLE_LOCK_DOCUMENT over the previewMode
//     read-only surface, sticky against click-to-exit), and
//     edit.copy-as-markdown (Edit menu / palette / tab context menu —
//     raw-Markdown clipboard write via the editor copyAsMarkdown
//     handler).
//     persisted statusBarVisibility toggle for the optional status bar)
//     and view.lock-document (View › Lock Document / palette / tab
//     context menu — editorStore.TOGGGLE_LOCK_DOCUMENT over the
//     previewMode read-only surface, sticky against click-to-exit).
//   - 2026-10-15 C-40 T-003: add view.outline — View › Outline toggles the
//     «On this page» outline rail through the persisted outlineRailVisible
//     preference (default on); the ⌘T/Ctrl+T heading jump list stays
//     edit.go-to-heading exactly as shipped in C-19.
//   - 2026-10-15 C-49 T-001: retire the palette percentage zoom (file.zoom /
//     file.zoom-0..11 removed; a stored `zoom` ≠ 1 is migrated once by
//     preferences.MIGRATE_LEGACY_ZOOM) and add the View-menu zoom trio
//     view.zoom-in / view.zoom-out / view.actual-size, routed to the same
//     preferences-store zoom actions as the ⌘+/⌘−/⌘0 keys in pages/app.vue.
//   - 2026-09-16 v2.1.10-beta: add edit.copy-as-html (C-3) — rich text/html clipboard via editor.vue copyAsHtmlRich handler.
//   - 2026-09-17 v2.1.11-beta: add edit.copy-as-plain-text (C-12) — markup-free plain-text clipboard via editor.vue copyAsPlainText handler.
//   - 2026-09-23 C-18: applyCapabilityGate no longer prunes file.export-file-pdf — PDF export is native (WKWebView print panel); exportPandoc stays informational.
//   - 2026-09-23 C-19: barrel-export HeadingSearchCommand (edit.go-to-heading, Cmd+T palette symbol search over the active document).
//   - 2026-08-07 v2.1.2-beta: remove the Terminal/Homebrew update branch and use the signed Tauri updater for every non-App-Store install.
//   - 2026-10-13 C-29: view.split-view (CmdOrCtrl+Alt+Backslash) toggles Split View for the current tab.
//   - 2026-10-14 M-031: view.diff-mode refuses untitled tabs with a notice instead of hiding the editor.
//   - 2026-10-14 C-32: edit.copy-as-structured-text emits copyAsStructuredText (plain text keeping bullets, link targets, table rows).
//   - 2026-10-15 C-41 T-001: window.change-theme gains Paper and Ink subcommands
//     (brand defaults); a manual theme pick now clears followSystemTheme so the
//     Auto resolution cannot override the explicit choice.
//   - 2026-10-15 C-41 T-003: window.change-theme gains the six new family
//     members (one-light, alucard, nord-light, kanagawa-lotus,
//     graphite-dark, ulysses-dark).
//   - 2026-10-15 C-41 T-002: window.change-theme drops the 13 retired theme
//     subcommands (kept family members only, 22 until the six C-41 T-003
//     members join); the native View › Theme menu mirrors the same list
//     (menu-consistency stays green).
//   - 2026-10-15 C-40 G-3: add help.guide — opens the localized Mark Guide as
//     a temporary untitled tab via the 'mt::open-guide' bus event.
//   - 2026-10-15 C-48 T-001: add help.whats-new (reopens the What's New
//     sheet via the whatsNewDialog bus event) and help.rate (App Store
//     write-review URL; applyCapabilityGate prunes it when the m048
//     `review` capability is off).
//   - 2026-10-15 C-48 review fix: help.rate opens the https App Store URL
//     (RATE_MARK_URL, ?action=write-review) — macappstore:// is outside the
//     MAS opener:default scope and was rejected — and catches the opener
//     rejection (BLOCK_OPEN_REVIEW_PAGE_FAILED); help.whats-new emits the
//     running version resolved through resolveWhatsNewVersion so a version
//     without content still opens the newest release notes.
//   - 2026-10-18 C-57: add help.support — opens SUPPORT_MARK_URL
//     (ko-fi.com/xronocode) through openExternal; applyCapabilityGate
//     prunes it when the m048 `support` capability is off (store builds
//     ship no donation surface).
// END_CHANGE_SUMMARY
//
// List of all static commands that are loaded into command center.
// step-8f: @electron/remote.getCurrentWindow removed. window.minimize
// and window.toggle-full-screen now route through mt::window-* IPCs
// (windowManager._listenForIpcMain).
import bus from '../bus'
import { delay, isOsx } from '@/util'
import { isUpdatable } from './utils'
import getCommandDescriptionById from './descriptions'
import { t } from '../i18n'
import { usePreferencesStore } from '../store/preferences'
import { getRunningVersion } from '../whatsNew/gate'
import { resolveWhatsNewVersion } from '../whatsNew/data'

export { default as FileEncodingCommand } from './fileEncoding'
export { default as LineEndingCommand } from './lineEnding'
export { default as QuickOpenCommand } from './quickOpen'
export { default as HeadingSearchCommand } from './headingSearch'
export { default as SpellcheckerLanguageCommand } from './spellcheckerLanguage'
export { default as TrailingNewlineCommand } from './trailingNewline'

export class RootCommand {
  constructor(subcommands = []) {
    this.id = '#'
    this.description = '#'
    this.subcommands = subcommands
    this.subcommandSelectedIndex = -1
  }

  async run() {}
  async unload() {}

  // Execute the command.
  async execute() {
    throw new Error('Root command.')
  }
}

const focusEditorAndExecute = (fn) => {
  const request = { handled: false, execute: fn }
  bus.emit('split:execute-command', request)
  if (request.handled) return
  setTimeout(() => bus.emit('editor-focus'), 10)
  setTimeout(() => fn(), 150)
}

// C-PAGE-WIDTH-TABLES T-010: the View › Page Width preset write path —
// the quick-settings Page tab's default-tier write, mirrored (pageTab
// persistAndApply): a titled document gains the per-document entry and
// the host applies it on the announcement; an untitled tab writes the
// global editorLineWidth (clearing the pipeline variable first, so the
// legacy writer owns the CSS custom property — exactly one writer).
const setPageWidthPreset = async (width) => {
  const { useEditorStore } = await import('@/store/editor')
  const { savePageWidth } = await import('@/util/pageWidthStore')
  const { clearAppliedEditorWidth } = await import('@/util/pageWidth')
  const editorStore = useEditorStore()
  const pathname = editorStore.currentFile && editorStore.currentFile.pathname
  if (pathname) {
    await savePageWidth(pathname, width)
    bus.emit('mt::document-page-state-changed', { pathname })
  } else {
    clearAppliedEditorWidth()
    await usePreferencesStore().SET_SINGLE_PREFERENCE({
      type: 'editorLineWidth',
      value: `${width.value}${width.unit}`
    })
  }
}

// C-15 T-M5: capability gate. applyCapabilityGate() removes commands whose
// backends are absent in app-store builds; it is invoked from
// bootstrap-ipc right after FETCH_BUILD_MODE and mutates the module-level
// `commands` array in place, so palette, menus and keybinding lookups all
// see the pruned set. Fail-open: without the call (shims/tests) everything
// stays registered.
export function applyCapabilityGate(caps) {
  const denied = []
  if (caps && caps.screenshot === false) denied.push('edit.screenshot')
  if (caps && caps.setDefaultHandler === false) denied.push('file.default-handler')
  // ASC 2.4.5(vii): store builds must not offer update checks anywhere.
  if (caps && caps.updater === false) denied.push('file.check-update')
  // C-48: Rate Mark… exists only where the review flow exists (App Store
  // build on macOS — m048 `review` flag); desktop prunes it.
  if (caps && caps.review === false) denied.push('help.rate')
  // C-57: Support Mark… exists only in desktop builds — store builds
  // ship no donation surface (m048 `support` flag).
  if (caps && caps.support === false) denied.push('help.support')
  if (!denied.length) return
  const drop = (list) => {
    for (let i = list.length - 1; i >= 0; i--) {
      const item = list[i]
      if (denied.includes(item.id)) {
        list.splice(i, 1)
        continue
      }
      if (Array.isArray(item.subcommands)) drop(item.subcommands)
    }
  }
  drop(commands)
}

// C-48 help.rate target — https so the MAS opener:default scope allows
// it; macOS routes apps.apple.com links to the App Store app.
export const RATE_MARK_URL = 'https://apps.apple.com/app/id6814590464?action=write-review'

// C-57 help.support target — the same Ko-fi page the README links
// (since 1315c198); https so the opener:default scope allows it.
export const SUPPORT_MARK_URL = 'https://ko-fi.com/xronocode'

const commands = [
  // --------------------------------------------------------------------------
  // File

  {
    id: 'file.new-tab',
    execute: async () => {
      bus.emit('mt::new-untitled-tab', { selected: true, markdown: '' })
    }
  },
  {
    id: 'file.new-window',
    execute: async () => {
      window.electron.ipcRenderer.send('mt::cmd-new-editor-window')
    }
  },
  {
    id: 'file.open-file',
    execute: async () => {
      window.electron.ipcRenderer.send('mt::cmd-open-file')
    }
  },
  {
    // C-MULTI-SOURCE-WORKSPACE: File › Add Folder… (⌘⇧O / Ctrl+Shift+O) —
    // explicit additive open: picker result appends a workspace root.
    // Replaces the retired overloaded file.open-folder command.
    id: 'file.add-folder',
    execute: async () => {
      const { useProjectStore } = await import('../store/project')
      const projectStore = useProjectStore()
      await projectStore.ASK_FOR_OPEN_PROJECT('add')
    }
  },
  {
    // C-MULTI-SOURCE-WORKSPACE: File › Replace Workspace… — explicit
    // replace: picker result replaces the root set (dirty-guarded; tabs
    // under removed roots close after a save/close confirmation).
    id: 'file.replace-workspace',
    execute: async () => {
      const { useProjectStore } = await import('../store/project')
      const projectStore = useProjectStore()
      await projectStore.ASK_FOR_OPEN_PROJECT('replace')
    }
  },
  {
    // C-52 R-1: File › Open from Clipboard (⌥⌘V / Ctrl+Alt+V). A folder
    // opens as the workspace (replace), a Markdown file opens in a tab,
    // anything else notifies. The welcome screen's plain ⌘V shares the
    // resolver through util/clipboardOpen; ⌘V inside a document never
    // reaches here (D-3 — the editor's paste is untouched).
    id: 'file.open-from-clipboard',
    shortcut: ['Alt', isOsx ? 'Cmd' : 'Ctrl', 'V'],
    execute: async () => {
      const { openFromClipboard } = await import('../util/clipboardOpen')
      await openFromClipboard()
    }
  },
  {
    id: 'file.save',
    execute: async () => {
      bus.emit('mt::editor-ask-file-save')
    }
  },
  {
    id: 'file.save-as',
    execute: async () => {
      bus.emit('mt::editor-ask-file-save-as')
    }
  },
  {
    id: 'file.save-all',
    execute: async () => {
      bus.emit('mt::editor-ask-file-save-all')
    }
  },
  {
    id: 'file.line-ending-lf',
    execute: async () => {
      bus.emit('mt::set-line-ending', 'lf')
    }
  },
  {
    id: 'file.line-ending-crlf',
    execute: async () => {
      bus.emit('mt::set-line-ending', 'crlf')
    }
  },
  {
    // C-61 R-1: ⌘P goes straight to the system print panel — no
    // export-settings dialog. PRINT_DOCUMENT renders the print container
    // with the last-used export options (defaults on first use) and emits
    // the same bus 'export' pipeline; editor.vue opens mt_print_webview.
    id: 'file.print',
    execute: async () => {
      const { useEditorStore } = await import('../store/editor')
      useEditorStore().PRINT_DOCUMENT()
    }
  },
  {
    id: 'file.share',
    execute: async () => {
      const { useEditorStore } = await import('../store/editor')
      const editor = useEditorStore()
      const path = editor.currentFile?.pathname
      if (!path) return
      const { invoke } = await import('@tauri-apps/api/core')
      await invoke('mt_share_file', { path })
    }
  },
  {
    id: 'file.close-tab',
    execute: async () => {
      bus.emit('mt::editor-close-tab', null)
    }
  },
  {
    // C-FIX-009-RECENTLY-CLOSED: File › Reopen Closed Tab (Shift+Cmd/Ctrl+T)
    // — reopens the newest closed-tab history entry; empty history is a
    // quiet no-op. The store listener (LISTEN_FOR_REOPEN_CLOSED) owns the
    // semantics; an empty history never steals the chord.
    id: 'file.reopen-closed-tab',
    execute: async () => {
      bus.emit('mt::editor-reopen-closed-tab', null)
    }
  },
  {
    // Direct Window API. Lifecycle handler in m001_save_close
    // intercepts CloseRequested for the dirty-tab dialog before
    // destroy.
    id: 'file.close-window',
    execute: async () => {
      const { getCurrentWindow } = await import('@tauri-apps/api/window')
      await getCurrentWindow().close()
    }
  },

  {
    id: 'file.toggle-auto-save',
    execute: async () => {
      window.electron.ipcRenderer.send('mt::cmd-toggle-autosave')
    }
  },
  {
    id: 'file.move-file',
    execute: async () => {
      bus.emit('mt::editor-move-file', null)
    }
  },
  {
    id: 'file.rename-file',
    execute: async () => {
      await delay(50)
      bus.emit('mt::editor-rename-file', null)
    }
  },
  {
    id: 'file.import-file',
    execute: async () => {
      window.electron.ipcRenderer.send('mt::cmd-import-file')
    }
  },
  {
    id: 'file.export-file',
    subcommands: [
      {
        id: 'file.export-file-html',
        description: 'Export as HTML',
        execute: async () => {
          await delay(50)
          const { useEditorStore } = await import('../store/editor')
          useEditorStore().EXPORT_DOCUMENT('styledHtml')
        }
      },
      {
        id: 'file.export-file-pdf',
        description: 'Export as PDF',
        execute: async () => {
          await delay(50)
          const { useEditorStore } = await import('../store/editor')
          useEditorStore().EXPORT_DOCUMENT('pdf')
        }
      },
      {
        // Retain the Word compatibility action; every format now captures
        // its remembered settings before entering the same export pipeline.
        id: 'file.export-file-docx',
        description: 'Export as Word',
        execute: async () => {
          const { useEditorStore } = await import('../store/editor')
          useEditorStore().EXPORT_DOCX_DOCUMENT()
        }
      }
    ]
  },

  // --------------------------------------------------------------------------
  // Edit

  {
    id: 'edit.select-all',
    execute: async () => {
      bus.emit('selectAll')
    }
  },
  {
    id: 'edit.undo',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('undo', 'undo'))
    }
  },
  {
    id: 'edit.redo',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('redo', 'redo'))
    }
  },
  {
    // FIX-005: ⇧⌘D is the canonical duplicate chord (visual-regression-
    // plan 13C.1); the desktop keydown layer (editor.vue
    // BLOCK_PARAGRAPH_SHORTCUTS) dispatches it and the paragraph front
    // menu displays it. ⇧⌘P stays reserved for the Command Palette.
    id: 'edit.duplicate',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', 'Shift', 'D'],
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('duplicate', 'duplicate'))
    }
  },
  {
    id: 'edit.create-paragraph',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', 'Shift', 'N'],
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('createParagraph', 'createParagraph'))
    }
  },
  {
    id: 'edit.delete-paragraph',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', 'Shift', 'Backspace'],
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('deleteParagraph', 'deleteParagraph'))
    }
  },
  {
    id: 'edit.find',
    execute: async () => {
      await delay(150)
      bus.emit('find', 'find')
    }
  },
  {
    id: 'edit.find-next',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', 'G'],
    execute: async () => {
      bus.emit('findNext')
    }
  },
  {
    id: 'edit.find-previous',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', 'Shift', 'G'],
    execute: async () => {
      bus.emit('findPrev')
    }
  },
  {
    id: 'edit.replace',
    execute: async () => {
      await delay(150)
      bus.emit('replace', 'replace')
    }
  },
  {
    id: 'edit.find-in-folder',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', 'Shift', 'F'],
    execute: async () => {
      bus.emit('projectSearch')
    }
  },
  {
    // C-19: heading symbol search over the active document (VS Code's
    // Cmd+T workspace-symbol binding). The palette command object is
    // constructed on demand — importing the editor store statically here
    // would create a require cycle (store/editor imports this registry).
    id: 'edit.go-to-heading',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', 'T'],
    execute: async () => {
      const { useEditorStore } = await import('../store/editor')
      const { default: HeadingSearchCommand } = await import('./headingSearch')
      bus.emit('show-command-palette', new HeadingSearchCommand({ editor: useEditorStore() }))
    }
  },
  {
    // C-17: canonicalize the document (whitespace, blank lines, setext→ATX,
    // heading cascade); one undo restores the original. Cmd/Ctrl+Shift+F is
    // taken by find-in-folder, so this mirrors the VS Code Shift+Alt+F.
    id: 'edit.format-document',
    shortcut: ['Shift', 'Alt', 'F'],
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('formatDocument'))
    }
  },
  {
    // Rich clipboard write (text/html + text/plain) handled by
    // editor.vue handleCopyAsHtml — see C-3. Native write path needs
    // no webview user gesture, unlike muya's execCommand transport.
    id: 'edit.copy-as-html',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('copyAsHtmlRich'))
    }
  },

  {
    // editor.vue handleCopyAsPlainText — see C-12. Renders through the
    // same marked+DOMPurify pipeline as C-3 and writes markup-free
    // plain text.
    id: 'edit.copy-as-plain-text',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('copyAsPlainText'))
    }
  },

  {
    // editor.vue handleCopyAsStructuredText — see C-32. Same pipeline as
    // C-12, but keeps paragraphs, bullets, link targets and table rows.
    id: 'edit.copy-as-structured-text',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('copyAsStructuredText'))
    }
  },

  {
    // editor.vue handleCopyAsMarkdown (C-40 T-004) — the raw-Markdown
    // flavor of R-2's copy-document tools: selection when text is
    // selected, whole document otherwise.
    id: 'edit.copy-as-markdown',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('copyAsMarkdown'))
    }
  },

  // --------------------------------------------------------------------------
  // Paragraph
  // FIX-006: ⌘1–6 apply Heading 1–6 through the desktop keydown layer
  // (editor.vue BLOCK_PARAGRAPH_SHORTCUTS); the palette mirrors the same
  // chords next to each command (UC-025).

  {
    id: 'paragraph.heading-1',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', '1'],
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'heading 1'))
    }
  },
  {
    id: 'paragraph.heading-2',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', '2'],
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'heading 2'))
    }
  },
  {
    id: 'paragraph.heading-3',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', '3'],
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'heading 3'))
    }
  },
  {
    id: 'paragraph.heading-4',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', '4'],
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'heading 4'))
    }
  },
  {
    id: 'paragraph.heading-5',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', '5'],
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'heading 5'))
    }
  },
  {
    id: 'paragraph.heading-6',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', '6'],
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'heading 6'))
    }
  },
  {
    id: 'paragraph.upgrade-heading',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'upgrade heading'))
    }
  },
  {
    id: 'paragraph.degrade-heading',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'degrade heading'))
    }
  },
  {
    id: 'paragraph.table',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'table'))
    }
  },
  {
    id: 'paragraph.code-fence',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'pre'))
    }
  },
  {
    id: 'paragraph.quote-block',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'blockquote'))
    }
  },
  {
    id: 'paragraph.math-formula',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'mathblock'))
    }
  },
  {
    id: 'paragraph.html-block',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'html'))
    }
  },
  {
    id: 'paragraph.order-list',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'ol-bullet'))
    }
  },
  {
    id: 'paragraph.bullet-list',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'ul-bullet'))
    }
  },
  {
    id: 'paragraph.task-list',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'ul-task'))
    }
  },
  {
    id: 'paragraph.loose-list-item',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'loose-list-item'))
    }
  },
  {
    id: 'paragraph.paragraph',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'paragraph'))
    }
  },
  {
    id: 'paragraph.reset-paragraph',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'reset-to-paragraph'))
    }
  },
  {
    id: 'paragraph.horizontal-line',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'hr'))
    }
  },
  {
    id: 'paragraph.front-matter',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('paragraph', 'front-matter'))
    }
  },

  // --------------------------------------------------------------------------
  // Format

  // NOTE: Focus editor to restore selection and try to apply the commmand.

  {
    id: 'format.strong',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('format', 'strong'))
    }
  },
  {
    id: 'format.emphasis',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('format', 'em'))
    }
  },
  {
    id: 'format.underline',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('format', 'u'))
    }
  },
  {
    id: 'format.highlight',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('format', 'mark'))
    }
  },
  {
    id: 'format.superscript',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('format', 'sup'))
    }
  },
  {
    id: 'format.subscript',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('format', 'sub'))
    }
  },
  {
    id: 'format.inline-code',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('format', 'inline_code'))
    }
  },
  {
    id: 'format.inline-math',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('format', 'inline_math'))
    }
  },
  {
    id: 'format.strike',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('format', 'del'))
    }
  },
  {
    id: 'format.hyperlink',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('format', 'link'))
    }
  },
  {
    id: 'format.image',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('format', 'image'))
    }
  },
  {
    id: 'format.clear-format',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('format', 'clear'))
    }
  },

  // --------------------------------------------------------------------------
  // Window

  // Window-management commands call @tauri-apps/api/window directly —
  // no backend wrapper required. Single source of truth (Tauri Window
  // API) for state queries + mutations.
  {
    id: 'window.minimize',
    execute: async () => {
      const { getCurrentWindow } = await import('@tauri-apps/api/window')
      await getCurrentWindow().minimize()
    }
  },
  {
    id: 'window.toggle-always-on-top',
    execute: async () => {
      const { getCurrentWindow } = await import('@tauri-apps/api/window')
      const win = getCurrentWindow()
      const current = await win.isAlwaysOnTop()
      await win.setAlwaysOnTop(!current)
    }
  },
  {
    id: 'window.toggle-full-screen',
    execute: async () => {
      const { getCurrentWindow } = await import('@tauri-apps/api/window')
      const win = getCurrentWindow()
      const current = await win.isFullscreen()
      await win.setFullscreen(!current)
    }
  },

  // --------------------------------------------------------------------------
  // Window

  {
    id: 'window.change-theme',
    subcommands: [
      // C-41 T-002: the palette lists the kept family members only — the
      // 13 retired ids (light, dark, material-dark, rose-pine-moon,
      // tokyo-night-storm, ayu-mirage, monokai-pro, nightfox, palenight,
      // horizon-dark, synthwave-84, cyberdream, oxocarbon-dark) are gone;
      // stored values migrate via util/themeMigration.js. Selecting any
      // theme manually still leaves Auto mode so the followSystemTheme
      // resolution cannot override the explicit pick.
      // C-41 T-003: six new family members (one-light, alucard, nord-light,
      // kanagawa-lotus, graphite-dark, ulysses-dark).
      // C-51 T-007: the Docs and macOS family members.
      // C-GITHUB-THEME: the Primer family members.
      { id: 'window.change-theme-paper', description: 'Paper', value: 'paper' },
      { id: 'window.change-theme-ink', description: 'Ink', value: 'ink' },
      { id: 'window.change-theme-docs', description: 'Docs', value: 'docs' },
      { id: 'window.change-theme-docs-dark', description: 'Docs Dark', value: 'docs-dark' },
      { id: 'window.change-theme-macos', description: 'macOS', value: 'macos' },
      { id: 'window.change-theme-macos-dark', description: 'macOS Dark', value: 'macos-dark' },
      { id: 'window.change-theme-github', description: 'GitHub', value: 'github' },
      { id: 'window.change-theme-github-dark', description: 'GitHub Dark', value: 'github-dark' },
      { id: 'window.change-theme-graphite', description: 'Graphite', value: 'graphite' },
      { id: 'window.change-theme-graphite-dark', description: 'Graphite Dark', value: 'graphite-dark' },
      { id: 'window.change-theme-ulysses', description: 'Ulysses', value: 'ulysses' },
      { id: 'window.change-theme-ulysses-dark', description: 'Ulysses Dark', value: 'ulysses-dark' },
      { id: 'window.change-theme-alucard', description: 'Alucard', value: 'alucard' },
      { id: 'window.change-theme-ayu-light', description: 'Ayu Light', value: 'ayu-light' },
      { id: 'window.change-theme-catppuccin-latte', description: 'Catppuccin Latte', value: 'catppuccin-latte' },
      { id: 'window.change-theme-everforest-light', description: 'Everforest Light', value: 'everforest-light' },
      { id: 'window.change-theme-gruvbox-light', description: 'Gruvbox Light', value: 'gruvbox-light' },
      { id: 'window.change-theme-kanagawa-lotus', description: 'Kanagawa Lotus', value: 'kanagawa-lotus' },
      { id: 'window.change-theme-nord-light', description: 'Nord Light', value: 'nord-light' },
      { id: 'window.change-theme-one-light', description: 'One Light', value: 'one-light' },
      { id: 'window.change-theme-rose-pine-dawn', description: 'Rosé Pine Dawn', value: 'rose-pine-dawn' },
      { id: 'window.change-theme-solarized-light', description: 'Solarized Light', value: 'solarized-light' },
      { id: 'window.change-theme-tokyo-night-light', description: 'Tokyo Night Light', value: 'tokyo-night-light' },
      { id: 'window.change-theme-one-dark', description: 'One Dark', value: 'one-dark' },
      { id: 'window.change-theme-ayu-dark', description: 'Ayu Dark', value: 'ayu-dark' },
      { id: 'window.change-theme-catppuccin-mocha', description: 'Catppuccin Mocha', value: 'catppuccin-mocha' },
      { id: 'window.change-theme-dracula', description: 'Dracula', value: 'dracula' },
      { id: 'window.change-theme-everforest-dark', description: 'Everforest Dark', value: 'everforest-dark' },
      { id: 'window.change-theme-gruvbox-dark', description: 'Gruvbox Dark', value: 'gruvbox-dark' },
      { id: 'window.change-theme-kanagawa', description: 'Kanagawa', value: 'kanagawa' },
      { id: 'window.change-theme-nord', description: 'Nord', value: 'nord' },
      { id: 'window.change-theme-rose-pine', description: 'Rosé Pine', value: 'rose-pine' },
      { id: 'window.change-theme-solarized-dark', description: 'Solarized Dark', value: 'solarized-dark' },
      { id: 'window.change-theme-tokyo-night', description: 'Tokyo Night', value: 'tokyo-night' }
    ],
    executeSubcommand: async (_, theme) => {
      const store = usePreferencesStore()
      // C-41 T-001: a manual theme pick is a manual mode — leave Auto.
      if (store.followSystemTheme) {
        store.SET_SINGLE_PREFERENCE({ type: 'followSystemTheme', value: false })
      }
      store.SET_SINGLE_PREFERENCE({ type: 'theme', value: theme })
    }
  },

  // --------------------------------------------------------------------------
  // View

  {
    id: 'view.open-documents',
    execute: async () => bus.emit('mt::open-documents')
  },

  ...(isOsx ? [{
    // FIX-010 / UC-025: one root-palette command for the native menu,
    // global key route and command registry. A missing payload tells the
    // palette component to use commandCenterStore.rootCommand.
    id: 'view.command-palette',
    shortcut: ['Cmd', 'Shift', 'P'],
    execute: async () => {
      bus.emit('show-command-palette')
    }
  }] : []),

  {
    // C-NOTIFICATION-SYSTEM R-6: the session history surface — palette-only
    // entry point (owner decision 2026-10-23; a title-bar bell stays a
    // future candidate).
    id: 'view.notifications-history',
    execute: async () => {
      bus.emit('show-notifications-history')
    }
  },

  {
    // FIX-021: Standard View — the native View menu's route to the chip
    // menu's one-click Standard full reset (C-TITLEBAR-MODE-CHIPS owner
    // amendment of 2026-10-27): return the view to Standard and turn both
    // writing modes off. Reuses the five shipped toggles — no new ids, no
    // new end states; each toggle re-reads its own live flag, so only the
    // active ones fire.
    id: 'view.standard-mode',
    execute: async () => {
      const { useEditorStore } = await import('@/store/editor')
      const editor = useEditorStore()
      const tab = editor.currentFile
      if (!tab || !tab.id) return
      const preferencesStore = usePreferencesStore()
      const active = []
      if (tab.diffMode) active.push('view.diff-mode')
      if (tab.splitView) active.push('view.split-view')
      if (preferencesStore.sourceCode) active.push('view.source-code-mode')
      if (preferencesStore.typewriter) active.push('view.typewriter-mode')
      if (preferencesStore.focus) active.push('view.focus-mode')
      for (const id of active) {
        const cmd = commands.find((c) => c.id === id)
        if (cmd) await cmd.execute()
      }
    }
  },
  {
    id: 'view.source-code-mode',
    execute: async () => {
      bus.emit('view:toggle-view-entry', 'sourceCode')
    }
  },
  {
    id: 'view.diff-mode',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', 'D'],
    execute: async () => {
      const { useEditorStore } = await import('@/store/editor')
      const editor = useEditorStore()
      const tab = editor.currentFile
      if (tab && tab.id && !tab.diffMode && !tab.pathname) {
        // C-68 R-3 (corner-5): an untitled tab has nothing to compare —
        // never enter diff mode, and say it calmly (info, not a warning
        // about missing baselines).
        const [{ default: notice }, { t }] = await Promise.all([
          import('@/services/notification'),
          import('@/i18n')
        ])
        notice.notify({
          title: t('diffView.unavailable'),
          message: t('diffView.nothingToCompare'),
          type: 'info'
        })
        return
      }
      if (tab && tab.id) {
        tab.diffMode = !tab.diffMode
        console.error(`[editor][diff][BLOCK_DIFF_TOGGLED state=${tab.diffMode ? 'on' : 'off'}]`)
      }
    }
  },
  {
    // C-29: Split View for the current tab only (state lives on the tab).
    id: 'view.split-view',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', 'Alt', '\\'],
    execute: async () => {
      const { useEditorStore } = await import('@/store/editor')
      const editor = useEditorStore()
      const tab = editor.currentFile
      if (tab && tab.id) {
        tab.splitView = !tab.splitView
        console.debug(`[editor][split][BLOCK_SPLIT_TOGGLED state=${tab.splitView ? 'on' : 'off'}]`)
      }
    }
  },
  {
    id: 'view.typewriter-mode',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('view:toggle-view-entry', 'typewriter'))
    }
  },
  {
    id: 'view.focus-mode',
    execute: async () => {
      focusEditorAndExecute(() => bus.emit('view:toggle-view-entry', 'focus'))
    }
  },
  {
    id: 'view.toggle-sidebar',
    execute: async () => {
      bus.emit('view:toggle-layout-entry', 'showSideBar')
    }
  },
  {
    id: 'view.toggle-tabbar',
    execute: async () => {
      bus.emit('view:toggle-layout-entry', 'showTabBar')
    }
  },
  {
    // C-40 T-003: View › Outline toggles the «On this page» outline rail
    // (persisted outlineRailVisible preference, default on). The rail
    // itself additionally self-hides below 1000 px of editor width, in
    // source/split/diff modes, and on documents with fewer than 3 h1–h3
    // headings. ⌘T (Ctrl+T) stays Go-to-Heading (edit.go-to-heading) —
    // the jump list, not this toggle.
    id: 'view.outline',
    execute: async () => {
      const preferencesStore = usePreferencesStore()
      await preferencesStore.SET_SINGLE_PREFERENCE({
        type: 'outlineRailVisible',
        value: !preferencesStore.outlineRailVisible
      })
    }
  },
  {
    // C-40 T-004: View › Status Bar toggles the optional status bar
    // (persisted statusBarVisibility preference; default off on macOS,
    // on elsewhere — Settings › Appearance › Window and panels mirrors
    // the switch).
    id: 'view.status-bar',
    execute: async () => {
      const preferencesStore = usePreferencesStore()
      await preferencesStore.SET_SINGLE_PREFERENCE({
        type: 'statusBarVisibility',
        value: !preferencesStore.statusBarVisibility
      })
    }
  },
  {
    // C-40 T-004: View › Lock Document toggles the per-tab read-only lock
    // (editorStore.TOGGLE_LOCK_DOCUMENT — the same previewMode reading
    // surface Finder-opened files use, made sticky against the
    // click-to-exit gesture). Also the palette + tab context menu path.
    id: 'view.lock-document',
    execute: async () => {
      const { useEditorStore } = await import('../store/editor')
      useEditorStore().TOGGLE_LOCK_DOCUMENT()
    }
  },
  {
    // C-17: markdownlint-subset problems overlay (click-to-jump list).
    id: 'view.problems',
    execute: async () => {
      bus.emit('problems')
    }
  },
  {
    // C-17: enable/disable validation; off clears the recomputation gate.
    id: 'view.toggle-markdown-lint',
    execute: async () => {
      const preferencesStore = usePreferencesStore()
      await preferencesStore.SET_SINGLE_PREFERENCE({
        type: 'markdownLint',
        value: !preferencesStore.markdownLint
      })
    }
  },

  {
    // C-49: unified zoom. The three View-menu items dispatch here via the
    // menu-bridge; they run the exact same store actions as the ⌘+/⌘−/⌘0
    // keydown and Ctrl+wheel handlers in pages/app.vue. The native menu
    // claims the accelerators before the webview sees the keys, so the two
    // paths never double-apply (same pairing as view.split-view).
    id: 'view.zoom-in',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', '='],
    execute: async () => {
      usePreferencesStore().ZOOM_STEP(1)
    }
  },
  {
    id: 'view.zoom-out',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', '-'],
    execute: async () => {
      usePreferencesStore().ZOOM_STEP(-1)
    }
  },
  {
    // ⌘0 "Actual Size" — restores the persisted baseFontSize (the
    // Settings size), never a hard 16.
    id: 'view.actual-size',
    shortcut: [isOsx ? 'Cmd' : 'Ctrl', '0'],
    execute: async () => {
      usePreferencesStore().ZOOM_ACTUAL_SIZE()
    }
  },

  {
    // C-PAGE-WIDTH-TABLES T-010 (spec R-13): the View › Page Width
    // presets — the same write path the quick-settings Page tab uses on
    // its default tier: a titled document gains the per-document entry
    // (util/pageWidthStore.savePageWidth) and the editor host applies it
    // on the mt::document-page-state-changed announcement; an untitled
    // tab writes the global editorLineWidth preference (the shipped
    // watcher applies it; F4 — untitled documents never gain a store
    // entry). Checkmarks follow the effective value through
    // util/menuChecks.js. view.page-width.custom opens the panel.
    id: 'view.page-width.compact',
    execute: async () => {
      await setPageWidthPreset({ value: 60, unit: 'ch' })
    }
  },
  {
    id: 'view.page-width.standard',
    execute: async () => {
      await setPageWidthPreset({ value: 80, unit: 'ch' })
    }
  },
  {
    id: 'view.page-width.wide',
    execute: async () => {
      await setPageWidthPreset({ value: 110, unit: 'ch' })
    }
  },
  {
    id: 'view.page-width.full',
    execute: async () => {
      await setPageWidthPreset({ value: 100, unit: '%' })
    }
  },
  {
    id: 'view.page-width.custom',
    execute: async () => {
      bus.emit('quick-settings:open', { tab: 'page' })
    }
  },

  {
    id: 'view.text-direction',
    subcommands: [
      {
        id: 'view.text-direction-ltr',
        description: 'Left to Right',
        value: 'ltr'
      },
      {
        id: 'view.text-direction-rtl',
        description: 'Right to Left',
        value: 'rtl'
      }
    ],
    executeSubcommand: async (_, value) => {
      // Same canonical preferenceStore broadcast path as theme switch.
      usePreferencesStore().SET_SINGLE_PREFERENCE({ type: 'textDirection', value })
    }
  },

  // --------------------------------------------------------------------------
  // Mark

  {
    id: 'file.preferences',
    execute: async () => {
      window.electron.ipcRenderer.send('mt::open-setting-window')
    }
  },
  {
    // C-MULTI-SOURCE-WORKSPACE fix wave: quit runs the dirty-tab guard
    // (editorStore.QUIT_APP) — Save & Quit / Don't Save / stay — and only
    // then calls mt_app_quit. The old comment claimed CloseRequested
    // fires per window before app.exit; empirically it does NOT (probe
    // 2026-10-22: zero lifecycle markers, instant exit), so a direct
    // invoke here silently dropped unsaved changes.
    id: 'file.quit',
    execute: async () => {
      const { useEditorStore } = await import('@/store/editor')
      await useEditorStore().QUIT_APP()
    }
  },
  {
    id: 'about',
    execute: async () => {
      bus.emit('aboutDialog')
    }
  },
  {
    id: 'docs.user-guide',
    execute: async () => {
      window.electron.shell.openExternal(
        'https://github.com/xronocode/mark'
      )
    }
  },
  {
    // C-40 G-3: open the localized Mark Guide as a temporary untitled tab
    // (Help › Mark Guide, command palette). The guide never touches disk
    // unless the user chooses Save As; the prompt block inside it carries
    // the OS-correct open command via util/agentPrompt.js.
    id: 'help.guide',
    execute: async () => {
      bus.emit('mt::open-guide', {})
    }
  },
  {
    id: 'docs.markdown-syntax',
    execute: async () => {
      window.electron.shell.openExternal(
        'https://github.com/xronocode/mark/blob/main/docs/MARKDOWN_SYNTAX.md'
      )
    }
  },
  {
    // C-48: Help › What's New reopens the sheet any time (the same
    // component the startup gate shows once after an update).
    id: 'help.whats-new',
    execute: async () => {
      // A build without its own entry (patch with no notes, dev build)
      // falls back to the newest release that has content.
      bus.emit('whatsNewDialog', { version: resolveWhatsNewVersion(getRunningVersion()) })
    }
  },
  {
    // C-48: App Store build only (capability-gated below + cfg-gated in
    // m009) — opens the App Store write-a-review page via the opener.
    // https (not macappstore://): capabilities/mas.json grants only
    // opener:default (http/https/mailto/tel); macOS hands the
    // apps.apple.com link to the App Store app.
    id: 'help.rate',
    execute: async () => {
      await Promise.resolve(window.electron.shell.openExternal(RATE_MARK_URL)).catch((e) => {
        console.error('[commands][help.rate][BLOCK_OPEN_REVIEW_PAGE_FAILED]', e)
      })
    }
  },
  {
    // C-57: Help › Support Mark… (desktop builds only — capability-gated
    // above + cfg-gated in m009) opens the Ko-fi page in the browser.
    id: 'help.support',
    execute: async () => {
      await Promise.resolve(window.electron.shell.openExternal(SUPPORT_MARK_URL)).catch((e) => {
        console.error('[commands][help.support][BLOCK_OPEN_SUPPORT_PAGE_FAILED]', e)
      })
    }
  },

  // --------------------------------------------------------------------------
  // Misc

  {
    id: 'tabs.cycleForward',
    execute: async () => {
      bus.emit('mt::tabs-cycle-right')
    }
  },
  {
    id: 'tabs.cycleBackward',
    execute: async () => {
      bus.emit('mt::tabs-cycle-left')
    }
  }
]

// --------------------------------------------------------------------------
// etc

// START_BLOCK_INSTALL_SIGNED_UPDATE
// C-66: the single signed install flow shared by the manual
// file.check-update command and the automatic-check notice
// (store/autoUpdates INSTALL_UPDATE). `status` is a fresh
// mt_updater_check answer; the flow still re-checks before installing
// and every user-visible version string is derived from that fresh
// re-check (C-UPDATER-NET-BOUNDS R-6) — the queued snapshot's
// latestVersion never reaches a toast.
// C-UPDATER-NET-BOUNDS R-1: the check deadline travels through the
// plugin's own CheckOptions seam (a per-request bound over a
// metadata-only latest.json feed — well under 10 KB). Two endpoints
// make the honest worst sweep ≈ 30 s, which the 24 h-throttled launch
// check tolerates and the manual command turns into bounded feedback;
// the value mirrors the zone's rollback connect deadline
// (ROLLBACK_CONNECT_TIMEOUT_SECS = 10, m068_rollback.rs).
const UPDATER_CHECK_TIMEOUT_MS = 15_000
// C-UPDATER-NET-BOUNDS R-2: the download deadline is the plugin's
// whole-request bound (connect + response metadata + body). Measured against the
// shipped v2.8.2 artifacts (2026-11-23, GitHub release assets):
// Mark_2.8.2_aarch64.app.tar.gz = 15,050,816 B (14.4 MB),
// Mark_2.8.2_x64-setup.exe = 9,940,828 B (9.5 MB) — at ≈ 1 Mbit/s the
// worst artifact needs ≈ 120 s, so 300 s covers slow-but-progressing
// links without false-failing (parity with the rollback fetch deadline
// ROLLBACK_FETCH_DEADLINE_SECS = 300, m068_rollback.rs, plus headroom
// for artifact growth).
const UPDATER_DOWNLOAD_TIMEOUT_MS = 300_000
// C-UPDATER-NET-BOUNDS R-3: module-scope single-flight guard. Both
// entries (file.check-update and the notice's INSTALL_UPDATE) converge
// on installSignedUpdate in this JS context, so one live promise
// serializes them: a second overlapping invocation refuses with the
// localized in-progress notice, invokes nothing, and the guard clears
// when the live attempt settles so a retry works as before. The
// Settings window is a separate webview context with its own module
// instance — cross-context overlap stays the recorded escalation path
// (a Rust-level choke point, only if it ever matters).
let installInFlight = null
export const installSignedUpdate = async (status) => {
  const notice = (await import('../services/notification')).default
  if (installInFlight) {
    console.warn('[commands][install][BLOCK_INSTALL_IN_PROGRESS]')
    notice.notify({
      title: t('updater.inProgressTitle'),
      message: t('updater.inProgressBody'),
      type: 'warning'
    })
    return
  }
  installInFlight = (async () => {
    try {
      // C-UPDATER-ROLLBACK: fail-closed prepare — snapshot the running
      // version BEFORE anything downloads. A prepare failure cancels the
      // update (the running version is untouched); the staged set is
      // promoted to the live set only after the update is applied (boot
      // reconciliation in main.rs), so a failed download never destroys
      // the previous escape hatch.
      const { invoke } = await import('@tauri-apps/api/core')
      try {
        await invoke('mt_rollback_prepare')
      } catch (e) {
        notice.notify({
          title: 'Update cancelled',
          message: `Could not prepare a rollback snapshot: ${String(e)}`,
          type: 'warning'
        })
        return
      }
      const { check } = await import('@tauri-apps/plugin-updater')
      const update = await check({ timeout: UPDATER_CHECK_TIMEOUT_MS })
      if (update) {
        notice.notify({
          title: `Updating to Mark ${update.version}…`,
          type: 'info'
        })
        await update.downloadAndInstall(undefined, { timeout: UPDATER_DOWNLOAD_TIMEOUT_MS })
        const { relaunch } = await import('@tauri-apps/plugin-process')
        await relaunch()
      } else {
        notice.notify({
          title: `Mark ${status.currentVersion} is up to date`,
          type: 'info'
        })
      }
    } catch (e) {
      // C-UPDATER-NET-BOUNDS R-4: one localized failure notice; the raw
      // error stays console-only (the C-RENDER-REVIEW-FIXES voice) — a
      // deadline exhaustion is a real failure, never «is up to date».
      console.error('[commands][install][BLOCK_INSTALL_FAILED]', e)
      notice.notify({
        title: t('updater.failureTitle'),
        message: t('updater.failureBody'),
        type: 'warning'
      })
    } finally {
      installInFlight = null
    }
  })()
  await installInFlight
}
// END_BLOCK_INSTALL_SIGNED_UPDATE

if (isUpdatable()) {
  // Guard audit f-005: module-scope single-flight for the check, the
  // installInFlight precedent below. Rapid re-invocations of the command
  // ride the live check instead of starting a second concurrent
  // mt_updater_check round-trip; the shared outcome notifies once and the
  // guard clears when the check settles so a later retry works as before.
  let checkUpdateInFlight = null
  commands.push({
    id: 'file.check-update',
    execute: async () => {
      if (checkUpdateInFlight) {
        console.warn('[commands][check-update][BLOCK_CHECK_IN_PROGRESS]')
        return checkUpdateInFlight
      }
      checkUpdateInFlight = (async () => {
        const { invoke } = await import('@tauri-apps/api/core')
        const notice = (await import('../services/notification')).default
        try {
          const status = await invoke('mt_updater_check')
          if (!status.available) {
            if (status.statusNote) {
              notice.notify({ title: status.statusNote, type: 'warning' })
            } else {
              notice.notify({
                title: `Mark ${status.currentVersion} is up to date`,
                type: 'info'
              })
            }
            return
          }
          await installSignedUpdate(status)
        } catch (e) {
          notice.notify({ title: 'Update failed', message: String(e), type: 'warning' })
        } finally {
          checkUpdateInFlight = null
        }
      })()
      return checkUpdateInFlight
    }
  })
}

// C-UPDATER-ROLLBACK: opens the rollback confirmation card. The store
// fetches mt_rollback_status and only shows the card when a valid
// snapshot exists — matching the menu item's presence gating. Desktop
// builds only (isUpdatable gates this registry entry off in store
// builds; the Rust command itself also re-validates and answers with
// the store-managed voice there).
if (isUpdatable()) {
  commands.push({
    id: 'help.rollback',
    execute: async () => {
      const { useAutoUpdatesStore } = await import('../store/autoUpdates')
      await useAutoUpdatesStore().OPEN_ROLLBACK_CONFIRM()
    }
  })
}

if (isOsx) {
  commands.push({
    id: 'edit.screenshot',
    execute: async () => {
      try {
        const { invoke } = await import('@tauri-apps/api/core')
        const bytes = await invoke('mt_screenshot_capture', { options: { mode: 'interactive' } })
        if (bytes && bytes.length) {
          bus.emit('screenshot-captured', bytes)
        }
      } catch (e) {
        const notice = (await import('../services/notification')).default
        notice.notify({ title: 'Screenshot failed', message: String(e), type: 'warning' })
      }
    }
  })
}

// Function to get commands with updated descriptions
export const getCommandsWithDescriptions = async () => {
  // Update descriptions for all commands
  const updateDescriptions = (commandList) => {
    for (const item of commandList) {
      const { id, subcommands } = item
      // Always update description for commands with ID, regardless of existing description
      if (id) {
        item.description = getCommandDescriptionById(id)
      }

      // Also update other subcommands descriptions
      if (subcommands && Array.isArray(subcommands)) {
        updateDescriptions(subcommands)
      }
    }
  }

  updateDescriptions(commands)
  return commands
}

// Complete all command descriptions for initial load.
for (const item of commands) {
  const { id, description } = item
  if (id && !description) {
    item.description = getCommandDescriptionById(id)
  }
}

export default commands
