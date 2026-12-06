// FILE: tests/e2e/cross-block-delete.spec.ts
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Verify FIX-025 native cross-block deletion — Backspace, Delete and Cut over a selection that spans blocks keep the model, the DOM and the caret in step in real engines.
//   SCOPE: Mouse selection from an ATX heading through a list below a table (WebKit destroys the DOM selection on that deletion), a second keystroke afterwards, and Cut/Backspace over a keyboard selection made away from the previous edit (stale render range).
//   DEPENDS: Playwright, renderer-only Tauri shim, editor boot helpers.
//   LINKS: .grace/graph/runtime.xml M-012; .grace/verification/runtime.xml V-M-012; .grace/changes/active/C-FIX-025-NATIVE-CROSS-BLOCK-DELETE; FIX-025.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   TABLE_DOC - Heading, table, ATX heading and bullet list from the owner's report.
//   PARAGRAPH_DOC - Six plain paragraphs for the stale render-range cases.
//   currentMarkdown - Reads the document from the store, independently of the DOM.
//   editorState - Reads the rendered top-level blocks, the DOM caret's block, focus and the table bar.
//   paragraphSpan - Locates a paragraph span by its text.
//   dragFromHeadingMarginToListEnd - Mouse selection that starts on the heading's zero-width marker.
//   expectHeadingAndListDeleted - Asserts model, DOM, focus and caret after the heading+list deletion.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - 2026-12-01 v1.0.0 FIX-025: initial spec — heading+list deletion below a table with Backspace/Delete and a follow-up keystroke in Chromium and WebKit; Cut/Backspace over a keyboard selection away from the previous edit.
// END_CHANGE_SUMMARY

import { test, expect, type Page } from '@playwright/test'
import { installTauriShim } from './fixtures/tauri-shim'
import { bootEditor, openFileTab } from './fixtures/helpers'

const TABLE_DOC = [
  '## Сроки',
  '',
  '| Когда | Что |',
  '| ----- | --- |',
  '| До 30.11.2026 | Возражения по решениям «по умолчанию». |',
  '| Декабрь 2026 | Решение Правления. |',
  '| Январь 2027 | Day Zero. |',
  '| Первые 90 дней | Все команды на pipeline |',
  '',
  '### Открытые вопросы',
  '',
  '- BaaS — в команде Colvir или в Platform?',
  '- Терминалка (CASHIN) — отдельная команда или часть эсквайринга?',
  '- Куда относятся BPM и Automatron?',
  '- Что будет с текущими проектами PMO на Day Zero?',
  ''
].join('\n')

const PARAGRAPH_DOC = ['Alpha', '', 'Beta', '', 'Gamma', '', 'Delta', '', 'Epsilon', '', 'Zeta', ''].join('\n')

const currentMarkdown = (page: Page): Promise<string> => page.evaluate(() => {
  const app = document.querySelector('#app') as any
  return app?.__vue_app__?.config?.globalProperties?.$pinia?.state?.value?.editor?.currentFile?.markdown ?? ''
})

const editorState = (page: Page): Promise<{
  blocks: string[]
  caretBlock: string | null
  caretInTable: boolean
  focused: boolean
  tableBarVisible: boolean
  url: string
}> => page.evaluate(() => {
  const root = document.querySelector('#ag-editor-id')
  const selection = window.getSelection()
  const anchor = selection?.anchorNode
  // An empty paragraph is selected at the paragraph span element itself, not at a text node.
  const anchorElement = anchor?.nodeType === Node.ELEMENT_NODE ? anchor : anchor?.parentElement
  const caretParagraph = anchorElement?.closest('span.ag-paragraph') ?? null
  const bar = document.querySelector('.ag-table-bar')
  return {
    blocks: root ? [...root.children].map((block) => `${block.tagName}:${block.textContent?.trim() ?? ''}`) : [],
    caretBlock: caretParagraph ? `${caretParagraph.id}@${selection?.anchorOffset}` : null,
    caretInTable: !!anchorElement?.closest('table'),
    focused: document.activeElement?.classList.contains('editor-component') ?? false,
    tableBarVisible: !!bar && getComputedStyle(bar).display !== 'none' && getComputedStyle(bar).visibility !== 'hidden',
    url: location.href
  }
})

const paragraphSpan = (page: Page, text: string) =>
  page.locator('#ag-editor-id span.ag-paragraph').filter({ hasText: text }).first()

// The owner's gesture: mouse down left of the heading text (the caret lands on
// the zero-width `###` marker) and drag to the end of the last list item.
async function dragFromHeadingMarginToListEnd(page: Page): Promise<void> {
  const start = await paragraphSpan(page, 'Открытые вопросы').evaluate((element) => {
    const rect = element.getBoundingClientRect()
    return { x: rect.left - 8, y: rect.top + rect.height / 2 }
  })
  const end = await paragraphSpan(page, 'Что будет с текущими').evaluate((element) => {
    const rect = element.getBoundingClientRect()
    return { x: rect.right - 1, y: rect.top + rect.height / 2 }
  })
  await page.mouse.move(start.x, start.y)
  await page.mouse.down()
  await page.mouse.move(end.x, end.y, { steps: 8 })
  await page.mouse.up()
  await expect
    .poll(async () => page.evaluate(() => window.getSelection()?.toString() ?? ''))
    .toContain('Что будет с текущими проектами')
}

async function expectHeadingAndListDeleted(page: Page): Promise<void> {
  await expect.poll(() => currentMarkdown(page), { timeout: 5_000 }).not.toContain('Открытые вопросы')
  const markdown = await currentMarkdown(page)
  expect(markdown).not.toMatch(/^- +\S/m)
  expect(markdown).toContain('## Сроки')
  expect(markdown).toContain('Все команды на pipeline')
  // The DOM agrees with the model: no list, no heading text, the table still rendered.
  await expect(page.locator('#ag-editor-id ul')).toHaveCount(0)
  await expect(page.locator('#ag-editor-id')).not.toContainText('Открытые вопросы')
  await expect(page.locator('#ag-editor-id table')).toHaveCount(1)
  // The editor keeps focus and the caret stays in a paragraph, never in the table above.
  const state = await editorState(page)
  expect(state.focused).toBe(true)
  expect(state.caretBlock).not.toBeNull()
  expect(state.caretInTable).toBe(false)
  expect(state.tableBarVisible).toBe(false)
}

test.describe('FIX-025 native cross-block deletion', () => {
  test.use({ viewport: { width: 1100, height: 900 } })

  test.beforeEach(async ({ page }) => {
    await installTauriShim(page)
    await bootEditor(page)
  })

  for (const key of ['Backspace', 'Delete']) {
    test(`heading + list below a table: ${key} keeps model, DOM and caret in step`, async ({ page }) => {
      await openFileTab(page, `/tmp/cross-block-delete-${key}.md`, TABLE_DOC)
      await dragFromHeadingMarginToListEnd(page)

      await page.keyboard.press(key)
      await expectHeadingAndListDeleted(page)

      // A follow-up Backspace on the now-empty line neither navigates away nor
      // leaves the editor (WebKit used to lose focus on the first keystroke, and
      // an unfocused WebKit treats Backspace as history back). What the line
      // becomes next is engine-specific existing behavior and not at issue here.
      const url = page.url()
      await page.keyboard.press('Backspace')
      await expect.poll(async () => (await editorState(page)).focused, { timeout: 5_000 }).toBe(true)
      expect(page.url()).toBe(url)
      const after = await editorState(page)
      expect(after.blocks[0]).toContain('Сроки')
      expect(after.blocks[1]).toContain('pipeline')
      expect(after.caretBlock).not.toBeNull()
      const markdown = await currentMarkdown(page)
      expect(markdown).toContain('## Сроки')
      expect(markdown).toContain('Все команды на pipeline')
      expect(markdown).not.toMatch(/^- +\S/m)
    })
  }

  for (const action of ['Backspace', 'Cut']) {
    test(`keyboard selection away from the previous edit: ${action} leaves no stale blocks`, async ({ page }) => {
      await openFileTab(page, `/tmp/cross-block-stale-${action}.md`, PARAGRAPH_DOC)
      const alpha = paragraphSpan(page, 'Alpha')
      const box = await alpha.evaluate((element) => {
        const rect = element.getBoundingClientRect()
        return { x: rect.right - 1, y: rect.top + rect.height / 2 }
      })
      await page.mouse.click(box.x, box.y)
      await page.keyboard.press('End')
      // An edit narrows the render range to the first two blocks...
      await page.keyboard.type('X')
      await expect.poll(() => currentMarkdown(page)).toContain('AlphaX')
      // ...then a keyboard selection reaches the end of the fourth block without any render.
      for (let i = 0; i < 3; i++) await page.keyboard.press('Shift+ArrowDown')
      await expect
        .poll(async () => page.evaluate(() => window.getSelection()?.toString() ?? ''))
        .toBe('\nBeta\n\nGamma\n\nDelta')

      await page.keyboard.press(action === 'Cut' ? 'Meta+x' : 'Backspace')

      await expect.poll(() => currentMarkdown(page), { timeout: 5_000 }).not.toContain('Delta')
      const markdown = await currentMarkdown(page)
      expect(markdown).toContain('Epsilon')
      expect(markdown).toContain('Zeta')
      // The removed blocks are gone from the DOM as well, not only from the model.
      await expect.poll(async () => (await editorState(page)).blocks).toEqual([
        'P:AlphaX',
        'P:Epsilon',
        'P:Zeta'
      ])
      const state = await editorState(page)
      expect(state.focused).toBe(true)
      expect(state.caretBlock).toMatch(/^ag-\w+@6$/)
    })
  }
})
