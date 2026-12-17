// FILE: tests/renderer/contextMenu/pin-menus.test.js
// VERSION: 1.1.0
// START_MODULE_CONTRACT
//   PURPOSE: Verify menu contracts and shared eligibility for editor-tab pin intents.
//   SCOPE: Tree and editor item IDs and grouping, disabled explanations, captured live identity and desired pin state.
//   DEPENDS: src/renderer/src/contextMenu/**, src/renderer/src/store/pinned, tests/renderer/setup.ts window.electron shim.
//   LINKS: .grace/changes/archive/C-SIDEBAR-FILES-RECENTS T-050; .grace/verification/runtime.xml V-M-011.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   POPUP_CHANNEL - IPC channel for native context menus.
//   editor-tab pin drag tests - exercise the gesture's installed event routes with the real capture and pinned stores.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-12-04 C-SIDEBAR-FILES-RECENTS: cover cancellation, drop routing, and superseded announcements for native pointer and touch gestures.
//   LAST_CHANGE: v1.1.0 - 2026-12-03 C-SIDEBAR-FILES-RECENTS: verify capture, eligibility and stable context-menu IDs.
// END_CHANGE_SUMMARY

import { ref } from 'vue'
import { setupTestPinia } from '../pinia'
import { useEditorStore } from '@/store/editor'
import { usePinnedStore } from '@/store/pinned'
import { showContextMenu as showTabMenu } from '@/contextMenu/tabs'
import { showContextMenu as showTreeMenu } from '@/contextMenu/sideBar'
import { captureTabPin, pinFile } from '@/contextMenu/tabs/actions'
import { createEditorPinDrag, editorPinDrag } from '@/contextMenu/tabs/pinDrag'

const POPUP_CHANNEL = 'mt::window-popup-context-menu'
vi.mock('@/i18n', () => ({ t: (key) => key }))
vi.mock('@/bus', () => ({ default: { on: vi.fn(), off: vi.fn(), emit: vi.fn() } }))
vi.mock('@/services/notification', () => ({ default: { notify: vi.fn() } }))

describe('context menu pin intent', () => {
  let editor
  let pinned
  let invoke
  const event = { clientX: 1, clientY: 2 }
  const menuItems = () => invoke.mock.calls.findLast(([channel]) => channel === POPUP_CHANNEL)[1].items

  beforeEach(() => {
    setupTestPinia()
    editor = useEditorStore()
    pinned = usePinnedStore()
    invoke = window.electron.ipcRenderer.invoke
    invoke.mockReset().mockResolvedValue(undefined)
    vi.spyOn(pinned, 'APPLY_PIN_INTENT').mockResolvedValue('changed')
  })

  it('keeps the eight tree items in their existing groups and ignores an obsolete pin response', async () => {
    invoke.mockResolvedValueOnce('pinFileMenuItem')
    await showTreeMenu(event, false)
    expect(menuItems().map(({ id }) => id || '|')).toEqual([
      'newFileMenuItem', 'newDirectoryMenuItem', '|', 'copyMenuItem', 'cutMenuItem',
      'pasteMenuItem', '|', 'renameMenuItem', 'deleteMenuItem', '|', 'showInFolderMenuItem'
    ])
    expect(pinned.APPLY_PIN_INTENT).not.toHaveBeenCalled()
  })

  it('leads with pin and keeps the editor commands and glyph state', async () => {
    editor.tabs = [{ id: 't1', pathname: '/tmp/a.md', locked: true }]
    pinned.pinnedFiles = ['/tmp/a.md']
    await showTabMenu(event, editor.tabs[0])

    const items = menuItems()
    expect(items.map(({ id }) => id || '|')).toEqual([
      'pinFile', '|', 'closeThisTab', 'closeOtherTabs', 'closeSavedTabs', 'closeAllTabs', '|',
      'lockDocument', 'splitView', 'copyAsMarkdown', 'copyAsHtml', 'copyAsStructuredText', '|',
      'renameFile', 'copyPath', 'showInFolder', '|', 'tabExportPdf', 'tabExportHtml', 'tabExportDocx'
    ])
    expect(items[0]).toEqual({
      label: 'contextMenu.tabs.unpin', id: 'pinFile', enabled: true, appearance: 'unpin'
    })
    expect(items.find(({ id }) => id === 'lockDocument')).toMatchObject({ appearance: 'unlock' })
  })

  it.each([
    ['', 'Untitled'],
    ['/tmp/file.csv', 'Format'],
    ['/tmp/missing.md', 'Missing']
  ])('explains why the path %s cannot be pinned', async (pathname, reason) => {
    editor.tabs = [{ id: 't1', pathname }]
    pinned.SET_PATH_AVAILABILITY('/tmp/missing.md', 'missing')
    invoke.mockResolvedValueOnce('pinFile')

    await showTabMenu(event, editor.tabs[0])
    expect(menuItems()[0]).toMatchObject({
      label: 'contextMenu.tabs.pinUnavailable' + reason, enabled: false, appearance: 'pin'
    })
    expect(pinned.APPLY_PIN_INTENT).not.toHaveBeenCalled()
  })

  it('allows unpinning a missing file regardless of its availability', async () => {
    editor.tabs = [{ id: 't1', pathname: '/tmp/missing.md' }]
    pinned.pinnedFiles = ['/tmp/missing.md']
    pinned.SET_PATH_AVAILABILITY('/tmp/missing.md', 'missing')
    invoke.mockResolvedValueOnce('pinFile')

    await showTabMenu(event, editor.tabs[0])
    expect(pinned.APPLY_PIN_INTENT).toHaveBeenCalledWith(
      { kind: 'set', path: '/tmp/missing.md', pinned: false },
      expect.any(Function)
    )
    expect(pinned.APPLY_PIN_INTENT.mock.calls[0][1]()).toBe(true)
  })

  it('preserves the displayed desired state if a different window pins while the menu is open', async () => {
    editor.tabs = [{ id: 't1', pathname: '/tmp/a.md' }]
    invoke.mockImplementationOnce(async () => {
      pinned.pinnedFiles = ['/tmp/a.md']
      return 'pinFile'
    })

    await showTabMenu(event, editor.tabs[0])
    expect(pinned.APPLY_PIN_INTENT).toHaveBeenCalledWith(
      { kind: 'set', path: '/tmp/a.md', pinned: true },
      expect.any(Function)
    )
  })

  it('cancels a menu pin if the pathname changes and returns while the popup is open', async () => {
    const pathname = '/tmp/a.md'
    editor.tabs = [{ id: 't1', pathname }]
    invoke.mockImplementationOnce(async () => {
      editor.tabs[0].pathname = '/tmp/renamed.md'
      editor.tabs[0].pathname = pathname
      return 'pinFile'
    })

    await showTabMenu(event, editor.tabs[0])
    expect(pinned.APPLY_PIN_INTENT).not.toHaveBeenCalled()
  })

  it('cancels a menu pin when eligibility fails and recovers before selection', async () => {
    const pathname = '/tmp/a.md'
    editor.tabs = [{ id: 't1', pathname }]
    invoke.mockImplementationOnce(async () => {
      pinned.SET_PATH_AVAILABILITY(pathname, 'missing')
      pinned.SET_PATH_AVAILABILITY(pathname, 'present')
      return 'pinFile'
    })

    await showTabMenu(event, editor.tabs[0])
    expect(pinned.APPLY_PIN_INTENT).not.toHaveBeenCalled()
  })

  it.each(['renamed', 'closed', 'replaced', 'missing'])('rejects a %s source in the shared intent guard', async (scenario) => {
    const path = '/tmp/a.md'
    editor.tabs = [{ id: 't1', pathname: path }]
    const capture = captureTabPin(editor.tabs[0])
    if (scenario === 'renamed') editor.tabs[0].pathname = '/tmp/renamed.md'
    if (scenario === 'closed') editor.tabs = []
    if (scenario === 'replaced') editor.tabs = [{ id: 't1', pathname: path }]
    if (scenario === 'missing') pinned.SET_PATH_AVAILABILITY(path, 'missing')

    await pinFile(capture, true)
    expect(pinned.APPLY_PIN_INTENT.mock.calls[0][1]()).toBe(false)
  })
})

describe('editor-tab pin drag', () => {
  let drag
  let editor
  let pinned
  let registrations
  let sidebarVisible
  let cancelSort
  let hitTest
  let target
  let oldHitTest
  let oldPointerEnabled
  const pointer = { isTrusted: true, button: 0, clientX: 42, clientY: 35 }

  const dispatch = (name, event = pointer) => registrations.mock.calls
    .findLast(([type, , options]) => type === name && options?.signal && !options.signal.aborted)?.[1](event)

  beforeEach(() => {
    setupTestPinia()
    editor = useEditorStore()
    pinned = usePinnedStore()
    editor.tabs = [{ id: 'drag-source', pathname: '/tmp/a.md' }]
    vi.spyOn(pinned, 'APPLY_PIN_INTENT').mockResolvedValue('changed')
    registrations = vi.spyOn(window, 'addEventListener')
    sidebarVisible = ref(true)
    cancelSort = vi.fn()
    target = document.createElement('div')
    target.dataset.editorPinTarget = 'panel'
    target.append(document.createElement('span'))
    hitTest = vi.fn(() => target.firstElementChild)
    oldHitTest = Object.getOwnPropertyDescriptor(document, 'elementFromPoint')
    oldPointerEnabled = Object.getOwnPropertyDescriptor(navigator, 'pointerEnabled')
    Object.defineProperty(document, 'elementFromPoint', { configurable: true, value: hitTest })
    Object.defineProperty(navigator, 'pointerEnabled', { configurable: true, value: true })
    drag = createEditorPinDrag(() => sidebarVisible.value)
  })

  afterEach(() => {
    drag.end()
    registrations.mockRestore()
    if (oldHitTest) Object.defineProperty(document, 'elementFromPoint', oldHitTest)
    else delete document.elementFromPoint
    if (oldPointerEnabled) Object.defineProperty(navigator, 'pointerEnabled', oldPointerEnabled)
    else delete navigator.pointerEnabled
  })

  it.each([
    ['changed', 'sideBar.pinned.dropAdded'],
    ['unchanged', 'sideBar.pinned.dropAlreadyPinned'],
    ['failed', 'sideBar.pinned.writeFailedTitle']
  ])('routes a %s drop to one pin and announces its result after cancelling the sort', async (result, announcement) => {
    pinned.APPLY_PIN_INTENT.mockResolvedValue(result)
    drag.start(editor.tabs[0], cancelSort)
    dispatch('pointermove', { ...pointer, isTrusted: false })
    dispatch('pointerup', { ...pointer, isTrusted: false })
    dispatch('pointerup', { ...pointer, button: 2 })
    expect(hitTest).not.toHaveBeenCalled()
    expect(pinned.APPLY_PIN_INTENT).not.toHaveBeenCalled()

    dispatch('pointermove')
    expect(editorPinDrag.target).toBe('panel')
    expect(hitTest).toHaveBeenLastCalledWith(42, 35)
    const release = registrations.mock.calls.find(([type]) => type === 'pointerup')
    dispatch('pointerup')
    release[1](pointer)
    await Promise.resolve()

    expect(cancelSort).toHaveBeenCalledTimes(1)
    expect(pinned.APPLY_PIN_INTENT).toHaveBeenCalledExactlyOnceWith({ kind: 'set', path: '/tmp/a.md', pinned: true }, expect.any(Function))
    expect(cancelSort.mock.invocationCallOrder[0]).toBeLessThan(pinned.APPLY_PIN_INTENT.mock.invocationCallOrder[0])
    expect(release[2].signal.aborted).toBe(true)
    expect(editorPinDrag).toMatchObject({ eligible: false, target: null, announcement })
  })

  it('leaves an ordinary tab sort to Dragula when released outside either pin target', () => {
    target.dataset.editorPinTarget = 'other'
    drag.start(editor.tabs[0], cancelSort)
    dispatch('pointermove')
    expect(editorPinDrag.target).toBeNull()
    dispatch('pointerup')
    expect(cancelSort).not.toHaveBeenCalled()
    expect(pinned.APPLY_PIN_INTENT).not.toHaveBeenCalled()
    expect(editorPinDrag.eligible).toBe(false)
    drag.cancel()
    expect(cancelSort).not.toHaveBeenCalled()
  })

  it('rejects an obsolete tab and cancels when a live source becomes unavailable', () => {
    drag.start({ ...editor.tabs[0] }, cancelSort)
    expect(registrations.mock.calls.some(([type]) => type === 'pointerup')).toBe(false)
    drag.start(editor.tabs[0], cancelSort)
    dispatch('pointermove')
    pinned.SET_PATH_AVAILABILITY('/tmp/a.md', 'missing')
    expect(cancelSort).toHaveBeenCalledOnce()
    expect(editorPinDrag).toMatchObject({ eligible: false, target: null })
    expect(pinned.APPLY_PIN_INTENT).not.toHaveBeenCalled()
  })

  it('tracks a sidebar shown during the gesture and clears the preview if it hides again', () => {
    sidebarVisible.value = false
    drag.start(editor.tabs[0], cancelSort)
    dispatch('pointermove')
    expect(editorPinDrag.target).toBeNull()
    expect(hitTest).not.toHaveBeenCalled()
    sidebarVisible.value = true
    target.dataset.editorPinTarget = 'header'
    dispatch('pointermove')
    expect(editorPinDrag.target).toBe('header')
    sidebarVisible.value = false
    expect(editorPinDrag).toMatchObject({ eligible: false, target: null })
    dispatch('pointerup')
    expect(cancelSort).not.toHaveBeenCalled()
    expect(pinned.APPLY_PIN_INTENT).not.toHaveBeenCalled()
  })

  it('handles an Escape gesture without swallowing ordinary keys or pinning a removed tab', () => {
    const keyEvent = { preventDefault: vi.fn(), stopPropagation: vi.fn() }
    drag.start(editor.tabs[0], cancelSort)
    dispatch('keydown', { ...keyEvent, key: 'Tab' })
    expect(keyEvent.preventDefault).not.toHaveBeenCalled()
    dispatch('keydown', { ...keyEvent, key: 'Escape' })
    expect(keyEvent.preventDefault).toHaveBeenCalledOnce()
    expect(keyEvent.stopPropagation).toHaveBeenCalledOnce()
    drag.start(editor.tabs[0], cancelSort)
    editor.tabs = []
    expect(cancelSort).toHaveBeenCalledTimes(2)
    expect(pinned.APPLY_PIN_INTENT).not.toHaveBeenCalled()
  })

  it('pins a single-touch release and cancels later multi-touch gestures without announcing the old drop', async () => {
    Object.defineProperty(navigator, 'pointerEnabled', { configurable: true, value: false })
    const touch = { isTrusted: true, touches: [{ clientX: 5, clientY: 7 }], changedTouches: [{ clientX: 5, clientY: 7 }] }
    drag.start(editor.tabs[0], cancelSort)
    dispatch('touchstart', touch)
    dispatch('touchmove', touch)
    expect(editorPinDrag.target).toBe('panel')
    expect(hitTest).toHaveBeenLastCalledWith(5, 7)
    dispatch('touchend', touch)
    drag.start(editor.tabs[0], cancelSort)
    dispatch('touchstart', { ...touch, touches: [{}, {}] })
    drag.start(editor.tabs[0], cancelSort)
    dispatch('touchmove', { ...touch, touches: [{}, {}] })
    expect(cancelSort).toHaveBeenCalledTimes(3)
    expect(pinned.APPLY_PIN_INTENT).toHaveBeenCalledOnce()
    await Promise.resolve()
    expect(editorPinDrag.announcement).toBe('')
  })
})
