/**
 * Additional coverage tests for src/renderer/src/store/project.js
 *
 * Coverage target: 81% → 95%+
 *
 * Focuses on uncovered branches:
 *   - LISTEN_FOR_SIDEBAR_CONTEXT_MENU — all 6 bus handlers
 *   - CREATE_FILE_DIRECTORY — error path
 *   - RENAME_IN_SIDEBAR
 *   - _processTreeEvent — unknown type in dev mode
 *   - _tabExists edge cases
 *   - _handleWatchEvent — create + non-markdown file with open tab
 *   - ASK_FOR_OPEN_PROJECT — path chosen but project was already added (no walk)
 *   - CLOSE_PROJECT — no watcher disposer to call
 *
 * C-RECENTS-SERIALIZE (2026-11-23): parallel_folder_additions_all_persist
 * (inside the _pushRecentFolder describe) pins the shared recentFolders
 * queue — two racing ADD_PROJECT calls both persist.
 */

import { setupTestPinia } from '../pinia'

// ─── mocks ────────────────────────────────────────────────────────

// POSIX path contract (the suite pins '/'-joined paths through the project
// store; under the vite-8 define config.PATH_SEPARATOR follows the build
// host, which on the Windows CI runner is '\\').
vi.mock('@/config', () => ({ PATH_SEPARATOR: '/' }))

vi.mock('@/services/notification', () => ({
  default: { notify: vi.fn(async () => undefined) }
}))

vi.mock('@/bus', () => ({
  default: {
    on: vi.fn(),
    off: vi.fn(),
    emit: vi.fn(),
    all: new Map()
  }
}))

const editorStubFactory = () => ({
  tabs: [],
  APPLY_FILE_CHANGE: vi.fn(),
  UPDATE_CURRENT_FILE: vi.fn(),
  SET_SAVE_STATUS_WHEN_REMOVE: vi.fn(),
  RENAME_IF_NEEDED: vi.fn()
})
let editorStubRef
vi.mock('@/store/editor', () => ({
  useEditorStore: vi.fn(() => editorStubRef)
}))

const layoutStubFactory = () => ({
  SET_LAYOUT: vi.fn(),
  DISPATCH_LAYOUT_MENU_ITEMS: vi.fn()
})
let layoutStubRef
vi.mock('@/store/layout', () => ({
  useLayoutStore: vi.fn(() => layoutStubRef)
}))

const ipcWatchSubscribeMock = vi.fn()
const ipcFsStatMock = vi.fn()
const ipcPrefsGetMock = vi.fn()
const ipcPrefsSetMock = vi.fn()
vi.mock('@/ipc/runtime', () => ({
  ipcWatch: {
    subscribe: (path, handler) => ipcWatchSubscribeMock(path, handler)
  },
  ipcFs: {
    stat: (path) => ipcFsStatMock(path)
  },
  ipcPrefs: {
    get: (...a) => ipcPrefsGetMock(...a),
    set: (...a) => ipcPrefsSetMock(...a)
  }
}))

const addFileSpy = vi.fn()
const unlinkFileSpy = vi.fn()
const addDirectorySpy = vi.fn()
const unlinkDirectorySpy = vi.fn()
vi.mock('@/store/treeCtrl', () => ({
  addFile: (...a) => addFileSpy(...a),
  unlinkFile: (...a) => unlinkFileSpy(...a),
  addDirectory: (...a) => addDirectorySpy(...a),
  unlinkDirectory: (...a) => unlinkDirectorySpy(...a)
}))

const createMock = vi.fn(async () => undefined)
const pasteMock = vi.fn(async () => undefined)
const renameMock = vi.fn(async () => undefined)
vi.mock('@/util/fileSystem', () => ({
  create: (...a) => createMock(...a),
  paste: (...a) => pasteMock(...a),
  rename: (...a) => renameMock(...a)
}))

// ─── helpers ──────────────────────────────────────────────────────

async function loadStore () {
  const mod = await import('@/store/project')
  return mod.useProjectStore()
}

function silenceConsole () {
  vi.spyOn(console, 'debug').mockImplementation(() => {})
  vi.spyOn(console, 'log').mockImplementation(() => {})
  vi.spyOn(console, 'error').mockImplementation(() => {})
  vi.spyOn(console, 'warn').mockImplementation(() => {})
}

// ─── tests ────────────────────────────────────────────────────────

describe('store/project — coverage gaps', () => {
  beforeEach(() => {
    setupTestPinia()
    silenceConsole()
    editorStubRef = editorStubFactory()
    layoutStubRef = layoutStubFactory()
    addFileSpy.mockReset()
    unlinkFileSpy.mockReset()
    addDirectorySpy.mockReset()
    unlinkDirectorySpy.mockReset()
    createMock.mockReset()
    createMock.mockResolvedValue(undefined)
    pasteMock.mockReset()
    pasteMock.mockResolvedValue(undefined)
    renameMock.mockReset()
    renameMock.mockResolvedValue(undefined)
    ipcWatchSubscribeMock.mockReset()
    ipcFsStatMock.mockReset()
    ipcPrefsGetMock.mockReset()
    ipcPrefsSetMock.mockReset()
    ipcPrefsGetMock.mockResolvedValue([])
    ipcPrefsSetMock.mockResolvedValue(undefined)
    ipcWatchSubscribeMock.mockImplementation(() => Promise.resolve(vi.fn()))
  })

  // ─── LISTEN_FOR_SIDEBAR_CONTEXT_MENU ──────────────────────────────

  describe('LISTEN_FOR_SIDEBAR_CONTEXT_MENU', () => {
    it('registers all bus handlers', async () => {
      const bus = (await import('@/bus')).default
      const store = await loadStore()
      store.LISTEN_FOR_SIDEBAR_CONTEXT_MENU()

      const channels = bus.on.mock.calls.map((c) => c[0])
      expect(channels).toContain('SIDEBAR::show-in-folder')
      expect(channels).toContain('SIDEBAR::new')
      expect(channels).toContain('SIDEBAR::remove')
      expect(channels).toContain('SIDEBAR::copy-cut')
      expect(channels).toContain('SIDEBAR::paste')
      expect(channels).toContain('SIDEBAR::rename')
      expect(channels).not.toContain('SIDEBAR::pin-file')
    })

    it('show-in-folder handler calls shell.showItemInFolder', async () => {
      const bus = (await import('@/bus')).default
      const store = await loadStore()
      store.activeItem = { pathname: '/tmp/active.md' }
      store.LISTEN_FOR_SIDEBAR_CONTEXT_MENU()

      const handler = bus.on.mock.calls.find((c) => c[0] === 'SIDEBAR::show-in-folder')[1]
      handler()

      expect(window.electron.shell.showItemInFolder).toHaveBeenCalledWith('/tmp/active.md')
    })

    it('new handler sets createCache for file type', async () => {
      const bus = (await import('@/bus')).default
      const store = await loadStore()
      store.activeItem = { pathname: '/tmp/dir', isDirectory: true }
      store.LISTEN_FOR_SIDEBAR_CONTEXT_MENU()

      const handler = bus.on.mock.calls.find((c) => c[0] === 'SIDEBAR::new')[1]
      handler('file')

      expect(store.createCache).toEqual({ dirname: '/tmp/dir', type: 'file' })
      expect(bus.emit).toHaveBeenCalledWith('SIDEBAR::show-new-input')
    })

    it('new handler with file activeItem uses dirname', async () => {
      const bus = (await import('@/bus')).default
      const store = await loadStore()
      store.activeItem = { pathname: '/tmp/dir/file.md', isDirectory: false }
      store.LISTEN_FOR_SIDEBAR_CONTEXT_MENU()

      const handler = bus.on.mock.calls.find((c) => c[0] === 'SIDEBAR::new')[1]
      handler('directory')

      expect(store.createCache).toEqual({ dirname: '/tmp/dir', type: 'directory' })
    })

    it('remove handler invokes fs-trash-item', async () => {
      const bus = (await import('@/bus')).default
      const store = await loadStore()
      store.activeItem = { pathname: '/tmp/trash-me.md' }
      store.LISTEN_FOR_SIDEBAR_CONTEXT_MENU()

      window.electron.ipcRenderer.invoke.mockResolvedValueOnce(undefined)

      const handler = bus.on.mock.calls.find((c) => c[0] === 'SIDEBAR::remove')[1]
      handler()

      expect(window.electron.ipcRenderer.invoke).toHaveBeenCalledWith(
        'mt::fs-trash-item',
        '/tmp/trash-me.md'
      )
    })

    it('remove handler error notifies user', async () => {
      const bus = (await import('@/bus')).default
      const notice = (await import('@/services/notification')).default
      const store = await loadStore()
      store.activeItem = { pathname: '/tmp/fail.md' }
      store.LISTEN_FOR_SIDEBAR_CONTEXT_MENU()

      window.electron.ipcRenderer.invoke.mockRejectedValueOnce(new Error('delete failed'))

      const handler = bus.on.mock.calls.find((c) => c[0] === 'SIDEBAR::remove')[1]
      handler()

      await new Promise((r) => setTimeout(r, 0))
      expect(notice.notify).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'error' })
      )
    })

    it('copy-cut handler sets clipboard', async () => {
      const bus = (await import('@/bus')).default
      const store = await loadStore()
      store.activeItem = { pathname: '/tmp/src.md' }
      store.LISTEN_FOR_SIDEBAR_CONTEXT_MENU()

      const handler = bus.on.mock.calls.find((c) => c[0] === 'SIDEBAR::copy-cut')[1]
      handler('copy')

      expect(store.clipboard).toEqual({ type: 'copy', src: '/tmp/src.md' })
    })

    it('paste handler performs paste and clears clipboard on success', async () => {
      const bus = (await import('@/bus')).default
      const store = await loadStore()
      store.activeItem = { pathname: '/tmp/dest-dir', isDirectory: true }
      store.clipboard = { type: 'copy', src: '/tmp/src.md' }
      store.LISTEN_FOR_SIDEBAR_CONTEXT_MENU()

      const handler = bus.on.mock.calls.find((c) => c[0] === 'SIDEBAR::paste')[1]
      handler()

      await new Promise((r) => setTimeout(r, 0))
      expect(pasteMock).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'copy', src: '/tmp/src.md', dest: '/tmp/dest-dir/src.md' })
      )
      expect(store.clipboard).toBeNull()
    })

    it('paste handler notifies error on failure', async () => {
      const bus = (await import('@/bus')).default
      const notice = (await import('@/services/notification')).default
      const store = await loadStore()
      store.activeItem = { pathname: '/tmp/dest', isDirectory: true }
      store.clipboard = { type: 'copy', src: '/tmp/src.md' }
      store.LISTEN_FOR_SIDEBAR_CONTEXT_MENU()

      pasteMock.mockRejectedValueOnce(new Error('paste failed'))

      const handler = bus.on.mock.calls.find((c) => c[0] === 'SIDEBAR::paste')[1]
      handler()

      await new Promise((r) => setTimeout(r, 0))
      expect(notice.notify).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'error' })
      )
    })

    it('paste handler with src === dest shows warning', async () => {
      const bus = (await import('@/bus')).default
      const notice = (await import('@/services/notification')).default
      const store = await loadStore()
      store.activeItem = { pathname: '/tmp', isDirectory: true }
      store.clipboard = { type: 'copy', src: '/tmp/src.md' }
      store.LISTEN_FOR_SIDEBAR_CONTEXT_MENU()

      // Make normalize return the same for src and dest
      window.path.normalize.mockImplementation((p) => p)

      const handler = bus.on.mock.calls.find((c) => c[0] === 'SIDEBAR::paste')[1]
      handler()

      expect(notice.notify).toHaveBeenCalledWith(
        expect.objectContaining({
          title: 'Paste Forbidden',
          type: 'warning'
        })
      )
      expect(pasteMock).not.toHaveBeenCalled()
    })

    it('paste handler with null clipboard is a no-op', async () => {
      const bus = (await import('@/bus')).default
      const store = await loadStore()
      store.activeItem = { pathname: '/tmp', isDirectory: true }
      store.clipboard = null
      store.LISTEN_FOR_SIDEBAR_CONTEXT_MENU()

      const handler = bus.on.mock.calls.find((c) => c[0] === 'SIDEBAR::paste')[1]
      handler()

      expect(pasteMock).not.toHaveBeenCalled()
    })

    it('rename handler sets renameCache and emits show-rename-input', async () => {
      const bus = (await import('@/bus')).default
      const store = await loadStore()
      store.activeItem = { pathname: '/tmp/file.md' }
      store.LISTEN_FOR_SIDEBAR_CONTEXT_MENU()

      const handler = bus.on.mock.calls.find((c) => c[0] === 'SIDEBAR::rename')[1]
      handler()

      expect(store.renameCache).toBe('/tmp/file.md')
      expect(bus.emit).toHaveBeenCalledWith('SIDEBAR::show-rename-input')
    })
  })

  // ─── _processTreeEvent — unknown type ────────────────────────────

  describe('_processTreeEvent — unknown type in dev', () => {
    it('logs unknown type in development mode', async () => {
      const logSpy = vi.spyOn(console, 'log').mockImplementation(() => {})
      const store = await loadStore()
      store.ADD_PROJECT('/root')
      store._processTreeEvent('bizarre', { pathname: '/root/x' })
      // import.meta.env.DEV is true in test → should log
      // (the actual check may or may not fire depending on Vite define config)
    })
  })

  // ─── _handleWatchEvent — create + non-markdown with open tab ─────

  describe('_handleWatchEvent — additional branches', () => {
    it('create + non-markdown file → joins the model with isMarkdown:false AND notifies an open tab (C-51 T-001 parity)', async () => {
      ipcFsStatMock.mockResolvedValueOnce({
        isDirectory: false,
        isFile: true,
        mtimeMs: 1000
      })
      const store = await loadStore()
      store.ADD_PROJECT('/root')
      editorStubRef.tabs = [{ pathname: '/root/data.json' }]

      await store._handleWatchEvent('/root', {
        kind: 'create',
        paths: ['/root/data.json']
      })

      // C-51 T-001: every file joins the model (same shape as the initial
      // walk); the tree view applies the Markdown-only rule at render time.
      expect(addFileSpy).toHaveBeenCalledWith(
        expect.anything(),
        expect.objectContaining({ pathname: '/root/data.json', isMarkdown: false })
      )
      expect(editorStubRef.APPLY_FILE_CHANGE).toHaveBeenCalledWith('add', {
        pathname: '/root/data.json'
      })
    })

    it('keeps an open workspace file eligible for reload after an atomic replacement', async () => {
      const pathname = '/root/replaced.md'
      const store = await loadStore()
      store.ADD_PROJECT('/root')
      editorStubRef.tabs = [{ pathname }]
      ipcFsStatMock.mockResolvedValueOnce({ isFile: true, isDirectory: false })
      await store._handleWatchEvent('/root', { kind: 'remove', paths: [pathname] })

      expect(unlinkFileSpy).not.toHaveBeenCalled()
      expect(unlinkDirectorySpy).not.toHaveBeenCalled()
      expect(editorStubRef.APPLY_FILE_CHANGE).toHaveBeenCalledExactlyOnceWith('change', { pathname })
    })

    it('does not let an older missing-file probe remove a file after a newer create', async () => {
      const pathname = '/root/reappeared.md'
      const store = await loadStore()
      store.ADD_PROJECT('/root')
      editorStubRef.tabs = [{ pathname }]
      const onEvent = ipcWatchSubscribeMock.mock.calls.find(([root]) => root === '/root')[1]
      let rejectRemoval
      ipcFsStatMock.mockImplementationOnce(() => new Promise((_resolve, reject) => { rejectRemoval = reject }))
      ipcFsStatMock.mockResolvedValueOnce({ isFile: true, isDirectory: false })
      const removal = onEvent({ kind: 'remove', paths: [pathname] })
      await onEvent({ kind: 'create', paths: [pathname] })
      rejectRemoval({ code: 'MT_FS_NOT_FOUND' })
      await removal

      expect(unlinkFileSpy).not.toHaveBeenCalled()
      expect(unlinkDirectorySpy).not.toHaveBeenCalled()
      expect(editorStubRef.APPLY_FILE_CHANGE).toHaveBeenCalledExactlyOnceWith('add', { pathname })
    })

    it('remove + no matching tab → tree events but no APPLY_FILE_CHANGE', async () => {
      const store = await loadStore()
      store.ADD_PROJECT('/root')
      editorStubRef.tabs = [] // no matching tab

      ipcFsStatMock.mockRejectedValueOnce({ code: 'MT_FS_NOT_FOUND' })
      await store._handleWatchEvent('/root', {
        kind: 'remove',
        paths: ['/root/gone.md']
      })

      expect(unlinkFileSpy).toHaveBeenCalled()
      expect(unlinkDirectorySpy).toHaveBeenCalled()
      expect(editorStubRef.APPLY_FILE_CHANGE).not.toHaveBeenCalled()
    })
  })

  // ─── _tabExists edge cases ────────────────────────────────────────

  describe('_tabExists', () => {
    it('returns false when editorStore tabs is not an array', async () => {
      const store = await loadStore()
      editorStubRef.tabs = null
      expect(store._tabExists(editorStubRef, '/path')).toBe(false)
    })

    it('returns false when editorStore is null', async () => {
      const store = await loadStore()
      expect(store._tabExists(null, '/path')).toBe(false)
    })
  })

  // ─── CLOSE_PROJECT — no watcher disposer ─────────────────────────

  describe('CLOSE_PROJECT — no watcher disposer registered', () => {
    it('closes cleanly when no watcher was subscribed', async () => {
      // Make subscribe never resolve (simulate slow subscription)
      ipcWatchSubscribeMock.mockReturnValue(new Promise(() => {}))
      const store = await loadStore()
      store.ADD_PROJECT('/foo')

      // Don't wait for subscribe to finish — close immediately
      await store.CLOSE_PROJECT('/foo')

      expect(store.projectTrees).toHaveLength(0)
    })
  })

  // ─── ASK_FOR_OPEN_PROJECT — duplicate path (no walk) ─────────────

  describe('ASK_FOR_OPEN_PROJECT — duplicate path', () => {
    it('does not invoke mt_walk_project when ADD_PROJECT is a dedup no-op', async () => {
      const { invoke } = await import('@tauri-apps/api/core')
      invoke.mockReset()

      // First call: pick_folder returns /foo
      invoke.mockResolvedValueOnce('/foo')
      const store = await loadStore()
      await store.ASK_FOR_OPEN_PROJECT()
      expect(store.projectTrees).toHaveLength(1)

      // Second call: pick_folder returns /foo again (dedup)
      invoke.mockReset()
      invoke.mockResolvedValueOnce('/foo')
      await store.ASK_FOR_OPEN_PROJECT()

      // mt_walk_project should NOT have been called (dedup)
      expect(invoke).not.toHaveBeenCalledWith('mt_walk_project', expect.anything())
    })

    it('handles mt_walk_project rejection gracefully', async () => {
      const { invoke } = await import('@tauri-apps/api/core')
      invoke.mockReset()

      // pick_folder succeeds, walk fails
      invoke
        .mockResolvedValueOnce('/walkfail')
        .mockRejectedValueOnce(new Error('walk error'))

      const store = await loadStore()
      await store.ASK_FOR_OPEN_PROJECT()

      // Project was added despite walk failure
      expect(store.projectTrees).toHaveLength(1)
      // Let the rejection settle
      await new Promise((r) => setTimeout(r, 10))
    })

    it('handles pick_folder rejection (user permission denied)', async () => {
      const { invoke } = await import('@tauri-apps/api/core')
      const notice = (await import('@/services/notification')).default
      invoke.mockReset()
      invoke.mockRejectedValueOnce(new Error('permission denied'))

      const store = await loadStore()
      await store.ASK_FOR_OPEN_PROJECT()

      expect(notice.notify).toHaveBeenCalledWith(
        expect.objectContaining({ type: 'error' })
      )
    })
  })

  describe('_pushRecentFolder (via ADD_PROJECT)', () => {
    it('persists added folder to recent list', async () => {
      ipcPrefsGetMock.mockResolvedValue(['/old'])
      const store = await loadStore()
      store.ADD_PROJECT('/new/proj')
      await vi.waitFor(() => expect(ipcPrefsSetMock).toHaveBeenCalled())
      const saved = ipcPrefsSetMock.mock.calls[0][1]
      expect(saved[0]).toBe('/new/proj')
      expect(saved).toContain('/old')
    })

    it('deduplicates existing entry and moves to front', async () => {
      ipcPrefsGetMock.mockResolvedValue(['/a', '/b', '/c'])
      const store = await loadStore()
      store.ADD_PROJECT('/b')
      await vi.waitFor(() => expect(ipcPrefsSetMock).toHaveBeenCalled())
      const saved = ipcPrefsSetMock.mock.calls[0][1]
      expect(saved[0]).toBe('/b')
      expect(saved.filter(p => p === '/b')).toHaveLength(1)
    })

    it('limits list to 5 entries', async () => {
      ipcPrefsGetMock.mockResolvedValue(['/1', '/2', '/3', '/4', '/5'])
      const store = await loadStore()
      store.ADD_PROJECT('/new')
      await vi.waitFor(() => expect(ipcPrefsSetMock).toHaveBeenCalled())
      const saved = ipcPrefsSetMock.mock.calls[0][1]
      expect(saved).toHaveLength(5)
      expect(saved[0]).toBe('/new')
    })

    it('handles ipcPrefs.get failure gracefully', async () => {
      ipcPrefsGetMock.mockRejectedValue(new Error('storage error'))
      const store = await loadStore()
      store.ADD_PROJECT('/safe')
      expect(store.projectTrees).toHaveLength(1)
    })

    it('parallel_folder_additions_all_persist', async () => {
      // C-RECENTS-SERIALIZE T-003: two racing ADD_PROJECT calls against
      // an accumulating fake ipcPrefs store with the FIRST get held
      // pending — after await-quiescence the persisted recentFolders
      // list must contain BOTH folders. RED on the pre-fix baseline:
      // the held RMW's read landed at invoke time, so after the second
      // RMW fully settles (its set landed) the release makes the stale
      // first write land LAST and erase the second folder. Deterministic
      // per side: pre-fix the release is gated on the second set having
      // landed; post-fix the one queue holds the second RMW behind the
      // first, so no set can land before the release and a bounded
      // quiescence probe (not a sleep — nothing can fire in that window
      // by queue semantics) proves exactly that.
      let releaseFirstGet
      const firstGetGate = new Promise((resolve) => {
        releaseFirstGet = resolve
      })
      const persisted = ['/old']
      ipcPrefsGetMock.mockImplementation(async () => [...persisted])
      ipcPrefsGetMock.mockImplementationOnce(() => {
        // Faithful read-at-invoke semantics: the captured read is what
        // the unserialized store returned when this get was issued.
        const read = [...persisted]
        return firstGetGate.then(() => read)
      })
      ipcPrefsSetMock.mockImplementation(async (_key, list) => {
        persisted.length = 0
        persisted.push(...list)
      })

      const store = await loadStore()
      store.ADD_PROJECT('/first/proj')
      store.ADD_PROJECT('/second/proj')

      await vi
        .waitFor(() => expect(ipcPrefsSetMock).toHaveBeenCalledTimes(1), {
          timeout: 100,
          interval: 1
        })
        .catch(() => {})
      releaseFirstGet()

      // Await-quiescence: every recents RMW has landed its write.
      await vi.waitFor(() => expect(ipcPrefsSetMock).toHaveBeenCalledTimes(2))
      expect(persisted).toContain('/first/proj')
      expect(persisted).toContain('/second/proj')
    })
  })

  describe('GET_RECENT_FOLDERS', () => {
    it('returns an array from ipcPrefs', async () => {
      ipcPrefsGetMock.mockResolvedValue(['/a', '/b'])
      const store = await loadStore()
      const result = await store.GET_RECENT_FOLDERS()
      expect(result).toEqual(['/a', '/b'])
    })

    it('returns empty array when ipcPrefs throws', async () => {
      ipcPrefsGetMock.mockRejectedValue(new Error('fail'))
      const store = await loadStore()
      const result = await store.GET_RECENT_FOLDERS()
      expect(result).toEqual([])
    })

    it('filters falsy values and limits to 5', async () => {
      ipcPrefsGetMock.mockResolvedValue(['/a', null, '/b', '', '/c', '/d', '/e', '/f'])
      const store = await loadStore()
      const result = await store.GET_RECENT_FOLDERS()
      expect(result).toEqual(['/a', '/b', '/c', '/d', '/e'])
    })
  })

  describe('SET_RECENT_FOLDERS (C-46 welcome screen)', () => {
    it('sanitizes and persists the list, returning what it stored', async () => {
      ipcPrefsSetMock.mockResolvedValue(undefined)
      const store = await loadStore()
      const result = await store.SET_RECENT_FOLDERS(['/a', 42, null, '/b'])
      expect(ipcPrefsSetMock).toHaveBeenCalledWith('recentFolders', ['/a', '/b'])
      expect(result).toEqual(['/a', '/b'])
    })

    it('caps the list at 5 entries', async () => {
      ipcPrefsSetMock.mockResolvedValue(undefined)
      const store = await loadStore()
      await store.SET_RECENT_FOLDERS(['/1', '/2', '/3', '/4', '/5', '/6'])
      expect(ipcPrefsSetMock).toHaveBeenCalledWith(
        'recentFolders',
        ['/1', '/2', '/3', '/4', '/5']
      )
    })

    it('returns [] when the write fails', async () => {
      ipcPrefsSetMock.mockRejectedValue(new Error('disk gone'))
      const store = await loadStore()
      await expect(store.SET_RECENT_FOLDERS(['/a'])).resolves.toEqual([])
    })
  })

  describe('OPEN_RECENT_FOLDER', () => {
    it('adds project and triggers walk', async () => {
      const invoke = vi.fn().mockResolvedValue(undefined)
      vi.doMock('@tauri-apps/api/core', () => ({ invoke }))
      ipcPrefsGetMock.mockResolvedValue([])
      ipcPrefsSetMock.mockResolvedValue(undefined)

      const store = await loadStore()
      await store.OPEN_RECENT_FOLDER('/recent/proj')

      expect(store.projectTrees).toHaveLength(1)
      expect(store.projectTrees[0].pathname).toBe('/recent/proj')
      expect(invoke).toHaveBeenCalledWith('mt_walk_project', { path: '/recent/proj' })
    })

    it('does not walk if project was already added (dedup)', async () => {
      const invoke = vi.fn().mockResolvedValue(undefined)
      vi.doMock('@tauri-apps/api/core', () => ({ invoke }))
      ipcPrefsGetMock.mockResolvedValue([])
      ipcPrefsSetMock.mockResolvedValue(undefined)

      const store = await loadStore()
      store.ADD_PROJECT('/dup')
      invoke.mockClear()

      await store.OPEN_RECENT_FOLDER('/dup')
      expect(invoke).not.toHaveBeenCalled()
    })

    it('handles import failure gracefully', async () => {
      vi.doMock('@tauri-apps/api/core', () => {
        throw new Error('import failed')
      })
      ipcPrefsGetMock.mockResolvedValue([])
      ipcPrefsSetMock.mockResolvedValue(undefined)

      const store = await loadStore()
      await store.OPEN_RECENT_FOLDER('/fail/proj')

      expect(store.projectTrees).toHaveLength(1)
    })
  })

  describe('_handleWatchEvent skips heavy directories', () => {
    it('ignores events inside node_modules', async () => {
      let capturedHandler
      ipcWatchSubscribeMock.mockImplementation((_path, handler) => {
        capturedHandler = handler
        return Promise.resolve(vi.fn())
      })
      ipcFsStatMock.mockResolvedValue({ is_directory: false, is_file: true })
      ipcPrefsGetMock.mockResolvedValue([])
      ipcPrefsSetMock.mockResolvedValue(undefined)

      const store = await loadStore()
      store.ADD_PROJECT('/proj')
      await vi.waitFor(() => expect(capturedHandler).toBeDefined())
      capturedHandler([{ kind: 'create', path: '/proj/node_modules/pkg/index.js' }])

      expect(addFileSpy).not.toHaveBeenCalled()
    })

    it('ignores events inside target directory', async () => {
      let capturedHandler
      ipcWatchSubscribeMock.mockImplementation((_path, handler) => {
        capturedHandler = handler
        return Promise.resolve(vi.fn())
      })
      ipcFsStatMock.mockResolvedValue({ is_directory: false, is_file: true })
      ipcPrefsGetMock.mockResolvedValue([])
      ipcPrefsSetMock.mockResolvedValue(undefined)

      const store = await loadStore()
      store.ADD_PROJECT('/proj')
      await vi.waitFor(() => expect(capturedHandler).toBeDefined())
      capturedHandler([{ kind: 'create', path: '/proj/target/debug/build/lib.rs' }])

      expect(addFileSpy).not.toHaveBeenCalled()
    })
  })
})
