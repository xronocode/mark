import { expect, test, type Page } from '@playwright/test'
import { readFileSync } from 'node:fs'
import { bootEditor, openFileTab } from './fixtures/helpers'
import { installTauriShim } from './fixtures/tauri-shim'
import type { RecentRemoval } from '../../src/renderer/src/ipc/contract/types'

// START_MODULE_CONTRACT
//   PURPOSE: Exercise addressed editor menus and shared tab visibility across renderer instances.
//   SCOPE: Two browser pages with injected native events and preference storage.
//   DEPENDS: Playwright, built renderer, and the Tauri shim.
//   LINKS: .grace/changes/archive/C-EDITOR-MULTIWINDOW-REBASED/plan.xml T-006 and T-007.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   prepareEditor - Install the shim and a shared preference transport double.
//   emit - Deliver an event to one prepared renderer page.
//   loadShimContract - Load a blank page for testing the isolated browser IPC double.
//   NativeIpcParity - Shapes of the shared native and browser fixture cases.
//   parity - Contract cases shared by browser checks and native Rust tests.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - C-EDITOR-MULTIWINDOW: exercise the browser IPC double against the native contract fixture.
//   - C-EDITOR-MULTIWINDOW T-007: boot the secondary page with the product URL and native bootstrap payload.
// END_CHANGE_SUMMARY

async function prepareEditor(page: Page, label = 'main') {
  await installTauriShim(page, label)
  await page.addInitScript(() => {
    const w = window as any
    w.__invokeLog = []
    w.__mockInvoke = {
      ...(w.__mockInvoke || {}),
      mt_cmd_new_editor_window: () => null,
      mt_close_window: () => null,
      mt_prefs_get: ({ key }: { key: string }) =>
        key === 'tabBarVisibility' ? JSON.parse(localStorage.getItem(key) ?? 'null') : null,
      mt_prefs_set: ({ key, value }: { key: string; value: unknown }) => {
        if (key === 'tabBarVisibility') localStorage.setItem(key, JSON.stringify(value))
      }
    }
  })
}

async function emit(page: Page, event: string, payload: unknown) {
  const delivered = await page.evaluate(({ event, payload }) =>
    (window as any).__emitFakeEvent(event, payload), { event, payload })
  expect(delivered).toBeGreaterThan(0)
}

test('an addressed New Window preserves the source document and the second editor opens at Welcome', async ({ page, context }) => {
  await prepareEditor(page)
  await bootEditor(page)
  await openFileTab(page, '/tmp/mark-e2e/first.md', '# First editor')
  await emit(page, 'mt::editor-menu-invoked', 'file.new-window')
  await expect.poll(() => page.evaluate(() => (window as any).__invokeLog
    .filter((command: string) => command === 'mt_cmd_new_editor_window').length)).toBe(1)

  const second = await context.newPage()
  await prepareEditor(second, 'editor-e2e-secondary')
  await second.goto('/index.html')
  await second.waitForFunction(() => Array.from((window as any).__shimListeners?.values() ?? [])
    .some((entry: any) => entry.event === 'mt::bootstrap-editor'))
  await emit(second, 'mt::bootstrap-editor', {
    addBlankTab: false,
    nativeSessionRole: 'secondary',
    markdownList: [],
    lineEnding: 'default',
    sideBarVisibility: true,
    tabBarVisibility: true,
    sourceCodeModeEnabled: false
  })
  await expect.poll(() => second.evaluate(() => (window as any).__invokeLog
    .filter((command: string) => command === 'mt_drain_pending_opens').length)).toBe(1)
  await expect(second.locator('.welcome-screen')).toBeVisible()
  await expect(second.locator('.editor-tabs')).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Document info' })).toHaveText('first.md')
  await expect(page.locator('.editor-component h1')).toContainText('First editor')
})

test('addressed View toggle reaches the other editor through committed preference readback', async ({ page, context }) => {
  const second = await context.newPage()
  await prepareEditor(page)
  await prepareEditor(second)
  await bootEditor(page)
  await bootEditor(second)
  await openFileTab(page, '/tmp/mark-e2e/first.md', '# First editor')
  await openFileTab(second, '/tmp/mark-e2e/second.md', '# Second editor')
  await expect(page.locator('.editor-tabs')).toBeVisible()
  await expect(second.locator('.editor-tabs')).toBeVisible()

  await page.evaluate(() => {
    window.dispatchEvent(new CustomEvent('mark:native:mt::toggle-tabbar-menu-invoked', {
      detail: 'view.toggle-tabbar'
    }))
  })
  await expect(page.locator('.editor-tabs')).toBeHidden()
  await expect(second.locator('.editor-tabs')).toBeVisible()
  // The stored value is authoritative even when the event carries an older value.
  await emit(second, 'mt::user-preference', { tabBarVisibility: true })
  await expect(second.locator('.editor-tabs')).toBeHidden()
  await expect(page.getByRole('button', { name: 'Document info' })).toHaveText('first.md')
  await expect(second.getByRole('button', { name: 'Document info' })).toHaveText('second.md')
  await expect(page.locator('.editor-component h1')).toContainText('First editor')
  await expect(second.locator('.editor-component h1')).toContainText('Second editor')
})

test('a matching native Quit cancellation dismisses the prompt and keeps the draft', async ({ page }) => {
  await prepareEditor(page)
  await bootEditor(page)
  await openFileTab(page, '/tmp/mark-e2e/quit.md', '# Keep this draft')
  const heading = page.locator('.editor-component h1')
  await heading.click()
  await page.keyboard.press('End')
  await page.keyboard.type(' revised')
  await expect(heading).toContainText('revised')

  await emit(page, 'mt::prepare-app-quit', { request: 'first-quit' })
  const dialog = page.getByRole('dialog', { name: 'Unsaved changes' })
  await expect(dialog).toBeVisible()
  await emit(page, 'mt::cancel-app-quit', { request: 'stale-quit' })
  await expect(dialog).toBeVisible()
  await emit(page, 'mt::cancel-app-quit', { request: 'first-quit' })
  await expect(dialog).toBeHidden()
  await expect(heading).toContainText('revised')

  await emit(page, 'mt::prepare-app-quit', { request: 'next-quit' })
  await expect(dialog).toBeVisible()
  await dialog.getByRole('button', { name: 'Cancel', exact: true }).last().click()
  await expect(dialog).toBeHidden()
})

test('a native window close only reaches the addressed editor', async ({ page, context }) => {
  const second = await context.newPage()
  await prepareEditor(page)
  await prepareEditor(second, 'editor-second')
  await bootEditor(page)
  await bootEditor(second)
  await openFileTab(page, '/tmp/mark-e2e/first.md', '# First editor')
  const heading = page.locator('.editor-component h1')
  await heading.click()
  await page.keyboard.press('End')
  await page.keyboard.type(' draft')
  await expect(heading).toContainText('First editor draft')

  const deliveries = await Promise.all([page, second].map(editor => editor.evaluate(() =>
    (window as any).__emitFakeEvent('mt::ask-for-close', { request: 'second-close' }, 'editor-second'))))
  expect(deliveries).toEqual([0, 1])
  await expect.poll(() => second.evaluate(() => (window as any).__invokeLog.includes('mt_close_window'))).toBe(true)
  await expect(page.getByRole('dialog', { name: 'Unsaved changes' })).toHaveCount(0)
  await expect(heading).toContainText('First editor draft')
})


interface NativeIpcParity {
  pins: Array<{
    name: string; before: string[]; claimed?: string; owner?: string; adopted?: boolean
    intent: { kind: string; path: string; pinned?: boolean; destination?: string; position?: string }
    result: boolean | string; after: string[]
  }>
  recentRestores: Array<{
    name: string; epoch: number; before: string[]; receipt: RecentRemoval; result: boolean; after: string[]
  }>
  sessions: Array<{ label: string; revision: number; path: string; legacyProjection: boolean }>
}

const parity = JSON.parse(readFileSync(new URL('./fixtures/native-ipc-parity.json', import.meta.url), 'utf8')) as NativeIpcParity

async function loadShimContract(page: Page, label = 'main') {
  await installTauriShim(page, label)
  await page.route('**/native-ipc-contract', route => route.fulfill({ contentType: 'text/html', body: '<!doctype html>' }))
  await page.goto('/native-ipc-contract')
}

test('the browser pin double matches native adopted-owner and ordering cases', async ({ page }) => {
  await loadShimContract(page)
  for (const fixture of parity.pins) {
    const result = await page.evaluate(async (fixture) => {
      const w = window as any
      const pathOf = (name: string) => `/parity/${name}`
      let stored = fixture.before.map(pathOf)
      w.__shimAdoptedPinPaths = fixture.owner === 'main' && fixture.adopted && fixture.claimed
        ? [pathOf(fixture.claimed)] : []
      w.__mockInvoke.mt_prefs_get = () => stored
      w.__mockInvoke.mt_prefs_set = ({ value }: { value: string[] }) => { stored = value }
      const intent = { ...fixture.intent, path: pathOf(fixture.intent.path) }
      if (fixture.intent.destination) intent.destination = pathOf(fixture.intent.destination)
      let outcome
      try {
        outcome = await w.__TAURI_INTERNALS__.invoke('mt_prefs_mutate_pin', { intent })
      } catch (error) {
        outcome = String((error as Error).message)
      }
      return { outcome, paths: stored.map(path => path.slice('/parity/'.length)) }
    }, fixture)
    expect(result, fixture.name).toEqual({ outcome: fixture.result, paths: fixture.after })
  }
})

test('the browser recent double matches native receipt eligibility and order', async ({ page }) => {
  await loadShimContract(page)
  for (const fixture of parity.recentRestores) {
    const result = await page.evaluate(async (fixture) => {
      const w = window as any
      w.__shimRecentHistory = { paths: [...fixture.before], epoch: fixture.epoch, promotions: {} }
      const restored = await w.__TAURI_INTERNALS__.invoke('mt_recent_restore', { receipt: fixture.receipt })
      const paths = await w.__TAURI_INTERNALS__.invoke('mt_recent_list')
      const dated = await w.__TAURI_INTERNALS__.invoke('mt_recent_list_dated')
      return { restored, paths, promotion: dated.find((row: any) => row.path === fixture.receipt.path)?.promotedAt ?? null }
    }, fixture)
    expect(result, fixture.name).toEqual({
      restored: fixture.result, paths: fixture.after,
      promotion: fixture.result ? fixture.receipt.promotedAt : null
    })
  }
})

test('the browser session double keeps secondary writes out of the native legacy projection', async ({ context }) => {
  for (const fixture of parity.sessions) {
    const editor = await context.newPage()
    await loadShimContract(editor, fixture.label)
    const result = await editor.evaluate(async (fixture) => {
      const w = window as any
      const legacy = new Map()
      w.__mockInvoke.mt_prefs_set = ({ key, value }: { key: string; value: unknown }) => legacy.set(key, value)
      const args = {
        revision: fixture.revision,
        snapshot: { tabs: [fixture.path], active: fixture.path, folders: [], formats: [] }
      }
      await w.__TAURI_INTERNALS__.invoke('mt_commit_editor_session', args)
      const own = await w.__TAURI_INTERNALS__.invoke('mt_prefs_get_many', { keys: ['lastSessionTabs'] })
      let stale = ''
      try {
        await w.__TAURI_INTERNALS__.invoke('mt_commit_editor_session', args)
      } catch (error) {
        stale = String((error as Error).message)
      }
      return { own: own.lastSessionTabs, legacy: legacy.get('lastSessionTabs') ?? null, stale }
    }, fixture)
    expect(result, fixture.label).toEqual({
      own: [fixture.path], legacy: fixture.legacyProjection ? [fixture.path] : null, stale: 'MT_EDITOR_SESSION_STALE'
    })
    await editor.close()
  }
})
