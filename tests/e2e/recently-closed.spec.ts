// FILE: tests/e2e/recently-closed.spec.ts
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Pin the FIX-009 current-run recovery in the built renderer — closing tabs fills the session-scoped history, the strip's count-badged button and popover reopen one entry or all (deterministic strip order with the active tab restored), the welcome block offers the same recovery after the last tab closes, and an independent reopen consumes the entry.
//   SCOPE: store/recentlyClosed + tabs.vue strip button/popover + welcome recovery block over the Tauri shim; no native dialogs, no ⇧⌘T native accelerator (menu-ridden — covered by the affordance-audit walk dispatching file.reopen-closed-tab).
//   DEPENDS: @playwright/test, ./fixtures/tauri-shim, the built renderer served by `npm run preview`.
//   LINKS: .grace/changes/archive/C-FIX-009-RECENTLY-CLOSED; unit twins tests/renderer/store/recently-closed.test.js and tests/renderer/components/tabs-recently-closed.test.js.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   ROOT - the fake project folder of the closed documents.
//   installClosedShim - per-test fake prefs/filesystem with a mt_open_file round trip.
//   boot - cold launch without files (addBlankTab).
//   tabNames - the tab bar file names in order plus the active one.
//   historyCount - the recently-closed store entry count through the pinia state.
//   openDoc - one mt_open_file invoke (arrival funnel) for a pathname.
//   openThreeDocs - open alpha/beta/gamma and wait for three tabs and an empty history.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   LAST_CHANGE: v1.0.0 - 2026-10-21 C-FIX-009-RECENTLY-CLOSED: new — fails without the record hook (no strip button after a close), without deterministic Reopen-all ordering, and when an independent reopen does not consume the entry.
// END_CHANGE_SUMMARY

import { test, expect, Page } from '@playwright/test'
import { installTauriShim } from './fixtures/tauri-shim'

const ROOT = '/tmp/mark-e2e-recently-closed'

async function installClosedShim(page: Page, documents: Record<string, string> = {}) {
  await page.addInitScript(({ root, documents }) => {
    ;(window as any).__mockInvoke = {
      ...(window as any).__mockInvoke,
      mt_prefs_get: () => null,
      mt_prefs_set: () => null,
      mt_fs_stat: ({ path }: { path: string }) => ({
        isFile: path.endsWith('.md') && !path.includes('gone'),
        isDirectory: path === root,
        size: 10,
        mode: 0,
        mtimeMs: Date.now(),
        isSymbolicLink: false
      }),
      mt_walk_project: () => null,
      mt_reopen_closed_files: async ({ entries }: { entries: Array<{ pathname: string, wasActive: boolean }> }) => {
        const reopened = entries.map((entry) => !entry.pathname.includes('refused'))
        const successes = entries.map((entry, index) => ({ ...entry, index })).filter(({ index }) => reopened[index])
        for (const entry of successes) {
          ;(window as any).__emitFakeEvent('mt::open-new-tab', {
            pathname: entry.pathname,
            filename: entry.pathname.split('/').pop(),
            markdown: documents[entry.pathname] ?? '# reopened',
            selected: false
          })
          for (let attempt = 0; attempt < 100; attempt++) {
            const app = (document.getElementById('app') as any)?.__vue_app__
            const tabs = app?.config.globalProperties.$pinia.state.value.editor?.tabs ?? []
            if (tabs.some((tab: { pathname: string }) => tab.pathname === entry.pathname)) break
            await new Promise(resolve => setTimeout(resolve, 5))
          }
        }
        const selected = successes.filter(entry => entry.wasActive).at(-1) ?? successes.at(-1)
        if (selected) {
          ;(window as any).__emitFakeEvent('mt::activate-owned-document', { pathname: selected.pathname })
        }
        return { reopened, selectedIndex: selected?.index ?? null }
      },
      mt_open_file: (args: any) => {
        const p = Array.isArray(args?.args) ? args.args[0] : args?.pathname
        ;(window as any).__emitFakeEvent('mt::open-new-tab', {
          pathname: p,
          filename: p.split('/').pop(),
          markdown: documents[p] ?? `# ${p.split('/').pop()}\n`,
          isUtf8BomEncoded: false,
          lineEnding: 'lf',
          adjustLineEndingOnSave: false
        })
        return null
      }
    }
  }, { root: ROOT, documents })
}

async function boot(page: Page) {
  await page.goto('/?type=editor&wid=0&udp=/tmp/mark-e2e&debug=0')
  await page.waitForFunction(() => {
    const ls = (window as any).__shimListeners
    if (!ls) return false
    for (const m of ls.values()) if (m.event === 'mt::bootstrap-editor') return true
    return false
  }, undefined, { timeout: 15_000 })
  await page.evaluate(() => {
    ;(window as any).__emitFakeEvent('mt::bootstrap-editor', {
      addBlankTab: true,
      markdownList: [],
      lineEnding: 'lf',
      sideBarVisibility: true,
      tabBarVisibility: true,
      sourceCodeModeEnabled: false
    })
  })
}

const tabNames = (page: Page) => page.evaluate(() => {
  const items = Array.from(document.querySelectorAll('.tabs-container li'))
  return {
    names: items.map((li) => (li.querySelector('.name, .filename, span') as HTMLElement | null)?.textContent?.trim() || li.textContent!.trim()),
    active: (document.querySelector('.tabs-container li.active') as HTMLElement | null)?.textContent?.trim() || ''
  }
})

const historyCount = (page: Page) => page.evaluate(() => {
  const el = document.querySelector('#app') as any
  const state = el?.__vue_app__?.config?.globalProperties?.$pinia?.state?.value
  return (state?.recentlyClosed?.entries || []).length
})

const openDoc = (page: Page, pathname: string) =>
  page.evaluate((p) => (window as any).__mockInvoke.mt_open_file({ args: [p] }), pathname)

// Open three named documents (alpha active), ready to be closed.
const openThreeDocs = async (page: Page) => {
  await openDoc(page, `${ROOT}/alpha.md`)
  await openDoc(page, `${ROOT}/beta.md`)
  await openDoc(page, `${ROOT}/gamma.md`)
  await expect.poll(async () => (await tabNames(page)).names.length, { timeout: 10_000 }).toBe(3)
  await expect.poll(async () => historyCount(page)).toBe(0)
}

test.describe('recently closed tabs (FIX-009 current-run recovery)', () => {
  test.beforeEach(async ({ page }) => {
    await installTauriShim(page)
    await installClosedShim(page)
  })

  test('closing tabs fills the history; the strip button count matches; Reopen all restores strip order and the active tab', async ({ page }) => {
    await boot(page)
    await openThreeDocs(page)

    // Close gamma (active) and then beta by their own close glyphs; the
    // strip stays up with alpha, so the recovery button renders beside
    // the + (at zero tabs the welcome block owns recovery instead).
    await page.locator('.tabs-container li', { hasText: 'gamma' }).locator('.close-icon').click()
    await page.locator('.tabs-container li', { hasText: 'beta' }).locator('.close-icon').click()
    await expect.poll(async () => (await tabNames(page)).names.length).toBe(1)
    await expect.poll(async () => historyCount(page)).toBe(2)
    await expect(page.locator('.recently-closed-toggle .recently-closed-badge')).toHaveText('2')

    // Reopen all through the strip popover: beta and gamma come back in
    // strip order after alpha, and gamma (active at its close) ends
    // selected.
    await page.locator('.recently-closed-toggle').click()
    await expect(page.locator('.recently-closed-popover')).toBeVisible()
    await expect(page.locator('.recently-closed-popover .rc-row')).toHaveCount(2)
    await page.locator('.recently-closed-popover .rc-reopen-all').click()

    await expect.poll(async () => (await tabNames(page)).names.length, { timeout: 10_000 }).toBe(3)
    const tabs = await tabNames(page)
    expect(tabs.names[0]).toContain('alpha.md')
    expect(tabs.names[1]).toContain('beta.md')
    expect(tabs.names[2]).toContain('gamma.md')
    // gamma was the active tab at its close time — deterministic Reopen
    // all re-selects it even though beta reopens first.
    await expect.poll(async () => (await tabNames(page)).active).toContain('gamma.md')
    await expect.poll(async () => historyCount(page)).toBe(0)
  })

  test('the popover reopens one entry and consumes it; a missing file drops with a notice', async ({ page }) => {
    await boot(page)
    await openDoc(page, `${ROOT}/alpha.md`)
    await openDoc(page, `${ROOT}/gone.md`)
    await expect.poll(async () => (await tabNames(page)).names.length).toBe(2)

    // Close gone.md (the active one) by its own glyph; alpha keeps the
    // strip — and the recovery button — on screen.
    await page.locator('.tabs-container li', { hasText: 'gone' }).locator('.close-icon').click()
    await expect.poll(async () => historyCount(page)).toBe(1)

    await page.locator('.recently-closed-toggle').click()
    // The single row is the missing gone.md: dropped with the localized
    // notice, nothing reopens.
    await page.locator('.recently-closed-popover .rc-row-button').first().click()
    await expect.poll(async () => historyCount(page)).toBe(0)
    await expect.poll(async () => (await tabNames(page)).names.length).toBe(1)

    // Close alpha too, then reopen it through the popover row.
    await page.locator('.tabs-container li', { hasText: 'alpha' }).locator('.close-icon').click()
    // alpha was the last tab: the welcome block owns this reopen.
    await page.locator('.row-recovery').first().click()
    await expect.poll(async () => (await tabNames(page)).names.length, { timeout: 10_000 }).toBe(1)
    expect((await tabNames(page)).names[0]).toContain('alpha.md')
    await expect.poll(async () => historyCount(page)).toBe(0)
  })

  test('Reopen all retains refused entries and selects the last acknowledged tab', async ({ page }) => {
    await boot(page)
    await openDoc(page, `${ROOT}/alpha.md`)
    await openDoc(page, `${ROOT}/beta.md`)
    await openDoc(page, `${ROOT}/refused.md`)
    await expect.poll(async () => (await tabNames(page)).names.length).toBe(3)
    await page.locator('.tabs-container li', { hasText: 'refused' }).locator('.close-icon').click()
    await page.locator('.tabs-container li', { hasText: 'beta' }).locator('.close-icon').click()
    await expect.poll(async () => historyCount(page)).toBe(2)

    await page.locator('.recently-closed-toggle').click()
    await page.locator('.recently-closed-popover .rc-reopen-all').click()

    await expect.poll(async () => (await tabNames(page)).active).toContain('beta.md')
    await expect.poll(async () => historyCount(page)).toBe(1)
    await expect(page.locator('.tabs-container li', { hasText: 'refused.md' })).toHaveCount(0)
  })

  test('an independent reopen consumes the entry (arrival funnel)', async ({ page }) => {
    await boot(page)
    await openDoc(page, `${ROOT}/alpha.md`)
    await openDoc(page, `${ROOT}/beta.md`)
    await page.locator('.tabs-container li.active .close-icon').first().click() // closes beta (active)
    await expect.poll(async () => historyCount(page)).toBe(1)

    // Open beta again through the generic open path (Recent files /
    // dialog funnel in the product): the closed-tab entry is consumed.
    await openDoc(page, `${ROOT}/beta.md`)
    await expect.poll(async () => historyCount(page)).toBe(0)
    await expect.poll(async () => (await tabNames(page)).names.length).toBe(2)
    // Consumed history means no strip button.
    await expect(page.locator('.recently-closed-toggle')).toHaveCount(0)
  })

  for (const membershipChanged of [false, true]) {
    test(`projects pinned tabs into navigation and restores a mixed Close all batch (pins changed: ${membershipChanged})`, async ({ page }) => {
      await page.addInitScript((pinnedPath) => {
        const w = window as any
        const getPref = w.__mockInvoke.mt_prefs_get
        w.__mixedClosePinPath = pinnedPath
        w.__mockInvoke.mt_prefs_get = (args: { key: string }) =>
          args.key === 'pinnedFiles' ? [w.__mixedClosePinPath] : getPref(args)
      }, `${ROOT}/gamma.md`)
      await boot(page)
      await openThreeDocs(page)
      const projected = ['gamma.md', 'alpha.md', 'beta.md']
      await expect.poll(async () => (await tabNames(page)).names).toEqual(projected)
      const strip = page.locator('.tabs-container')
      await expect(strip.locator('li').first()).toHaveAttribute('aria-description', 'Pinned')

      await strip.locator('li', { hasText: 'gamma.md' }).click()
      await page.evaluate(() => (window as any).__emitFakeEvent('mt::menu-invoked', 'tabs.cycleForward'))
      await expect(strip.locator('li.active')).toContainText('alpha.md')

      await page.evaluate(() => (window as any).__emitFakeEvent('mt::open-documents-menu-invoked', 'view.open-documents'))
      const list = page.getByRole('dialog', { name: 'Open documents' })
      await expect(list.locator('.document-name')).toHaveText(projected)
      await list.getByRole('button', { name: 'Close all' }).click()
      const welcome = page.locator('.welcome-screen')
      await expect(welcome).toBeVisible()
      await page.keyboard.press('Escape')
      if (membershipChanged) {
        await page.evaluate((path) => {
          const w = window as any
          w.__mixedClosePinPath = path
          w.__emitFakeEvent('mt::pins::changed', null)
        }, `${ROOT}/beta.md`)
      }
      await welcome.getByText('Reopen all', { exact: false }).click()

      const restored = membershipChanged ? ['beta.md', 'gamma.md', 'alpha.md'] : projected
      await expect.poll(async () => (await tabNames(page)).names).toEqual(restored)
      await expect(strip.locator('li.active')).toContainText('alpha.md')
      await expect(strip.locator('li').first()).toHaveAttribute('aria-description', 'Pinned')
    })
  }

  test('a pointer drag reorders within either group and rejects a drop across groups', async ({ page }) => {
    await page.addInitScript((paths) => {
      const w = window as any
      const getPref = w.__mockInvoke.mt_prefs_get
      w.__mockInvoke.mt_prefs_get = (args: { key: string }) =>
        args.key === 'pinnedFiles' ? paths : getPref(args)
    }, [`${ROOT}/beta.md`, `${ROOT}/delta.md`])
    await boot(page)
    await openThreeDocs(page)
    await openDoc(page, `${ROOT}/delta.md`)
    const strip = page.locator('.tabs-container')
    const order = () => expect.poll(async () => (await tabNames(page)).names)
    await order().toEqual(['beta.md', 'delta.md', 'alpha.md', 'gamma.md'])
    const drag = async (source: string, target: string, fraction: number) => {
      const from = await strip.locator('li', { hasText: source }).boundingBox()
      const to = await strip.locator('li', { hasText: target }).boundingBox()
      if (!from || !to) throw new Error('Both tabs must have a bounding box')
      await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2)
      await page.mouse.down()
      await page.mouse.move(to.x + to.width * fraction, to.y + to.height / 2, { steps: 12 })
      await page.mouse.up()
    }

    await drag('delta.md', 'beta.md', 0.2)
    await order().toEqual(['delta.md', 'beta.md', 'alpha.md', 'gamma.md'])
    await expect(strip.locator('li.active')).toContainText('delta.md')
    await drag('beta.md', 'gamma.md', 0.8)
    await order().toEqual(['delta.md', 'beta.md', 'alpha.md', 'gamma.md'])
    await expect(strip.locator('li.active')).toContainText('delta.md')

    await drag('alpha.md', 'gamma.md', 0.8)
    await order().toEqual(['delta.md', 'beta.md', 'gamma.md', 'alpha.md'])
    await expect(strip.locator('li.active')).toContainText('delta.md')

    const from = await strip.locator('li', { hasText: 'alpha.md' }).boundingBox()
    const to = await strip.locator('li', { hasText: 'gamma.md' }).boundingBox()
    if (!from || !to) throw new Error('Both tabs must have a bounding box')
    await page.mouse.move(from.x + 16, from.y + from.height / 2)
    await page.mouse.down()
    await page.mouse.move(to.x + to.width * 0.2, to.y + to.height / 2, { steps: 12 })
    await expect(strip.locator('.gu-mirror')).toHaveCount(1)
    await page.evaluate((path) => {
      const app = (document.querySelector('#app') as any).__vue_app__
      const tabs = app.config.globalProperties.$pinia.state.value.editor.tabs
      const target = tabs.find((tab: any) => tab.pathname === path)
      target.pathname = path.replace('gamma.md', 'renamed.md')
      target.filename = 'renamed.md'
    }, `${ROOT}/gamma.md`)
    await expect(strip.locator('.gu-mirror')).toHaveCount(0)
    await page.mouse.up()
    await order().toEqual(['delta.md', 'beta.md', 'renamed.md', 'alpha.md'])
    await expect(strip.locator('li.active')).toContainText('delta.md')
  })

  test('the welcome block recovers when the last tab closes mid-run', async ({ page }) => {
    await boot(page)
    await openDoc(page, `${ROOT}/alpha.md`)
    await openDoc(page, `${ROOT}/beta.md`)
    for (let i = 0; i < 2; i++) {
      await page.locator('.tabs-container li.active .close-icon').first().click()
      await page.waitForTimeout(50)
    }
    await expect(page.locator('.welcome-screen')).toBeVisible()

    // Primary action = reopen the NEWEST closed tab. The active tab
    // (beta) closed first, alpha closed last — so alpha is newest.
    await page.locator('.row-recovery').first().click()
    await expect.poll(async () => (await tabNames(page)).names.length, { timeout: 10_000 }).toBe(1)
    expect((await tabNames(page)).names[0]).toContain('alpha.md')
    await expect.poll(async () => historyCount(page)).toBe(1)
  })
})
