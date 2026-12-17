// FILE: tests/renderer/store/pinned.test.js
// VERSION: 1.1.0
// START_MODULE_CONTRACT
//   PURPOSE: Verify the renderer's committed pin view and path-keyed intents.
//   SCOPE: Hydration, legacy entry points, concurrent invalidation, and persistence failure with retry.
//   DEPENDS: src/renderer/src/store/pinned.js, Pinia, Vitest, mocked renderer IPC.
//   LINKS: .grace/changes/archive/C-SIDEBAR-FILES-RECENTS T-020; .grace/verification/runtime.xml V-M-011.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   prefs - mocked preference read and pin intent boundary.
//   deferred - controlled IPC reply for invalidation ordering tests.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-12-04: pin availability and mutation tests distinguish stale probes, committed writes and superseded failures.
//   LAST_CHANGE: v1.1.0 - 2026-12-03 C-SIDEBAR-FILES-RECENTS: verify intent and authoritative reconciliation.
// END_CHANGE_SUMMARY

import { ref } from 'vue'
import { setupTestPinia } from '../pinia'
import { usePinnedStore, PINNED_FILES_KEY } from '@/store/pinned'
import notice from '@/services/notification'

const prefs = vi.hoisted(() => ({ get: vi.fn(), mutatePin: vi.fn() }))
vi.mock('@/ipc/runtime', () => ({ ipcPrefs: prefs }))
vi.mock('@/i18n', () => ({ t: (key) => key }))
vi.mock('@/services/notification', () => ({ default: { notify: vi.fn() } }))

const deferred = () => {
  let resolve, reject
  const promise = new Promise((done, fail) => {
    resolve = done
    reject = fail
  })
  return { promise, resolve, reject }
}

describe('pinned store', () => {
  beforeEach(() => {
    setupTestPinia()
    prefs.get.mockReset()
    prefs.mutatePin.mockReset()
    prefs.get.mockResolvedValue([])
    notice.notify.mockClear()
  })

  it('hydrates exact paths in committed order and sanitizes corrupt entries', async () => {
    const store = usePinnedStore()
    prefs.get.mockResolvedValue(['/tmp/a.md', 42, '', '/tmp/b.md', '/tmp/a.md'])

    expect(await store.LOAD_PINNED_FILES()).toEqual(['/tmp/a.md', '/tmp/b.md'])
    expect(prefs.get).toHaveBeenCalledWith(PINNED_FILES_KEY)
    expect(store.isPinned('/tmp/a.md')).toBe(true)
    expect(store.isPinned('/tmp/A.md')).toBe(false)
    expect(prefs.mutatePin).not.toHaveBeenCalled()
  })

  it('uses an empty list when the stored pin list is malformed', async () => {
    const store = usePinnedStore()
    store.pinnedFiles = ['/tmp/a.md']
    prefs.get.mockResolvedValue({ path: '/tmp/a.md' })

    expect(await store.LOAD_PINNED_FILES()).toEqual([])
    expect(store.isPinned('/tmp/a.md')).toBe(false)
  })

  it('sends a desired state to the backend and reads after success or no-op', async () => {
    const store = usePinnedStore()
    prefs.mutatePin.mockResolvedValueOnce(true).mockResolvedValueOnce(false).mockResolvedValue(true)
    prefs.get.mockResolvedValueOnce(['/tmp/a.md']).mockResolvedValueOnce(['/tmp/a.md', '/tmp/b.md'])

    expect(await store.PIN_FILE('/tmp/a.md')).toBe(true)
    expect(await store.PIN_FILE('/tmp/a.md')).toBe(false)
    expect(store.pinnedFiles).toEqual(['/tmp/a.md', '/tmp/b.md'])
    expect(await store.TOGGLE_PIN('/tmp/a.md')).toBe(false)
    expect(prefs.mutatePin.mock.calls).toEqual([
      [{ kind: 'set', path: '/tmp/a.md', pinned: true }],
      [{ kind: 'set', path: '/tmp/a.md', pinned: true }],
      [{ kind: 'set', path: '/tmp/a.md', pinned: false }]
    ])
  })

  it('captures a move by pathname and refreshes after a vanished destination', async () => {
    const store = usePinnedStore()
    store.pinnedFiles = ['/tmp/a.md', '/tmp/b.md']
    prefs.mutatePin.mockResolvedValue(false)
    prefs.get.mockResolvedValue(['/tmp/a.md', '/tmp/c.md'])

    expect(await store.MOVE_PINNED({ from: 0, to: 1 })).toBe(false)
    expect(prefs.mutatePin).toHaveBeenCalledWith({
      kind: 'move', path: '/tmp/a.md', destination: '/tmp/b.md', position: 'after'
    })
    expect(store.pinnedFiles).toEqual(['/tmp/a.md', '/tmp/c.md'])
    expect(await store.MOVE_PINNED({ from: 0, to: 3 })).toBe(false)
    expect(prefs.mutatePin).toHaveBeenCalledTimes(1)
  })

  it('discards an invalidated read and coalesces pending invalidations', async () => {
    const store = usePinnedStore()
    const stale = deferred()
    prefs.get.mockReturnValueOnce(stale.promise).mockResolvedValue(['/tmp/latest.md'])
    const initial = store.LOAD_PINNED_FILES()
    store.LOAD_PINNED_FILES()
    const refreshed = store.LOAD_PINNED_FILES()
    stale.resolve(['/tmp/stale.md'])

    expect(await initial).toEqual(['/tmp/latest.md'])
    expect(await refreshed).toEqual(['/tmp/latest.md'])
    expect(prefs.get).toHaveBeenCalledTimes(2)
  })

  it('preserves committed state on failure and retries the same intent against new state', async () => {
    const store = usePinnedStore()
    prefs.mutatePin.mockRejectedValueOnce(new Error('persistence failed')).mockResolvedValue(true)
    prefs.get
      .mockResolvedValueOnce(['/tmp/independent.md'])
      .mockResolvedValueOnce(['/tmp/independent.md', '/tmp/a.md'])

    expect(await store.PIN_FILE('/tmp/a.md')).toBe(false)
    expect(store.pinnedFiles).toEqual(['/tmp/independent.md'])
    expect(store.pinWriteFailed).toBe(true)
    expect(notice.notify).toHaveBeenCalledWith(expect.objectContaining({
      type: 'warning',
      source: 'pinned',
      title: 'sideBar.pinned.writeFailedTitle',
      actions: [expect.objectContaining({ label: 'sideBar.pinned.retryWrite' })]
    }))
    expect(await store.RETRY_PIN_MUTATION()).toBe(true)
    expect(store.pinnedFiles).toEqual(['/tmp/independent.md', '/tmp/a.md'])
    expect(store.pinWriteFailed).toBe(false)
    expect(prefs.mutatePin.mock.calls[0]).toEqual(prefs.mutatePin.mock.calls[1])
  })

  it('does not retry an older intent after a newer local mutation', async () => {
    const store = usePinnedStore()
    prefs.mutatePin.mockRejectedValueOnce(new Error('persistence failed')).mockResolvedValue(true)
    await store.PIN_FILE('/tmp/a.md')
    const retry = notice.notify.mock.calls[0][0].actions[0].handler

    await store.UNPIN_FILE('/tmp/a.md')
    await retry()
    expect(prefs.mutatePin).toHaveBeenCalledTimes(2)
  })

  it('retries the current failed intent from the notification', async () => {
    const store = usePinnedStore()
    const path = '/tmp/a.md'
    prefs.mutatePin.mockRejectedValueOnce(new Error('persistence failed')).mockResolvedValueOnce(true)
    prefs.get.mockResolvedValueOnce([]).mockResolvedValueOnce([path])

    expect(await store.PIN_FILE(path)).toBe(false)
    expect(await notice.notify.mock.calls[0][0].actions[0].handler()).toBe(true)
    expect(store.pinnedFiles).toEqual([path])
    expect(store.pinWriteFailed).toBe(false)
  })

  it('keeps the latest availability when an older read replies last', async () => {
    const store = usePinnedStore()
    const path = '/tmp/a.md'
    const older = deferred()
    const newer = deferred()
    const firstRead = store.CHECK_PATH_AVAILABILITY(path, () => older.promise, () => true)
    const secondRead = store.CHECK_PATH_AVAILABILITY(path, () => newer.promise, () => true)

    newer.resolve('present')
    expect(await secondRead).toBe('present')
    older.resolve('missing')
    expect(await firstRead).toBeNull()
    expect(store.isKnownMissing(path)).toBe(false)
  })

  it('retains recently observed missing paths when the cache fills', () => {
    const store = usePinnedStore()
    const files = Array.from({ length: 128 }, (_, index) => `/tmp/${index}.md`)
    for (const path of files) store.SET_PATH_AVAILABILITY(path, 'missing')
    store.SET_PATH_AVAILABILITY(files[0], 'missing')
    const newest = '/tmp/newest.md'
    store.SET_PATH_AVAILABILITY(newest, 'missing')

    expect(store.isKnownMissing(files[1])).toBe(false)
    expect(store.isKnownMissing(files[0])).toBe(true)
    expect(store.isKnownMissing(newest)).toBe(true)
  })

  it('toggles an unpinned path and rejects malformed pin requests', async () => {
    const store = usePinnedStore()
    const path = '/tmp/a.md'
    prefs.mutatePin.mockResolvedValue(true)
    prefs.get.mockResolvedValue([path])

    expect(await store.PIN_FILE('')).toBe(false)
    expect(await store.UNPIN_FILE(null)).toBe(false)
    expect(await store.UNPIN_FILE('')).toBe(false)
    expect(await store.TOGGLE_PIN(path)).toBe(true)
    expect(store.pinnedFiles).toEqual([path])
    expect(prefs.mutatePin.mock.calls).toEqual([[{ kind: 'set', path, pinned: true }]])
  })

  it('places an item before its destination when moving it up', async () => {
    const store = usePinnedStore()
    const destination = '/tmp/a.md'
    const path = '/tmp/b.md'
    store.pinnedFiles = [destination, path]
    prefs.mutatePin.mockResolvedValue(true)
    prefs.get.mockResolvedValue([path, destination])

    expect(await store.MOVE_PINNED({ from: 1, to: 0 })).toBe(true)
    expect(prefs.mutatePin).toHaveBeenCalledWith({ kind: 'move', path, destination, position: 'before' })
    expect(store.pinnedFiles).toEqual([path, destination])
  })

  it('preserves missing status through unavailable reads and ignores a reply after the observer expires', async () => {
    const store = usePinnedStore()
    const path = '/tmp/a.md'
    store.SET_PATH_AVAILABILITY(path, 'missing')
    expect(await store.CHECK_PATH_AVAILABILITY(path, async () => 'unavailable', () => true))
      .toBe('unavailable')
    expect(store.isKnownMissing(path)).toBe(true)

    const response = deferred()
    const observation = store.CHECK_PATH_AVAILABILITY(path, () => response.promise, () => false)
    response.resolve('present')
    expect(await observation).toBeNull()
    expect(store.isKnownMissing(path)).toBe(true)
  })

  it('keeps the exact committed path when a tab changes identity after dispatch', async () => {
    const store = usePinnedStore()
    const path = '/tmp/a.md'
    const newPath = '/tmp/renamed.md'
    const tabPath = ref(path)
    const commit = deferred()
    prefs.mutatePin.mockReturnValueOnce(commit.promise)
    prefs.get.mockResolvedValue([path])

    const result = store.APPLY_PIN_INTENT({ kind: 'set', path, pinned: true }, () => tabPath.value === path)
    tabPath.value = newPath
    commit.resolve(true)

    expect(await result).toBe('changed')
    expect(store.pinnedFiles).toEqual([path])
    expect(store.isPinned(newPath)).toBe(false)
    expect(await store.RETRY_PIN_MUTATION()).toBe(false)
    expect(prefs.mutatePin).toHaveBeenCalledTimes(1)
  })

  it('reconciles a superseded failure without replacing the latest retry guard', async () => {
    const store = usePinnedStore()
    const latestPath = '/tmp/latest.md'
    const latestTabPath = ref(latestPath)
    const older = deferred()
    const latest = deferred()
    prefs.mutatePin.mockReturnValueOnce(older.promise).mockReturnValueOnce(latest.promise)
    const firstResult = store.APPLY_PIN_INTENT({ kind: 'set', path: '/tmp/old.md', pinned: true })
    const latestResult = store.APPLY_PIN_INTENT({ kind: 'set', path: latestPath, pinned: true }, () => latestTabPath.value === latestPath)

    older.reject(new Error('superseded write failed'))
    expect(await firstResult).toBe('failed')
    expect(notice.notify).not.toHaveBeenCalled()
    expect(store.pinWriteFailed).toBe(false)

    latestTabPath.value = '/tmp/renamed.md'
    latestTabPath.value = latestPath
    latest.reject(new Error('latest write failed'))
    expect(await latestResult).toBe('failed')
    expect(notice.notify).toHaveBeenCalledTimes(1)
    expect(await store.RETRY_PIN_MUTATION()).toBe(false)
    expect(prefs.mutatePin).toHaveBeenCalledTimes(2)
  })

  it('retains the last committed view if the preference read fails', async () => {
    const store = usePinnedStore()
    store.pinnedFiles = ['/tmp/a.md']
    prefs.get.mockRejectedValueOnce(new Error('degraded'))
    expect(await store.LOAD_PINNED_FILES()).toEqual(['/tmp/a.md'])
  })
})
