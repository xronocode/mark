// FILE: tests/renderer/muya/native-cross-block-delete.test.js
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Pin FIX-025 native cross-block deletion recovery — Backspace/Delete/Cut over a selection that spans blocks keeps the model, the DOM and the caret in step when the browser's own deletion leaves no usable caret or when the previous render range is stale.
//   SCOPE: ContentState inputHandler native-delete recovery, cutHandler and the cross-block render range (M-012), driven through mounted Muya instances in jsdom with the browser's native DOM deletion emulated.
//   DEPENDS: muya/lib (Muya, ContentState, selection), vitest.
//   LINKS: .grace/graph/runtime.xml M-012; .grace/verification/runtime.xml V-M-012; .grace/changes/active/C-FIX-025-NATIVE-CROSS-BLOCK-DELETE; FIX-025.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   TABLE_DOC - heading, table, ATX heading and bullet list from the owner's report.
//   PARAGRAPH_DOC - six plain paragraphs; two trailing ones keep the document longer than one block after a removal.
//   CELL_DOC - a paragraph followed by a table for the cell boundary case.
//   mounted - Muya instances created by the current test, torn down in afterEach.
//   mount - create a Muya instance for a markdown document and register it for teardown.
//   editorRoot - the live editor root element (the first render replaces Muya's initial container).
//   rootChildren - top-level tag names rendered under the editor root.
//   paragraphTexts - text of each top-level block under the editor root.
//   blockByKey - model lookup by key.
//   headingOf - the ATX line span of the heading whose text matches.
//   listOf - the first top-level bullet list.
//   lastSpanOf - the content span of a list's last item.
//   domOf - the rendered element for a block key.
//   textNode - leftmost text node inside a rendered paragraph span.
//   NO_LIST_ITEM - a markdown line that starts a bullet item.
//   selectThroughSpanEnd - place a DOM selection from one paragraph position to the very end of another span.
//   selectSpanRange - place a DOM selection between two DOM positions and commit it to the content state cursor.
//   nativeDelete - emulate the browser's own removal of a cross-block selection (Range deletion plus dropped wrappers, selection destroyed).
//   deleteInput - an `input` event of the given inputType.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-12-01 v1.0.0 FIX-025: initial fixtures — WebKit destroyed selection, caret parked in the previous block, forward delete, usable-caret control, table-cell boundary and the stale render range for Backspace and Cut.
// END_CHANGE_SUMMARY

import { afterEach, describe, expect, it, vi } from 'vitest'
import Muya from 'muya/lib'
import selection from 'muya/lib/selection'
import { CLASS_OR_ID } from 'muya/lib/config'

const TABLE_DOC = [
  '## Сроки',
  '',
  '| Когда | Что |',
  '| ----- | --- |',
  '| До 30.11.2026 | Возражения. |',
  '| Декабрь 2026 | Решение. |',
  '',
  '### Открытые вопросы',
  '',
  '- BaaS — в команде?',
  '- Терминалка (CASHIN)?',
  '- Куда относятся BPM?',
  '- Что будет с текущими проектами PMO?',
  ''
].join('\n')

// Two trailing paragraphs keep the document longer than one block after the removal,
// so a full render is not forced and the stale range decides what is spliced.
const PARAGRAPH_DOC = ['Alpha', '', 'Beta', '', 'Gamma', '', 'Delta', '', 'Epsilon', '', 'Zeta', ''].join('\n')

const CELL_DOC = ['Alpha beta', '', '| a | b |', '| - | - |', '| c | d |', ''].join('\n')

const mounted = []
const mount = (markdown) => {
  const container = document.createElement('div')
  document.body.appendChild(container)
  const muya = new Muya(container, { markdown })
  mounted.push(muya)
  return muya
}
afterEach(() => {
  for (const muya of mounted.splice(0)) {
    clearTimeout(muya.contentState.historyTimer)
    muya.contentState.clear()
    muya.eventCenter.detachAllDomEvents()
    muya.container.remove()
  }
  window.getSelection().removeAllRanges()
})

// The live editor root (the first snabbdom patch replaces Muya's initial container element).
const editorRoot = () => document.querySelector(`#${CLASS_OR_ID.AG_EDITOR_ID}`)
const rootChildren = () => [...editorRoot().children].map((e) => e.tagName)
const paragraphTexts = () => [...editorRoot().children].map((e) => e.textContent)
const blockByKey = (state, key) => state.getBlock(key)
const headingOf = (state, text) => {
  const heading = state.blocks.find((b) => b.type === 'h3')
  return heading.children[0].text.includes(text) ? heading.children[0] : null
}
const listOf = (state) => state.blocks.find((b) => b.type === 'ul')
const lastSpanOf = (list) => {
  const li = list.children[list.children.length - 1]
  return li.children.find((b) => b.type === 'p').children[0]
}
const domOf = (key) => document.querySelector(`#${key}`)
// First (leftmost) text node inside a rendered paragraph span; inline tokens wrap text in spans.
const textNode = (key) => {
  let node = domOf(key)
  while (node.firstChild) node = node.firstChild
  return node
}
const NO_LIST_ITEM = /^- +\S/m

// Select from a paragraph span to the very end of another one (the last list item's end).
const selectThroughSpanEnd = (state, startNode, startOffset, endSpan) =>
  selectSpanRange(state, startNode, startOffset, textNode(endSpan.key), textNode(endSpan.key).data.length)
const selectSpanRange = (state, startNode, startOffset, endNode, endOffset) => {
  window.getSelection().setBaseAndExtent(startNode, startOffset, endNode, endOffset)
  const cursor = selection.getCursorRange()
  state.cursor = cursor
  return cursor
}

// Emulate what the browser does before the `input` event: the selected DOM
// content is removed natively (here with a Range) and the list wrapper left
// empty is dropped the way WebKit drops it.
const nativeDelete = (startNode, endNode, endOffset, wrappers = []) => {
  const range = document.createRange()
  range.setStart(startNode, 0)
  range.setEnd(endNode, endOffset)
  range.deleteContents()
  for (const wrapper of wrappers) wrapper.remove()
  window.getSelection().removeAllRanges()
}

const deleteInput = (inputType) => ({ type: 'input', inputType })

describe('FIX-025 native cross-block delete recovery', () => {
  it('recovers the model, caret and DOM when the native deletion destroyed the selection', () => {
    const muya = mount(TABLE_DOC)
    const state = muya.contentState
    const heading = headingOf(state, 'Открытые вопросы')
    const list = listOf(state)
    const last = lastSpanOf(list)
    selectThroughSpanEnd(state, domOf(heading.key), 0, last)
    expect(state.cursor.end.offset).toBe(last.text.length)
    // A previous edit somewhere else narrowed the render range to the first two blocks.
    state.renderRange = [null, state.blocks[1].key]
    const blur = vi.spyOn(HTMLElement.prototype, 'blur')

    nativeDelete(domOf(heading.key), textNode(last.key), textNode(last.key).data.length, [domOf(list.key)])
    expect(window.getSelection().rangeCount).toBe(0)

    state.inputHandler(deleteInput('deleteContentBackward'))

    const markdown = muya.getMarkdown()
    expect(markdown).toContain('## Сроки')
    expect(markdown).toMatch(/Декабрь 2026\s*\|\s*Решение\./)
    expect(markdown).not.toContain('Открытые вопросы')
    expect(markdown).not.toMatch(NO_LIST_ITEM)
    expect(blockByKey(state, state.blocks[1].key).type).toBe('figure')
    // The emptied heading degrades to a paragraph that receives the caret.
    const { start, end } = state.cursor
    expect(start.key).toBe(end.key)
    expect(start.offset).toBe(0)
    expect(blockByKey(state, start.key).text).toBe('')
    expect(blockByKey(state, start.key).parent).toBe(state.blocks[2].key)
    expect(state.blocks[2].type).toBe('p')
    // The stale range no longer matters: the table and the former heading line are re-spliced.
    expect(rootChildren()).toEqual(['H2', 'FIGURE', 'P'])
    expect(domOf(start.key)).not.toBeNull()
    expect(blur).not.toHaveBeenCalled()
  })

  it('ignores a caret the browser parked in the previous block', () => {
    const muya = mount(TABLE_DOC)
    const state = muya.contentState
    const heading = headingOf(state, 'Открытые вопросы')
    const list = listOf(state)
    const last = lastSpanOf(list)
    selectThroughSpanEnd(state, domOf(heading.key), 0, last)

    nativeDelete(domOf(heading.key), textNode(last.key), textNode(last.key).data.length, [domOf(list.key)])
    // WebKit leaves a valid caret inside the last table cell above.
    const figure = state.blocks[1]
    const rows = figure.children[0].children[1].children
    const cell = rows[rows.length - 1].children[0].children[0]
    selectSpanRange(state, domOf(cell.key), 1, domOf(cell.key), 1)
    // Restore the pre-input selection cursor: the keydown/click path committed it before the deletion.
    state.cursor = { start: { key: heading.key, offset: 0 }, end: { key: last.key, offset: last.text.length } }

    state.inputHandler(deleteInput('deleteContentBackward'))

    const markdown = muya.getMarkdown()
    expect(markdown).not.toContain('Открытые вопросы')
    expect(markdown).not.toMatch(NO_LIST_ITEM)
    expect(markdown).toMatch(/Декабрь 2026\s*\|\s*Решение\./)
    expect(cell.text).toBe('Декабрь 2026')
    const { start, end } = state.cursor
    expect(start.key).toBe(end.key)
    expect(blockByKey(state, start.key).functionType).toBe('paragraphContent')
    expect(blockByKey(state, start.key).text).toBe('')
    expect(state.blocks[2].type).toBe('p')
    expect(rootChildren()).toEqual(['H2', 'FIGURE', 'P'])
  })

  it('recovers a forward delete the same way', () => {
    const muya = mount(TABLE_DOC)
    const state = muya.contentState
    const heading = headingOf(state, 'Открытые вопросы')
    const list = listOf(state)
    const last = lastSpanOf(list)
    selectThroughSpanEnd(state, domOf(heading.key), 0, last)

    nativeDelete(domOf(heading.key), textNode(last.key), textNode(last.key).data.length, [domOf(list.key)])
    state.inputHandler(deleteInput('deleteContentForward'))

    expect(muya.getMarkdown()).not.toContain('Открытые вопросы')
    expect(muya.getMarkdown()).not.toMatch(NO_LIST_ITEM)
    expect(state.blocks[2].type).toBe('p')
    expect(state.cursor.start.key).toBe(state.blocks[2].children[0].key)
    expect(rootChildren()).toEqual(['H2', 'FIGURE', 'P'])
  })

  it('keeps the DOM merge path when the browser left a usable caret in the start block', () => {
    const muya = mount(TABLE_DOC)
    const state = muya.contentState
    const heading = headingOf(state, 'Открытые вопросы')
    const list = listOf(state)
    const last = lastSpanOf(list)
    // Chromium selects from the first visible letter, after the zero-width `###` marker.
    selectThroughSpanEnd(state, domOf(heading.key), 3, last)
    expect(state.cursor.start.offset).toBe(3)
    expect(heading.text).toBe('### Открытые вопросы')

    nativeDelete(textNode(last.key), textNode(last.key), textNode(last.key).data.length, [domOf(list.key)])
    // The marker children of the heading stay, only the content is gone; the caret sits right after them.
    const headingDom = domOf(heading.key)
    headingDom.lastChild.textContent = ''
    window.getSelection().setBaseAndExtent(headingDom, 3, headingDom, 3)

    state.inputHandler(deleteInput('deleteContentBackward'))

    const markdown = muya.getMarkdown()
    // The marker text is read from the DOM as before: the heading survives as an empty ATX line.
    expect(heading.text.startsWith('###')).toBe(true)
    expect(heading.text).not.toContain('Открытые')
    expect(markdown).not.toContain('Открытые вопросы')
    expect(markdown).not.toMatch(NO_LIST_ITEM)
    expect(state.cursor.start.key).toBe(heading.key)
    expect(state.blocks[2].type).toBe('h3')
    expect(rootChildren()).toEqual(['H2', 'FIGURE', 'H3'])
  })

  it('does not merge the tail of a table cell into the paragraph before it', () => {
    const muya = mount(CELL_DOC)
    const state = muya.contentState
    const paragraph = state.blocks[0].children[0]
    const figure = state.blocks[1]
    const cell = figure.children[0].children[1].children[0].children[0].children[0]
    selectSpanRange(state, textNode(paragraph.key), 6, textNode(cell.key), 0)

    nativeDelete(textNode(paragraph.key), textNode(cell.key), 0)
    state.inputHandler(deleteInput('deleteContentBackward'))

    expect(paragraph.text).toBe('Alpha ')
    expect(state.blocks[1]).toBe(figure)
    expect(state.cursor.start.key).toBe(paragraph.key)
    expect(state.cursor.start.offset).toBe(6)
    expect(rootChildren()).toEqual(['P', 'FIGURE'])
  })

  it('re-splices every removed block on Backspace when the previous render range is stale', () => {
    const muya = mount(PARAGRAPH_DOC)
    const state = muya.contentState
    const [, p2, p3, p4] = state.blocks
    const spans = state.blocks.map((p) => p.children[0])
    // "AlphaX" typed at the end of the first paragraph narrowed the range to the first two blocks.
    selectSpanRange(state, textNode(spans[0].key), 5, textNode(spans[3].key), textNode(spans[3].key).data.length)
    state.renderRange = [null, p2.key]

    // The browser emptied the selected paragraphs but left their block shells behind
    // and parked the caret at the junction of the first one.
    for (const span of spans.slice(0, 4)) domOf(span.key).firstChild.textContent = ''
    const firstDom = domOf(spans[0].key)
    firstDom.firstChild.textContent = 'Alpha'
    window.getSelection().setBaseAndExtent(firstDom.firstChild.firstChild, 5, firstDom.firstChild.firstChild, 5)

    state.inputHandler(deleteInput('deleteContentBackward'))

    expect(muya.getMarkdown()).toBe('Alpha\n\nEpsilon\n\nZeta\n')
    expect(rootChildren()).toEqual(['P', 'P', 'P'])
    expect(paragraphTexts()).toEqual(['Alpha', 'Epsilon', 'Zeta'])
    expect(state.cursor.start.key).toBe(spans[0].key)
    expect(state.cursor.start.offset).toBe(5)
    expect(p3.parent).toBeNull()
    expect(p4.parent).toBeNull()
  })

  it('re-splices every removed block on Cut when the previous render range is stale', () => {
    const muya = mount(PARAGRAPH_DOC)
    const state = muya.contentState
    const [, p2, p3, p4] = state.blocks
    const spans = state.blocks.map((p) => p.children[0])
    selectSpanRange(state, textNode(spans[0].key), 5, textNode(spans[3].key), textNode(spans[3].key).data.length)
    state.renderRange = [null, p2.key]

    state.cutHandler()

    expect(muya.getMarkdown()).toBe('Alpha\n\nEpsilon\n\nZeta\n')
    expect(rootChildren()).toEqual(['P', 'P', 'P'])
    expect(paragraphTexts()).toEqual(['Alpha', 'Epsilon', 'Zeta'])
    expect(p3.parent).toBeNull()
    expect(p4.parent).toBeNull()
    expect(state.cursor.start.key).toBe(spans[0].key)
    expect(state.cursor.start.offset).toBe(5)
  })
})
