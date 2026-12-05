import { test, expect, type Locator } from '@playwright/test'
import { installTauriShim } from './fixtures/tauri-shim'
import { bootEditor, openFileTab } from './fixtures/helpers'

// START_MODULE_CONTRACT
//   PURPOSE: Verify the editor tab strip at Welcome and after opening documents.
//   SCOPE: Initial visibility, the stored hide choice, exactly one new tab per activation, and focus handoff between overflow and document disclosure.
//   DEPENDS: Built renderer, Playwright, canonical Tauri shim.
//   LINKS: .grace/changes/active/C-EDITOR-TAB-STRIP-DEFAULT/plan.xml.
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
