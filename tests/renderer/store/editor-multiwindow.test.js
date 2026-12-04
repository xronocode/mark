import { describe, expect, it, vi } from 'vitest'
import { createDocumentOperations } from '@/util/documentOperations'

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
})
