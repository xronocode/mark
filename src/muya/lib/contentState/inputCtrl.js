// FILE: src/muya/lib/contentState/inputCtrl.js
// VERSION: 1.2.0
// START_MODULE_CONTRACT
//   PURPOSE: ContentState text input handling — per-keystroke block text update, auto-pairing of brackets/quotes/markdown syntax, inline re-render decisions, and recovery of native cross-block deletions from the pre-input cursor.
//   SCOPE: Prototype methods installed on ContentState (inputHandler, recoverNativeCrossBlockDelete, dispatchQuickInsert and helpers) plus the pure canOpenQuote predicate.
//   DEPENDS: muya selection, parser rules/tokenizer, muya config, ContentState cross-block render range (index.js).
//   LINKS: .grace/graph/runtime.xml M-012; .grace/verification/runtime.xml V-M-012; .grace/changes/active/C-FIX-025-NATIVE-CROSS-BLOCK-DELETE; FIX-025.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   default - inputCtrl modifier: installs the input prototype methods on ContentState; recoverNativeCrossBlockDelete rebuilds a browser-deleted cross-block selection from the pre-input cursor when the DOM caret it left behind is unusable or outside the start block, and dispatchQuickInsert shares the quick-insert notification.
//   canOpenQuote - true when a quote typed after the given character may open an auto-pair.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - (v1.0.0 implied: upstream inputCtrl baseline, previously ungoverned.)
//   - 2026-10-13 v1.1.0: bugfix — typing `"` after a word doubled it (`word""`); `'` after Cyrillic did too (the guard was [a-zA-Z\d]). Both quotes now open a pair only at line start, after whitespace or after an opening bracket (START_BLOCK_QUOTE_AUTO_PAIR).
//   LAST_CHANGE: v1.2.0 - 2026-12-01 FIX-025 (C-FIX-025-NATIVE-CROSS-BLOCK-DELETE): Backspace/Delete over a selection spanning blocks is let through to the browser, and inputHandler read the caret the native deletion left behind. WebKit destroys that selection when it starts on an ATX heading's zero-width `###` marker, so inputHandler returned before touching the model (DOM showed the heading and list gone, the model and the saved file kept them, the editor lost focus); a caret parked elsewhere removed the blocks but kept the start block's old text. recoverNativeCrossBlockDelete now derives the merge (head + tail, no merge across table cells) from the pre-input cursor, re-renders the removed range and places the caret in the start block whenever the native caret is unusable or outside it; a usable caret keeps the DOM-merge path.
// END_CHANGE_SUMMARY

import selection from '../selection'
import { getTextContent } from '../selection/dom'
import { beginRules } from '../parser/rules'
import { tokenizer } from '../parser/'
import { CLASS_OR_ID } from '../config'

const BRACKET_HASH = {
  '{': '}',
  '[': ']',
  '(': ')',
  '*': '*',
  _: '_',
  '"': '"',
  "'": "'",
  $: '$',
  '~': '~'
}

// START_BLOCK_QUOTE_AUTO_PAIR
// A typed quote opens a pair only at line start, after whitespace, an opening
// bracket or `=`, or (for nesting) right after the other quote kind. After a
// letter, digit or other punctuation it is a closing quote or an apostrophe
// (`word"`, `слово'`, `ok."`) and must stay a single char.
const QUOTE_OPENER_PRE_REG = /^$|[\s([{<«„=]/u
export const canOpenQuote = (preInputChar, inputChar) =>
  QUOTE_OPENER_PRE_REG.test(preInputChar) ||
  (inputChar === "'" && preInputChar === '"') ||
  (inputChar === '"' && preInputChar === "'")
// END_BLOCK_QUOTE_AUTO_PAIR

const BACK_HASH = {
  '}': '{',
  ']': '[',
  ')': '(',
  '*': '*',
  _: '_',
  '"': '"',
  "'": "'",
  $: '$',
  '~': '~'
}

// TODO: refactor later.
let renderCodeBlockTimer = null

const inputCtrl = (ContentState) => {
  // Input @ to quick insert paragraph
  ContentState.prototype.checkQuickInsert = function (block) {
    const { type, text, functionType } = block
    if (type !== 'span' || functionType !== 'paragraphContent') return false
    return /^@\S*$/.test(text)
  }

  ContentState.prototype.checkCursorInTokenType = function (functionType, text, offset, type) {
    if (!/atxLine|paragraphContent|cellContent/.test(functionType)) {
      return false
    }

    const tokens = tokenizer(text, {
      hasBeginRules: false,
      options: this.muya.options
    })
    return tokens
      .filter((t) => t.type === type)
      .some((t) => offset >= t.range.start && offset <= t.range.end)
  }

  ContentState.prototype.checkNotSameToken = function (functionType, oldText, text) {
    if (!/atxLine|paragraphContent|cellContent/.test(functionType)) {
      return false
    }

    const oldTokens = tokenizer(oldText, {
      options: this.muya.options
    })
    const tokens = tokenizer(text, {
      options: this.muya.options
    })

    const oldCache = {}
    const cache = {}

    for (const { type } of oldTokens) {
      if (oldCache[type]) {
        oldCache[type]++
      } else {
        oldCache[type] = 1
      }
    }

    for (const { type } of tokens) {
      if (cache[type]) {
        cache[type]++
      } else {
        cache[type] = 1
      }
    }

    if (Object.keys(oldCache).length !== Object.keys(cache).length) {
      return true
    }

    for (const key of Object.keys(oldCache)) {
      if (!cache[key] || oldCache[key] !== cache[key]) {
        return true
      }
    }

    return false
  }

  // Notify the quick-insert box about a paragraph edit: `paragraph` is the
  // edited DOM paragraph whose rect positions the box (null after a native
  // deletion that left no element behind).
  ContentState.prototype.dispatchQuickInsert = function (block, paragraph) {
    const rect = (paragraph || document.querySelector(`#${CLASS_OR_ID.AG_EDITOR_ID}`)).getBoundingClientRect()
    const checkQuickInsert = this.checkQuickInsert(block)
    const reference = this.getPositionReference()
    reference.getBoundingClientRect = function () {
      const { x, y, left, top, height, bottom } = rect

      return Object.assign(
        {},
        {
          left,
          x,
          top,
          y,
          bottom,
          height,
          width: 0,
          right: left
        }
      )
    }

    this.muya.eventCenter.dispatch('muya-quick-insert', reference, block, !!checkQuickInsert)
  }

  // START_BLOCK_NATIVE_CROSS_BLOCK_DELETE_RECOVERY
  // Backspace and Delete over a selection that spans blocks are let through to
  // the browser: it removes the selected DOM itself and only then fires the
  // `input` event that inputHandler reads. The caret left behind by that
  // native removal is not a reliable account of what was deleted. WebKit
  // destroys the selection when the selection starts on the zero-width `###`
  // marker of an ATX heading (the heading line and the whole list below it
  // are emptied and no caret remains), and other shapes leave the caret in a
  // neighbouring block instead of in the merged start block. getCursorRange()
  // then reports no cursor and blurs the editor, so inputHandler returned
  // before touching the model: the DOM showed the heading and the list gone
  // while the model (and the saved file) still had them, and the next render
  // restored the stale heading and parked the caret in the table above. With
  // the caret in another block the blocks were removed but the start block
  // kept its old text. Recover the deletion from the pre-input cursor — the
  // merge cutHandler performs — whenever the native caret is unusable or did
  // not land in the start block.
  ContentState.prototype.recoverNativeCrossBlockDelete = function (event) {
    const { inputType } = event || {}
    if (typeof inputType !== 'string' || !/^delete/.test(inputType)) {
      return false
    }
    const { start: oldStart, end: oldEnd } = this.cursor || {}
    if (!oldStart?.key || !oldEnd?.key || oldStart.key === oldEnd.key) {
      return false
    }

    // getCursorRange() blurs the editor when neither end of the DOM selection
    // is usable, so only ask it when the browser left something to read.
    const domSelection = document.getSelection()
    if (
      selection.isValidCursorNode(domSelection?.anchorNode) ||
      selection.isValidCursorNode(domSelection?.focusNode)
    ) {
      const domCursor = selection.getCursorRange()
      if (domCursor?.start?.key === oldStart.key && domCursor?.end?.key === oldStart.key) {
        return false
      }
    }

    const startBlock = this.getBlock(oldStart.key)
    const endBlock = this.getBlock(oldEnd.key)
    if (!startBlock || !endBlock) {
      return false
    }

    const acrossTableCell =
      startBlock.functionType === 'cellContent' || endBlock.functionType === 'cellContent'
    const head = startBlock.text.substring(0, oldStart.offset)
    // The browser never merges content out of or into a table cell.
    const tail = acrossTableCell ? '' : endBlock.text.substring(oldEnd.offset)

    this.setCrossBlockRenderRange(startBlock, endBlock)
    this.removeBlocks(startBlock, endBlock)
    startBlock.text = head + tail
    const caret = { key: startBlock.key, offset: head.length }
    this.cursor = { start: caret, end: caret, isEdit: true }

    this.dispatchQuickInsert(startBlock, document.querySelector(`#${startBlock.key}`))

    const inlineUpdatedBlock = this.checkInlineUpdate(startBlock)
    let needRenderAll = this.blocks.length === 1
    // See inputHandler (#707): a list split around the removed range becomes one list.
    if (inlineUpdatedBlock) {
      const liBlock = this.getParent(inlineUpdatedBlock)
      if (liBlock && liBlock.type === 'li' && liBlock.preSibling && liBlock.nextSibling) {
        needRenderAll = true
      }
    }
    if (needRenderAll) {
      this.render()
    } else {
      this.renderCrossBlockRemoval()
    }
    return true
  }
  // END_BLOCK_NATIVE_CROSS_BLOCK_DELETE_RECOVERY

  ContentState.prototype.inputHandler = function (event, notEqual = false) {
    if (this.recoverNativeCrossBlockDelete(event)) {
      return
    }
    const { start, end } = selection.getCursorRange()
    if (!start || !end) {
      return
    }

    const { start: oldStart, end: oldEnd } = this.cursor
    const key = start.key
    const block = this.getBlock(key)
    const paragraph = document.querySelector(`#${key}`)

    // Fix issue 1447
    // Fixme: any better solution?
    if (
      oldStart.key === oldEnd.key &&
      oldStart.offset === oldEnd.offset &&
      block.text.endsWith('\n') &&
      oldStart.offset === block.text.length &&
      event.inputType === 'insertText'
    ) {
      event.preventDefault()
      block.text += event.data
      const offset = block.text.length
      this.cursor = {
        start: { key, offset },
        end: { key, offset },
        isEdit: true
      }
      this.singleRender(block)
      return this.inputHandler(event, true)
    }

    let text = getTextContent(paragraph, [CLASS_OR_ID.AG_MATH_RENDER, CLASS_OR_ID.AG_RUBY_RENDER])

    let needRender = false
    let needRenderAll = false
    // FIX-025: the DOM splice after a cross-block removal must cover the removed range.
    let crossBlockRemoved = false
    if (oldStart.key !== oldEnd.key) {
      const startBlock = this.getBlock(oldStart.key)
      const startOutmostBlock = this.findOutMostBlock(startBlock)
      const endBlock = this.getBlock(oldEnd.key)
      const endOutmostBlock = this.findOutMostBlock(endBlock)
      this.setCrossBlockRenderRange(startBlock, endBlock)
      crossBlockRemoved = true
      if (startBlock.functionType === 'languageInput') {
        // fix #918.
        if (startOutmostBlock === endOutmostBlock && !endBlock.nextSibling) {
          this.removeBlocks(startBlock, endBlock, false)
          endBlock.text = ''
        } else if (startOutmostBlock !== endOutmostBlock) {
          const preBlock = this.getParent(startBlock)
          const pBlock = this.createBlock('p')
          this.removeBlocks(startBlock, endBlock)
          startBlock.functionType = 'paragraphContent'
          this.appendChild(pBlock, startBlock)
          this.insertBefore(pBlock, preBlock)
          this.removeBlock(preBlock)
        } else {
          this.removeBlocks(startBlock, endBlock)
        }
      } else if (
        startBlock.functionType === 'paragraphContent' &&
        start.key === end.key &&
        oldStart.key === start.key &&
        oldEnd.key !== end.key
      ) {
        // GH#2269: The end block will lose all soft-lines when removing multiple paragraphs and `oldEnd`
        //          includes soft-line breaks. The normal text from `oldEnd` is moved into the `start`
        //          block but the remaining soft-lines (separated by \n) not. We have to append the
        //          remaining text (soft-lines) to the new start block.
        const matchBreak = /(?<=.)\n./.exec(endBlock.text)
        if (matchBreak && matchBreak.index > 0) {
          // Skip if end block is fully selected and the cursor is in the next line (e.g. via keyboard).
          const lineOffset = matchBreak.index
          if (oldEnd.offset <= lineOffset) {
            text += endBlock.text.substring(lineOffset)
          }
        }
        this.removeBlocks(startBlock, endBlock)
      } else {
        this.removeBlocks(startBlock, endBlock)
      }
      if (this.blocks.length === 1) {
        needRenderAll = true
      }
      needRender = true
    }

    // auto pair (not need to auto pair in math block)
    if (block && (block.text !== text || notEqual)) {
      if (start.key === end.key && start.offset === end.offset && event.type === 'input') {
        const { offset } = start
        const { autoPairBracket, autoPairMarkdownSyntax, autoPairQuote } = this.muya.options
        const inputChar = text.charAt(+offset - 1)
        const preInputChar = text.charAt(+offset - 2)
        const prePreInputChar = text.charAt(+offset - 3)
        const postInputChar = text.charAt(+offset)

        if (/^delete/.test(event.inputType)) {
          // handle `deleteContentBackward` or `deleteContentForward`
          const deletedChar = block.text[offset]
          if (
            event.inputType === 'deleteContentBackward' &&
            postInputChar === BRACKET_HASH[deletedChar]
          ) {
            needRender = true
            text = text.substring(0, offset) + text.substring(offset + 1)
          }
          if (event.inputType === 'deleteContentForward' && inputChar === BACK_HASH[deletedChar]) {
            needRender = true
            start.offset -= 1
            end.offset -= 1
            text = text.substring(0, offset - 1) + text.substring(offset)
          }
          /* eslint-disable no-useless-escape */
        } else if (
          event.inputType.indexOf('delete') === -1 &&
          inputChar === postInputChar &&
          ((autoPairQuote && /[']{1}/.test(inputChar)) ||
            (autoPairQuote && /["]{1}/.test(inputChar)) ||
            (autoPairBracket && /[\}\]\)]{1}/.test(inputChar)) ||
            (autoPairMarkdownSyntax && /[$]{1}/.test(inputChar)) ||
            (autoPairMarkdownSyntax &&
              /[*$`~_]{1}/.test(inputChar) &&
              /[_*~]{1}/.test(prePreInputChar)))
        ) {
          needRender = true
          text = text.substring(0, offset) + text.substring(offset + 1)
        } else {
          /* eslint-disable no-useless-escape */
          // Not Unicode aware, since things like \p{Alphabetic} or \p{L} are not supported yet
          const isInInlineMath = this.checkCursorInTokenType(
            block.functionType,
            text,
            offset,
            'inline_math'
          )
          const isInInlineCode = this.checkCursorInTokenType(
            block.functionType,
            text,
            offset,
            'inline_code'
          )
          if (
            // Issue 2566: Do not complete markdown syntax if the previous character is
            // alphanumeric.
            !/\\/.test(preInputChar) &&
            ((autoPairQuote &&
              /['"]{1}/.test(inputChar) &&
              !/[\S]{1}/.test(postInputChar) &&
              canOpenQuote(preInputChar, inputChar)) ||
              (autoPairBracket &&
                /[\{\[\(]{1}/.test(inputChar) &&
                !/[\S]{1}/.test(postInputChar)) ||
              (block.functionType !== 'codeContent' &&
                !isInInlineMath &&
                !isInInlineCode &&
                autoPairMarkdownSyntax &&
                !/[a-z0-9]{1}/i.test(preInputChar) &&
                /[*$`~_]{1}/.test(inputChar)))
          ) {
            needRender = true
            text = BRACKET_HASH[event.data]
              ? text.substring(0, offset) + BRACKET_HASH[inputChar] + text.substring(offset)
              : text
          }
          /* eslint-enable no-useless-escape */
          // Delete the last `*` of `**` when you insert one space between `**` to create a bullet list.
          if (
            /\s/.test(event.data) &&
            /^\* /.test(text) &&
            preInputChar === '*' &&
            postInputChar === '*'
          ) {
            text = text.substring(0, offset) + text.substring(offset + 1)
            needRender = true
          }
        }
      }

      if (this.checkNotSameToken(block.functionType, block.text, text)) {
        needRender = true
      }

      // Just work for `Shift + Enter` to create a soft and hard line break.
      if (
        block.text.endsWith('\n') &&
        start.offset === text.length &&
        (event.inputType === 'insertText' || event.type === 'compositionend')
      ) {
        block.text += event.data
        start.offset++
        end.offset++
      } else if (
        block.text.length === oldStart.offset &&
        block.text[oldStart.offset - 2] === '\n' &&
        event.inputType === 'deleteContentBackward'
      ) {
        block.text = block.text.substring(0, oldStart.offset - 1)
        start.offset = block.text.length
        end.offset = block.text.length
      } else {
        block.text = text
      }

      // Update code block language when modify code block identifer
      if (block.functionType === 'languageInput') {
        const parent = this.getParent(block)
        parent.lang = block.text
      }

      if (beginRules.reference_definition.test(text)) {
        needRenderAll = true
      }
    }

    // show quick insert
    this.dispatchQuickInsert(block, paragraph)

    this.cursor = { start, end, isEdit: true }

    // Throttle render if edit in code block.
    if (block && block.type === 'span' && block.functionType === 'codeContent') {
      if (renderCodeBlockTimer) {
        clearTimeout(renderCodeBlockTimer)
      }
      if (needRender) {
        this.partialRender()
      } else {
        renderCodeBlockTimer = setTimeout(() => {
          this.partialRender()
        }, 300)
      }
      return
    }

    const checkMarkedUpdate = /atxLine|paragraphContent|cellContent/.test(block.functionType)
      ? this.checkNeedRender()
      : false
    let inlineUpdatedBlock = null
    if (/atxLine|paragraphContent|cellContent|thematicBreakLine/.test(block.functionType)) {
      inlineUpdatedBlock = this.isCollapse() && this.checkInlineUpdate(block)
    }

    // just for fix #707,need render All if in combines pre list and next list into one list.
    if (inlineUpdatedBlock) {
      const liBlock = this.getParent(inlineUpdatedBlock)
      if (liBlock && liBlock.type === 'li' && liBlock.preSibling && liBlock.nextSibling) {
        needRenderAll = true
      }
    }

    if (checkMarkedUpdate || inlineUpdatedBlock || needRender) {
      if (needRenderAll) {
        return this.render()
      }
      return crossBlockRemoved ? this.renderCrossBlockRemoval() : this.partialRender()
    }
  }
}

export default inputCtrl
