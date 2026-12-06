/**
 * Unit tests for src/renderer/src/store/preferences.js
 *
 * Covers:
 *   - state defaults (spot-check)
 *   - getAll getter
 *   - SET_USER_PREFERENCE: copies known keys, ignores unknown,
 *     calls setLanguage when language differs
 *   - SET_MODE / TOGGLE_VIEW_MODE
 *   - ASK_FOR_USER_PREFERENCE: invoke success + reject paths
 *   - SET_SINGLE_PREFERENCE: state update + invoke + language side-effect
 *   - SET_USER_DATA: invoke success + reject
 *   - SET_IMAGE_FOLDER_PATH: delegates to SET_SINGLE_PREFERENCE
 *   - SELECT_DEFAULT_DIRECTORY_TO_OPEN: deferred warn
 *   - LISTEN_TOGGLE_VIEW: bus handler dispatches TOGGLE + view state
 *   - DISPATCH_EDITOR_VIEW_STATE: ipcRenderer.send with windowId/viewState
 */

import { setupTestPinia } from '../pinia'

// ─── per-file mocks ────────────────────────────────────────────────
const setLanguageMock = vi.fn()

vi.mock('@/i18n', () => ({
  t: (key: string) => key,
  setLanguage: setLanguageMock
}))

// Bus per-file mock — singleton would leak listeners across files.
const busOnMock = vi.fn()
const busEmitMock = vi.fn()
const busOffMock = vi.fn()

vi.mock('@/bus', () => ({
  default: {
    on: busOnMock,
    emit: busEmitMock,
    off: busOffMock
  }
}))

import { invoke } from '@tauri-apps/api/core'

describe('store/preferences', () => {
  beforeEach(() => {
    setupTestPinia()
    setLanguageMock.mockReset()
    busOnMock.mockReset()
    busEmitMock.mockReset()
    busOffMock.mockReset()
  })

  it('FETCH_BUILD_MODE keeps the default capabilities on a non-object answer (C-38 T-003 review)', async () => {
    const { usePreferencesStore } = await import('@/store/preferences')
    const s = usePreferencesStore()
    const defaults = { ...s.buildCapabilities }
    vi.mocked(invoke).mockResolvedValueOnce(undefined as never)
    await s.FETCH_BUILD_MODE()
    expect(s.buildCapabilities).toEqual(defaults)
    vi.mocked(invoke).mockResolvedValueOnce({ setDefaultHandler: false } as never)
    await s.FETCH_BUILD_MODE()
    expect(s.buildCapabilities).toEqual({ setDefaultHandler: false })
  })

  it('FETCH_BUILD_MODE installs the capabilities once — a second call early-returns (guard audit f-008)', async () => {
    // The bootstrap floating fetch and the app shell's awaited fetch must
    // share one mt_build_mode round-trip: once installed, the second
    // caller early-returns the settled answer instead of racing a second
    // fetch (the double-mount finding).
    vi.mocked(invoke).mockClear()
    vi.mocked(invoke).mockResolvedValueOnce({ setDefaultHandler: false } as never)
    const { usePreferencesStore } = await import('@/store/preferences')
    const s = usePreferencesStore()
    await s.FETCH_BUILD_MODE()
    await s.FETCH_BUILD_MODE()
    expect(
      vi.mocked(invoke).mock.calls.filter(([id]) => id === 'mt_build_mode')
    ).toHaveLength(1)
    expect(s.buildCapabilities).toEqual({ setDefaultHandler: false })
    // A failed install keeps the C-38 T-003 review retry tolerance: a
    // non-object answer leaves the guard open, so the next boot window's
    // caller fetches again (a fresh store instance — a fresh webview).
    setupTestPinia()
    const s2 = usePreferencesStore()
    const s2Defaults = { ...s2.buildCapabilities }
    vi.mocked(invoke).mockClear()
    vi.mocked(invoke).mockResolvedValueOnce(undefined as never)
    await s2.FETCH_BUILD_MODE()
    expect(
      vi.mocked(invoke).mock.calls.filter(([id]) => id === 'mt_build_mode')
    ).toHaveLength(1)
    expect(s2.buildCapabilities).toEqual(s2Defaults)
  })

  it('state defaults — spot-check critical fields', async () => {
    const { usePreferencesStore } = await import('@/store/preferences')
    const s = usePreferencesStore()

    // C-AUTOSAVE-DEFAULT-ON (2026-11-17): write-through autosave
    // defaults on; an explicit persisted false keeps it off.
    expect(s.autoSave).toBe(true)
    expect(s.theme).toBe('paper') // C-41 T-001: brand default
    expect(s.titleBarStyle).toBe('custom')
    expect(s.tabSize).toBe(4)
    expect(s.language).toBe('system') // C-45 T-001: new-profile default
    expect(s.fontSize).toBe(16)
    expect(s.zoom).toBe(1.0)
    expect(s.preferHeadingStyle).toBe('atx')
  })

  it('getAll getter returns the live state object', async () => {
    const { usePreferencesStore } = await import('@/store/preferences')
    const s = usePreferencesStore()
    expect(s.getAll.theme).toBe('paper')
    s.theme = 'dark'
    expect(s.getAll.theme).toBe('dark')
  })

  describe('SET_USER_PREFERENCE', () => {
    it('falls back from the retired image upload to copying next to the document', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      s.SET_USER_PREFERENCE({ imageInsertAction: 'upload' })
      expect(s.imageInsertAction).toBe('folder')
      s.SET_USER_PREFERENCE({ imageInsertAction: 'path' })
      expect(s.imageInsertAction).toBe('path')
    })

    it('copies known keys and ignores unknown keys', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      // Manual theme mode: in Auto (the C-41 default) the store resolves the
      // light/dark member and a payload's `theme` does not win.
      s.followSystemTheme = false
      s.SET_USER_PREFERENCE({ theme: 'dark', tabSize: 2, bogusKey: 'nope' })
      expect(s.theme).toBe('dark')
      expect(s.tabSize).toBe(2)
      expect((s as any).bogusKey).toBeUndefined()
    })

    it('skips undefined values', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      // Manual theme mode: in Auto (the C-41 default) the store resolves the
      // light/dark member and a payload's `theme` does not win.
      s.followSystemTheme = false
      s.theme = 'dark'
      s.SET_USER_PREFERENCE({ theme: undefined, tabSize: 8 })
      expect(s.theme).toBe('dark')
      expect(s.tabSize).toBe(8)
    })

    it('calls setLanguage when language changes', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      s.SET_USER_PREFERENCE({ language: 'de' })
      expect(setLanguageMock).toHaveBeenCalledWith('de')
    })

    it('does NOT call setLanguage when language matches current', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      s.SET_USER_PREFERENCE({ language: 'system' }) // store default (C-45)
      expect(setLanguageMock).not.toHaveBeenCalled()
    })

    it('does NOT call setLanguage when language is missing/undefined', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      s.SET_USER_PREFERENCE({ theme: 'dark' })
      expect(setLanguageMock).not.toHaveBeenCalled()
    })
  })

  it('SET_MODE sets state[type] = checked', async () => {
    const { usePreferencesStore } = await import('@/store/preferences')
    const s = usePreferencesStore()
    s.SET_MODE({ type: 'typewriter', checked: true })
    expect(s.typewriter).toBe(true)
    s.SET_MODE({ type: 'typewriter', checked: false })
    expect(s.typewriter).toBe(false)
  })

  it('TOGGLE_VIEW_MODE flips the boolean', async () => {
    const { usePreferencesStore } = await import('@/store/preferences')
    const s = usePreferencesStore()
    expect(s.sideBarVisibility).toBe(false)
    s.TOGGLE_VIEW_MODE('sideBarVisibility')
    expect(s.sideBarVisibility).toBe(true)
    s.TOGGLE_VIEW_MODE('sideBarVisibility')
    expect(s.sideBarVisibility).toBe(false)
  })

  describe('ASK_FOR_USER_PREFERENCE', () => {
    it('on success applies returned prefs via SET_USER_PREFERENCE', async () => {
      // C-41 T-002: retired ids (dark, light, …) migrate at this load
      // point — pinned in theme-families.test.js; this case uses a valid id.
      ;(invoke as any).mockResolvedValueOnce({ theme: 'ink', tabSize: 8 })
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      // Manual theme mode: in Auto (the C-41 default) the store resolves the
      // light/dark member and a payload's `theme` does not win.
      s.followSystemTheme = false
      await s.ASK_FOR_USER_PREFERENCE()
      expect(invoke).toHaveBeenCalledWith('mt_prefs_get_all', { includeRevision: true })
      expect(s.theme).toBe('ink')
      expect(s.tabSize).toBe(8)
    })

    it('never stomps a preference the user changed during the load (boot-race regression)', async () => {
      // Windows cold-start regression: a theme toggle clicked while the first
      // prefs read was in flight got reverted by the hydration payload.
      let resolvePrefs: (v: any) => void = () => {}
      ;(invoke as any).mockImplementationOnce(
        () => new Promise((res) => { resolvePrefs = res })
      )
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      // Manual theme mode: in Auto (the C-41 default) the store resolves the
      // light/dark member and a payload's `theme` does not win.
      s.followSystemTheme = false
      const pending = s.ASK_FOR_USER_PREFERENCE()
      // User toggles theme BEFORE the prefs read resolves.
      await s.SET_SINGLE_PREFERENCE({ type: 'theme', value: 'dark' })
      resolvePrefs({ theme: 'light', tabSize: 8 })
      await pending
      expect(s.theme).toBe('dark') // user edit survives the hydration
      expect(s.tabSize).toBe(8) // untouched keys still hydrate
      // After hydration the guard is off — broadcasts apply again.
      s.SET_USER_PREFERENCE({ theme: 'light' })
      expect(s.theme).toBe('light')
    })

    it('on reject logs and does not throw', async () => {
      ;(invoke as any).mockRejectedValueOnce(new Error('boom'))
      const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {})
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      await expect(s.ASK_FOR_USER_PREFERENCE()).resolves.toBeUndefined()
      expect(errSpy).toHaveBeenCalled()
      errSpy.mockRestore()
    })

    it('non-object response is tolerated (no SET_USER_PREFERENCE call)', async () => {
      ;(invoke as any).mockResolvedValueOnce(null)
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      const before = s.theme
      await s.ASK_FOR_USER_PREFERENCE()
      expect(s.theme).toBe(before)
    })
  })

  describe('SET_SINGLE_PREFERENCE', () => {
    it('updates state immediately and invokes mt_prefs_set', async () => {
      ;(invoke as any).mockResolvedValueOnce(undefined)
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      await s.SET_SINGLE_PREFERENCE({ type: 'tabSize', value: 8 })
      expect(s.tabSize).toBe(8)
      expect(invoke).toHaveBeenCalledWith('mt_prefs_set', { key: 'tabSize', value: 8 })
    })

    it('calls setLanguage when type === "language"', async () => {
      ;(invoke as any).mockResolvedValueOnce(undefined)
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      await s.SET_SINGLE_PREFERENCE({ type: 'language', value: 'de' })
      expect(setLanguageMock).toHaveBeenCalledWith('de')
      expect(s.language).toBe('de')
    })

    it('on invoke failure the previous value is restored and the error is logged (C-PREFS-WRITE-TRUTH)', async () => {
      ;(invoke as any).mockRejectedValueOnce(new Error('boom'))
      const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {})
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      const before = s.tabSize
      await s.SET_SINGLE_PREFERENCE({ type: 'tabSize', value: 2 })
      expect(s.tabSize).toBe(before)
      expect(errSpy).toHaveBeenCalled()
      errSpy.mockRestore()
    })

    it('a late write refusal does not roll back a value the user re-edited (guard audit f-003)', async () => {
      // The first write is still pending when the user re-edits the key;
      // the re-edit's own write confirms. When the stale write's refusal
      // arrives late, rolling back to ITS pre-write value would clobber
      // the confirmed re-edit — the newer write owns the slot.
      const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {})
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      let rejectFirst: (e: unknown) => void = () => {}
      ;(invoke as any).mockImplementationOnce(
        () => new Promise((_res, rej) => { rejectFirst = rej })
      )
      const staleWrite = s.SET_SINGLE_PREFERENCE({ type: 'tabSize', value: 2 })
      ;(invoke as any).mockResolvedValueOnce(undefined)
      await s.SET_SINGLE_PREFERENCE({ type: 'tabSize', value: 9 })
      rejectFirst(new Error('late refusal'))
      await expect(staleWrite).resolves.toBe(false)
      // The re-edited value survives the stale attempt's refusal.
      expect(s.tabSize).toBe(9)
      errSpy.mockRestore()
    })
  })

  describe('SET_USER_DATA', () => {
    it('invokes mt_prefs_set on success', async () => {
      ;(invoke as any).mockResolvedValueOnce(undefined)
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      await s.SET_USER_DATA({ type: 'githubToken', value: 'gho_xxx' })
      expect(invoke).toHaveBeenCalledWith('mt_prefs_set', { key: 'githubToken', value: 'gho_xxx' })
    })

    it('logs on failure', async () => {
      ;(invoke as any).mockRejectedValueOnce(new Error('boom'))
      const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {})
      const { usePreferencesStore } = await import('@/store/preferences')
      const s = usePreferencesStore()
      await s.SET_USER_DATA({ type: 'githubToken', value: 'gho_xxx' })
      expect(errSpy).toHaveBeenCalled()
      errSpy.mockRestore()
    })
  })

  it('SET_IMAGE_FOLDER_PATH delegates to SET_SINGLE_PREFERENCE', async () => {
    ;(invoke as any).mockResolvedValueOnce(undefined)
    const { usePreferencesStore } = await import('@/store/preferences')
    const s = usePreferencesStore()
    s.SET_IMAGE_FOLDER_PATH('/img/path')
    // state mutation is sync (SET_SINGLE_PREFERENCE updates state before awaiting)
    expect(s.imageFolderPath).toBe('/img/path')
    // Allow the inner async dynamic import + invoke to complete.
    await new Promise((r) => setTimeout(r, 0))
    await new Promise((r) => setTimeout(r, 0))
    expect(invoke).toHaveBeenCalledWith('mt_prefs_set', { key: 'imageFolderPath', value: '/img/path' })
  })

  it('SELECT_DEFAULT_DIRECTORY_TO_OPEN opens native directory picker', async () => {
    const { open } = await import('@tauri-apps/plugin-dialog')
    const { usePreferencesStore } = await import('@/store/preferences')
    const s = usePreferencesStore()
    await s.SELECT_DEFAULT_DIRECTORY_TO_OPEN()
    expect(open).toHaveBeenCalledWith({ directory: true, multiple: false })
  })

  it('LISTEN_TOGGLE_VIEW registers bus handler that toggles + dispatches', async () => {
    const { usePreferencesStore } = await import('@/store/preferences')
    const s = usePreferencesStore()
    s.LISTEN_TOGGLE_VIEW()

    expect(busOnMock).toHaveBeenCalledWith('view:toggle-view-entry', expect.any(Function))
    const handler = busOnMock.mock.calls[0][1] as (entry: string) => void

    // Capture initial value, fire handler
    const before = s.sideBarVisibility
    handler('sideBarVisibility')
    expect(s.sideBarVisibility).toBe(!before)

    // DISPATCH_EDITOR_VIEW_STATE should have been called → ipcRenderer.send
    expect((window.electron.ipcRenderer.send as any)).toHaveBeenCalledWith(
      'mt::view-layout-changed',
      1, // windowId from setup.ts shim
      { sideBarVisibility: !before }
    )
  })

  it('DISPATCH_EDITOR_VIEW_STATE sends windowId+viewState via ipcRenderer', async () => {
    const { usePreferencesStore } = await import('@/store/preferences')
    const s = usePreferencesStore()
    s.DISPATCH_EDITOR_VIEW_STATE({ tabBarVisibility: true })
    expect((window.electron.ipcRenderer.send as any)).toHaveBeenCalledWith(
      'mt::view-layout-changed',
      1,
      { tabBarVisibility: true }
    )
  })
})

it('refuses an unavailable new default while retaining and surfacing a stored legacy choice', async () => {
  setupTestPinia()
  const { usePreferencesStore } = await import('@/store/preferences')
  const store = usePreferencesStore(); const original = store.defaultEncoding
  vi.mocked(invoke).mockClear()
  expect(await store.SET_SINGLE_PREFERENCE({ type:'defaultEncoding',value:'gb2312' })).toBe(false)
  expect(store.defaultEncoding).toBe(original); expect(invoke).not.toHaveBeenCalled()
  store.SET_USER_PREFERENCE({ defaultEncoding:'gb2312' })
  expect(store.defaultEncoding).toBe('gb2312')
})
