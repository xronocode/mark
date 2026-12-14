// FILE: tests/renderer/commands/menu-consistency.test.js
// VERSION: 1.8.0
// START_MODULE_CONTRACT
//   PURPOSE: Keep native application-menu IDs and renderer command IDs synchronized.
//   SCOPE: Source-level native-menu extraction, renderer command/shortcut extraction, and intentional renderer-only exceptions.
//   DEPENDS: src-tauri/src/m009_menu.rs, src/renderer/src/commands/index.js, Vitest, Node fs/path.
//   LINKS: .grace/verification/runtime.xml V-M-009 and V-M-012 scenario-10; .grace/graph/runtime.xml M-009 and M-012; .grace/changes/archive/C-FIX-010-COMMAND-PALETTE-SHORTCUT.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   extractNativeMenuIds - Reads explicit native menu IDs from build_native_menu.
//   extractRendererCommandIds - Reads renderer command registry IDs.
//   extractRendererShortcutIds - Maps renderer keyboard shortcuts back to command IDs.
//   RENDERER_ONLY_ALLOWLIST - Documents commands intentionally absent from the native menu.
//   ROOT - GRACE 4 synchronized symbol
//   readSource - GRACE 4 synchronized symbol
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   LAST_CHANGE: v1.8.0 - 2026-11-02 C-PAGE-WIDTH-TABLES T-010: pin the
//   View › Page Width submenu — the four preset CheckMenuItems (Compact
//   60 ch / Standard 80 ch / Wide 110 ch / Full window, checkmarks
//   following the effective value through mt_menu_set_checked) plus the
//   plain Custom… row (opens the quick-settings panel), all five
//   id-dispatched to view.page-width.* renderer commands, no accelerator.
//   PREV: v1.7.0 - 2026-10-30 FIX-021: pin view.standard-mode — a
//   plain View-menu item at the head of the mode group (before
//   view.source-code-mode) with no accelerator, id-dispatched to the
//   renderer view.standard-mode command (the chip menu's one-click
//   Standard full reset through the native menu).
//   PREV: v1.6.1 - 2026-10-20 FIX-010 review: pin both macOS cfg guards around the Command Palette taxonomy and native-menu row.
//   PREV: v1.6.0 - C-40 T-004: pin view.status-bar (CheckMenuItem,
//   no accelerator) and view.lock-document (plain item, no accelerator)
//   View-menu items — both id-dispatched to renderer commands of the same
//   ids — plus edit.copy-as-markdown (no accelerator).
//   v1.5.2 - C-48: pin help.whats-new (every build, no
//   accelerator) and help.rate (App Store macOS only) Help-menu items.
//   v1.5.1 - C-40: pin help.guide menu id (no accelerator) — opens the
//   in-app Mark Guide as a temporary untitled tab via the renderer command registry.
//   v1.5.0 - C-49: pin view.zoom-in/out/actual-size menu ids +
//   CmdOrCtrl+=/-/0 accelerators (taxonomy + built menu); the retired
//   percentage-zoom ids (file.zoom*) leave the RENDERER_ONLY_ALLOWLIST and
//   must stay absent from both sides.
//   v1.3.0 - Pin tabs.cycleForward/Backward menu ids + Ctrl+Tab/Ctrl+Shift+Tab accelerators; ids leave the RENDERER_ONLY_ALLOWLIST (C-8).
//   v1.4.4 - C-32: pin edit.copy-as-structured-text menu id (no accelerator).
//   v1.4.5 - C-38 N1: pin file.preferences label "Settings…" + Cmd+, accelerator;
//   the "Preferences…" label is gone from both the native menu and the taxonomy.
//   v1.4.3 - C-29: pin view.split-view menu id + CmdOrCtrl+Alt+Backslash accelerator; plain CmdOrCtrl+Backslash stays unclaimed.
//   v1.4.2 - C-19: pin edit.go-to-heading menu id + CmdOrCtrl+T accelerator.
//   v1.4.1 - C-17: pin edit.format-document menu id + Shift+Alt+F accelerator; view.problems / view.toggle-markdown-lint enter the RENDERER_ONLY_ALLOWLIST (palette-only).
//   v1.4.0 - Pin edit.copy-as-plain-text menu id + CmdOrCtrl+Alt+Shift+C accelerator (C-12).
//   v1.2.0 - Pin edit.copy-as-html menu id + Cmd+Shift+C accelerator (C-3).
//   v1.1.0 - Require edit.undo/edit.redo to be native menu IDs routed to Muya history.
// END_CHANGE_SUMMARY

import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'

const ROOT = resolve(__dirname, '..', '..', '..')

const readSource = (relPath) =>
  readFileSync(resolve(ROOT, relPath), 'utf-8')

const extractNativeMenuIds = () => {
  const rust = readSource('src-tauri/src/m009_menu.rs')
  const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))
  const ids = new Set()
  // \s* keeps the walk rustfmt-proof: long with_id arguments (the
  // C-PAGE-WIDTH-TABLES Page Width labels wrap across lines) must stay
  // visible to the id contract.
  for (const m of buildFn.matchAll(/with_id\(\s*"([^"]+)"/g)) {
    ids.add(m[1])
  }
  return ids
}

const extractRendererCommandIds = () => {
  const js = readSource('src/renderer/src/commands/index.js')
  const ids = new Set()
  for (const m of js.matchAll(/id:\s*'([^']+)'/g)) {
    ids.add(m[1])
  }
  return ids
}

const extractRendererShortcutIds = () => {
  const js = readSource('src/renderer/src/commands/index.js')
  const lines = js.split('\n')
  const ids = new Set()
  for (let i = 0; i < lines.length; i++) {
    if (/shortcut:/.test(lines[i])) {
      for (let j = i; j >= Math.max(i - 8, 0); j--) {
        const m = lines[j].match(/id:\s*'([^']+)'/)
        if (m) {
          ids.add(m[1])
          break
        }
      }
    }
  }
  return ids
}

// Commands that intentionally exist only in the renderer (command
// palette / internal dispatch) and don't need a native menu entry.
// Each entry must have a reason — add new entries only with a comment.
const RENDERER_ONLY_ALLOWLIST = new Set([
  // C-17: palette-only surfaces (problems overlay + lint toggle)
  'view.problems',
  'view.toggle-markdown-lint',
  // C-NOTIFICATION-SYSTEM: palette-only session history surface
  'view.notifications-history',
  // Window Close uses the system window control or the command palette.
  'file.close-window',
  // Uses electron IPC — not yet ported to Tauri
  'file.toggle-auto-save',
  'file.import-file',
  // Parent group — subcommands are in menu
  'file.export-file',
  // Paragraph/format commands: too many for menu, command-palette only
  'paragraph.heading-1',
  'paragraph.heading-2',
  'paragraph.heading-3',
  'paragraph.heading-4',
  'paragraph.heading-5',
  'paragraph.heading-6',
  'paragraph.upgrade-heading',
  'paragraph.degrade-heading',
  'paragraph.table',
  'paragraph.code-fence',
  'paragraph.quote-block',
  'paragraph.math-formula',
  'paragraph.html-block',
  'paragraph.order-list',
  'paragraph.bullet-list',
  'paragraph.task-list',
  'paragraph.loose-list-item',
  'paragraph.paragraph',
  'paragraph.reset-paragraph',
  'paragraph.horizontal-line',
  'paragraph.front-matter',
  'edit.duplicate',
  'edit.create-paragraph',
  'edit.delete-paragraph',
  // Format commands: command-palette only
  'format.strong',
  'format.emphasis',
  'format.underline',
  'format.highlight',
  'format.superscript',
  'format.subscript',
  'format.inline-code',
  'format.inline-math',
  'format.strike',
  'format.hyperlink',
  'format.image',
  'format.clear-format',
  // C-49: file.zoom / file.zoom-0..11 retired with the palette percentage
  // zoom — no allowlist entries, no renderer commands (the migration in
  // store/preferences.js converts a stored zoom once).
  // Theme parent — subcommands are in menu
  'window.change-theme',
  // Window management — command-palette accessible
  'window.toggle-always-on-top',
  // Niche — command-palette only
  'edit.screenshot',
  'view.text-direction',
  'view.text-direction-ltr',
  'view.text-direction-rtl',
  'docs.markdown-syntax',
])

describe('menu ↔ commands consistency', () => {
  let menuIds
  let commandIds
  let shortcutIds

  beforeAll(() => {
    menuIds = extractNativeMenuIds()
    commandIds = extractRendererCommandIds()
    shortcutIds = extractRendererShortcutIds()
  })

  const DISPLAY_ONLY_MENU_IDS = new Set([
    'help.version',
    // ASC 2.4.5(vii) (0764ebe0): app-store builds replace the update item
    // with a label-less placeholder so the menu geometry is unchanged —
    // it is never user-visible and maps to no renderer command.
    'help.update-hidden',
    // C-UPDATER-ROLLBACK: same placeholder pattern — the rollback item
    // is replaced by a label-less placeholder when no snapshot exists.
    'help.rollback-hidden',
  ])

  it('every native menu ID has a renderer command', () => {
    const missing = []
    for (const id of menuIds) {
      if (!commandIds.has(id) && !DISPLAY_ONLY_MENU_IDS.has(id)) {
        missing.push(id)
      }
    }
    expect(missing).toEqual([])
  })

  it('every renderer command is in native menu or allowlist', () => {
    const missing = []
    for (const id of commandIds) {
      if (!menuIds.has(id) && !RENDERER_ONLY_ALLOWLIST.has(id)) {
        missing.push(id)
      }
    }
    expect(missing).toEqual([])
  })

  it('renderer commands with keyboard shortcuts have native menu entries', () => {
    const missing = []
    for (const id of shortcutIds) {
      if (!menuIds.has(id) && !RENDERER_ONLY_ALLOWLIST.has(id)) {
        missing.push(id)
      }
    }
    expect(missing).toEqual([])
  })

  it('routes native undo/redo accelerators through explicit renderer command IDs', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))

    expect(buildFn).toMatch(
      /with_id\("edit\.undo", "Undo"\)[\s\S]*?accelerator\("CmdOrCtrl\+Z"\)/
    )
    expect(buildFn).toMatch(
      /with_id\("edit\.redo", "Redo"\)[\s\S]*?accelerator\("CmdOrCtrl\+Shift\+Z"\)/
    )
  })

  it('pins Copy as HTML menu item id and Cmd+Shift+C accelerator (C-3)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))

    expect(buildFn).toMatch(
      /with_id\("edit\.copy-as-html", "Copy as HTML"\)[\s\S]*?accelerator\("CmdOrCtrl\+Shift\+C"\)/
    )
    // The accelerator must stay unique across the whole menu.
    expect(buildFn.match(/CmdOrCtrl\+Shift\+C/g)).toHaveLength(1)
  })

  it('pins Go to Heading menu item id and accelerator (C-19)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))

    expect(buildFn).toMatch(
      /with_id\("edit\.go-to-heading", "Go to Heading…"[\s\S]*?accelerator\("CmdOrCtrl\+T"\)/
    )
    // C-FIX-009-RECENTLY-CLOSED adds File › Reopen Closed Tab on
    // Shift+CmdOrCtrl+T; the plain CmdOrCtrl+T chord stays unique to
    // Go to Heading, so count the exact quoted accelerators, not the
    // substring.
    expect(buildFn.match(/accelerator\("CmdOrCtrl\+T"\)/g)).toHaveLength(1)
    expect(buildFn.match(/accelerator\("Shift\+CmdOrCtrl\+T"\)/g)).toHaveLength(1)
  })

  it('pins Split View menu item id and accelerator (C-29)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))

    expect(buildFn).toMatch(
      /with_id\("view\.split-view", "Split View"\)[\s\S]*?accelerator\("CmdOrCtrl\+Alt\+\\\\"\)/
    )
    // Cmd+Backslash without Alt stays the in-editor sidebar toggle: no native item may claim it.
    expect(buildFn.match(/"CmdOrCtrl\+\\\\"/g)).toBeNull()
  })

  it('pins Format Document menu item id and accelerator (C-17)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))

    expect(buildFn).toMatch(
      /with_id\("edit\.format-document", "Format Document"\)[\s\S]*?accelerator\("Shift\+Alt\+F"\)/
    )
  })

  it('pins Copy as Plain Text menu item id and accelerator (C-12)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))

    expect(buildFn).toMatch(
      /with_id\("edit\.copy-as-plain-text", "Copy as Plain Text"\)[\s\S]*?accelerator\("CmdOrCtrl\+Alt\+Shift\+C"\)/
    )
    expect(buildFn.match(/CmdOrCtrl\+Alt\+Shift\+C/g)).toHaveLength(1)
  })

  it('pins Copy as Structured Text menu item id without an accelerator (C-32)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))
    const item = buildFn.match(
      /with_id\(\s*"edit\.copy-as-structured-text",\s*"Copy as Structured Text",?\s*\)([\s\S]*?)\.build\(handle\)/
    )
    expect(item).not.toBeNull()
    expect(item[1]).not.toContain('accelerator')
  })

  it('pins the macOS Settings item: file.preferences id, "Settings…" label, Cmd+, accelerator (C-38 N1)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))
    const taxonomy = rust.slice(0, rust.indexOf('pub fn build_native_menu'))

    expect(buildFn).toMatch(
      /with_id\("file\.preferences", "Settings…"\)[\s\S]*?accelerator\("Cmd\+,"\)/
    )
    // The taxonomy entry (standard_menu) must stay consistent with the
    // built menu, and the pre-C-38 label must not come back in menu CODE
    // (CHANGE_SUMMARY comments may mention the rename — assert the label
    // literal forms, not the bare word).
    expect(taxonomy).toContain('label: "Settings…".to_string()')
    expect(buildFn).not.toContain('with_id("file.preferences", "Preferences…")')
    expect(taxonomy).not.toContain('label: "Preferences…"')
  })

  it('pins Mark Guide menu item id without an accelerator (C-40)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))
    const taxonomy = rust.slice(0, rust.indexOf('pub fn build_native_menu'))

    const item = buildFn.match(
      /with_id\(\s*"help\.guide",\s*"Mark Guide",?\s*\)([\s\S]*?)\.build\(handle\)/
    )
    expect(item).not.toBeNull()
    expect(item[1]).not.toContain('accelerator')
    // The taxonomy entry (standard_menu) stays id-dispatched only, like
    // tabs.cycleForward/Backward — no legacy v1 command name.
    expect(taxonomy).toContain('id: "help.guide".to_string()')
    expect(taxonomy).toContain('label: "Mark Guide".to_string()')
    expect(taxonomy).not.toContain('command: Some("openGuide"')
  })

  it('pins tab-cycling menu item ids and Ctrl+Tab accelerators (C-8)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))

    expect(buildFn).toMatch(
      /with_id\("tabs\.cycleForward", "Select Next Tab"\)[\s\S]*?accelerator\("Ctrl\+Tab"\)/
    )
    expect(buildFn).toMatch(
      /with_id\("tabs\.cycleBackward", "Select Previous Tab"\)[\s\S]*?accelerator\("Ctrl\+Shift\+Tab"\)/
    )
    // Both accelerators stay unique across the whole menu.
    expect(buildFn.match(/Ctrl\+Tab"/g)).toHaveLength(1)
    expect(buildFn.match(/Ctrl\+Shift\+Tab"/g)).toHaveLength(1)
  })

  it('pins the View-menu Zoom In/Out/Actual Size ids and accelerators (C-49)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))
    const taxonomy = rust.slice(0, rust.indexOf('pub fn build_native_menu'))

    expect(buildFn).toMatch(
      /with_id\("view\.zoom-in", "Zoom In"\)[\s\S]*?accelerator\("CmdOrCtrl\+="\)/
    )
    expect(buildFn).toMatch(
      /with_id\("view\.zoom-out", "Zoom Out"\)[\s\S]*?accelerator\("CmdOrCtrl\+-"\)/
    )
    expect(buildFn).toMatch(
      /with_id\("view\.actual-size", "Actual Size"\)[\s\S]*?accelerator\("CmdOrCtrl\+0"\)/
    )
    // Each accelerator stays unique across the whole built menu (the
    // Rust #[cfg(test)] module below build_native_menu is excluded).
    const builtMenu = buildFn.slice(0, buildFn.indexOf('#[cfg(test)]') > 0 ? buildFn.indexOf('#[cfg(test)]') : undefined)
    expect(builtMenu.match(/CmdOrCtrl\+="/g)).toHaveLength(1)
    expect(builtMenu.match(/CmdOrCtrl\+-"/g)).toHaveLength(1)
    expect(builtMenu.match(/CmdOrCtrl\+0"/g)).toHaveLength(1)
    // The taxonomy (standard_menu) stays consistent with the built menu.
    expect(taxonomy).toContain('id: "view.zoom-in".to_string()')
    expect(taxonomy).toContain('id: "view.zoom-out".to_string()')
    expect(taxonomy).toContain('id: "view.actual-size".to_string()')
  })

  it('pins the macOS View-menu Command Palette id and accelerator (FIX-010)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))
    const taxonomy = rust.slice(0, rust.indexOf('pub fn build_native_menu'))

    expect(buildFn).toMatch(
      /with_id\("view\.command-palette", "Command Palette…"\)[\s\S]*?accelerator\("Cmd\+Shift\+P"\)/
    )
    expect(taxonomy).toContain('id: "view.command-palette".to_string()')
    expect(taxonomy).toContain('accelerator: Some("Cmd+Shift+P".to_string())')
    expect(buildFn.match(/Cmd\+Shift\+P"/g)).toHaveLength(1)
    expect(taxonomy).toMatch(
      /#\[cfg\(target_os = "macos"\)\]\s*MenuItem \{\s*id: "view\.command-palette"/
    )
    expect(buildFn).toMatch(
      /#\[cfg\(target_os = "macos"\)\]\s*let view_submenu = view_submenu\.item\([\s\S]*?with_id\("view\.command-palette"/
    )
  })

  it('the retired percentage zoom has neither menu ids nor renderer commands (C-49)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    // Menu CODE (build function + taxonomy) must not register any zoom id;
    // CHANGE_SUMMARY comments may still mention the retired ids.
    expect(rust).not.toMatch(/with_id\(\s*"file\.zoom/)
    expect(rust).not.toMatch(/id:\s*"file\.zoom[^"]*"\.to_string\(\)/)
    const retired = [
      'file.zoom',
      'file.zoom-0',
      'file.zoom-1',
      'file.zoom-2',
      'file.zoom-3',
      'file.zoom-4',
      'file.zoom-5',
      'file.zoom-6',
      'file.zoom-7',
      'file.zoom-8',
      'file.zoom-9',
      'file.zoom-10',
      'file.zoom-11'
    ]
    for (const id of retired) {
      expect(commandIds.has(id)).toBe(false)
      expect(RENDERER_ONLY_ALLOWLIST.has(id)).toBe(false)
    }
  })

  // START_BLOCK_C40_T004_MENU_PINS
  it('pins the View Status Bar and Lock Document menu items (C-40 T-004)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))
    const taxonomy = rust.slice(0, rust.indexOf('pub fn build_native_menu'))

    // Status Bar is a CheckMenuItem (macOS default off) with no
    // accelerator; Lock Document is a plain item (per-tab state shown by
    // the tab badge) with no accelerator. Both id-dispatched only.
    expect(buildFn).toMatch(
      /CheckMenuItemBuilder::with_id\("view\.status-bar", "Status Bar"\)[\s\S]*?\.checked\(false\)[\s\S]*?\.build\(handle\)\?/
    )
    expect(buildFn).toMatch(/with_id\("view\.lock-document", "Lock Document"\)/)

    for (const [id, label] of [
      ['view.status-bar', 'Status Bar'],
      ['view.lock-document', 'Lock Document']
    ]) {
      const item = buildFn.match(
        new RegExp(`with_id\\(\\s*"${id.replace('.', '\\.')}",\\s*"${label}",?\\s*\\)([\\s\\S]*?)\\.build\\(handle\\)`)
      )
      expect(item, `${id} built item`).not.toBeNull()
      expect(item[1]).not.toContain('accelerator')
      expect(taxonomy).toContain(`"${id}".to_string()`)
      expect(taxonomy).toContain(`label: "${label}".to_string()`)
      expect(commandIds.has(id), `${id} renderer command`).toBe(true)
    }
  })

  it('pins the Edit Copy as Markdown menu item without an accelerator (C-40 T-004)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))

    const item = buildFn.match(
      /with_id\(\s*"edit\.copy-as-markdown",\s*"Copy as Markdown",?\s*\)([\s\S]*?)\.build\(handle\)/
    )
    expect(item).not.toBeNull()
    expect(item[1]).not.toContain('accelerator')
    expect(commandIds.has('edit.copy-as-markdown')).toBe(true)
  })
  // END_BLOCK_C40_T004_MENU_PINS
  // START_BLOCK_C48_MENU_PIN

  it('pins the Help What\'s New and Rate Mark menu items (C-48)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))
    const taxonomy = rust.slice(0, rust.indexOf('pub fn build_native_menu'))

    // What's New ships in every build, no accelerator, id matches the
    // renderer command registry (help.whats-new → whatsNewDialog bus).
    expect(buildFn).toMatch(/with_id\("help\.whats-new", "What's New"\)/)
    expect(taxonomy).toContain('"help.whats-new".to_string()')
    const whatsNew = buildFn.match(/with_id\(\s*"help\.whats-new",\s*"What's New",?\s*\)([\s\S]*?)\.build\(handle\)/)
    expect(whatsNew).not.toBeNull()
    expect(whatsNew[1]).not.toContain('accelerator')

    // Rate Mark… exists only in the App Store build on macOS (cfg-gated
    // like file.check-update) and opens the store review page via the
    // renderer help.rate command.
    expect(buildFn).toMatch(/with_id\("help\.rate", "Rate Mark…"\)/)
    expect(taxonomy).toContain('"help.rate".to_string()')
  })
  // END_BLOCK_C48_MENU_PIN

  it('allowlist entries actually exist in renderer commands', () => {
    const stale = []
    for (const id of RENDERER_ONLY_ALLOWLIST) {
      if (!commandIds.has(id)) {
        stale.push(id)
      }
    }
    expect(stale).toEqual([])
  })

  it('pins Standard View menu item id, head-of-group position and no accelerator (FIX-021)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))

    // Plain id-dispatched item — the shipped toggle pattern.
    expect(buildFn).toMatch(
      /with_id\("view\.standard-mode", "Standard View"\)\s*\n\s*\.build\(handle\)\?/
    )
    // Head of the mode group: the built submenu places it before
    // view.source-code-mode, mirroring the chip menu's Standard-first row.
    expect(buildFn.indexOf('with_id("view.standard-mode"')).toBeLessThan(
      buildFn.indexOf('with_id("view.source-code-mode"')
    )
  })

  // START_BLOCK_C_PAGE_WIDTH_T010_MENU_PINS
  it('pins the View Page Width submenu ids, labels, check rows and no accelerator (C-PAGE-WIDTH-TABLES T-010)', () => {
    const rust = readSource('src-tauri/src/m009_menu.rs')
    const buildFn = rust.slice(rust.indexOf('pub fn build_native_menu'))
    const taxonomy = rust.slice(0, rust.indexOf('pub fn build_native_menu'))

    // Taxonomy: the submenu sits in the View group with exactly the five
    // R-13 rows, after the zoom trio and before the dynamic Theme submenu.
    expect(taxonomy).toContain('id: "view.page-width".to_string()')
    const rows = [
      ['view.page-width.compact', 'Compact 60 ch'],
      ['view.page-width.standard', 'Standard 80 ch'],
      ['view.page-width.wide', 'Wide 110 ch'],
      ['view.page-width.full', 'Full window'],
      ['view.page-width.custom', 'Custom…']
    ]
    for (const [id, label] of rows) {
      expect(taxonomy, `taxonomy row ${id}`).toContain(`id: "${id}".to_string()`)
      expect(taxonomy, `taxonomy label ${id}`).toContain(`label: "${label}".to_string()`)
    }
    expect(taxonomy.indexOf('id: "view.actual-size".to_string()')).toBeLessThan(
      taxonomy.indexOf('id: "view.page-width".to_string()')
    )
    expect(taxonomy.indexOf('id: "view.page-width".to_string()')).toBeLessThan(
      taxonomy.indexOf('id: "view.theme".to_string()')
    )

    // Built menu: the four presets are CheckMenuItems built unchecked
    // (the renderer syncs the effective value through mt_menu_set_checked
    // / util/menuChecks.js); Custom… is a plain row.
    expect(buildFn).toContain('SubmenuBuilder::new(handle, "Page Width")')
    for (const [id, label] of rows.slice(0, 4)) {
      const item = buildFn.match(
        new RegExp(`CheckMenuItemBuilder::with_id\\(\\s*"${id.replace('.', '\\.')}",\\s*"${label}"[\\s\\S]*?\\.checked\\(false\\)`)
      )
      expect(item, `built check row ${id}`).not.toBeNull()
    }
    const custom = buildFn.match(
      /MenuItemBuilder::with_id\(\s*"view\.page-width\.custom",\s*"Custom…"\)([\s\S]*?)\.build\(handle\)\?/
    )
    expect(custom, 'built Custom… row').not.toBeNull()
    expect(custom[1]).not.toContain('accelerator')

    // Every renderer command the rows dispatch to exists in the registry.
    for (const [id] of rows) {
      expect(commandIds.has(id), `${id} renderer command`).toBe(true)
    }

    // The syncable allow-list carries exactly the four presets (Custom…
    // is a plain item — nothing to sync).
    const allowList = rust.match(/const SYNCABLE_CHECK_IDS[^;]+;/)
    expect(allowList).not.toBeNull()
    for (const [id] of rows.slice(0, 4)) {
      expect(allowList[0], `allow-listed ${id}`).toContain(`"${id}"`)
    }
    expect(allowList[0]).not.toContain('"view.page-width.custom"')
  })
  // END_BLOCK_C_PAGE_WIDTH_T010_MENU_PINS

  it('no allowlist entry is also in native menu (redundant)', () => {
    const redundant = []
    for (const id of RENDERER_ONLY_ALLOWLIST) {
      if (menuIds.has(id)) {
        redundant.push(id)
      }
    }
    expect(redundant).toEqual([])
  })
})
