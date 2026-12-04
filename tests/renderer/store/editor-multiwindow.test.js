import { describe, expect, it, vi } from 'vitest'
import { createDocumentOperations } from '@/util/documentOperations'
import { setActivePinia } from 'pinia'
import { setupTestPinia } from '../pinia'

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
  return { source, target, tab, tabs, deps, save: () => operations.save(owner, { saveAs: true }) }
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
})

describe('App Quit preparation', () => {
  it('unlocks an approved window on the matching rollback and preserves its draft', async () => {
    setActivePinia(setupTestPinia())
    const { useEditorStore } = await import('@/store/editor')
    const { invoke } = await import('@tauri-apps/api/core')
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
