// FILE: tests/renderer/util/cliCursor.test.js
// START_MODULE_CONTRACT
//   PURPOSE: Pin the source-line to editor-cursor mapping used by `mark cli goto/open`.
//   SCOPE: placeCursorAtLine and mapLinesToBlocks over a block tree, the no-edit guarantee.
//   DEPENDS: src/renderer/src/util/cliCursor.js, muya ExportMarkdown.
//   LINKS: .grace/changes/archive/C-AGENT-CLI/spec.xml R-13; V-M-011.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   span - leaf block
//   heading - heading block
//   para - paragraph block
//   makeState - fake content state
//   sample - three-block document
// END_MODULE_MAP
import { describe, it, expect, vi } from 'vitest'
import ExportMarkdown from 'muya/lib/utils/exportMarkdown'
import { mapLinesToBlocks, placeCursorAtLine } from '@/util/cliCursor'

const span = (key, text) => ({ key, type: 'span', text, children: [], editable: true })
const heading = (key, level, text) => ({ key, type: `h${level}`, headingStyle: 'atx', children: [span(`${key}s`, `${'#'.repeat(level)} ${text}`)] })
const para = (key, text) => ({ key, type: 'p', children: [span(`${key}s`, text)] })

const makeState = (blocks) => {
  const state = {
    blocks, cursor: null, setCursor: vi.fn(),
    getBlocks: () => blocks, listIndentation: 1, isGitlabCompatibilityEnabled: false
  }
  return state
}

const sample = () => makeState([heading('a', 1, 'Intro'), para('b', 'Hello world'), heading('c', 2, 'Setup')])

describe('cliCursor', () => {
  it('maps each leaf block to its exported source line', () => {
    const state = sample()
    const exported = new ExportMarkdown(state.blocks).generate().split('\n')
    const map = mapLinesToBlocks(state)
    expect(map.map((entry) => exported[entry.line])).toEqual(['# Intro', 'Hello world', '## Setup'])
    expect(map.map((entry) => entry.block.key)).toEqual(['as', 'bs', 'cs'])
  })

  it('places the cursor on a heading line and on a line inside a paragraph block', () => {
    const state = sample()
    const exported = new ExportMarkdown(state.blocks).generate().split('\n')
    const headingLine = exported.indexOf('## Setup')
    expect(placeCursorAtLine(state, headingLine)).toEqual({ key: 'cs', offset: 0 })
    expect(state.cursor.anchor).toEqual({ key: 'cs', offset: 0 })
    expect(state.setCursor).toHaveBeenCalledTimes(1)
    // the blank separator line belongs to the block above it
    expect(placeCursorAtLine(state, headingLine - 1)).toEqual({ key: 'bs', offset: 0 })
    // line 0 and beyond the end clamp to the first and last block
    expect(placeCursorAtLine(state, 0).key).toBe('as')
    expect(placeCursorAtLine(state, 999).key).toBe('cs')
  })

  it('walks into a multi-line leaf by counting its own lines', () => {
    const state = makeState([heading('a', 1, 'T'), para('b', 'one\ntwo\nthree')])
    const exported = new ExportMarkdown(state.blocks).generate().split('\n')
    const first = exported.indexOf('one')
    expect(placeCursorAtLine(state, first + 2)).toEqual({ key: 'bs', offset: 'one\ntwo\n'.length })
  })

  it('never changes block text, even when export fails', () => {
    const state = sample()
    const before = JSON.stringify(state.blocks)
    placeCursorAtLine(state, 2)
    expect(JSON.stringify(state.blocks)).toBe(before)
    state.getBlocks = () => { throw new Error('x') }
    expect(() => mapLinesToBlocks(state)).toThrow()
  })

  it('refuses a mapping whose marker count does not match', () => {
    const state = makeState([para('a', 'x')])
    state.blocks[0].children[0].children = []
    // a leaf the exporter drops entirely makes the count mismatch
    const dropped = makeState([{ key: 'z', type: 'unknown-type', children: [span('zs', 'lost')] }])
    expect(mapLinesToBlocks(dropped)).toBeNull()
    expect(placeCursorAtLine(dropped, 0)).toBeNull()
  })
})
