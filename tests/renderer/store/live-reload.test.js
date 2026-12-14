/**
 * M-032 live-reload — store-level tests for editor.js
 * APPLY_FILE_CHANGE async disk-read path + loadChange cursor/scrollTop
 * preservation + hash-skip + liveReload preference integration.
 *
 * Covers the key M-032 behaviors:
 *   1. loadChange preserves cursor and scrollTop across reload
 *   2. APPLY_FILE_CHANGE reads file via ipcFs when change.data is missing
 *   3. Hash-skip: same content doesn't trigger loadChange
 *   4. liveReload preference off skips reload for clean tabs
 *   5. Dirty tabs are never auto-reloaded, including preview/watch tabs
 *   6. previewMode tabs always auto-reload (M-033 integration)
 *   7. C-2 follow-up: the file-changed reload carries contentReloaded: true
 *      so editor.vue clamps the preserved scrollTop into the new range
 *
 * Pitfall mitigations (Phase-4 wave 1 conventions):
 *   #1 — sibling stores stubbed as plain objects
 *   #2 — bus singleton mocked at both @/bus and ../bus
 *   #4 — i18n / commands / element-plus stubbed so muya never loads
 */

import { setupTestPinia } from '../pinia'

// ─── module-level mocks (must precede dynamic store import) ───────────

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

vi.mock('element-plus', () => ({
  ElMessageBox: {
    confirm: vi.fn(async () => 'confirm'),
    alert: vi.fn(async () => undefined)
  }
}))

vi.mock('@/commands', () => ({
  FileEncodingCommand: class {},
  LineEndingCommand: class {},
  QuickOpenCommand: class {},
  TrailingNewlineCommand: class {}
}))

// M-032: mock ipcFs for the async disk-read path in APPLY_FILE_CHANGE.
// FIX-024 round 4: the per-file watch mock captures handlers so the
// create-routing test can drive the subscription callback directly.
const __ipcWatchMock = {
  subscribe: vi.fn(async () => async () => {})
}
const __ipcFsMock = {
  read: vi.fn(async () => 'mocked content'),
  write: vi.fn(),
  stat: vi.fn(),
  readdir: vi.fn(),
  unlink: vi.fn()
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

const __preferencesStub = {
  autoSave: false,
  autoSaveDelay: 5000,
  liveReload: true,
  defaultEncoding: 'utf8',
  endOfLine: 'lf',
  zoom: 1,
  previewModeOnFinderOpen: true,
  SET_USER_PREFERENCE: vi.fn(),
  SET_MODE: vi.fn(),
  SET_SINGLE_PREFERENCE: vi.fn()
}
const __projectStub = { projectTree: null }
const __layoutStub = {
  rightColumn: 'files',
  showSideBar: false,
  showTabBar: false,
  SET_LAYOUT: vi.fn(function (p) {
    Object.assign(__layoutStub, p)
  }),
  DISPATCH_LAYOUT_MENU_ITEMS: vi.fn(),
  REQUEST_INITIAL_WINDOW_RESIZE: vi.fn()
}
const __mainStub = {
  init: false,
  SET_INITIALIZED: vi.fn(function () {
    __mainStub.init = true
  })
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

// ─── test suite ───────────────────────────────────────────────────────

describe('store/editor — M-032 live-reload', () => {
  let editor
  let bus

  beforeEach(async () => {
    vi.useFakeTimers()
    setupTestPinia()

    // Reset stub state per test.
    __preferencesStub.autoSave = false
    __preferencesStub.liveReload = true
    __preferencesStub.previewModeOnFinderOpen = true
    __ipcFsMock.read.mockReset()
    __ipcFsMock.read.mockResolvedValue('new disk content')

    const editorMod = await import('@/store/editor')
    editorMod.__resetBootPhase()
    editor = editorMod.useEditorStore()
    editor.END_BOOT_PHASE()

    bus = (await import('@/bus')).default
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  // ─── helpers ───────────────────────────────────────────────────────

  function makeTab(overrides = {}) {
    return {
      id: overrides.id ?? 'tab-1',
      filename: overrides.filename ?? 'test.md',
      pathname: overrides.pathname ?? '/tmp/test.md',
      markdown: overrides.markdown ?? '# original',
      isSaved: overrides.isSaved ?? true,
      encoding: { encoding: 'utf8', isBom: false },
      lineEnding: 'lf',
      adjustLineEndingOnSave: false,
      trimTrailingNewline: 3,
      history: { stack: [], index: -1, lastEditIndex: -1 },
      cursor: overrides.cursor ?? { line: 5, ch: 10 },
      muyaIndexCursor: overrides.muyaIndexCursor ?? null,
      wordCount: { paragraph: 0, word: 0, character: 0, all: 0 },
      searchMatches: { index: -1, matches: [], value: '' },
      notifications: [],
      scrollTop: overrides.scrollTop ?? 42,
      previewMode: overrides.previewMode ?? false,
      ...overrides
    }
  }

  function seedTab(overrides = {}) {
    const tab = makeTab(overrides)
    editor.tabs = [tab]
    editor.currentFile = tab
    editor.updateTabIdToIndex()
    return tab
  }

  function dataChange(markdown) {
    return { pathname: '/tmp/test.md', data: { ...makeTab(), markdown } }
  }

  describe('APPLY_FILE_CHANGE — async ownership and duplicate events', () => {
    it('skips identical direct-data events without a reload emit', () => {
      seedTab({ markdown: '# same' })
      bus.emit.mockClear()
      editor.APPLY_FILE_CHANGE('change', dataChange('# same'))
      expect(bus.emit).not.toHaveBeenCalledWith('file-changed', expect.anything())
    })

    it('keeps the newer event when an older disk read resolves last', async () => {
      seedTab()
      let finishOldRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { finishOldRead = resolve }))
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(100)
      editor.APPLY_FILE_CHANGE('change', dataChange('# newer event'))
      finishOldRead('# stale event')
      await vi.advanceTimersByTimeAsync(0)
      expect(editor.tabs[0].markdown).toBe('# newer event')
    })

    it('does not overwrite a reopened tab when the generation number is reused', async () => {
      seedTab()
      let finishOldRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { finishOldRead = resolve }))
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(100)
      editor.tabs = []
      editor.currentFile = {}
      editor._unsubscribeFileWatch('/tmp/test.md')
      seedTab({ id: 'replacement', markdown: '# reopened' })
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      finishOldRead('# stale closed tab')
      await vi.advanceTimersByTimeAsync(0)
      expect(editor.tabs[0].markdown).toBe('# reopened')
      await vi.advanceTimersByTimeAsync(100)
      expect(editor.tabs[0].markdown).toBe('new disk content')
    })

    it.each([true, false])('ignores a read from the old path after renaming a tab (saved: %s)', async (isSaved) => {
      const oldPath = '/tmp/test.md'
      const newPath = '/tmp/renamed-during-read.md'
      const savedFormat = { encoding: 'utf8', isBom: false, lineEnding: 'crlf', finalNewline: 3 }
      seedTab({ isSaved, markdown: '# current text', savedMarkdown: '# saved text', savedFormat })
      let finishOldRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { finishOldRead = resolve }))
      bus.emit.mockClear()

      const oldChange = editor.APPLY_FILE_CHANGE('change', { pathname: oldPath })
      await vi.advanceTimersByTimeAsync(100)
      expect(__ipcFsMock.read).toHaveBeenCalledWith(oldPath)
      editor.RENAME_IF_NEEDED({ src: oldPath, dest: newPath })
      finishOldRead('# stale contents\n')
      await vi.advanceTimersByTimeAsync(150)
      await oldChange

      expect(editor.tabs[0]).toMatchObject({
        pathname: newPath,
        markdown: '# current text',
        savedMarkdown: '# saved text',
        savedFormat,
        isSaved,
        notifications: []
      })
      expect(bus.emit).not.toHaveBeenCalledWith('file-changed', expect.anything())
    })

    it.each(['data', 'disk'])('consumes an explicit reload choice only once (%s)', async (source) => {
      seedTab({ isSaved: false, markdown: '# local' })
      editor.APPLY_FILE_CHANGE('change', source === 'data'
        ? dataChange('# external') : { pathname: '/tmp/test.md' })
      const action = editor.tabs[0].notifications[0].action
      action(true)
      await vi.advanceTimersByTimeAsync(150)
      editor.tabs[0].markdown = '# edited after reload'
      editor.tabs[0].isSaved = false
      action(true)
      await vi.advanceTimersByTimeAsync(150)
      expect(editor.tabs[0].markdown).toBe('# edited after reload')
    })

    it('rereads after a local edit and save while the old read is pending', async () => {
      seedTab()
      let finishOldRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { finishOldRead = resolve }))
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(100)
      editor.tabs[0].markdown = '# newly saved'
      editor.tabs[0].contentRevision = 1
      editor.tabs[0].isSaved = true
      __ipcFsMock.read.mockResolvedValue('# newly saved')
      finishOldRead('# disk before save')
      await vi.advanceTimersByTimeAsync(150)
      expect(editor.tabs[0].markdown).toBe('# newly saved')
      expect(editor.tabs[0].isSaved).toBe(true)
      expect(editor.tabs[0].notifications).toHaveLength(0)
    })

    it('coalesces repeated dirty events into one current conflict choice', () => {
      seedTab({ isSaved: false, markdown: '# local' })
      editor.APPLY_FILE_CHANGE('change', dataChange('# external one'))
      const oldAction = editor.tabs[0].notifications[0]?.action
      editor.APPLY_FILE_CHANGE('change', dataChange('# external two'))
      expect(editor.tabs[0].markdown).toBe('# local')
      expect(editor.tabs[0].notifications).toHaveLength(1)
      oldAction(true)
      expect(editor.tabs[0].markdown).toBe('# local')
      editor.tabs[0].notifications[0].action(true)
      expect(editor.tabs[0].markdown).toBe('# external two')
    })
  })

  // ─── loadChange: cursor/scrollTop preservation ───────────────────

  describe('loadChange — cursor/scrollTop preservation', () => {
    it('preserves cursor and scrollTop across reload', () => {
      const tab = seedTab({
        cursor: { line: 10, ch: 5 },
        scrollTop: 200
      })

      editor.loadChange({
        pathname: '/tmp/test.md',
        data: {
          markdown: 'reloaded content',
          filename: 'test.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'lf',
          adjustLineEndingOnSave: false,
          trimTrailingNewline: 3,
          isMixedLineEndings: false
        }
      })

      expect(editor.tabs[0].markdown).toBe('reloaded content')
      // Cursor and scroll must be preserved (not reset to defaults).
      expect(editor.tabs[0].cursor).toEqual({ line: 10, ch: 5 })
      expect(editor.tabs[0].scrollTop).toBe(200)
    })

    it('emits file-changed with preserved cursor when tab is current', () => {
      seedTab({
        cursor: { line: 3, ch: 7 },
        scrollTop: 99
      })

      editor.loadChange({
        pathname: '/tmp/test.md',
        data: {
          markdown: 'updated',
          filename: 'test.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'lf',
          adjustLineEndingOnSave: false,
          trimTrailingNewline: 3,
          isMixedLineEndings: false
        }
      })

      expect(bus.emit).toHaveBeenCalledWith(
        'file-changed',
        expect.objectContaining({
          cursor: { line: 3, ch: 7 },
          scrollTop: 99
        })
      )
    })

    it('marks the file-changed reload as contentReloaded so the editor clamps the scroll restore', () => {
      const tab = seedTab({ scrollTop: 5000, blocks: [{ key: 'stale-block' }] })

      editor.loadChange({
        pathname: '/tmp/test.md',
        data: {
          markdown: 'shorter on disk',
          filename: 'test.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'lf',
          adjustLineEndingOnSave: false,
          trimTrailingNewline: 3,
          isMixedLineEndings: false
        }
      })

      // The raw offset is still preserved in tab state; the flag tells
      // editor.vue to clamp it into the reloaded document's range.
      expect(editor.tabs[0].scrollTop).toBe(5000)
      // Stale muya blocks of the pre-edit document must NOT survive: tab
      // activation renders tab.blocks when present, which would resurrect
      // the old document over the reloaded markdown.
      expect(editor.tabs[0].blocks).toBeUndefined()
      expect(bus.emit).toHaveBeenCalledWith(
        'file-changed',
        expect.objectContaining({
          scrollTop: 5000,
          contentReloaded: true
        })
      )
    })

    it('stamps a background tab and forwards the stamp on later activation (no double restore)', () => {
      // Current tab is a different file; the reloaded tab is in background.
      const background = seedTab({ id: 'tab-2', pathname: '/tmp/test.md', scrollTop: 3000, blocks: [{ key: 'stale-block' }] })
      const current = makeTab({ id: 'tab-1', pathname: '/tmp/other.md' })
      editor.tabs = [current, background]
      editor.currentFile = current
      editor.updateTabIdToIndex()
      bus.emit.mockClear()

      editor.loadChange({
        pathname: '/tmp/test.md',
        data: {
          markdown: 'shorter on disk',
          filename: 'test.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'lf',
          adjustLineEndingOnSave: false,
          trimTrailingNewline: 3,
          isMixedLineEndings: false
        }
      })

      // Background reload: no immediate file-changed emit, but the tab is
      // stamped so activation routes through the reload clamp, and the
      // stale muya blocks are dropped so activation renders the reloaded
      // markdown instead of the pre-edit document.
      expect(bus.emit).not.toHaveBeenCalled()
      expect(background.contentReloaded).toBe(true)
      expect(background.blocks).toBeUndefined()

      editor.UPDATE_CURRENT_FILE(background)

      expect(bus.emit).toHaveBeenCalledWith(
        'file-changed',
        expect.objectContaining({
          id: 'tab-2',
          scrollTop: 3000,
          contentReloaded: true
        })
      )
      // The stamp is consumed — a later same-document restore keeps the
      // padding-preserving path.
      expect(background.contentReloaded).toBe(false)
    })

    it('preserves muyaIndexCursor across reload', () => {
      seedTab({
        muyaIndexCursor: { blockIndex: 2, offset: 5 }
      })

      editor.loadChange({
        pathname: '/tmp/test.md',
        data: {
          markdown: 'new text',
          filename: 'test.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'lf',
          adjustLineEndingOnSave: false,
          trimTrailingNewline: 3,
          isMixedLineEndings: false
        }
      })

      expect(editor.tabs[0].muyaIndexCursor).toEqual({ blockIndex: 2, offset: 5 })
    })
  })

  // ─── APPLY_FILE_CHANGE: ipcFs disk-read path ────────────────────

  describe('APPLY_FILE_CHANGE — ipcFs disk-read path', () => {
    it('reads file via ipcFs.read when change.data is missing', async () => {
      seedTab({ markdown: '# original' })
      __ipcFsMock.read.mockResolvedValue('# from disk')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      // The 100ms settle delay is driven by setTimeout — advance timers.
      await vi.advanceTimersByTimeAsync(150)

      expect(__ipcFsMock.read).toHaveBeenCalledWith('/tmp/test.md')
      expect(editor.tabs[0].markdown).toBe('# from disk')
    })

    it('uses change.data directly when present (legacy path)', () => {
      seedTab({ markdown: '# old' })

      editor.APPLY_FILE_CHANGE('change', {
        pathname: '/tmp/test.md',
        data: {
          markdown: '# from payload',
          filename: 'test.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'lf',
          adjustLineEndingOnSave: false,
          trimTrailingNewline: 3,
          isMixedLineEndings: false
        }
      })

      // Legacy path doesn't use setTimeout — loads synchronously.
      expect(__ipcFsMock.read).not.toHaveBeenCalled()
      expect(editor.tabs[0].markdown).toBe('# from payload')
    })
  })

  // ─── Hash-skip: same content doesn't trigger loadChange ──────────

  describe('APPLY_FILE_CHANGE — hash-skip', () => {
    it('same content from disk does not trigger loadChange', async () => {
      const existingContent = '# original'
      seedTab({ markdown: existingContent })
      __ipcFsMock.read.mockResolvedValue(existingContent)

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(__ipcFsMock.read).toHaveBeenCalledWith('/tmp/test.md')
      // bus.emit('file-changed', ...) should NOT have been called
      // because loadChange is skipped when markdown === tab.markdown.
      expect(bus.emit).not.toHaveBeenCalledWith(
        'file-changed',
        expect.anything()
      )
    })

    it('different content from disk triggers loadChange', async () => {
      seedTab({ markdown: '# original' })
      __ipcFsMock.read.mockResolvedValue('# changed on disk')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].markdown).toBe('# changed on disk')
      expect(bus.emit).toHaveBeenCalledWith(
        'file-changed',
        expect.objectContaining({ markdown: '# changed on disk' })
      )
    })
  })

  // ─── liveReload preference off skips reload for clean tabs ───────

  describe('APPLY_FILE_CHANGE — liveReload preference', () => {
    it('liveReload=false + autoSave=false shows notification instead of reloading', () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = false
      seedTab({ isSaved: true })

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      // Should show a notification prompt, not auto-reload.
      expect(editor.tabs[0].isSaved).toBe(false)
      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
      expect(editor.tabs[0].notifications[0].exclusiveType).toBe('file_changed')
      expect(__ipcFsMock.read).not.toHaveBeenCalled()
    })

    it('liveReload=true auto-reloads saved tabs without notification', async () => {
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = false
      seedTab({ isSaved: true, markdown: '# old' })
      __ipcFsMock.read.mockResolvedValue('# new')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].markdown).toBe('# new')
      expect(editor.tabs[0].notifications).toHaveLength(0)
    })
  })

  // ─── Dirty tabs are not auto-reloaded ────────────────────────────

  describe('APPLY_FILE_CHANGE — dirty tab behavior', () => {
    it('dirty tab (isSaved=false) with liveReload=false shows notification', () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = false
      seedTab({ isSaved: false })

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
    })

    it.each(['data', 'disk'])('preserves dirty content with liveReload enabled (%s)', async (source) => {
      seedTab({ isSaved: false, markdown: '# dirty' })
      editor.APPLY_FILE_CHANGE('change', source === 'data'
        ? dataChange('# external') : { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].markdown).toBe('# dirty')
      expect(editor.tabs[0].isSaved).toBe(false)
      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
      expect(__ipcFsMock.read).not.toHaveBeenCalled()
    })

    it.each([
      { previewMode: true },
      { previewMode: true, locked: true },
      { watchMode: true }
    ])('preserves dirty content under read-only/watch flags %j', async (flags) => {
      seedTab({ ...flags, isSaved: false, markdown: '# unsaved' })
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)
      expect(editor.tabs[0].markdown).toBe('# unsaved')
      expect(editor.tabs[0].notifications).toHaveLength(1)
    })

    it('preserves edits made during the settle delay', async () => {
      seedTab()
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      editor.tabs[0].markdown = '# typed during settle'
      editor.tabs[0].isSaved = false
      await vi.advanceTimersByTimeAsync(150)
      expect(editor.tabs[0].markdown).toBe('# typed during settle')
      expect(editor.tabs[0].notifications).toHaveLength(1)
    })

    it('preserves edits made while the disk read is in flight', async () => {
      seedTab()
      let finishRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { finishRead = resolve }))
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(100)
      editor.tabs[0].markdown = '# typed during read'
      editor.tabs[0].isSaved = false
      finishRead('# stale disk read')
      await vi.advanceTimersByTimeAsync(0)
      expect(editor.tabs[0].markdown).toBe('# typed during read')
      expect(editor.tabs[0].notifications).toHaveLength(1)
    })

    it('requires a fresh choice for edits made after confirming a delayed reload', async () => {
      __preferencesStub.liveReload = false
      seedTab({ isSaved: false, markdown: '# confirmed old edits' })
      let finishRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { finishRead = resolve }))
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      const oldAction = editor.tabs[0].notifications[0].action
      oldAction(true)
      await vi.advanceTimersByTimeAsync(100)
      editor.tabs[0].markdown = '# newer local edits'
      editor.tabs[0].contentRevision = 1
      finishRead('# external')
      await vi.advanceTimersByTimeAsync(0)
      expect(editor.tabs[0].markdown).toBe('# newer local edits')
      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].action).not.toBe(oldAction)
    })

    it('dirty tab with autoSave=true but isSaved=false skips reload unless liveReload', () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = true
      seedTab({ isSaved: false })

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      // autoSave=true but isSaved=false — dirty tab shows notification.
      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
    })

    // C-40 T-004: a tab locked WITH unsaved edits is read-only but dirty —
    // an external change must prompt, not silently replace the edits.
    it('locked dirty tab takes the conflict path, not the preview bypass', () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = false
      seedTab({ isSaved: false, markdown: '# unsaved', previewMode: true })
      editor.tabs[0].locked = true

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      expect(editor.tabs[0].markdown).toBe('# unsaved')
      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
    })

    // C-2: the watcher path sends {pathname} only — the confirm action
    // must read the file from disk (previously it crashed destructuring
    // change.data inside loadChange).
    it('conflict prompt confirm=true reloads from disk; decline keeps local content', async () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = false
      seedTab({ isSaved: false, markdown: '# dirty edits' })
      __ipcFsMock.read.mockResolvedValue('# external truth')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      expect(editor.tabs[0].notifications).toHaveLength(1)

      const action = editor.tabs[0].notifications[0].action
      expect(typeof action).toBe('function')
      action(true)
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].markdown).toBe('# external truth')
      expect(__ipcFsMock.read).toHaveBeenCalledWith('/tmp/test.md')
    })

    it('conflict prompt decline (status=false) does not touch the tab', async () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = false
      seedTab({ isSaved: false, markdown: '# keep me' })
      __ipcFsMock.read.mockClear()

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      editor.tabs[0].notifications[0].action(false)
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].markdown).toBe('# keep me')
      expect(__ipcFsMock.read).not.toHaveBeenCalled()
    })

    it('conflict confirm with stale generation is skipped', async () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = false
      seedTab({ isSaved: false, markdown: '# v1' })
      __ipcFsMock.read.mockResolvedValue('# v2')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      const action = editor.tabs[0].notifications[0].action

      // A newer change lands before the user clicks confirm → this
      // dialog's read is stale and must not clobber the newer state.
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      action(true)
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].markdown).toBe('# v1')
    })

    it('conflict confirm uses embedded data when present (legacy path)', async () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = false
      seedTab({ isSaved: false, markdown: '# old' })
      __ipcFsMock.read.mockClear()

      editor.APPLY_FILE_CHANGE('change', {
        pathname: '/tmp/test.md',
        data: {
          markdown: '# embedded',
          filename: 'test.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'lf',
          adjustLineEndingOnSave: false,
          trimTrailingNewline: 3,
          isMixedLineEndings: false
        }
      })
      editor.tabs[0].notifications[0].action(true)
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].markdown).toBe('# embedded')
      expect(__ipcFsMock.read).not.toHaveBeenCalled()
    })

    it('conflict confirm tolerates a disk read failure', async () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = false
      seedTab({ isSaved: false, markdown: '# stable' })
      __ipcFsMock.read.mockRejectedValue(new Error('io boom'))
      const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {})

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      editor.tabs[0].notifications[0].action(true)
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].markdown).toBe('# stable')
      expect(errSpy).toHaveBeenCalledWith(
        expect.stringContaining('BLOCK_READ_FAILED'),
        expect.any(Error)
      )
      errSpy.mockRestore()
    })

    // Review-1 finding: pin the liveReloadGenerations cleanup behavior.
    // When the last tab for a pathname closes, the generation entry is
    // dropped, so clicking confirm on the stale dialog must not reach
    // loadChange — no "cannot find tab" error toast or stale disk read.
    it('confirm after the last tab closed is a no-op (generation dropped)', async () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = false
      seedTab({ isSaved: false, markdown: '# gone soon' })
      const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {})

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      const action = editor.tabs[0].notifications[0].action

      // Last tab for the pathname closes → _unsubscribeFileWatch drops
      // the generation entry.
      editor.tabs = []
      editor.currentFile = {}
      editor._unsubscribeFileWatch('/tmp/test.md')

      action(true)
      await vi.advanceTimersByTimeAsync(150)

      // Stale generation → the guard returns before loadChange; without
      // the cleanup this would log "Cannot find tab in tab list".
      expect(errSpy).not.toHaveBeenCalledWith(
        expect.stringContaining('Cannot find tab'),
      )
      expect(editor.tabs).toHaveLength(0)
      errSpy.mockRestore()
    })

    it('confirm with legacy embedded data also respects the generation guard', async () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = false
      seedTab({ isSaved: false, markdown: '# v1' })

      const change = {
        pathname: '/tmp/test.md',
        data: {
          markdown: '# embedded stale',
          filename: 'test.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'lf',
          adjustLineEndingOnSave: false,
          trimTrailingNewline: 3,
          isMixedLineEndings: false
        }
      }
      editor.APPLY_FILE_CHANGE('change', change)
      const action = editor.tabs[0].notifications[0].action

      // A newer change supersedes the dialog before confirm.
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      action(true)
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].markdown).toBe('# v1')
    })
  })

  // ─── previewMode tabs always auto-reload (M-033 integration) ────

  describe('APPLY_FILE_CHANGE — previewMode auto-reload', () => {
    it('preview-mode tab always auto-reloads even when liveReload=false', async () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = false
      seedTab({ isSaved: true, previewMode: true, markdown: '# old' })
      __ipcFsMock.read.mockResolvedValue('# preview update')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].markdown).toBe('# preview update')
      expect(editor.tabs[0].notifications).toHaveLength(0)
    })

    it('clean watch-mode tab auto-reloads with preferences off', async () => {
      __preferencesStub.liveReload = false
      __preferencesStub.autoSave = false
      seedTab({ isSaved: true, watchMode: true, markdown: '# old' })
      __ipcFsMock.read.mockResolvedValue('# watched update')
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)
      expect(editor.tabs[0].markdown).toBe('# watched update')
      expect(editor.tabs[0].notifications).toHaveLength(0)
    })
  })

  // ─── FIX-024 save-echo suppression ───────────────────────────────
  // Mark's own autosave write (and a content-identical cloud-storage
  // touch) arrives back as a watcher change event. A dirty tab used to
  // get the fileChangedOnDisk dialog for it, and OK replaced the tab
  // with the last saved content — the field-reported rollback.

  describe('APPLY_FILE_CHANGE — FIX-024 save-echo suppression', () => {
    it('ignores a change event whose disk content equals the last-saved markdown', async () => {
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      __ipcFsMock.read.mockResolvedValue('# saved version')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].notifications).toHaveLength(0)
      expect(editor.tabs[0].markdown).toBe('# dirty tail')
      expect(editor.tabs[0].isSaved).toBe(false)
      expect(bus.emit).not.toHaveBeenCalledWith('file-changed', expect.anything())
    })

    it('keeps the conflict dialog when disk content differs from the last-saved markdown', async () => {
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      __ipcFsMock.read.mockResolvedValue('# genuinely external')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
      expect(editor.tabs[0].notifications[0].exclusiveType).toBe('file_changed')
      expect(editor.tabs[0].markdown).toBe('# dirty tail')
    })

    it('keeps the echo drop for add events with identical disk content', async () => {
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      __ipcFsMock.read.mockResolvedValue('# saved version')

      editor.APPLY_FILE_CHANGE('add', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].notifications).toHaveLength(0)
      expect(editor.tabs[0].markdown).toBe('# dirty tail')
    })

    it('holds the pending autosave during the probe and saves after the echo re-arm', async () => {
      // Round-3 P1, behavioral: while the probe read is pending the held
      // timer must not fire past its original delay (the local buffer
      // cannot overwrite the external content mid-classification), and the
      // dropped echo re-arms the pending autosave so the newer typing
      // still saves.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      const tab = seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      editor.HANDLE_AUTO_SAVE({ id: tab.id, filename: tab.filename, pathname: tab.pathname, markdown: tab.markdown, revision: tab.contentRevision || 0 })
      const saveSpy = vi.spyOn(editor._documentOperations(), 'save').mockResolvedValue({ status: 'completed' })
      let resolveSlowRead
      __ipcFsMock.read.mockImplementation(() => new Promise((resolve) => { resolveSlowRead = resolve }))

      const dispatch = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(6000)
      expect(saveSpy).not.toHaveBeenCalled()

      // The echo resolves: drop + re-arm; the re-armed autosave fires.
      resolveSlowRead('# saved version')
      await vi.advanceTimersByTimeAsync(1)
      await dispatch
      expect(editor.tabs[0].notifications).toHaveLength(0)
      expect(editor.tabs[0].markdown).toBe('# dirty tail')

      await vi.advanceTimersByTimeAsync(5000)
      expect(saveSpy).toHaveBeenCalledTimes(1)
      saveSpy.mockRestore()
    })

    it('still drops the echo when save options normalize line endings and final newline', async () => {
      // P1-2: the disk holds the serialized view (CRLF + ensured final
      // newline), not the raw savedMarkdown buffer — compare the mirror.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({
        isSaved: false,
        markdown: '# dirty tail',
        savedMarkdown: 'text',
        lineEnding: 'crlf',
        adjustLineEndingOnSave: true,
        trimTrailingNewline: 1
      })
      __ipcFsMock.read.mockResolvedValue('text\r\n')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].notifications).toHaveLength(0)
      expect(editor.tabs[0].markdown).toBe('# dirty tail')
    })

    it('opens the dialog when an external edit only changes the final newline', async () => {
      // P1-2, the mirrored leg: an external final-newline removal differs
      // from the serialized saved view and must keep the conflict dialog.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({
        isSaved: false,
        markdown: '# dirty tail',
        savedMarkdown: 'text\n',
        lineEnding: 'lf',
        trimTrailingNewline: 1
      })
      __ipcFsMock.read.mockResolvedValue('text')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
    })

    it('re-probes when a save completes while the echo read is in flight', async () => {
      // P2-3: the first read may predate a save that completed during the
      // read; one bounded re-probe compares against the drifted baseline.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# old saved' })
      let resolveStaleRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { resolveStaleRead = resolve }))
      const dispatch = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      // The save completes in the meanwhile: the baseline drifts.
      editor.tabs[0].savedMarkdown = '# new saved'
      __ipcFsMock.read.mockResolvedValue('# new saved')
      resolveStaleRead('# stale pre-save disk')
      await vi.advanceTimersByTimeAsync(150)
      await dispatch

      expect(editor.tabs[0].notifications).toHaveLength(0)
      expect(editor.tabs[0].markdown).toBe('# dirty tail')
    })

    it('clears the removal state when the file is back with the saved content', async () => {
      // P2-4: unlink flagged the tab as unsaved with a removal warning; the
      // add echo of the restored file must clear both for a clean tab.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      const tab = seedTab({
        isSaved: true,
        markdown: '# original',
        savedMarkdown: '# original',
        savedFormat: { encoding: 'utf8', isBom: false, lineEnding: 'lf', finalNewline: 3 }
      })
      __ipcFsMock.read.mockResolvedValue('# original')

      editor.APPLY_FILE_CHANGE('unlink', { pathname: '/tmp/test.md' })
      expect(tab.isSaved).toBe(false)
      expect(tab.notifications).toHaveLength(1)

      editor.APPLY_FILE_CHANGE('add', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(tab.notifications).toHaveLength(0)
      expect(tab.isSaved).toBe(true)
      expect(tab.markdown).toBe('# original')
    })

    it('clears the removal warning on a change event carrying the saved content back', async () => {
      // Round-3 P2: the per-file watcher never emits add and macOS can
      // deliver a restore as modify — the resurrection must not depend on
      // the event type.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      const tab = seedTab({
        isSaved: true,
        markdown: '# original',
        savedMarkdown: '# original',
        savedFormat: { encoding: 'utf8', isBom: false, lineEnding: 'lf', finalNewline: 3 }
      })
      __ipcFsMock.read.mockResolvedValue('# original')

      editor.APPLY_FILE_CHANGE('unlink', { pathname: '/tmp/test.md' })
      expect(tab.notifications).toHaveLength(1)

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(tab.notifications).toHaveLength(0)
      expect(tab.isSaved).toBe(true)
    })

    it('keeps a pending conflict choice when an echo change arrives', async () => {
      // Round-3 P2, protection leg: the passive removal banner is cleared,
      // but a confirmable conflict choice from a real earlier change stays
      // actionable.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      __ipcFsMock.read.mockResolvedValueOnce('# genuinely external')
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)
      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)

      // A content-identical touch arrives while the choice is pending.
      __ipcFsMock.read.mockResolvedValue('# saved version')
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
      expect(editor.tabs[0].markdown).toBe('# dirty tail')
    })

    it('still drops the late echo when the tab switched to LF after a CRLF save', async () => {
      // Round-3 P1: the saved policy governs the disk bytes, not the
      // current selection.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({
        isSaved: false,
        markdown: '# dirty tail',
        savedMarkdown: 'text\n',
        lineEnding: 'lf',
        adjustLineEndingOnSave: false,
        trimTrailingNewline: 3,
        savedFormat: { encoding: 'utf8', isBom: false, lineEnding: 'crlf', finalNewline: 3 }
      })
      __ipcFsMock.read.mockResolvedValue('text\r\n')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].notifications).toHaveLength(0)
      expect(editor.tabs[0].markdown).toBe('# dirty tail')
    })

    it('keeps the dialog when an external editor converts the saved CRLF file to LF', async () => {
      // Round-3 P1, mirrored leg: a real external conversion differs from
      // the saved policy's serialization even though the current selection
      // matches.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({
        isSaved: false,
        markdown: '# dirty tail',
        savedMarkdown: 'text\n',
        lineEnding: 'lf',
        adjustLineEndingOnSave: false,
        trimTrailingNewline: 3,
        savedFormat: { encoding: 'utf8', isBom: false, lineEnding: 'crlf', finalNewline: 3 }
      })
      __ipcFsMock.read.mockResolvedValue('text\n')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
    })

    it('re-probes when a format-only save completes while the read is in flight', async () => {
      // Round-3 P2: a format-only save keeps savedMarkdown but replaces
      // savedFormat — the drift check must watch the full snapshot.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({
        isSaved: false,
        markdown: '# dirty tail',
        savedMarkdown: '# saved\n',
        savedFormat: { encoding: 'utf8', isBom: false, lineEnding: 'lf', finalNewline: 3 }
      })
      let resolveStaleRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { resolveStaleRead = resolve }))
      const dispatch = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      // The format-only save completes: a new saved policy, same text.
      editor.tabs[0].savedFormat = { encoding: 'utf8', isBom: false, lineEnding: 'crlf', finalNewline: 3 }
      __ipcFsMock.read.mockResolvedValue('# saved\r\n')
      resolveStaleRead('# stale pre-save disk')
      await vi.advanceTimersByTimeAsync(150)
      await dispatch

      expect(editor.tabs[0].notifications).toHaveLength(0)
      expect(editor.tabs[0].markdown).toBe('# dirty tail')
    })

    it('re-arms the held autosave even when a second echo supersedes the first', async () => {
      // Round-4 P1: the hold is generation-bound on the path, so a second
      // overlapping echo (which finds no timer of its own) still resolves
      // the hold with a re-arm, and the superseded first event releases
      // nothing.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      const tab = seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      editor.HANDLE_AUTO_SAVE({ id: tab.id, filename: tab.filename, pathname: tab.pathname, markdown: tab.markdown, revision: tab.contentRevision || 0 })
      const saveSpy = vi.spyOn(editor._documentOperations(), 'save').mockResolvedValue({ status: 'completed' })
      let resolveFirstRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { resolveFirstRead = resolve }))
      const first = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      __ipcFsMock.read.mockResolvedValue('# saved version')
      const second = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      resolveFirstRead('# saved version')
      await vi.advanceTimersByTimeAsync(150)
      await Promise.all([first, second])

      expect(editor.tabs[0].notifications).toHaveLength(0)
      expect(editor.tabs[0].markdown).toBe('# dirty tail')
      await vi.advanceTimersByTimeAsync(5000)
      expect(saveSpy).toHaveBeenCalledTimes(1)
      saveSpy.mockRestore()
    })

    it('holds autosaves armed while the probe is still waiting', async () => {
      // Round-4 P1: typing during the probe arms through HANDLE_AUTO_SAVE,
      // which must refuse while the path is held — otherwise the new timer
      // writes the local buffer over the external content mid-probe.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      const tab = seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      const saveSpy = vi.spyOn(editor._documentOperations(), 'save').mockResolvedValue({ status: 'completed' })
      let resolveSlowRead
      __ipcFsMock.read.mockImplementation(() => new Promise((resolve) => { resolveSlowRead = resolve }))

      const dispatch = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      // The user keeps typing while the read waits.
      editor.HANDLE_AUTO_SAVE({ id: tab.id, filename: tab.filename, pathname: tab.pathname, markdown: tab.markdown, revision: tab.contentRevision || 0 })
      await vi.advanceTimersByTimeAsync(6000)
      expect(saveSpy).not.toHaveBeenCalled()

      resolveSlowRead('# saved version')
      await vi.advanceTimersByTimeAsync(1)
      await dispatch
      expect(editor.tabs[0].notifications).toHaveLength(0)

      await vi.advanceTimersByTimeAsync(5000)
      expect(saveSpy).toHaveBeenCalledTimes(1)
      saveSpy.mockRestore()
    })

    it('keeps the pending conflict action working after an echo', async () => {
      // Round-4 P2: a dropped echo must not invalidate the waiting
      // conflict choice — the action stays live and reloads the external
      // content on confirmation.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      __ipcFsMock.read.mockResolvedValue('# external v1')
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      const action = editor.tabs[0].notifications[0].action
      __ipcFsMock.read.mockResolvedValue('# saved version')
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)
      expect(editor.tabs[0].notifications).toHaveLength(1)

      // The external content is still on disk when the user confirms.
      // The action's settle delay needs the fake clock advanced while the
      // promise is in flight — awaiting it directly would deadlock.
      __ipcFsMock.read.mockResolvedValue('# external v1')
      const confirmed = action(true)
      await vi.advanceTimersByTimeAsync(250)
      await confirmed

      expect(editor.tabs[0].markdown).toBe('# external v1')
    })

    it('re-probes again when a second save completes during the re-probe', async () => {
      // Round-4 P2: every read re-checks the saved snapshot (bounded at
      // three), so a save completing during the re-probe cannot open a
      // false conflict.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({
        isSaved: false,
        markdown: '# dirty tail',
        savedMarkdown: '# saved\n',
        savedFormat: { encoding: 'utf8', isBom: false, lineEnding: 'lf', finalNewline: 3 }
      })
      let resolveFirstRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { resolveFirstRead = resolve }))
      const dispatch = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      // A format-only save completes during the first read.
      editor.tabs[0].savedFormat = { encoding: 'utf8', isBom: false, lineEnding: 'crlf', finalNewline: 3 }
      let resolveSecondRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { resolveSecondRead = resolve }))
      resolveFirstRead('# stale pre-save disk')
      await vi.advanceTimersByTimeAsync(1)

      // Another save completes during the re-probe: back to LF bytes.
      editor.tabs[0].savedFormat = { encoding: 'utf8', isBom: false, lineEnding: 'lf', finalNewline: 3 }
      __ipcFsMock.read.mockResolvedValue('# saved\n')
      resolveSecondRead('# stale pre-save disk')
      await vi.advanceTimersByTimeAsync(150)
      await dispatch

      expect(editor.tabs[0].notifications).toHaveLength(0)
      expect(editor.tabs[0].markdown).toBe('# dirty tail')
    })

    it('routes a per-file create event through APPLY_FILE_CHANGE', async () => {
      // Round-4 P2: a restored file can arrive as a bare create — the
      // per-file watcher must not swallow it, or the removal warning
      // stays.
      if (!window.path) {
        window.path = {
          dirname: (p) => p.split('/').slice(0, -1).join('/'),
          basename: (p) => p.split('/').pop()
        }
      }
      seedTab()
      const applySpy = vi.spyOn(editor, 'APPLY_FILE_CHANGE').mockImplementation(() => {})
      editor._subscribeFileWatch('/tmp/test.md')
      await vi.advanceTimersByTimeAsync(1)

      const handler = __ipcWatchMock.subscribe.mock.calls.at(-1)[1]
      handler({ kind: 'create', paths: ['/tmp/test.md'] })

      expect(applySpy).toHaveBeenCalledWith('change', { pathname: '/tmp/test.md' })
      applySpy.mockRestore()
    })

    it('keeps a superseded probe dead when a later echo classifies', async () => {
      // Round-5 P1: probe ids are unique and never restored — an older
      // probe waiting on a read cannot be resurrected by a newer echo and
      // must not open a false conflict with its stale result.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      let resolveStaleRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { resolveStaleRead = resolve }))
      const stale = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      __ipcFsMock.read.mockResolvedValue('# saved version')
      const fresh = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      resolveStaleRead('# genuinely external')
      await vi.advanceTimersByTimeAsync(150)
      await Promise.all([stale, fresh])

      expect(editor.tabs[0].notifications).toHaveLength(0)
      expect(editor.tabs[0].markdown).toBe('# dirty tail')
    })

    it('does not re-arm an autosave that was never pending', async () => {
      // Round-5 P2: the hold alone must not arm a timer — an echo without
      // a cancelled autosave and without mid-probe input re-arms nothing.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      const saveSpy = vi.spyOn(editor._documentOperations(), 'save').mockResolvedValue({ status: 'completed' })
      __ipcFsMock.read.mockResolvedValue('# saved version')

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)
      await vi.advanceTimersByTimeAsync(5000)

      expect(editor.tabs[0].notifications).toHaveLength(0)
      expect(saveSpy).not.toHaveBeenCalled()
      saveSpy.mockRestore()
    })

    it('cancels a queued autosave when the file is removed', async () => {
      __preferencesStub.autoSave = true
      const tab = seedTab({ isSaved: false, markdown: '# local', savedMarkdown: '# saved' })
      const save = vi.spyOn(editor._documentOperations(), 'save').mockResolvedValue({ status: 'completed' })
      try {
        editor.HANDLE_AUTO_SAVE({ id: tab.id, pathname: tab.pathname })
        await editor.APPLY_FILE_CHANGE('unlink', { pathname: tab.pathname })
        await vi.advanceTimersByTimeAsync(5000)
        expect(save).not.toHaveBeenCalled()
        expect(tab.markdown).toBe('# local')
        expect(tab.notifications[0].showConfirm).toBe(false)
      } finally {
        save.mockRestore()
      }
    })

    it('keeps the removal banner when a stale probe read resolves after unlink', async () => {
      // Round-6 P1: unlink invalidates the in-flight probe — its stale
      // read must not classify the removal back into a harmless echo and
      // clear the fresh banner.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      const tab = seedTab({
        isSaved: false,
        markdown: '# dirty tail',
        savedMarkdown: '# original',
        savedFormat: { encoding: 'utf8', isBom: false, lineEnding: 'lf', finalNewline: 3 }
      })
      let resolveStaleRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { resolveStaleRead = resolve }))
      const stale = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      editor.APPLY_FILE_CHANGE('unlink', { pathname: '/tmp/test.md' })
      expect(tab.notifications).toHaveLength(1)

      __ipcFsMock.read.mockResolvedValue('# original')
      resolveStaleRead('# original')
      await vi.advanceTimersByTimeAsync(150)
      await stale

      expect(tab.notifications).toHaveLength(1)
      expect(tab.notifications[0].showConfirm).toBe(false)
      expect(tab.isSaved).toBe(false)
      expect(tab.markdown).toBe('# dirty tail')
    })

    it('does not overwrite local edits when the disk reverted before confirmation', async () => {
      // Round-6 P1: the confirmation covered an external change — if the
      // disk reverted to the saved version meanwhile, replacing would drop
      // local edits for nothing. A stable match ends the action.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      __ipcFsMock.read.mockResolvedValue('# external v1')
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      const action = editor.tabs[0].notifications[0].action
      __ipcFsMock.read.mockResolvedValue('# saved version')
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)
      expect(editor.tabs[0].notifications).toHaveLength(1)

      __ipcFsMock.read.mockResolvedValue('# saved version')
      __ipcFsMock.read.mockClear()
      const confirmed = action(true)
      await vi.advanceTimersByTimeAsync(250)
      await confirmed

      expect(editor.tabs[0].markdown).toBe('# dirty tail')
      expect(editor.tabs[0].isSaved).toBe(false)
      expect(__ipcFsMock.read).toHaveBeenCalledTimes(1)
    })

    it('ends confirmation when a newer classification does not settle', async () => {
      const tab = seedTab({ isSaved: false, markdown: '# local', savedMarkdown: '# saved' })
      const change = { pathname: tab.pathname }
      __ipcFsMock.read.mockResolvedValue('# external')
      await editor.APPLY_FILE_CHANGE('change', change)
      const action = tab.notifications[0].action

      let finishProbe
      __ipcFsMock.read.mockImplementationOnce(() => new Promise(resolve => { finishProbe = resolve }))
      const probe = editor.APPLY_FILE_CHANGE('change', change)
      const completed = vi.fn()
      const confirmed = action(true).then(completed)
      await vi.advanceTimersByTimeAsync(10000)
      const completedBeforeProbe = completed.mock.calls.length
      finishProbe('# saved')
      await vi.advanceTimersByTimeAsync(250)
      await Promise.all([probe, confirmed])

      expect(completedBeforeProbe).toBe(1)
      expect(tab.markdown).toBe('# local')
    })

    it('ends confirmation after repeated supersession of the awaited classification', async () => {
      const tab = seedTab({ isSaved: false, markdown: '# local', savedMarkdown: '# saved' })
      const change = { pathname: tab.pathname }
      __ipcFsMock.read.mockResolvedValue('# external')
      await editor.APPLY_FILE_CHANGE('change', change)
      const action = tab.notifications[0].action
      const finishes = []
      __ipcFsMock.read.mockImplementation(() => new Promise(resolve => { finishes.push(resolve) }))
      const probes = [editor.APPLY_FILE_CHANGE('change', change)]
      const completed = vi.fn()
      const confirmed = action(true).then(completed)

      for (let i = 0; i < 3; i += 1) {
        probes.push(editor.APPLY_FILE_CHANGE('change', change))
        await vi.advanceTimersByTimeAsync(1)
      }
      const completedDuringChurn = completed.mock.calls.length
      finishes.forEach(resolve => resolve('# saved'))
      await vi.advanceTimersByTimeAsync(250)
      await Promise.all([...probes, confirmed])

      expect(completedDuringChurn).toBe(1)
      expect(tab.markdown).toBe('# local')
    })

    it('falls through to the dialog when the snapshot still drifted on the last bounded probe', async () => {
      // Round-6 P2: the bound exit never classifies a read whose snapshot
      // moved during that read — even when the bytes would match an echo.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({
        isSaved: false,
        markdown: '# dirty tail',
        savedMarkdown: '# saved\n',
        savedFormat: { encoding: 'utf8', isBom: false, lineEnding: 'lf', finalNewline: 3 }
      })
      let r1
      let r2
      let r3
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { r1 = resolve }))
      const dispatch = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      // Drift during read #1 (format-only save).
      editor.tabs[0].savedFormat = { encoding: 'utf8', isBom: false, lineEnding: 'crlf', finalNewline: 3 }
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { r2 = resolve }))
      r1('# stale')
      await vi.advanceTimersByTimeAsync(1)

      // Drift during read #2 (format back to LF, new snapshot object).
      editor.tabs[0].savedFormat = { encoding: 'utf8', isBom: false, lineEnding: 'lf', finalNewline: 3 }
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { r3 = resolve }))
      r2('# stale')
      await vi.advanceTimersByTimeAsync(1)

      // Drift during read #3 — the bounded exit carries a drifted read.
      editor.tabs[0].savedFormat = { encoding: 'utf8', isBom: false, lineEnding: 'crlf', finalNewline: 3 }
      __ipcFsMock.read.mockResolvedValue('# saved\r\n')
      r3('# saved\r\n')
      await vi.advanceTimersByTimeAsync(150)
      await dispatch

      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
      expect(editor.tabs[0].markdown).toBe('# dirty tail')
    })

    it('does not apply the newer external version from an older dialog', async () => {
      // Round-7 P1: the confirmation waits for the in-flight newer
      // classification; when that classification is real, it retires the
      // older dialog and shows its own conflict — the old action must not
      // overwrite the buffer with the newer external version.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      __ipcFsMock.read.mockResolvedValue('# external X')
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      const action = editor.tabs[0].notifications[0].action
      let resolveNewerRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { resolveNewerRead = resolve }))
      const newer = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      const confirmed = action(true)
      await vi.advanceTimersByTimeAsync(1)

      // The newer classification resolves as a real external change.
      __ipcFsMock.read.mockResolvedValue('# external Y')
      resolveNewerRead('# external Y')
      await vi.advanceTimersByTimeAsync(250)
      await Promise.all([confirmed, newer])

      expect(editor.tabs[0].markdown).toBe('# dirty tail')
      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
    })

    it('does not let a stale dirty probe block an automatic reload', async () => {
      // Round-7 P2: every dispatch advances the probe token — the event
      // that takes the clean automatic branch also invalidates the
      // in-flight dirty probe, so the stale probe cannot re-dirty the
      // freshly reloaded tab with a false conflict.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      const tab = seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      let resolveStaleRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { resolveStaleRead = resolve }))
      const stale = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      // The autosave completes: the tab becomes clean, and a newer event
      // takes the automatic branch.
      tab.markdown = '# saved version'
      tab.savedMarkdown = '# saved version'
      tab.isSaved = true
      __ipcFsMock.read.mockResolvedValue('# saved version')
      const newer = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      // The stale probe resolves with an old external read — it must stay
      // dead instead of opening a conflict over the reloaded tab.
      __ipcFsMock.read.mockResolvedValue('# external X')
      resolveStaleRead('# external X')
      await vi.advanceTimersByTimeAsync(150)
      await Promise.all([stale, newer])

      expect(tab.markdown).toBe('# saved version')
      expect(tab.isSaved).toBe(true)
      expect(tab.notifications).toHaveLength(0)
    })

    it('does not apply a newer external version that arrived during the confirmation read', async () => {
      // Round-8 P1: events can arrive while the confirmation's own read is
      // in flight — immediately before the buffer is replaced the action
      // re-awaits the newest classification and re-checks its token; a
      // real newer event retires the older dialog and shows its own.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      __ipcFsMock.read.mockResolvedValueOnce('# external X')
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      const action = editor.tabs[0].notifications[0].action
      const confirmed = action(true)
      await vi.advanceTimersByTimeAsync(1)
      let resolveNewerProbe
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { resolveNewerProbe = resolve }))
      __ipcFsMock.read.mockResolvedValueOnce('# external Y')
      const newer = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      await vi.advanceTimersByTimeAsync(250)

      __ipcFsMock.read.mockResolvedValue('# external Y')
      resolveNewerProbe('# external Y')
      await vi.advanceTimersByTimeAsync(250)
      await Promise.all([confirmed, newer])

      expect(editor.tabs[0].markdown).toBe('# dirty tail')
      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
    })

    it('waits for the latest classification when an intervening probe is superseded', async () => {
      __preferencesStub.liveReload = true
      const tab = seedTab({ isSaved: false, markdown: '# local', savedMarkdown: '# saved' })
      const change = { pathname: tab.pathname }
      __ipcFsMock.read.mockResolvedValue('# external X')
      await editor.APPLY_FILE_CHANGE('change', change)

      let finishFirstProbe
      __ipcFsMock.read.mockImplementationOnce(() => new Promise(resolve => { finishFirstProbe = resolve }))
      const firstProbe = editor.APPLY_FILE_CHANGE('change', change)
      const confirmed = tab.notifications[0].action(true)
      await vi.advanceTimersByTimeAsync(1)

      let finishLatestProbe
      __ipcFsMock.read.mockImplementationOnce(() => new Promise(resolve => { finishLatestProbe = resolve }))
      const latestProbe = editor.APPLY_FILE_CHANGE('change', change)
      __ipcFsMock.read.mockResolvedValue('# external Y')
      await vi.advanceTimersByTimeAsync(250)
      expect(editor.tabs[0].markdown).toBe('# local')

      // The latest verdict retires the dialog before the older read returns.
      finishLatestProbe('# external Y')
      await Promise.all([latestProbe, confirmed])
      expect(tab.notifications).toHaveLength(1)
      expect(tab.notifications[0].showConfirm).toBe(true)
      finishFirstProbe('# external X')
      await firstProbe
      expect(editor.tabs[0].markdown).toBe('# local')
    })

    it.each(['savedMarkdown', 'savedFormat'])('retries confirmation when only %s changes', async field => {
      __preferencesStub.liveReload = true
      const tab = seedTab({ isSaved: false, markdown: '# local', savedMarkdown: '# saved' })
      __ipcFsMock.read.mockResolvedValueOnce('# first external')
      await editor.APPLY_FILE_CHANGE('change', { pathname: tab.pathname })

      let finishRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise(resolve => { finishRead = resolve }))
      __ipcFsMock.read.mockResolvedValueOnce('# latest external')
      const confirmed = tab.notifications[0].action(true)
      await vi.advanceTimersByTimeAsync(150)

      tab[field] = field === 'savedMarkdown' ? '# newer save' : { ...tab.savedFormat }
      finishRead('# stale external')
      await vi.advanceTimersByTimeAsync(150)
      await confirmed

      expect(__ipcFsMock.read).toHaveBeenCalledTimes(3)
      expect(editor.tabs[0].markdown).toBe('# latest external')
    })

    it('discards a confirmation read when a newer probe observed a revert', async () => {
      __preferencesStub.liveReload = true
      const tab = seedTab({ isSaved: false, markdown: '# local', savedMarkdown: '# saved' })
      const change = { pathname: tab.pathname }
      __ipcFsMock.read.mockResolvedValue('# external')
      await editor.APPLY_FILE_CHANGE('change', change)
      let finishRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise(resolve => { finishRead = resolve }))
      const confirmed = tab.notifications[0].action(true)
      await vi.advanceTimersByTimeAsync(250)

      __ipcFsMock.read.mockResolvedValue('# saved')
      await editor.APPLY_FILE_CHANGE('change', change)
      finishRead('# external')
      await vi.advanceTimersByTimeAsync(250)
      await confirmed

      expect(editor.tabs[0].markdown).toBe('# local')
      expect(bus.emit).not.toHaveBeenCalledWith('file-changed', expect.anything())
    })

    it('saves new input without waiting for a superseded probe to return', async () => {
      // Round-8 P1: supersession ends the hold. If no newer classification
      // re-held the path, a request deferred under the stale probe's hold
      // would be orphaned with no timer — it re-arms on the exit.
      __preferencesStub.liveReload = true
      __preferencesStub.autoSave = true
      const tab = seedTab({ isSaved: false, markdown: '# dirty tail', savedMarkdown: '# saved version' })
      const saveSpy = vi.spyOn(editor._documentOperations(), 'save').mockResolvedValue({ status: 'completed' })
      let resolveStaleRead
      __ipcFsMock.read.mockImplementationOnce(() => new Promise((resolve) => { resolveStaleRead = resolve }))
      const stale = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })

      // The save completes and a newer event takes the clean branch.
      tab.markdown = '# saved version'
      tab.savedMarkdown = '# saved version'
      tab.isSaved = true
      __ipcFsMock.read.mockResolvedValue('# saved version')
      const newer = editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/test.md' })
      await vi.advanceTimersByTimeAsync(150)

      // The clean dispatch has already superseded the pending read.
      tab.markdown = '# dirty tail 2'
      tab.isSaved = false
      editor.HANDLE_AUTO_SAVE({ id: tab.id, filename: tab.filename, pathname: tab.pathname, markdown: tab.markdown, revision: (tab.contentRevision || 0) + 1 })

      try {
        await vi.advanceTimersByTimeAsync(5000)
        expect(tab.notifications).toHaveLength(0)
        expect(saveSpy).toHaveBeenCalledTimes(1)
      } finally {
        resolveStaleRead('# saved version')
        await Promise.all([stale, newer])
        saveSpy.mockRestore()
      }
    })
  })
})
