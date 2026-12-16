// FILE: tests/renderer/util/cliBridge.test.js
// START_MODULE_CONTRACT
//   PURPOSE: Pin the renderer side of `mark cli`: read ops, heading and line navigation,
//            the no-edit guarantee, text caps and the request/reply wiring.
//   SCOPE: createCliHandlers, parseHeadings, capUtf8, installCliBridge against fake stores.
//   DEPENDS: src/renderer/src/util/cliBridge.js
//   LINKS: .grace/changes/archive/C-AGENT-CLI/spec.xml R-6, R-12, R-13; V-M-011.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   sha - deterministic hash stand-in
//   makeTab - fake editor tab
//   setup - fake stores, bus and disk around the handlers
// END_MODULE_MAP
import { describe, it, expect, vi } from 'vitest'
import { createCliHandlers, installCliBridge, parseHeadings, findHeading, capUtf8, toLineColumn, normalizePath } from '@/util/cliBridge'

const sha = async (text) => `h(${text.length}:${text})`

const makeTab = (over = {}) => ({
  id: 't1', pathname: '/w/a.md', filename: 'a.md', isSaved: true, previewMode: false,
  markdown: '# Intro\n\nHello\n\n## Setup Steps\n\ntext\n', scrollTop: 40, muyaIndexCursor: null, ...over
})

const setup = (tabs, { current = tabs[0], disk = {}, goto } = {}) => {
  const editor = {
    tabs, displayedTabs: tabs, currentFile: current,
    UPDATE_CURRENT_FILE: vi.fn((tab) => { editor.currentFile = tab }),
    // Guards: any write through these would be a contract violation.
    FILE_SAVE: vi.fn(), LISTEN_FOR_CONTENT_CHANGE: vi.fn()
  }
  const project = { projectTrees: [{ pathname: '/w', name: 'w' }, { pathname: '/other', name: 'other' }] }
  const pinned = { isKnownMissing: (path) => path === '/w/gone.md' }
  const bus = {
    emit: vi.fn((event, payload) => {
      if (event === 'mt::cli-goto-line') goto?.(payload)
    })
  }
  const readFile = vi.fn(async (path) => {
    if (!(path in disk)) throw new Error('MT_FS_NOT_FOUND')
    return disk[path]
  })
  const handlers = createCliHandlers({ editor, project, pinned, bus, readFile, sha256: sha, sleep: async () => {} })
  return { editor, bus, readFile, handlers }
}

describe('parseHeadings', () => {
  it('finds ATX and setext headings with 1-based lines and github slugs', () => {
    const headings = parseHeadings('# Intro\n\nSetext\n======\n\n## Setup Steps ##\n')
    expect(headings.map((h) => [h.text, h.level, h.line, h.slug])).toEqual([
      ['Intro', 1, 1, 'intro'], ['Setext', 1, 3, 'setext'], ['Setup Steps', 2, 6, 'setup-steps']
    ])
  })
  it('ignores fenced code and front matter', () => {
    const headings = parseHeadings('---\ntitle: x\n# not a heading\n---\n# Real\n```\n# code\n```\n~~~\n## tilde\n~~~\n')
    expect(headings.map((h) => h.text)).toEqual(['Real'])
  })
  it('matches by slug first, then exact text, listing the rest', () => {
    const headings = parseHeadings('# Setup\n\n## Setup\n\n# setup-steps\n')
    const found = findHeading(headings, 'setup')
    expect(found.first.line).toBe(1)
    expect(found.rest.map((h) => h.line)).toEqual([3])
    expect(findHeading(headings, 'Setup').first.line).toBe(1)
    expect(findHeading(headings, '#setup').first.line).toBe(1)
    expect(findHeading(headings, 'nope').first).toBeNull()
  })
})

describe('Windows verbatim paths', () => {
  it('strips the verbatim prefix only where it is safe', () => {
    expect(normalizePath('\\\\?\\D:\\dir\\a.md')).toBe('D:\\dir\\a.md')
    expect(normalizePath('\\\\?\\UNC\\server\\share\\a.md')).toBe('\\\\server\\share\\a.md')
    expect(normalizePath('\\\\?\\Volume{1}\\a.md')).toBe('\\\\?\\Volume{1}\\a.md')
    expect(normalizePath('/Users/me/a.md')).toBe('/Users/me/a.md')
    expect(normalizePath(null)).toBe(null)
  })

  it('finds and lists a document whose stored path has the prefix', async () => {
    const tab = makeTab({ pathname: '\\\\?\\D:\\w\\a.md' })
    const { handlers } = setup([tab])
    expect((await handlers.handle('find-doc', { path: 'D:\\w\\a.md' })).result).toMatchObject({ found: true, path: 'D:\\w\\a.md' })
    expect((await handlers.handle('docs')).result.documents[0].path).toBe('D:\\w\\a.md')
  })
})

describe('text helpers', () => {
  it('caps on a character boundary and flags truncation', () => {
    expect(capUtf8('abc', 10)).toEqual({ text: 'abc', truncated: false })
    expect(capUtf8('aé€😀', 4)).toEqual({ text: 'aé', truncated: true })
    expect(capUtf8('😀😀', 4)).toEqual({ text: '😀', truncated: true })
  })
  it('counts columns in Unicode scalar values', () => {
    expect(toLineColumn(['a😀b'], { line: 0, ch: 3 })).toEqual({ line: 1, column: 3 })
    expect(toLineColumn(['x'], { line: 9, ch: 0 })).toEqual({ line: 1, column: 1 })
  })
})

describe('read ops', () => {
  it('workspaces lists the roots in order', async () => {
    const { handlers } = setup([makeTab()])
    expect(await handlers.handle('workspaces')).toEqual({ ok: true, result: { roots: [{ path: '/w', name: 'w' }, { path: '/other', name: 'other' }] } })
  })

  it('docs lists documents in tab order with their flags', async () => {
    const tabs = [makeTab(), makeTab({ id: 't2', pathname: '', filename: 'Untitled-1', isSaved: false }), makeTab({ id: 't3', pathname: '/w/gone.md', filename: 'gone.md', previewMode: true })]
    const { handlers } = setup(tabs)
    const { result } = await handlers.handle('docs')
    expect(result.documents.map((d) => d.documentId)).toEqual(['t1', 't2', 't3'])
    expect(result.documents[0]).toMatchObject({ path: '/w/a.md', title: 'a.md', dirty: false, active: true, preview: false })
    expect(result.documents[1]).toMatchObject({ path: null, dirty: true, active: false })
    expect(result.documents[2]).toMatchObject({ preview: true, readOnly: true, missingOnDisk: true })
  })

  it('active reports cursor, selection, scroll and hashes against the disk', async () => {
    const tab = makeTab({ muyaIndexCursor: { anchor: { line: 2, ch: 1 }, focus: { line: 2, ch: 4 } } })
    const { handlers, bus } = setup([tab], { disk: { '/w/a.md': tab.markdown } })
    const { result } = await handlers.handle('active', { text: false })
    const doc = result.document
    expect(bus.emit).toHaveBeenCalledWith('mt::collect-position', { id: 't1' })
    expect(doc.cursor).toEqual({ line: 3, column: 5 })
    expect(doc.selection).toEqual({ start: { line: 3, column: 2 }, end: { line: 3, column: 5 }, empty: false })
    expect(doc.scroll).toEqual({ top: 40 })
    expect(doc.diskDiffers).toBe(false)
    expect(doc.bufferHash).toBe(doc.diskHash)
    expect('text' in doc).toBe(false)
  })

  it('active flags a dirty buffer whose text differs from the disk, ignoring CRLF and BOM', async () => {
    const tab = makeTab({ isSaved: false, markdown: '# Intro\nedited\n' })
    const { handlers } = setup([tab], { disk: { '/w/a.md': '﻿# Intro\r\nedited\r\n' } })
    expect((await handlers.handle('active')).result.document.diskDiffers).toBe(false)
    const second = setup([makeTab({ isSaved: false, markdown: '# Intro\nedited more\n' })], { disk: { '/w/a.md': '# Intro\nedited\n' } })
    const doc = (await second.handlers.handle('active')).result.document
    expect(doc).toMatchObject({ dirty: true, diskDiffers: true })
  })

  it('active returns text only on request, capped, with the truncated flag and the selection text', async () => {
    const tab = makeTab({ markdown: 'abcdefghij\nsecond', muyaIndexCursor: { anchor: { line: 0, ch: 2 }, focus: { line: 1, ch: 3 } } })
    const { handlers } = setup([tab])
    const full = (await handlers.handle('active', { text: true, textCapBytes: 1000 })).result.document
    expect(full.text).toBe('abcdefghij\nsecond')
    expect(full.truncated).toBe(false)
    expect(full.selection.text).toBe('cdefghij\nsec')
    const cut = (await handlers.handle('active', { text: true, textCapBytes: 5 })).result.document
    expect(cut.text).toBe('abcde')
    expect(cut.truncated).toBe(true)
    expect(cut.selection.truncated).toBe(true)
  })

  it('active with a missing or unreadable file reports null disk fields, and with no tab a null document', async () => {
    const { handlers } = setup([makeTab({ pathname: '/w/nofile.md' })])
    const doc = (await handlers.handle('active')).result.document
    expect(doc.diskHash).toBeNull()
    expect(doc.diskDiffers).toBeNull()
    const empty = setup([], { current: {} })
    expect((await empty.handlers.handle('active')).result).toEqual({ document: null })
  })

  it('find-doc answers by path or id', async () => {
    const { handlers } = setup([makeTab()])
    expect((await handlers.handle('find-doc', { path: '/w/a.md' })).result).toEqual({ found: true, documentId: 't1', path: '/w/a.md' })
    expect((await handlers.handle('find-doc', { documentId: 't1' })).result.found).toBe(true)
    expect((await handlers.handle('find-doc', { path: '/nope.md' })).result).toEqual({ found: false })
  })

  it('unknown operations are a protocol mismatch and a throwing store is a failure', async () => {
    const { handlers, editor } = setup([makeTab()])
    expect((await handlers.handle('teleport')).error.code).toBe('protocol_mismatch')
    Object.defineProperty(editor, 'displayedTabs', { get() { throw new Error('boom') } })
    expect((await handlers.handle('docs')).error.code).toBe('failure')
  })
})

describe('navigation', () => {
  const answerWith = (cursor) => (payload) => payload.respond({ ok: true, cursor })

  it('goto --heading places the cursor on the heading line and reports it', async () => {
    const goto = vi.fn(answerWith({ line: 4, ch: 0 }))
    const { handlers, editor } = setup([makeTab()], { goto })
    const { result } = await handlers.handle('goto', { documentId: null, heading: 'setup-steps' })
    expect(goto).toHaveBeenCalledWith(expect.objectContaining({ id: 't1', line: 4 }))
    expect(result).toMatchObject({ documentId: 't1', line: 5, column: 1, heading: { text: 'Setup Steps', level: 2, line: 5 } })
    expect(editor.UPDATE_CURRENT_FILE).not.toHaveBeenCalled()
  })

  it('goto lists further heading matches after the first', async () => {
    const { handlers } = setup([makeTab({ markdown: '# A\n\n## A\n' })], { goto: answerWith({ line: 0, ch: 0 }) })
    const { result } = await handlers.handle('goto', { heading: 'a' })
    expect(result.matches).toEqual([{ text: 'A', level: 2, line: 3, slug: 'a' }])
  })

  it('a missing heading or out-of-range line is not_found and changes nothing', async () => {
    const goto = vi.fn()
    const tabs = [makeTab(), makeTab({ id: 't2', pathname: '/w/b.md' })]
    const { handlers, editor } = setup(tabs, { goto })
    const missing = await handlers.handle('goto', { documentId: 't2', heading: 'Nope' })
    expect(missing.error.code).toBe('not_found')
    expect(missing.error.hint).toContain('Intro')
    const range = await handlers.handle('goto', { line: 999 })
    expect(range.error.code).toBe('not_found')
    expect(range.error.message).toContain('has 7 lines')
    expect((await handlers.handle('goto', { line: 8 })).error.code).toBe('not_found')
    expect((await handlers.handle('goto', { line: 0 })).error.code).toBe('not_found')
    expect((await handlers.handle('goto', { documentId: 'zz', line: 1 })).error.code).toBe('not_found')
    expect(goto).not.toHaveBeenCalled()
    expect(editor.UPDATE_CURRENT_FILE).not.toHaveBeenCalled()
  })

  it('goto in another document activates its tab first and never edits', async () => {
    const tabs = [makeTab(), makeTab({ id: 't2', pathname: '/w/b.md', markdown: 'one\ntwo\nthree' })]
    const { handlers, editor } = setup(tabs, { goto: answerWith({ line: 2, ch: 1 }) })
    const { result } = await handlers.handle('goto', { documentId: 't2', line: 3 })
    expect(editor.UPDATE_CURRENT_FILE).toHaveBeenCalledWith(tabs[1])
    expect(result).toMatchObject({ documentId: 't2', line: 3, column: 2 })
    expect(editor.FILE_SAVE).not.toHaveBeenCalled()
    expect(editor.LISTEN_FOR_CONTENT_CHANGE).not.toHaveBeenCalled()
    expect(tabs[1].isSaved).toBe(true)
    expect(tabs[1].markdown).toBe('one\ntwo\nthree')
  })

  it('open-style goto without a target only activates and reports the stored cursor', async () => {
    const tabs = [makeTab(), makeTab({ id: 't2', pathname: '/w/b.md', muyaIndexCursor: { anchor: { line: 0, ch: 0 }, focus: { line: 0, ch: 0 } } })]
    const { handlers, editor } = setup(tabs)
    const { result } = await handlers.handle('goto', { path: '/w/b.md', activate: true })
    expect(editor.UPDATE_CURRENT_FILE).toHaveBeenCalledWith(tabs[1])
    expect(result.cursor).toEqual({ line: 1, column: 1 })
  })

  it('an editor surface that never answers is busy; a refused mapping is a failure', async () => {
    vi.useFakeTimers()
    const silent = setup([makeTab()])
    const pending = silent.handlers.handle('goto', { line: 1 })
    pending.catch(() => {})
    const real = Date.now
    let now = real()
    Date.now = () => (now += 1500)
    const outcome = await pending
    Date.now = real
    vi.useRealTimers()
    expect(outcome.error.code).toBe('busy')
    const refusing = setup([makeTab()], { goto: (payload) => payload.respond({ ok: false }) })
    expect((await refusing.handlers.handle('goto', { line: 1 })).error.code).toBe('failure')
  })
})

describe('installCliBridge', () => {
  it('answers each request through mt::cli_reply and ignores payloads without an id', async () => {
    let listener
    const listenEditorEvent = vi.fn(async (channel, handler) => { listener = { channel, handler } })
    const ipcInvoke = vi.fn(async () => true)
    const handlers = { handle: vi.fn(async () => ({ ok: true, result: { documents: [] } })) }
    await installCliBridge({ listenEditorEvent, ipcInvoke, handlers })
    expect(listener.channel).toBe('mt::cli-request')
    await listener.handler({ payload: { requestId: 'cli-1', op: 'docs', args: {} } })
    expect(handlers.handle).toHaveBeenCalledWith('docs', {})
    expect(ipcInvoke).toHaveBeenCalledWith('mt::cli_reply', { requestId: 'cli-1', response: { ok: true, result: { documents: [] } } })
    await listener.handler({ payload: null })
    await listener.handler({ payload: { op: 'docs' } })
    expect(ipcInvoke).toHaveBeenCalledTimes(1)
  })

  it('swallows a reply that native already expired', async () => {
    let handler
    await installCliBridge({
      listenEditorEvent: async (_c, h) => { handler = h },
      ipcInvoke: async () => { throw new Error('gone') },
      handlers: { handle: async () => ({ ok: true, result: {} }) }
    })
    await expect(handler({ payload: { requestId: 'x', op: 'docs' } })).resolves.toBeUndefined()
  })
})
