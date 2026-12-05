import path from 'node:path'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { useEditorStore } from '@/store/editor'
import * as menuBridge from '@/menu-bridge'
import { installWindowMenuAccelerators } from '@/services/windowMenuAccelerators'
import { createDocumentOperations } from '@/util/documentOperations'
import { setActivePinia } from 'pinia'
import { setupTestPinia } from '../pinia'

describe('New Window shortcut routing', () => {
  it.each([
    ['macOS', 'darwin', { metaKey: true }],
    ['Windows', 'win32', { ctrlKey: true }]
  ])('owns the New Window chord on %s and prevents the paragraph action', (_, platform, modifiers) => {
    const previousPlatform = window.electron.process.platform
    window.electron.process.platform = platform
    const openWindow = vi.fn()
    const find = vi.spyOn(menuBridge, 'findCommandInRegistry').mockReturnValue({
      command: { execute: openWindow }, parent: null
    })
    const paragraph = vi.fn()
    document.body.addEventListener('keydown', paragraph)
    const uninstall = installWindowMenuAccelerators()
    try {
      const event = new KeyboardEvent('keydown', {
        code: 'KeyN', shiftKey: true, bubbles: true, cancelable: true, ...modifiers
      })
      document.body.dispatchEvent(event)
      expect(find).toHaveBeenCalledExactlyOnceWith('file.new-window')
      expect(openWindow).toHaveBeenCalledOnce()
      expect(paragraph).not.toHaveBeenCalled()
      expect(event.defaultPrevented).toBe(true)

      uninstall()
      document.body.dispatchEvent(new KeyboardEvent('keydown', {
        code: 'KeyN', shiftKey: true, bubbles: true, cancelable: true, ...modifiers
      }))
      expect(openWindow).toHaveBeenCalledOnce()
      expect(paragraph).toHaveBeenCalledOnce()
    } finally {
      uninstall()
      document.body.removeEventListener('keydown', paragraph)
      find.mockRestore()
      window.electron.process.platform = previousPlatform
    }
  })

  it.each([
    ['darwin', { metaKey: true }],
    ['win32', { ctrlKey: true }],
    ['linux', { ctrlKey: true }]
  ])('allows only New Window from Settings on %s', (platform, modifiers) => {
    const previousPlatform = window.electron.process.platform
    window.electron.process.platform = platform
    const openWindow = vi.fn()
    const find = vi.spyOn(menuBridge, 'findCommandInRegistry').mockReturnValue({
      command: { execute: openWindow }, parent: null
    })
    const uninstall = installWindowMenuAccelerators({ newWindowOnly: true })
    const send = (options) => {
      const event = new KeyboardEvent('keydown', {
        code: 'KeyN', ...modifiers, bubbles: true, cancelable: true, ...options
      })
      document.body.dispatchEvent(event)
      return event.defaultPrevented
    }
    try {
      expect(send({})).toBe(false)
      expect(send({ code: 'KeyS' })).toBe(false)
      expect(send({ code: 'KeyW' })).toBe(false)
      expect(send({ shiftKey: true, repeat: true })).toBe(false)
      expect(send({ shiftKey: true, isComposing: true })).toBe(false)
      expect(send({ shiftKey: true })).toBe(true)
      expect(find).toHaveBeenCalledExactlyOnceWith('file.new-window')
      expect(openWindow).toHaveBeenCalledOnce()

      uninstall()
      expect(send({ shiftKey: true })).toBe(false)
      expect(openWindow).toHaveBeenCalledOnce()
    } finally {
      uninstall()
      find.mockRestore()
      window.electron.process.platform = previousPlatform
    }
  })

  it('leaves New Window untouched until the renderer knows its platform', () => {
    const previousPlatform = window.electron.process.platform
    window.electron.process.platform = ''
    const find = vi.spyOn(menuBridge, 'findCommandInRegistry')
    const uninstall = installWindowMenuAccelerators()
    try {
      const event = new KeyboardEvent('keydown', {
        code: 'KeyN', ctrlKey: true, shiftKey: true, bubbles: true, cancelable: true
      })
      document.body.dispatchEvent(event)
      expect(find).not.toHaveBeenCalled()
      expect(event.defaultPrevented).toBe(false)
    } finally {
      uninstall()
      find.mockRestore()
      window.electron.process.platform = previousPlatform
    }
  })

  it('leaves other macOS keys, repeat and composition with the editor', () => {
    const previousPlatform = window.electron.process.platform
    window.electron.process.platform = 'darwin'
    const find = vi.spyOn(menuBridge, 'findCommandInRegistry')
    const editor = vi.fn()
    document.body.addEventListener('keydown', editor)
    const uninstall = installWindowMenuAccelerators()
    try {
      const ignored = [
        { code: 'KeyS' }, { metaKey: false }, { shiftKey: false },
        { ctrlKey: true }, { altKey: true }, { repeat: true }, { isComposing: true }
      ]
      for (const variation of ignored) {
        const event = new KeyboardEvent('keydown', {
          code: 'KeyN', metaKey: true, shiftKey: true, bubbles: true, cancelable: true, ...variation
        })
        document.body.dispatchEvent(event)
        expect(event.defaultPrevented).toBe(false)
      }
      expect(find).not.toHaveBeenCalled()
      expect(editor).toHaveBeenCalledTimes(ignored.length)
    } finally {
      uninstall()
      document.body.removeEventListener('keydown', editor)
      find.mockRestore()
      window.electron.process.platform = previousPlatform
    }
  })
})

function saveFixture() {
  const source = '/workspace/original.md'
  const target = '/workspace/saved-as.md'
  const tab = {
    id: 'tab-1', documentToken: 'document-1', pathname: source,
    nativeOpenTicket: 'previous-ticket', isSaved: false
  }
  const owner = { id: tab.id, documentToken: tab.documentToken }
  const tabs = [tab]
  const deps = {
    getTabs: () => tabs,
    inspectComposition: () => ({ composingOwners: [] }),
    capture: () => tabs.includes(tab) ? {
      status: 'ready',
      snapshot: {
        ...owner, sourcePath: tab.pathname, filename: 'original.md', revision: 1,
        markdown: '# example',
        format: { encoding: 'utf8', isBom: false, lineEnding: 'lf', finalNewline: 3 }
      }
    } : { status: 'stale' },
    chooseTarget: vi.fn(async request => ({ ...request, pathname: target })),
    writeSnapshot: vi.fn(async request => ({
      ...request, pathname: target, filename: 'saved-as.md', openTicket: 'new-ticket'
    })),
    transitionDocument: vi.fn(async () => true)
  }
  const operations = createDocumentOperations(deps)
  return { source, target, tab, tabs, owner, deps, operations, save: () => operations.save(owner, { saveAs: true }) }
}

describe('Save As document ownership', () => {
  it('keeps the old tab path while native adoption is pending', async () => {
    const { source, target, tab, deps, save } = saveFixture()
    deps.transitionDocument.mockImplementation(async () => {
      expect(tab.pathname).toBe(source)
      expect(tab.nativeOpenTicket).toBe('previous-ticket')
      return true
    })
    expect((await save()).status).toBe('completed')
    expect(deps.writeSnapshot).toHaveBeenCalledWith(expect.objectContaining({ nativeOpenTicket: 'previous-ticket' }))
    expect(deps.transitionDocument).toHaveBeenCalledExactlyOnceWith('new-ticket', 'commit')
    expect(tab.pathname).toBe(target)
    expect(tab.nativeOpenTicket).toBe('new-ticket')
  })

  it('declines the reservation if the response arrives after the tab is gone', async () => {
    const { tab, tabs, deps, save } = saveFixture()
    const write = deps.writeSnapshot.getMockImplementation()
    deps.writeSnapshot.mockImplementationOnce(async request => {
      tabs.pop()
      return write(request)
    })
    expect((await save()).reason).toBe('stale')
    expect(deps.transitionDocument).toHaveBeenCalledExactlyOnceWith('new-ticket', 'decline')
    expect(tab.nativeOpenTicket).toBe('previous-ticket')
  })

  it('retains the source when native adoption is refused', async () => {
    const { source, tab, deps, save } = saveFixture()
    deps.transitionDocument.mockResolvedValueOnce(false)
    expect((await save()).reason).toBe('stale')
    expect(deps.transitionDocument.mock.calls).toEqual([
      ['new-ticket', 'commit'], ['new-ticket', 'decline']
    ])
    expect(tab.pathname).toBe(source)
    expect(tab.nativeOpenTicket).toBe('previous-ticket')
  })

  it('releases the local save operation when native adoption and its cleanup reject', async () => {
    const { source, target, tab, deps, save } = saveFixture()
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
    try {
      deps.transitionDocument.mockRejectedValueOnce(new Error('commit interrupted'))
      deps.transitionDocument.mockRejectedValueOnce(new Error('cleanup interrupted'))
      expect((await save()).status).toBe('failed')
      expect(tab.pathname).toBe(source)
      expect(tab.nativeOpenTicket).toBe('previous-ticket')
      expect(tab.isSaved).toBe(false)
      expect(warning).toHaveBeenCalledWith(
        '[DocumentOperations][save][BLOCK_ADOPTION_CLEANUP_FAILED]',
        expect.any(Error)
      )

      expect((await save()).status).toBe('completed')
      expect(tab.pathname).toBe(target)
    } finally {
      warning.mockRestore()
    }
  })

  it('releases a committed destination if its source tab closes during adoption', async () => {
    const { source, tab, tabs, deps, save } = saveFixture()
    deps.transitionDocument.mockImplementationOnce(async () => {
      tabs.pop()
      return true
    })

    expect(await save()).toMatchObject({ status: 'blocked', reason: 'stale' })
    expect(tab.pathname).toBe(source)
    expect(tab.nativeOpenTicket).toBe('previous-ticket')
    expect(deps.transitionDocument.mock.calls).toEqual([
      ['new-ticket', 'commit'], ['new-ticket', 'release']
    ])
  })

  it('adopts a destination for an untitled document with no source path', async () => {
    const { tab, target, owner, deps, save } = saveFixture()
    delete tab.pathname
    delete tab.nativeOpenTicket
    const capture = deps.capture
    deps.capture = capturedOwner => {
      const result = capture(capturedOwner)
      return { ...result, snapshot: { ...result.snapshot, sourcePath: tab.pathname ?? '' } }
    }

    expect(await save()).toMatchObject({ status: 'completed', affectedOwners: [owner] })
    const request = deps.writeSnapshot.mock.calls[0][0]
    expect(request.sourcePath).toBe('')
    expect(request).not.toHaveProperty('nativeOpenTicket')
    expect(tab.pathname).toBe(target)
    expect(tab.nativeOpenTicket).toBe('new-ticket')
  })
})

describe('App Quit preparation', () => {
  it('keeps the native window editable if the application Quit request rejects', async () => {
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    editor.nativeSessionRole = 'primary'
    editor.tabs = [{ id: 'local', documentToken: 'draft', markdown: '# keep this draft', locked: false, isSaved: false }]
    const report = vi.spyOn(editor, '_notifyDocumentOperation').mockImplementation(() => {})
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const error = new Error('native Quit was unavailable')
    vi.mocked(invoke).mockRejectedValueOnce(error)
    try {
      await editor.QUIT_APP()

      expect(invoke).toHaveBeenCalledWith('mt_app_quit')
      expect(report).toHaveBeenCalledWith(
        { status: 'failed', reason: 'operation-failed' },
        { kind: 'quit', owners: [{ id: 'local', documentToken: 'draft' }] }
      )
      expect(editor.documentWindowClosing).toBe(false)
      expect(editor.tabs[0]).toMatchObject({ markdown: '# keep this draft', locked: false, isSaved: false })
    } finally {
      report.mockRestore()
      warning.mockRestore()
    }
  })

  it('reports Discard to the Quit coordinator without writing the draft', async () => {
    const { owner, tab, deps, operations } = saveFixture()
    const commit = vi.fn()
    const originalPath = tab.pathname

    expect(await operations.run({
      kind: 'quit', appQuit: true, owners: [owner], decision: 'discard', commit
    })).toMatchObject({ status: 'completed', affectedOwners: [owner] })
    expect(commit).toHaveBeenCalledExactlyOnceWith([owner], { decision: 'discard' })
    expect(deps.writeSnapshot).not.toHaveBeenCalled()
    expect(tab.pathname).toBe(originalPath)
    expect(tab.isSaved).toBe(false)
  })

  it('unlocks an approved window on the matching rollback and preserves its draft', async () => {
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    const snapshot = {
      tabs: ['/workspace/file.md'], active: '/workspace/file.md', folders: [],
      formats: [{ pathname: '/workspace/file.md', dirty: true }]
    }
    editor.tabs = [
      { id: 'a', pathname: snapshot.active, markdown: '# dirty draft', locked: false },
      { id: 'b', pathname: '', markdown: '# locked draft', locked: true }
    ]
    editor._sessionSnapshot = vi.fn(() => snapshot)
    editor.REQUEST_DOCUMENT_OPERATION = vi.fn(async request => {
      await request.commit([], { decision: 'discard' })
      return { status: 'completed' }
    })
    vi.mocked(invoke).mockResolvedValueOnce(true)

    await editor.PREPARE_APP_QUIT('owned-request')
    expect(invoke).toHaveBeenCalledWith('mt_respond_editor_quit', {
      request: 'owned-request', snapshot: { ...snapshot, formats: [] }
    })
    expect(editor.documentWindowClosing).toBe(true)
    expect(editor.tabs.map(tab => tab.locked)).toEqual([true, true])
    editor.CANCEL_APP_QUIT('stale-request')
    expect(editor.documentWindowClosing).toBe(true)
    editor.CANCEL_APP_QUIT('owned-request')
    expect(editor.documentWindowClosing).toBe(false)
    expect(editor.tabs.map(tab => tab.locked)).toEqual([false, true])
    expect(editor.tabs.map(tab => tab.markdown)).toEqual(['# dirty draft', '# locked draft'])
  })

  it('ignores duplicate prepares and refuses to commit Quit while a file is opening', async () => {
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    editor.tabs = [{ id: 'a', pathname: '/workspace/file.md', markdown: '# draft', locked: false }]
    editor._opensInFlight = 1
    const requestOperation = vi.spyOn(editor, 'REQUEST_DOCUMENT_OPERATION').mockImplementation(async request => {
      expect(request.isCurrent()).toBe(true)
      await editor.PREPARE_APP_QUIT('duplicate')
      await expect(request.commit([], { decision: 'save' }))
        .rejects.toThrow('App Quit was cancelled or document opens are pending')
      return { status: 'blocked' }
    })
    vi.mocked(invoke).mockResolvedValueOnce(true)

    await editor.PREPARE_APP_QUIT(null)
    expect(requestOperation).not.toHaveBeenCalled()
    await editor.PREPARE_APP_QUIT('pending-open')

    expect(requestOperation).toHaveBeenCalledOnce()
    expect(invoke).toHaveBeenCalledExactlyOnceWith('mt_respond_editor_quit', {
      request: 'pending-open', snapshot: null
    })
    expect(editor.documentWindowClosing).toBe(false)
    expect(editor.tabs[0]).toMatchObject({ markdown: '# draft', locked: false })
  })

  it('restores editability when native Quit approval and the refusal response both fail', async () => {
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    const pathname = '/workspace/file.md'
    const snapshot = { tabs: [pathname], active: pathname, folders: [], formats: [{ pathname, dirty: false }] }
    editor.tabs = [{ id: 'a', pathname, markdown: '# saved', locked: false }]
    editor._sessionSnapshot = vi.fn(() => snapshot)
    const requestOperation = vi.spyOn(editor, 'REQUEST_DOCUMENT_OPERATION').mockImplementation(async request => {
      await expect(request.commit([], { decision: 'save' })).rejects.toThrow('App Quit approval was refused')
      expect(editor.tabs[0].locked).toBe(true)
      return { status: 'failed' }
    })
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const responseError = new Error('Quit coordinator disconnected')
    vi.mocked(invoke).mockResolvedValueOnce(false).mockRejectedValueOnce(responseError)
    try {
      await editor.PREPARE_APP_QUIT('refused')
      expect(requestOperation).toHaveBeenCalledOnce()
      expect(invoke).toHaveBeenNthCalledWith(1, 'mt_respond_editor_quit', { request: 'refused', snapshot })
      expect(invoke).toHaveBeenNthCalledWith(2, 'mt_respond_editor_quit', { request: 'refused', snapshot: null })
      expect(warning).toHaveBeenCalledWith('[EditorStore][appQuit][BLOCK_QUIT_RESPONSE_FAILED]', responseError)
      expect(editor.documentWindowClosing).toBe(false)
      expect(editor.tabs[0]).toMatchObject({ markdown: '# saved', locked: false })
    } finally {
      warning.mockRestore()
    }
  })

  it('ignores a stale approval after the coordinator cancels Quit', async () => {
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    editor.REQUEST_DOCUMENT_OPERATION = vi.fn(async request => {
      expect(request.isCurrent()).toBe(true)
      editor.CANCEL_APP_QUIT('cancelled')
      expect(request.signal.aborted).toBe(true)
      expect(request.isCurrent()).toBe(false)
      await expect(request.commit([])).rejects.toThrow('App Quit was cancelled or document opens are pending')
      return { status: 'cancelled' }
    })

    await editor.PREPARE_APP_QUIT('cancelled')

    expect(invoke).not.toHaveBeenCalled()
    expect(editor.documentWindowClosing).toBe(false)
  })

  it('ignores a Save choice from a dialog cancelled by the native Quit coordinator', async () => {
    const { tab, deps } = saveFixture()
    let stillCurrent = true
    deps.confirm = vi.fn(async () => {
      stillCurrent = false
      return 'save'
    })
    const operations = createDocumentOperations(deps)
    const commit = vi.fn()
    const outcome = await operations.run({ kind: 'quit', isCurrent: () => stillCurrent, commit })
    expect(outcome.status).toBe('cancelled')
    expect(deps.writeSnapshot).not.toHaveBeenCalled()
    expect(commit).not.toHaveBeenCalled()
    expect(tab.isSaved).toBe(false)
  })

  it('leaves a draft open if Quit is cancelled while preparing the session commit', async () => {
    const { tab, deps } = saveFixture()
    let stillCurrent = true
    deps.confirm = vi.fn(async () => 'discard')
    deps.prepareCommit = vi.fn(async () => { stillCurrent = false })
    const commit = vi.fn()
    const operations = createDocumentOperations(deps)

    const outcome = await operations.run({ kind: 'quit', isCurrent: () => stillCurrent, commit })

    expect(outcome).toMatchObject({ status: 'cancelled', reason: 'cancelled' })
    expect(deps.prepareCommit).toHaveBeenCalledTimes(1)
    expect(commit).not.toHaveBeenCalled()
    expect(deps.writeSnapshot).not.toHaveBeenCalled()
    expect(tab.isSaved).toBe(false)
  })

  it('stops a Quit save when its authorization expires before writing the first document', async () => {
    const { tab, deps } = saveFixture()
    deps.confirm = vi.fn(async () => 'save')
    const isCurrent = vi.fn().mockReturnValueOnce(true).mockReturnValue(false)
    const commit = vi.fn()
    const operations = createDocumentOperations(deps)

    const outcome = await operations.run({ kind: 'quit', isCurrent, commit })

    expect(outcome).toMatchObject({ status: 'cancelled', reason: 'cancelled' })
    expect(deps.confirm).toHaveBeenCalledTimes(1)
    expect(deps.writeSnapshot).not.toHaveBeenCalled()
    expect(commit).not.toHaveBeenCalled()
    expect(tab.isSaved).toBe(false)
  })

  it('keeps a discarded draft intact while sending an approval for the overall Quit', async () => {
    const { tab, deps } = saveFixture()
    tab.markdown = '# keep draft until the final app commit'
    deps.confirm = vi.fn(async () => 'discard')
    const operations = createDocumentOperations(deps)
    const commit = vi.fn()
    const outcome = await operations.run({ kind: 'quit', isCurrent: () => true, commit })
    expect(outcome.status).toBe('completed')
    expect(deps.writeSnapshot).not.toHaveBeenCalled()
    expect(commit).toHaveBeenCalledTimes(1)
    expect(tab.markdown).toBe('# keep draft until the final app commit')
    expect(tab.isSaved).toBe(false)
  })
})

describe('Native window close requests', () => {
  it('restores the draft only after native cancellation of an unanswered close', async () => {
    vi.useFakeTimers()
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    const request = { request: 'close-awaiting-native-response' }
    editor.tabs = [{ id: 'a', markdown: '# keep this draft', isSaved: false, locked: false }]
    let resolveClose
    let confirmCancellation
    vi.mocked(invoke)
      .mockImplementationOnce(() => new Promise(resolve => { resolveClose = resolve }))
      .mockImplementationOnce(() => new Promise(resolve => { confirmCancellation = resolve }))
    const pending = editor._commitDocumentWindow('mt_close_window', request)
    const outcome = expect(pending).rejects.toThrow('Native window close timed out and was cancelled')
    try {
      await vi.advanceTimersByTimeAsync(9_999)
      expect(invoke).toHaveBeenCalledExactlyOnceWith('mt_close_window', request)
      await vi.advanceTimersByTimeAsync(1)
      expect(invoke).toHaveBeenNthCalledWith(2, 'mt_cancel_window_close', request)
      expect(editor.tabs[0].locked).toBe(true)
      confirmCancellation(true)
      await outcome
      expect(editor.documentWindowClosing).toBe(false)
      expect(editor.tabs[0]).toMatchObject({ markdown: '# keep this draft', isSaved: false, locked: false })
    } finally {
      resolveClose()
      await pending.catch(() => {})
      vi.useRealTimers()
    }
  })

  it('retries cancellation when both original native responses are lost', async () => {
    vi.useFakeTimers()
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    const request = { request: 'close-with-two-lost-replies' }
    editor.tabs = [{ id: 'a', markdown: '# keep this draft', isSaved: false, locked: false }]
    let resolveClose
    vi.mocked(invoke)
      .mockImplementationOnce(() => new Promise(resolve => { resolveClose = resolve }))
      .mockImplementationOnce(() => new Promise(() => {}))
      .mockResolvedValueOnce(true)
    const pending = editor._commitDocumentWindow('mt_close_window', request)
    const outcome = expect(pending).rejects.toThrow('Native window close timed out and was cancelled')
    try {
      await vi.advanceTimersByTimeAsync(11_999)
      expect(invoke).toHaveBeenCalledTimes(2)
      expect(editor.tabs[0].locked).toBe(true)
      await vi.advanceTimersByTimeAsync(1)
      expect(invoke).toHaveBeenNthCalledWith(3, 'mt_cancel_window_close', request)
      await outcome
      expect(editor.documentWindowClosing).toBe(false)
      expect(editor.tabs[0]).toMatchObject({ markdown: '# keep this draft', isSaved: false, locked: false })
    } finally {
      resolveClose()
      await pending.catch(() => {})
      vi.useRealTimers()
    }
  })

  it('keeps input protected if native close was already accepted', async () => {
    vi.useFakeTimers()
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    const request = { request: 'close-already-accepted' }
    editor.tabs = [{ id: 'a', markdown: '# approved close', isSaved: false, locked: false }]
    let resolveClose
    vi.mocked(invoke)
      .mockImplementationOnce(() => new Promise(resolve => { resolveClose = resolve }))
      .mockResolvedValueOnce(false)
    const pending = editor._commitDocumentWindow('mt_close_window', request)
    try {
      await vi.advanceTimersByTimeAsync(10_000)
      expect(invoke).toHaveBeenNthCalledWith(2, 'mt_cancel_window_close', request)
      expect(editor.documentWindowClosing).toBe(true)
      expect(editor.tabs[0].locked).toBe(true)
    } finally {
      resolveClose()
      await pending
      vi.useRealTimers()
    }
  })

  it('returns the matching request token when an approved close reaches native code', async () => {
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    editor.REQUEST_DOCUMENT_OPERATION = vi.fn(async request => {
      await request.commit()
      return { status: 'completed' }
    })
    editor.LISTEN_FOR_CLOSE()
    const [, handler] = window.electron.ipcRenderer.on.mock.lastCall

    await handler(null, { request: 'close-approved' })

    expect(invoke).toHaveBeenCalledExactlyOnceWith('mt_close_window', { request: 'close-approved' })
  })

  it('keeps a declined close local and sends the refusal for the same native request', async () => {
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    editor.tabs = [{ id: 'a', markdown: '# keep this draft', isSaved: false, locked: false }]
    editor.REQUEST_DOCUMENT_OPERATION = vi.fn(async () => ({ status: 'cancelled' }))
    editor.LISTEN_FOR_CLOSE()
    const [, handler] = window.electron.ipcRenderer.on.mock.lastCall
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const responseError = new Error('Close coordinator disconnected')
    vi.mocked(invoke).mockRejectedValueOnce(responseError)
    try {
      await handler(null, { request: 'close-declined' })

      expect(invoke).toHaveBeenCalledExactlyOnceWith('mt_cancel_window_close', { request: 'close-declined' })
      expect(warning).toHaveBeenCalledWith('[EditorStore][windowClose][BLOCK_CANCEL_FAILED]', responseError)
      expect(editor.tabs[0]).toMatchObject({ markdown: '# keep this draft', isSaved: false, locked: false })
      expect(editor.documentWindowClosing).toBe(false)
    } finally {
      warning.mockRestore()
    }
  })
})

describe('Native editor session recovery', () => {
  it('stores the local session through the native snapshot transport', async () => {
    const pinia = setupTestPinia()
    setActivePinia(pinia)
    const { useProjectStore } = await import('@/store/project')
    const editor = useEditorStore()
    const savedFormat = { encoding: 'utf8', isBom: false, lineEnding: 'lf', finalNewline: 3 }
    const formatState = { encoding: { encoding: 'utf8', isBom: false }, lineEnding: 'lf', trimTrailingNewline: 3, savedFormat }
    const first = { ...formatState, id: 'first', pathname: '/workspace/first.md', markdown: '# first', isSaved: true }
    const second = {
      ...formatState, trimTrailingNewline: 1, id: 'second', pathname: '/workspace/second.md',
      markdown: '# live draft', isSaved: false
    }
    editor.tabs = [first, second]
    editor.currentFile = editor.tabs[1]
    useProjectStore().projectTrees = [{ pathname: '/workspace' }]
    window.electron.commitEditorSession = vi.fn(async () => {})

    await editor._saveSessionState()

    expect(window.electron.commitEditorSession).toHaveBeenCalledExactlyOnceWith({
      tabs: [first.pathname, second.pathname],
      active: second.pathname,
      folders: ['/workspace'],
      formats: [
        { pathname: first.pathname, dirty: false, format: savedFormat },
        { pathname: second.pathname, dirty: true, format: { ...savedFormat, finalNewline: 1 } }
      ]
    })
    expect(invoke).not.toHaveBeenCalledWith('mt_prefs_set_many', expect.anything())
  })

  it('offers the native paths on a primary launch with automatic restore disabled', async () => {
    setActivePinia(setupTestPinia())
    const { usePreferencesStore } = await import('@/store/preferences')
    const editor = useEditorStore()
    editor.nativeSessionRole = 'primary'
    usePreferencesStore().restoreSessionOnLaunch = false
    editor.START_SESSION_AUTOSAVE = vi.fn()
    const tabs = ['/workspace/primary.md', '/workspace/secondary.md']
    vi.mocked(invoke).mockResolvedValueOnce(tabs)

    await editor.BOOT_SESSION({ restore: true })

    expect(invoke).toHaveBeenCalledWith('mt_editor_restore_offer')
    expect(invoke).not.toHaveBeenCalledWith('mt_restore_editor_profile')
    expect(editor.coldStartSession).toEqual({ tabs })
    expect(editor.tabs).toEqual([])
    expect(editor.START_SESSION_AUTOSAVE).toHaveBeenCalledOnce()
  })

  it('keeps Last session available for a retry after native restore fails', async () => {
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    editor.nativeSessionRole = 'primary'
    const offer = { tabs: ['/workspace/primary.md', '/workspace/secondary.md'] }
    editor.coldStartSession = offer
    const error = new Error('native session storage was temporarily unavailable')
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
    vi.mocked(invoke).mockRejectedValueOnce(error)
    try {
      await expect(editor.RESTORE_SESSION()).resolves.toEqual({ folders: 0, tabs: 0, skipped: 0 })
      expect(editor.coldStartSession).toEqual(offer)
      expect(warning).toHaveBeenCalledWith('[EditorStore][bootSession][BLOCK_NATIVE_RESTORE_FAILED]', error)

      const restored = { folders: 0, tabs: 2, skipped: 0 }
      vi.mocked(invoke).mockResolvedValueOnce(restored)
      await expect(editor.RESTORE_SESSION()).resolves.toEqual(restored)
      expect(invoke).toHaveBeenLastCalledWith('mt_restore_editor_profile')
      expect(editor.coldStartSession).toBeNull()
    } finally {
      warning.mockRestore()
    }
  })

  it('leaves the Welcome offer unchanged when native restore has no surviving paths', async () => {
    setActivePinia(setupTestPinia())
    const { usePreferencesStore } = await import('@/store/preferences')
    const editor = useEditorStore()
    editor.nativeSessionRole = 'primary'
    usePreferencesStore().restoreSessionOnLaunch = false
    editor.START_SESSION_AUTOSAVE = vi.fn()
    vi.mocked(invoke).mockRejectedValueOnce(new Error('native offer temporarily unavailable'))

    await editor.BOOT_SESSION({ restore: true })

    expect(invoke).toHaveBeenCalledWith('mt_editor_restore_offer')
    expect(editor.START_SESSION_AUTOSAVE).toHaveBeenCalledOnce()
    expect(editor.coldStartSession).toBeNull()

    const offer = { tabs: ['/workspace/deleted.md'] }
    const verdict = { tabs: 0, folders: 0, skipped: 1 }
    editor.coldStartSession = offer
    vi.mocked(invoke).mockResolvedValueOnce(verdict)
    expect(await editor.RESTORE_SESSION()).toEqual(verdict)
    expect(editor.coldStartSession).toEqual(offer)
    expect(editor.tabs).toEqual([])
  })
})

describe('Native tab ownership across repeated opens and close', () => {
  it('adopts the Save As destination through the native transition before updating the tab', async () => {
    setActivePinia(setupTestPinia())
    const { createDocumentState } = await import('@/store/help')
    const { ipcDocumentSave } = await import('@/ipc/runtime/documentSave')
    const editor = useEditorStore()
    const source = '/workspace/original.md'
    const destination = '/workspace/copy.md'
    editor.tabs = [createDocumentState({
      pathname: source, filename: 'original.md', markdown: '# saved text',
      encoding: { encoding: 'utf8', isBom: false }, lineEnding: 'lf', trimTrailingNewline: 3
    }, 'owned')]
    const tab = editor.tabs[0]
    tab.nativeOpenTicket = 'original-ticket'
    editor.currentFile = tab
    const choose = vi.spyOn(ipcDocumentSave, 'chooseTarget')
      .mockImplementation(async request => ({ ...request, pathname: destination }))
    const write = vi.spyOn(ipcDocumentSave, 'writeSnapshot').mockImplementation(async request => ({
      ...request, pathname: destination, filename: 'copy.md', openTicket: 'destination-ticket'
    }))
    const atTransition = []
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command !== 'mt_document_transition') return undefined
      atTransition.push({ args, pathname: tab.pathname, ticket: tab.nativeOpenTicket })
      return true
    })
    try {
      expect(await editor.FILE_SAVE_AS()).toMatchObject({ status: 'completed' })

      expect(write).toHaveBeenCalledWith(expect.objectContaining({
        sourcePath: source, targetPath: destination, markdown: '# saved text', nativeOpenTicket: 'original-ticket'
      }))
      expect(atTransition).toEqual([{
        args: { ticket: 'destination-ticket', action: 'commit' }, pathname: source, ticket: 'original-ticket'
      }])
      expect(editor.currentFile).toMatchObject({
        id: 'owned', pathname: destination, nativeOpenTicket: 'destination-ticket', isSaved: true
      })
    } finally {
      choose.mockRestore()
      write.mockRestore()
    }
  })

  it('updates an already owned tab ticket while leaving its draft and the active tab intact', async () => {
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    const savedPath = '/workspace/buffer.md'
    const current = { id: 'current', pathname: '/workspace/current.md', markdown: '# current', isSaved: true }
    const owned = { id: 'owned', pathname: savedPath, markdown: '# live draft', isSaved: false, nativeOpenTicket: 'old-ticket' }
    editor.tabs = [current, owned]
    editor.currentFile = editor.tabs[0]
    const update = vi.spyOn(editor, 'UPDATE_CURRENT_FILE')
    const document = { pathname: savedPath, markdown: '# stored version' }

    await editor.NEW_TAB_WITH_CONTENT({ markdownDocument: document, selected: false, nativeOpenTicket: 'refreshed-ticket' })

    expect(update).not.toHaveBeenCalled()
    expect(editor.currentFile).toMatchObject(current)
    expect(editor.tabs).toEqual([current, { ...owned, nativeOpenTicket: 'refreshed-ticket' }])

    await editor.NEW_TAB_WITH_CONTENT({ markdownDocument: document, selected: false })
    expect(update).toHaveBeenCalledExactlyOnceWith(editor.tabs[1])
    expect(editor.currentFile).toMatchObject({ id: 'owned', markdown: '# live draft', isSaved: false })
    expect(editor.tabs).toHaveLength(2)
  })

  it('releases the ticket of a closed tab without reopening it when native release rejects', async () => {
    setActivePinia(setupTestPinia())
    const editor = useEditorStore()
    const current = { id: 'current', pathname: '/workspace/current.md', markdown: '# keep active', isSaved: true }
    const owned = { id: 'owned', pathname: '/workspace/buffer.md', markdown: '# closed', isSaved: true, nativeOpenTicket: 'owned-ticket' }
    editor.tabs = [current, owned]
    editor.currentFile = editor.tabs[0]
    const interruption = new Error('native release interrupted')
    vi.mocked(invoke).mockImplementation(async command => {
      if (command === 'mt_document_transition') throw interruption
      return undefined
    })
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
    try {
      editor.FORCE_CLOSE_TAB(owned, editor.displayedTabs, new Set([owned.id]), { recordHistory: false })

      await vi.waitFor(() => expect(warning).toHaveBeenCalledWith(
        '[editor][open-ownership][BLOCK_RELEASE_FAILED]', expect.objectContaining({
          command: 'mt::document::transition', cause: interruption
        })
      ))
      expect(invoke).toHaveBeenCalledWith('mt_document_transition', { ticket: 'owned-ticket', action: 'release' })
      expect(editor.tabs).toEqual([current])
      expect(editor.currentFile).toMatchObject(current)
    } finally {
      warning.mockRestore()
    }
  })
})

describe('Workspace watcher lifetime during editor teardown', () => {
  beforeEach(() => {
    window.path = path
  })

  it.each([
    ['create with a late success', 'create', true],
    ['modify with a late success', 'modify', true],
    ['modify with a late missing-file result', 'modify', false]
  ])('ignores %s from a previously closed root', async (_, kind, resolves) => {
    setActivePinia(setupTestPinia())
    const { useProjectStore } = await import('@/store/project')
    const { ipcFs, ipcWatch } = await import('@/ipc/runtime')
    const editor = useEditorStore()
    const project = useProjectStore()
    const root = path.resolve('/workspace', 'owned-root')
    const pathname = path.join(root, 'open.md')
    const latePath = path.join(root, 'created-after-reopen.md')
    editor.tabs = [{ id: 'local', pathname, markdown: '# local draft', isSaved: false }]
    const listener = vi.spyOn(ipcWatch, 'subscribe').mockImplementation(async () => vi.fn())
    let settleStat
    const pendingStat = new Promise((resolve, reject) => {
      settleStat = resolves ? () => resolve({ isFile: true }) : () => reject({ code: 'MT_FS_NOT_FOUND' })
    })
    const stat = vi.spyOn(ipcFs, 'stat').mockReturnValueOnce(pendingStat).mockResolvedValue({ isFile: true })
    const applyFileChange = vi.spyOn(editor, 'APPLY_FILE_CHANGE').mockImplementation(() => {})
    const treeEvent = vi.spyOn(project, '_processTreeEvent')
    try {
      project.ADD_PROJECT(root)
      const oldListener = listener.mock.calls[0][1]
      const arrived = oldListener({ kind, paths: [pathname] })
      await project.CLOSE_PROJECT(root)
      project.ADD_PROJECT(root)
      const newListener = listener.mock.calls[1][1]
      settleStat()
      await arrived
      await oldListener({ kind: 'create', paths: [latePath] })

      expect(stat).toHaveBeenCalledExactlyOnceWith(pathname)
      expect(treeEvent).not.toHaveBeenCalled()
      expect(applyFileChange).not.toHaveBeenCalled()
      expect(editor.tabs[0]).toMatchObject({ markdown: '# local draft', isSaved: false })

      await newListener({ kind: 'create', paths: [latePath] })
      expect(treeEvent).toHaveBeenCalledWith('add', expect.objectContaining({
        pathname: latePath, name: 'created-after-reopen.md'
      }))
      expect(project.projectTrees.map(tree => tree.pathname)).toEqual([root])
    } finally {
      await project.CLOSE_PROJECT(root)
      treeEvent.mockRestore()
      applyFileChange.mockRestore()
      stat.mockRestore()
      listener.mockRestore()
    }
  })

  it('keeps the workspace and its draft unchanged while the native editor is closing', async () => {
    setActivePinia(setupTestPinia())
    const { useProjectStore } = await import('@/store/project')
    const { ipcWatch } = await import('@/ipc/runtime')
    const editor = useEditorStore()
    const project = useProjectStore()
    const root = path.resolve('/workspace', 'current-root')
    const nextRoot = path.resolve('/workspace', 'other-root')
    const draft = { id: 'draft', pathname: path.join(root, 'local.md'), markdown: '# own draft', isSaved: false }
    editor.tabs = [draft]
    const release = vi.fn()
    const listener = vi.spyOn(ipcWatch, 'subscribe').mockResolvedValue(release)
    try {
      project.ADD_PROJECT(root)
      await Promise.resolve()
      editor.documentWindowClosing = true
      await project.CLOSE_PROJECT(root)
      await project.OPEN_RECENT_FOLDER(nextRoot)

      expect(project.projectTrees.map(tree => tree.pathname)).toEqual([root])
      expect(editor.tabs).toEqual([draft])
      expect(release).not.toHaveBeenCalled()
      expect(invoke).not.toHaveBeenCalledWith('mt_close_project_root', { pathname: root })
      expect(invoke).not.toHaveBeenCalledWith('mt_walk_project', { path: nextRoot })

      editor.documentWindowClosing = false
      await project.CLOSE_PROJECT(root)
      expect(release).toHaveBeenCalledOnce()
      expect(invoke).toHaveBeenCalledWith('mt_close_project_root', { pathname: root })
      expect(editor.tabs).toEqual([draft])
    } finally {
      editor.documentWindowClosing = false
      await project.CLOSE_PROJECT(root)
      listener.mockRestore()
    }
  })

  it('keeps a replacement subscription when the retired subscription rejects late', async () => {
    setActivePinia(setupTestPinia())
    const { useProjectStore } = await import('@/store/project')
    const { ipcFs, ipcWatch } = await import('@/ipc/runtime')
    const project = useProjectStore()
    const root = path.resolve('/workspace', 'reopened-root')
    const pathname = path.join(root, 'next.md')
    const failure = new Error('retired subscription failed')
    let rejectRetired
    const pending = new Promise((_resolve, reject) => { rejectRetired = reject })
    const release = vi.fn()
    const subscribe = vi.spyOn(ipcWatch, 'subscribe').mockReturnValueOnce(pending).mockResolvedValueOnce(release)
    const stat = vi.spyOn(ipcFs, 'stat').mockResolvedValueOnce({ isFile: true })
    const treeEvent = vi.spyOn(project, '_processTreeEvent')
    const log = vi.spyOn(console, 'error').mockImplementation(() => {})
    try {
      project.ADD_PROJECT(root)
      await project.CLOSE_PROJECT(root)
      project.ADD_PROJECT(root)
      rejectRetired(failure)
      await vi.waitFor(() => expect(log).toHaveBeenCalledWith(
        `[ProjectStore][Watcher][SUBSCRIBE_FAILED] root=${root}`, failure
      ))

      const onCurrent = subscribe.mock.calls[1][1]
      await onCurrent({ kind: 'create', paths: [pathname] })
      expect(treeEvent).toHaveBeenCalledWith('add', expect.objectContaining({ pathname }))
      expect(release).not.toHaveBeenCalled()
      await project.CLOSE_PROJECT(root)
      expect(release).toHaveBeenCalledOnce()
    } finally {
      await project.CLOSE_PROJECT(root)
      log.mockRestore()
      treeEvent.mockRestore()
      stat.mockRestore()
      subscribe.mockRestore()
    }
  })

  it.each([
    ['a temporarily inaccessible file', false, false, { code: 'MT_FS_PERMISSION' }],
    ['a stat rejection without an error payload', false, false, null],
    ['a path that now names a directory', true, true, undefined]
  ])('handles a remove event for %s without deleting the tree entry', async (_, pathIsDirectory, unlinkTab, error) => {
    setActivePinia(setupTestPinia())
    const { useProjectStore } = await import('@/store/project')
    const { ipcFs, ipcWatch } = await import('@/ipc/runtime')
    const editor = useEditorStore()
    const project = useProjectStore()
    const root = path.resolve('/workspace', 'reconcile-root')
    const pathname = path.join(root, 'open.md')
    editor.tabs = [{ id: 'local', pathname, markdown: '# keep this draft', isSaved: false }]
    const subscribe = vi.spyOn(ipcWatch, 'subscribe').mockResolvedValue(vi.fn())
    const stat = vi.spyOn(ipcFs, 'stat')
    if (pathIsDirectory) stat.mockResolvedValueOnce({ isFile: false, isDirectory: true })
    else stat.mockRejectedValueOnce(error)
    const fileChange = vi.spyOn(editor, 'APPLY_FILE_CHANGE').mockImplementation(() => {})
    const treeEvent = vi.spyOn(project, '_processTreeEvent')
    try {
      project.ADD_PROJECT(root)
      await subscribe.mock.calls[0][1]({ kind: 'remove', paths: [pathname] })

      expect(stat).toHaveBeenCalledExactlyOnceWith(pathname)
      expect(treeEvent).not.toHaveBeenCalled()
      if (unlinkTab) expect(fileChange).toHaveBeenCalledExactlyOnceWith('unlink', { pathname })
      else expect(fileChange).not.toHaveBeenCalled()
      expect(editor.tabs[0]).toMatchObject({ markdown: '# keep this draft', isSaved: false })
    } finally {
      await project.CLOSE_PROJECT(root)
      treeEvent.mockRestore()
      fileChange.mockRestore()
      stat.mockRestore()
      subscribe.mockRestore()
    }
  })
})

describe('Standalone file watcher reconciliation', () => {
  it('keeps the open file after an inaccessible stat and still handles a later confirmed removal', async () => {
    setActivePinia(setupTestPinia())
    window.path = path
    const { ipcFs, ipcWatch } = await import('@/ipc/runtime')
    const editor = useEditorStore()
    const pathname = path.resolve('/workspace', 'standalone.md')
    const draft = { id: 'standalone', pathname, markdown: '# keep the open draft', isSaved: false }
    editor.tabs = [draft]
    const dispose = vi.fn()
    const subscribe = vi.spyOn(ipcWatch, 'subscribe').mockResolvedValue(dispose)
    const stat = vi.spyOn(ipcFs, 'stat')
      .mockRejectedValueOnce({ code: 'MT_FS_PERMISSION' })
      .mockRejectedValueOnce({ code: 'MT_FS_NOT_FOUND' })
    const change = vi.spyOn(editor, 'APPLY_FILE_CHANGE').mockImplementation(() => {})
    try {
      editor._subscribeFileWatch(pathname)
      const [folder, onEvent, options] = subscribe.mock.calls[0]
      expect(folder).toBe(path.dirname(pathname))
      expect(options).toMatchObject({ recursive: false })
      await onEvent({ kind: 'remove', paths: [pathname] })
      expect(stat).toHaveBeenCalledExactlyOnceWith(pathname)
      expect(change).not.toHaveBeenCalled()
      expect(editor.tabs).toEqual([draft])

      await onEvent({ kind: 'remove', paths: [pathname] })
      expect(change).toHaveBeenCalledExactlyOnceWith('unlink', { pathname })
    } finally {
      editor.tabs = []
      editor._unsubscribeFileWatch(pathname)
      change.mockRestore()
      stat.mockRestore()
      subscribe.mockRestore()
    }
    expect(dispose).toHaveBeenCalledOnce()
  })
})
