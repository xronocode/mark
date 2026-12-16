/**
 * Phase-4 Wave-2 (agent 1): unit tests for `src/renderer/src/bootstrap-ipc.js`.
 *
 * `setupIpcListeners()` is the boot-time wiring of all Tauri-event →
 * Pinia-action handlers (Path B-clean wave W1). The function:
 *   - is idempotent (warn + return on second call)
 *   - registers 10 listeners (post M-045 textOps)
 *   - dynamically imports preferences/project/editor stores AFTER the
 *     pinia instance is active.
 *
 * Test strategy:
 *   - Mock `@tauri-apps/api/event` `listen` so we capture the handler
 *     for each channel in a map. After `setupIpcListeners()` resolves,
 *     pull the handler by channel and invoke with crafted payloads.
 *   - Mock the three Pinia store modules at `./store/...` (relative to
 *     bootstrap-ipc.js) AND `@/store/...` (alias) as plain-object stubs
 *     with vi.fn actions — Wave-1 pitfall #1 (defineStore factories trip
 *     "no active Pinia" under vi.mock).
 *   - Mock `./i18n` + `./bus` (and alias forms) per Wave-1 pitfall #4.
 *   - Each test resets `setLanguageMock` etc to avoid cross-test bleed
 *     (afterEach `vi.resetAllMocks` takes care of vi.fn — but we also
 *     `vi.resetModules()` so `installed` flag resets between tests
 *     since bootstrap-ipc.js holds it as module-level state).
 *
 * Native Close state transitions are covered by the editor store tests.
 */

// ─── per-file mocks ────────────────────────────────────────────────

import { ref } from 'vue'

const setLanguageMock = vi.fn()
let newWindowLabel = ref('commands.file.newWindow')
const translate = (key: string) => key === 'commands.file.newWindow' ? newWindowLabel.value : key
vi.mock('@/i18n', () => ({ setLanguage: setLanguageMock, t: translate }))
vi.mock('./i18n', () => ({ setLanguage: setLanguageMock, t: translate }))

const busEmitMock = vi.fn()
const busOnMock = vi.fn()
const busOffMock = vi.fn()
vi.mock('@/bus', () => ({
  default: { on: busOnMock, off: busOffMock, emit: busEmitMock }
}))
vi.mock('./bus', () => ({
  default: { on: busOnMock, off: busOffMock, emit: busEmitMock }
}))

// Plain-object store stubs (Wave-1 pitfall #1).
const __prefsStub: Record<string, any> = {
  SET_USER_PREFERENCE: vi.fn(),
  ACCEPT_NATIVE_PREFERENCE_SNAPSHOT: vi.fn(),
  REFRESH_TAB_BAR_VISIBILITY: vi.fn()
}
const __projectStub: Record<string, any> = {
  _processTreeEvent: vi.fn(),
  ENQUEUE_TREE_EVENT: vi.fn(),
  OPEN_RECENT_FOLDER: vi.fn(),
  projectTrees: []
}
const __editorStub: Record<string, any> = {
  APPLY_TAB_SAVED: vi.fn(),
  APPLY_TAB_SAVE_FAILURE: vi.fn(),
  APPLY_SAVE_OUTCOME: vi.fn(),
  APPLY_BOOTSTRAP_EDITOR: vi.fn(),
  APPLY_PREVIEW_MODE: vi.fn(),
  NEW_TAB_WITH_CONTENT: vi.fn(),
  NEW_UNTITLED_TAB: vi.fn(),
  FORCE_CLOSE_TAB: vi.fn(),
  REJECT_UNCONFIRMED_OPEN: vi.fn(),
  CLOSE_TABS: vi.fn(),
  END_BOOT_PHASE: vi.fn(),
  UPDATE_CURRENT_FILE: vi.fn(),
  PREPARE_APP_QUIT: vi.fn(),
  APPLY_WINDOW_CLOSE: vi.fn(),
  CANCEL_APP_QUIT: vi.fn(),
  _notifyFileOpenError: vi.fn()
}

vi.mock('@/store/preferences', () => ({
  usePreferencesStore: vi.fn(() => __prefsStub)
}))
vi.mock('./store/preferences', () => ({
  usePreferencesStore: vi.fn(() => __prefsStub)
}))
vi.mock('@/store/project', () => ({
  useProjectStore: vi.fn(() => __projectStub)
}))
vi.mock('./store/project', () => ({
  useProjectStore: vi.fn(() => __projectStub)
}))
vi.mock('@/store/editor', () => ({
  useEditorStore: vi.fn(() => __editorStub)
}))
vi.mock('./store/editor', () => ({
  useEditorStore: vi.fn(() => __editorStub)
}))

;(globalThis as any).__bootIpcStubs = {
  prefs: __prefsStub,
  project: __projectStub,
  editor: __editorStub
}

// ─── helpers ──────────────────────────────────────────────────────

type Handler = (event: { payload: unknown }) => void
type HandlerMap = Map<string, Handler>

async function freshBootstrap(): Promise<{
  setupIpcListeners: () => Promise<void>
  handlers: HandlerMap
  listen: any
}> {
  vi.resetModules()
  // Reset all vi.fn calls on stubs.
  Object.values(__prefsStub).forEach((v: any) => v?.mockReset?.())
  Object.values(__projectStub).forEach((v: any) => v?.mockReset?.())
  Object.values(__editorStub).forEach((v: any) => v?.mockReset?.())
  setLanguageMock.mockReset()
  newWindowLabel = ref('commands.file.newWindow')
  busEmitMock.mockReset()

  vi.doMock('@/ipc/contract/listener', () => ({
    listenEditorEvent: (channel: string, handler: Handler) => {
      handlers.set(channel, handler)
      return Promise.resolve(() => {})
    }
  }))
  const eventMod = await import('@tauri-apps/api/event')
  const handlers: HandlerMap = new Map()
  ;(eventMod.listen as any).mockImplementation(
    async (channel: string, handler: Handler) => {
      handlers.set(channel, handler)
      return () => {}
    }
  )
  const mod = await import('@/bootstrap-ipc')
  return {
    setupIpcListeners: mod.setupIpcListeners as () => Promise<void>,
    handlers,
    listen: eventMod.listen
  }
}

// ─── test suite ────────────────────────────────────────────────────

describe('bootstrap-ipc / setupIpcListeners', () => {
  beforeEach(() => {
    // pinia not strictly needed (stubs bypass real stores), but harmless
    // and matches the Wave-1 idiom.
  })

  it('registers all 19 listeners and logs the BLOCK_ALL_LISTENERS marker', async () => {
    const { setupIpcListeners, handlers } = await freshBootstrap()
    const log = vi.spyOn(console, 'log').mockImplementation(() => {})
    await setupIpcListeners()
    expect(handlers.size).toBe(19)
    const channels = Array.from(handlers.keys()).sort()
    expect(channels).toEqual(
      [
        'mt::bookmark-persistence-warning',
        'mt::user-preference',
        'mt::current-language',
        'mt::update-object-tree',
        'mt::tab-saved',
        'mt::tab-save-failure',
        'mt::set-pathname',
        'mt::bootstrap-editor',
        'mt::open-new-tab',
        'mt::restore-editor-folders',
        'mt::ask-for-close',
        'mt::prepare-app-quit',
        'mt::cancel-app-quit',
        'mt::open-file-failed',
        'mt::activate-owned-document',
        'mt::force-close-tabs-by-id',
        'mt::text::op',
        'mt::ext::context_request',
        'mt::cli-request'
      ].sort()
    )
    expect(log).toHaveBeenCalledWith('[boot][ipc][BLOCK_ALL_LISTENERS_REGISTERED]')
    log.mockRestore()
  })

  it('can handle a native Close as soon as the editor tells native it is ready', async () => {
    const { invoke } = await import('@tauri-apps/api/core')
    const { setupIpcListeners, handlers, listen } = await freshBootstrap()
    const payload = { request: 'close-during-boot' }
    invoke.mockImplementation(async (command: string) => {
      if (command === 'mt_drain_pending_opens') {
        handlers.get('mt::ask-for-close')?.({ payload })
      }
      return []
    })

    try {
      await setupIpcListeners()
      expect(listen).not.toHaveBeenCalledWith('mt::ask-for-close', expect.any(Function))
      expect(__editorStub.APPLY_WINDOW_CLOSE).toHaveBeenCalledExactlyOnceWith(payload)
    } finally {
      invoke.mockReset()
    }
  })

  it('recovers queued bookmark failures after pending opens and consumes live wakeups', async () => {
    const { invoke } = await import('@tauri-apps/api/core')
    invoke.mockImplementation(async (command: string) => command === 'mt_take_bookmark_persistence_warning' ? true : [])
    const { setupIpcListeners, handlers } = await freshBootstrap()
    const notification = (await import('@/services/notification')).default
    const notify = vi.spyOn(notification, 'notify').mockImplementation(() => {})
    await setupIpcListeners()
    expect(notify).toHaveBeenCalledTimes(1)
    expect(notify).toHaveBeenCalledWith(expect.objectContaining({ dedupKey: 'bookmark-persistence-failure', sticky: true }))
    const commands = invoke.mock.calls.map((call: unknown[]) => call[0])
    expect(commands.indexOf('mt_drain_pending_opens')).toBeLessThan(commands.indexOf('mt_take_bookmark_persistence_warning'))
    await handlers.get('mt::bookmark-persistence-warning')!({ payload: null })
    expect(notify).toHaveBeenCalledTimes(2)
    notify.mockRestore()
    invoke.mockReset()
  })

  it('reports a failed recovery preference read without showing a recovery notice', async () => {
    const { getCurrentWindow } = await import('@tauri-apps/api/window')
    const original = getCurrentWindow()
    const { invoke } = await import('@tauri-apps/api/core')
    const notification = (await import('@/services/notification')).default
    const notify = vi.spyOn(notification, 'notify').mockImplementation(() => {})
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
    getCurrentWindow.mockReturnValue({ ...original, label: 'main' })
    invoke.mockImplementation(async (command: string, args?: { key?: string }) => {
      if (command === 'mt_prefs_get' && args?.key === 'editorSessionRecoveryPending') {
        throw new Error('could not read recovery preference')
      }
      return []
    })
    try {
      const { setupIpcListeners } = await freshBootstrap()
      await setupIpcListeners()
      await vi.waitFor(() => expect(warning).toHaveBeenCalledWith('[boot][session][BLOCK_RECOVERY_NOTICE_FAILED]'))
      expect(notify).not.toHaveBeenCalled()
    } finally {
      warning.mockRestore()
      notify.mockRestore()
      getCurrentWindow.mockReturnValue(original)
      invoke.mockReset()
    }
  })

  it('shows the unreadable-session notice to the primary editor without asking Settings or secondary editors', async () => {
    const { getCurrentWindow } = await import('@tauri-apps/api/window')
    const original = getCurrentWindow()
    const { invoke } = await import('@tauri-apps/api/core')
    invoke.mockImplementation(async (command: string, args?: { key?: string }) =>
      command === 'mt_prefs_get' && args?.key === 'editorSessionRecoveryPending' ? true : [])
    try {
      for (const label of ['main', 'settings', 'editor-secondary']) {
        getCurrentWindow.mockReturnValue({ ...original, label })
        invoke.mockClear()
        const { setupIpcListeners } = await freshBootstrap()
        const notification = (await import('@/services/notification')).default
        const notify = vi.spyOn(notification, 'notify').mockImplementation(() => {})
        try {
          await setupIpcListeners()
          await Promise.resolve()
          if (label === 'main') {
            expect(notify).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
              dedupKey: 'editor-session-recovery',
              sticky: true,
              title: 'workspace.sessionRecoveryTitle',
              message: 'workspace.sessionRecoveryMessage'
            }))
          } else {
            expect(notify).not.toHaveBeenCalled()
            expect(invoke).not.toHaveBeenCalledWith('mt_prefs_get', { key: 'editorSessionRecoveryPending' })
          }
        } finally {
          notify.mockRestore()
        }
      }
    } finally {
      getCurrentWindow.mockReturnValue(original)
      invoke.mockReset()
    }
  })

  it('a ready secondary editor consumes a pending bookmark warning', async () => {
    const { getCurrentWindow } = await import('@tauri-apps/api/window')
    const { invoke } = await import('@tauri-apps/api/core')
    const previous = getCurrentWindow()
    getCurrentWindow.mockReturnValue({ ...previous, label: 'editor-secondary' })
    invoke.mockImplementation(async (command: string) => command === 'mt_take_bookmark_persistence_warning' ? true : [])
    try {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      const notification = (await import('@/services/notification')).default
      const notify = vi.spyOn(notification, 'notify').mockImplementation(() => {})
      try {
        await setupIpcListeners()
        expect(handlers.has('mt::bookmark-persistence-warning')).toBe(true)
        expect(invoke).toHaveBeenCalledWith('mt_take_bookmark_persistence_warning')
        expect(notify).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
          dedupKey: 'bookmark-persistence-failure', sticky: true
        }))
      } finally {
        notify.mockRestore()
      }
    } finally {
      invoke.mockReset()
      getCurrentWindow.mockReturnValue(previous)
    }
  })

  it('Settings boot cannot register or consume the editor permission warning', async () => {
    const { getCurrentWindow } = await import('@tauri-apps/api/window')
    const { invoke } = await import('@tauri-apps/api/core')
    const mainWindow = getCurrentWindow()
    getCurrentWindow.mockReturnValue({ ...mainWindow, label: 'settings' })
    try {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      expect(handlers.has('mt::bookmark-persistence-warning')).toBe(false)
      expect(handlers.has('mt::ask-for-close')).toBe(false)
      expect(handlers.has('mt::prepare-app-quit')).toBe(false)
      expect(handlers.has('mt::cancel-app-quit')).toBe(false)
      expect(handlers.has('mt::restore-editor-folders')).toBe(false)
      expect(handlers.has('mt::open-new-tab')).toBe(false)
      expect(invoke.mock.calls.some((call: unknown[]) => call[0] === 'mt_take_bookmark_persistence_warning')).toBe(false)
      handlers.get('mt::current-language')!({ payload: 'de' })
      await vi.waitFor(() => expect(setLanguageMock).toHaveBeenCalledExactlyOnceWith('de'))
      expect(invoke).not.toHaveBeenCalledWith('mt_menu_set_new_window_label', expect.anything())
    } finally {
      getCurrentWindow.mockReturnValue(mainWindow)
    }
  })

  it('reports strict native decode refusal without creating a tab', async () => {
    const {setupIpcListeners, handlers} = await freshBootstrap()
    await setupIpcListeners()
    handlers.get('mt::open-file-failed')!({payload:{code:'MT_ENC_LOSSY'}})
    expect(__editorStub._notifyFileOpenError).toHaveBeenCalledWith('MT_ENC_LOSSY')
    expect(__editorStub.NEW_TAB_WITH_CONTENT).not.toHaveBeenCalled()
  })

  it('cleans the expired ticket through the private event without waiting for a commit reply', async () => {
    const { setupIpcListeners, handlers } = await freshBootstrap()
    await setupIpcListeners()
    const failed = handlers.get('mt::open-file-failed')!
    failed({ payload: { code: 'MT_OPEN_ADOPTION_TIMEOUT', openTicket: 'direct' } })
    failed({ payload: { code: 'MT_OPEN_ADOPTION_TIMEOUT', openTicket: 'batch', notify: false } })
    expect(__editorStub.REJECT_UNCONFIRMED_OPEN.mock.calls).toEqual([['direct'], ['batch']])
    expect(__editorStub._notifyFileOpenError).toHaveBeenCalledExactlyOnceWith('MT_OPEN_ADOPTION_TIMEOUT')
  })

  it('activates only the document that owns the native open ticket', async () => {
    const { setupIpcListeners, handlers } = await freshBootstrap()
    const tab = { id: 'local', pathname: '/owned.md', nativeOpenTicket: 'owned-ticket' }
    __editorStub.tabs = [tab]
    try {
      await setupIpcListeners()
      const activate = handlers.get('mt::activate-owned-document')!
      activate({ payload: null })
      activate({ payload: { openTicket: 'owned-ticket' } })
      activate({ payload: { pathname: tab.pathname, openTicket: 'stale-ticket' } })
      expect(__editorStub.UPDATE_CURRENT_FILE).not.toHaveBeenCalled()

      activate({ payload: { pathname: tab.pathname, openTicket: 'owned-ticket' } })
      expect(__editorStub.UPDATE_CURRENT_FILE).toHaveBeenCalledExactlyOnceWith(tab)
    } finally {
      delete __editorStub.tabs
    }
  })

  it('resolves a legacy document activation by its surviving path', async () => {
    const { setupIpcListeners, handlers } = await freshBootstrap()
    const tab = { id: 'local', pathname: '/owned.md' }
    __editorStub.tabs = [tab]
    try {
      await setupIpcListeners()
      handlers.get('mt::activate-owned-document')!({ payload: { pathname: tab.pathname } })
      expect(__editorStub.UPDATE_CURRENT_FILE).toHaveBeenCalledExactlyOnceWith(tab)
    } finally {
      delete __editorStub.tabs
    }
  })

  it('binds Quit preparation and rollback to the secondary editor', async () => {
    const { getCurrentWindow } = await import('@tauri-apps/api/window')
    const mainWindow = getCurrentWindow()
    getCurrentWindow.mockReturnValue({ ...mainWindow, label: 'editor-secondary' })
    try {
      const { setupIpcListeners, handlers, listen } = await freshBootstrap()
      await setupIpcListeners()
      const prepare = handlers.get('mt::prepare-app-quit')!
      const cancel = handlers.get('mt::cancel-app-quit')!
      expect(listen).not.toHaveBeenCalledWith('mt::prepare-app-quit', expect.any(Function))
      expect(listen).not.toHaveBeenCalledWith('mt::cancel-app-quit', expect.any(Function))
      prepare({ payload: { request: 'quit-ticket' } })
      cancel({ payload: { request: 'quit-ticket' } })
      expect(__editorStub.PREPARE_APP_QUIT).toHaveBeenCalledExactlyOnceWith('quit-ticket')
      expect(__editorStub.CANCEL_APP_QUIT).toHaveBeenCalledExactlyOnceWith('quit-ticket')
    } finally {
      getCurrentWindow.mockReturnValue(mainWindow)
    }
  })

  it('acknowledges only successfully attached workspace roots and ignores malformed restore requests', async () => {
    const { invoke } = await import('@tauri-apps/api/core')
    const { setupIpcListeners, handlers } = await freshBootstrap()
    const restored = '/workspace/restored'
    const denied = '/workspace/denied'
    const missing = '/workspace/missing'
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
    __projectStub.projectTrees = []
    __projectStub.OPEN_RECENT_FOLDER.mockImplementation(async path => {
      if (path === denied) throw new Error('native permission denied')
      if (path === restored) __projectStub.projectTrees.push({ pathname: path })
    })
    try {
      await setupIpcListeners()
      const restore = handlers.get('mt::restore-editor-folders')!
      await restore({ payload: null })
      await restore({ payload: { folders: [restored] } })
      await restore({ payload: { token: 'bad', folders: restored } })
      expect(__projectStub.OPEN_RECENT_FOLDER).not.toHaveBeenCalled()
      await restore({ payload: { token: 'restore-ticket', folders: [7, denied, restored, missing] } })
      expect(__projectStub.OPEN_RECENT_FOLDER.mock.calls).toEqual([[denied], [restored], [missing]])
      expect(invoke.mock.calls.filter(([command]) => command === 'mt_confirm_editor_restore_folders'))
        .toEqual([['mt_confirm_editor_restore_folders', { token: 'restore-ticket', count: 1 }]])
      expect(warning).toHaveBeenCalledWith('[boot][session][BLOCK_RESTORE_FOLDER_FAILED]', expect.any(Error))
    } finally {
      warning.mockRestore()
      __projectStub.projectTrees = []
    }
  })

  it('is idempotent — second call warns and does NOT re-register', async () => {
    const { setupIpcListeners, listen } = await freshBootstrap()
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    await setupIpcListeners()
    const firstCallCount = (listen as any).mock.calls.length
    await setupIpcListeners()
    expect(warn).toHaveBeenCalledWith(
      '[boot][ipc] setupIpcListeners called twice — ignoring'
    )
    expect((listen as any).mock.calls.length).toBe(firstCallCount)
    warn.mockRestore()
  })

  describe('mt::user-preference', () => {
    it('reconciles the committed tab strip preference after a cross-window notification', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const change = handlers.get('mt::user-preference')!
      change({ payload: { tabBarVisibility: false } })
      change({ payload: { theme: 'dark' } })

      expect(__prefsStub.SET_USER_PREFERENCE.mock.calls).toEqual([
        [{ tabBarVisibility: false }], [{ theme: 'dark' }]
      ])
      expect(__prefsStub.REFRESH_TAB_BAR_VISIBILITY).toHaveBeenCalledOnce()
    })

    it('does not apply a rejected native snapshot or trigger a tab refresh for it', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const latest = { preferencesRevision: 2, preferences: { theme: 'dark', tabBarVisibility: false } }
      const older = { preferencesRevision: 1, preferences: { theme: 'light', tabBarVisibility: true } }
      __prefsStub.ACCEPT_NATIVE_PREFERENCE_SNAPSHOT.mockReturnValueOnce(latest.preferences).mockReturnValueOnce(null)
      const change = handlers.get('mt::user-preference')!
      change({ payload: latest })
      change({ payload: older })

      expect(__prefsStub.SET_USER_PREFERENCE).toHaveBeenCalledExactlyOnceWith(latest.preferences)
      expect(__prefsStub.REFRESH_TAB_BAR_VISIBILITY).toHaveBeenCalledOnce()
    })

    it('forwards object payload to prefs.SET_USER_PREFERENCE', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      handlers.get('mt::user-preference')!({ payload: { theme: 'dark' } })
      expect(__prefsStub.SET_USER_PREFERENCE).toHaveBeenCalledWith({ theme: 'dark' })
    })

    it('ignores malformed (string / null / missing) payload', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const h = handlers.get('mt::user-preference')!
      h({ payload: 'oops' })
      h({ payload: null })
      h({} as any)
      expect(__prefsStub.SET_USER_PREFERENCE).not.toHaveBeenCalled()
    })
  })

  it('updates the native New Window label after a late startup locale load', async () => {
    const { setupIpcListeners } = await freshBootstrap()
    const { invoke } = await import('@tauri-apps/api/core')
    await setupIpcListeners()
    expect(invoke).toHaveBeenCalledWith('mt_menu_set_new_window_label', {
      label: 'commands.file.newWindow'
    })

    newWindowLabel.value = 'Nouvelle fenêtre'

    await vi.waitFor(() => {
      expect(invoke).toHaveBeenLastCalledWith('mt_menu_set_new_window_label', {
        label: 'Nouvelle fenêtre'
      })
    })
    expect(setLanguageMock).not.toHaveBeenCalled()
  })

  describe('mt::current-language', () => {
    it('keeps editor language changes working when the native label update fails', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      const { invoke } = await import('@tauri-apps/api/core')
      const failure = new Error('native menu was replaced')
      const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
      try {
        await setupIpcListeners()
        invoke.mockRejectedValueOnce(failure)
        setLanguageMock.mockImplementationOnce(async () => {
          newWindowLabel.value = 'Neues Fenster'
        })
        handlers.get('mt::current-language')!({ payload: 'de' })
        await vi.waitFor(() => {
          expect(warn).toHaveBeenCalledWith('[boot][menu][BLOCK_NEW_WINDOW_LABEL_FAILED]', failure)
        })
        expect(invoke).toHaveBeenLastCalledWith('mt_menu_set_new_window_label', {
          label: 'Neues Fenster'
        })
        expect(busEmitMock).toHaveBeenCalledExactlyOnceWith('language-changed', 'de')
      } finally {
        warn.mockRestore()
        invoke.mockReset()
      }
    })

    it('calls setLanguage + bus.emit on string payload', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      handlers.get('mt::current-language')!({ payload: 'de' })
      expect(setLanguageMock).toHaveBeenCalledWith('de')
      expect(busEmitMock).toHaveBeenCalledWith('language-changed', 'de')
    })

    it('ignores empty / non-string payload', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const h = handlers.get('mt::current-language')!
      h({ payload: '' })
      h({ payload: 42 as unknown as string })
      h({ payload: undefined })
      expect(setLanguageMock).not.toHaveBeenCalled()
      expect(busEmitMock).not.toHaveBeenCalled()
    })
  })

  describe('mt::update-object-tree', () => {
    it('forwards typed payload to projectStore.ENQUEUE_TREE_EVENT (coalescer, fix wave)', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      handlers.get('mt::update-object-tree')!({
        payload: { type: 'add', change: { foo: 1 } }
      })
      // C-MULTI-SOURCE-WORKSPACE fix wave: events buffer in the store's
      // coalescer (FLUSH_TREE_EVENTS folds batches) — the bridge no longer
      // folds each event synchronously (a whole cloud drive froze the UI).
      expect(__projectStub.ENQUEUE_TREE_EVENT).toHaveBeenCalledWith({
        type: 'add',
        change: { foo: 1 }
      })
    })

    it('ignores payload without type', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const h = handlers.get('mt::update-object-tree')!
      h({ payload: {} })
      h({ payload: 'string' })
      h({ payload: null })
      expect(__projectStub._processTreeEvent).not.toHaveBeenCalled()
    })
  })

  describe('mt::tab-saved', () => {
    it('ignores bare saved ids', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      handlers.get('mt::tab-saved')!({ payload: 'tab-42' })
      expect(__editorStub.APPLY_TAB_SAVED).not.toHaveBeenCalled()
    })

    it('handles object shape {id, msg}', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      handlers.get('mt::tab-save-failure')!({
        payload: { id: 'tab-9', msg: 'permission denied' }
      })
      expect(__editorStub.APPLY_TAB_SAVE_FAILURE).toHaveBeenCalledWith(
        'tab-9',
        'permission denied'
      )
    })

    it('handles object shape {id, message}', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      handlers.get('mt::tab-save-failure')!({
        payload: { id: 'tab-1', message: 'i/o error' }
      })
      expect(__editorStub.APPLY_TAB_SAVE_FAILURE).toHaveBeenCalledWith(
        'tab-1',
        'i/o error'
      )
    })

    it('ignores malformed (no id) payload', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const h = handlers.get('mt::tab-save-failure')!
      h({ payload: [] })
      h({ payload: ['', 'msg'] })
      h({ payload: { msg: 'nope' } })
      h({ payload: null })
      expect(__editorStub.APPLY_TAB_SAVE_FAILURE).not.toHaveBeenCalled()
    })
  })

  describe('mt::set-pathname', () => {
    it('ignores unowned path broadcasts', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      handlers.get('mt::set-pathname')!({
        payload: { id: 'tab-3', pathname: '/x/y.md', filename: 'y.md' }
      })
      expect(__editorStub.APPLY_SAVE_OUTCOME).not.toHaveBeenCalled()
    })

    it('ignores payload with no id', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const h = handlers.get('mt::set-pathname')!
      h({ payload: {} })
      h({ payload: 'string' })
      h({ payload: null })
      expect(__editorStub.APPLY_SAVE_OUTCOME).not.toHaveBeenCalled()
    })
  })

  describe('mt::bootstrap-editor', () => {
    it('forwards payload to editorStore.APPLY_BOOTSTRAP_EDITOR', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const payload = { tabs: [], options: {} }
      handlers.get('mt::bootstrap-editor')!({ payload })
      expect(__editorStub.APPLY_BOOTSTRAP_EDITOR).toHaveBeenCalledWith(payload)
    })

    it('ignores nullish payload', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      handlers.get('mt::bootstrap-editor')!({ payload: null })
      expect(__editorStub.APPLY_BOOTSTRAP_EDITOR).not.toHaveBeenCalled()
    })
  })

  it('selects the current native ticket even if the displayed path is an alias', async () => {
    const { setupIpcListeners, handlers } = await freshBootstrap()
    const aliased = { pathname: '/alias/file.md', nativeOpenTicket: 'owned-ticket' }
    const samePath = { pathname: '/workspace/file.md', nativeOpenTicket: 'stale-ticket' }
    __editorStub.tabs = [samePath, aliased]
    __editorStub.UPDATE_CURRENT_FILE = vi.fn()
    try {
      await setupIpcListeners()
      handlers.get('mt::activate-owned-document')!({
        payload: { pathname: '/workspace/file.md', openTicket: 'owned-ticket' }
      })
      expect(__editorStub.UPDATE_CURRENT_FILE).toHaveBeenCalledExactlyOnceWith(aliased)
    } finally {
      delete __editorStub.tabs
      delete __editorStub.UPDATE_CURRENT_FILE
    }
  })

  describe('mt::open-new-tab', () => {
    it('consumes the click timing marker on the first arrival only', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const open = handlers.get('mt::open-new-tab')!
      const testWindow = window as Window & { __openFileClickAt?: number; __openFileArrivalAt?: number }
      const log = vi.spyOn(console, 'log').mockImplementation(() => {})
      testWindow.__openFileClickAt = performance.now()
      try {
        await open({ payload: { pathname: '/clicked.md', markdown: '# clicked' } })
        const recordedArrival = testWindow.__openFileArrivalAt
        await open({ payload: { pathname: '/other.md', markdown: '# other' } })

        expect(testWindow.__openFileClickAt).toBeUndefined()
        expect(recordedArrival).toEqual(expect.any(Number))
        expect(testWindow.__openFileArrivalAt).toBe(recordedArrival)
        expect(log.mock.calls.filter(([message]) => String(message).includes('BLOCK_OPEN_FILE_ARRIVAL'))).toEqual([
          [expect.stringMatching(/BLOCK_OPEN_FILE_ARRIVAL since_click_ms=\d+ path=clicked\.md/)]
        ])
      } finally {
        delete testWindow.__openFileClickAt
        delete testWindow.__openFileArrivalAt
        log.mockRestore()
      }
    })

    it('applies explicit watch and diff to the adopted tab rather than the active tab', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      const { invoke } = await import('@tauri-apps/api/core')
      await setupIpcListeners()
      const previous = { id: 'previous', pathname: '/previous.md' }
      const adopted = { id: 'adopted', pathname: '/owned.md' }
      __editorStub.tabs = [previous, adopted]
      __editorStub.currentFile = previous
      __editorStub.NEW_TAB_WITH_CONTENT.mockResolvedValueOnce(adopted)
      try {
        await handlers.get('mt::open-new-tab')!({
          payload: { pathname: adopted.pathname, markdown: '# opened', selected: false, watchMode: true, diffMode: true }
        })
        expect(adopted).toMatchObject({ watchMode: true, diffMode: true })
        expect(previous).not.toHaveProperty('watchMode')
        expect(previous).not.toHaveProperty('diffMode')
        expect(invoke).not.toHaveBeenCalledWith('mt_fs_stat', expect.anything())
      } finally {
        delete __editorStub.tabs
        delete __editorStub.currentFile
      }
    })

    it('does not give a surviving tab the watch or diff mode of a closed arrival', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const surviving = { id: 'surviving', pathname: '/same.md' }
      const closed = { id: 'closed', pathname: '/same.md' }
      __editorStub.tabs = [surviving]
      __editorStub.currentFile = surviving
      __editorStub.NEW_TAB_WITH_CONTENT.mockResolvedValueOnce(closed)
      try {
        await handlers.get('mt::open-new-tab')!({
          payload: { pathname: closed.pathname, markdown: '# closed', watchMode: true, diffMode: true }
        })
        expect(surviving).not.toHaveProperty('watchMode')
        expect(surviving).not.toHaveProperty('diffMode')
        expect(__editorStub.currentFile).toBe(surviving)
      } finally {
        delete __editorStub.tabs
        delete __editorStub.currentFile
      }
    })

    it.each([
      { title: 'the tab still owns its path', rename: false, expectedDiff: true },
      { title: 'the tab changed paths during the stat', rename: true, expectedDiff: false }
    ])('resolves the original .before sidecar when $title', async ({ rename, expectedDiff }) => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      const { invoke } = await import('@tauri-apps/api/core')
      await setupIpcListeners()
      const pathname = '/owned.md'
      const tab = { id: 'adopted', pathname, diffMode: false }
      let completeStat!: (value: { isFile: boolean }) => void
      const stat = new Promise<{ isFile: boolean }>(resolve => { completeStat = resolve })
      __editorStub.tabs = [tab]
      __editorStub.NEW_TAB_WITH_CONTENT.mockResolvedValueOnce(tab)
      invoke.mockImplementation(async command => command === 'mt_fs_stat' ? stat : undefined)
      try {
        await handlers.get('mt::open-new-tab')!({ payload: { pathname, markdown: '# opened' } })
        expect(invoke).toHaveBeenCalledWith('mt_fs_stat', { path: pathname + '.before' })
        if (rename) tab.pathname = '/renamed.md'
        completeStat({ isFile: true })
        await new Promise(resolve => setTimeout(resolve, 0))
        expect(tab.diffMode).toBe(expectedDiff)
      } finally {
        completeStat({ isFile: false })
        delete __editorStub.tabs
        invoke.mockReset()
      }
    })

    it('keeps a newly opened document usable if the sidecar check rejects', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      const { invoke } = await import('@tauri-apps/api/core')
      const debug = vi.spyOn(console, 'debug').mockImplementation(() => {})
      await setupIpcListeners()
      const tab = { id: 'adopted', pathname: '/owned.md', diffMode: false }
      const error = new Error('sidecar directory is unavailable')
      __editorStub.tabs = [tab]
      __editorStub.NEW_TAB_WITH_CONTENT.mockResolvedValueOnce(tab)
      invoke.mockImplementation(async command => {
        if (command === 'mt_fs_stat') throw error
        return undefined
      })
      try {
        await handlers.get('mt::open-new-tab')!({
          payload: { pathname: tab.pathname, markdown: '# opened' }
        })
        await vi.waitFor(() => expect(debug).toHaveBeenCalledWith(
          '[editor][diff][BLOCK_BEFORE_STAT_FAILED path=owned.md]', expect.anything()
        ))
        expect(__editorStub.tabs).toEqual([tab])
        expect(tab.diffMode).toBe(false)
        expect(__editorStub.FORCE_CLOSE_TAB).not.toHaveBeenCalled()
      } finally {
        debug.mockRestore()
        delete __editorStub.tabs
        invoke.mockReset()
      }
    })

    it('with markdown content → NEW_TAB_WITH_CONTENT (full payload)', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const payload = { markdown: '# hi', pathname: '/p.md', selected: true, options: { foo: 1 } }
      handlers.get('mt::open-new-tab')!({ payload })
      expect(__editorStub.NEW_TAB_WITH_CONTENT).toHaveBeenCalledTimes(1)
      const arg = __editorStub.NEW_TAB_WITH_CONTENT.mock.calls[0][0]
      expect(arg.markdownDocument).toBe(payload)
      expect(arg.options).toEqual({ foo: 1 })
      expect(arg.selected).toBe(true)
    })

    it('with markdownDocument shape → NEW_TAB_WITH_CONTENT', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const md = { markdown: '# nested' }
      // No top-level markdown/pathname → falls through to p.markdownDocument.
      handlers.get('mt::open-new-tab')!({
        payload: { markdownDocument: md, options: {}, selected: false }
      })
      expect(__editorStub.NEW_TAB_WITH_CONTENT).toHaveBeenCalledWith({
        markdownDocument: md,
        options: {},
        selected: false
      })
    })

    it('admits the native ticket before creating a tab and commits after adoption', async () => {
      const { setupIpcListeners, handlers, listen } = await freshBootstrap()
      await setupIpcListeners()
      const { invoke } = await import('@tauri-apps/api/core')
      const open = handlers.get('mt::open-new-tab')!
      const payload = { pathname: '/owned.md', markdown: '# owned', openTicket: 'native-ticket' }
      const tab = { id: 'local-tab' }
      const actions: string[] = []
      __editorStub.NEW_TAB_WITH_CONTENT.mockImplementation(async () => {
        actions.push('adopt')
        return tab
      })
      invoke.mockImplementation(async (command, args) => {
        if (command !== 'mt_document_transition') return undefined
        actions.push(String(args?.action))
        return true
      })
      expect(listen).not.toHaveBeenCalledWith('mt::open-new-tab', expect.any(Function))
      try {
        await open({ payload })
        expect(actions).toEqual(['begin', 'adopt', 'commit'])
        expect(invoke).toHaveBeenCalledWith('mt_document_transition', {
          ticket: 'native-ticket', action: 'commit'
        })
      } finally {
        invoke.mockReset()
      }
    })

    it('ignores a refused begin and passes a refused commit with its exact ticket', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const { invoke } = await import('@tauri-apps/api/core')
      const open = handlers.get('mt::open-new-tab')!
      const tab = { id: 'local-tab' }
      __editorStub.NEW_TAB_WITH_CONTENT.mockResolvedValue(tab)
      __editorStub.tabs = [tab]
      invoke.mockImplementation(async (_command, args) =>
        args?.ticket === 'valid-ticket' && args?.action === 'begin'
      )
      try {
        await open({ payload: { pathname: '/other.md', openTicket: 'foreign-ticket' } })
        expect(__editorStub.NEW_TAB_WITH_CONTENT).not.toHaveBeenCalled()
        await open({ payload: { pathname: '/local.md', openTicket: 'valid-ticket' } })
        expect(__editorStub.REJECT_UNCONFIRMED_OPEN).toHaveBeenCalledExactlyOnceWith('valid-ticket')
      } finally {
        delete __editorStub.tabs
        invoke.mockReset()
      }
    })

    it('propagates a legacy open failure without declining a nonexistent ticket', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      const { invoke } = await import('@tauri-apps/api/core')
      await setupIpcListeners()
      const failure = new Error('editor declined the legacy document')
      __editorStub.NEW_TAB_WITH_CONTENT.mockRejectedValueOnce(failure)

      await expect(handlers.get('mt::open-new-tab')!({
        payload: { pathname: '/legacy.md', markdown: '# legacy' }
      })).rejects.toThrow(failure)

      expect(invoke.mock.calls.some(([command]) => command === 'mt_document_transition')).toBe(false)
      expect(__editorStub.FORCE_CLOSE_TAB).not.toHaveBeenCalled()
    })

    it('ignores an open ticket without a document payload', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const { invoke } = await import('@tauri-apps/api/core')
      await handlers.get('mt::open-new-tab')!({ payload: { openTicket: 'malformed-ticket' } })
      expect(__editorStub.NEW_TAB_WITH_CONTENT).not.toHaveBeenCalled()
      expect(__editorStub.NEW_UNTITLED_TAB).not.toHaveBeenCalled()
      expect(invoke.mock.calls.some(([command]) => command === 'mt_document_transition')).toBe(false)
    })

    it.each(['no local tab', 'local rejection'])('declines an admitted open on %s', async reason => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const { invoke } = await import('@tauri-apps/api/core')
      const open = handlers.get('mt::open-new-tab')!
      const payload = { pathname: '/owned.md', markdown: '# owned', openTicket: 'open-ticket' }
      const failure = new Error('renderer refused the document')
      if (reason === 'local rejection') __editorStub.NEW_TAB_WITH_CONTENT.mockRejectedValueOnce(failure)
      else __editorStub.NEW_TAB_WITH_CONTENT.mockResolvedValueOnce(undefined)
      invoke.mockImplementation(async command => command === 'mt_document_transition')
      try {
        if (reason === 'local rejection') await expect(open({ payload })).rejects.toThrow(failure)
        else await open({ payload })
        const transitions = invoke.mock.calls.filter(([command]) => command === 'mt_document_transition')
        expect(transitions).toEqual([
          ['mt_document_transition', { ticket: 'open-ticket', action: 'begin' }],
          ['mt_document_transition', { ticket: 'open-ticket', action: 'decline' }]
        ])
        expect(__editorStub.FORCE_CLOSE_TAB).not.toHaveBeenCalled()
      } finally {
        invoke.mockReset()
      }
    })

    it.each([undefined, ''])('opens an untitled tab for a missing or empty pathname (%s)', async pathname => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      await handlers.get('mt::open-new-tab')!({ payload: { pathname, options: {} } })
      expect(__editorStub.NEW_UNTITLED_TAB).toHaveBeenCalledExactlyOnceWith({})
      expect(__editorStub.NEW_TAB_WITH_CONTENT).not.toHaveBeenCalled()
    })

    it('does not apply preview mode after the opened tab disappears', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      __prefsStub.previewModeOnFinderOpen = true
      __editorStub.tabs = []
      __editorStub.NEW_TAB_WITH_CONTENT.mockResolvedValueOnce(undefined)
      try {
        await handlers.get('mt::open-new-tab')!({
          payload: { markdownDocument: { markdown: '# discarded' }, selected: false, previewMode: true }
        })
        expect(__editorStub.NEW_TAB_WITH_CONTENT).toHaveBeenCalledOnce()
        expect(__editorStub.APPLY_PREVIEW_MODE).not.toHaveBeenCalled()
      } finally {
        delete __prefsStub.previewModeOnFinderOpen
        delete __editorStub.tabs
      }
    })

    it('ignores non-object payload', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const h = handlers.get('mt::open-new-tab')!
      h({ payload: null })
      h({ payload: 'string' })
      expect(__editorStub.NEW_TAB_WITH_CONTENT).not.toHaveBeenCalled()
      expect(__editorStub.NEW_UNTITLED_TAB).not.toHaveBeenCalled()
    })
  })

  describe('mt::force-close-tabs-by-id', () => {
    it('ignores bare force-close ids', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      handlers.get('mt::force-close-tabs-by-id')!({ payload: ['a', 'b'] })
      expect(__editorStub.CLOSE_TABS).not.toHaveBeenCalled()
    })

    it('ignores empty array / non-array', async () => {
      const { setupIpcListeners, handlers } = await freshBootstrap()
      await setupIpcListeners()
      const h = handlers.get('mt::force-close-tabs-by-id')!
      h({ payload: [] })
      h({ payload: 'a' })
      h({ payload: null })
      expect(__editorStub.CLOSE_TABS).not.toHaveBeenCalled()
    })
  })
})

describe('Native Close dialog flow', () => {
  it.todo('confirm with named tabs → mt::save-and-close-tabs + mt::close-window (Phase-6 e2e)')
  it.todo("cancel ('Don't Save') → mt::close-window directly (Phase-6 e2e)")
  it.todo('close (X / Escape) → no IPC, window stays open (Phase-6 e2e)')
})
