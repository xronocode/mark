import { test, expect, type Locator } from '@playwright/test'
import { installTauriShim } from './fixtures/tauri-shim'
import { bootEditor, openFileTab } from './fixtures/helpers'

// START_MODULE_CONTRACT
//   PURPOSE: Verify the editor tab strip at Welcome and after opening documents.
//   SCOPE: Initial visibility, the stored hide choice, exactly one new tab per activation, focused pin projection, and focus handoff between overflow and document disclosure.
//   DEPENDS: Built renderer, Playwright, canonical Tauri shim.
//   LINKS: .grace/changes/archive/C-EDITOR-TAB-STRIP-DEFAULT/plan.xml.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   welcomeVisibilityChoices - Default and explicitly hidden visibility at startup.
// END_MODULE_MAP

const welcomeVisibilityChoices = [null, false] as const

test.use({ viewport: { width: 600, height: 400 } })

test.describe('editor-tab-strip', () => {
  for (const choice of welcomeVisibilityChoices) {
    test(`Welcome has no tab strip and opening documents respects visibility ${choice}`, async ({ page }) => {
      await installTauriShim(page)
      await page.goto('/?type=editor&wid=0&udp=/tmp/mark-e2e&debug=0')
      await page.waitForFunction(() => {
        const listeners = (window as any).__shimListeners
        return listeners && Array.from(listeners.values()).some((entry: any) => entry.event === 'mt::bootstrap-editor')
      })
      await page.evaluate((stored) => {
        ;(window as any).__emitFakeEvent('mt::bootstrap-editor', {
          addBlankTab: true,
          sideBarVisibility: false,
          ...(stored === null ? {} : { tabBarVisibility: stored })
        })
      }, choice)
      await expect(page.locator('.editor-placeholder')).toHaveCount(0)
      const strip = page.locator('.editor-tabs')
      await expect(strip).toHaveCount(0)

      for (const title of ['First document', 'Second document']) {
        await page.evaluate((name) => {
          ;(window as any).__emitFakeEvent('mt::open-new-tab', {
            pathname: `/tmp/mark-e2e/${name}.md`,
            filename: `${name}.md`,
            markdown: `# ${name}`,
            isUtf8BomEncoded: false,
            lineEnding: 'lf',
            adjustLineEndingOnSave: false
          })
        }, title)
        await expect(page.locator('.editor-component h1')).toContainText(title)
        if (choice === null) {
          await expect(strip).toBeVisible()
          await expect(strip.locator('.new-file')).toHaveCount(1)
        } else {
          await expect(strip).toBeHidden()
        }
      }
    })
  }

  test('New Tab stays visible and creates exactly one tab per pointer or keyboard activation', async ({ page }) => {
    await installTauriShim(page)
    await bootEditor(page)
    const strip = page.locator('.editor-tabs')
    const button = strip.getByRole('button', { name: 'New Tab' })
    const tabs = strip.locator('.tabs-container li')
    await expect(tabs).toHaveCount(1)
    await expect(button).toHaveCSS('opacity', '1')
    const bounds = await button.boundingBox()
    expect(bounds?.width).toBeGreaterThanOrEqual(28)
    expect(bounds?.height).toBeGreaterThanOrEqual(28)
    await page.evaluate(() => { (window as any).__invokeLog = [] })

    await button.click()
    await expect(tabs).toHaveCount(2)
    await button.press('Enter')
    await expect(tabs).toHaveCount(3)
    await button.press('Space')
    await expect(tabs).toHaveCount(4)
    expect(await page.evaluate(() => (window as any).__invokeLog
      .filter((command: string) => command === 'mt_recent_add' || command === 'mt_prefs_mutate_pin'))).toEqual([])
  })

  for (const focusedIsActive of [true, false]) {
    test(`pin projection keeps the focused tab node when active=${focusedIsActive}`, async ({ page }) => {
      await installTauriShim(page)
      await bootEditor(page, { sideBarVisibility: false })
      const paths = ['/tmp/one/same.md', '/tmp/two/same.md', '/tmp/other.md']
      for (const [index, path] of paths.entries()) await openFileTab(page, path, `# Document ${index}`)

      await page.evaluate((pinnedPath) => {
        const w = window as any
        const get = w.__mockInvoke.mt_prefs_get
        w.__focusPins = [pinnedPath]
        w.__mockInvoke.mt_prefs_get = (args: { key: string }) => args.key === 'pinnedFiles' ? w.__focusPins : get?.(args)
        w.__mockInvoke.mt_window_popup_context_menu = () => 'pinFile'
        w.__mockInvoke.mt_prefs_mutate_pin = ({ intent }: { intent: { pinned: boolean; path: string } }) => {
          w.__focusPins = intent.pinned ? [...w.__focusPins, intent.path] : w.__focusPins.filter((path: string) => path !== intent.path)
          w.__emitFakeEvent('mt::pins::changed', null)
          return true
        }
        w.__emitFakeEvent('mt::pins::changed', null)
      }, paths[1])

      const strip = page.locator('.tabs-container')
      const order = () => strip.locator('li').evaluateAll(rows => rows.map(row => row.getAttribute('title')))
      const focused = strip.locator(`li[title="${paths[0]}"]`)
      const active = strip.locator(`li[title="${paths[focusedIsActive ? 0 : 2]}"]`)
      await expect.poll(order).toEqual([paths[1], paths[0], paths[2]])
      await active.click()
      await expect(active).toHaveAttribute('aria-current', 'true')
      const original = await focused.elementHandle()

      await focused.focus()
      for (const projected of [paths, [paths[1], paths[0], paths[2]]]) {
        await page.keyboard.press('Shift+F10')
        await expect.poll(order).toEqual(projected)
        await expect(focused).toBeFocused()
        expect(await focused.evaluate((el, node) => el === node, original)).toBe(true)
        await expect(active).toHaveAttribute('aria-current', 'true')
      }

      const title = page.getByRole('button', { name: 'Document info', exact: true })
      await title.focus()
      await page.evaluate((pins) => {
        const w = window as any
        w.__focusPins = pins
        w.__emitFakeEvent('mt::pins::changed', null)
      }, paths.slice(0, 2))
      await expect.poll(order).toEqual(paths)
      await expect(title).toBeFocused()
    })
  }

  test('Escape release keeps the saved tab focused when Find is closed', async ({ page }) => {
    await installTauriShim(page)
    await bootEditor(page, { sideBarVisibility: false })
    await openFileTab(page, '/tmp/mark-e2e/escape-focus.md', '# Escape focus')

    const active = page.locator('.tabs-container li[aria-current="true"]')
    await expect(page.locator('.search-bar')).toBeHidden()
    await active.focus()
    await expect(active).toBeFocused()

    // The native menu can consume the press and release Escape into the WebView.
    await page.keyboard.up('Escape')

    await expect(active).toBeFocused()
  })

  test('Escape closes visible Find and restores editor focus', async ({ page }) => {
    await installTauriShim(page)
    await bootEditor(page, { sideBarVisibility: false })
    await openFileTab(page, '/tmp/mark-e2e/escape-find.md', '# Find\n\nSearch in the editor')
    await page.evaluate(() => (window as any).__bus.emit('find', 'find'))

    const bar = page.locator('.search-bar')
    const input = bar.locator('input').first()
    await expect(input).toBeFocused()
    await input.fill('editor')
    await input.press('Escape')

    await expect(bar).toBeHidden()
    await expect(input).toHaveValue('')
    await expect(page.locator('.editor-component[contenteditable="true"]')).toBeFocused()
  })

  for (const input of ['pointer', 'keyboard'] as const) {
    test(`overflow and the title disclosure take turns owning focus with ${input}`, async ({ page }) => {
      await installTauriShim(page)
      await bootEditor(page, { sideBarVisibility: false })
      for (let index = 1; index <= 8; index++) {
        await openFileTab(page, `/tmp/mark-e2e/long-document-${index}-for-overflow.md`, `# Document ${index}`)
      }
      const overflow = page.locator('.open-documents-toggle')
      const title = page.locator('.titlebar-title-btn')
      const details = page.locator('.doc-info-popover')
      const list = page.locator('#editor-open-documents')
      const activate = (button: Locator) => input === 'pointer' ? button.click() : button.press('Enter')

      await expect(overflow).toBeVisible()
      await activate(overflow)
      await expect(list).toBeVisible()
      await expect(details).toBeHidden()

      await activate(title)
      await expect(details).toBeVisible()
      await expect(list).toBeHidden()

      await activate(overflow)
      await expect(list).toBeVisible()
      await expect(details).toBeHidden()

      await page.keyboard.press('Escape')
      await expect(list).toBeHidden()
      await expect(overflow).toBeFocused()
    })
  }
})
