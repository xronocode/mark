// FILE: tests/renderer/components/sideBar/fileSections.test.js
// VERSION: 1.4.0
// START_MODULE_CONTRACT
//   PURPOSE: Verify Recent and Pinned behavior through the mounted sidebar panels and mocked native IPC.
//   SCOPE: Date groups, guarded snapshots, stale activation, mutation and focus, availability limits, and IPC listener lifecycle.
//   DEPENDS: components/sideBar/fileSections.vue, store/{editor,pinned}, tests/renderer/setup.ts.
//   LINKS: .grace/changes/archive/C-SIDEBAR-FILES-RECENTS T-030; .grace/verification/runtime.xml V-M-011.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   i18n - test locale with the production English UI strings.
//   dated - construct a dated history entry.
//   TODAY - test clock instant.
//   YESTERDAY - a late hour on the prior local day.
//   OLDER - an earlier local day.
//   NOT_FOUND - missing-file IPC error fixture.
//   DENIED - inaccessible-file IPC error fixture.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - C-RECENT-OPEN-ANY-WINDOW: Recent rows request a 'recent' source through invoke, and a refused Recent or Pinned open shows the access notice.
//   - C-SIDEBAR-FILES-RECENTS T-030: verify recovery after a failed history invalidation listener, including while the pane is inactive.
//   - C-EDITOR-TAB-STRIP-DEFAULT: verify the empty Pinned hint before opening the first tab.
//   - C-SIDEBAR-FILES-RECENTS T-030: verify delayed history mutations, watcher identity and pinned-menu positioning.
//   - C-SIDEBAR-FILES-RECENTS T-030: check initial pin availability and focus and drag cancellation.
//   - 2026-12-04: cover delayed activation during pane changes, retries for removed entries, and pinned-menu keyboard focus.
//   LAST_CHANGE: v1.4.0 - 2026-12-03 C-SIDEBAR-FILES-RECENTS T-030: assert dated grouping, snapshot and activation guards, committed pin intent and bounded checks.
//   v1.3.0 - 2026-10-19 C-67: Clear Recent broom tests.
//   v1.1.0 - 2026-10-17 C-51 T-013: icon-less list rows.
//   v1.0.0 - 2026-10-16 C-51 T-002: initial tests.
// END_CHANGE_SUMMARY

import { setupTestPinia } from '../../pinia'
import { mount, flushPromises } from '@vue/test-utils'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { createI18n } from 'vue-i18n'
import { useEditorStore } from '@/store/editor'
import { useLayoutStore } from '@/store/layout'
import { useMainStore } from '@/store'
import { usePinnedStore } from '@/store/pinned'
import FileSections from '@/components/sideBar/fileSections.vue'
import notice from '@/services/notification'
import english from '../../../../static/locales/en.json'

vi.mock('@/bus', () => ({
  default: { on: vi.fn(), off: vi.fn(), emit: vi.fn() }
}))

vi.mock('@/services/notification', () => ({
  default: { notify: vi.fn() }
}))

const i18n = createI18n({ legacy: false, locale: 'en', messages: { en: english } })
const dated = (path, promotedAt = null) => ({ path, promotedAt })
const TODAY = new Date(2026, 10, 24, 12).valueOf()
const YESTERDAY = new Date(2026, 10, 23, 23).valueOf()
const OLDER = new Date(2026, 10, 20, 11).valueOf()
const NOT_FOUND = { code: 'MT_FS_NOT_FOUND', message: 'No such file' }
const DENIED = { code: 'MT_FS_PERMISSION', message: 'Access is denied' }

describe('components/sideBar/fileSections.vue', () => {
  let wrapper
  let recentList
  let pinnedList
  let missingPaths
  let unavailablePaths
  let failRead
  let failRecentWrite
  let failPinWrite
  let listeners
  let unlisten

  async function invokeFixture(command, args) {
    switch (command) {
      case 'mt_recent_list_dated':
        if (failRead) throw new Error('Read failed')
        return [...recentList]
      case 'mt_recent_remove':
        if (failRecentWrite) throw new Error('Write failed')
        recentList = recentList.filter(({ path }) => path !== args.path)
        emitNative('mt::recent::changed')
        return 0
      case 'mt_recent_clear':
        if (failRecentWrite) throw new Error('Write failed')
        recentList = []
        emitNative('mt::recent::changed')
        return null
      case 'mt_prefs_get':
        return args?.key === 'pinnedFiles' ? [...pinnedList] : null
      case 'mt_prefs_mutate_pin': {
        if (failPinWrite) throw new Error('Write failed')
        const { kind, path, pinned, destination, position } = args.intent
        pinnedList = pinnedList.filter((pin) => pin !== path)
        if (kind === 'set') {
          if (pinned) pinnedList.unshift(path)
        } else {
          pinnedList.splice(pinnedList.indexOf(destination) + Number(position === 'after'), 0, path)
        }
        return true
      }
      case 'mt_fs_stat':
        if (missingPaths.includes(args.path)) throw NOT_FOUND
        if (unavailablePaths.includes(args.path)) throw DENIED
        return { isFile: true }
      default:
        return undefined
    }
  }

  function emitNative(event, payload) {
    if (event === 'mt::watch::event') {
      window.dispatchEvent(new CustomEvent('mark:native:mt::watch::event', { detail: payload }))
    } else {
      listeners.get(event)?.({ event, payload })
    }
  }

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['Date'] })
    vi.setSystemTime(TODAY)
    recentList = [dated('/tmp/z-newest.md', TODAY), dated('/tmp/y-second.md')]
    pinnedList = ['/tmp/pin-a.md', '/tmp/pin-b.md', '/tmp/pin-gone.md']
    missingPaths = ['/tmp/pin-gone.md']
    unavailablePaths = []
    failRead = false
    failRecentWrite = false
    failPinWrite = false
    listeners = new Map()
    unlisten = vi.fn((event) => listeners.delete(event))
    listen.mockImplementation(async (event, handler) => {
      listeners.set(event, handler)
      return () => unlisten(event)
    })
    invoke.mockImplementation(invokeFixture)
  })

  afterEach(async () => {
    wrapper?.unmount()
    wrapper = null
    await flushPromises()
    vi.useRealTimers()
  })

  async function mountSections(activePane = 'recent') {
    const pinia = setupTestPinia()
    await usePinnedStore(pinia).LOAD_PINNED_FILES()
    wrapper = mount(FileSections, {
      props: { activePane },
      attachTo: document.body,
      global: { plugins: [pinia, i18n], stubs: { ChromeIcon: true } }
    })
    await flushPromises()
    return wrapper
  }

  const pane = (id = 'recent') => wrapper.get(`[data-section="${id}"]`)
  const names = (id) => pane(id).findAll('.section-file-name').map((node) => node.text())
  const row = (path, id) => pane(id).get(`[data-path="${path}"]`)
  const recentReads = () => invoke.mock.calls.filter(([command]) => command === 'mt_recent_list_dated')
  const statReads = () => invoke.mock.calls.filter(([command]) => command === 'mt_fs_stat')
  const openRequests = () => window.electron.ipcRenderer.invoke.mock.calls.filter(([channel]) => channel === 'mt::open-file')
  const notifyHistory = async (list) => {
    recentList = list
    emitNative('mt::recent::changed')
    await flushPromises()
  }

  it('retries a failed file-event subscription so later file events still arrive', async () => {
    const pathname = '/tmp/watched.md'
    pinnedList = []
    const register = window.addEventListener.bind(window)
    let refused = 0
    const spy = vi.spyOn(window, 'addEventListener').mockImplementation((name, ...rest) => {
      if (name === 'mark:native:mt::watch::event' && refused++ === 0) throw new Error('listener unavailable')
      return register(name, ...rest)
    })
    await mountSections('files')
    expect(refused).toBe(1)
    await new Promise((resolve) => setTimeout(resolve, 1100))
    await flushPromises()
    expect(refused).toBe(2)
    const editor = useEditorStore()
    editor.tabs = [{ id: 'watched', pathname }]
    editor.currentFile = editor.tabs[0]
    emitNative('mt::watch::event', { subscriptionId: 'folder', kind: 'remove', paths: [pathname] })
    expect(usePinnedStore().isKnownMissing(pathname)).toBe(true)
    spy.mockRestore()
  })

  it('late modify on still-missing file must issue no pin IPC', async () => {
    const pathname = '/tmp/first.md'
    pinnedList = []
    missingPaths = [pathname]
    await mountSections('files')
    const editor = useEditorStore()
    editor.tabs = [{ id: 'first', pathname }]
    editor.currentFile = editor.tabs[0]
    emitNative('mt::watch::event', { subscriptionId: 'folder', kind: 'remove', paths: [pathname] })
    expect(usePinnedStore().isKnownMissing(pathname)).toBe(true)
    emitNative('mt::watch::event', { subscriptionId: 'folder', kind: 'modify', paths: [pathname] })
    await flushPromises()
    await wrapper.setProps({ activePane: 'pinned' })
    const action = pane('pinned').find('.section-pin-current')
    if (action.exists()) {
      await action.trigger('click')
      await flushPromises()
    }
    expect(invoke.mock.calls.filter(([cmd]) => cmd === 'mt_prefs_mutate_pin')).toHaveLength(0)
    expect(pinnedList).toEqual([])
  })

  it('failed CTA retry after A→B→A must issue no second pin IPC', async () => {
    const pathname = '/tmp/first.md'
    pinnedList = []
    failPinWrite = true
    await mountSections('pinned')
    const editor = useEditorStore()
    editor.tabs = [{ id: 'first', pathname }]
    editor.currentFile = editor.tabs[0]
    await flushPromises()
    await pane('pinned').get('.section-pin-current').trigger('click')
    await flushPromises()
    expect(usePinnedStore().pinWriteFailed).toBe(true)
    editor.tabs[0].pathname = '/tmp/other.md'
    await flushPromises()
    editor.tabs[0].pathname = pathname
    await flushPromises()
    failPinWrite = false
    await usePinnedStore().RETRY_PIN_MUTATION()
    expect(invoke.mock.calls.filter(([cmd]) => cmd === 'mt_prefs_mutate_pin')).toHaveLength(1)
    expect(pinnedList).toEqual([])
  })

  it('keeps a removed open path unavailable until the latest stat proves recovery', async () => {
    const pathname = '/tmp/first.md'
    pinnedList = []
    await mountSections('files')
    const editor = useEditorStore()
    editor.tabs = [{ id: 'first', pathname }]
    editor.currentFile = editor.tabs[0]
    const stats = []
    invoke.mockImplementation((command, args) => {
      if (command === 'mt_fs_stat' && args.path === pathname) {
        return new Promise((resolve) => stats.push(resolve))
      }
      return invokeFixture(command, args)
    })
    emitNative('mt::watch::event', { subscriptionId: 'folder', kind: 'remove', paths: [pathname] })
    emitNative('mt::watch::event', { subscriptionId: 'folder', kind: 'modify', paths: [pathname] })
    expect(stats).toHaveLength(2)
    stats[0]({ isFile: true })
    await flushPromises()
    expect(usePinnedStore().isKnownMissing(pathname)).toBe(true)
    stats[1]({ isFile: true })
    await flushPromises()
    expect(usePinnedStore().isKnownMissing(pathname)).toBe(false)
    await wrapper.setProps({ activePane: 'pinned' })
    expect(pane('pinned').find('.section-pin-current').exists()).toBe(true)
  })

  it('pins the only saved document from the empty pane and moves focus to its new row', async () => {
    pinnedList = []
    await mountSections('pinned')
    const editor = useEditorStore()
    const tab = { id: 'first', pathname: '/tmp/first.md' }
    editor.tabs = [tab]
    editor.currentFile = editor.tabs[0]
    await flushPromises()
    const button = pane('pinned').get('.section-pin-current')
    expect(button.attributes('title')).toBe(tab.pathname)
    button.element.focus()
    await button.trigger('keydown', { key: 'Enter' })
    await button.trigger('click')
    await flushPromises()

    expect(pinnedList).toEqual([tab.pathname])
    expect(pane('pinned').find('.section-pin-current').exists()).toBe(false)
    expect(document.activeElement).toBe(row(tab.pathname, 'pinned').get('.section-open').element)
  })

  it('ignores a Pin press queued just as the only document becomes ineligible', async () => {
    pinnedList = []
    await mountSections('pinned')
    const editor = useEditorStore()
    editor.tabs = [{ id: 'first', pathname: '/tmp/first.md' }]
    editor.currentFile = editor.tabs[0]
    await flushPromises()
    const button = pane('pinned').get('.section-pin-current')

    editor.tabs[0].pathname = ''
    button.element.dispatchEvent(new Event('pointerdown', { bubbles: true }))
    button.element.click()
    await flushPromises()

    expect(pane('pinned').find('.section-pin-current').exists()).toBe(false)
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it('leaves focus alone when the window blurs before handing off from the empty Pinned action', async () => {
    pinnedList = []
    await mountSections('pinned')
    const editor = useEditorStore()
    editor.tabs = [{ id: 'first', pathname: '/tmp/first.md' }]
    editor.currentFile = editor.tabs[0]
    await flushPromises()
    const button = pane('pinned').get('.section-pin-current')
    button.element.focus()

    usePinnedStore().pinnedFiles = ['/tmp/remote.md']
    await wrapper.vm.$nextTick()
    window.dispatchEvent(new Event('blur'))
    await flushPromises()

    expect(pane('pinned').find('.section-pin-current').exists()).toBe(false)
    expect(document.activeElement).toBe(document.body)
    expect(row('/tmp/remote.md', 'pinned').get('.section-open').element).not.toBe(document.activeElement)
  })

  it('updates the empty Pinned instructions when the tab strip is shown or hidden', async () => {
    pinnedList = []
    await mountSections('pinned')
    const layout = useLayoutStore()
    const instructions = pane('pinned').get('.section-empty p')
    expect(instructions.text()).toContain('document info')

    const editor = useEditorStore()
    useMainStore().init = true
    layout.showTabBar = true
    await flushPromises()
    expect(instructions.text()).toContain('document info')

    editor.tabs = [{ id: 'saved', pathname: '/tmp/saved.md', filename: 'saved.md' }]
    await flushPromises()
    expect(instructions.text()).toContain('Drag a saved Markdown tab')

    layout.showTabBar = false
    await flushPromises()
    expect(instructions.text()).toContain('document info')
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it('does not pin a different document when the active tab changes during a press', async () => {
    pinnedList = []
    await mountSections('pinned')
    const editor = useEditorStore()
    const first = { id: 'first', pathname: '/tmp/first.md' }
    const second = { id: 'second', pathname: '/tmp/second.md' }
    editor.tabs = [first, second]
    editor.currentFile = editor.tabs[0]
    await flushPromises()
    const button = pane('pinned').get('.section-pin-current')
    await button.trigger('pointerdown')
    editor.currentFile = editor.tabs[1]
    await button.trigger('click')
    await flushPromises()

    expect(pinnedList).toEqual([])
    expect(invoke.mock.calls.some(([command]) => command === 'mt_prefs_mutate_pin')).toBe(false)
  })

  it.each(['tab switch', 'window blur'])('requires a fresh Space press to pin after %s', async (interruption) => {
    pinnedList = []
    await mountSections('pinned')
    const editor = useEditorStore()
    editor.tabs = [
      { id: 'first', pathname: '/tmp/first.md' },
      { id: 'second', pathname: '/tmp/second.md' }
    ]
    editor.currentFile = editor.tabs[0]
    await flushPromises()
    const button = pane('pinned').get('.section-pin-current')

    button.element.focus()
    await button.trigger('keydown', { key: ' ' })
    if (interruption === 'tab switch') {
      editor.currentFile = editor.tabs[1]
    } else {
      window.dispatchEvent(new Event('blur'))
      window.dispatchEvent(new Event('focus'))
    }
    await button.trigger('keydown', { key: ' ', repeat: true })
    await button.trigger('click')
    await flushPromises()

    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
    expect(pinnedList).toEqual([])

    await button.trigger('keydown', { key: ' ' })
    await button.trigger('click')
    await flushPromises()
    expect(pinnedList).toEqual([editor.currentFile.pathname])
  })

  it('focuses the Pinned heading when a watcher removes the focused pin target', async () => {
    const path = '/tmp/first.md'
    pinnedList = []
    await mountSections('pinned')
    const editor = useEditorStore()
    editor.tabs = [{ id: 'first', filename: 'first.md', pathname: path }]
    editor.currentFile = editor.tabs[0]
    await flushPromises()
    const button = pane('pinned').get('.section-pin-current')
    button.element.focus()
    await button.trigger('keydown', { key: 'Enter' })
    missingPaths.push(path)
    emitNative('mt::watch::event', { subscriptionId: 'folder', kind: 'remove', paths: [path] })
    await flushPromises()

    expect(pane('pinned').find('.section-pin-current').exists()).toBe(false)
    expect(document.activeElement).toBe(pane('pinned').get('h2').element)
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it('moves focus to the first committed pin when another window pins a different file', async () => {
    pinnedList = []
    await mountSections('pinned')
    const editor = useEditorStore()
    editor.tabs = [{ id: 'first', filename: 'first.md', pathname: '/tmp/first.md' }]
    editor.currentFile = editor.tabs[0]
    await flushPromises()
    pane('pinned').get('.section-pin-current').element.focus()

    const remotePin = '/tmp/remote.md'
    pinnedList = [remotePin]
    await usePinnedStore().LOAD_PINNED_FILES()
    await flushPromises()

    expect(pane('pinned').find('.section-pin-current').exists()).toBe(false)
    expect(document.activeElement).toBe(row(remotePin, 'pinned').get('.section-open').element)
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it('marks only the Recent row whose open document has unsaved edits', async () => {
    await mountSections()
    const editor = useEditorStore()
    editor.tabs = [
      { id: 'draft', pathname: '/tmp/z-newest.md', isSaved: false },
      { id: 'saved', pathname: '/tmp/y-second.md', isSaved: true }
    ]
    await wrapper.vm.$nextTick()

    expect(row('/tmp/z-newest.md').get('.section-dirty').attributes('aria-hidden')).toBe('true')
    expect(row('/tmp/z-newest.md').get('.section-open').attributes('aria-description')).toContain('Unsaved changes')
    expect(row('/tmp/y-second.md').find('.section-dirty').exists()).toBe(false)

    editor.tabs[0].isSaved = true
    await wrapper.vm.$nextTick()

    expect(row('/tmp/z-newest.md').find('.section-dirty').exists()).toBe(false)
    expect(names()).toEqual(['z-newest.md', 'y-second.md'])
  })

  it('groups by local day, retains MRU order and exposes duplicate paths and localized times', async () => {
    recentList = [
      dated('/tmp/missing-date.md'),
      dated('/tmp/a/basename.md', YESTERDAY),
      dated('/tmp/b/basename.md', TODAY),
      dated('/tmp/a/basename.md', TODAY),
      dated('/tmp/first-today.md', TODAY - 1000),
      dated('/tmp/older.md', OLDER),
      dated('/tmp/invalid.md', Infinity),
      null,
      dated('', TODAY)
    ]
    await mountSections()
    expect(pane().findAll('.section-day-toggle').map((button) => button.text())).toEqual([
      'Today', 'Yesterday', 'Nov 20, 2026', 'Unknown date'
    ])
    expect(names()).toEqual(['basename.md', 'first-today.md', 'basename.md', 'older.md', 'missing-date.md', 'invalid.md'])
    const duplicate = row('/tmp/b/basename.md')
    expect(duplicate.get('.section-open').attributes('aria-label')).toBe('/tmp/b/basename.md')
    expect(duplicate.get('.section-open').attributes('aria-description')).toContain('November 24, 2026')
    expect(duplicate.get('.section-subtitle').text()).toBe('/tmp/b')
    expect(duplicate.get('time').attributes('datetime')).toBe(new Date(TODAY).toISOString())
  })

  it('folds day groups and keeps Clear reachable with every group folded', async () => {
    await mountSections()
    for (const button of pane().findAll('.section-day-toggle')) {
      await button.trigger('click')
      expect(button.attributes('aria-expanded')).toBe('false')
    }
    expect(pane().findAll('.section-file').every((file) => !file.isVisible())).toBe(true)
    await wrapper.setProps({ activePane: 'pinned' })
    await wrapper.setProps({ activePane: 'recent' })
    await flushPromises()
    expect(pane().findAll('.section-day-toggle').every((button) => button.attributes('aria-expanded') === 'false')).toBe(true)
    const firstDay = pane().findAll('.section-day-toggle')[0]
    await firstDay.trigger('click')
    expect(firstDay.attributes('aria-expanded')).toBe('true')
    expect(row('/tmp/z-newest.md').isVisible()).toBe(true)
    await firstDay.trigger('click')
    expect(firstDay.attributes('aria-expanded')).toBe('false')

    const clear = pane().get('.section-action')
    clear.element.focus()
    await clear.trigger('click')
    await flushPromises()
    expect(names()).toEqual([])
    expect(pane().get('.section-empty').text()).toContain('History is empty')
    const panel = pane()
    expect(panel.get('.section-empty p').text()).toBe(english.sideBar.panes.historyEmptyHint)
    expect(panel.attributes('aria-description')).toBe(english.sideBar.panes.historyDates)
    expect(panel.attributes('tabindex')).toBe('0')
    expect(document.activeElement).toBe(panel.get('h2').element)
  })

  it('caps distinct paths and keeps missing and inaccessible files distinct', async () => {
    recentList = Array.from({ length: 14 }, (_, i) => dated(`/tmp/f${i}.md`))
    missingPaths = ['/tmp/f1.md']
    unavailablePaths = ['/tmp/f2.md']
    await mountSections()
    expect(names()).toHaveLength(10)
    const missing = row('/tmp/f1.md')
    const unavailable = row('/tmp/f2.md')
    expect(missing.classes()).toContain('missing')
    expect(missing.get('.section-open').attributes('aria-disabled')).toBe('true')
    expect(unavailable.classes()).not.toContain('missing')
    expect(unavailable.get('.section-open').attributes('aria-description')).toContain('File availability')
    await missing.get('.section-open').trigger('click')
    expect(openRequests()).toEqual([])
    await unavailable.get('.section-open').trigger('click')
    await flushPromises()
    expect(openRequests()).toContainEqual(['mt::open-file', '/tmp/f2.md', { source: 'recent' }])
  })

  it('uses the structured stat code when an inaccessible path contains missing-file words', async () => {
    const deniedPath = '/tmp/No such file/notes.md'
    const missingPath = '/tmp/gone.md'
    recentList = [dated(deniedPath), dated(missingPath)]
    invoke.mockImplementation((command, args) => {
      if (command !== 'mt_fs_stat') return invokeFixture(command, args)
      if (args.path === deniedPath) {
        throw { code: 'MT_FS_PATH_DENIED', message: `path traversal: ${deniedPath} resolves outside sandbox /workspace` }
      }
      throw { code: 'MT_FS_NOT_FOUND', message: 'File was removed' }
    })
    await mountSections()

    const denied = row(deniedPath).get('.section-open')
    expect(denied.attributes('aria-disabled')).toBeUndefined()
    expect(denied.attributes('aria-description')).toContain('File availability')
    expect(row(missingPath).get('.section-open').attributes('aria-disabled')).toBe('true')
    await denied.trigger('click')
    await flushPromises()
    expect(openRequests()).toContainEqual(['mt::open-file', deniedPath, { source: 'recent' }])
  })

  it.each([
    ['MT_FS_NOT_FOUND: file not found', true],
    [new Error('No such file or directory'), true],
    [new Error('Permission denied'), false]
  ])('classifies an unstructured stat rejection (%s)', async (error, missing) => {
    const path = '/tmp/document.md'
    recentList = [dated(path)]
    invoke.mockImplementation((command, args) => {
      if (command === 'mt_fs_stat') throw error
      return invokeFixture(command, args)
    })
    await mountSections()
    const open = row(path).get('.section-open')

    expect(open.attributes('aria-disabled')).toBe(missing ? 'true' : undefined)
    await open.trigger('click')
    await flushPromises()
    if (missing) {
      expect(openRequests()).toEqual([])
    } else {
      expect(open.attributes('aria-description')).toContain('File availability')
      expect(openRequests()).toContainEqual(['mt::open-file', path, { source: 'recent' }])
    }
  })

  it.each([
    ['recent', '/tmp/y-second.md'],
    ['pinned', '/tmp/pin-a.md']
  ])('shows the file-open notice when the native open refuses a %s row', async (pane, path) => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    window.electron.ipcRenderer.invoke.mockRejectedValueOnce('MT_DOCUMENT_PATH_DENIED')
    await mountSections(pane)
    await row(path, pane).get('.section-open').trigger('click')
    await flushPromises()
    expect(openRequests()).toEqual([['mt::open-file', path, { source: pane }]])
    expect(notice.notify).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
      severity: 'error',
      title: english.workspace.fileOpenFailedTitle,
      message: english.fileFormat.errors.accessDenied
    }))
    warn.mockRestore()
  })

  it('keeps a pin unavailable when its path is a directory and recovers when the file returns', async () => {
    const path = '/tmp/pin-a.md'
    let isFile = false
    invoke.mockImplementation((command, args) => (
      command === 'mt_fs_stat' && args.path === path ? { isFile } : invokeFixture(command, args)
    ))
    await mountSections('pinned')
    expect(statReads().filter(([, args]) => args.path === path)).toHaveLength(1)
    const open = row(path, 'pinned').get('.section-open')
    expect(open.attributes('aria-disabled')).toBe('true')
    await open.trigger('click')
    expect(openRequests()).toEqual([])

    isFile = true
    emitNative('mt::watch::event', { subscriptionId: 'folder', kind: 'access', paths: [path] })
    await flushPromises()
    expect(statReads().filter(([, args]) => args.path === path)).toHaveLength(1)
    expect(open.attributes('aria-disabled')).toBe('true')
    emitNative('mt::watch::event', { subscriptionId: 'folder', kind: 'create', paths: [path] })
    await flushPromises()

    expect(statReads().filter(([, args]) => args.path === path)).toHaveLength(2)
    expect(open.attributes('aria-disabled')).toBeUndefined()
    await open.trigger('click')
    await flushPromises()
    expect(openRequests()).toContainEqual(['mt::open-file', path, { source: 'pinned' }])
  })

  it('remembers a removed pinned path while its pane is hidden', async () => {
    const path = '/tmp/pin-a.md'
    missingPaths.push(path)
    await mountSections('files')
    emitNative('mt::watch::event', { subscriptionId: 'folder', kind: 'remove', paths: [path] })
    await flushPromises()
    expect(usePinnedStore().isKnownMissing(path)).toBe(true)
    expect(statReads()).toHaveLength(0)

    await wrapper.setProps({ activePane: 'pinned' })
    await flushPromises()
    expect(row(path, 'pinned').get('.section-open').attributes('aria-disabled')).toBe('true')
    missingPaths = missingPaths.filter((missing) => missing !== path)
    emitNative('mt::watch::event', { subscriptionId: 'folder', kind: 'create', paths: [path] })
    await flushPromises()
    expect(row(path, 'pinned').get('.section-open').attributes('aria-disabled')).toBeUndefined()
    expect(usePinnedStore().isKnownMissing(path)).toBe(false)
  })

  it('keeps focus in Recent when another editor changes the hidden pinned list', async () => {
    await mountSections()
    const recent = row('/tmp/z-newest.md').get('.section-open').element
    recent.focus()
    pinnedList = ['/tmp/remote-pin.md']
    await usePinnedStore().LOAD_PINNED_FILES()
    await flushPromises()

    expect(document.activeElement).toBe(recent)

    await wrapper.setProps({ activePane: 'pinned' })
    await flushPromises()

    expect(names('pinned')).toEqual(['remote-pin.md'])
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it('blocks opening a visible Recent row as soon as its removal arrives', async () => {
    const path = '/tmp/z-newest.md'
    await mountSections()
    const open = row(path).get('.section-open')
    expect(open.attributes('aria-disabled')).toBeUndefined()

    let finishStat
    const pendingStat = new Promise((resolve) => { finishStat = resolve })
    invoke.mockImplementation((command, args) => (
      command === 'mt_fs_stat' && args.path === path ? pendingStat : invokeFixture(command, args)
    ))
    emitNative('mt::watch::event', { subscriptionId: 'folder', kind: 'remove', paths: [path] })
    await flushPromises()

    try {
      expect(open.attributes('aria-disabled')).toBe('true')
      await open.trigger('click')
      expect(openRequests()).toEqual([])
    } finally {
      finishStat({ isFile: true })
      await flushPromises()
    }
    expect(open.attributes('aria-disabled')).toBeUndefined()
  })

  it.each([false, true])('rejects a pre-blur stat after refocus (previously missing: %s)', async (previouslyMissing) => {
    const path = '/tmp/pin-a.md'
    pinnedList = [path]
    if (previouslyMissing) missingPaths.push(path)
    await mountSections('pinned')
    const open = row(path, 'pinned').get('.section-open')
    const initialState = previouslyMissing ? 'true' : undefined
    expect(open.attributes('aria-disabled')).toBe(initialState)
    expect(usePinnedStore().isKnownMissing(path)).toBe(previouslyMissing)

    const pending = []
    invoke.mockImplementation((command, args) => {
      if (command === 'mt_fs_stat') {
        return new Promise((resolve, reject) => pending.push({ resolve, reject }))
      }
      return invokeFixture(command, args)
    })
    emitNative('mt::watch::event', { subscriptionId: 'folder', kind: 'modify', paths: [path] })
    await flushPromises()
    expect(pending).toHaveLength(1)

    window.dispatchEvent(new Event('blur'))
    await flushPromises()
    expect(pending).toHaveLength(1)
    window.dispatchEvent(new Event('focus'))
    await flushPromises()

    if (previouslyMissing) pending[0].resolve({ isFile: true })
    else pending[0].reject(NOT_FOUND)
    await flushPromises()
    expect(usePinnedStore().isKnownMissing(path)).toBe(previouslyMissing)
    expect(pending).toHaveLength(2)

    if (previouslyMissing) pending[1].resolve({ isFile: true })
    else pending[1].reject(NOT_FOUND)
    await flushPromises()
    expect(usePinnedStore().isKnownMissing(path)).toBe(!previouslyMissing)
    expect(open.attributes('aria-disabled')).toBe(previouslyMissing ? undefined : 'true')

    window.dispatchEvent(new Event('blur'))
    window.dispatchEvent(new Event('focus'))
    await flushPromises()
    expect(pending).toHaveLength(2)
  })

  it('rechecks a row that is folded and unfolded before its old stat returns', async () => {
    const path = '/tmp/z-newest.md'
    recentList = [dated(path, TODAY)]
    const pending = []
    invoke.mockImplementation((command, args) => {
      if (command === 'mt_fs_stat') {
        return new Promise((resolve, reject) => pending.push({ resolve, reject }))
      }
      return invokeFixture(command, args)
    })
    await mountSections()
    const day = pane().get('.section-day-toggle')
    const open = row(path).get('.section-open')
    await day.trigger('click')
    expect(open.isVisible()).toBe(false)
    await flushPromises()
    expect(pending).toHaveLength(1)
    await day.trigger('click')
    expect(open.isVisible()).toBe(true)
    await flushPromises()

    pending[0].reject(NOT_FOUND)
    await flushPromises()
    expect(open.attributes('aria-disabled')).toBeUndefined()
    expect(usePinnedStore().isKnownMissing(path)).toBe(false)
    expect(pending).toHaveLength(2)

    pending[1].resolve({ isFile: true })
    await flushPromises()
    expect(open.attributes('aria-disabled')).toBeUndefined()
    await day.trigger('click')
    await day.trigger('click')
    await flushPromises()
    expect(pending).toHaveLength(2)
  })

  it('rechecks a visible pin after a successful document open supersedes its pending stat', async () => {
    const path = '/tmp/pin-a.md'
    let rejectOldStat
    const oldStat = new Promise((_, reject) => { rejectOldStat = reject })
    invoke.mockImplementation((command, args) => {
      if (command !== 'mt_fs_stat' || args.path !== path) return invokeFixture(command, args)
      const reads = statReads().filter(([, options]) => options.path === path)
      return reads.length === 1 ? oldStat : Promise.reject(NOT_FOUND)
    })

    await mountSections('pinned')
    expect(statReads().filter(([, args]) => args.path === path)).toHaveLength(1)
    // A successful file open publishes this availability update through the pin store.
    usePinnedStore().SET_PATH_AVAILABILITY(path, 'present')
    rejectOldStat(NOT_FOUND)
    await flushPromises()
    expect(row(path, 'pinned').get('.section-open').attributes('aria-disabled')).toBeUndefined()
    expect(usePinnedStore().isKnownMissing(path)).toBe(false)

    await wrapper.setProps({ activePane: 'files' })
    await wrapper.setProps({ activePane: 'pinned' })
    await flushPromises()
    expect(statReads().filter(([, args]) => args.path === path)).toHaveLength(2)
    expect(row(path, 'pinned').get('.section-open').attributes('aria-disabled')).toBe('true')
    expect(usePinnedStore().isKnownMissing(path)).toBe(true)
  })

  it('does not start a queued stat for a pin removed as a previous slot opens', async () => {
    const paths = Array.from({ length: 5 }, (_, index) => `/tmp/queued-${index}.md`)
    pinnedList = [...paths]
    await mountSections('files')

    const pinned = usePinnedStore()
    const active = new Map()
    const check = vi.spyOn(pinned, 'CHECK_PATH_AVAILABILITY').mockImplementation((path) => {
      const result = Promise.withResolvers()
      active.set(path, result)
      return result.promise
    })
    try {
      await wrapper.setProps({ activePane: 'pinned' })
      await flushPromises()
      expect(check.mock.calls.map(([path]) => path)).toEqual(paths.slice(0, 4))

      active.get(paths[0]).resolve('present')
      pinned.pinnedFiles = paths.slice(0, 4)
      await flushPromises()

      expect(check.mock.calls.map(([path]) => path)).toEqual(paths.slice(0, 4))
      expect(names('pinned')).toEqual(['queued-0.md', 'queued-1.md', 'queued-2.md', 'queued-3.md'])
    } finally {
      for (const { resolve } of active.values()) resolve('present')
      await flushPromises()
      check.mockRestore()
    }
  })

  it('checks preloaded pins only when visible and starts at most four stats at once', async () => {
    pinnedList = Array.from({ length: 6 }, (_, index) => `/tmp/pin-${index}.md`)
    const pending = new Map()
    invoke.mockImplementation((command, args) => {
      if (command === 'mt_fs_stat') return new Promise((resolve) => pending.set(args.path, resolve))
      return invokeFixture(command, args)
    })
    await mountSections('files')
    expect(statReads()).toHaveLength(0)
    await wrapper.setProps({ activePane: 'pinned' })
    await flushPromises()
    expect([...pending.keys()]).toEqual(pinnedList.slice(0, 4))

    pending.get(pinnedList[0])({ isFile: true })
    await flushPromises()
    expect([...pending.keys()]).toEqual(pinnedList.slice(0, 5))
    await wrapper.setProps({ activePane: 'files' })
    for (const resolve of pending.values()) resolve({ isFile: true })
    await flushPromises()
    expect(statReads()).toHaveLength(5)
  })

  it('rejects a remotely removed pressed or keyboard target before applying the queued snapshot', async () => {
    await mountSections()
    const old = row('/tmp/z-newest.md').get('.section-open')
    old.element.focus()
    await pane().trigger('pointerenter')
    old.element.dispatchEvent(new MouseEvent('pointerdown', { button: 0, bubbles: true }))
    await notifyHistory([dated('/tmp/new.md', TODAY)])
    expect(names()).toEqual(['z-newest.md', 'y-second.md'])
    old.element.dispatchEvent(new MouseEvent('click', { detail: 1, bubbles: true }))
    await old.trigger('click')
    await pane().trigger('pointerleave')
    expect(names()).toEqual(['z-newest.md', 'y-second.md'])
    old.element.blur()
    await flushPromises()
    expect(openRequests()).toEqual([])
    expect(names()).toEqual(['new.md'])
    expect(recentReads()).toHaveLength(3)
  })

  it.each([
    ['secondary mouse button', { button: 2, isPrimary: true }],
    ['secondary touch', { button: 0, isPrimary: false }]
  ])('refuses a Recent pointer activation from %s', async (_, flags) => {
    await mountSections()
    const open = row('/tmp/z-newest.md').get('.section-open').element
    const press = new MouseEvent('pointerdown', { button: flags.button, bubbles: true })
    Object.defineProperty(press, 'isPrimary', { value: flags.isPrimary })
    open.dispatchEvent(press)
    open.dispatchEvent(new MouseEvent('click', { detail: 1, bubbles: true }))
    await flushPromises()

    expect(recentReads()).toHaveLength(1)
    expect(openRequests()).toEqual([])
    open.dispatchEvent(new MouseEvent('click', { detail: 0, bubbles: true }))
    await flushPromises()
    expect(openRequests()).toContainEqual(['mt::open-file', '/tmp/z-newest.md', { source: 'recent' }])
  })

  it('validates against committed history even when a native notification is still in transit', async () => {
    await mountSections()
    const removed = row('/tmp/z-newest.md').get('.section-open')
    removed.element.focus()
    removed.element.dispatchEvent(new MouseEvent('pointerdown', { button: 0, bubbles: true }))
    recentList = [dated('/tmp/y-second.md')]
    removed.element.dispatchEvent(new MouseEvent('click', { detail: 1, bubbles: true }))
    await flushPromises()
    expect(openRequests()).toEqual([])
    expect(names()).toEqual(['z-newest.md', 'y-second.md'])
    removed.element.blur()
    await flushPromises()
    expect(names()).toEqual(['y-second.md'])
  })

  it('removes only the Recent entry whose remove control received the pointer press', async () => {
    await mountSections()
    const newest = row('/tmp/z-newest.md').get('.section-remove').element
    const second = row('/tmp/y-second.md').get('.section-remove').element
    const press = target => target.dispatchEvent(new MouseEvent('pointerdown', { button: 0, bubbles: true }))
    const release = target => target.dispatchEvent(new MouseEvent('click', { button: 0, detail: 1, bubbles: true }))

    press(newest)
    release(second)
    await flushPromises()
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_recent_remove')).toHaveLength(0)

    press(second)
    release(second)
    await flushPromises()
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_recent_remove'))
      .toEqual([['mt_recent_remove', { path: '/tmp/y-second.md' }]])
    expect(names()).toEqual(['z-newest.md'])
  })

  it('keeps the day label while focused, then updates at local midnight without reading history again', async () => {
    vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] })
    vi.setSystemTime(new Date(2026, 10, 24, 23, 59, 59))
    await mountSections()
    const label = pane().get('.section-day-toggle')
    label.element.focus()
    expect(label.text()).toBe('Today')
    await vi.advanceTimersByTimeAsync(1000)
    expect(label.text()).toBe('Today')
    label.element.blur()
    await flushPromises()
    expect(pane().get('.section-day-toggle').text()).toBe('Yesterday')
    expect(recentReads()).toHaveLength(1)
  })

  it('cancels a gesture on blur and reconciles once before accepting a fresh activation', async () => {
    await mountSections()
    const rowButton = row('/tmp/z-newest.md').get('.section-open')
    rowButton.element.focus()
    rowButton.element.dispatchEvent(new MouseEvent('pointerdown', { button: 0, bubbles: true }))
    window.dispatchEvent(new Event('blur'))
    recentList = [dated('/tmp/new.md')]
    emitNative('mt::recent::changed')
    await flushPromises()
    expect(recentReads()).toHaveLength(1)
    window.dispatchEvent(new Event('focus'))
    rowButton.element.dispatchEvent(new MouseEvent('click', { detail: 1, bubbles: true }))
    await flushPromises()
    expect(names()).toEqual(['new.md'])
    expect(recentReads()).toHaveLength(2)
    expect(openRequests()).toEqual([])
    await row('/tmp/new.md').get('.section-open').trigger('click')
    await flushPromises()
    expect(openRequests()).toHaveLength(1)
  })

  it('preserves the focused path and action when it moves to another day on return', async () => {
    await mountSections()
    const previous = row('/tmp/y-second.md').get('.section-remove')
    previous.element.focus()
    window.dispatchEvent(new Event('blur'))
    recentList = [dated('/tmp/y-second.md', TODAY), dated('/tmp/z-newest.md', TODAY)]
    emitNative('mt::recent::changed')
    window.dispatchEvent(new Event('focus'))
    await flushPromises()
    const current = row('/tmp/y-second.md').get('.section-remove')
    expect(current.element).not.toBe(previous.element)
    expect(document.activeElement).toBe(current.element)
  })

  it('applies a local removal over a queued reorder and focuses the next row without moving it', async () => {
    recentList = [dated('/tmp/a.md'), dated('/tmp/b.md'), dated('/tmp/c.md')]
    await mountSections()
    const remove = row('/tmp/b.md').get('.section-remove')
    remove.element.focus()
    await notifyHistory([dated('/tmp/new.md', TODAY), dated('/tmp/c.md'), dated('/tmp/b.md'), dated('/tmp/a.md')])
    await remove.trigger('click')
    await flushPromises()
    expect(names()).toEqual(['a.md', 'c.md'])
    expect(document.activeElement).toBe(row('/tmp/c.md').get('.section-open').element)
    document.activeElement.blur()
    await flushPromises()
    expect(names()).toEqual(['new.md', 'c.md', 'a.md'])
  })

  it('leaves committed rows visible on write failure and offers retry', async () => {
    await mountSections()
    failRecentWrite = true
    await pane().get('.section-action').trigger('click')
    await flushPromises()
    expect(names()).toEqual(['z-newest.md', 'y-second.md'])
    expect(pane().get('[role="status"]').text()).toContain('Could not update recent files')
    failRecentWrite = false
    await pane().get('.section-message button').trigger('click')
    await flushPromises()
    expect(names()).toEqual([])
    expect(pane().get('.section-empty').text()).toContain('History is empty')
  })

  it('does not finish opening a Recent entry after its pane changes during validation', async () => {
    await mountSections()
    let finishRead
    invoke.mockImplementationOnce(() => new Promise((resolve) => { finishRead = resolve }))
    await row('/tmp/z-newest.md').get('.section-open').trigger('click')
    await flushPromises()
    expect(finishRead).toBeTypeOf('function')
    await wrapper.setProps({ activePane: 'pinned' })
    finishRead([dated('/tmp/z-newest.md', TODAY)])
    await flushPromises()

    expect(openRequests()).toEqual([])
    expect(pane('pinned').isVisible()).toBe(true)
  })

  it('discards an obsolete read error after the native history changes', async () => {
    await mountSections()
    let rejectStale
    invoke.mockImplementationOnce(() => new Promise((resolve, reject) => { rejectStale = reject }))
    emitNative('mt::recent::changed')
    await flushPromises()
    expect(rejectStale).toBeTypeOf('function')

    let finishReplacement
    invoke.mockImplementationOnce(() => new Promise((resolve) => { finishReplacement = resolve }))
    emitNative('mt::recent::changed')
    rejectStale(new Error('Obsolete read error'))
    await flushPromises()
    expect(finishReplacement).toBeTypeOf('function')
    expect(pane().find('[role="status"]').exists()).toBe(false)
    expect(names()).toEqual(['z-newest.md', 'y-second.md'])

    finishReplacement([dated('/tmp/latest.md', TODAY)])
    await flushPromises()
    expect(recentReads()).toHaveLength(3)
    expect(names()).toEqual(['latest.md'])
    expect(pane().find('[role="status"]').exists()).toBe(false)
  })

  it('ignores competing Recent actions while a removal is still pending', async () => {
    await mountSections()
    const removed = '/tmp/z-newest.md'
    const survivor = '/tmp/y-second.md'
    let finishRemoval
    invoke.mockImplementation((command, args) => {
      if (command === 'mt_recent_remove') {
        return new Promise((resolve) => { finishRemoval = resolve })
      }
      return invokeFixture(command, args)
    })
    await row(removed).get('.section-remove').trigger('click')
    await flushPromises()
    expect(finishRemoval).toBeTypeOf('function')
    expect(row(survivor).get('.section-remove').attributes('aria-disabled')).toBe('true')
    const reads = recentReads().length
    await row(survivor).get('.section-open').trigger('click')
    await row(survivor).get('.section-remove').trigger('click')
    expect(recentReads()).toHaveLength(reads)
    expect(openRequests()).toEqual([])
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_recent_remove')).toHaveLength(1)

    recentList = [dated(survivor)]
    finishRemoval(0)
    await flushPromises()
    expect(names()).toEqual(['y-second.md'])
    expect(row(survivor).get('.section-remove').attributes('aria-disabled')).toBeUndefined()
  })

  it('ignores a queued Clear recent click after its window lost focus', async () => {
    await mountSections()
    const clear = pane().get('.section-action')
    window.dispatchEvent(new Event('blur'))
    clear.element.click()
    await flushPromises()

    expect(names()).toEqual(['z-newest.md', 'y-second.md'])
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_recent_clear')).toHaveLength(0)
  })

  it('leaves focus alone when remote pin removal lands in an inactive window', async () => {
    await mountSections('pinned')
    row('/tmp/pin-a.md', 'pinned').get('.section-open').element.focus()

    window.dispatchEvent(new Event('blur'))
    usePinnedStore().pinnedFiles = ['/tmp/pin-b.md']
    await flushPromises()

    expect(names('pinned')).toEqual(['pin-b.md'])
    expect(document.activeElement).toBe(document.body)
    expect(row('/tmp/pin-b.md', 'pinned').get('.section-open').element).not.toBe(document.activeElement)
  })

  it('reconciles a removal that finishes after leaving Recent without stealing focus', async () => {
    await mountSections()
    const removed = '/tmp/z-newest.md'
    let finishRemoval
    invoke.mockImplementation((command, args) => {
      if (command === 'mt_recent_remove') {
        return new Promise((resolve) => { finishRemoval = resolve })
      }
      return invokeFixture(command, args)
    })
    const remove = row(removed).get('.section-remove')
    remove.element.focus()
    await remove.trigger('click')
    await flushPromises()
    expect(finishRemoval).toBeTypeOf('function')
    await wrapper.setProps({ activePane: 'pinned' })
    const pinnedHeading = pane('pinned').get('h2').element
    pinnedHeading.focus()
    const reads = recentReads().length

    recentList = [dated('/tmp/y-second.md')]
    finishRemoval(0)
    await flushPromises()
    expect(document.activeElement).toBe(pinnedHeading)
    expect(recentReads()).toHaveLength(reads)

    await wrapper.setProps({ activePane: 'recent' })
    await flushPromises()
    expect(recentReads()).toHaveLength(reads + 1)
    expect(names()).toEqual(['y-second.md'])
  })

  it('reconciles a no-op removal after another window deletes the same entry', async () => {
    await mountSections()
    const removed = '/tmp/z-newest.md'
    invoke.mockImplementation((command, args) => {
      if (command === 'mt_recent_remove') {
        recentList = recentList.filter(({ path }) => path !== args.path)
        return null
      }
      return invokeFixture(command, args)
    })
    await row(removed).get('.section-remove').trigger('click')
    await flushPromises()

    expect(invoke).toHaveBeenCalledWith('mt_recent_remove', { path: removed })
    expect(recentReads()).toHaveLength(3)
    expect(names()).toEqual(['y-second.md'])
    expect(pane().find('[role="status"]').exists()).toBe(false)
  })

  it('clears a failed removal when the retry finds the entry already gone', async () => {
    await mountSections()
    const entry = '/tmp/z-newest.md'
    failRecentWrite = true
    await row(entry).get('.section-remove').trigger('click')
    await flushPromises()
    const retry = pane().get('.section-message button')
    retry.element.focus()

    failRecentWrite = false
    await notifyHistory([dated('/tmp/y-second.md')])
    await retry.trigger('click')
    await flushPromises()

    expect(invoke.mock.calls.filter(([command]) => command === 'mt_recent_remove')).toHaveLength(1)
    expect(pane().find('.section-message button').exists()).toBe(false)
    const heading = pane().get('h2').element
    expect(document.activeElement).toBe(heading)
    expect(names()).toEqual(['z-newest.md', 'y-second.md'])
    heading.blur()
    await flushPromises()
    expect(names()).toEqual(['y-second.md'])
  })

  it('distinguishes a read failure from empty history and retries', async () => {
    failRead = true
    await mountSections()
    expect(pane().find('.section-empty').exists()).toBe(false)
    expect(pane().get('[role="status"]').text()).toContain('Could not load recent files')
    failRead = false
    await pane().get('.section-message button').trigger('click')
    await flushPromises()
    expect(names()).toEqual(['z-newest.md', 'y-second.md'])
  })

  it('discards an invalidated read, coalesces a notification burst and does no work on idle pointer movement', async () => {
    await mountSections()
    let resolveStale
    invoke.mockImplementationOnce(() => new Promise((resolve) => { resolveStale = resolve }))
    emitNative('mt::recent::changed')
    await flushPromises()
    recentList = [dated('/tmp/latest.md')]
    for (let i = 0; i < 15; i++) emitNative('mt::recent::changed')
    resolveStale([dated('/tmp/stale.md')])
    await flushPromises()
    expect(names()).toEqual(['latest.md'])
    expect(recentReads()).toHaveLength(3)
    expect(statReads().some(([, args]) => args.path === '/tmp/stale.md')).toBe(false)
    const calls = invoke.mock.calls.length
    for (let i = 0; i < 100; i++) await pane().trigger('pointermove')
    await pane().trigger('pointerleave')
    expect(invoke.mock.calls).toHaveLength(calls)
  })

  it('pauses work while hidden and shares the four-call stat budget between panes', async () => {
    recentList = Array.from({ length: 10 }, (_, i) => dated(`/tmp/f${i}.md`))
    const active = new Map()
    invoke.mockImplementation((command, args) => {
      if (command === 'mt_fs_stat') return new Promise((resolve) => active.set(args.path, resolve))
      return invokeFixture(command, args)
    })
    await mountSections('files')
    expect(recentReads()).toHaveLength(0)
    expect(statReads()).toHaveLength(0)
    await wrapper.setProps({ activePane: 'recent' })
    await flushPromises()
    expect(statReads()).toHaveLength(4)
    await wrapper.setProps({ activePane: 'pinned' })
    await flushPromises()
    expect(statReads()).toHaveLength(4)
    active.get('/tmp/f0.md')({})
    await flushPromises()
    expect(statReads()).toHaveLength(5)
    expect(statReads().at(-1)[1].path).toBe('/tmp/pin-a.md')
    await wrapper.setProps({ activePane: 'files' })
    for (const resolve of active.values()) resolve({})
    for (let i = 0; i < 15; i++) emitNative('mt::recent::changed')
    await flushPromises()
    expect(recentReads()).toHaveLength(1)
    expect(statReads()).toHaveLength(5)
  })

  it('moves pins by captured destination and focuses the next action trigger after an unpin', async () => {
    await mountSections('pinned')
    const first = row('/tmp/pin-a.md', 'pinned').get('.section-row-actions')
    await first.trigger('click')
    expect(pane('pinned').get('[role="menu"]').findAll('button').map((button) => button.element.disabled)).toEqual([true, false, false])
    const [, down] = pane('pinned').get('[role="menu"]').findAll('button')
    expect(document.activeElement).toBe(down.element)
    await down.trigger('click')
    await flushPromises()
    expect(names('pinned')).toEqual(['pin-b.md', 'pin-a.md', 'pin-gone.md'])
    expect(invoke).toHaveBeenCalledWith('mt_prefs_mutate_pin', {
      intent: { kind: 'move', path: '/tmp/pin-a.md', destination: '/tmp/pin-b.md', position: 'after' }
    })

    await first.trigger('click')
    await pane('pinned').get('[role="menu"]').findAll('button')[2].trigger('click')
    await flushPromises()
    expect(names('pinned')).toEqual(['pin-b.md', 'pin-gone.md'])
    expect(document.activeElement).toBe(row('/tmp/pin-gone.md', 'pinned').get('.section-row-actions').element)
  })

  it('activates the existing dirty editor tab without reopening its pinned file', async () => {
    await mountSections('pinned')
    const editor = useEditorStore()
    editor.tabs = [
      { id: 'draft', pathname: '/tmp/pin-a.md', isSaved: false, markdown: '# Current draft' },
      { id: 'other', pathname: '/tmp/pin-b.md', isSaved: true }
    ]
    editor.currentFile = editor.tabs[1]
    const update = vi.spyOn(editor, 'UPDATE_CURRENT_FILE').mockImplementation((tab) => { editor.currentFile = tab })
    try {
      await flushPromises()
      const open = row('/tmp/pin-a.md', 'pinned').get('.section-open')
      expect(open.attributes('aria-description')).toContain('Unsaved changes')
      await open.trigger('click')
      await open.trigger('click')

      expect(update).toHaveBeenCalledOnce()
      expect(editor.currentFile).toMatchObject({ id: 'draft', markdown: '# Current draft', isSaved: false })
      expect(open.attributes('aria-current')).toBe('true')
      expect(openRequests()).toEqual([])
    } finally {
      update.mockRestore()
    }
  })

  it('dismisses an open menu after an external unpin and focuses the next row', async () => {
    await mountSections('pinned')
    await row('/tmp/pin-a.md', 'pinned').get('.section-row-actions').trigger('click')
    const menu = pane('pinned').get('[role="menu"]')
    expect(menu.element.contains(document.activeElement)).toBe(true)

    pinnedList.shift()
    await usePinnedStore().LOAD_PINNED_FILES()
    await flushPromises()

    expect(pane('pinned').find('[role="menu"]').exists()).toBe(false)
    expect(names('pinned')).toEqual(['pin-b.md', 'pin-gone.md'])
    expect(document.activeElement).toBe(row('/tmp/pin-b.md', 'pinned').get('.section-row-actions').element)
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it('keeps outside focus when an external unpin dismisses pinned actions', async () => {
    await mountSections('pinned')
    const trigger = row('/tmp/pin-b.md', 'pinned').get('.section-row-actions')
    const outside = row('/tmp/pin-gone.md', 'pinned').get('.section-open')
    await trigger.trigger('click')
    outside.element.focus()

    pinnedList.shift()
    await usePinnedStore().LOAD_PINNED_FILES()
    await flushPromises()

    expect(pane('pinned').find('[role="menu"]').exists()).toBe(false)
    expect(document.activeElement).toBe(outside.element)
    expect(names('pinned')).toEqual(['pin-b.md', 'pin-gone.md'])
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it('ignores a stale menu trigger when another window has already unpinned its row', async () => {
    await mountSections('pinned')
    const trigger = row('/tmp/pin-a.md', 'pinned').get('.section-row-actions')
    const pins = usePinnedStore()
    pins.pinnedFiles = pins.pinnedFiles.slice(1)
    trigger.element.click()
    await flushPromises()

    expect(pane('pinned').find('[role="menu"]').exists()).toBe(false)
    expect(names('pinned')).toEqual(['pin-b.md', 'pin-gone.md'])
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it.each([0, 1])('dismisses pinned actions when captured neighbor %i is unpinned', async (actionIndex) => {
    await mountSections('pinned')
    const source = '/tmp/pin-b.md'
    const vanished = actionIndex === 0 ? '/tmp/pin-a.md' : '/tmp/pin-gone.md'
    const trigger = row(source, 'pinned').get('.section-row-actions')
    const panel = pane('pinned')
    await trigger.trigger('click')
    const action = panel.get('[role="menu"]').findAll('button')[actionIndex]
    await action.trigger('pointerdown')
    action.element.focus()

    pinnedList = pinnedList.filter((path) => path !== vanished)
    await usePinnedStore().LOAD_PINNED_FILES()
    await flushPromises()

    expect(panel.find('[role="menu"]').exists()).toBe(false)
    expect(document.activeElement).toBe(trigger.element)

    pinnedList.push(vanished)
    await usePinnedStore().LOAD_PINNED_FILES()
    await flushPromises()
    await action.trigger('click')

    expect(panel.find('[role="menu"]').exists()).toBe(false)
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it.each([
    ['source', '/tmp/pin-b.md'],
    ['destination', '/tmp/pin-gone.md']
  ])('ignores a move as soon as its %s disappears from committed order', async (_, vanished) => {
    await mountSections('pinned')
    await row('/tmp/pin-b.md', 'pinned').get('.section-row-actions').trigger('click')
    const moveDown = pane('pinned').get('[role="menu"]').findAll('button')[1]
    const pins = usePinnedStore()
    pins.pinnedFiles = pins.pinnedFiles.filter((path) => path !== vanished)
    moveDown.element.click()
    await flushPromises()

    expect(pane('pinned').find('[role="menu"]').exists()).toBe(false)
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it('does not route a late action from a replaced pinned menu to the new row', async () => {
    await mountSections('pinned')
    const panel = pane('pinned')
    const first = row('/tmp/pin-a.md', 'pinned').get('.section-row-actions')
    const second = row('/tmp/pin-b.md', 'pinned').get('.section-row-actions')
    await first.trigger('click')
    const staleUnpin = panel.get('[role="menu"]').findAll('button')[2]
    await second.trigger('click')
    expect(second.attributes('aria-expanded')).toBe('true')

    await staleUnpin.trigger('click')
    await flushPromises()

    expect(second.attributes('aria-expanded')).toBe('true')
    expect(names('pinned')).toEqual(['pin-a.md', 'pin-b.md', 'pin-gone.md'])
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it('focuses only the latest pinned menu when two triggers run before rendering', async () => {
    await mountSections('pinned')
    const first = row('/tmp/pin-a.md', 'pinned').get('.section-row-actions')
    const second = row('/tmp/pin-b.md', 'pinned').get('.section-row-actions')
    first.element.click()
    second.element.click()
    await flushPromises()

    expect(first.attributes('aria-expanded')).toBe('false')
    expect(second.attributes('aria-expanded')).toBe('true')
    const menu = pane('pinned').get('[role="menu"]')
    expect(document.activeElement).toBe(menu.get('button:not(:disabled)').element)
  })

  it('keeps the captured destination when another pin is inserted next to the source', async () => {
    await mountSections('pinned')
    const source = '/tmp/pin-a.md'
    const destination = '/tmp/pin-b.md'
    await row(source, 'pinned').get('.section-row-actions').trigger('click')
    pinnedList.splice(1, 0, '/tmp/new-neighbor.md')
    await usePinnedStore().LOAD_PINNED_FILES()
    await flushPromises()

    await pane('pinned').get('[role="menu"]').findAll('button')[1].trigger('click')
    await flushPromises()
    expect(invoke).toHaveBeenCalledWith('mt_prefs_mutate_pin', {
      intent: { kind: 'move', path: source, destination, position: 'after' }
    })
    expect(names('pinned')).toEqual(['new-neighbor.md', 'pin-b.md', 'pin-a.md', 'pin-gone.md'])
  })

  it('skips disabled pinned actions on the keyboard and restores the trigger on Escape', async () => {
    await mountSections('pinned')
    const trigger = row('/tmp/pin-a.md', 'pinned').get('.section-row-actions')
    await trigger.trigger('click')
    const menu = pane('pinned').get('[role="menu"]')
    const [disabled, down, unpin] = menu.findAll('button')
    expect(disabled.element.disabled).toBe(true)
    expect(document.activeElement).toBe(down.element)
    await menu.trigger('keydown', { key: 'ArrowUp' })
    expect(document.activeElement).toBe(unpin.element)
    await menu.trigger('keydown', { key: 'Home' })
    expect(document.activeElement).toBe(down.element)
    await menu.trigger('keydown', { key: 'Escape' })
    expect(pane('pinned').find('[role="menu"]').exists()).toBe(false)
    expect(document.activeElement).toBe(trigger.element)
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it('keeps the pinned action trigger focused through the Escape release', async () => {
    await mountSections('pinned')
    const trigger = row('/tmp/pin-a.md', 'pinned').get('.section-row-actions')
    const documentKeyup = vi.fn()
    document.addEventListener('keyup', documentKeyup)
    try {
      await trigger.trigger('click')
      const menu = pane('pinned').get('[role="menu"]')
      await menu.trigger('keydown', { key: 'Escape' })
      expect(document.activeElement).toBe(trigger.element)
      await trigger.trigger('keyup', { key: 'ArrowDown' })
      expect(documentKeyup).toHaveBeenCalledTimes(1)
      await trigger.trigger('keyup', { key: 'Escape' })
      expect(documentKeyup).toHaveBeenCalledTimes(1)
      expect(document.activeElement).toBe(trigger.element)
      await trigger.trigger('keyup', { key: 'Escape' })
      expect(documentKeyup).toHaveBeenCalledTimes(2)
    } finally {
      document.removeEventListener('keyup', documentKeyup)
    }
  })

  it.each(['blur', 'unmount'])('releases the pending pinned menu Escape handler on %s', async (reason) => {
    await mountSections('pinned')
    const trigger = row('/tmp/pin-a.md', 'pinned').get('.section-row-actions')
    const documentKeyup = vi.fn()
    document.addEventListener('keyup', documentKeyup)
    try {
      await trigger.trigger('click')
      await pane('pinned').get('[role="menu"]').trigger('keydown', { key: 'Escape' })
      if (reason === 'blur') window.dispatchEvent(new Event('blur'))
      else {
        wrapper.unmount()
        wrapper = null
      }
      document.body.dispatchEvent(new KeyboardEvent('keyup', { key: 'Escape', bubbles: true }))
      expect(documentKeyup).toHaveBeenCalledTimes(1)
    } finally {
      document.removeEventListener('keyup', documentKeyup)
    }
  })

  it('lets Tab leave pinned actions and keeps focus on an outside dismissal', async () => {
    await mountSections('pinned')
    const panel = pane('pinned')
    const trigger = row('/tmp/pin-b.md', 'pinned').get('.section-row-actions')
    const outside = row('/tmp/pin-a.md', 'pinned').get('.section-open')
    await trigger.trigger('click')
    const menu = panel.get('[role="menu"]')
    const [up, , unpin] = menu.findAll('button')
    expect(document.activeElement).toBe(up.element)

    await menu.trigger('keydown', { key: 'End' })
    expect(document.activeElement).toBe(unpin.element)
    const unrelatedKey = new KeyboardEvent('keydown', { key: 'q', bubbles: true, cancelable: true })
    unpin.element.dispatchEvent(unrelatedKey)
    expect(unrelatedKey.defaultPrevented).toBe(false)
    expect(document.activeElement).toBe(unpin.element)

    const tabKey = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true })
    unpin.element.dispatchEvent(tabKey)
    await flushPromises()
    expect(tabKey.defaultPrevented).toBe(false)
    expect(panel.find('[role="menu"]').exists()).toBe(false)
    expect(document.activeElement).toBe(trigger.element)

    await trigger.trigger('click')
    outside.element.focus()
    await outside.trigger('pointerdown')
    expect(panel.find('[role="menu"]').exists()).toBe(false)
    expect(document.activeElement).toBe(outside.element)
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it('opens pinned actions above an edge trigger and restores focus on a second click', async () => {
    await mountSections('pinned')
    const panel = pane('pinned')
    const trigger = row('/tmp/pin-b.md', 'pinned').get('.section-row-actions')
    vi.spyOn(trigger.element, 'getBoundingClientRect').mockReturnValue({
      right: window.innerWidth - 12, top: window.innerHeight - 20, bottom: window.innerHeight
    })
    const menuHeight = vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(60)
    try {
      await trigger.trigger('click')
      const menu = panel.get('[role="menu"]')
      expect(menu.element.style.right).toBe('12px')
      expect(menu.element.style.top).toBe(`${window.innerHeight - 80}px`)
      expect(trigger.attributes('aria-expanded')).toBe('true')

      await trigger.trigger('click')
      expect(panel.find('[role="menu"]').exists()).toBe(false)
      expect(trigger.attributes('aria-expanded')).toBe('false')
      expect(document.activeElement).toBe(trigger.element)
    } finally {
      menuHeight.mockRestore()
    }
  })

  it('dismisses pinned actions on resize and returns focus to the trigger', async () => {
    await mountSections('pinned')
    const panel = pane('pinned')
    const trigger = row('/tmp/pin-b.md', 'pinned').get('.section-row-actions')
    await trigger.trigger('click')
    expect(panel.get('[role="menu"]').element.contains(document.activeElement)).toBe(true)

    window.dispatchEvent(new Event('resize'))
    await flushPromises()

    expect(panel.find('[role="menu"]').exists()).toBe(false)
    expect(trigger.attributes('aria-expanded')).toBe('false')
    expect(document.activeElement).toBe(trigger.element)
  })

  it('dismisses pinned actions when the pane scrolls without mutating pinned files', async () => {
    await mountSections('pinned')
    const panel = pane('pinned')
    const trigger = row('/tmp/pin-b.md', 'pinned').get('.section-row-actions')
    await trigger.trigger('click')
    expect(trigger.attributes('aria-expanded')).toBe('true')

    await panel.trigger('scroll')

    expect(panel.find('[role="menu"]').exists()).toBe(false)
    expect(trigger.attributes('aria-expanded')).toBe('false')
    expect(names('pinned')).toEqual(['pin-a.md', 'pin-b.md', 'pin-gone.md'])
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
  })

  it('retries a refused pin write against the committed order', async () => {
    await mountSections('pinned')
    failPinWrite = true
    await row('/tmp/pin-a.md', 'pinned').get('.section-row-actions').trigger('click')
    await pane('pinned').get('[role="menu"]').findAll('button')[1].trigger('click')
    await flushPromises()
    expect(names('pinned')).toEqual(['pin-a.md', 'pin-b.md', 'pin-gone.md'])
    expect(pane('pinned').get('[role="status"]').isVisible()).toBe(true)
    failPinWrite = false
    await pane('pinned').get('.section-message button').trigger('click')
    await flushPromises()
    expect(names('pinned')).toEqual(['pin-b.md', 'pin-a.md', 'pin-gone.md'])
  })

  it('routes pinned drag reorder by path and destination midpoint', async () => {
    await mountSections('pinned')
    const dataTransfer = { effectAllowed: '', setData: vi.fn() }
    await row('/tmp/pin-a.md', 'pinned').trigger('dragstart', { dataTransfer })
    expect(dataTransfer.effectAllowed).toBe('move')
    await row('/tmp/pin-gone.md', 'pinned').trigger('drop', { clientY: 1 })
    await flushPromises()
    expect(names('pinned')).toEqual(['pin-b.md', 'pin-gone.md', 'pin-a.md'])
  })

  it.each([
    ['Escape', () => new KeyboardEvent('keydown', { key: 'Escape' })],
    ['pointer cancellation', () => new Event('pointercancel')],
    ['window blur', () => new Event('blur')]
  ])('ignores a delayed Pinned drop after %s', async (reason, cancel) => {
    await mountSections('pinned')
    const first = row('/tmp/pin-a.md', 'pinned')
    const last = row('/tmp/pin-gone.md', 'pinned')
    await first.trigger('dragstart')
    window.dispatchEvent(cancel())
    await last.trigger('drop', { clientY: 1 })
    await flushPromises()

    expect(names('pinned')).toEqual(['pin-a.md', 'pin-b.md', 'pin-gone.md'])
    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)

    if (reason === 'window blur') window.dispatchEvent(new Event('focus'))
    await first.trigger('dragstart')
    await last.trigger('drop', { clientY: -1 })
    await flushPromises()
    expect(invoke).toHaveBeenCalledWith('mt_prefs_mutate_pin', {
      intent: { kind: 'move', path: '/tmp/pin-a.md', destination: '/tmp/pin-gone.md', position: 'before' }
    })
    expect(names('pinned')).toEqual(['pin-b.md', 'pin-a.md', 'pin-gone.md'])
  })

  it('accepts the drop target of an owned pin drag even when dragover has no payload', async () => {
    await mountSections('pinned')
    const source = row('/tmp/pin-a.md', 'pinned')
    const target = row('/tmp/pin-gone.md', 'pinned')
    await source.trigger('dragstart')
    const over = new Event('dragover', { bubbles: true, cancelable: true })
    target.element.dispatchEvent(over)

    expect(over.defaultPrevented).toBe(true)
    await target.trigger('drop', { clientY: 1 })
    await flushPromises()

    expect(names('pinned')).toEqual(['pin-b.md', 'pin-gone.md', 'pin-a.md'])
  })

  it('does not reorder on an outside drop, dropping onto itself, or dragging an action button', async () => {
    await mountSections('pinned')
    const first = row('/tmp/pin-a.md', 'pinned')
    const second = row('/tmp/pin-b.md', 'pinned')
    const dataTransfer = { dropEffect: 'none', setData: vi.fn() }

    await second.trigger('dragover', { dataTransfer })
    await second.trigger('drop')
    expect(dataTransfer.dropEffect).toBe('none')

    await first.trigger('dragstart', { dataTransfer })
    await second.trigger('dragover', { dataTransfer })
    expect(dataTransfer.dropEffect).toBe('move')
    await first.trigger('drop')

    await first.trigger('dragstart', { dataTransfer })
    await first.trigger('dragend', { dataTransfer })
    await second.trigger('drop', { clientY: 1 })

    await first.get('.section-row-actions').trigger('dragstart', { dataTransfer })
    await second.trigger('drop')

    expect(invoke.mock.calls.filter(([command]) => command === 'mt_prefs_mutate_pin')).toHaveLength(0)
    expect(names('pinned')).toEqual(['pin-a.md', 'pin-b.md', 'pin-gone.md'])
  })

  it('releases both IPC listeners after repeated pane changes and disposal', async () => {
    const addListener = vi.spyOn(window, 'addEventListener')
    const removeListener = vi.spyOn(window, 'removeEventListener')
    const watchName = 'mark:native:mt::watch::event'
    await mountSections()
    for (let i = 0; i < 20; i++) {
      await wrapper.setProps({ activePane: 'pinned' })
      await wrapper.setProps({ activePane: 'recent' })
    }
    expect(listen.mock.calls.filter(([event]) => event === 'mt::recent::changed')).toHaveLength(1)
    const watchRegistrations = addListener.mock.calls.filter(([event]) => event === watchName)
    expect(watchRegistrations).toHaveLength(1)
    wrapper.unmount()
    wrapper = null
    await flushPromises()
    expect(unlisten.mock.calls).toEqual([['mt::recent::changed']])
    expect(removeListener.mock.calls.filter(([event]) => event === watchName)).toEqual(watchRegistrations)
    addListener.mockRestore()
    removeListener.mockRestore()
  })

  it('orders same-day Recent rows by absolute time even when history order disagrees with the wall clock', async () => {
    // A clock change (DST fall-back) can make list order and wall-clock order differ.
    const hour = 3600 * 1000
    recentList = [dated('/tmp/older.md', TODAY - hour), dated('/tmp/newer.md', TODAY), dated('/tmp/oldest.md', TODAY - 2 * hour)]
    await mountSections()
    expect(names('recent')).toEqual(['newer.md', 'older.md', 'oldest.md'])
  })

  it('restores a failed history subscription and catches up without changing focus or pane', async () => {
    vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] })
    vi.setSystemTime(TODAY)
    listen.mockRejectedValueOnce(new Error('history event registration failed'))
    await mountSections()
    expect(names('recent')).toEqual(['z-newest.md', 'y-second.md'])

    recentList = [dated('/tmp/missed-during-failure.md', TODAY)]
    emitNative('mt::recent::changed')
    await vi.advanceTimersByTimeAsync(1000)
    await flushPromises()
    expect(names('recent')).toEqual(['missed-during-failure.md'])

    recentList = [dated('/tmp/received-after-recovery.md', TODAY)]
    emitNative('mt::recent::changed')
    await flushPromises()
    expect(names('recent')).toEqual(['received-after-recovery.md'])
    expect(listen.mock.calls.filter(([event]) => event === 'mt::recent::changed')).toHaveLength(2)
  })

  it('pauses history registration retries while Recent is hidden or the editor is blurred', async () => {
    vi.useFakeTimers({ toFake: ['Date', 'setTimeout', 'clearTimeout'] })
    vi.setSystemTime(TODAY)
    listen.mockRejectedValueOnce(new Error('history event registration failed'))
    await mountSections()

    await wrapper.setProps({ activePane: 'pinned' })
    await vi.advanceTimersByTimeAsync(3000)
    const historyRegistrations = () => listen.mock.calls.filter(([event]) => event === 'mt::recent::changed')
    expect(historyRegistrations()).toHaveLength(1)

    await wrapper.setProps({ activePane: 'recent' })
    window.dispatchEvent(new Event('blur'))
    await vi.advanceTimersByTimeAsync(3000)
    expect(historyRegistrations()).toHaveLength(1)

    window.dispatchEvent(new Event('focus'))
    await vi.advanceTimersByTimeAsync(1000)
    expect(historyRegistrations()).toHaveLength(2)
    wrapper.unmount()
    wrapper = null
    await vi.advanceTimersByTimeAsync(3000)
    expect(historyRegistrations()).toHaveLength(2)
    expect(unlisten.mock.calls).toEqual([['mt::recent::changed']])
  })

  it('refreshes Recent on focus if the history listener could not register', async () => {
    listen.mockRejectedValueOnce(new Error('history event registration failed'))
    const addListener = vi.spyOn(window, 'addEventListener')
    await mountSections()
    expect(names('recent')).toEqual(['z-newest.md', 'y-second.md'])
    expect(listeners.has('mt::recent::changed')).toBe(false)

    window.dispatchEvent(new Event('blur'))
    recentList = [dated('/tmp/changed-while-inactive.md', TODAY)]
    window.dispatchEvent(new Event('focus'))
    await flushPromises()

    expect(names('recent')).toEqual(['changed-while-inactive.md'])
    expect(addListener).toHaveBeenCalledWith('mark:native:mt::watch::event', expect.any(Function))
    addListener.mockRestore()
  })
})
