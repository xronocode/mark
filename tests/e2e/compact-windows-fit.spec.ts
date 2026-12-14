import { test, expect, type Locator, type Page, type TestInfo } from '@playwright/test'
import { installTauriShim } from './fixtures/tauri-shim'
import { bootEditor, openFileTab } from './fixtures/helpers'
import { writeFile } from 'node:fs/promises'

// START_MODULE_CONTRACT
//   PURPOSE: C-COMPACT-WINDOWS-FIT e2e — the compact geometry walker (the quick-settings panel is viewport-bound at the 600x400 editor minimum on all three tabs with pinned toolbar/footer and a single body scroll region), the approved 428px metrics at the 640x620 and 1440x900 reference sizes, the real-keyboard focus routes for the five new targets (the «Aa» button, the View-tab family tile, the Page-tab Reset row, the sheet Close button) and the Advanced-sheet keyboard modality (Tab/Shift+Tab wrap never reaching the page behind, focus restored on both close paths).
//   SCOPE: Built renderer in chromium (the plan's command) with the canonical Tauri shim; viewport-pinned per the settings-shell.spec.ts canon; real keyboard input only — a synthetic focus() call is never evidence.
//   DEPENDS: Playwright, canonical Tauri shim, editor boot helpers, the quickSettings shell components, the shared Advanced sheet.
//   LINKS: C-COMPACT-WINDOWS-FIT; M-061; M-011; C-SETTINGS-KEYBOARD-FOCUS; tests/e2e/settings-shell.spec.ts (the focus harness canon); tests/e2e/page-width-panel.spec.ts (the boot fixtures).
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   installCompactPrefs - Canonical shim plus captured preference writes (__compactWrites) and read-through state for the invariant write counts.
//   walkPanelGeometry - The compact geometry walker: every .quick-settings-popover descendant rect inside the viewport below the title bar, plus the scroll-container census.
//   writesSettled - Observe bootstrap writes settling before capturing focus-state invariants (never a timing-budget bypass).
//   focusThroughKeyboard - Reach a real target by Tab, recording any WebKit Option-Tab fallback.
//   focusStateCompact - Read focus presentation and the value/geometry/class/write invariant without changing focus.
//   checkKeyboardFocusCompact - Prove the canon 2px accent outline from actual keyboard input, with before/focused captures and Tab-away.
//   Rect - the panel-geometry walker's offender record shape.
//   atSize - setViewportSize helper for the metrics test.
//   openPanel - opens the quick-settings popover and waits for it.
//   rectOf - element rect snapshot helper.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - 2026-12-09 C-COMPACT-AA-KEYBOARD-ORIGIN: start the Aa focus check
//     from the adjacent mode control and return to Aa by keyboard after Tab-away.
//   - 2026-12-03 C-SIDEBAR-FILES-RECENTS T-040: exercise the compact
//     Open documents popup, the exact-fit boundary and View focus routes.
//   - 2026-12-04 C-EDITOR-TAB-STRIP-DEFAULT: cover compact pin and document action routes.
//   LAST_CHANGE: C-COMPACT-WINDOWS-FIT T-001..T-004: new spec — compact walker at 600x400/640x620/1440x900, the real-keyboard focus routes and the sheet trap integrity groups.
// END_CHANGE_SUMMARY

type Rect = { left: number; right: number; top: number; bottom: number }

const rectOf = (loc: Locator): Promise<Rect> =>
  loc.evaluate((el) => {
    const r = el.getBoundingClientRect()
    return { left: r.left, right: r.right, top: r.top, bottom: r.bottom }
  })

const atSize = async (page: Page, w: number, h: number) => {
  await page.setViewportSize({ width: w, height: h })
}

async function installCompactPrefs(page: Page): Promise<void> {
  await installTauriShim(page)
  await page.addInitScript(() => {
    const w = window as any
    // Capture both prefs transports for the focus invariant write counts.
    w.__compactWrites = []
    w.__prefsState = {}
    const trackWrite = (args: { key: string; value: unknown }) => {
      w.__compactWrites.push(args)
      w.__prefsState[args.key] = args.value
    }
    w.__mockInvoke.mt_prefs_set = (args: { key: string; value: unknown }) => {
      trackWrite(args)
      return null
    }
    w.__mockInvoke['mt::prefs::set'] = (args: { key: string; value: unknown }) => {
      trackWrite(args)
      return null
    }
    const baseGetAll = w.__mockInvoke.mt_prefs_get_all
    w.__mockInvoke.mt_prefs_get_all = () => ({
      ...(baseGetAll ? baseGetAll() : {}),
      ...w.__prefsState
    })
    w.__mockInvoke['mt::prefs::get'] = (args: { key: string } | string) => {
      const key = typeof args === 'string' ? args : args && args.key
      return key in w.__prefsState ? w.__prefsState[key] : null
    }
    const baseGet = w.__mockInvoke.mt_prefs_get
    w.__mockInvoke.mt_prefs_get = (args: { key: string }) =>
      args.key in w.__prefsState ? w.__prefsState[args.key] : baseGet?.(args) ?? null
    w.__mockInvoke.mt_fs_stat = () => ({
      isFile: true,
      isDirectory: false,
      size: 100,
      mtimeMs: Date.now(),
      mode: 0,
      isSymbolicLink: false
    })
  })
}

const openPanel = async (page: Page) => {
  const btn = page.locator('.quick-settings-btn')
  await expect(btn).toBeVisible({ timeout: 10_000 })
  await btn.click()
  const panel = page.locator('.quick-settings-popover')
  await expect(panel).toBeVisible({ timeout: 5_000 })
  return panel
}

/**
 * The compact geometry walker: the panel and every descendant rect must
 * lie fully inside the viewport below the title bar (the settings-shell
 * overflow tolerances, ±0.5px), and the census of scrollable elements
 * inside the panel names the single scroll region.
 */
async function walkPanelGeometry(page: Page) {
  return page.evaluate(() => {
    const vw = window.innerWidth
    const vh = window.innerHeight
    const bar = document.querySelector('.title-bar')
    const barBottom = bar ? bar.getBoundingClientRect().bottom : 0
    const panel = document.querySelector('.quick-settings-popover')
    if (!panel) return { missing: true, vw, vh, barBottom, panelTop: 0, offenders: [], scrollers: [] }
    const offenders: { tag: string; cls: string; left: number; right: number; top: number; bottom: number }[] = []
    const panelRect = panel.getBoundingClientRect()
    if (panelRect.top < barBottom - 0.5) {
      offenders.push({ tag: panel.tagName, cls: panel.className.slice(0, 80), left: panelRect.left, right: panelRect.right, top: panelRect.top, bottom: panelRect.bottom })
    }
    // Elements INSIDE the scroll region (.quick-body) legitimately lay out
    // beyond the clip — their rects describe scrolled content, not overflow
    // of the panel. Geometry offenders are the panel shell and everything
    // outside the scroll region.
    const scrollRegion = panel.querySelector('.quick-body')
    const elements: Element[] = [panel, ...Array.from(panel.querySelectorAll('*'))
      .filter((el) => !scrollRegion?.contains(el))]
    for (const el of elements) {
      const rect = (el as HTMLElement).getBoundingClientRect()
      if (rect.width === 0 && rect.height === 0) continue
      if (rect.right > vw + 0.5 || rect.left < -0.5 || rect.bottom > vh + 0.5 || rect.top < -0.5) {
        offenders.push({
          tag: el.tagName,
          cls: (el as HTMLElement).className?.toString?.().slice(0, 80) ?? '',
          left: rect.left, right: rect.right, top: rect.top, bottom: rect.bottom
        })
      }
    }
    const scrollers = Array.from(panel.querySelectorAll('*'))
      .filter((el) => {
        const node = el as HTMLElement
        if (!node.className?.toString?.().trim()) return false
        const cs = getComputedStyle(node)
        const scrolls = cs.overflowX === 'auto' || cs.overflowX === 'scroll' || cs.overflowY === 'auto' || cs.overflowY === 'scroll'
        // Inline text ellipsis (family-name labels) reports scrollWidth >
        // clientWidth by design — only real scroll CONTAINERS count.
        return scrolls && (node.scrollHeight > node.clientHeight + 1 || node.scrollWidth > node.clientWidth + 1)
      })
      .map((el) => `${el.tagName}.${(el as HTMLElement).className?.toString?.().slice(0, 40) ?? ''}`)
    return { missing: false, vw, vh, barBottom, panelTop: panelRect.top, offenders, scrollers }
  })
}

// The editor boot schedules session/position persistence independently of
// keyboard focus; observe those real bootstrap writes settling before
// capturing control-only invariants (the settings-shell canon's poll).
async function writesSettled(page: Page) {
  await expect.poll(async () => {
    const first = await page.evaluate(() => (window as any).__compactWrites.length)
    await page.waitForTimeout(120)
    return first === (await page.evaluate(() => (window as any).__compactWrites.length))
  }).toBe(true)
}

async function focusThroughKeyboard(page: Page, target: Locator, info: TestInfo, label: string) {
  let reached = false
  for (const key of info.project.name.includes('webkit') ? ['Tab', 'Alt+Tab'] : ['Tab']) {
    const visited = await page.evaluateHandle(() => new Set<Element>())
    let presses = 0
    try {
      for (; presses < 140; presses++) {
        await page.keyboard.press(key)
        if (await target.evaluate((el) => document.activeElement === el)) { reached = true; break }
        if (await page.evaluate((seen) => {
          const active = document.activeElement!
          if (seen.has(active)) return true
          seen.add(active)
          return false
        }, visited)) break
      }
    } finally { await visited.dispose() }
    info.annotations.push({ type: 'keyboard-route', description: `${label}: ${key}, ${presses + 1} presses, reached=${reached}` })
    if (reached) return
  }
  expect(reached, `No real keyboard route to ${label}`).toBe(true)
}

async function focusStateCompact(page: Page, target: Locator) {
  return target.evaluate((el) => {
    const style = getComputedStyle(el)
    const probe = document.createElement('span')
    probe.style.cssText = 'position:absolute;color:var(--prefAccent)'
    el.append(probe)
    const accent = getComputedStyle(probe).color
    probe.remove()
    const anchor = el.closest('.quick-settings-popover, .pref-sheet') ?? document.body
    const ar = anchor.getBoundingClientRect()
    const r = el.getBoundingClientRect()
    return {
      focused: document.activeElement === el, focusVisible: el.matches(':focus-visible'), accent,
      outline: { style: style.outlineStyle, width: style.outlineWidth, offset: style.outlineOffset, color: style.outlineColor },
      invariant: {
        value: 'value' in el ? String((el as HTMLInputElement).value) : el.getAttribute('aria-checked'),
        checked: el.getAttribute('aria-checked'),
        classes: el.className,
        bounds: { x: r.x - ar.x, y: r.y - ar.y, width: r.width, height: r.height },
        writes: (window as any).__compactWrites.length
      }
    }
  })
}

async function checkKeyboardFocusCompact(
  page: Page, target: Locator, anchor: Locator, info: TestInfo, label: string
) {
  await target.scrollIntoViewIfNeeded()
  await writesSettled(page)
  await page.mouse.move(1, 1)
  const before = await focusStateCompact(page, target)
  expect(before.focused, `${label}: setup must start outside the target`).toBe(false)
  const beforePath = info.outputPath(`${label}-before.png`)
  const beforeImage = await anchor.screenshot({ path: beforePath, animations: 'disabled', caret: 'hide' })
  await focusThroughKeyboard(page, target, info, label)
  const after = await focusStateCompact(page, target)
  const statePath = info.outputPath(`${label}-state.json`)
  await writeFile(statePath, JSON.stringify({
    before, after,
    keyboardRoutes: info.annotations.filter((item) => item.type === 'keyboard-route'),
    writes: await page.evaluate(() => (window as any).__compactWrites)
  }, null, 2))
  await info.attach(`${label}-state`, { path: statePath, contentType: 'application/json' })
  expect(after.focusVisible, label).toBe(true)
  expect(after.invariant, `${label}: focus must not change value, geometry, selection or writes`).toEqual(before.invariant)
  const focusedPath = info.outputPath(`${label}-focused.png`)
  const focusedImage = await anchor.screenshot({ path: focusedPath, animations: 'disabled', caret: 'hide' })
  await info.attach(`${label}-before`, { path: beforePath, contentType: 'image/png' })
  await info.attach(`${label}-focused`, { path: focusedPath, contentType: 'image/png' })
  expect.soft(after.outline, label).toEqual({ style: 'solid', width: '2px', offset: '1px', color: after.accent })
  expect.soft(focusedImage.equals(beforeImage), `${label}: the painted anchor must visibly distinguish focus`).toBe(false)
  await page.keyboard.press('Tab')
  const away = await focusStateCompact(page, target)
  expect(away.focused).toBe(false)
  expect.soft(away.outline.style, label).not.toBe('solid')
}

/**
 * Compact windows fit (C-COMPACT-WINDOWS-FIT).
 *
 * The editor window's minimum is 600x400 (tauri.conf.json minWidth/
 * minHeight); the settings window is fixed 640x620.
 */

test.use({ viewport: { width: 600, height: 400 } })

test.describe('compact windows fit (C-COMPACT-WINDOWS-FIT)', () => {
  test.beforeEach(async ({ page }) => {
    await installCompactPrefs(page)
    await bootEditor(page)
  })

  test('quick settings panel: every tab fits fully inside the viewport at the 600x400 minimum', async ({ page }) => {
    // The editor minimum (tauri.conf.json minWidth/minHeight).
    expect(await page.evaluate(() => [window.innerWidth, window.innerHeight])).toEqual([600, 400])
    const panel = await openPanel(page)
    for (const [index, name] of [[0, 'Page'], [1, 'View'], [2, 'Tables']] as const) {
      await panel.locator('.quick-tab').nth(index).click()
      const walk = await walkPanelGeometry(page)
      expect(walk.missing, `${name}: the panel must be open`).toBe(false)
      expect(walk.offenders,
        `${name}: every panel element is fully inside the viewport below the title bar — offenders ${JSON.stringify(walk.offenders)}`
      ).toEqual([])
      // The body is the SINGLE scroll region: no other element scrolls.
      expect(
        walk.scrollers.filter((cls) => !cls.includes('quick-body')),
        `${name}: the body is the only scroll container inside the panel`
      ).toEqual([])
    }
  })

  test('quick settings panel: the toolbar and footer stay pinned while the body scrolls to every row at 600x400', async ({ page }) => {
    const panel = await openPanel(page)
    await panel.locator('.quick-tab').nth(0).click() // the Page tab carries the deepest content
    const toolbarBefore = await rectOf(panel.locator('.quick-toolbar'))
    const footerBefore = await rectOf(panel.locator('.quick-openall'))
    const body = panel.locator('.quick-body')
    const scroll = await body.evaluate((el) => {
      el.scrollTop = el.scrollHeight
      return {
        scrollTop: el.scrollTop,
        maxScroll: el.scrollHeight - el.clientHeight,
        lastChildBottom: (el.children.length ? el.children[el.children.length - 1] : el).getBoundingClientRect().bottom,
        vh: window.innerHeight
      }
    })
    // The body scrolls when its content exceeds the remaining height.
    expect(scroll.maxScroll, 'the body must scroll at 600x400 on the Page tab').toBeGreaterThan(0)
    expect(scroll.scrollTop).toBe(scroll.maxScroll)
    // Every row/control is reachable by that scroll alone: the last row
    // lands inside the viewport, and the pinned chrome did not move.
    expect(scroll.lastChildBottom).toBeLessThanOrEqual(scroll.vh + 0.5)
    expect(await rectOf(panel.locator('.quick-toolbar'))).toEqual(toolbarBefore)
    expect(await rectOf(panel.locator('.quick-openall'))).toEqual(footerBefore)
    await expect(panel.locator('.quick-toolbar')).toBeVisible()
    await expect(panel.locator('.quick-openall')).toBeVisible()
  })

  test('quick settings panel: the approved 428px metrics hold at 640x620 and 1440x900', async ({ page }) => {
    for (const [w, h, name] of [[640, 620, '640x620'], [1440, 900, '1440x900']] as const) {
      await atSize(page, w, h)
      const panel = await openPanel(page)
      const metrics = await panel.evaluate((el) => {
        const cs = getComputedStyle(el)
        const r = el.getBoundingClientRect()
        return {
          width: cs.width, radius: cs.borderRadius, shadow: cs.boxShadow,
          maxHeight: cs.maxHeight,
          panelBottom: r.bottom, vh: window.innerHeight, vw: window.innerWidth
        }
      })
      expect(metrics.width, `${name}: the approved 428px width is verbatim`).toBe('428px')
      expect(metrics.radius, `${name}: the approved 12px radius is verbatim`).toBe('12px')
      expect(metrics.shadow, `${name}: the settings shadow is verbatim`).not.toBe('none')
      // The viewport binding is the only height cap (100vh - 64px); the
      // computed style reports the resolved used value in px.
      expect(Math.abs(parseFloat(metrics.maxHeight) - (metrics.vh - 64)),
        `${name}: the viewport binding is the only height cap`
      ).toBeLessThanOrEqual(0.5)
      expect(metrics.panelBottom, `${name}: the panel stays inside the viewport`).toBeLessThanOrEqual(metrics.vh + 0.5)
      const walk = await walkPanelGeometry(page)
      expect(walk.offenders, `${name}: nothing clips`).toEqual([])
      // At the tallest realistic viewport the cap must not bind (the View
      // tab's natural content fits); at 640x620 the cap MAY bind for tall
      // tabs — that is the designed single-scroll-region behavior, already
      // proven by the pinned-toolbar test at the 600x400 minimum.
      if (h >= 800) {
        const bodyFits = await panel.locator('.quick-body').evaluate((el) => el.scrollHeight <= el.clientHeight + 1)
        expect(bodyFits, `${name}: the cap must not bind below the natural content height (no body scroll)`).toBe(true)
      }
      await page.keyboard.press('Escape') // close before the next size
    }
  })

  test('shows keyboard focus on the quick-settings Aa button and Space opens the panel', async ({ page }, info) => {
    const panel = await openPanel(page)
    const toolbar = page.locator('.title-bar')
    const button = toolbar.locator('.quick-settings-btn')
    await expect(panel).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(panel).toBeHidden()

    // Use neighboring toolbar controls as the keyboard route. Blurring
    // the button leaves the browser's Tab starting point after it.
    await expect(button).toBeFocused()
    await page.keyboard.press('Shift+Tab')
    await expect(toolbar.getByRole('button', { name: 'Standard', exact: true })).toBeFocused()
    await checkKeyboardFocusCompact(page, button, toolbar, info, 'compact-aa-button')

    // The focus-ring check tabs away. Return to Aa by keyboard before activation.
    await page.keyboard.press('Shift+Tab')
    await expect(button).toBeFocused()
    await page.keyboard.press('Space')
    await expect(panel).toBeVisible()
  })

  test('shows keyboard focus on the View tab family tile', async ({ page }, info) => {
    const panel = await openPanel(page)
    await panel.locator('.quick-tab').nth(1).click()
    const tile = panel.locator('.theme-family-tile[data-family="github"]')
    await expect(tile).toBeVisible()
    await checkKeyboardFocusCompact(page, tile, panel, info, 'compact-family-tile')
  })

  test('shows keyboard focus on the Page tab Reset row', async ({ page }, info) => {
    const panel = await openPanel(page)
    const reset = panel.locator('.quick-page-tab .linkish')
    await expect(reset).toBeVisible()
    await checkKeyboardFocusCompact(page, reset, panel, info, 'compact-reset-row')
  })
})

test.describe('compact windows fit (C-COMPACT-WINDOWS-FIT): settings sheet trap', () => {
  test.use({ viewport: { width: 640, height: 620 } })

  const openShortcutsSheet = async (page: Page) => {
    await installCompactPrefs(page)
    await page.goto('/?type=settings&wid=0&udp=/tmp/mark-compact-sheet&debug=0')
    await page.locator('.pref-container').waitFor({ state: 'visible', timeout: 15_000 })
    await page.locator('.pref-toolbar [data-tab="advanced"]').click()
    const opener = page.locator('.pref-tab-page--advanced').getByRole('button', { name: 'Edit…' }).first()
    await opener.click()
    const sheet = page.locator('.pref-sheet')
    await expect(sheet).toBeVisible({ timeout: 10_000 })
    return { opener, sheet }
  }

  const focusablesInSheet = (page: Page) =>
    page.evaluate(() => {
      const sheet = document.querySelector('.pref-sheet')
      if (!sheet) return 0
      return Array.from(sheet.querySelectorAll(
        'button:not([disabled]), input:not([type="hidden"]):not([disabled]), select:not([disabled]), textarea:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])'
      )).length
    })

  const landing = (page: Page) =>
    page.evaluate(() => {
      const sheet = document.querySelector('.pref-sheet')
      const active = document.activeElement as HTMLElement | null
      return {
        inside: !!(sheet && active && sheet.contains(active)),
        key: active ? `${active.tagName}.${active.className?.toString?.().slice(0, 48) ?? ''}` : 'none'
      }
    })

  test('sheet panel wraps within the sheet panel and never reaches the page behind', async ({ page }) => {
    const { sheet } = await openShortcutsSheet(page)
    // The trap claims initial focus inside the panel.
    await expect.poll(async () => (await landing(page)).inside,
      'opening the sheet claims focus inside the panel').toBe(true)
    // A full Tab cycle: every landing stays inside; the transcript wraps.
    const size = await focusablesInSheet(page)
    expect(size).toBeGreaterThan(1)
    const transcript: string[] = []
    const outside: string[] = []
    for (let i = 0; i < size + 2; i++) {
      await page.keyboard.press('Tab')
      const at = await landing(page)
      transcript.push(at.key)
      if (!at.inside) outside.push(at.key)
    }
    expect(outside, 'no Tab keystroke lands on the dimmed page behind').toEqual([])
    expect(new Set(transcript).size, 'the cycle wraps (revisits focusables) instead of escaping').toBeLessThan(transcript.length)
    // Shift+Tab cycles the other direction and stays inside too.
    await page.keyboard.press('Shift+Tab')
    for (let i = 0; i < 3; i++) {
      const at = await landing(page)
      expect(at.inside, 'no Shift+Tab keystroke lands on the dimmed page behind').toBe(true)
      await page.keyboard.press('Shift+Tab')
    }
    await expect(sheet).toBeVisible()
  })

  test('sheet panel restores focus to the invoking control when the sheet closes', async ({ page }) => {
    // Escape path: the capture-phase handler closes and the trap releases.
    const { opener, sheet } = await openShortcutsSheet(page)
    await page.keyboard.press('Escape')
    await expect(sheet).toHaveCount(0)
    expect(await opener.evaluate((el) => document.activeElement === el),
      'Escape closes the sheet and restores the invoking control').toBe(true)

    // Close-button path: reopen, close via the header button.
    await opener.click()
    await expect(page.locator('.pref-sheet')).toBeVisible()
    await page.locator('.pref-sheet-close').click()
    await expect(page.locator('.pref-sheet')).toHaveCount(0)
    expect(await opener.evaluate((el) => document.activeElement === el),
      'the Close button closes the sheet and restores the invoking control').toBe(true)
  })

  test('shows keyboard focus on the sheet close button', async ({ page }, info) => {
    const { sheet } = await openShortcutsSheet(page)
    // The trap's initial claim is programmatic; blur, then walk in by real
    // Tab (the trap pulls focus back inside, keeping the route real).
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur())
    const close = page.locator('.pref-sheet-close')
    await checkKeyboardFocusCompact(page, close, sheet, info, 'compact-sheet-close')
    await expect(sheet).toBeVisible()
  })
})

test.describe('Open documents at the editor minimum', () => {
  test('reserves overflow space only below exact fit and keeps an open list anchored', async ({ page }, info) => {
    await installTauriShim(page)
    await bootEditor(page)
    for (const n of [1, 2, 3, 4, 5]) {
      await openFileTab(page, `/tmp/documents/document-${n}.md`, `# Document ${n}`)
    }

    // Give each real rendered shell an integer width to exercise equality
    // and its adjacent CSS pixels independently of platform font metrics.
    await page.addStyleTag({ content: '.editor-tabs .tabs-container li { width: 128px; box-sizing: border-box }' })
    const strip = page.locator('.editor-tabs')
    const toggle = strip.getByRole('button', { name: 'Open documents' })
    const popup = page.getByRole('dialog', { name: 'Open documents' })
    const rows = popup.locator('.document-open')
    const exactFit = await strip.evaluate((element) => {
      const track = element.querySelector('.tabs-container')!.getBoundingClientRect().width
      const actions = Array.from(element.querySelectorAll('.strip-action'))
        .reduce((sum, el) => sum + el.getBoundingClientRect().width, 0)
      return track + actions + innerWidth - element.getBoundingClientRect().width
    })
    expect(Number.isInteger(exactFit)).toBe(true)
    await expect(toggle).toBeVisible()
    const stationary = await rectOf(toggle)
    await strip.locator('.scrollable-tabs').evaluate((element) => { element.scrollLeft = 0 })
    expect(await rectOf(toggle)).toEqual(stationary)
    expect(stationary.right - stationary.left).toBeGreaterThanOrEqual(28)
    expect(stationary.bottom - stationary.top).toBeGreaterThanOrEqual(28)

    await toggle.click()
    await expect(rows.first()).toBeFocused()
    await page.keyboard.press('Tab')
    await expect(popup.locator('.document-close').first()).toBeFocused()
    await page.keyboard.press('Tab')
    await expect(rows.nth(1)).toBeFocused()
    await page.keyboard.press('Shift+Tab')
    await page.keyboard.press('Shift+Tab')
    await expect(rows.first()).toBeFocused()
    await expect(toggle).toHaveAttribute('aria-expanded', 'true')
    const popupRect = await rectOf(popup)
    expect(popupRect.top).toBe((await rectOf(strip)).bottom)
    expect(popupRect.right).toBeLessThanOrEqual(600)
    expect(popupRect.bottom).toBeLessThanOrEqual(400)
    const screenshot = info.outputPath('open-documents-600x400.png')
    await page.screenshot({ path: screenshot })
    await info.attach('open-documents-600x400', { path: screenshot, contentType: 'image/png' })

    await atSize(page, exactFit, 400)
    await expect(toggle).toHaveCount(0)
    await expect(rows.first()).toBeFocused()
    expect((await rectOf(popup)).right).toBe(exactFit - 5)
    await page.keyboard.press('Escape')
    await expect(popup).toBeHidden()
    await expect(strip.locator('li.active')).toBeFocused()

    await atSize(page, exactFit + 1, 400)
    await expect(toggle).toHaveCount(0)
    await atSize(page, exactFit - 1, 400)
    await expect(toggle).toBeVisible()
    await focusThroughKeyboard(page, toggle, info, 'open-documents-overflow')
    await atSize(page, exactFit, 400)
    await expect(toggle).toHaveCount(0)
    await expect(strip.locator('li.active')).toBeFocused()

    await atSize(page, exactFit - 1, 400)
    await expect(toggle).toBeVisible()
    const title = page.getByRole('button', { name: 'Document info' })
    await title.focus()
    await expect(title).toBeFocused()
    await atSize(page, exactFit, 400)
    await expect(toggle).toHaveCount(0)
    await expect(title).toBeFocused()
    await expect(popup).toBeHidden()
  })

  test('moves focus from the overflow button to the editor when View hides the strip', async ({ page }) => {
    await installCompactPrefs(page)
    await atSize(page, 600, 400)
    await bootEditor(page, { tabBarVisibility: true, sideBarVisibility: false })
    await page.evaluate(() => {
      const fixture = (window as any).__mockInvoke
      const stat = fixture.mt_fs_stat()
      const read = fixture.mt_fs_read
      fixture.mt_fs_stat = ({ path }: { path: string }) => path.endsWith('.before')
        ? { isFile: false, isDirectory: false }
        : stat
      fixture.mt_fs_read = (args: { path: string }) => {
        const number = args.path.match(/document-(\d+)\.md$/)?.[1]
        return number ? `# Document ${number}` : read(args)
      }
    })
    for (const n of [1, 2, 3, 4, 5]) {
      await openFileTab(page, `/tmp/documents/document-${n}.md`, `# Document ${n}`)
    }
    await page.addStyleTag({ content: '.editor-tabs .tabs-container li { width: 128px; box-sizing: border-box }' })

    const strip = page.locator('.editor-tabs')
    const overflow = strip.getByRole('button', { name: 'Open documents' })
    const editor = page.locator('.editor-component')
    const toggleFromView = () => page.evaluate(() => {
      ;(window as any).__emitFakeEvent('mt::toggle-tabbar-menu-invoked', 'view.toggle-tabbar')
    })
    await expect(editor.locator('h1')).toBeVisible()
    await overflow.focus()
    await expect(overflow).toBeFocused()
    await toggleFromView()

    await expect(strip).toBeHidden()
    await expect(editor).toBeFocused()
    await expect(editor.locator('h1')).toContainText('Document 5')

    await toggleFromView()
    await expect(overflow).toBeVisible()
    const outside = page.getByRole('button', { name: 'Document info' })
    await outside.focus()
    await toggleFromView()
    await expect(strip).toBeHidden()
    await expect(outside).toBeFocused()
  })

  test('the empty Pinned pane offers the current saved file and transfers focus after pinning', async ({ page }) => {
    await installCompactPrefs(page)
    await bootEditor(page, { tabBarVisibility: false, sideBarVisibility: true })
    const pathname = '/tmp/documents/current.md'
    await openFileTab(page, pathname, '# Current document')
    await page.getByRole('tab', { name: 'Pinned', exact: true }).click()
    const pane = page.getByRole('tabpanel', { name: 'Pinned' })
    await expect(pane.getByText(/document info/)).toBeVisible()
    await expect(pane.getByText(/Drag a saved Markdown tab here/)).toHaveCount(0)
    const action = pane.getByRole('button', { name: /Add to Pinned.*current\.md/ })
    await action.press('Space')
    await expect(action).toHaveCount(0)
    await expect(pane.getByRole('button', { name: pathname })).toBeFocused()
    expect(await page.evaluate(() => (window as any).__prefsState.pinnedFiles)).toEqual([pathname])
  })

  test('the title disclosure pins and unpins the current saved file with the strip hidden', async ({ page }) => {
    await installCompactPrefs(page)
    await bootEditor(page, { tabBarVisibility: false, sideBarVisibility: false })
    const pathname = '/tmp/documents/current.md'
    await openFileTab(page, pathname, '# Current document')
    await expect(page.locator('.editor-tabs')).toBeHidden()
    const trigger = page.getByRole('button', { name: 'Document info' })
    const info = page.getByRole('dialog', { name: 'Document info' })
    await expect(trigger).toHaveAttribute('aria-description', 'Add to Pinned')
    await trigger.press('Enter')
    await expect(info.getByRole('button', { name: 'Add to Pinned' })).toBeFocused()
    await expect(info.getByRole('button', { name: 'Copy path' })).toBeVisible()
    await page.keyboard.press('Enter')
    await expect(info).toHaveCount(0)
    await expect(trigger).toBeFocused()
    expect(await page.evaluate(() => (window as any).__prefsState.pinnedFiles)).toEqual([pathname])

    await trigger.click()
    await info.getByRole('button', { name: 'Remove from Pinned' }).click()
    await expect(info).toHaveCount(0)
    expect(await page.evaluate(() => (window as any).__prefsState.pinnedFiles)).toEqual([])
  })

  test('transfers focus between Document info and Open documents at the editor minimum', async ({ page }) => {
    await installCompactPrefs(page)
    await atSize(page, 600, 400)
    await bootEditor(page, { tabBarVisibility: false, sideBarVisibility: false })
    await openFileTab(page, '/tmp/documents/current.md', '# Current document')
    const trigger = page.getByRole('button', { name: 'Document info' })
    const info = page.getByRole('dialog', { name: 'Document info' })
    const openDocs = page.getByRole('dialog', { name: 'Open documents' })
    const openFromView = () => page.evaluate(() => {
      ;(window as any).__emitFakeEvent('mt::open-documents-menu-invoked', 'view.open-documents')
    })

    await trigger.press('Enter')
    await expect(info.getByRole('button', { name: 'Add to Pinned' })).toBeFocused()
    await expect(info.getByRole('button', { name: 'Copy path' })).toBeInViewport()
    await openFromView()
    await expect(info).toHaveCount(0)
    await expect(openDocs.locator('.document-open').first()).toBeFocused()

    await trigger.click()
    await expect(openDocs).toBeHidden()
    await expect(info.getByRole('button', { name: 'Add to Pinned' })).toBeFocused()
    await page.keyboard.press('Escape')
    await expect(info).toHaveCount(0)
    await expect(trigger).toBeFocused()
  })

  test('closing a row while its menu is pending restores focus in Open documents at the editor minimum', async ({ page }, info) => {
    await installCompactPrefs(page)
    await atSize(page, 600, 400)
    await bootEditor(page, { tabBarVisibility: false, sideBarVisibility: false })
    await openFileTab(page, '/tmp/documents/first.md', '# First document')
    await openFileTab(page, '/tmp/documents/second.md', '# Second document')
    await page.evaluate(() => {
      const fixture = window as any
      fixture.__mockInvoke.mt_window_popup_context_menu = () => new Promise((resolve) => {
        fixture.__finishOpenDocumentsMenu = () => resolve(null)
      })
      fixture.__emitFakeEvent('mt::open-documents-menu-invoked', 'view.open-documents')
    })
    const popup = page.getByRole('dialog', { name: 'Open documents' })
    const first = popup.getByRole('button', { name: 'first.md · /tmp/documents' })
    const second = popup.getByRole('button', { name: 'second.md · /tmp/documents' })
    await expect(first).toBeFocused()
    await focusThroughKeyboard(page, second, info, 'open-documents-second-row')
    await page.keyboard.press('Shift+F10')
    await expect.poll(() => page.evaluate(() => typeof (window as any).__finishOpenDocumentsMenu)).toBe('function')
    await page.evaluate(() => (window as any).__bus.emit('cmd::execute', 'file.close-tab'))
    await expect(second).toHaveCount(0)
    await expect(popup).toBeVisible()
    await page.evaluate(() => (window as any).__finishOpenDocumentsMenu())
    await expect(first).toBeFocused()
  })

  test('Settings search reaches the strip switch and View persists the same preference', async ({ page, context }) => {
    const settings = await context.newPage()
    await installCompactPrefs(settings)
    await settings.goto('/?type=settings&wid=0&udp=/tmp/mark-compact-sheet&debug=0')
    await expect(settings.locator('.pref-container')).toBeVisible()
    await settings.keyboard.press('Control+f')
    const search = settings.getByRole('searchbox')
    await search.fill('Show editor tabs')
    await settings.getByRole('option', { name: /Show editor tabs/ }).click()
    const toggle = settings.getByRole('switch', { name: 'Show editor tabs' })
    await expect(toggle).toHaveAttribute('aria-checked', 'true')

    await installCompactPrefs(page)
    await bootEditor(page)
    await expect(page.locator('.editor-tabs')).toBeVisible()
    await toggle.click()
    await expect(toggle).toHaveAttribute('aria-checked', 'false')
    expect(await settings.evaluate(() => (window as any).__prefsState.tabBarVisibility)).toBe(false)

    await page.evaluate(() => {
      const w = window as any
      w.__prefsState.tabBarVisibility = false
      w.__emitFakeEvent('mt::user-preference', { tabBarVisibility: false })
    })
    await expect(page.locator('.editor-tabs')).toBeHidden()

    await page.evaluate(() => (window as any).__emitFakeEvent('mt::toggle-tabbar-menu-invoked', 'view.toggle-tabbar'))
    await expect(page.locator('.editor-tabs')).toBeVisible()
    expect(await page.evaluate(() => (window as any).__compactWrites.filter(({ key }: any) => key === 'tabBarVisibility')))
      .toEqual([{ key: 'tabBarVisibility', value: true }])
    await settings.close()
  })

  test('the View route opens with the strip hidden and stays open on Welcome after Close all', async ({ page }) => {
    await installTauriShim(page)
    await bootEditor(page, { tabBarVisibility: false, sideBarVisibility: false })
    await openFileTab(page, '/tmp/documents/document.md', '# Document')
    const editor = page.locator('.editor-component')
    await editor.locator('h1').click()
    await expect(editor).toBeFocused()
    await page.keyboard.insertText('Draft ')
    const popup = page.getByRole('dialog', { name: 'Open documents' })
    const openFromView = () => page.evaluate(() => {
      ;(window as any).__emitFakeEvent('mt::open-documents-menu-invoked', 'view.open-documents')
    })

    await openFromView()
    await expect(popup.locator('.document-open').first()).toBeFocused()
    await expect(page.locator('.open-documents-toggle')).toHaveCount(0)
    const titleGap = (await rectOf(popup)).top - (await rectOf(page.locator('.title-bar'))).bottom
    expect(titleGap).toBeGreaterThanOrEqual(0)
    expect(titleGap).toBeLessThanOrEqual(1)
    await page.keyboard.press('Escape')
    await expect(editor).toBeFocused()

    await openFromView()
    const closeAll = popup.getByRole('button', { name: 'Close all' })
    const unsavedDialog = page.getByRole('dialog', { name: 'Unsaved changes' })
    await closeAll.click()
    await expect(unsavedDialog).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(unsavedDialog).toBeHidden()
    await expect(closeAll).toBeFocused()

    await closeAll.click()
    await unsavedDialog.getByRole('button', { name: 'Discard' }).click()
    await expect(popup.getByRole('status')).toHaveText('No open documents')
    await expect(popup.getByRole('heading')).toBeFocused()
    await page.keyboard.press('Escape')
    await expect(popup).toBeHidden()
    await expect(page.locator('.welcome-heading')).toBeFocused()

    await openFromView()
    await expect(popup.getByRole('heading')).toBeFocused()
  })
})

test.describe('editor-tab-strip DRAG-01 scroll edge', () => {
  for (const kind of ['pinned', 'ordinary', 'cross-group'] as const) {
    test(`DRAG-01 real drag at the scroll edge keeps group isolation: ${kind}`, async ({ page }, info) => {
      await atSize(page, 600, 400)
      await installCompactPrefs(page)
      await bootEditor(page, { tabBarVisibility: true, sideBarVisibility: false })
      const files = Array.from({ length: 9 }, (_, index) => `/tmp/drag-edge/file-${index}.md`)
      for (const [index, path] of files.entries()) await openFileTab(page, path, `# File ${index}\n`)
      const source = files[0]
      const destination = kind === 'cross-group' ? files[8] : files[7]
      const pins = kind === 'pinned' ? files.slice(0, 8).reverse()
        : kind === 'ordinary' ? [files[8]] : files.slice(0, 2).reverse()
      await page.addStyleTag({ content: '.editor-tabs .tabs-container > li { width: 132px; box-sizing: border-box }' })
      await page.evaluate((pins) => {
        const w = window as any
        w.__prefsState.pinnedFiles = pins
        w.__invokeLog = []
        w.__reorderOperations = []
        const pinia = (document.querySelector('#app') as any).__vue_app__.config.globalProperties.$pinia
        const editor = pinia._s.get('editor')
        const reorder = editor.EXCHANGE_TABS_BY_ID
        editor.EXCHANGE_TABS_BY_ID = (parameters: unknown) => {
          w.__reorderOperations.push(parameters)
          return reorder(parameters)
        }
        w.__emitFakeEvent('mt::pins::changed', null)
      }, pins)
      const track = page.locator('.scrollable-tabs')
      const strip = track.locator('.tabs-container')
      const tab = (path: string) => strip.locator(`li[title="${path}"]:not(.gu-mirror)`)
      const projection = () => strip.locator('li:not(.gu-mirror)').evaluateAll(rows => rows.map(row => row.getAttribute('title')))
      const expectedBefore = kind === 'ordinary' ? [files[8], ...files.slice(0, 8)] : files
      await expect.poll(projection).toEqual(expectedBefore)
      await tab(source).focus()
      await page.keyboard.press('Enter')
      await expect(tab(source)).toHaveClass(/active/)
      await expect(tab(source)).toBeFocused()
      await track.evaluate(el => { el.scrollLeft = 0 })
      // Activation can enqueue writes for earlier file positions. Establish a
      // quiet interval before measuring the gesture.
      let stable = 0
      let lastCount = -1
      await expect.poll(async () => {
        const count = await page.evaluate(() => (window as any).__invokeLog.length)
        stable = count === lastCount ? stable + 1 : 0
        lastCount = count
        return stable
      }, { intervals: [400, 400, 500, 500], timeout: 10000 }).toBeGreaterThanOrEqual(3)
      const viewport = await track.boundingBox()
      const from = await tab(source).boundingBox()
      const offscreen = await tab(destination).boundingBox()
      if (!viewport || !from || !offscreen) throw new Error('Expected real drag geometry')
      expect(offscreen.x).toBeGreaterThan(viewport.x + viewport.width)
      const start = { x: Math.max(from.x, viewport.x) + 42, y: from.y + from.height / 2 }
      expect(start.x).toBeLessThan(viewport.x + viewport.width)
      await expect.poll(() => page.evaluate(({ x, y }) => {
        const hit = document.elementFromPoint(x, y)
        return hit?.closest('li')?.getAttribute('title')
      }, start)).toBe(source)
      const snapshot = () => page.evaluate(() => {
        const w = window as any
        const editor = (document.querySelector('#app') as any).__vue_app__.config.globalProperties.$pinia.state.value.editor
        return { tabs: editor.tabs.map(({ id, pathname }: any) => ({ id, pathname })), active: editor.currentFile.id,
          text: editor.currentFile.markdown, pins: [...w.__prefsState.pinnedFiles], reorder: [...w.__reorderOperations],
          io: w.__invokeLog.filter((command: string) => command === 'mt_prefs_mutate_pin' ||
            /^mt_recent_(add|remove|clear|insert)/.test(command) || /^mt_prefs_set/.test(command)) }
      })
      const before = await snapshot()
      const { y } = start
      let scroll = 0
      let hovered
      await page.mouse.move(start.x, y)
      await page.mouse.down()
      try {
        await page.mouse.move(start.x + 30, y, { steps: 6 })
        await expect(strip.locator('.gu-mirror')).toHaveCount(1)
        await page.mouse.move(viewport.x + viewport.width - 3, y, { steps: 12 })
        await expect.poll(() => track.evaluate(el => el.scrollLeft), { timeout: 10000 }).toBeGreaterThan(0)
        await expect.poll(() => track.evaluate(el => Math.abs(el.scrollWidth - el.clientWidth - el.scrollLeft)),
          { timeout: 12000 }).toBeLessThanOrEqual(1)
        const revealed = await tab(destination).boundingBox()
        if (!revealed) throw new Error('The autoscroller did not reveal the destination')
        const release = { x: revealed.x + revealed.width * 0.64, y }
        expect(release.x).toBeLessThan(viewport.x + viewport.width - 20)
        const hit = () => page.evaluate(({ x, y }) => document.elementsFromPoint(x, y)
          .map(el => el.closest('li:not(.gu-mirror)')?.getAttribute('title')).find(Boolean), release)
        await page.mouse.move(release.x, y, { steps: 8 })
        // Dragula can move the source over the pointer as its placeholder.
        await expect.poll(async () => [destination, source].includes(await hit() ?? '')).toBe(true)
        scroll = await track.evaluate(el => el.scrollLeft)
        hovered = await snapshot()
        await info.attach('drag01-before-release', { body: JSON.stringify({ kind, release, scroll,
          hit: await hit(), temporaryProjection: await projection(), before, hovered }), contentType: 'application/json' })
        expect(hovered).toEqual(before)
      } finally {
        await page.mouse.up()
      }
      await expect(strip.locator('.gu-mirror')).toHaveCount(0)
      const updated = [...files.slice(1, 8), source, files[8]]
      const expectedAfter = kind === 'cross-group' ? expectedBefore
        : kind === 'ordinary' ? [files[8], ...updated.slice(0, 8)] : updated
      await info.attach('drag01-after-release', { body: JSON.stringify({ kind, projection: await projection(),
        state: await snapshot(), expectedAfter }), contentType: 'application/json' })
      await expect.poll(projection).toEqual(expectedAfter)
      await expect(tab(source)).toBeFocused()
      const after = await snapshot()
      expect(after.active).toBe(before.active)
      expect(after.text).toBe(before.text)
      expect(after.pins).toEqual(pins)
      expect(after.tabs.map((entry: any) => entry.pathname)).toEqual(kind === 'cross-group' ? files : updated)
      expect(after.io.filter((command: string) => !/^mt_prefs_set/.test(command)))
        .toEqual(before.io.filter((command: string) => !/^mt_prefs_set/.test(command)))
      expect(after.reorder).toHaveLength(kind === 'cross-group' ? 0 : 1)
      await info.attach('drag01-edge', { body: JSON.stringify({ kind, scroll, viewport, offscreen, before, hovered, after }),
        contentType: 'application/json' })
    })
  }
})

test.describe('editor-tab-strip FIT-02 popup handoff at 600 × 400', () => {
  for (const method of ['keyboard', 'pointer'] as const) {
    for (const first of ['info', 'list'] as const) {
      test(`FIT-02 ${method} takeover from ${first} keeps one accessible popup`, async ({ page }, witness) => {
        await atSize(page, 600, 400)
        await installCompactPrefs(page)
        await page.addInitScript(() => {
          const w = window as any
          const fileStat = w.__mockInvoke.mt_fs_stat
          w.__mockInvoke.mt_fs_stat = (args: { path: string }) =>
            args.path.endsWith('.before') ? { ...fileStat(args), isFile: false } : fileStat(args)
        })
        await bootEditor(page, { tabBarVisibility: true, sideBarVisibility: false })
        const files = Array.from({ length: 6 }, (_, index) => `/tmp/fit02/long-document-filename-${index}.md`)
        for (const [index, name] of files.entries()) await openFileTab(page, name, `# Document ${index}\n\nEditorial content.\n`)
        const triggers = {
          info: page.getByRole('button', { name: 'Document info' }),
          list: page.getByRole('button', { name: 'Open documents' })
        }
        const dialogs = {
          info: page.getByRole('dialog', { name: 'Document info' }),
          list: page.getByRole('dialog', { name: 'Open documents' })
        }
        const activate = async (name: keyof typeof triggers) => {
          const button = triggers[name]
          if (method === 'keyboard') await button.press('Enter', { timeout: 7000 })
          else await button.click({ timeout: 7000 })
        }
        const focused = {
          info: () => dialogs.info.getByRole('button', { name: 'Add to Pinned' }),
          list: () => dialogs.list.locator('.document-open').first()
        }
        const lastAction = {
          info: () => dialogs.info.getByRole('button', { name: 'Copy path' }),
          list: () => dialogs.list.getByRole('button', { name: 'Close All', exact: true })
        }
        const other = (name: keyof typeof triggers) => name === 'info' ? 'list' : 'info'
        const verify = async (name: keyof typeof triggers) => {
          await expect(dialogs[name]).toBeVisible()
          await expect(dialogs[other(name)]).toBeHidden()
          await expect(focused[name]()).toBeFocused()
          await expect(lastAction[name]()).toBeInViewport()
        }
        const reachLast = async (name: keyof typeof triggers) => {
          for (let step = 0; step < files.length * 2 + 3; step++) {
            if (await lastAction[name]().evaluate(element => element === document.activeElement)) break
            const key = witness.project.use.browserName === 'webkit' && name === 'info' ? 'Alt+Tab' : 'Tab'
            await page.keyboard.press(key)
          }
          await expect(lastAction[name]()).toBeFocused()
        }
        const second = other(first)
        await activate(first)
        await verify(first)
        await reachLast(first)
        await activate(second)
        await verify(second)
        await reachLast(second)
        await page.keyboard.press('Escape')
        await expect(dialogs[second]).toBeHidden()
        await expect(triggers[second]).toBeFocused()

        await activate(second)
        await verify(second)
        await activate(second)
        await expect(dialogs[second]).toBeHidden()
        await expect(triggers[second]).toBeFocused()

        await activate(first)
        await verify(first)
        // Click the active document's text surface below the popups, not
        // an unrelated title action. The native destination keeps focus.
        const editor = page.locator('.editor-component')
        const outside = await editor.evaluate(element => {
          const rect = element.getBoundingClientRect()
          for (const y of [rect.top + 24, rect.top + 52]) {
            for (const x of [rect.left + 28, rect.left + 90, rect.left + 150]) {
              if (element.contains(document.elementFromPoint(x, y))) return { x, y }
            }
          }
          return null
        })
        expect(outside).not.toBeNull()
        await page.mouse.click(outside!.x, outside!.y)
        await expect(dialogs[first]).toBeHidden()
        await expect(editor).toBeFocused()
        await witness.attach('fit02-popup-focus', { body: JSON.stringify({ method, first, second, lastActionReached: true,
          escapeRestored: true, repeatedTriggerRestored: true, outsideEditorFocused: true }), contentType: 'application/json' })
      })
    }
  }
})

test.describe('editor-tab-strip DRAG-02 reorder destination changes mid-gesture', () => {
  for (const change of ['rename', 'close', 'pin'] as const) {
    test('a cancelled drag does not activate another tab after destination ' + change, async ({ page }) => {
      const [source, destination, neighbor, current] = ['a', 'b', 'c', 'peer']
        .map(name => '/tmp/drag-destination/' + name + '.md')
      await atSize(page, 1000, 600)
      await installCompactPrefs(page)
      await bootEditor(page)
      const paths = [source, destination, neighbor, current]
      for (const path of paths) await openFileTab(page, path, '# ' + path)
      const strip = page.locator('.tabs-container')
      const row = (path: string) => strip.locator('li[title="' + path + '"]:not(.gu-mirror)')
      await expect(row(current)).toHaveAttribute('aria-current', 'true')
      await row(source).focus()
      const from = await row(source).boundingBox()
      const to = await row(destination).boundingBox()
      if (!from || !to) throw new Error('Expected visible drag source and destination')
      const release = { x: to.x + to.width * 0.25, y: to.y + to.height / 2 }
      await page.mouse.move(from.x + from.width * 0.35, from.y + from.height / 2)
      await page.mouse.down()
      try {
        await page.mouse.move(release.x, release.y, { steps: 10 })
        await expect(strip.locator('.gu-mirror')).toHaveCount(1)
        await page.evaluate(({ change, destination }) => {
          const w = window as any
          const pinia = (document.querySelector('#app') as any).__vue_app__.config.globalProperties.$pinia
          const editor = pinia._s.get('editor')
          const target = editor.tabs.find((tab: { pathname: string }) => tab.pathname === destination)
          if (change === 'pin') {
            w.__prefsState.pinnedFiles = [destination]
            w.__emitFakeEvent('mt::pins::changed', null)
          } else if (change === 'close') {
            void editor.CLOSE_TAB(target)
          } else {
            target.pathname = destination + '.renamed.md'
          }
        }, { change, destination })
        await expect(strip.locator('.gu-mirror')).toHaveCount(0)
        if (change === 'pin') {
          // Both ends of the cancelled pointer gesture now target the
          // source, so the browser will emit a real click on that tab.
          await expect.poll(() => page.evaluate(({ x, y }) =>
            document.elementFromPoint(x, y)?.closest('li')?.getAttribute('title'), release)).toBe(source)
          await page.evaluate(() => new Promise<void>(resolve => {
            requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
          }))
        }
      } finally {
        await page.mouse.up()
      }
      await expect(row(current)).toHaveAttribute('aria-current', 'true')
      await expect(row(source)).toBeFocused()
      const readCanonical = () => page.evaluate(() => {
        const pinia = (document.querySelector('#app') as any).__vue_app__.config.globalProperties.$pinia
        return pinia._s.get('editor').tabs.map((tab: { pathname: string }) => tab.pathname)
      })
      const expected = change === 'close' ? [source, neighbor, current]
        : change === 'rename' ? [source, destination + '.renamed.md', neighbor, current] : paths
      expect(await readCanonical()).toEqual(expected)

      // Moving focus with the keyboard and making a fresh click work
      // immediately after discarding a release from the old gesture.
      await row(neighbor).press('Enter')
      await expect(row(neighbor)).toHaveAttribute('aria-current', 'true')
      await row(source).click({ position: { x: 20, y: 12 } })
      await expect(row(source)).toHaveAttribute('aria-current', 'true')
    })
  }
})
