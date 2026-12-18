// FILE: src/renderer/src/util/cliBridge.js
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Renderer side of `mark cli`: answer native requests about this window's open
//            documents, active buffer, cursor and workspace roots, and navigate by line or heading.
//   SCOPE:   Reads the editor, project and pinned stores and the live editor cursor; moves the
//            cursor and the selected tab. Never edits text, saves, closes, or marks a document dirty.
//            Native owns timeouts, correlation and window resolution; this module only answers.
//   DEPENDS: stores (editor, project, pinned), bus, fs read, muya GitHub slug, ipcInvoke (mt::cli_reply).
//   LINKS:   .grace/changes/archive/C-AGENT-CLI/spec.xml R-6, R-12, R-13; .grace/verification/runtime.xml V-M-011.
//   ROLE:    RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   parseHeadings - ATX and setext headings of a markdown text with their 1-based lines
//   findHeading - slug-first, then exact-text heading lookup with the remaining matches
//   toLineColumn - muya index point to a 1-based line and a scalar-value column
//   normalizePath - drop the Windows verbatim prefix from a path
//   capUtf8 - cut text at a UTF-8 byte cap on a character boundary
//   createCliHandlers - the op table (workspaces, docs, active, find-doc, goto)
//   installCliBridge - subscribe to mt::cli-request and reply through mt::cli_reply
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - 2026-12-16 C-AGENT-CLI T-030..T-050: initial bridge, read ops and navigation.
// END_CHANGE_SUMMARY

import { generateGithubSlug } from 'muya/lib/utils/url'

const ok = (result) => ({ ok: true, result })
const fail = (code, message, hint = '') => ({ ok: false, error: { code, message, hint } })

const NAVIGATION_WAIT_MS = 4000
const NAVIGATION_POLL_MS = 50

// START_BLOCK_HEADINGS
const ATX = /^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$/
const FENCE = /^ {0,3}(```+|~~~+)/

/**
 * Headings of a markdown text, outside fenced code and front matter.
 * Returns [{ text, level, line, slug }] with 1-based lines.
 */
export const parseHeadings = (markdown) => {
  const lines = String(markdown ?? '').split('\n')
  const headings = []
  let fence = null
  let index = 0
  if (lines[0] === '---') {
    const close = lines.indexOf('---', 1)
    if (close > 0) index = close + 1
  }
  for (; index < lines.length; index++) {
    const line = lines[index]
    const fenceMatch = FENCE.exec(line)
    if (fenceMatch) {
      const marker = fenceMatch[1][0]
      if (fence === null) fence = marker
      else if (fence === marker) fence = null
      continue
    }
    if (fence !== null) continue
    const atx = ATX.exec(line)
    if (atx) {
      const text = (atx[2] || '').trim()
      headings.push({ text, level: atx[1].length, line: index + 1, slug: generateGithubSlug(text) })
      continue
    }
    const next = lines[index + 1]
    if (next !== undefined && line.trim() !== '' && !/^\s*([-*+]|\d+[.)])\s/.test(line) && !/^\s*>/.test(line)) {
      const setext = /^ {0,3}(=+|-+)[ \t]*$/.exec(next)
      if (setext) {
        const text = line.trim()
        headings.push({ text, level: setext[1][0] === '=' ? 1 : 2, line: index + 1, slug: generateGithubSlug(text) })
        index++
      }
    }
  }
  return headings
}

const describeHeading = ({ text, level, line, slug }) => ({ text, level, line, slug })

/** Slug first, then exact text; the first match wins and the rest are listed. */
export const findHeading = (headings, wanted) => {
  const query = String(wanted ?? '').trim().replace(/^#/, '')
  const bySlug = headings.filter((heading) => heading.slug === query)
  const matches = bySlug.length > 0 ? bySlug : headings.filter((heading) => heading.text === query)
  return { first: matches[0] || null, rest: matches.slice(1) }
}
// END_BLOCK_HEADINGS

// START_BLOCK_PATHS
/** Windows canonical paths may carry the verbatim prefix; the contract uses the ordinary spelling. */
export const normalizePath = (path) => {
  if (typeof path !== 'string') return path
  if (path.startsWith('\\\\?\\UNC\\')) return `\\\\${path.slice(8)}`
  if (/^\\\\\?\\[A-Za-z]:\\/.test(path)) return path.slice(4)
  return path
}
// END_BLOCK_PATHS

// START_BLOCK_TEXT_HELPERS
/** Cut `text` to at most `capBytes` UTF-8 bytes on a character boundary. */
export const capUtf8 = (text, capBytes) => {
  const encoder = new TextEncoder()
  if (encoder.encode(text).length <= capBytes) return { text, truncated: false }
  let used = 0
  let end = 0
  for (const character of text) {
    const size = encoder.encode(character).length
    if (used + size > capBytes) break
    used += size
    end += character.length
  }
  return { text: text.slice(0, end), truncated: true }
}

const normalizeForHash = (text) => String(text ?? '').replace(/^﻿/, '').replace(/\r\n/g, '\n')

const defaultSha256 = async (text) => {
  const digest = await globalThis.crypto.subtle.digest('SHA-256', new TextEncoder().encode(text))
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, '0')).join('')
}

/** Cursor point from a muya index point: 1-based line, column in Unicode scalar values. */
export const toLineColumn = (lines, point) => {
  const line = Math.max(0, Math.min(point?.line ?? 0, Math.max(0, lines.length - 1)))
  const text = lines[line] ?? ''
  const ch = Math.max(0, point?.ch ?? 0)
  return { line: line + 1, column: [...text.slice(0, ch)].length + 1 }
}
// END_BLOCK_TEXT_HELPERS

// START_BLOCK_HANDLERS
export const createCliHandlers = ({
  editor, project, pinned, bus, readFile,
  sha256 = defaultSha256,
  sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
}) => {
  const tabs = () => (Array.isArray(editor.displayedTabs) ? editor.displayedTabs : editor.tabs || [])
  const current = () => (editor.currentFile && editor.currentFile.id ? editor.currentFile : null)
  const byId = (id) => (editor.tabs || []).find((tab) => tab.id === id) || null
  const byPath = (path) => (editor.tabs || []).find((tab) => tab.pathname && normalizePath(tab.pathname) === normalizePath(path)) || null

  const summary = (tab) => ({
    documentId: tab.id,
    path: tab.pathname ? normalizePath(tab.pathname) : null,
    title: tab.filename || '',
    dirty: tab.isSaved === false,
    active: current()?.id === tab.id,
    preview: !!tab.previewMode,
    readOnly: !!tab.previewMode,
    missingOnDisk: !!(tab.pathname && pinned?.isKnownMissing?.(tab.pathname))
  })

  const workspaces = () => ok({
    roots: (project.projectTrees || []).map((root) => ({ path: root.pathname, name: root.name }))
  })

  const docs = () => ok({ documents: tabs().map(summary) })

  const findDoc = (args) => {
    const tab = args.documentId ? byId(args.documentId) : byPath(args.path)
    return ok(tab ? { found: true, documentId: tab.id, path: tab.pathname ? normalizePath(tab.pathname) : null } : { found: false })
  }

  const liveCursor = (tab) => {
    if (current()?.id === tab.id) bus.emit('mt::collect-position', { id: tab.id })
    return tab.muyaIndexCursor && tab.muyaIndexCursor.anchor && tab.muyaIndexCursor.focus ? tab.muyaIndexCursor : null
  }

  const describeCursor = (tab) => {
    const lines = String(tab.markdown ?? '').split('\n')
    const cursor = liveCursor(tab)
    if (!cursor) return { lines, cursor: { line: 1, column: 1 }, selection: null }
    const anchor = toLineColumn(lines, cursor.anchor)
    const focus = toLineColumn(lines, cursor.focus)
    const before = anchor.line < focus.line || (anchor.line === focus.line && anchor.column <= focus.column)
    const start = before ? { raw: cursor.anchor, point: anchor } : { raw: cursor.focus, point: focus }
    const end = before ? { raw: cursor.focus, point: focus } : { raw: cursor.anchor, point: anchor }
    const empty = anchor.line === focus.line && anchor.column === focus.column
    return {
      lines,
      cursor: focus,
      selection: { start: start.point, end: end.point, empty, rawStart: start.raw, rawEnd: end.raw }
    }
  }

  const selectionText = (tab, selection) => {
    const lines = String(tab.markdown ?? '').split('\n')
    const startLine = Math.max(0, selection.rawStart.line)
    const endLine = Math.max(startLine, selection.rawEnd.line)
    if (startLine === endLine) return (lines[startLine] ?? '').slice(selection.rawStart.ch, selection.rawEnd.ch)
    const parts = [(lines[startLine] ?? '').slice(selection.rawStart.ch)]
    for (let line = startLine + 1; line < endLine; line++) parts.push(lines[line] ?? '')
    parts.push((lines[endLine] ?? '').slice(0, selection.rawEnd.ch))
    return parts.join('\n')
  }

  const active = async (args) => {
    const tab = current()
    if (!tab) return ok({ document: null })
    const { cursor, selection } = describeCursor(tab)
    const wantText = args.text === true
    const cap = Number.isFinite(args.textCapBytes) ? args.textCapBytes : 262144
    const markdown = String(tab.markdown ?? '')
    const document = {
      ...summary(tab),
      cursor,
      selection: selection
        ? { start: selection.start, end: selection.end, empty: selection.empty }
        : { start: cursor, end: cursor, empty: true },
      scroll: { top: typeof tab.scrollTop === 'number' ? tab.scrollTop : 0 },
      bufferHash: `sha256:${await sha256(normalizeForHash(markdown))}`,
      diskHash: null,
      diskDiffers: null
    }
    if (tab.pathname) {
      try {
        const disk = await readFile(tab.pathname)
        document.diskHash = `sha256:${await sha256(normalizeForHash(disk))}`
        document.diskDiffers = document.diskHash !== document.bufferHash
      } catch (error) {
        document.diskHash = null
        document.diskDiffers = null
      }
    }
    if (wantText) {
      const capped = capUtf8(markdown, cap)
      document.text = capped.text
      document.truncated = capped.truncated
      if (selection && !selection.empty) {
        const selected = capUtf8(selectionText(tab, selection), cap)
        document.selection.text = selected.text
        document.selection.truncated = selected.truncated
      }
    }
    return ok({ document })
  }

  // Wait until the editor surface has rendered the tab and answers the cursor request.
  const placeCursor = async (tab, line0) => {
    const deadline = Date.now() + NAVIGATION_WAIT_MS
    for (;;) {
      let answer = null
      bus.emit('mt::cli-goto-line', { id: tab.id, line: line0, respond: (value) => { answer = value } })
      if (answer) return answer
      if (Date.now() >= deadline) return null
      await sleep(NAVIGATION_POLL_MS)
    }
  }

  const goto = async (args) => {
    let tab
    if (args.documentId) tab = byId(args.documentId)
    else if (args.path) tab = byPath(args.path)
    else tab = current()
    if (!tab) return fail('not_found', 'no such open document', 'List documents with `mark cli docs`.')
    const markdown = String(tab.markdown ?? '')
    const lines = markdown.split('\n')
    let target0 = null
    let heading = null
    let rest = []
    // Validate first: a missing heading or an out-of-range line changes nothing.
    // A final newline ends the last line; it does not start another one.
    const lineCount = markdown.endsWith('\n') ? lines.length - 1 : lines.length
    if (typeof args.line === 'number') {
      if (args.line < 1 || args.line > Math.max(1, lineCount)) {
        return fail('not_found', `line ${args.line} is out of range (the document has ${lineCount} lines)`, 'Use a line between 1 and the line count.')
      }
      target0 = args.line - 1
    } else if (typeof args.heading === 'string' && args.heading !== '') {
      const headings = parseHeadings(markdown)
      const found = findHeading(headings, args.heading)
      if (!found.first) {
        return fail('not_found', `no heading matches "${args.heading}"`, headings.length ? `Headings: ${headings.slice(0, 8).map((item) => item.text).join(' | ')}` : 'The document has no headings.')
      }
      heading = found.first
      rest = found.rest
      target0 = heading.line - 1
    }
    if (current()?.id !== tab.id) editor.UPDATE_CURRENT_FILE(tab)
    let cursor
    if (target0 === null) {
      cursor = describeCursor(tab).cursor
    } else {
      const placed = await placeCursor(tab, target0)
      if (!placed) return fail('busy', 'the editor surface did not become ready', 'Retry in a moment.')
      if (placed.ok !== true) return fail('failure', 'the cursor could not be placed at that line', '')
      const read = describeCursor(tab)
      cursor = read.cursor
      if (placed.cursor) cursor = toLineColumn(lines, placed.cursor)
    }
    const result = { documentId: tab.id, path: tab.pathname ? normalizePath(tab.pathname) : null, line: cursor.line, column: cursor.column, cursor }
    if (heading) result.heading = describeHeading(heading)
    if (rest.length) result.matches = rest.map(describeHeading)
    return ok(result)
  }

  const table = { workspaces, docs, active, 'find-doc': findDoc, goto }
  return {
    async handle(op, args = {}) {
      const run = table[op]
      if (!run) return fail('protocol_mismatch', `unknown renderer operation ${op}`, 'Update Mark.')
      try {
        return await run(args)
      } catch (error) {
        return fail('failure', 'the renderer could not answer', '')
      }
    }
  }
}
// END_BLOCK_HANDLERS

// START_BLOCK_INSTALL
/** Subscribe to native requests for this window and answer each through mt::cli_reply. */
export const installCliBridge = ({ listenEditorEvent, ipcInvoke, handlers }) =>
  listenEditorEvent('mt::cli-request', async (event) => {
    const payload = event?.payload
    if (!payload || typeof payload.requestId !== 'string') return
    const response = await handlers.handle(payload.op, payload.args)
    try {
      await ipcInvoke('mt::cli_reply', { requestId: payload.requestId, response })
    } catch (error) {
      // The request expired natively; the reply would be dropped anyway.
    }
  })
// END_BLOCK_INSTALL
