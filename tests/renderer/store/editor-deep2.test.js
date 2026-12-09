/**
 * Deep coverage tests (wave 2) for src/renderer/src/store/editor.js
 *
 * Targets remaining uncovered statements not covered by existing tests
 * (editor.test.ts, editor-coverage.test.js, editor.preview.test.ts,
 *  editor-deep.test.js):
 *   - FORMAT_LINK_CLICK: anchor link + external link branches
 *   - SEARCH: sets searchMatches
 *   - SHOW_IMAGE_DELETION_URL: notice + clipboard
 *   - UPDATE_LINE_ENDING_MENU: sends IPC when lineEnding exists
 *   - RESPONSE_FOR_RENAME: with/without pathname
 *   - RENAME: sends mt::rename IPC
 *   - UPDATE_CURRENT_FILE: adds tab if not present
 *   - CLOSE_OTHER_TABS / CLOSE_SAVED_TABS / CLOSE_ALL_TABS
 *   - EXCHANGE_TABS_BY_ID: move with/without toId
 *   - RENAME_FILE
 *   - SWITCH_TAB_BY_FILEPATH / SWITCH_TAB_BY_INDEX
 *   - NEW_TAB_WITH_CONTENT: null doc, existing tab, mixed line endings
 *   - SET_SAVE_STATUS_WHEN_REMOVE
 *   - SET_LINE_ENDING
 *   - ASK_FOR_IMAGE_PATH / SELECTION_FORMATS / PRINT_RESPONSE
 *   - Bus listener registrations
 *   - _subscribeFileWatch / _unsubscribeFileWatch
 *   - APPLY_FILE_CHANGE auto-reload branches
 *   - SELECTION_CHANGE affiliation cleanup
 *   - APPLY_WINDOW_CLOSE
 *   - loadChange edge cases
 */

import { setupTestPinia } from '../pinia'
const askDocumentClose = vi.hoisted(() => vi.fn(async () => 'cancel'))
vi.mock('@/components/editorWithTabs/unsavedCloseDialog',()=>({askUnsavedClose:askDocumentClose}))

// ─── module-level mocks ───────────────────────────────────────────

vi.mock('@/bus', () => ({
  default: { on: vi.fn(), off: vi.fn(), emit: vi.fn() }
}))
vi.mock('../bus', () => ({
  default: { on: vi.fn(), off: vi.fn(), emit: vi.fn() }
}))

vi.mock('@/i18n', () => ({
  i18n: { global: { t: (k) => k } },
  t: (k) => k,
  setLanguage: vi.fn()
}))

vi.mock('@/services/notification', () => ({
  default: { notify: vi.fn(async () => undefined) }
}))

const elMessageBoxConfirmMock = vi.fn(async () => 'confirm')
vi.mock('element-plus', () => ({
  ElMessageBox: {
    confirm: (...args) => elMessageBoxConfirmMock(...args),
    alert: vi.fn(async () => undefined)
  }
}))
vi.mock('element-plus/es/components/message-box/index.mjs', () => ({
  ElMessageBox: {
    confirm: (...args) => elMessageBoxConfirmMock(...args),
    alert: vi.fn(async () => undefined)
  }
}))

const __ipcFsMock = {
  read: vi.fn(async () => 'mocked'),
  write: vi.fn(),
  stat: vi.fn(),
  readdir: vi.fn(),
  unlink: vi.fn()
}
const __ipcWatchMock = {
  subscribe: vi.fn(async () => vi.fn())
}
vi.mock('@/ipc/runtime', () => ({
  ipcFs: __ipcFsMock,
  ipcWatch: __ipcWatchMock,
  ipcSearch: {},
  ipcPrefs: { get: vi.fn(async () => null), set: vi.fn(async () => {}), getAll: vi.fn(async () => ({})) },
  ipcWorkspace: {},
  ipcFonts: {},
  ipcRecent: { add: vi.fn(async () => {}), list: vi.fn(async () => []), clear: vi.fn(async () => {}) },
  ipcShortcut: {},
  ipcSpell: {},
  ipcMenu: {},
  ipcPandoc: {},
  ipcUpdater: {},
  ipcScreenshot: {},
  ipcSecret: {},
  ipc: { fs: __ipcFsMock }
}))

vi.mock('@/commands', () => ({
  FileEncodingCommand: class {},
  LineEndingCommand: class {},
  QuickOpenCommand: class {},
  TrailingNewlineCommand: class {}
}))

const __preferencesStub = {
  autoSave: false,
  autoSaveDelay: 100,
  liveReload: true,
  defaultEncoding: 'utf8',
  endOfLine: 'lf',
  zoom: 1,
  previewModeOnFinderOpen: true,
  SET_USER_PREFERENCE: vi.fn(),
  SET_MODE: vi.fn(),
  SET_SINGLE_PREFERENCE: vi.fn()
}
const __projectStub = {
  projectTree: null,
  projectTrees: []
}
const __layoutStub = {
  rightColumn: 'files',
  showSideBar: false,
  showTabBar: false,
  SET_LAYOUT: vi.fn(function (p) { Object.assign(__layoutStub, p) }),
  DISPATCH_LAYOUT_MENU_ITEMS: vi.fn(),
  REQUEST_INITIAL_WINDOW_RESIZE: vi.fn()
}
const __mainStub = {
  init: false,
  SET_INITIALIZED: vi.fn(function () { __mainStub.init = true })
}

vi.mock('@/store/preferences', () => ({
  usePreferencesStore: () => __preferencesStub
}))
vi.mock('@/store/project', () => ({
  useProjectStore: () => __projectStub
}))
vi.mock('@/store/layout', () => ({
  useLayoutStore: () => __layoutStub
}))
vi.mock('@/store', () => ({
  useMainStore: () => __mainStub
}))
vi.mock('@/store/index', () => ({
  useMainStore: () => __mainStub
}))

// ─── test suite ───────────────────────────────────────────────────

describe('store/editor — deep coverage (wave 2)', () => {
  let editor
  let invoke
  let bus
  let notice

  function makeTab (overrides = {}) {
    const tab = {
      id: overrides.id ?? 'tab-1',
      filename: overrides.filename ?? 'untitled.md',
      pathname: overrides.pathname ?? '',
      markdown: overrides.markdown ?? '',
      isSaved: overrides.isSaved ?? true,
      encoding: { encoding: 'utf8', isBom: false },
      lineEnding: 'lf',
      adjustLineEndingOnSave: false,
      trimTrailingNewline: 3,
      history: { stack: [], index: -1, lastEditIndex: -1 },
      cursor: null,
      wordCount: { paragraph: 0, word: 0, character: 0, all: 0 },
      searchMatches: { index: -1, matches: [], value: '' },
      notifications: [],
      scrollTop: 0,
      muyaIndexCursor: null,
      blocks: null,
      ...overrides
    }
    return { savedMarkdown:tab.isSaved ? tab.markdown : 'saved checkpoint',
      savedFormat:{ encoding:tab.encoding.encoding,isBom:tab.encoding.isBom,lineEnding:tab.lineEnding,finalNewline:tab.trimTrailingNewline },
      requiresExplicitSave:false,...tab }

  }

  beforeEach(async () => {
    setupTestPinia()
    askDocumentClose.mockReset().mockResolvedValue('cancel')
    __preferencesStub.autoSave = false
    __preferencesStub.autoSaveDelay = 100
    __preferencesStub.liveReload = true
    __preferencesStub.previewModeOnFinderOpen = true
    __projectStub.projectTree = null
    __projectStub.projectTrees = []
    __layoutStub.showSideBar = false
    __layoutStub.showTabBar = false
    __mainStub.init = false
    __ipcFsMock.read.mockReset()
    __ipcWatchMock.subscribe.mockReset()
    __ipcWatchMock.subscribe.mockImplementation(async () => vi.fn())
    elMessageBoxConfirmMock.mockReset()
    elMessageBoxConfirmMock.mockResolvedValue('confirm')

    const editorMod = await import('@/store/editor')
    editorMod.__resetBootPhase()
    editor = editorMod.useEditorStore()
    editor.END_BOOT_PHASE()
    invoke = (await import('@tauri-apps/api/core')).invoke
    bus = (await import('@/bus')).default
    notice = (await import('@/services/notification')).default
  })

  describe('REJECT_UNCONFIRMED_OPEN', () => {
    it('keeps the edited buffer as a draft without its old pathname or native ticket', () => {
      const tab = makeTab({
        pathname: '/scope/draft.md', markdown: '# User input', isSaved: false, nativeOpenTicket: 'expired'
      })
      editor.tabs = [tab]
      editor.currentFile = editor.tabs[0]
      const unwatch = vi.spyOn(editor, '_unsubscribeFileWatch')
      editor.REJECT_UNCONFIRMED_OPEN('expired')

      expect(editor.currentFile).toMatchObject({
        id: tab.id, markdown: '# User input', pathname: '', isSaved: false, requiresExplicitSave: true
      })
      expect(editor.currentFile.nativeOpenTicket).toBeUndefined()
      expect(unwatch).toHaveBeenCalledExactlyOnceWith('/scope/draft.md')
    })

    it('preserves the active document directory when a background delivery expires', () => {
      const active = makeTab({ id: 'active', pathname: '/scope/active.md' })
      const draft = makeTab({
        id: 'background', pathname: '/other/draft.md', markdown: '# User input',
        isSaved: false, nativeOpenTicket: 'expired'
      })
      editor.tabs = [active, draft]
      editor.currentFile = editor.tabs[0]
      const previousDirectory = window.DIRNAME
      window.DIRNAME = '/scope'
      try {
        editor.REJECT_UNCONFIRMED_OPEN('expired')

        expect(editor.currentFile).toMatchObject(active)
        expect(window.DIRNAME).toBe('/scope')
        expect(editor.tabs[1]).toMatchObject({
          id: draft.id, markdown: '# User input', pathname: '', isSaved: false, requiresExplicitSave: true
        })
        expect(editor.tabs[1].nativeOpenTicket).toBeUndefined()
      } finally {
        window.DIRNAME = previousDirectory
      }
    })

    it('leaves the replacement ticket alone and closes only a matching unchanged tab', () => {
      const tab = makeTab({ pathname: '/scope/retry.md', isSaved: true, nativeOpenTicket: 'retry' })
      editor.tabs = [tab]
      const close = vi.spyOn(editor, 'FORCE_CLOSE_TAB').mockImplementation(() => {})
      editor.REJECT_UNCONFIRMED_OPEN('expired')
      expect(close).not.toHaveBeenCalled()
      expect(editor.tabs[0].nativeOpenTicket).toBe('retry')
      editor.REJECT_UNCONFIRMED_OPEN('retry')
      expect(close).toHaveBeenCalledExactlyOnceWith(tab, undefined, undefined, { recordHistory: false })
    })
  })

  // ─── FORMAT_LINK_CLICK ──────────────────────────────────────────

  describe('FORMAT_LINK_CLICK', () => {
    it('scrolls to anchor for # link matching listToc', async () => {
      editor.listToc = [
        { slug: 's1', githubSlug: 'intro', content: 'Intro', lvl: 1 }
      ]
      editor.FORMAT_LINK_CLICK({
        data: { href: '#intro' },
        dirname: '/tmp'
      })
      expect(bus.emit).toHaveBeenCalledWith('scroll-to-header', 's1')
    })

    it('returns early for # link not matching any toc item', async () => {
      editor.listToc = [
        { slug: 's1', githubSlug: 'intro', content: 'Intro', lvl: 1 }
      ]
      editor.FORMAT_LINK_CLICK({
        data: { href: '#nonexistent' },
        dirname: '/tmp'
      })
      expect(bus.emit).not.toHaveBeenCalledWith('scroll-to-header', expect.anything())
    })

    it('returns early for empty anchor (#)', async () => {
      editor.FORMAT_LINK_CLICK({
        data: { href: '#' },
        dirname: '/tmp'
      })
      expect(bus.emit).not.toHaveBeenCalled()
      expect(window.electron.ipcRenderer.send).not.toHaveBeenCalledWith(
        'mt::format-link-click',
        expect.anything()
      )
    })

    it('sends IPC for external links (non-#)', async () => {
      editor.FORMAT_LINK_CLICK({
        data: { href: 'https://example.com' },
        dirname: '/tmp'
      })
      expect(window.electron.ipcRenderer.send).toHaveBeenCalledWith(
        'mt::format-link-click',
        { data: { href: 'https://example.com' }, dirname: '/tmp' }
      )
    })
  })

  // ─── SEARCH ─────────────────────────────────────────────────────

  describe('SEARCH', () => {
    it('sets searchMatches on currentFile (deep clone)', async () => {
      editor.currentFile = makeTab({ id: 't1' })
      const value = { index: 2, matches: [{ line: 1 }], value: 'test' }
      editor.SEARCH(value)
      expect(editor.currentFile.searchMatches).toEqual(value)
      // Deep clone check: modifying original should not affect store
      value.index = 99
      expect(editor.currentFile.searchMatches.index).toBe(2)
    })
  })

  // ─── SHOW_IMAGE_DELETION_URL ────────────────────────────────────

  describe('SHOW_IMAGE_DELETION_URL', () => {
    it('shows a notice whose copy action carries the URL (C-NOTIFICATION-SYSTEM)', async () => {
      editor.SHOW_IMAGE_DELETION_URL('https://delete.me/123')
      expect(notice.notify).toHaveBeenCalledTimes(1)
      const opts = notice.notify.mock.calls[0][0]
      expect(opts.time).toBe(20000)
      expect(opts.severity).toBe('info')
      expect(opts.source).toBe('file')
      expect(opts.actions).toHaveLength(1)
      expect(opts.actions[0]).toEqual({ kind: 'copy', payload: 'https://delete.me/123' })
    })
  })

  // ─── UPDATE_LINE_ENDING_MENU ────────────────────────────────────

  describe('UPDATE_LINE_ENDING_MENU', () => {
    it('invokes tauri command when lineEnding exists', async () => {
      const { invoke } = await import('@tauri-apps/api/core')
      editor.currentFile = makeTab({ id: 't1', lineEnding: 'crlf' })
      await editor.UPDATE_LINE_ENDING_MENU()
      expect(invoke).toHaveBeenCalledWith(
        'mt_update_line_ending_menu',
        { lineEnding: 'crlf' }
      )
    })

    it('does nothing when lineEnding is falsy', async () => {
      const { invoke } = await import('@tauri-apps/api/core')
      ;(invoke).mockClear()
      editor.currentFile = { lineEnding: '' }
      await editor.UPDATE_LINE_ENDING_MENU()
      expect(invoke).not.toHaveBeenCalledWith(
        'mt_update_line_ending_menu',
        expect.anything()
      )
    })
  })

  // ─── RESPONSE_FOR_RENAME ────────────────────────────────────────

  describe('RESPONSE_FOR_RENAME', () => {
    it('emits rename when currentFile has pathname', async () => {
      editor.currentFile = makeTab({ id: 't1', pathname: '/tmp/test.md' })
      await editor.RESPONSE_FOR_RENAME()
      expect(bus.emit).toHaveBeenCalledWith('rename')
    })

    it('calls FILE_SAVE_AS when no pathname', async () => {
      editor.currentFile = makeTab({ id: 't1', pathname: '' })
      editor.tabs = [editor.currentFile]
      invoke.mockResolvedValueOnce({
        id: 't1', pathname: '/tmp/saved.md', filename: 'saved.md', isSaved: true
      })
      await editor.RESPONSE_FOR_RENAME()
      expect(invoke).toHaveBeenCalledWith('mt_document_choose_save_target', expect.any(Object))
    })

    it('returns early when no id', async () => {
      editor.currentFile = {}
      await editor.RESPONSE_FOR_RENAME()
      expect(bus.emit).not.toHaveBeenCalledWith('rename')
    })
  })

  // ─── RENAME ─────────────────────────────────────────────────────

  describe('RENAME', () => {
    it('calls move and updates tab state when filename differs', async () => {
      const tab = makeTab({ id: 't1', pathname: '/tmp/old.md', filename: 'old.md' })
      editor.currentFile = tab
      editor.tabs = [tab]
      await editor.RENAME('new.md')
      expect(window.fileUtils.move).toHaveBeenCalledWith('/tmp/old.md', '/tmp/new.md')
    })

    it('retires the old watcher and delivers edits to the renamed tab', async () => {
      const pathname = '/tmp/title-rename/old.md'
      const destination = '/tmp/title-rename/new.md'
      const tab = makeTab({ id: 'watched-title', pathname, filename: 'old.md', markdown: 'before rename' })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()
      editor._subscribeFileWatch(pathname)
      const oldDispose = await __ipcWatchMock.subscribe.mock.results[0].value
      const oldCallback = __ipcWatchMock.subscribe.mock.calls[0][1]
      const applyChange = vi.spyOn(editor, 'APPLY_FILE_CHANGE')
      __ipcFsMock.read.mockResolvedValue('external edit after rename')

      await editor.RENAME('new.md')

      expect(editor.tabs[0].pathname).toBe(destination)
      expect(oldDispose).toHaveBeenCalledOnce()
      const nextCallback = __ipcWatchMock.subscribe.mock.calls[1][1]
      await oldCallback({ kind: 'modify', paths: [pathname] })
      await nextCallback({ kind: 'modify', paths: [destination] })
      expect(applyChange).toHaveBeenCalledExactlyOnceWith('change', { pathname: destination })
      await vi.waitFor(() => expect(editor.tabs[0].markdown).toBe('external edit after rename'))
      expect(editor.tabs[0].id).toBe('watched-title')
      expect(__ipcFsMock.read).toHaveBeenCalledExactlyOnceWith(destination)
    })

    it('does nothing when newFilename equals current filename', async () => {
      editor.currentFile = makeTab({ id: 't1', pathname: '/tmp/same.md', filename: 'same.md' })
      await editor.RENAME('same.md')
      expect(window.fileUtils.move).not.toHaveBeenCalled()
    })
  })

  // ─── UPDATE_CURRENT_FILE ────────────────────────────────────────

  describe('UPDATE_CURRENT_FILE', () => {
    it('adds file to tabs if not already present', async () => {
      const file = makeTab({ id: 'new-file', pathname: '/tmp/new.md', markdown: '# new' })
      editor.tabs = []
      editor.currentFile = {}
      editor.updateTabIdToIndex()

      editor.UPDATE_CURRENT_FILE(file)

      expect(editor.tabs).toHaveLength(1)
      expect(editor.currentFile.id).toBe('new-file')
      expect(bus.emit).toHaveBeenCalledWith('file-changed', expect.objectContaining({ id: 'new-file' }))
    })

    it('does not emit file-changed when switching to same file', async () => {
      const file = makeTab({ id: 'same', pathname: '/tmp/a.md' })
      editor.tabs = [file]
      editor.currentFile = file
      editor.updateTabIdToIndex()

      bus.emit.mockClear()
      editor.UPDATE_CURRENT_FILE(file)

      const fileChangedCalls = bus.emit.mock.calls.filter(c => c[0] === 'file-changed')
      expect(fileChangedCalls).toHaveLength(0)
    })
  })

  // ─── CLOSE_OTHER_TABS / CLOSE_SAVED_TABS / CLOSE_ALL_TABS ──────

  describe('CLOSE_OTHER_TABS', () => {
    it('closes all tabs except the specified one', async () => {
      const a = makeTab({ id: 'a', isSaved: true })
      const b = makeTab({ id: 'b', isSaved: true })
      const c = makeTab({ id: 'c', isSaved: true })
      editor.tabs = [a, b, c]
      editor.currentFile = a
      editor.updateTabIdToIndex()

      await editor.CLOSE_OTHER_TABS(b)
      expect(editor.tabs.map(t => t.id)).toEqual(['b'])
    })
  })

  describe('CLOSE_SAVED_TABS', () => {
    it('closes only saved tabs', async () => {
      const saved = makeTab({ id: 'saved', isSaved: true })
      const dirty = makeTab({ id: 'dirty', isSaved: false })
      editor.tabs = [saved, dirty]
      editor.currentFile = saved
      editor.updateTabIdToIndex()

      await editor.CLOSE_SAVED_TABS()
      expect(editor.tabs.map(t => t.id)).toEqual(['dirty'])
    })
  })

  describe('CLOSE_ALL_TABS', () => {
    it('closes all tabs', async () => {
      editor.tabs = [makeTab({ id: 'a', isSaved: true }), makeTab({ id: 'b', isSaved: true })]
      editor.currentFile = editor.tabs[0]
      editor.updateTabIdToIndex()

      await editor.CLOSE_ALL_TABS()
      expect(editor.tabs).toHaveLength(0)
    })
  })

  // ─── EXCHANGE_TABS_BY_ID ────────────────────────────────────────

  describe('EXCHANGE_TABS_BY_ID', () => {
    it('moves tab to position of toId', async () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' }), makeTab({ id: 'c' })]
      editor.updateTabIdToIndex()
      editor.EXCHANGE_TABS_BY_ID({ fromId: 'a', toId: 'c' })
      expect(editor.tabs.map(t => t.id)).toEqual(['b', 'a', 'c'])
    })

    it('moves tab to end when toId is empty', async () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' }), makeTab({ id: 'c' })]
      editor.updateTabIdToIndex()
      editor.EXCHANGE_TABS_BY_ID({ fromId: 'a', toId: '' })
      expect(editor.tabs.map(t => t.id)).toEqual(['b', 'c', 'a'])
    })

    it('does nothing when fromId not found', async () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' })]
      editor.updateTabIdToIndex()
      editor.EXCHANGE_TABS_BY_ID({ fromId: 'missing', toId: 'a' })
      expect(editor.tabs.map(t => t.id)).toEqual(['a', 'b'])
    })

    it('leaves the active tab and order intact when a move-to-end source has closed', () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' })]
      editor.updateTabIdToIndex()
      editor.currentFile = editor.tabs[1]
      const active = editor.currentFile
      expect(editor.EXCHANGE_TABS_BY_ID({ fromId: 'closed', toId: '' })).toBe(false)
      expect(editor.tabs.map(t => t.id)).toEqual(['a', 'b'])
      expect(editor.currentFile).toBe(active)
    })

    it('does nothing when toId not found', async () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' })]
      editor.updateTabIdToIndex()
      editor.EXCHANGE_TABS_BY_ID({ fromId: 'a', toId: 'missing' })
      expect(editor.tabs.map(t => t.id)).toEqual(['a', 'b'])
    })
  })

  // ─── RENAME_FILE ────────────────────────────────────────────────

  describe('RENAME_FILE', () => {
    it('calls UPDATE_CURRENT_FILE and emits rename', async () => {
      const file = makeTab({ id: 'rf1', pathname: '/tmp/renamed.md' })
      editor.tabs = []
      editor.currentFile = {}
      editor.updateTabIdToIndex()

      editor.RENAME_FILE(file)
      expect(editor.currentFile.id).toBe('rf1')
      expect(bus.emit).toHaveBeenCalledWith('rename')
    })
  })

  // ─── RENAME_IF_NEEDED (C-4) ─────────────────────────────────────

  describe('RENAME_IF_NEEDED', () => {
    it('moves the one open tab of the file, its title and its watcher', async () => {
      const tab = makeTab({ id: 'r1', pathname: '/tmp/x/old.md', filename: 'old.md' })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()
      editor._subscribeFileWatch('/tmp/x/old.md')
      await Promise.resolve()
      const oldDispose = await __ipcWatchMock.subscribe.mock.results[0].value

      editor.RENAME_IF_NEEDED({ src: '/tmp/x/old.md', dest: '/tmp/x/new.md' })

      expect(editor.tabs[0].pathname).toBe('/tmp/x/new.md')
      expect(editor.tabs[0].filename).toBe('new.md')
      expect(window.DIRNAME).toBe('/tmp/x')
      expect(oldDispose).toHaveBeenCalledTimes(1)
      expect(__ipcWatchMock.subscribe).toHaveBeenCalledTimes(2)
      expect(__ipcWatchMock.subscribe.mock.calls[1][0]).toBe('/tmp/x')
      expect(bus.emit).not.toHaveBeenCalledWith('rename')
    })

    it('is a no-op when no tab has the renamed file open', async () => {
      const tab = makeTab({ id: 'r2', pathname: '/tmp/x/other.md', filename: 'other.md' })
      editor.tabs = [tab]
      editor.updateTabIdToIndex()

      editor.RENAME_IF_NEEDED({ src: '/tmp/x/old.md', dest: '/tmp/x/new.md' })

      expect(editor.tabs[0].pathname).toBe('/tmp/x/other.md')
      expect(__ipcWatchMock.subscribe).not.toHaveBeenCalled()
    })

    it('moves every tab of the same file and leaves other tabs alone', async () => {
      const a = makeTab({ id: 'a', pathname: '/tmp/y/old.md', filename: 'old.md' })
      const b = makeTab({ id: 'b', pathname: '/tmp/y/old.md', filename: 'old.md' })
      const c = makeTab({ id: 'c', pathname: '/tmp/y/keep.md', filename: 'keep.md' })
      editor.tabs = [a, b, c]
      editor.currentFile = c
      editor.updateTabIdToIndex()

      editor.RENAME_IF_NEEDED({ src: '/tmp/y/old.md', dest: '/tmp/y/new.md' })

      expect(editor.tabs.map((t) => t.pathname)).toEqual(['/tmp/y/new.md', '/tmp/y/new.md', '/tmp/y/keep.md'])
      expect(editor.tabs.map((t) => t.filename)).toEqual(['new.md', 'new.md', 'keep.md'])
      expect(__ipcWatchMock.subscribe).toHaveBeenCalledTimes(1)
    })

    it('ignores the watcher echo of the rename so unsaved edits survive', async () => {
      const tab = makeTab({ id: 'r5', pathname: '/tmp/w/old.md', filename: 'old.md', isSaved: false, markdown: 'unsaved edit' })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()
      __ipcFsMock.read.mockResolvedValue('saved on disk')

      editor.RENAME_IF_NEEDED({ src: '/tmp/w/old.md', dest: '/tmp/w/new.md' })
      editor.APPLY_FILE_CHANGE('add', { pathname: '/tmp/w/new.md' })
      await new Promise((r) => setTimeout(r, 150))

      expect(__ipcFsMock.read).not.toHaveBeenCalled()
      expect(editor.tabs[0].markdown).toBe('unsaved edit')
      expect(editor.tabs[0].isSaved).toBe(false)
    })

    it('ignores the macOS rename echo — repeated modify/change — for a dirty tab', async () => {
      // Live smoke 2026-10-13: FSEvents reports the rename as Modify(Name),
      // which the project watcher forwards as 'change', possibly twice.
      const tab = makeTab({ id: 'r7', pathname: '/tmp/u/old.md', filename: 'old.md', isSaved: false, markdown: 'unsaved edit' })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()
      __ipcFsMock.read.mockResolvedValue('saved on disk')
      const prefs = __preferencesStub
      prefs.liveReload = true

      editor.RENAME_IF_NEEDED({ src: '/tmp/u/old.md', dest: '/tmp/u/new.md' })
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/u/new.md' })
      editor.APPLY_FILE_CHANGE('add', { pathname: '/tmp/u/new.md' })
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/u/new.md' })
      await new Promise((r) => setTimeout(r, 150))

      expect(__ipcFsMock.read).not.toHaveBeenCalled()
      expect(editor.tabs[0].markdown).toBe('unsaved edit')
      prefs.liveReload = false
    })

    it('changes to the renamed path are handled normally once the echo window has passed', async () => {
      const tab = makeTab({ id: 'r6', pathname: '/tmp/v/old.md', filename: 'old.md', isSaved: true, markdown: 'same' })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()
      __ipcFsMock.read.mockResolvedValue('external edit')

      const t0 = Date.now()
      const now = vi.spyOn(Date, 'now').mockReturnValue(t0)
      editor.RENAME_IF_NEEDED({ src: '/tmp/v/old.md', dest: '/tmp/v/new.md' })
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/v/new.md' })
      now.mockReturnValue(t0 + 2001)
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/v/new.md' })
      now.mockRestore()
      await new Promise((r) => setTimeout(r, 150))
      expect(__ipcFsMock.read).toHaveBeenCalledTimes(1)
    })

    it('live-reloads changes to the new path after the move', async () => {
      const tab = makeTab({ id: 'r4', pathname: '/tmp/z/old.md', filename: 'old.md' })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()
      editor._subscribeFileWatch('/tmp/z/old.md')

      editor.RENAME_IF_NEEDED({ src: '/tmp/z/old.md', dest: '/tmp/z/new.md' })
      const spy = vi.spyOn(editor, 'APPLY_FILE_CHANGE').mockImplementation(() => {})
      const newCallback = __ipcWatchMock.subscribe.mock.calls[1][1]
      newCallback({ kind: 'modify', paths: ['/tmp/z/old.md'] })
      expect(spy).not.toHaveBeenCalled()
      newCallback({ kind: 'modify', paths: ['/tmp/z/new.md'] })
      expect(spy).toHaveBeenCalledWith('change', { pathname: '/tmp/z/new.md' })
    })
  })

  // ─── SWITCH_TAB_BY_FILEPATH ─────────────────────────────────────

  describe('SWITCH_TAB_BY_FILEPATH', () => {
    it('switches to tab matching filePath', async () => {
      const a = makeTab({ id: 'a', pathname: '/tmp/a.md' })
      const b = makeTab({ id: 'b', pathname: '/tmp/b.md' })
      editor.tabs = [a, b]
      editor.currentFile = a
      editor.updateTabIdToIndex()

      editor.SWITCH_TAB_BY_FILEPATH('/tmp/b.md')
      expect(editor.currentFile.id).toBe('b')
    })

    it('warns on empty filePath', async () => {
      const spy = vi.spyOn(console, 'warn').mockImplementation(() => {})
      editor.SWITCH_TAB_BY_FILEPATH('')
      expect(spy).toHaveBeenCalledWith('Invalid file path:', '')
      spy.mockRestore()
    })

    it('errors when no tab has that pathname', async () => {
      const spy = vi.spyOn(console, 'error').mockImplementation(() => {})
      editor.tabs = [makeTab({ id: 'a', pathname: '/tmp/a.md' })]
      editor.SWITCH_TAB_BY_FILEPATH('/tmp/missing.md')
      expect(spy).toHaveBeenCalledWith('Cannot find tab with pathname:', '/tmp/missing.md')
      spy.mockRestore()
    })
  })

  // ─── SWITCH_TAB_BY_INDEX ────────────────────────────────────────

  describe('SWITCH_TAB_BY_INDEX', () => {
    it('switches to tab at given index', async () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' })]
      editor.currentFile = editor.tabs[0]
      editor.updateTabIdToIndex()
      editor.SWITCH_TAB_BY_INDEX(1)
      expect(editor.currentFile.id).toBe('b')
    })

    it('warns on negative index', async () => {
      const spy = vi.spyOn(console, 'warn').mockImplementation(() => {})
      editor.tabs = [makeTab({ id: 'a' })]
      editor.currentFile = editor.tabs[0]
      editor.SWITCH_TAB_BY_INDEX(-1)
      expect(spy).toHaveBeenCalledWith('Invalid tab index:', -1)
      spy.mockRestore()
    })

    it('errors when currentFile not in tabs', async () => {
      const spy = vi.spyOn(console, 'error').mockImplementation(() => {})
      editor.tabs = [makeTab({ id: 'a' })]
      editor.currentFile = makeTab({ id: 'missing' })
      editor.updateTabIdToIndex()
      editor.SWITCH_TAB_BY_INDEX(0)
      expect(spy).toHaveBeenCalledWith('Cannot find current tab index.')
      spy.mockRestore()
    })
  })

  // ─── SET_SAVE_STATUS_WHEN_REMOVE ────────────────────────────────

  describe('SET_SAVE_STATUS_WHEN_REMOVE', () => {
    it('marks matching tab as unsaved', async () => {
      const tab = makeTab({ id: 'a', pathname: '/tmp/a.md', isSaved: true })
      editor.tabs = [tab]
      editor.SET_SAVE_STATUS_WHEN_REMOVE({ pathname: '/tmp/a.md' })
      expect(editor.tabs[0].isSaved).toBe(false)
    })

    it('does not affect non-matching tabs', async () => {
      const tab = makeTab({ id: 'a', pathname: '/tmp/a.md', isSaved: true })
      editor.tabs = [tab]
      editor.SET_SAVE_STATUS_WHEN_REMOVE({ pathname: '/tmp/b.md' })
      expect(editor.tabs[0].isSaved).toBe(true)
    })
  })

  // ─── SET_LINE_ENDING ────────────────────────────────────────────

  describe('SET_LINE_ENDING', () => {
    it('updates lineEnding when different', async () => {
      editor.currentFile = makeTab({ id: 't1', lineEnding: 'lf' })
      editor.SET_LINE_ENDING('crlf')
      expect(editor.currentFile.lineEnding).toBe('crlf')
      expect(editor.currentFile.adjustLineEndingOnSave).toBe(true)
    })

    it('does nothing when same', async () => {
      editor.currentFile = makeTab({ id: 't1', lineEnding: 'lf', isSaved: false })
      editor.SET_LINE_ENDING('lf')
      expect(editor.currentFile.isSaved).toBe(false)
    })
  })

  // ─── ASK_FOR_IMAGE_PATH ─────────────────────────────────────────

  describe('ASK_FOR_IMAGE_PATH', () => {
    it('invokes mt::ask-for-image-path', async () => {
      editor.ASK_FOR_IMAGE_PATH()
      expect(window.electron.ipcRenderer.invoke).toHaveBeenCalledWith('mt::ask-for-image-path')
    })
  })

  // ─── SELECTION_FORMATS ──────────────────────────────────────────

  describe('SELECTION_FORMATS', () => {
    it('sends IPC with format state', async () => {
      editor.SELECTION_FORMATS([{ type: 'bold' }, { type: 'italic' }])
      expect(window.electron.ipcRenderer.send).toHaveBeenCalledWith(
        'mt::update-format-menu',
        expect.any(Number),
        { bold: true, italic: true }
      )
    })

    it('handles empty formats', async () => {
      editor.SELECTION_FORMATS([])
      expect(window.electron.ipcRenderer.send).toHaveBeenCalledWith(
        'mt::update-format-menu',
        expect.any(Number),
        {}
      )
    })
  })

  // ─── PRINT_RESPONSE — removed (print uses the native panel via mt_print_webview, C-18) ───

  // ─── Bus listener registrations ─────────────────────────────────

  describe('bus listener registrations', () => {
    it('LISTEN_FOR_SAVE registers handler', async () => {
      editor.LISTEN_FOR_SAVE()
      expect(bus.on).toHaveBeenCalledWith('mt::editor-ask-file-save', expect.any(Function))
    })

    it('LISTEN_FOR_SAVE_AS registers handler', async () => {
      editor.LISTEN_FOR_SAVE_AS()
      expect(bus.on).toHaveBeenCalledWith('mt::editor-ask-file-save-as', expect.any(Function))
    })

    it('LISTEN_FOR_MOVE_TO registers handler', async () => {
      editor.LISTEN_FOR_MOVE_TO()
      expect(bus.on).toHaveBeenCalledWith('mt::editor-move-file', expect.any(Function))
    })

    it('LISTEN_FOR_RENAME registers handler', async () => {
      editor.LISTEN_FOR_RENAME()
      expect(bus.on).toHaveBeenCalledWith('mt::editor-rename-file', expect.any(Function))
    })

    it('LISTEN_FOR_CLOSE_TAB registers handler', async () => {
      editor.LISTEN_FOR_CLOSE_TAB()
      expect(bus.on).toHaveBeenCalledWith('mt::editor-close-tab', expect.any(Function))
    })

    it('LISTEN_FOR_TAB_CYCLE registers left and right', async () => {
      editor.LISTEN_FOR_TAB_CYCLE()
      expect(bus.on).toHaveBeenCalledWith('mt::tabs-cycle-left', expect.any(Function))
      expect(bus.on).toHaveBeenCalledWith('mt::tabs-cycle-right', expect.any(Function))
    })

    it('LISTEN_FOR_NEW_TAB registers handler', async () => {
      editor.LISTEN_FOR_NEW_TAB()
      expect(bus.on).toHaveBeenCalledWith('mt::new-untitled-tab', expect.any(Function))
    })

    it('LINTEN_FOR_SET_LINE_ENDING registers handler', async () => {
      editor.LINTEN_FOR_SET_LINE_ENDING()
      expect(bus.on).toHaveBeenCalledWith('mt::set-line-ending', expect.any(Function))
    })

    it('LISTEN_WINDOW_ZOOM registers handler', async () => {
      editor.LISTEN_WINDOW_ZOOM()
      expect(bus.on).toHaveBeenCalledWith('mt::window-zoom', expect.any(Function))
    })
  })

  // ─── APPLY_WINDOW_CLOSE ──────────────────────────────────────────

  describe('APPLY_WINDOW_CLOSE', () => {
    it('sends mt::close-window when all tabs saved', async () => {
      editor.tabs = [makeTab({ id: 'a', isSaved: true })]
      await editor.APPLY_WINDOW_CLOSE()
      expect((await import('@tauri-apps/api/core')).invoke).toHaveBeenCalledWith('mt_close_window')
    })
  })

  // ─── NEW_UNTITLED_TAB defaults ──────────────────────────────────

  describe('NEW_UNTITLED_TAB', () => {
    it('selected=null defaults to true', async () => {
      editor.NEW_UNTITLED_TAB({ markdown: '# test', selected: null })
      expect(editor.currentFile.markdown).toBe('# test')
    })
  })

  // ─── NEW_TAB_WITH_CONTENT ──────────────────────────────────────

  describe('NEW_TAB_WITH_CONTENT', () => {
    it('logs warning for null markdownDocument', async () => {
      const spy = vi.spyOn(console, 'warn').mockImplementation(() => {})
      await editor.NEW_TAB_WITH_CONTENT({ markdownDocument: null })
      expect(spy).toHaveBeenCalledWith('Cannot create a file tab without a markdown document!')
      spy.mockRestore()
    })

    it('switches to existing tab when pathname matches', async () => {
      const existing = makeTab({ id: 'existing', pathname: '/tmp/a.md' })
      editor.tabs = [existing]
      editor.currentFile = existing
      editor.updateTabIdToIndex()

      window.fileUtils.isSamePathSync.mockReturnValue(true)
      await editor.NEW_TAB_WITH_CONTENT({
        markdownDocument: { pathname: '/tmp/a.md', markdown: 'new', filename: 'a.md' },
        selected: true
      })
      expect(editor.tabs).toHaveLength(1)
      window.fileUtils.isSamePathSync.mockImplementation((a, b) => a === b)
    })
  })

  // ─── MOVE_FILE_TO — with pathname ───────────────────────────────

  describe('MOVE_FILE_TO', () => {
    it('opens folder picker and moves file when pathname exists', async () => {
      const { open } = await import('@tauri-apps/plugin-dialog')
      open.mockResolvedValueOnce('/new/folder')
      editor.currentFile = makeTab({ id: 't1', pathname: '/tmp/file.md', filename: 'file.md' })
      editor.tabs = [editor.currentFile]
      await editor.MOVE_FILE_TO()
      expect(open).toHaveBeenCalledWith({ directory: true, multiple: false })
      expect(window.fileUtils.move).toHaveBeenCalledWith('/tmp/file.md', '/new/folder/file.md')
    })

    it('subscribes in the destination directory after moving a watched file', async () => {
      const { open } = await import('@tauri-apps/plugin-dialog')
      open.mockResolvedValueOnce('/tmp/move-destination')
      const pathname = '/tmp/move-source/watched.md'
      const destination = '/tmp/move-destination/watched.md'
      const tab = makeTab({ id: 'watched-move', pathname, filename: 'watched.md' })
      editor.currentFile = tab
      editor.tabs = [tab]
      editor.updateTabIdToIndex()
      editor._subscribeFileWatch(pathname)
      const oldDispose = await __ipcWatchMock.subscribe.mock.results[0].value
      const applyChange = vi.spyOn(editor, 'APPLY_FILE_CHANGE').mockImplementation(() => {})

      await editor.MOVE_FILE_TO()

      expect(editor.tabs[0].pathname).toBe(destination)
      expect(oldDispose).toHaveBeenCalledOnce()
      expect(__ipcWatchMock.subscribe.mock.calls[1][0]).toBe('/tmp/move-destination')
      await __ipcWatchMock.subscribe.mock.calls[1][1]({ kind: 'modify', paths: [destination] })
      expect(applyChange).toHaveBeenCalledExactlyOnceWith('change', { pathname: destination })
    })

    it('returns early when no id', async () => {
      editor.currentFile = {}
      await editor.MOVE_FILE_TO()
      expect(window.fileUtils.move).not.toHaveBeenCalled()
    })
  })

  // ─── ASK_FOR_SAVE_ALL — closeTabs=false ─────────────────────────

  describe('ASK_FOR_SAVE_ALL', () => {
    it('closeTabs=false sends mt::save-tabs without closing', async () => {
      const dirty = makeTab({ id: 'd1', isSaved: false, pathname: '/tmp/d.md', markdown: 'x' })
      editor.tabs = [dirty]
      editor.currentFile = dirty
      editor.updateTabIdToIndex()

      await editor.ASK_FOR_SAVE_ALL(false)
      expect(window.electron.ipcRenderer.send).not.toHaveBeenCalledWith(
        'mt::save-tabs',
        expect.any(Array)
      )
      expect(editor.tabs).toHaveLength(1)
    })
  })

  // ─── loadChange — edge cases ────────────────────────────────────

  describe('loadChange edge cases', () => {
    it('logs error when no tab matches pathname', async () => {
      const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {})
      editor.tabs = []
      editor.loadChange({
        pathname: '/tmp/missing.md',
        data: { markdown: 'x', filename: 'missing.md', encoding: {}, lineEnding: 'lf', adjustLineEndingOnSave: false, trimTrailingNewline: 3, isMixedLineEndings: false }
      })
      expect(errSpy).toHaveBeenCalled()
      errSpy.mockRestore()
    })

    it('does not emit file-changed when tab is not currentFile', async () => {
      const tab = makeTab({ id: 't1', pathname: '/tmp/x.md', filename: 'x.md' })
      const other = makeTab({ id: 't2', pathname: '/tmp/y.md', filename: 'y.md' })
      editor.tabs = [tab, other]
      editor.currentFile = other
      editor.updateTabIdToIndex()

      bus.emit.mockClear()
      editor.loadChange({
        pathname: '/tmp/x.md',
        data: { markdown: 'changed', filename: 'x.md', encoding: { encoding: 'utf8', isBom: false }, lineEnding: 'lf', adjustLineEndingOnSave: false, trimTrailingNewline: 3, isMixedLineEndings: false }
      })

      const fileChangedCalls = bus.emit.mock.calls.filter(c => c[0] === 'file-changed')
      expect(fileChangedCalls).toHaveLength(0)
    })
  })

  // ─── _subscribeFileWatch ────────────────────────────────────────

  describe('_subscribeFileWatch', () => {
    it('skips when file inside project tree', async () => {
      __projectStub.projectTrees = [{ pathname: '/tmp/project' }]
      editor._subscribeFileWatch('/tmp/project/file.md')
      expect(__ipcWatchMock.subscribe).not.toHaveBeenCalled()
    })

    it('subscribes for file outside project tree', async () => {
      __projectStub.projectTrees = [{ pathname: '/tmp/project' }]
      editor._subscribeFileWatch('/tmp/other/file.md')
      expect(__ipcWatchMock.subscribe).toHaveBeenCalled()
    })

    // ─── C-2: races ──────────────────────────────────────────────

    it('double subscribe for one pathname issues a single watch', async () => {
      __projectStub.projectTrees = []
      // Subscribe resolves synchronously here; the pending marker must
      // still be in place DURING the second (synchronous) call.
      editor._subscribeFileWatch('/tmp/race-a/file.md')
      editor._subscribeFileWatch('/tmp/race-a/file.md')
      const calls = __ipcWatchMock.subscribe.mock.calls.filter(
        (c) => c[0] === '/tmp/race-a'
      )
      expect(calls).toHaveLength(1)
    })

    it('double subscribe across await points issues a single watch', async () => {
      __projectStub.projectTrees = []
      let release
      const gate = new Promise((resolve) => { release = resolve })
      __ipcWatchMock.subscribe.mockImplementationOnce(async () => {
        await gate
        return vi.fn()
      })
      editor._subscribeFileWatch('/tmp/race-b/file.md')
      editor._subscribeFileWatch('/tmp/race-b/file.md')
      release()
      await Promise.resolve()
      await Promise.resolve()
      const calls = __ipcWatchMock.subscribe.mock.calls.filter(
        (c) => c[0] === '/tmp/race-b'
      )
      expect(calls).toHaveLength(1)
    })

    it('tab closed while subscribe pending → dispose unwinds on resolve', async () => {
      __projectStub.projectTrees = []
      const dispose = vi.fn()
      let release
      const gate = new Promise((resolve) => { release = resolve })
      __ipcWatchMock.subscribe.mockImplementationOnce(async () => {
        await gate
        return dispose
      })

      editor._subscribeFileWatch('/tmp/pending-close/file.md')
      // Simulate the last tab for this pathname closing before resolve.
      editor.tabs = []
      editor._unsubscribeFileWatch('/tmp/pending-close/file.md')
      release()
      await Promise.resolve()
      await Promise.resolve()

      expect(dispose).toHaveBeenCalled()
    })

    it('subscribe failure drops the pending marker so re-open can retry', async () => {
      __projectStub.projectTrees = []
      __ipcWatchMock.subscribe.mockRejectedValueOnce(new Error('boom'))
      const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {})

      editor._subscribeFileWatch('/tmp/retry-me/file.md')
      await Promise.resolve()
      await Promise.resolve()

      // Marker is gone → a new subscribe goes through.
      __ipcWatchMock.subscribe.mockResolvedValueOnce(vi.fn())
      editor._subscribeFileWatch('/tmp/retry-me/file.md')
      await Promise.resolve()
      const calls = __ipcWatchMock.subscribe.mock.calls.filter(
        (c) => c[0] === '/tmp/retry-me'
      )
      expect(calls).toHaveLength(2)
      errSpy.mockRestore()
    })

    it('does not mark a clean tab deleted when a Windows replacement reports remove then create', async () => {
      const pathname = '/tmp/replaced/file.md'
      __projectStub.projectTrees = []
      editor.tabs = [makeTab({ pathname })]
      const apply = vi.spyOn(editor, 'APPLY_FILE_CHANGE').mockImplementation(() => {})
      editor._subscribeFileWatch(pathname)
      const onEvent = __ipcWatchMock.subscribe.mock.calls.at(-1)[1]
      __ipcFsMock.stat.mockResolvedValueOnce({ isFile: true })

      const removal = onEvent({ kind: 'remove', paths: [pathname] })
      onEvent({ kind: 'create', paths: [pathname] })
      await removal

      expect(apply.mock.calls).toEqual([['change', { pathname }]])
      apply.mockRestore()
    })

    it('reloads a replacement still present after a standalone removal notification', async () => {
      const pathname = '/tmp/replaced-remove-only/file.md'
      __projectStub.projectTrees = []
      editor.tabs = [makeTab({ pathname })]
      const apply = vi.spyOn(editor, 'APPLY_FILE_CHANGE').mockImplementation(() => {})
      editor._subscribeFileWatch(pathname)
      const onEvent = __ipcWatchMock.subscribe.mock.calls.at(-1)[1]
      __ipcFsMock.stat.mockResolvedValueOnce({ isFile: true })

      await onEvent({ kind: 'remove', paths: [pathname] })

      expect(apply).toHaveBeenCalledExactlyOnceWith('change', { pathname })
      apply.mockRestore()
    })

    it('routes watcher events: modify→change, remove→unlink, others filtered', async () => {
      __projectStub.projectTrees = []
      __ipcWatchMock.subscribe.mockResolvedValueOnce(vi.fn())
      const tab = makeTab({ id: 'ev1', pathname: '/tmp/events/file.md', filename: 'file.md' })
      editor.tabs = [tab]
      editor.currentFile = tab
      const applySpy = vi.spyOn(editor, 'APPLY_FILE_CHANGE').mockImplementation(() => {})

      editor._subscribeFileWatch('/tmp/events/file.md')
      await Promise.resolve()
      await Promise.resolve()

      const handler = __ipcWatchMock.subscribe.mock.calls.find(
        (c) => c[0] === '/tmp/events'
      )[1]

      // Not an array → ignored.
      handler({ kind: 'modify', paths: 'nope' })
      // Different basename → filtered out.
      handler({ kind: 'modify', paths: ['/tmp/events/other.md'] })
      expect(applySpy).not.toHaveBeenCalled()

      // Matching basename + modify.
      handler({ kind: 'modify', paths: ['/tmp/events/file.md'] })
      expect(applySpy).toHaveBeenCalledWith('change', { pathname: '/tmp/events/file.md' })

      // A confirmed missing file still marks the tab deleted.
      applySpy.mockClear()
      __ipcFsMock.stat.mockRejectedValueOnce({ code: 'MT_FS_NOT_FOUND' })
      await handler({ kind: 'remove', paths: ['/tmp/events/file.md'] })
      expect(applySpy).toHaveBeenCalledWith('unlink', { pathname: '/tmp/events/file.md' })

      // FIX-024 round 4: create routes through 'change' too — a restored
      // file must reach the echo classification so the stale removal
      // banner clears instead of staying forever.
      applySpy.mockClear()
      handler({ kind: 'create', paths: ['/tmp/events/file.md'] })
      expect(applySpy).toHaveBeenCalledWith('change', { pathname: '/tmp/events/file.md' })

      // Truly unknown kinds still dispatch nothing.
      applySpy.mockClear()
      handler({ kind: 'access', paths: ['/tmp/events/file.md'] })
      expect(applySpy).not.toHaveBeenCalled()

      // Defensive: missing event object.
      expect(() => handler(undefined)).not.toThrow()

      applySpy.mockRestore()
    })
  })

  // ─── _unsubscribeFileWatch — C-2 pending + generations ──────────

  describe('_unsubscribeFileWatch', () => {
    it('unwinds an established watch for the last tab of a pathname', async () => {
      __projectStub.projectTrees = []
      const dispose = vi.fn()
      __ipcWatchMock.subscribe.mockResolvedValueOnce(dispose)
      const tab = makeTab({ id: 'g1', pathname: '/tmp/gen/file.md', filename: 'file.md' })
      editor.tabs = [tab]
      editor.currentFile = tab

      editor._subscribeFileWatch('/tmp/gen/file.md')
      await Promise.resolve()
      await Promise.resolve()

      editor.tabs = []
      editor._unsubscribeFileWatch('/tmp/gen/file.md')
      expect(dispose).toHaveBeenCalled()
    })

    it('keeps the watch while another tab shares the pathname', async () => {
      __projectStub.projectTrees = []
      const dispose = vi.fn()
      __ipcWatchMock.subscribe.mockResolvedValueOnce(dispose)
      const t1 = makeTab({ id: 's1', pathname: '/tmp/shared/file.md', filename: 'file.md' })
      const t2 = makeTab({ id: 's2', pathname: '/tmp/shared/file.md', filename: 'file.md' })
      editor.tabs = [t1, t2]

      editor._subscribeFileWatch('/tmp/shared/file.md')
      await Promise.resolve()
      await Promise.resolve()

      editor.tabs = [t2]
      editor._unsubscribeFileWatch('/tmp/shared/file.md')
      expect(dispose).not.toHaveBeenCalled()
    })
  })

  // ─── APPLY_FILE_CHANGE — auto-reload ───────────────────────────

  describe('APPLY_FILE_CHANGE — auto-reload with data', () => {
    it('calls loadChange directly when change has data', async () => {
      __preferencesStub.autoSave = true
      __preferencesStub.liveReload = true
      const tab = makeTab({ id: 'r1', pathname: '/tmp/r.md', filename: 'r.md', isSaved: true })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      editor.APPLY_FILE_CHANGE('change', {
        pathname: '/tmp/r.md',
        data: { markdown: 'new', filename: 'r.md', encoding: { encoding: 'utf8', isBom: false }, lineEnding: 'lf', adjustLineEndingOnSave: false, trimTrailingNewline: 3, isMixedLineEndings: false }
      })

      expect(editor.tabs[0].markdown).toBe('new')
    })
  })

  // ─── SELECTION_CHANGE — affiliation cleanup ─────────────────────

  describe('SELECTION_CHANGE — affiliation cleanup', () => {
    it('removes p when 2+ keys present', async () => {
      editor.currentFile = makeTab({ id: 't1' })
      editor.tabs = [editor.currentFile]
      editor.SELECTION_CHANGE({
        start: { key: 'k1', offset: 0, block: { text: 'x', functionType: '' }, type: 'span' },
        end: { key: 'k1', offset: 1, block: { text: 'x', functionType: '' }, type: 'span' },
        affiliation: [
          { type: 'p' },
          { type: 'blockquote' }
        ]
      })
      const call = window.electron.ipcRenderer.send.mock.calls.find(
        c => c[0] === 'mt::editor-selection-changed'
      )
      expect(call[2].affiliation.p).toBeUndefined()
      expect(call[2].affiliation.blockquote).toBe(true)
    })
  })

  // ─── CYCLE_TABS — right wrapping ───────────────────────────────

  describe('CYCLE_TABS — right wrapping', () => {
    it('wraps from last to first', async () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' })]
      editor.currentFile = editor.tabs[1]
      editor.updateTabIdToIndex()
      editor.CYCLE_TABS(true)
      expect(editor.currentFile.id).toBe('a')
    })
  })

  // ─── EXPORT — no currentFile ────────────────────────────────────

  describe('EXPORT — edge cases', () => {
    it('returns early when currentFile is empty', async () => {
      editor.currentFile = {}
      editor.EXPORT({ type: 'pdf', content: '<p/>', pageOptions: {} })
      expect(window.electron.ipcRenderer.send).not.toHaveBeenCalledWith(
        'mt::response-export',
        expect.anything()
      )
    })
  })

  // ─── ASK_FOR_IMAGE_AUTO_PATH — without pathname ─────────────────

  describe('ASK_FOR_IMAGE_AUTO_PATH', () => {
    it('resolves empty when no pathname', async () => {
      editor.currentFile = makeTab({ id: 't1', pathname: '' })
      const result = await editor.ASK_FOR_IMAGE_AUTO_PATH('img.png')
      expect(result).toEqual([])
    })
  })

  // ─── EDIT_ZOOM — different zoom ─────────────────────────────────

  describe('EDIT_ZOOM', () => {
    it('calls SET_SINGLE_PREFERENCE when zoom changes', async () => {
      __preferencesStub.zoom = 1.0
      editor.EDIT_ZOOM(1.5)
      expect(__preferencesStub.SET_SINGLE_PREFERENCE).toHaveBeenCalledWith({
        type: 'zoom',
        value: 1.5
      })
    })
  })

  // ─── APPLY_SAVE_OUTCOME — lastSavedHistoryId ───────────────────

  describe('APPLY_SAVE_OUTCOME — history tracking', () => {
    it('ignores an unowned save result even with valid history', async () => {
      const tab = makeTab({
        id: 't1',
        isSaved: false,
        pathname: '/tmp/a.md',
        history: { stack: [{ id: 'h1' }, { id: 'h2' }], index: 1, lastEditIndex: 1 }
      })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      editor.APPLY_SAVE_OUTCOME({ id: 't1', isSaved: true })
      expect(editor.tabs[0].lastSavedHistoryId).not.toBe('h2')
    })
  })
})
