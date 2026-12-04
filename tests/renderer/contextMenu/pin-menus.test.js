// FILE: tests/renderer/contextMenu/pin-menus.test.js
// VERSION: 1.1.0
// START_MODULE_CONTRACT
//   PURPOSE: Verify menu contracts and shared eligibility for editor-tab pin intents.
//   SCOPE: Tree and editor item IDs and grouping, disabled explanations, captured live identity and desired pin state.
//   DEPENDS: src/renderer/src/contextMenu/**, src/renderer/src/store/pinned, tests/renderer/setup.ts window.electron shim.
//   LINKS: .grace/changes/active/C-SIDEBAR-FILES-RECENTS T-050; .grace/verification/runtime.xml V-M-011.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   POPUP_CHANNEL - IPC channel for native context menus.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   LAST_CHANGE: v1.1.0 - 2026-12-03 C-SIDEBAR-FILES-RECENTS: verify capture, eligibility and stable context-menu IDs.
// END_CHANGE_SUMMARY

import { setupTestPinia } from '../pinia'
import { useEditorStore } from '@/store/editor'
import { usePinnedStore } from '@/store/pinned'
import { showContextMenu as showTabMenu } from '@/contextMenu/tabs'
import { showContextMenu as showTreeMenu } from '@/contextMenu/sideBar'
import { captureTabPin, pinFile } from '@/contextMenu/tabs/actions'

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
