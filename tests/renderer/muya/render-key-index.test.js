// FILE: tests/renderer/muya/render-key-index.test.js
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Pin the render-time block key index (START_BLOCK_RENDER_KEY_INDEX): getBlockForKey answers exactly what contentState.getBlock answers, and a full render of a list-heavy document no longer scans the whole tree for every first paragraph.
//   SCOPE: Prototype calls over nested, duplicated-key and replaced-tree fixtures; one real Muya full render with a getBlock call counter and callout assertions.
//   DEPENDS: src/muya/lib/parser/render/index.js, src/muya/lib/parser/render/renderBlock/renderLeafBlock.js, src/muya/lib/contentState/index.js, Vitest.
//   LINKS: .grace/graph/runtime.xml M-012; .grace/verification/runtime.xml V-M-012 scenario-render-key-index; tests/renderer/muya/callout.test.js.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   exactBlock - Reference lookup: the last pre-order match, as ContentState#getBlock returns it.
//   leaf - Fixture leaf block (paragraphContent span) with empty children.
//   branch - Fixture container block over child blocks.
//   TREE - Fixture tree: a heading, a two-item list and a blockquote.
//   rendererFor - A StateRender receiver over a fixture tree and its exact lookup.
//   lookup - Calls the real StateRender#getBlockForKey prototype method on a receiver.
//   listDocument - A document with N list items, table cells and a callout inside a list item.
//   editors - Live Muya instances of the current test (released after each test).
//   unmountEditors - Releases the state and DOM listeners of the live instances.
//   withRenderedDocument - Number of ContentState#getBlock calls while one real Muya instance renders a document, plus DOM facts gathered before unmount.
//   listItemCount - Number of li elements in a rendered editor.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   LAST_CHANGE: v1.0.0 - 2026-11-23 tab-switch render cost: the callout first-line check resolves its quote block through the per-pass key index; the getBlock call count of a full render stays constant while the first-paragraph count grows.
// END_CHANGE_SUMMARY

import { afterEach, describe, expect, it, vi } from 'vitest'
import Muya from 'muya/lib'
import ContentState from 'muya/lib/contentState'
import StateRender from 'muya/lib/parser/render'

const exactBlock = (tree, key) => {
  let result = null
  const travel = (blocks) => {
    for (const block of blocks) {
      if (block.key === key) result = block
      if (block.children.length) travel(block.children)
    }
  }
  travel(tree)
  return result
}

const rendererFor = (tree) => {
  const receiver = {
    blockIndex: new Map(),
    blockIndexRoot: null,
    labels: new Map(),
    muya: { contentState: { blocks: tree, getBlock: null } }
  }
  // The exact scan always reads the tree the content state holds now.
  const getBlock = vi.fn((key) => (key ? exactBlock(receiver.muya.contentState.blocks, key) : null))
  receiver.muya.contentState.getBlock = getBlock
  return { getBlock, receiver }
}

const leaf = (key, text = '') => ({ key, type: 'span', text, functionType: 'paragraphContent', parent: null, preSibling: null, nextSibling: null, children: [] })
const branch = (key, type, children) => ({ key, type, text: '', parent: null, preSibling: null, nextSibling: null, children })

const TREE = [
  branch('heading', 'h2', [leaf('heading-span', 'Title')]),
  branch('list', 'ul', [
    branch('item-1', 'li', [branch('item-1-p', 'p', [leaf('item-1-span', 'first')])]),
    branch('item-2', 'li', [branch('item-2-p', 'p', [leaf('item-2-span', 'second')])])
  ]),
  branch('quote', 'blockquote', [branch('quote-p', 'p', [leaf('quote-span', '[!NOTE]')])])
]

const lookup = (receiver, key) => StateRender.prototype.getBlockForKey.call(receiver, key)

describe('StateRender render-time key index', () => {
  it('collectLabels indexes every block of the tree and records the root', () => {
    const { receiver } = rendererFor(TREE)

    StateRender.prototype.collectLabels.call(receiver, TREE)

    expect(receiver.blockIndexRoot).toBe(TREE)
    expect([...receiver.blockIndex.keys()].sort()).toEqual([
      'heading', 'heading-span', 'item-1', 'item-1-p', 'item-1-span',
      'item-2', 'item-2-p', 'item-2-span', 'list', 'quote', 'quote-p', 'quote-span'
    ])
  })

  it('answers from the index without a tree scan', () => {
    const { receiver, getBlock } = rendererFor(TREE)
    StateRender.prototype.collectLabels.call(receiver, TREE)

    expect(lookup(receiver, 'quote')).toBe(TREE[2])
    expect(lookup(receiver, 'item-2-span')).toBe(TREE[1].children[1].children[0].children[0])
    expect(getBlock).not.toHaveBeenCalled()
  })

  it('asks getBlock for a key the index never saw and returns its answer', () => {
    const { receiver, getBlock } = rendererFor(TREE)
    StateRender.prototype.collectLabels.call(receiver, TREE)

    expect(lookup(receiver, 'not-in-tree')).toBeNull()
    expect(getBlock).toHaveBeenCalledTimes(1)
    expect(getBlock).toHaveBeenCalledWith('not-in-tree')
  })

  it('ignores the index of a tree that was replaced', () => {
    const { receiver, getBlock } = rendererFor(TREE)
    StateRender.prototype.collectLabels.call(receiver, TREE)

    const replacement = [branch('quote', 'blockquote', [leaf('quote-span', 'plain')])]
    receiver.muya.contentState.blocks = replacement

    expect(lookup(receiver, 'quote')).toBe(replacement[0])
    expect(getBlock).toHaveBeenCalledTimes(1)
  })

  it('asks getBlock before any collectLabels ran', () => {
    const { receiver, getBlock } = rendererFor(TREE)

    expect(lookup(receiver, 'quote')).toBe(TREE[2])
    expect(getBlock).toHaveBeenCalledTimes(1)
  })

  it('resolves a duplicated key to the block getBlock returns', () => {
    const twin = branch('twin', 'p', [leaf('twin-span', 'later')])
    const tree = [branch('twin', 'p', [leaf('early-span', 'earlier')]), twin]
    const { receiver, getBlock } = rendererFor(tree)
    StateRender.prototype.collectLabels.call(receiver, tree)

    expect(lookup(receiver, 'twin')).toBe(twin)
    expect(exactBlock(tree, 'twin')).toBe(twin)
    expect(getBlock).not.toHaveBeenCalled()
  })
})

const listDocument = (items) => {
  const out = ['# Lists and a callout', '']
  for (let i = 0; i < items; i++) out.push(`- item ${i} with [!NOTE] kept as text`, '')
  out.push('- outer', '  > [!NOTE] Title', '  > Body', '', '| A | B |', '| --- | --- |', '| 1 | 2 |', '')
  return out.join('\n')
}

const editors = []

// The parser harness does not install the optional UI plugins that
// Muya.destroy expects; release the actual state/listeners directly.
const unmountEditors = () => {
  for (const muya of editors.splice(0)) {
    clearTimeout(muya.contentState.historyTimer)
    const container = muya.container
    muya.contentState.clear()
    muya.resize.destroy()
    muya.eventCenter.detachAllDomEvents()
    container.remove()
  }
}

afterEach(() => {
  vi.restoreAllMocks()
  unmountEditors()
})

// One editor at a time: StateRender resolves the editor root through a
// document-global query, so a second live instance would patch the first.
const withRenderedDocument = (markdown, inspect) => {
  const root = document.createElement('div')
  document.body.appendChild(root)
  const muya = new Muya(root, { markdown: '' })
  editors.push(muya)
  const spy = vi.spyOn(ContentState.prototype, 'getBlock')
  muya.setMarkdown(markdown)
  const calls = spy.mock.calls.length
  const result = inspect(muya)
  spy.mockRestore()
  unmountEditors()
  return { calls, result }
}

const listItemCount = (muya) => muya.container.querySelectorAll('li').length

describe('full render through the key index', () => {
  it('keeps the getBlock call count constant while first paragraphs grow', () => {
    const few = withRenderedDocument(listDocument(5), listItemCount)
    const many = withRenderedDocument(listDocument(400), listItemCount)

    expect(few.result).toBe(6)
    expect(many.result).toBe(401)
    expect(many.calls).toBe(few.calls)
    expect(many.calls).toBeLessThan(20)
  })

  it('still recognizes callouts and keeps markers elsewhere as text', () => {
    const { result } = withRenderedDocument(listDocument(12), (muya) => {
      const container = muya.container
      return {
        callouts: container.querySelectorAll('blockquote.ag-callout-note').length,
        markers: container.querySelectorAll('.ag-callout-marker').length,
        inCallout: container.querySelectorAll('blockquote.ag-callout-note .ag-callout-marker').length,
        title: container.querySelector('.ag-callout-title-text')?.textContent,
        inListItem: container.querySelectorAll('li blockquote.ag-callout-note').length,
        tables: container.querySelectorAll('table.ag-paragraph').length
      }
    })

    expect(result).toEqual({
      callouts: 1,
      markers: 1,
      inCallout: 1,
      title: 'Title',
      inListItem: 1,
      tables: 1
    })
  })
})
