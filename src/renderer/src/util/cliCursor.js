// FILE: src/renderer/src/util/cliCursor.js
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Move the live editor cursor to a markdown source line for `mark cli goto/open`
//            without changing the document: no text edit, no history entry, no dirty flag.
//   SCOPE:   Pure map from a source line to a muya block and offset, plus the one write of the
//            muya cursor. Reads the block tree only; the block texts are restored before returning.
//   DEPENDS: muya ExportMarkdown and the cursor marker constant.
//   LINKS:   .grace/changes/archive/C-AGENT-CLI/spec.xml R-12, R-13; V-M-011.
//   ROLE:    RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   mapLinesToBlocks - source line to leaf block, found with one marker export
//   placeCursorAtLine - set the editor cursor at a 0-based markdown line, return the block target
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - 2026-12-16 C-AGENT-CLI T-050: initial line-to-cursor mapping.
// END_CHANGE_SUMMARY

import ExportMarkdown from 'muya/lib/utils/exportMarkdown'
import { CURSOR_ANCHOR_DNA } from 'muya/lib/config'

// START_BLOCK_LEAF_BLOCKS
const leafBlocks = (blocks) => {
  const leaves = []
  const walk = (list) => {
    for (const block of list || []) {
      if (typeof block.text === 'string' && (!block.children || block.children.length === 0)) {
        if (block.editable !== false) leaves.push(block)
      } else if (block.children && block.children.length) {
        walk(block.children)
      }
    }
  }
  walk(blocks)
  return leaves
}
// END_BLOCK_LEAF_BLOCKS

/**
 * Export the document once with a marker at the start of every leaf block and
 * report where each leaf starts in the exported markdown. Returns null when
 * the marker count does not match the leaf count (the mapping is then unsafe).
 */
export const mapLinesToBlocks = (contentState) => {
  const blocks = contentState.getBlocks()
  const leaves = leafBlocks(blocks)
  const originals = leaves.map((block) => block.text)
  let markdown
  try {
    for (const block of leaves) block.text = CURSOR_ANCHOR_DNA + block.text
    const { isGitlabCompatibilityEnabled, listIndentation } = contentState
    markdown = new ExportMarkdown(blocks, listIndentation, isGitlabCompatibilityEnabled).generate()
  } finally {
    leaves.forEach((block, index) => { block.text = originals[index] })
  }
  const starts = []
  markdown.split('\n').forEach((line, lineIndex) => {
    let from = 0
    for (;;) {
      const at = line.indexOf(CURSOR_ANCHOR_DNA, from)
      if (at < 0) break
      starts.push({ line: lineIndex, ch: at })
      from = at + CURSOR_ANCHOR_DNA.length
    }
  })
  if (starts.length !== leaves.length) return null
  return leaves.map((block, index) => ({ block, ...starts[index] }))
}

/**
 * Place the cursor at the start of the source line, or at the start of the
 * block that contains it. Returns the block key and offset, or null when the
 * line cannot be mapped.
 */
export const placeCursorAtLine = (contentState, line) => {
  const map = mapLinesToBlocks(contentState)
  if (!map || map.length === 0) return null
  let chosen = map[0]
  for (const entry of map) {
    if (entry.line <= line) chosen = entry
    else break
  }
  const inner = Math.max(0, line - chosen.line)
  const lines = chosen.block.text.split('\n')
  let offset = 0
  for (let index = 0; index < Math.min(inner, lines.length - 1); index++) offset += lines[index].length + 1
  const point = { key: chosen.block.key, offset }
  contentState.cursor = { anchor: point, focus: point, start: point, end: point }
  contentState.setCursor()
  return point
}
