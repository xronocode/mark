// FILE: tests/renderer/_shims/install-window-globals-transport.test.js
// START_MODULE_CONTRACT
//   PURPOSE: Verify the installed renderer shim forwards session and editor commands.
//   SCOPE: Session revision, closed-file batch, trash and addressed event delivery.
//   DEPENDS: Vitest, jsdom, mocked native Tauri transport.
//   LINKS: V-M-011, V-M-059.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   native - test doubles for native commands and editor-scoped subscriptions.
// END_MODULE_MAP

import { expect, it, vi } from 'vitest'

const native = vi.hoisted(() => ({
  invoke: vi.fn(),
  listenEditorEvent: vi.fn()
}))

vi.mock('@tauri-apps/api/core', () => ({ invoke: native.invoke }))
vi.mock('@tauri-apps/api/webview', () => ({
  getCurrentWebview: () => ({ onDragDropEvent: async () => () => {} })
}))
vi.mock('@/ipc/contract/listener', () => ({
  listenEditorEvent: native.listenEditorEvent,
  PRIVATE_EDITOR_CHANNELS: new Set(['mt::search-event', 'mt::watch::event', 'mt::ask-for-close'])
}))
vi.mock('@/ipc/runtime', () => ({ ipc: {} }))

it('forwards session writes and addressed editor events through the installed shim', async () => {
  const names = ['electron', 'fileUtils', 'path', 'commandExists', 'i18nUtils', '__markImageLoader']
  const previous = names.map(name => [name, Object.getOwnPropertyDescriptor(window, name)])
  const originalUrl = window.location.href
  const buildVersion = Object.getOwnPropertyDescriptor(globalThis, '__APP_VERSION__')
  Object.defineProperty(globalThis, '__APP_VERSION__', { configurable: true, value: '2.9.2-test' })
  history.replaceState(null, '', '?udp=%2Ftmp%2Fmark-test&wid=0&type=editor&debug=0&theme=paper')
  native.invoke.mockResolvedValue(null)
  const unsubscribe = vi.fn()
  native.listenEditorEvent.mockResolvedValue(unsubscribe)
  try {
    await import('@/_shims/install-window-globals')

    const snapshot = { tabs: [], activeTabId: null }
    await window.electron.commitEditorSession(snapshot)
    await window.electron.commitEditorSession(snapshot)
    const entries = [{ pathname: '/test/document.md', wasActive: true }]
    await window.electron.reopenClosedFiles(entries)
    await window.electron.ipcRenderer.invoke('mt::fs-trash-item', '/test/document.md')
    await window.electron.ipcRenderer.invoke('mt::open-file', ['/test/keep.md'])
    expect(native.invoke.mock.calls).toEqual([
      ['mt_commit_editor_session', { revision: 1, snapshot }],
      ['mt_commit_editor_session', { revision: 2, snapshot }],
      ['mt_reopen_closed_files', { entries }],
      ['mt_fs_trash_item', { path: '/test/document.md' }],
      ['mt_open_file', { args: ['/test/keep.md'] }]
    ])

    const onClose = vi.fn()
    const onSearch = vi.fn()
    const stopClose = window.electron.ipcRenderer.on('mt::ask-for-close', onClose)
    const stopSearch = window.electron.ipcRenderer.on('mt::search-event', onSearch)
    const stopWatch = window.electron.ipcRenderer.on('mt::watch::event', vi.fn())
    expect(native.listenEditorEvent.mock.calls.map(([name]) => name))
      .toEqual(['mt::ask-for-close', 'mt::search-event', 'mt::watch::event'])
    const close = { payload: { requestId: 'close-1' } }
    const search = { payload: { kind: 'complete', searchId: 'search-1', seq: 1, partial: false } }
    native.listenEditorEvent.mock.calls[0][1](close)
    native.listenEditorEvent.mock.calls[1][1](search)
    expect(onClose).toHaveBeenCalledExactlyOnceWith(close, close.payload)
    expect(onSearch).toHaveBeenCalledExactlyOnceWith(search, {
      type: 'complete', searchId: 'search-1', partial: false
    })
    stopClose()
    stopSearch()
    stopWatch()
    await Promise.resolve()
    expect(unsubscribe).toHaveBeenCalledTimes(3)
  } finally {
    for (const [name, descriptor] of previous) {
      if (descriptor) Object.defineProperty(window, name, descriptor)
      else delete window[name]
    }
    if (buildVersion) Object.defineProperty(globalThis, '__APP_VERSION__', buildVersion)
    else delete globalThis.__APP_VERSION__
    history.replaceState(null, '', originalUrl)
  }
})
