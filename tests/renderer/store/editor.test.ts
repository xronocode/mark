/**
 * Phase-4 Wave-1 (agent 2): unit tests for `store/editor.js`.
 *
 * Coverage targets (per Phase-3 roadmap, alpha-blocker territory):
 *   - Save flow: FILE_SAVE / APPLY_SAVE_OUTCOME / APPLY_TAB_SAVED /
 *     APPLY_TAB_SAVE_FAILURE / FILE_SAVE_AS — happy + error paths
 *   - File-watcher: APPLY_FILE_CHANGE — change/add/unlink/invalid + no-tab
 *   - Tab CRUD: NEW_UNTITLED_TAB / CLOSE_TAB(S) / pushTabNotification
 *   - Bootstrap: APPLY_BOOTSTRAP_EDITOR
 *   - Misc: copyGithubSlug / loadChange / updateScrollPosition /
 *     updateTabIdToIndex / APPLY_EXPORT_SUCCESS
 *
 * Pitfall mitigations from Phase-3 setup notes:
 *   #2 — bus singleton: mocked at module level so listener state can't leak
 *   #4 — editor.js transitively imports muya via deps; we mock direct
 *        deps (commands, util/pdf, util/dompurify)
 *        so the muya runtime never loads. editor.js itself does NOT
 *        import muya directly, so per-module mocks of `../commands` and
 *        sibling stores are sufficient.
 *   #5 — i18n: stubbed t() so the EN locale JSON never loads
 *   #6 — notification service: stubbed notify()
 */

import { setupTestPinia } from '../pinia'
const askDocumentClose = vi.hoisted(() => vi.fn(async () => 'cancel'))
vi.mock('@/components/editorWithTabs/unsavedCloseDialog',()=>({askUnsavedClose:askDocumentClose}))

// ─── module-level mocks (must precede dynamic store import) ───────────

vi.mock('@/bus', () => ({
  default: { on: vi.fn(), off: vi.fn(), emit: vi.fn() }
}))
// Editor.js imports `../bus`; alias `@/` resolves to src/renderer/src so
// `@/bus` and `../bus` (from store/) resolve to the same module — vitest
// dedups them under the alias path. Belt & suspenders: also mock the
// relative form vitest may see when the file imports it.
vi.mock('../bus', () => ({
  default: { on: vi.fn(), off: vi.fn(), emit: vi.fn() }
}))

vi.mock('@/i18n', () => ({
  i18n: { global: { t: (k: string) => k } },
  t: (k: string) => k,
  setLanguage: vi.fn()
}))

vi.mock('@/services/notification', () => ({
  default: { notify: vi.fn(async () => undefined) }
}))

// element-plus ElMessageBox is used in CLOSE_UNSAVED_TAB / APPLY_WINDOW_CLOSE.
// Stub the bits we touch; no DOM injection.
vi.mock('element-plus', () => ({
  ElMessageBox: {
    confirm: vi.fn(async () => 'confirm'),
    alert: vi.fn(async () => undefined)
  }
}))

// M-032: mock ipcFs for the async disk-read path in APPLY_FILE_CHANGE.
const __ipcFsMock = {
  read: vi.fn(async () => 'mocked content'),
  write: vi.fn(),
  stat: vi.fn(),
  readdir: vi.fn(),
  unlink: vi.fn()
}
vi.mock('@/ipc/runtime', () => ({
  ipcFs: __ipcFsMock,
  ipcWatch: {},
  ipcSearch: {},
  ipcPrefs: { get: vi.fn(async () => null), getMany: vi.fn(async (keys: string[]) => Object.fromEntries(keys.map(key => [key, null]))), set: vi.fn(async () => {}), getAll: vi.fn(async () => ({})) },
  ipcWorkspace: {},
  ipcFonts: {},
  ipcRecent: { add: vi.fn(async () => {}), list: vi.fn(async () => []), clear: vi.fn(async () => {}) },
  ipcShortcut: {},
  ipcSpell: {},
  ipcMenu: {},
  ipcUpdater: {},
  ipcScreenshot: {},
  ipcSecret: {},
  ipc: { fs: __ipcFsMock }
}))

// Commands are constructed inside LISTEN_FOR_BOOTSTRAP_WINDOW (not exercised
// here) but importing the module triggers their evaluation. Stub them as
// empty classes so no transitive muya/electron-log surface loads.
vi.mock('@/commands', () => ({
  FileEncodingCommand: class {},
  LineEndingCommand: class {},
  QuickOpenCommand: class {},
  TrailingNewlineCommand: class {}
}))

// Sibling stores — bypass Pinia entirely. Editor.js calls
// `useProjectStore()` etc. and reads/writes plain fields — we return
// hand-rolled plain-object "stores" that mimic the API surface used by
// editor.js. This avoids the Pinia activation issue you'd get if the real
// project.js loads (it imports `useEditorStore` and a stack of muya/IPC
// runtime helpers we don't want here).
const __preferencesStub: Record<string, any> = {
  autoSave: false,
  autoSaveDelay: 5000,
  liveReload: true,
  defaultEncoding: 'utf8',
  endOfLine: 'lf',
  zoom: 1,
  SET_USER_PREFERENCE: vi.fn(),
  SET_MODE: vi.fn(),
  SET_SINGLE_PREFERENCE: vi.fn()
}
const __projectStub: Record<string, any> = { projectTree: null }
const __layoutStub: Record<string, any> = {
  rightColumn: 'files',
  showSideBar: false,
  showTabBar: false,
  SET_LAYOUT: vi.fn(function (this: any, p: Record<string, unknown>) {
    Object.assign(__layoutStub, p)
  }),
  DISPATCH_LAYOUT_MENU_ITEMS: vi.fn(),
  REQUEST_INITIAL_WINDOW_RESIZE: vi.fn()
}
const __mainStub: Record<string, any> = {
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

// Expose stubs so individual tests can read/reset state if needed.
;(globalThis as any).__editorStubs = {
  preferences: __preferencesStub,
  project: __projectStub,
  layout: __layoutStub,
  main: __mainStub,
  ipcFs: __ipcFsMock
}

// ─── test suite ───────────────────────────────────────────────────────

describe('store/editor', () => {
  let editor: any
  let invoke: any
  let bus: any
  let notice: any

  beforeEach(async () => {
    setupTestPinia()
    askDocumentClose.mockReset().mockResolvedValue('cancel')

    // Late imports so module mocks above are in effect first.
    const editorMod = await import('@/store/editor')
    editorMod.__resetBootPhase()
    editor = editorMod.useEditorStore()
    editor.END_BOOT_PHASE()

    invoke = (await import('@tauri-apps/api/core')).invoke
    bus = (await import('@/bus')).default
    notice = (await import('@/services/notification')).default
  })

  // ─── helpers ───────────────────────────────────────────────────────
  function makeTab(overrides: Record<string, unknown> = {}) {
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
      ...overrides
    }
    return { savedMarkdown:tab.isSaved ? tab.markdown : 'saved checkpoint',
      savedFormat:{ encoding:tab.encoding.encoding,isBom:tab.encoding.isBom,lineEnding:tab.lineEnding,finalNewline:tab.trimTrailingNewline },
      requiresExplicitSave:false,...tab }

  }

  // ─── helpers / index maintenance ──────────────────────────────────

  describe('updateTabIdToIndex', () => {
    it('rebuilds the id→index map after array reorder', async () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' }), makeTab({ id: 'c' })]
      editor.updateTabIdToIndex()
      expect(editor.tabIdToIndex).toEqual({ a: 0, b: 1, c: 2 })

      // reorder
      editor.tabs = [editor.tabs[2], editor.tabs[0], editor.tabs[1]]
      editor.updateTabIdToIndex()
      expect(editor.tabIdToIndex).toEqual({ c: 0, a: 1, b: 2 })
    })
  })

  describe('updateScrollPosition', () => {
    it('updates scrollTop on the matching tab', async () => {
      editor.tabs = [makeTab({ id: 'a' })]
      editor.updateTabIdToIndex()
      editor.updateScrollPosition('a', 250)
      expect(editor.tabs[0].scrollTop).toBe(250)
    })

    it('logs warn when tab id is unknown', async () => {
      const spy = vi.spyOn(console, 'warn').mockImplementation(() => {})
      editor.updateScrollPosition('nope', 100)
      expect(spy).toHaveBeenCalledWith(
        expect.stringContaining('Cannot find tab index for id'),
        'nope'
      )
      spy.mockRestore()
    })
  })

  // ─── pushTabNotification ──────────────────────────────────────────

  describe('pushTabNotification', () => {
    it('adds a notification with default style/showConfirm/exclusiveType', async () => {
      editor.tabs = [makeTab({ id: 'a' })]
      editor.pushTabNotification({ tabId: 'a', msg: 'hi' })
      expect(editor.tabs[0].notifications).toHaveLength(1)
      const n = editor.tabs[0].notifications[0]
      expect(n.msg).toBe('hi')
      expect(n.style).toBe('info')
      expect(n.showConfirm).toBe(false)
      expect(n.exclusiveType).toBe('')
      expect(typeof n.action).toBe('function')
    })

    it('exclusiveType replaces a prior matching notification', async () => {
      editor.tabs = [makeTab({ id: 'a' })]
      editor.pushTabNotification({ tabId: 'a', msg: 'first', exclusiveType: 'file_changed' })
      editor.pushTabNotification({ tabId: 'a', msg: 'second', exclusiveType: 'file_changed' })
      const notifs = editor.tabs[0].notifications
      expect(notifs).toHaveLength(1)
      expect(notifs[0].msg).toBe('second')
    })

    it('logs error if tabId is unknown', async () => {
      const spy = vi.spyOn(console, 'error').mockImplementation(() => {})
      editor.pushTabNotification({ tabId: 'missing', msg: 'x' })
      expect(spy).toHaveBeenCalled()
      spy.mockRestore()
    })
  })

  // ─── Tab CRUD ─────────────────────────────────────────────────────

  describe('NEW_UNTITLED_TAB', () => {
    it('adds a blank tab and sets currentFile when selected', async () => {
      editor.NEW_UNTITLED_TAB({ markdown: '# hello', selected: true })
      expect(editor.tabs).toHaveLength(1)
      expect(editor.tabs[0].markdown).toBe('# hello')
      expect(editor.currentFile.id).toBe(editor.tabs[0].id)
      expect(editor.tabIdToIndex[editor.tabs[0].id]).toBe(0)
    })

    it('appends without selecting when selected=false', async () => {
      editor.tabs = [makeTab({ id: 'existing' })]
      editor.currentFile = editor.tabs[0]
      editor.updateTabIdToIndex()
      editor.NEW_UNTITLED_TAB({ markdown: '', selected: false })
      expect(editor.tabs).toHaveLength(2)
      expect(editor.currentFile.id).toBe('existing')
    })
  })

  describe('CLOSE_TAB / FORCE_CLOSE_TAB', () => {
    it('saved tab → FORCE_CLOSE_TAB splices the tab', async () => {
      const a = makeTab({ id: 'a', isSaved: true })
      const b = makeTab({ id: 'b', isSaved: true })
      editor.tabs = [a, b]
      editor.currentFile = a
      editor.updateTabIdToIndex()

      await editor.CLOSE_TAB(a)
      expect(editor.tabs.map((t: any) => t.id)).toEqual(['b'])
      expect(editor.currentFile.id).toBe('b')
    })

    it('CLOSE_TAB() with no arg falls back to currentFile', async () => {
      const a = makeTab({ id: 'a', isSaved: true })
      editor.tabs = [a]
      editor.currentFile = a
      editor.updateTabIdToIndex()
      await editor.CLOSE_TAB()
      expect(editor.tabs).toHaveLength(0)
    })

    it('CLOSE_TAB() with empty currentFile is a no-op', async () => {
      // currentFile starts as {} → hasKeys returns false → early return
      expect(editor.tabs).toHaveLength(0)
      await editor.CLOSE_TAB()
      expect(editor.tabs).toHaveLength(0)
    })
  })

  describe('CLOSE_TABS (bulk)', () => {
    it('splices multiple tabs by id and resets currentFile when it was closed', async () => {
      const a = makeTab({ id: 'a', isSaved: true })
      const b = makeTab({ id: 'b', isSaved: true })
      const c = makeTab({ id: 'c', isSaved: true })
      editor.tabs = [a, b, c]
      editor.currentFile = b
      editor.updateTabIdToIndex()

      editor.CLOSE_TABS(['a', 'b'])
      expect(editor.tabs.map((t: any) => t.id)).toEqual(['c'])
      // currentFile was b → cleared then re-picked from remaining
      expect(editor.currentFile.id).toBe('c')
    })

    it('returns early on empty list', async () => {
      const a = makeTab({ id: 'a' })
      editor.tabs = [a]
      editor.currentFile = a
      editor.updateTabIdToIndex()
      editor.CLOSE_TABS([])
      expect(editor.tabs).toHaveLength(1)
    })
  })

  // ─── Save flow (alpha-blocker territory) ──────────────────────────

  describe('FILE_SAVE', () => {
    it('writes the current owned snapshot and applies only its correlated result', async () => {
      const tab=makeTab({id:'saved-owner',pathname:'/tmp/owned.md',markdown:'fresh',isSaved:false})
      editor.tabs=[tab];editor.currentFile=tab;editor.updateTabIdToIndex()
      invoke.mockImplementationOnce(async (_cmd:any,{request}:any)=>({...request,pathname:request.targetPath,filename:'owned.md'}))
      expect((await editor.FILE_SAVE()).status).toBe('completed')
      expect(invoke).toHaveBeenCalledWith('mt_document_write_snapshot',{request:expect.objectContaining({id:'saved-owner',markdown:'fresh',documentToken:expect.any(String)})})
      expect(editor.currentFile.isSaved).toBe(true)
    })
    it('reports write failure without claiming saved text', async () => {
      editor.currentFile=makeTab({id:'failed',pathname:'/tmp/f.md',isSaved:false});editor.tabs=[editor.currentFile]
      invoke.mockRejectedValueOnce(Error('disk full'))
      expect((await editor.FILE_SAVE()).status).toBe('failed');expect(editor.currentFile.isSaved).toBe(false)
      expect(notice.notify).toHaveBeenCalledWith(expect.objectContaining({severity:'error',source:'file'}))
    })
    it('is quiet without a current document', async()=>{editor.currentFile={};await editor.FILE_SAVE();expect(invoke).not.toHaveBeenCalled()})
  })


  it('a retry notice cannot save or close a reopened lifetime',async()=>{
    editor.currentFile=makeTab({id:'reused',pathname:'/tmp/reused.md',markdown:'old edit',isSaved:false});editor.tabs=[editor.currentFile]
    invoke.mockRejectedValueOnce(Error('write failed'))
    await editor.FILE_SAVE()
    const noticeAction=notice.notify.mock.calls.at(-1)[0].actions[0]
    editor.currentFile=makeTab({id:'reused',pathname:'/tmp/reused.md',markdown:'new lifetime',isSaved:false});editor.tabs=[editor.currentFile]
    invoke.mockClear();await noticeAction.handler()
    expect(invoke).not.toHaveBeenCalled();expect(editor.currentFile.markdown).toBe('new lifetime');expect(editor.tabs).toHaveLength(1)
  })

  describe('native destruction handoff',()=>{
    it('refuses new document admission only after commit and restores it on a rejected close',async()=>{
      editor.currentFile=makeTab({id:'closing',pathname:'/tmp/closing.md',isSaved:true});editor.tabs=[editor.currentFile]
      let rejectWrite:any
      invoke.mockImplementationOnce(()=>new Promise((_resolve,reject)=>{rejectWrite=reject}))
      const closing=editor.QUIT_APP()
      await vi.waitFor(()=>expect(invoke).toHaveBeenCalledWith('mt_app_quit'))
      expect(editor.documentWindowClosing).toBe(true)
      expect(editor.NEW_UNTITLED_TAB({markdown:'late new text',selected:true})).toBe(false)
      expect(await editor.NEW_TAB_WITH_CONTENT({markdownDocument:{pathname:'/tmp/late.md',markdown:'late opened text'}})).toBe(false)
      expect(editor.tabs).toHaveLength(1)
      rejectWrite(Error('native close refused'))
      expect((await closing).status).toBe('failed')
      expect(editor.documentWindowClosing).toBe(false)
      expect(editor.currentFile.locked).not.toBe(true)
      editor.NEW_UNTITLED_TAB({markdown:'explicit new text',selected:true})
      expect(editor.tabs).toHaveLength(2)
    })
    it('never destroys the window while an earlier document open is pending',async()=>{
      editor.currentFile=makeTab({id:'pending-open',isSaved:true});editor.tabs=[editor.currentFile];editor._opensInFlight=1
      expect((await editor.QUIT_APP()).status).toBe('failed')
      expect(invoke).not.toHaveBeenCalledWith('mt_app_quit');expect(editor.documentWindowClosing).toBe(false)
      expect(editor.tabs).toHaveLength(1)
    })
  })

  describe('APPLY_SAVE_OUTCOME', () => {
    it.each([{}, {id:'unknown',isSaved:true}, {id:'owned',pathname:'/tmp/replaced.md',isSaved:true}])('ignores an unowned compatibility reply %j', outcome => {
      editor.currentFile=makeTab({id:'owned',pathname:'/tmp/original.md',markdown:'newer',isSaved:false});editor.tabs=[editor.currentFile]
      editor.APPLY_SAVE_OUTCOME(outcome)
      expect(editor.currentFile).toMatchObject({pathname:'/tmp/original.md',markdown:'newer',isSaved:false})
    })
    it('never evicts another live path owner',()=>{
      editor.tabs=[makeTab({id:'a',pathname:'/tmp/a.md'}),makeTab({id:'b',pathname:'',isSaved:false})]
      editor.APPLY_SAVE_OUTCOME({id:'b',pathname:'/tmp/a.md',isSaved:true})
      expect(editor.tabs).toHaveLength(2);expect(editor.tabs[1].pathname).toBe('')
    })
  })


  describe('APPLY_TAB_SAVED', () => {
    it('cannot mark a valid live history saved from a bare id', async () => {
      const tab = makeTab({
        id: 't1',
        isSaved: false,
        history: { stack: [{ id: 'h1' }], index: 0, lastEditIndex: 0 }
      })
      editor.tabs = [tab]
      editor.APPLY_TAB_SAVED('t1')
      expect(editor.tabs[0].isSaved).toBe(false)
      expect(editor.tabs[0].lastSavedHistoryId).not.toBe('h1')
    })

    it('does nothing when tab is missing', async () => {
      editor.tabs = []
      expect(() => editor.APPLY_TAB_SAVED('nope')).not.toThrow()
    })
  })

  describe('APPLY_TAB_SAVE_FAILURE', () => {
    it('marks tab dirty and pushes a failure notification', async () => {
      const tab = makeTab({ id: 't1', isSaved: true })
      editor.tabs = [tab]
      editor.APPLY_TAB_SAVE_FAILURE('t1', 'EACCES')
      expect(editor.tabs[0].isSaved).toBe(false)
      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].style).toBe('crit')
    })

    it('falls back to global toast when the tab is unknown', async () => {
      editor.APPLY_TAB_SAVE_FAILURE('missing', 'boom')
      expect(notice.notify).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'error', message: 'boom' })
      )
    })
  })

  describe('FILE_SAVE_AS', () => {
    it('chooses a target without text, then writes a fresh owned version', async () => {
      editor.currentFile=makeTab({id:'as',pathname:'',markdown:'before',isSaved:false});editor.tabs=[editor.currentFile]
      invoke.mockImplementationOnce(async (_cmd:any,{request}:any)=>{editor.currentFile.markdown='after picker';editor.currentFile.contentRevision=1;return {...request,pathname:'/tmp/new.md'}})
        .mockImplementationOnce(async (_cmd:any,{request}:any)=>({...request,pathname:request.targetPath,filename:'new.md'}))
      expect((await editor.FILE_SAVE_AS()).status).toBe('completed')
      expect(invoke.mock.calls[0][0]).toBe('mt_document_choose_save_target')
      expect(invoke.mock.calls[0][1].request).not.toHaveProperty('markdown')
      expect(invoke.mock.calls[1][1].request.markdown).toBe('after picker')
      expect(editor.currentFile.pathname).toBe('/tmp/new.md');expect(editor.currentFile.isSaved).toBe(true)
    })
    it('keeps an untitled document on cancel or picker failure', async()=>{
      editor.currentFile=makeTab({id:'as',pathname:'',isSaved:false});editor.tabs=[editor.currentFile]
      invoke.mockResolvedValueOnce(null);expect((await editor.FILE_SAVE_AS()).status).toBe('cancelled')
      invoke.mockRejectedValueOnce(Error('picker failure'));expect((await editor.FILE_SAVE_AS()).status).toBe('failed')
      expect(editor.currentFile.pathname).toBe('');expect(editor.currentFile.isSaved).toBe(false)
    })
    it('is quiet without a current document',async()=>{editor.currentFile={};await editor.FILE_SAVE_AS();expect(invoke).not.toHaveBeenCalled()})
  })


  describe('APPLY_FILE_CHANGE', () => {
    function seedTab(over: Record<string, unknown> = {}) {
      const tab = makeTab({
        id: 'fc1',
        pathname: '/tmp/watched.md',
        filename: 'watched.md',
        isSaved: true,
        ...over
      })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()
      return tab
    }

    it("'change' marks tab dirty and pushes fileChangedOnDisk notification", async () => {
      // Disable auto-reload to test notification path
      const stubs = (globalThis as any).__editorStubs
      stubs.preferences.liveReload = false
      seedTab({ isSaved: true })
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/watched.md' })
      expect(editor.tabs[0].isSaved).toBe(false)
      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
      expect(editor.tabs[0].notifications[0].exclusiveType).toBe('file_changed')
      stubs.preferences.liveReload = true
    })

    it("'add' takes the same path as 'change' (case fall-through)", async () => {
      // Disable auto-reload to test notification path
      const stubs = (globalThis as any).__editorStubs
      stubs.preferences.liveReload = false
      seedTab({ isSaved: true })
      editor.APPLY_FILE_CHANGE('add', { pathname: '/tmp/watched.md' })
      expect(editor.tabs[0].isSaved).toBe(false)
      expect(editor.tabs[0].notifications[0].exclusiveType).toBe('file_changed')
      stubs.preferences.liveReload = true
    })

    it("'unlink' marks dirty + pushes fileRemovedOnDisk notification (showConfirm=false)", async () => {
      seedTab({ isSaved: true })
      editor.APPLY_FILE_CHANGE('unlink', { pathname: '/tmp/watched.md' })
      expect(editor.tabs[0].isSaved).toBe(false)
      const n = editor.tabs[0].notifications[0]
      expect(n.style).toBe('warn')
      expect(n.showConfirm).toBe(false)
      expect(n.exclusiveType).toBe('file_changed')
    })

    it('invalid type → console.error (no crash)', async () => {
      const spy = vi.spyOn(console, 'error').mockImplementation(() => {})
      seedTab({ isSaved: true })
      editor.APPLY_FILE_CHANGE('weird', { pathname: '/tmp/watched.md' })
      expect(spy).toHaveBeenCalledWith(expect.stringContaining('Invalid type'))
      // tab untouched (apart from finding it)
      expect(editor.tabs[0].notifications).toHaveLength(0)
      spy.mockRestore()
    })

    it('no tab matches pathname → console.error early return, no crash', async () => {
      const spy = vi.spyOn(console, 'error').mockImplementation(() => {})
      editor.tabs = []
      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/missing.md' })
      expect(spy).toHaveBeenCalledWith(expect.stringContaining('Cannot find tab'))
      spy.mockRestore()
    })

    it('no pathname in change payload → silent early return', async () => {
      seedTab({ isSaved: true })
      editor.APPLY_FILE_CHANGE('change', {})
      expect(editor.tabs[0].notifications).toHaveLength(0)
    })
  })

  // ─── Bootstrap ────────────────────────────────────────────────────

  describe('APPLY_BOOTSTRAP_EDITOR', () => {
    it('marks main store initialized and shows welcome screen (no blank tab) when addBlankTab=true', async () => {
      const main = (globalThis as any).__editorStubs.main
      main.init = false // reset (vi.resetAllMocks does not touch plain state)

      editor.APPLY_BOOTSTRAP_EDITOR({
        addBlankTab: true,
        markdownList: [],
        lineEnding: 'lf',
        sideBarVisibility: true,
        tabBarVisibility: false,
        sourceCodeModeEnabled: false
      })

      expect(main.SET_INITIALIZED).toHaveBeenCalled()
      expect(editor.tabs).toHaveLength(0)
    })

    it('opens a blank tab per markdownList entry when addBlankTab=false', async () => {
      editor.APPLY_BOOTSTRAP_EDITOR({
        addBlankTab: false,
        markdownList: ['# one', '# two', '# three'],
        lineEnding: 'lf',
        sideBarVisibility: false,
        tabBarVisibility: true,
        sourceCodeModeEnabled: true
      })
      expect(editor.tabs).toHaveLength(3)
      expect(editor.tabs.map((t: any) => t.markdown)).toEqual(['# one', '# two', '# three'])
      expect(editor.currentFile.markdown).toBe('# one') // first selected
    })

    it('null payload does not crash', async () => {
      expect(() => editor.APPLY_BOOTSTRAP_EDITOR(null)).not.toThrow()
    })
  })

  // ─── Misc ─────────────────────────────────────────────────────────

  describe('APPLY_EXPORT_SUCCESS', () => {
    it('pushes a success notification with a reveal action (C-NOTIFICATION-SYSTEM)', async () => {
      editor.APPLY_EXPORT_SUCCESS('/tmp/out.pdf')
      expect(notice.notify).toHaveBeenCalledTimes(1)
      const opts = notice.notify.mock.calls[0][0]
      expect(opts.severity).toBe('success')
      expect(opts.source).toBe('export')
      expect(opts.title).toBeTruthy()
      expect(opts.actions).toHaveLength(2)
      expect(opts.actions[0].kind).toBe('reveal')
      expect(typeof opts.actions[0].payload).toBe('function')
      expect(opts.actions[1].style).toBe('quiet')
      expect(typeof opts.actions[1].handler).toBe('function')
    })

    it('returns early on empty path', async () => {
      editor.APPLY_EXPORT_SUCCESS('')
      expect(notice.notify).not.toHaveBeenCalled()
    })
  })

  describe('copyGithubSlug', () => {
    it('writes slug to clipboard + success toast on hit', async () => {
      editor.listToc = [{ slug: 's1', githubSlug: 'github-slug-1' }]
      editor.copyGithubSlug('s1')
      expect(window.electron.clipboard.writeText).toHaveBeenCalledWith('#github-slug-1')
      expect(notice.notify).toHaveBeenCalled()
    })

    it('warns on miss', async () => {
      const spy = vi.spyOn(console, 'warn').mockImplementation(() => {})
      editor.listToc = []
      editor.copyGithubSlug('nope')
      expect(spy).toHaveBeenCalled()
      expect(notice.notify).not.toHaveBeenCalled()
      spy.mockRestore()
    })
  })

  describe('loadChange', () => {
    it('replaces tab content for a matched path and emits file-changed when current', async () => {
      const tab = makeTab({ id: 't1', pathname: '/tmp/x.md', filename: 'x.md' })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      editor.loadChange({
        pathname: '/tmp/x.md',
        data: {
          markdown: 'new content',
          filename: 'x.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'lf',
          adjustLineEndingOnSave: false,
          trimTrailingNewline: 3,
          isMixedLineEndings: false
        }
      })

      expect(editor.tabs[0].markdown).toBe('new content')
      expect(bus.emit).toHaveBeenCalledWith('file-changed', expect.any(Object))
    })

    it('errors out + notifies when no tab matches', async () => {
      const spy = vi.spyOn(console, 'error').mockImplementation(() => {})
      editor.tabs = []
      editor.loadChange({
        pathname: '/tmp/missing.md',
        data: {
          markdown: '',
          filename: 'missing.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'lf',
          adjustLineEndingOnSave: false,
          trimTrailingNewline: 3,
          isMixedLineEndings: false
        }
      })
      expect(spy).toHaveBeenCalledWith(expect.stringContaining('Cannot find tab'))
      expect(notice.notify).toHaveBeenCalled()
      spy.mockRestore()
    })

    it('pushes mixedLineEndings notification when flagged', async () => {
      const tab = makeTab({ id: 't1', pathname: '/tmp/x.md', filename: 'x.md' })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      editor.loadChange({
        pathname: '/tmp/x.md',
        data: {
          markdown: 'mixed',
          filename: 'x.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'crlf',
          adjustLineEndingOnSave: true,
          trimTrailingNewline: 3,
          isMixedLineEndings: true
        }
      })
      expect(editor.tabs[0].notifications).toHaveLength(1)
    })
  })

  // ─── Smoke / spot-checks for surface coverage ─────────────────────

  describe('action surface', () => {
    it('LISTEN_FOR_SAVE / LISTEN_FOR_SAVE_AS / LISTEN_FOR_NEW_TAB subscribe on bus', async () => {
      editor.LISTEN_FOR_SAVE()
      editor.LISTEN_FOR_SAVE_AS()
      editor.LISTEN_FOR_NEW_TAB()
      expect(bus.on).toHaveBeenCalledWith('mt::editor-ask-file-save', expect.any(Function))
      expect(bus.on).toHaveBeenCalledWith('mt::editor-ask-file-save-as', expect.any(Function))
      expect(bus.on).toHaveBeenCalledWith('mt::new-untitled-tab', expect.any(Function))
    })

    it('SET_LINE_ENDING changes the policy and keeps the document unsaved', async () => {
      editor.currentFile = makeTab({ id: 'a', lineEnding: 'lf', isSaved: false })
      editor.tabs = [editor.currentFile]
      editor.SET_LINE_ENDING('crlf')
      expect(editor.currentFile.lineEnding).toBe('crlf')
      expect(editor.currentFile.adjustLineEndingOnSave).toBe(true)
      expect(editor.currentFile.isSaved).toBe(false)
    })

    it('SET_LINE_ENDING is a no-op when value unchanged', async () => {
      editor.currentFile = makeTab({ id: 'a', lineEnding: 'lf', isSaved: false })
      editor.SET_LINE_ENDING('lf')
      expect(editor.currentFile.isSaved).toBe(false)
    })

    it('SEARCH writes a deep-cloned value to currentFile.searchMatches', async () => {
      editor.currentFile = makeTab({ id: 'a' })
      const value = { matches: [1], index: 0, value: 'foo' }
      editor.SEARCH(value)
      expect(editor.currentFile.searchMatches).toEqual(value)
      expect(editor.currentFile.searchMatches).not.toBe(value) // deep clone
    })

    it('SET_SAVE_STATUS_WHEN_REMOVE marks matching tab dirty', async () => {
      editor.tabs = [
        makeTab({ id: 'a', pathname: '/tmp/a.md', isSaved: true }),
        makeTab({ id: 'b', pathname: '/tmp/b.md', isSaved: true })
      ]
      editor.SET_SAVE_STATUS_WHEN_REMOVE({ pathname: '/tmp/a.md' })
      expect(editor.tabs[0].isSaved).toBe(false)
      expect(editor.tabs[1].isSaved).toBe(true)
    })

    it('CYCLE_TABS no-op with ≤1 tab', async () => {
      editor.tabs = [makeTab({ id: 'a' })]
      editor.currentFile = editor.tabs[0]
      editor.CYCLE_TABS(true)
      expect(editor.currentFile.id).toBe('a')
    })

    it('CYCLE_TABS rotates currentFile right', async () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' }), makeTab({ id: 'c' })]
      editor.currentFile = editor.tabs[0]
      editor.updateTabIdToIndex()
      editor.CYCLE_TABS(true)
      expect(editor.currentFile.id).toBe('b')
    })

    it('SWITCH_TAB_BY_INDEX warns on out-of-range', async () => {
      const spy = vi.spyOn(console, 'warn').mockImplementation(() => {})
      editor.tabs = [makeTab({ id: 'a' })]
      editor.currentFile = editor.tabs[0]
      editor.SWITCH_TAB_BY_INDEX(99)
      expect(spy).toHaveBeenCalled()
      spy.mockRestore()
    })

    it('SWITCH_TAB_BY_INDEX moves currentFile when valid', async () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' })]
      editor.currentFile = editor.tabs[0]
      editor.updateTabIdToIndex()
      editor.SWITCH_TAB_BY_INDEX(1)
      expect(editor.currentFile.id).toBe('b')
    })

    it('SWITCH_TAB_BY_FILEPATH switches on hit', async () => {
      editor.tabs = [
        makeTab({ id: 'a', pathname: '/x.md' }),
        makeTab({ id: 'b', pathname: '/y.md' })
      ]
      editor.currentFile = editor.tabs[0]
      editor.updateTabIdToIndex()
      editor.SWITCH_TAB_BY_FILEPATH('/y.md')
      expect(editor.currentFile.id).toBe('b')
    })

    it('SWITCH_TAB_BY_FILEPATH warns/errors on miss', async () => {
      const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {})
      const warnSpy = vi.spyOn(console, 'warn').mockImplementation(() => {})
      editor.tabs = [makeTab({ id: 'a', pathname: '/tmp/a.md' })]
      editor.currentFile = editor.tabs[0]
      editor.SWITCH_TAB_BY_FILEPATH('')
      editor.SWITCH_TAB_BY_FILEPATH('/nope.md')
      expect(warnSpy).toHaveBeenCalled()
      expect(errSpy).toHaveBeenCalled()
      errSpy.mockRestore()
      warnSpy.mockRestore()
    })
  })

  // ─── more action coverage ─────────────────────────────────────────

  describe('NEW_TAB_WITH_CONTENT', () => {
    function md(over: Record<string, unknown> = {}) {
      return {
        markdown: 'hello',
        filename: 'a.md',
        pathname: '/tmp/a.md',
        encoding: { encoding: 'utf8', isBom: false },
        lineEnding: 'lf',
        adjustLineEndingOnSave: false,
        trimTrailingNewline: 3,
        isMixedLineEndings: false,
        ...over
      }
    }

    it('creates a new tab and selects it', async () => {
      await editor.NEW_TAB_WITH_CONTENT({ markdownDocument: md(), selected: true })
      expect(editor.tabs).toHaveLength(1)
      expect(editor.currentFile.pathname).toBe('/tmp/a.md')
    })

    it('reuses an existing tab when path matches', async () => {
      await editor.NEW_TAB_WITH_CONTENT({ markdownDocument: md(), selected: true })
      await editor.NEW_TAB_WITH_CONTENT({ markdownDocument: md(), selected: true })
      expect(editor.tabs).toHaveLength(1)
    })

    it('warns + falls back to NEW_UNTITLED_TAB when document is missing', async () => {
      const spy = vi.spyOn(console, 'warn').mockImplementation(() => {})
      await editor.NEW_TAB_WITH_CONTENT({})
      expect(spy).toHaveBeenCalled()
      expect(editor.tabs).toHaveLength(1)
      spy.mockRestore()
    })

    it('pushes mixedLineEndings notification when flagged', async () => {
      await editor.NEW_TAB_WITH_CONTENT({
        markdownDocument: md({ isMixedLineEndings: true, lineEnding: 'crlf' }),
        selected: true
      })
      expect(editor.tabs[0].notifications.length).toBeGreaterThan(0)
    })

    it('appends without selection when selected=false', async () => {
      const t0 = makeTab({ id: 'pre', pathname: '/tmp/pre.md', isSaved: true })
      editor.tabs = [t0]
      editor.currentFile = t0
      editor.updateTabIdToIndex()
      await editor.NEW_TAB_WITH_CONTENT({
        markdownDocument: md({ pathname: '/tmp/new.md', filename: 'new.md' }),
        selected: false
      })
      expect(editor.tabs.length).toBe(2)
      expect(editor.currentFile.id).toBe('pre')
    })
  })

  describe('LISTEN_FOR_CONTENT_CHANGE', () => {
    it('updates markdown / wordCount / cursor / blocks on the matching tab', async () => {
      const tab = makeTab({
        id: 't1',
        pathname: '/tmp/x.md',
        markdown: 'old',
        history: { stack: [{ id: 'h0' }], index: 0, lastEditIndex: 0 },
        lastSavedHistoryId: 'h0'
      })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      editor.LISTEN_FOR_CONTENT_CHANGE({
        id: 't1',
        markdown: 'new content',
        wordCount: { word: 2, character: 11, paragraph: 1, all: 11 },
        cursor: { line: 0 },
        muyaIndexCursor: 1,
        history: { stack: [{ id: 'h1' }], index: 0, lastEditIndex: 0 },
        toc: [],
        blocks: []
      })

      expect(editor.tabs[0].markdown).toBe('new content')
      expect(editor.tabs[0].wordCount.word).toBe(2)
      expect(editor.tabs[0].isSaved).toBe(false)
    })

    it('throws when id is missing', async () => {
      expect(() =>
        editor.LISTEN_FOR_CONTENT_CHANGE({ id: undefined, markdown: '' })
      ).toThrow(/id was not set/)
    })

    it('returns silently when no tabs are open', async () => {
      editor.tabs = []
      expect(() =>
        editor.LISTEN_FOR_CONTENT_CHANGE({ id: 'anything', markdown: '' })
      ).not.toThrow()
    })

    it('returns silently when id is not in tabIdToIndex', async () => {
      editor.tabs = [makeTab({ id: 'a' })]
      editor.updateTabIdToIndex()
      expect(() =>
        editor.LISTEN_FOR_CONTENT_CHANGE({ id: 'stale', markdown: '' })
      ).not.toThrow()
    })

    it('keeps isSaved=true when saved text and format match after undo', async () => {
      const tab = makeTab({
        id: 't1',
        markdown: 'a',
        history: { stack: [{ id: 'h-saved' }], index: 0, lastEditIndex: 0 },
        lastSavedHistoryId: 'h-saved'
      })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      editor.LISTEN_FOR_CONTENT_CHANGE({
        id: 't1',
        markdown: 'a',
        history: { stack: [{ id: 'h-saved' }], index: 0, lastEditIndex: 0 }
      })
      expect(editor.tabs[0].isSaved).toBe(true)
    })
  })

  describe('CLOSE_OTHER_TABS / CLOSE_SAVED_TABS / CLOSE_ALL_TABS', () => {
    it('CLOSE_OTHER_TABS keeps only the given tab', async () => {
      const a = makeTab({ id: 'a', isSaved: true })
      const b = makeTab({ id: 'b', isSaved: true })
      const c = makeTab({ id: 'c', isSaved: true })
      editor.tabs = [a, b, c]
      editor.currentFile = b
      editor.updateTabIdToIndex()
      await editor.CLOSE_OTHER_TABS(b)
      expect(editor.tabs.map((t: any) => t.id)).toEqual(['b'])
    })

    it('CLOSE_SAVED_TABS removes only saved ones', async () => {
      const a = makeTab({ id: 'a', isSaved: true })
      const b = makeTab({ id: 'b', isSaved: false })
      editor.tabs = [a, b]
      editor.currentFile = a
      editor.updateTabIdToIndex()
      await editor.CLOSE_SAVED_TABS()
      expect(editor.tabs.map((t: any) => t.id)).toEqual(['b'])
    })

    it('CLOSE_ALL_TABS clears all (saved branch)', async () => {
      editor.tabs = [
        makeTab({ id: 'a', isSaved: true }),
        makeTab({ id: 'b', isSaved: true })
      ]
      editor.currentFile = editor.tabs[0]
      editor.updateTabIdToIndex()
      await editor.CLOSE_ALL_TABS()
      expect(editor.tabs).toHaveLength(0)
    })
  })

  describe('EXCHANGE_TABS_BY_ID', () => {
    it('moves tab to end when toId is falsy', async () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' }), makeTab({ id: 'c' })]
      editor.updateTabIdToIndex()
      editor.EXCHANGE_TABS_BY_ID({ fromId: 'a', toId: null })
      expect(editor.tabs.map((t: any) => t.id)).toEqual(['b', 'c', 'a'])
    })

    it('moves between two ids', async () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' }), makeTab({ id: 'c' })]
      editor.updateTabIdToIndex()
      editor.EXCHANGE_TABS_BY_ID({ fromId: 'c', toId: 'a' })
      expect(editor.tabs.map((t: any) => t.id)).toEqual(['c', 'a', 'b'])
    })

    it('returns early when fromId is unknown', async () => {
      editor.tabs = [makeTab({ id: 'a' })]
      editor.updateTabIdToIndex()
      editor.EXCHANGE_TABS_BY_ID({ fromId: 'missing', toId: 'a' })
      expect(editor.tabs.map((t: any) => t.id)).toEqual(['a'])
    })

    it('returns early when toId is unknown', async () => {
      editor.tabs = [makeTab({ id: 'a' }), makeTab({ id: 'b' })]
      editor.updateTabIdToIndex()
      editor.EXCHANGE_TABS_BY_ID({ fromId: 'a', toId: 'missing' })
      expect(editor.tabs.map((t: any) => t.id)).toEqual(['a', 'b'])
    })
  })

  describe('UPDATE_CURRENT_FILE / RENAME_FILE / RENAME', () => {
    it('UPDATE_CURRENT_FILE sets currentFile + emits file-changed', async () => {
      const tab = makeTab({ id: 't1', pathname: '/tmp/a.md', markdown: 'x' })
      editor.UPDATE_CURRENT_FILE(tab)
      expect(editor.currentFile.id).toBe('t1')
      expect(editor.tabs).toHaveLength(1)
      expect(bus.emit).toHaveBeenCalledWith('file-changed', expect.any(Object))
    })

    it('UPDATE_CURRENT_FILE no-ops when same id', async () => {
      const tab = makeTab({ id: 't1', pathname: '/tmp/a.md' })
      editor.UPDATE_CURRENT_FILE(tab)
      ;(bus.emit as any).mockClear()
      editor.UPDATE_CURRENT_FILE(tab)
      expect(bus.emit).not.toHaveBeenCalledWith('file-changed', expect.any(Object))
    })

    it('RENAME_FILE delegates and emits rename', async () => {
      const tab = makeTab({ id: 't1', pathname: '/tmp/a.md' })
      editor.RENAME_FILE(tab)
      expect(bus.emit).toHaveBeenCalledWith('rename')
    })

    it('RENAME calls move and updates tab state', async () => {
      const tab = makeTab({ id: 't1', pathname: '/tmp/a.md', filename: 'a.md' })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()
      await editor.RENAME('b.md')
      expect(window.fileUtils.move).toHaveBeenCalledWith('/tmp/a.md', '/tmp/b.md')
    })

    it('RENAME no-ops when filename unchanged', async () => {
      const tab = makeTab({ id: 't1', pathname: '/tmp/a.md', filename: 'a.md' })
      editor.tabs = [tab]
      editor.currentFile = tab
      await editor.RENAME('a.md')
      expect(window.fileUtils.move).not.toHaveBeenCalled()
    })
  })

  describe('EXPORT', () => {
    it('returns early when currentFile is empty', async () => {
      editor.currentFile = {}
      await editor.EXPORT({ type: 'styledHtml', content: '<p/>' })
      const { save } = await import('@tauri-apps/plugin-dialog')
      expect(save).not.toHaveBeenCalled()
    })

    it('PDF type saves through the native save dialog into mt_export_pdf (C-61)', async () => {
      const { invoke } = await import('@tauri-apps/api/core')
      const { save } = await import('@tauri-apps/plugin-dialog')
      invoke.mockClear()
      editor.currentFile = makeTab({ id: 't1', pathname: '/tmp/a.md', filename: 'a.md' })
      editor.tabs = [editor.currentFile]
      save.mockResolvedValueOnce('/tmp/out.pdf')
      await editor.EXPORT({
        type: 'pdf',
        pageOptions: { pageSize: 'A4', isLandscape: false }
      })
      expect(save).toHaveBeenCalledWith(
        expect.objectContaining({
          defaultPath: 'a.pdf',
          filters: [{ name: 'PDF', extensions: ['pdf'] }]
        })
      )
      expect(invoke).toHaveBeenCalledWith('mt_export_pdf', {
        path: '/tmp/out.pdf',
        pageOptions: { pageSize: 'A4', isLandscape: false }
      })
      expect(invoke).not.toHaveBeenCalledWith('mt_print_webview')
    })

    it('PDF type surfaces a notification when the PDF write fails', async () => {
      const { invoke } = await import('@tauri-apps/api/core')
      const { save } = await import('@tauri-apps/plugin-dialog')
      const notice = (await import('@/services/notification')).default
      editor.currentFile = makeTab({ id: 't1', pathname: '/tmp/a.md', filename: 'a.md' })
      editor.tabs = [editor.currentFile]
      save.mockResolvedValueOnce('/tmp/out.pdf')
      invoke.mockRejectedValueOnce(new Error('PDF write failed'))
      await editor.EXPORT({ type: 'pdf', pageOptions: {} })
      expect(notice.notify).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'error' })
      )
    })

    it('PDF save-cancel writes nothing and notifies nobody (C-61 corner-2)', async () => {
      const { invoke } = await import('@tauri-apps/api/core')
      const { save } = await import('@tauri-apps/plugin-dialog')
      const notice = (await import('@/services/notification')).default
      invoke.mockClear()
      editor.currentFile = makeTab({ id: 't1', pathname: '/tmp/a.md', filename: 'a.md' })
      editor.tabs = [editor.currentFile]
      save.mockResolvedValueOnce(null)
      await editor.EXPORT({ type: 'pdf', pageOptions: {} })
      expect(invoke).not.toHaveBeenCalled()
      expect(notice.notify).not.toHaveBeenCalled()
    })

    it('PRINT_RESPONSE removed — print uses the native panel via mt_print_webview (C-18)', async () => {
      expect(editor.PRINT_RESPONSE).toBeUndefined()
    })

    it('_pdfDefaultName uses the document name, else the first heading, else Untitled (C-61 corner-4)', async () => {
      editor.currentFile = makeTab({ id: 't1', pathname: '/tmp/a.md', filename: 'Notes.md' })
      expect(editor._pdfDefaultName()).toBe('Notes.pdf')

      editor.currentFile = makeTab({ id: 't3', pathname: '', filename: 'Untitled-1' })
      editor.listToc = [{ slug: 's1', githubSlug: 'g1', content: 'My Report', lvl: 1 }]
      expect(editor._pdfDefaultName()).toBe('My Report.pdf')

      editor.currentFile = makeTab({ id: 't4', pathname: '', filename: 'Untitled-1' })
      editor.listToc = []
      expect(editor._pdfDefaultName()).toBe('Untitled.pdf')
    })

    it('PRINT_DOCUMENT emits bus export with defaults on first use (C-61 R-1)', async () => {
      editor.currentFile = makeTab({ id: 't1', pathname: '/tmp/a.md', filename: 'a.md' })
      editor.tabs = [editor.currentFile]
      editor.PRINT_DOCUMENT()
      const [channel, payload] = bus.emit.mock.calls.at(-1)
      expect(channel).toBe('export')
      expect(payload.type).toBe('print')
      expect(payload).toEqual(
        expect.objectContaining({
          theme: null,
          pageMarginTop: 20,
          pageMarginRight: 15,
          pageMarginBottom: 20,
          pageMarginLeft: 15,
          tocIncludeTopHeading: true
        })
      )
    })

    it('PRINT_DOCUMENT is a no-op without a document', async () => {
      editor.currentFile = {}
      editor.PRINT_DOCUMENT()
      expect(bus.emit).not.toHaveBeenCalled()
    })

    it('REMEMBER_EXPORT_OPTIONS feeds PRINT_DOCUMENT and drops per-flow keys (C-61 R-1)', async () => {
      editor.currentFile = makeTab({ id: 't1', pathname: '/tmp/a.md', filename: 'a.md' })
      editor.tabs = [editor.currentFile]
      editor.REMEMBER_EXPORT_OPTIONS({
        type: 'pdf',
        pageSize: 'A5',
        isLandscape: true,
        htmlTitle: 'ignored',
        theme: 'academic',
        pageMarginTop: 8,
        tocTitle: 'TOC',
        header: { type: 1, left: '', center: 'H', right: '' }
      })
      editor.PRINT_DOCUMENT()
      const payload = bus.emit.mock.calls.at(-1)[1]
      expect(payload.type).toBe('print')
      expect(payload.theme).toBe('academic')
      expect(payload.pageMarginTop).toBe(8)
      expect(payload.tocTitle).toBe('TOC')
      expect(payload.header).toEqual({ type: 1, left: '', center: 'H', right: '' })
      // per-flow keys never leak into the print payload
      expect(payload.pageSize).toBeUndefined()
      expect(payload.isLandscape).toBeUndefined()
      expect(payload.htmlTitle).toBeUndefined()
      expect(window.localStorage.getItem('mark-last-print-options')).toBeTruthy()
    })

    it('getRememberedExportAppearance merges defaults with the remembered payload (C-EXPORT-SINGLE-PAGE R-5, corner-8)', async () => {
      const editorMod = await import('@/store/editor')
      editor.REMEMBER_EXPORT_OPTIONS({
        type: 'pdf',
        pageSize: 'A5',
        isLandscape: true,
        theme: 'academic',
        pageMarginTop: 8,
        tocTitle: 'TOC',
        header: { type: 1, left: '', center: 'H', right: '' },
        fontSize: 12,
        lineHeight: 1.4,
        fontFamily: 'Georgia',
        headerFooterStyled: true,
        headerFooterFontSize: 10
      })
      const appearance = editorMod.getRememberedExportAppearance()
      // remembered values win
      expect(appearance.theme).toBe('academic')
      expect(appearance.pageMarginTop).toBe(8)
      expect(appearance.tocTitle).toBe('TOC')
      expect(appearance.header).toEqual({ type: 1, left: '', center: 'H', right: '' })
      // optional keys the dialog infers toggles from stay present
      expect(appearance.fontSize).toBe(12)
      expect(appearance.headerFooterFontSize).toBe(10)
      // missing keys fall back to factory defaults
      expect(appearance.pageMarginRight).toBe(15)
      expect(appearance.pageMarginBottom).toBe(20)
      expect(appearance.tocIncludeTopHeading).toBe(true)
      // per-flow geometry never leaks into the remembered shape
      expect(appearance.pageSize).toBeUndefined()
      expect(appearance.isLandscape).toBeUndefined()
      expect(appearance.htmlTitle).toBeUndefined()
    })
  })

  describe('SHOW_IMAGE_DELETION_URL', () => {
    it('shows a notification (notify is awaited; clipboard write happens on resolve)', async () => {
      editor.SHOW_IMAGE_DELETION_URL('https://example.com/del')
      expect(notice.notify).toHaveBeenCalled()
    })
  })

  describe('FORMAT_LINK_CLICK', () => {
    it('emits scroll-to-header on local anchor link', async () => {
      editor.listToc = [{ slug: 'h1', githubSlug: 'h-one' }]
      editor.FORMAT_LINK_CLICK({ data: { href: '#h-one' }, dirname: '/tmp' })
      expect(bus.emit).toHaveBeenCalledWith('scroll-to-header', 'h1')
    })

    it('returns early on bare # link', async () => {
      editor.FORMAT_LINK_CLICK({ data: { href: '#' }, dirname: '/' })
      expect(bus.emit).not.toHaveBeenCalledWith('scroll-to-header', expect.anything())
    })

    it('forwards non-anchor links to the native command', async () => {
      editor.FORMAT_LINK_CLICK({ data: { href: 'https://x.com' }, dirname: '/' })
      expect(invoke).toHaveBeenCalledWith('mt_format_link_click', expect.any(Object))
    })

    it('explains a refused local target with a reveal action and stays quiet otherwise', async () => {
      const notify = notice.notify as any
      notify.mockClear()
      const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
      invoke.mockRejectedValueOnce('LINK_REFUSAL:{"kind":"refused","reveal":"/d/a.html"}')
      await editor.FORMAT_LINK_CLICK({ data: { href: 'a.html' }, dirname: '/d' })
      expect(notify).toHaveBeenCalledTimes(1)
      expect(notify.mock.calls[0][0].actions).toHaveLength(1)
      invoke.mockRejectedValueOnce('Failed to open path: boom')
      await editor.FORMAT_LINK_CLICK({ data: { href: 'b.pdf' }, dirname: '/d' })
      expect(notify).toHaveBeenCalledTimes(1)
      expect(warn).toHaveBeenCalled()
      warn.mockRestore()
    })

    // C-LINK-REFUSAL-NOTICE T-003: the native command refuses a missing
    // Markdown target as missing, so the user sees "not found" and no tab
    // or generic open-failure notice appears.
    it('shows the not-found notice for a missing Markdown target', async () => {
      const notify = notice.notify as any
      notify.mockClear()
      invoke.mockRejectedValueOnce('LINK_REFUSAL:{"kind":"missing","reveal":null}')
      await editor.FORMAT_LINK_CLICK({ data: { href: 'notes/gone.md' }, dirname: '/d' })
      expect(notify).toHaveBeenCalledTimes(1)
      const opts = notify.mock.calls[0][0]
      expect(opts.title).toBe('linkRefusal.missingTitle')
      expect(opts.message).toBe('linkRefusal.missingBody')
      expect(opts.actions).toEqual([])
    })

    it('a refused notice without a reveal action does not promise one', async () => {
      const notify = notice.notify as any
      notify.mockClear()
      invoke.mockRejectedValueOnce('LINK_REFUSAL:{"kind":"refused","reveal":null}')
      await editor.FORMAT_LINK_CLICK({ data: { href: '../outside/page.html' }, dirname: '/d' })
      const opts = notify.mock.calls[0][0]
      expect(opts.message).toBe('linkRefusal.refusedBody')
      expect(opts.actions).toEqual([])
    })
  })

  describe('UPDATE_LINE_ENDING_MENU', () => {
    it('invokes mt_update_line_ending_menu when lineEnding exists', async () => {
      const { invoke } = await import('@tauri-apps/api/core')
      editor.currentFile = makeTab({ id: 't1', lineEnding: 'lf' })
      await editor.UPDATE_LINE_ENDING_MENU()
      expect(invoke).toHaveBeenCalledWith(
        'mt_update_line_ending_menu',
        { lineEnding: 'lf' }
      )
    })

    it('no-ops without lineEnding', async () => {
      const { invoke } = await import('@tauri-apps/api/core')
      ;(invoke as any).mockClear()
      editor.currentFile = {}
      await editor.UPDATE_LINE_ENDING_MENU()
      expect(invoke).not.toHaveBeenCalledWith(
        'mt_update_line_ending_menu',
        expect.anything()
      )
    })
  })

  describe('ASK_FOR_IMAGE_PATH', () => {
    it('routes through ipcRenderer.invoke', async () => {
      ;(window.electron.ipcRenderer.invoke as any).mockResolvedValueOnce('/tmp/img.png')
      const r = await editor.ASK_FOR_IMAGE_PATH()
      expect(window.electron.ipcRenderer.invoke).toHaveBeenCalledWith('mt::ask-for-image-path')
      expect(r).toBe('/tmp/img.png')
    })
  })

  describe('ASK_FOR_IMAGE_AUTO_PATH', () => {
    it('returns [] when there is no current pathname', async () => {
      editor.currentFile = {}
      const result = await editor.ASK_FOR_IMAGE_AUTO_PATH('img.png')
      expect(result).toEqual([])
    })
  })

  describe('SELECTION_FORMATS', () => {
    it('sends mt::update-format-menu', async () => {
      editor.SELECTION_FORMATS([{ type: 'strong' }, { type: 'em' }])
      expect(window.electron.ipcRenderer.send).toHaveBeenCalledWith(
        'mt::update-format-menu',
        expect.any(Number),
        expect.objectContaining({ strong: true, em: true })
      )
    })
  })

  describe('zoom + listeners surface', () => {
    it('EDIT_ZOOM updates preferences and sets CSS variable', async () => {
      editor.EDIT_ZOOM(1.25)
      expect(document.documentElement.style.getPropertyValue('--content-zoom')).toBe('1.25')
    })

    it('LISTEN_WINDOW_ZOOM subscribes', async () => {
      editor.LISTEN_WINDOW_ZOOM()
      expect(bus.on).toHaveBeenCalledWith('mt::window-zoom', expect.any(Function))
    })

    it('LISTEN_FOR_MOVE_TO / LISTEN_FOR_RENAME / APPLY_WINDOW_CLOSE_TAB / LISTEN_FOR_TAB_CYCLE / LINTEN_FOR_SET_LINE_ENDING / LINTEN_FOR_SET_ENCODING / LINTEN_FOR_SET_FINAL_NEWLINE register bus subs', async () => {
      editor.LISTEN_FOR_MOVE_TO()
      editor.LISTEN_FOR_RENAME()
      editor.LISTEN_FOR_CLOSE_TAB()
      editor.LISTEN_FOR_TAB_CYCLE()
      editor.LINTEN_FOR_SET_LINE_ENDING()
      editor.LINTEN_FOR_SET_ENCODING()
      editor.LINTEN_FOR_SET_FINAL_NEWLINE()
      expect(bus.on).toHaveBeenCalledWith('mt::editor-move-file', expect.any(Function))
      expect(bus.on).toHaveBeenCalledWith('mt::editor-rename-file', expect.any(Function))
      expect(bus.on).toHaveBeenCalledWith('mt::editor-close-tab', expect.any(Function))
      expect(bus.on).toHaveBeenCalledWith('mt::tabs-cycle-left', expect.any(Function))
      expect(bus.on).toHaveBeenCalledWith('mt::tabs-cycle-right', expect.any(Function))
      expect(bus.on).toHaveBeenCalledWith('mt::set-line-ending', expect.any(Function))
      expect(bus.on).toHaveBeenCalledWith('mt::set-file-encoding', expect.any(Function))
      expect(bus.on).toHaveBeenCalledWith('mt::set-final-newline', expect.any(Function))
    })
  })

  describe('ASK_FOR_SAVE_ALL', () => {
    it('closeTabs=true with no unsaved → CLOSE_TABS for all', async () => {
      const a = makeTab({ id: 'a', isSaved: true, markdown: 'x' })
      const b = makeTab({ id: 'b', isSaved: true, markdown: 'y' })
      editor.tabs = [a, b]
      editor.currentFile = a
      editor.updateTabIdToIndex()
      await editor.ASK_FOR_SAVE_ALL(true)
      // tabs should be closed
      expect(editor.tabs).toHaveLength(0)
    })

    it('Save All does not close clean documents or use the unregistered legacy transport', async () => {
      const a = makeTab({ id: 'a', isSaved: false, pathname: '/tmp/a.md', markdown: 'edits' })
      editor.tabs = [a]
      editor.currentFile = a
      editor.updateTabIdToIndex()
      await editor.ASK_FOR_SAVE_ALL(false)
      expect(window.electron.ipcRenderer.send).not.toHaveBeenCalledWith(
        'mt::save-tabs',
        expect.any(Array)
      )
    })
  })

  describe('MOVE_FILE_TO + RESPONSE_FOR_RENAME', () => {
    it('MOVE_FILE_TO opens folder picker and moves file', async () => {
      const { open } = await import('@tauri-apps/plugin-dialog')
      ;(open as any).mockResolvedValueOnce('/new/dir')
      const tab = makeTab({ id: 't1', pathname: '/tmp/a.md', filename: 'a.md' })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()
      await editor.MOVE_FILE_TO()
      expect(open).toHaveBeenCalledWith({ directory: true, multiple: false })
      expect(window.fileUtils.move).toHaveBeenCalledWith('/tmp/a.md', '/new/dir/a.md')
    })

    it('MOVE_FILE_TO with no id is a no-op', async () => {
      editor.currentFile = {}
      await editor.MOVE_FILE_TO()
      expect(window.fileUtils.move).not.toHaveBeenCalled()
    })

    it('RESPONSE_FOR_RENAME emits rename when path is set', async () => {
      const tab = makeTab({ id: 't1', pathname: '/tmp/a.md' })
      editor.tabs = [tab]
      editor.currentFile = tab
      await editor.RESPONSE_FOR_RENAME()
      expect(bus.emit).toHaveBeenCalledWith('rename')
    })

    it('RESPONSE_FOR_RENAME with no id is a no-op', async () => {
      editor.currentFile = {}
      await editor.RESPONSE_FOR_RENAME()
      expect(bus.emit).not.toHaveBeenCalledWith('rename')
    })
  })

  describe('SELECTION_CHANGE', () => {
    it('writes search value snapshot when selection on a single line', async () => {
      editor.currentFile = makeTab({ id: 't1' })
      editor.tabs = [editor.currentFile]
      editor.SELECTION_CHANGE({
        start: { key: 'k', offset: 0, block: { text: 'hello world', functionType: '' }, type: 'span' },
        end: { key: 'k', offset: 5, block: { text: 'hello world', functionType: '' }, type: 'span' },
        affiliation: []
      })
      expect(editor.currentFile.searchMatches.value).toBe('hello')
    })
  })

  // ─── APPLY_FILE_CHANGE live-reload (M-032) ──────────────────────────

  describe('APPLY_FILE_CHANGE autoSave / liveReload', () => {
    let stubs: any

    beforeEach(() => {
      stubs = (globalThis as any).__editorStubs
      stubs.ipcFs.read.mockReset()
    })

    afterEach(() => {
      stubs.preferences.autoSave = false
      stubs.preferences.liveReload = true
      vi.useRealTimers()
    })

    // (a) Legacy path: autoSave=true + change WITH data -> loadChange, content updated
    it('autoSave=true + change WITH data triggers loadChange directly (legacy path)', async () => {
      stubs.preferences.autoSave = true
      const tab = makeTab({
        id: 't1',
        pathname: '/tmp/x.md',
        filename: 'x.md',
        isSaved: true
      })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      editor.APPLY_FILE_CHANGE('change', {
        pathname: '/tmp/x.md',
        data: {
          markdown: 'new disk content',
          filename: 'x.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'lf',
          adjustLineEndingOnSave: false,
          trimTrailingNewline: 3,
          isMixedLineEndings: false
        }
      })
      expect(editor.tabs[0].markdown).toBe('new disk content')
      // ipcFs.read should NOT be called when data is present
      expect(stubs.ipcFs.read).not.toHaveBeenCalled()
    })

    // (b) Watcher path: autoSave=true + change WITHOUT data -> async ipcFs.read
    it('autoSave=true + change WITHOUT data reads from disk after settle delay', async () => {
      vi.useFakeTimers()
      stubs.preferences.autoSave = true
      stubs.ipcFs.read.mockResolvedValueOnce('disk content from watcher')

      const tab = makeTab({
        id: 't1',
        pathname: '/tmp/x.md',
        filename: 'x.md',
        markdown: 'old content',
        isSaved: true
      })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/x.md' })

      // Before settle delay: content unchanged
      expect(editor.tabs[0].markdown).toBe('old content')

      // Advance past the 100ms settle delay and flush async
      vi.advanceTimersByTime(100)
      await vi.runAllTimersAsync()

      expect(stubs.ipcFs.read).toHaveBeenCalledWith('/tmp/x.md')
      expect(editor.tabs[0].markdown).toBe('disk content from watcher')
    })

    // (c) liveReload=true never authorizes overwriting unsaved edits
    it('liveReload=true + dirty tab preserves edits and offers the conflict choice', async () => {
      vi.useFakeTimers()
      stubs.preferences.autoSave = false
      stubs.preferences.liveReload = true
      stubs.ipcFs.read.mockResolvedValueOnce('live reload content')

      const tab = makeTab({
        id: 't1',
        pathname: '/tmp/x.md',
        filename: 'x.md',
        markdown: 'unsaved edits',
        isSaved: false
      })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/x.md' })

      vi.advanceTimersByTime(100)
      await vi.runAllTimersAsync()

      // FIX-024: the save-echo classification probes the disk once before
      // the dialog — the content-identical echo is dropped, anything else
      // still reaches this conflict choice.
      expect(stubs.ipcFs.read).toHaveBeenCalledTimes(1)
      expect(editor.tabs[0].markdown).toBe('unsaved edits')
      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
    })

    // (d) Hash-skip: content unchanged -> no reload
    it('liveReload=true + content unchanged (hash-skip) does not reload', async () => {
      vi.useFakeTimers()
      stubs.preferences.autoSave = false
      stubs.preferences.liveReload = true
      stubs.ipcFs.read.mockResolvedValueOnce('same content')

      const tab = makeTab({
        id: 't1',
        pathname: '/tmp/x.md',
        filename: 'x.md',
        markdown: 'same content',
        isSaved: true
      })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      const originalMarkdown = editor.tabs[0].markdown

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/x.md' })

      vi.advanceTimersByTime(100)
      await vi.runAllTimersAsync()

      expect(stubs.ipcFs.read).toHaveBeenCalledWith('/tmp/x.md')
      // Content should be unchanged (hash-skip)
      expect(editor.tabs[0].markdown).toBe(originalMarkdown)
      // bus.emit should NOT have been called with file-changed for this
      expect(bus.emit).not.toHaveBeenCalledWith('file-changed', expect.anything())
    })

    // (e) liveReload=false + autoSave=false -> notification, no auto-reload
    it('liveReload=false + autoSave=false shows notification instead of auto-reload', async () => {
      stubs.preferences.autoSave = false
      stubs.preferences.liveReload = false

      const tab = makeTab({
        id: 't1',
        pathname: '/tmp/x.md',
        filename: 'x.md',
        isSaved: true
      })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/x.md' })

      // Should show notification, not auto-reload
      expect(editor.tabs[0].notifications).toHaveLength(1)
      expect(editor.tabs[0].notifications[0].showConfirm).toBe(true)
      expect(stubs.ipcFs.read).not.toHaveBeenCalled()
    })

    // (f) ipcFs.read failure -> console.error, no crash, tab unchanged
    it('ipcFs.read failure logs error and leaves tab unchanged', async () => {
      vi.useFakeTimers()
      stubs.preferences.autoSave = true
      stubs.ipcFs.read.mockRejectedValueOnce(new Error('ENOENT'))

      const spy = vi.spyOn(console, 'error').mockImplementation(() => {})

      const tab = makeTab({
        id: 't1',
        pathname: '/tmp/x.md',
        filename: 'x.md',
        markdown: 'original',
        isSaved: true
      })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      editor.APPLY_FILE_CHANGE('change', { pathname: '/tmp/x.md' })

      vi.advanceTimersByTime(100)
      await vi.runAllTimersAsync()

      expect(spy).toHaveBeenCalledWith(
        expect.stringContaining('[editor][live_reload][BLOCK_READ_FAILED'),
        expect.any(Error)
      )
      // Tab content unchanged
      expect(editor.tabs[0].markdown).toBe('original')
      spy.mockRestore()
    })
  })

  // ─── loadChange cursor/scrollTop preservation (M-032) ───────────────

  describe('loadChange cursor/scrollTop preservation', () => {
    // (g) loadChange preserves cursor, scrollTop, muyaIndexCursor
    it('preserves cursor, scrollTop, and muyaIndexCursor after Object.assign', async () => {
      const savedCursor = { start: { key: 'k1', offset: 5 }, end: { key: 'k1', offset: 10 } }
      const tab = makeTab({
        id: 't1',
        pathname: '/tmp/x.md',
        filename: 'x.md',
        markdown: 'old',
        cursor: savedCursor,
        scrollTop: 350,
        muyaIndexCursor: { key: 'block-7', offset: 3 }
      })
      editor.tabs = [tab]
      editor.currentFile = tab
      editor.updateTabIdToIndex()

      editor.loadChange({
        pathname: '/tmp/x.md',
        data: {
          markdown: 'new content after reload',
          filename: 'x.md',
          encoding: { encoding: 'utf8', isBom: false },
          lineEnding: 'lf',
          adjustLineEndingOnSave: false,
          trimTrailingNewline: 3,
          isMixedLineEndings: false
        }
      })

      expect(editor.tabs[0].markdown).toBe('new content after reload')
      // Cursor/scroll state must survive the reload
      expect(editor.tabs[0].cursor).toEqual(savedCursor)
      expect(editor.tabs[0].scrollTop).toBe(350)
      expect(editor.tabs[0].muyaIndexCursor).toEqual({ key: 'block-7', offset: 3 })
    })
  })
})
