// FILE: tests/e2e/sidebar-tree-redesign.spec.ts
// VERSION: 1.3.0
// START_MODULE_CONTRACT
//   PURPOSE: C-51 T-001/T-002/T-011/T-013 e2e — the redesigned sidebar tree (Markdown-only filter with the show-all toggle and folder reveal on create, guide lines, chevrons, folder switcher, current-file pill), Recent/Pinned panes (editor-tab pin menu and drop, persistence across reload, missing-file Remove, drag reorder), stable pane geometry, and file-row typography, plus light/dark screenshots.
//   SCOPE: renderer-only e2e against vite preview + tauri-shim (no real Tauri IPC); runs in chromium and webkit (playwright project webkit-tree).
//   DEPENDS: @playwright/test, tests/e2e/fixtures/tauri-shim, tests/e2e/fixtures/helpers (bootEditor, openFileTab).
//   LINKS: .grace/changes/archive/C-51 T-001/T-002/T-011/T-013; .grace/verification/runtime.xml V-M-011.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   bootTree - install the shim with the tree/recent/prefs mocks, boot the editor with the sidebar open and inject the project root + walk events.
//   injectRoot - push the project root into the project store (pre-walk, as mt_walk_project's caller does).
//   emitAdd/emitAddDir/emitUnlink - mt::update-object-tree event helpers.
//   setTreeShowAllFiles - flip the preference through the live pinia state.
//   Change - test fixture / helper.
//   DOC - test fixture / helper.
//   ROOT - test fixture / helper.
//   TreeMocks - test fixture / helper.
//   baseState - test fixture / helper.
//   emit - test fixture / helper.
//   emitAdd - test fixture / helper.
//   emitAddDir - test fixture / helper.
//   emitUnlink - test fixture / helper.
//   injectWalk - test fixture / helper.
//   installTreeMocks - test fixture / helper.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - C-RECENT-OPEN-ANY-WINDOW: a Recent row open carries the 'recent' source and a refused open shows the file-open notice.
//   - C-SIDEBAR-FILES-RECENTS: exercise Pin File with the strict adopted-path fixture.
//   LAST_CHANGE: v1.3.0 - 2026-12-03 C-SIDEBAR-FILES-RECENTS: explicit sidebar panes, tab pin actions and exclusive editor drag.
//   v1.2.0 - 2026-10-17 C-51 T-013: the typography describe —
//   computed font-weight 600 for folder rows and the root folder switcher,
//   400 for every file row in tree/Recent/Pinned/Opened (the current file
//   included, marked by accent colour in Recent), no file-type icon before
//   any file name, the pinned mark visible with its fill-based glyph, and
//   a screenshot via test.info().outputPath.
//   v1.1.0 - 2026-10-16 C-51 T-011: the empty-sidebar case
//   (no Open Folder button, no RECENT folders list), the trailing pin
//   mark assertions (tree row + Opened-files row + Pinned section, unpin
//   clears all three) and the chevron-inset geometry check (≥ 10 px from
//   the sidebar's left edge) with a screenshot via test.info().outputPath.
//   v1.0.0 - 2026-10-16 C-51 T-001/T-002: initial spec.
// END_CHANGE_SUMMARY

import { test, expect, type Page, type Locator } from '@playwright/test'
import { installTauriShim } from './fixtures/tauri-shim'
import { bootEditor, openFileTab } from './fixtures/helpers'

const ROOT = '/tmp/mark-e2e'
const DOC = '# Notes\n\nhello tree\n'

interface TreeMocks {
  recentList: string[]
  recentPromotions?: Record<string, number>
  pinnedList: string[]
  missing: string[]
  pickFolderResult: string | null
  popupContextResult: string | null
}

// Install the page-side mocks. The tree/recent state lives page-side
// (defaults baked by the init script); the PREFS backing store lives in
// the Node test process (exposeFunction survives reloads), so pinned
// persistence across a reload is observable.
async function installTreeMocks(page: Page, state: TreeMocks) {
  await installTauriShim(page)
  const prefs: Record<string, unknown> = { pinnedFiles: [...state.pinnedList] }
  let pinWrites = 0
  await page.exposeFunction('__prefsSet', (key: string, value: unknown) => {
    prefs[key] = value
    if (key === 'pinnedFiles') pinWrites++
    return null
  })
  await page.exposeFunction('__prefsGet', (key: string) => (key in prefs ? prefs[key] : null))
  await page.exposeFunction('__prefsSnapshot', () => prefs)

  await page.addInitScript((s: TreeMocks) => {
    const w = window as any
    w.__treeState = s
    w.__invokeLog = []
    w.__mockInvoke = {
      ...w.__mockInvoke,
      mt_walk_project: () => {},
      mt_watch_subscribe: () => 'fake-sub-id',
      mt_watch_unsubscribe: () => {},
      mt_pick_folder: () => w.__treeState.pickFolderResult,
      mt_recent_list: () => [...w.__treeState.recentList],
      mt_recent_list_dated: () => w.__treeState.recentList.map((path: string) => ({
        path,
        promotedAt: w.__treeState.recentPromotions?.[path] ?? null
      })),
      mt_recent_clear: () => {
        w.__treeState.recentList = []
        w.__emitFakeEvent('mt::recent::changed', null)
      },
      mt_recent_remove: (args: any) => {
        w.__treeState.recentList = w.__treeState.recentList.filter((p: string) => p !== args.path)
        return 0
      },
      // window.electron.ipcRenderer maps 'mt::window-popup-context-menu'
      // → 'mt_window_popup_context_menu' (:: and - become _)
      mt_window_popup_context_menu: () => w.__treeState.popupContextResult,
      mt_prefs_get: (args: any) => (window as any).__prefsGet(args?.key),
      mt_prefs_set: (args: any) => (window as any).__prefsSet(args?.key, args?.value),
      mt_fs_stat: (args: any) => {
        if (w.__treeState.missing.includes(args?.path)) {
          throw new Error('MT_FS_NOT_FOUND: No such file or directory')
        }
        return { isFile: true, isDirectory: false, size: 12, mode: 0, mtimeMs: 1, isSymbolicLink: false }
      }
    }
  }, state)
  return { prefs, pinWriteCount: () => pinWrites }
}

async function injectRoot(page: Page) {
  await page.evaluate((root: string) => {
    const el = document.querySelector('#app') as any
    const pinia = el?.__vue_app__?.config?.globalProperties?.$pinia
    pinia.state.value.project.projectTrees.push({
      pathname: root,
      name: root.split('/').pop(),
      isDirectory: true,
      isFile: false,
      isMarkdown: false,
      folders: [],
      files: []
    })
  }, ROOT)
}

type Change = Record<string, unknown>
async function emit(page: Page, type: string, change: Change) {
  await page.evaluate(([t, c]) => {
    ;(window as any).__emitFakeEvent('mt::update-object-tree', { type: t, change: c })
  }, [type, change] as const)
}

const emitAdd = (page: Page, pathname: string, isMarkdown: boolean) =>
  emit(page, 'add', {
    pathname,
    name: pathname.split('/').pop(),
    isFile: true,
    isDirectory: false,
    isMarkdown,
    birthTime: 1
  })
const emitAddDir = (page: Page, pathname: string) =>
  emit(page, 'addDir', { pathname, name: pathname.split('/').pop() })
const emitUnlink = (page: Page, pathname: string) => emit(page, 'unlink', { pathname })

// The initial walk payload: notes.md (Markdown), assets/logo.png (not),
// docs/guide.md (Markdown inside a folder) and an empty folder.
async function injectWalk(page: Page) {
  await emitAddDir(page, `${ROOT}/docs`)
  await emitAdd(page, `${ROOT}/docs/guide.md`, true)
  await emitAddDir(page, `${ROOT}/empty-dir`)
  await emitAdd(page, `${ROOT}/notes.md`, true)
  await emitAdd(page, `${ROOT}/assets/logo.png`, false)
}

async function setTreeShowAllFiles(page: Page, value: boolean) {
  await page.evaluate((v) => {
    const el = document.querySelector('#app') as any
    const pinia = el?.__vue_app__?.config?.globalProperties?.$pinia
    pinia.state.value.preferences.treeShowAllFiles = v
  }, value)
}

async function bootTree(page: Page, state: TreeMocks, opts: { theme?: string } = {}) {
  await installTreeMocks(page, state)
  if (opts.theme) {
    await page.addInitScript((theme) => {
      const w = window as any
      const base = w.__mockInvoke.mt_prefs_get_all
      w.__mockInvoke.mt_prefs_get_all = () => base().then((p: any) => ({ ...p, theme, followSystemTheme: false }))
    }, opts.theme)
  }
  await bootEditor(page, { sideBarVisibility: true })
  if (opts.theme === 'ink') {
    // The prefs override above does not reach the theme on boot in the shim;
    // switch through the title-bar theme button like the other theme specs.
    // Auto → Light → Dark: click until the body carries the dark class.
    for (let i = 0; i < 3; i++) {
      if (await page.evaluate(() => document.body.classList.contains('dark'))) break
      await page.locator('.titlebar-nav-btn[title*="Theme"]').first().click()
      await page.waitForTimeout(250)
    }
    await page.waitForFunction(() => document.body.classList.contains('dark'))
  }
  await injectRoot(page)
  await injectWalk(page)
  await page.waitForTimeout(300)
}

const baseState = (): TreeMocks => ({
  recentList: [`${ROOT}/notes.md`, '/tmp/other/plan.md'],
  pinnedList: [],
  missing: [],
  pickFolderResult: null,
  popupContextResult: null
})

test.describe('sidebar tree redesign (C-51 T-001) — Markdown-only + look', () => {
  test('opened folder shows only Markdown files and no empty folders by default', async ({ page }) => {
    await bootTree(page, baseState())

    const tree = page.locator('.tree-view')
    const fileNames = tree.locator('.side-bar-file .text-overflow, .side-bar-file span')
    await expect(fileNames.filter({ hasText: 'notes.md' })).toBeVisible()
    // the png is filtered out (it never renders)
    await expect(tree.locator('.side-bar-file', { hasText: 'logo.png' })).toHaveCount(0)
    // the empty folder is hidden; the folder with a Markdown file shows
    await expect(tree.locator('.side-bar-folder .folder-name', { hasText: 'empty-dir' })).toHaveCount(0)
    await expect(tree.locator('.side-bar-folder .folder-name', { hasText: 'docs' })).toHaveCount(1)
    await expect(tree.locator('.side-bar-folder .folder-name', { hasText: 'assets' })).toHaveCount(0)
  })

  test('«Show all files» restores non-Markdown files and empty folders live, without a re-walk', async ({ page }) => {
    await bootTree(page, baseState())

    // logo.png lives in the (collapsed) assets folder: with show-all on, the
    // non-Markdown-only folders appear; off, they are gone again.
    await setTreeShowAllFiles(page, true)
    await expect(page.locator('.side-bar-folder .folder-name', { hasText: 'assets' })).toHaveCount(1)
    await expect(page.locator('.side-bar-folder .folder-name', { hasText: 'empty-dir' })).toHaveCount(1)

    // and back — the toggle is instant in both directions
    await setTreeShowAllFiles(page, false)
    await expect(page.locator('.side-bar-folder .folder-name', { hasText: 'assets' })).toHaveCount(0)
    await expect(page.locator('.side-bar-folder .folder-name', { hasText: 'empty-dir' })).toHaveCount(0)
  })

  test('creating an .md inside the empty folder reveals it; removing the file hides it again', async ({ page }) => {
    await bootTree(page, baseState())
    const folderRow = page.locator('.side-bar-folder .folder-name', { hasText: 'empty-dir' })

    await emitAdd(page, `${ROOT}/empty-dir/fresh.md`, true)
    await expect(folderRow).toHaveCount(1)

    await emitUnlink(page, `${ROOT}/empty-dir/fresh.md`)
    await expect(folderRow).toHaveCount(0)
  })

  test('folder rows render the canvas look: right chevron, guide lines, 32px rows, switcher', async ({ page }) => {
    await bootTree(page, baseState())

    // folder row: icon + name + right disclosure chevron
    const folderName = page.locator('.side-bar-folder .folder-name', { hasText: 'docs' })
    await expect(folderName.locator('svg.chevron')).toHaveCount(1)
    const rowHeight = await folderName.evaluate((el) => getComputedStyle(el).height)
    expect(rowHeight).toBe('32px')

    // expanded contents draw the 1px guide line (left border)
    await folderName.click()
    await page.waitForTimeout(200)
    const contents = page.locator('.side-bar-folder .folder-contents').first()
    await expect(contents).toBeVisible()
    const guide = await contents.evaluate((el) => {
      const cs = getComputedStyle(el)
      return { width: cs.borderLeftWidth, style: cs.borderLeftStyle }
    })
    expect(guide.width).toBe('1px')
    expect(guide.style).not.toBe('none')

    // folder-switcher row at the top: name + chevron-down opening the picker
    const switcher = page.locator('.project-tree .folder-switcher')
    await expect(switcher.locator('span', { hasText: 'mark-e2e' })).toBeVisible()
    await expect(switcher.locator('.switcher-chevron')).toHaveCount(1)
    const pickerCalls: string[] = []
    await page.exposeFunction('__pickFolderCalled', () => {
      pickerCalls.push('called')
      return null
    })
    await page.evaluate(() => {
      ;(window as any).__mockInvoke.mt_pick_folder = () => (window as any).__pickFolderCalled()
    })
    await switcher.locator('span').click()
    await expect.poll(() => pickerCalls.length).toBe(1)
  })

  test('the current file renders on a rounded accent-soft pill', async ({ page }) => {
    await bootTree(page, baseState())
    await openFileTab(page, `${ROOT}/notes.md`, DOC)

    const current = page.locator('.side-bar-file.current')
    await expect(current).toBeVisible()
    await expect(current).toContainText('notes.md')
    const pill = await current.evaluate((el) => {
      const cs = getComputedStyle(el)
      return { radius: cs.borderRadius, bg: cs.backgroundColor }
    })
    expect(pill.radius).toBe('8px')

    // the pill background resolves --chromeAccentSoft (C-38 T-006 contract)
    const softBg = await page.evaluate(() => {
      const probe = document.createElement('div')
      probe.style.position = 'absolute'
      probe.style.visibility = 'hidden'
      probe.style.background = 'var(--chromeAccentSoft)'
      document.body.appendChild(probe)
      const v = getComputedStyle(probe).backgroundColor
      probe.remove()
      return v
    })
    expect(pill.bg).toBe(softBg)
  })
})

test.describe('Recent and Pinned panes', () => {
  test('Recent lists the recent files and opens one through mt_open_file with the recent source', async ({ page }) => {
    const state = baseState()
    state.recentList = [`${ROOT}/notes.md`, '/tmp/other/plan.md', '/tmp/other/gone.md']
    state.recentPromotions = { [ROOT + '/notes.md']: Date.now() }
    state.missing = ['/tmp/other/gone.md']
    await bootTree(page, state)

    await page.locator('#sidebar-tab-recent').click()
    const recent = page.locator('[data-section="recent"]')
    await expect(recent.getByRole('heading', { name: 'Recent' })).toHaveText('Recent')
    const names = recent.locator('.section-file-name')
    await expect(names).toHaveCount(3)
    await expect(names.nth(0)).toHaveText('notes.md')

    await expect(recent.getByRole('button', { name: 'Today', exact: true })).toBeVisible()
    await expect(recent.getByRole('button', { name: 'Unknown date', exact: true })).toBeVisible()

    // A missing entry stays reachable through its Remove action.
    const missingRow = recent.locator('.section-file.missing')
    await expect(missingRow).toHaveCount(1)
    await expect(missingRow.locator('.section-remove')).toHaveAttribute('aria-label', 'Remove from history · gone.md')

    // click opens through the existing mt::open-file path
    const opened: unknown[] = []
    await page.exposeFunction('__openFile', (args: unknown) => {
      opened.push(args)
      return null
    })
    await page.evaluate(() => {
      ;(window as any).__mockInvoke.mt_open_file = (args: any) => (window as any).__openFile(args)
    })
    await names.nth(1).click()
    await expect.poll(() => opened.length).toBe(1)
    // The row names its list so the native open can verify it in any window.
    expect(opened[0]).toEqual({ args: ['/tmp/other/plan.md', { source: 'recent' }] })

    // A refused open is never silent: the file-open notice appears.
    await page.evaluate(() => {
      ;(window as any).__mockInvoke.mt_open_file = () => { throw 'MT_DOCUMENT_PATH_DENIED' }
    })
    await names.nth(1).click()
    const card = page.locator('.notification-card', { hasText: 'Could not open the file' })
    await expect(card).toBeVisible()
    await expect(card).toContainText('Mark could not get access to this file.')
  })

  test('Recent and Pinned keep inaccessible files distinct from missing files', async ({ page }) => {
    const denied = '/tmp/No such file/notes.md'
    const missing = '/tmp/other/gone.md'
    await bootTree(page, { ...baseState(), recentList: [denied, missing], pinnedList: [denied, missing] })
    await page.evaluate(({ deniedPath, missingPath }) => {
      const fixture = window as any
      const priorStat = fixture.__mockInvoke.mt_fs_stat
      fixture.__availabilityOpenPaths = []
      fixture.__mockInvoke.mt_fs_stat = (args: { path: string }) => {
        if (args.path === deniedPath) {
          throw { code: 'MT_FS_PATH_DENIED', message: `path traversal: ${deniedPath} resolves outside sandbox /workspace` }
        }
        if (args.path === missingPath) throw { code: 'MT_FS_NOT_FOUND', message: 'File was removed' }
        return priorStat(args)
      }
      fixture.__mockInvoke.mt_open_file = ({ args }: { args: [string, unknown] }) => {
        fixture.__availabilityOpenPaths.push(args[0])
      }
    }, { deniedPath: denied, missingPath: missing })

    for (const [index, section] of ['Recent', 'Pinned'].entries()) {
      await page.getByRole('tab', { name: section, exact: true }).click()
      const pane = page.getByRole('tabpanel', { name: section })
      const action = pane.getByRole('button', { name: denied, exact: true })
      await expect(action).toHaveAttribute('aria-description', /File availability/)
      await expect(action).toBeEnabled()
      await expect(pane.getByRole('button', { name: missing, exact: true })).toBeDisabled()
      await action.press('Enter')
      await expect.poll(() => page.evaluate(() => (window as any).__availabilityOpenPaths))
        .toEqual(Array(index + 1).fill(denied))
    }
  })

  test('Welcome keeps an inaccessible recent file when its path sounds like a missing file', async ({ page }) => {
    const denied = '/tmp/No such file/notes.md'
    const missing = '/tmp/other/gone.md'
    await installTreeMocks(page, { ...baseState(), recentList: [denied, missing] })
    await page.goto('/?type=editor&wid=0&udp=/tmp/mark-e2e&debug=0')
    await page.waitForFunction(() =>
      Array.from((window as any).__shimListeners?.values() ?? [])
        .some((entry: any) => entry.event === 'mt::bootstrap-editor'))
    const welcome = page.locator('.welcome-screen')

    await page.evaluate(({ deniedPath, missingPath }) => {
      const fixture = window as any
      const priorStat = fixture.__mockInvoke.mt_fs_stat
      fixture.__mockInvoke.mt_fs_stat = (args: { path: string }) => {
        if (args.path === deniedPath) {
          throw { code: 'MT_FS_PATH_DENIED', message: `path traversal: ${deniedPath} resolves outside sandbox /workspace` }
        }
        if (args.path === missingPath) throw { code: 'MT_FS_NOT_FOUND', message: 'File was removed' }
        return priorStat(args)
      }
      fixture.__emitFakeEvent('mt::bootstrap-editor', { addBlankTab: true, sideBarVisibility: false })
    }, { deniedPath: denied, missingPath: missing })

    await expect(welcome.getByRole('button', { name: /notes\.md/ })).toBeVisible()
    await expect(welcome.getByRole('button', { name: /gone\.md/ })).toHaveCount(0)
  })

  test('Welcome reconciles recent history after an acknowledged removal overlaps two reads', async ({ page }) => {
    const removed = '/tmp/recent/removed.md'
    const retained = '/tmp/recent/retained.md'
    const promoted = '/tmp/recent/promoted.md'
    await installTreeMocks(page, { ...baseState(), recentList: [removed, retained] })
    await page.goto('/?type=editor&wid=0&udp=/tmp/mark-e2e&debug=0')
    await page.waitForFunction(() =>
      Array.from((window as any).__shimListeners?.values() ?? [])
        .some((entry: any) => entry.event === 'mt::bootstrap-editor'))
    await page.evaluate(() => {
      ;(window as any).__emitFakeEvent('mt::bootstrap-editor', { addBlankTab: true, sideBarVisibility: false })
    })

    const welcome = page.locator('.welcome-screen')
    const removedRow = welcome.locator('.recent-item').filter({ hasText: 'removed.md' })
    await expect(removedRow).toBeVisible()
    await page.evaluate(({ removedPath, retainedPath, promotedPath }) => {
      const fixture = window as any
      const priorStat = fixture.__mockInvoke.mt_fs_stat
      fixture.__pendingHistoryStats = {}
      fixture.__mockInvoke.mt_fs_stat = (args: { path: string }) => {
        if ([retainedPath, promotedPath].includes(args.path) && !fixture.__pendingHistoryStats[args.path]) {
          return new Promise((resolve) => {
            fixture.__pendingHistoryStats[args.path] = () => resolve(priorStat(args))
          })
        }
        return priorStat(args)
      }
      fixture.__mockInvoke.mt_recent_remove_with_receipt = ({ path }: { path: string }) => {
        if (path !== removedPath) throw new Error('Unexpected history removal')
        fixture.__treeState.recentList = [retainedPath]
        return new Promise((resolve) => {
          fixture.__ackHistoryRemoval = () => resolve({ path, index: 0, promotedAt: null, epoch: 0 })
        })
      }
      fixture.__emitFakeEvent('mt::recent::changed', null)
    }, { removedPath: removed, retainedPath: retained, promotedPath: promoted })

    await page.waitForFunction((path) =>
      typeof (window as any).__pendingHistoryStats[path] === 'function', retained)
    await removedRow.hover()
    await removedRow.locator('.row-remove').click()
    await page.waitForFunction(() => typeof (window as any).__ackHistoryRemoval === 'function')
    await page.evaluate((path) => {
      const fixture = window as any
      fixture.__treeState.recentList.unshift(path)
      fixture.__emitFakeEvent('mt::recent::changed', null)
    }, promoted)
    await page.waitForFunction((path) =>
      typeof (window as any).__pendingHistoryStats[path] === 'function', promoted)
    await page.evaluate(() => (window as any).__ackHistoryRemoval())
    await expect(removedRow).toHaveCount(0)

    await page.evaluate(() => {
      for (const release of Object.values((window as any).__pendingHistoryStats)) {
        ;(release as () => void)()
      }
    })
    await expect(welcome.locator('.recent-item .row-name')).toHaveText(['promoted.md', 'retained.md'])
    await expect(removedRow).toHaveCount(0)
  })

  test('reopening a Recent group discards its outstanding file check', async ({ page }) => {
    const path = '/tmp/other/plan.md'
    await bootTree(page, { ...baseState(), recentList: [path] })
    await page.evaluate((target) => {
      const fixture = window as any
      const priorStat = fixture.__mockInvoke.mt_fs_stat
      fixture.__heldRecentStats = []
      fixture.__mockInvoke.mt_fs_stat = (args: { path: string }) => {
        if (args.path !== target) return priorStat(args)
        return new Promise((resolve, reject) => {
          fixture.__heldRecentStats.push({ resolve, reject })
        })
      }
    }, path)

    await page.locator('#sidebar-tab-recent').click()
    const recent = page.getByRole('tabpanel', { name: 'Recent' })
    const day = recent.getByRole('button', { name: 'Unknown date', exact: true })
    const open = recent.getByRole('button', { name: path, exact: true })
    const statCount = () => page.evaluate(() => (window as any).__heldRecentStats.length)
    await expect.poll(statCount).toBe(1)
    await day.click()
    await expect(open).toBeHidden()
    expect(await statCount()).toBe(1)
    await day.click()
    await expect(open).toBeVisible()

    await page.evaluate(async () => {
      ;(window as any).__heldRecentStats[0].reject(new Error('MT_FS_NOT_FOUND: No such file or directory'))
      await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()))
    })
    await expect(open).toBeEnabled()
    await expect.poll(statCount).toBe(2)
    await page.evaluate(() => {
      ;(window as any).__heldRecentStats[1].resolve({ isFile: true })
    })
    await expect(open).toBeEnabled()
  })

  test('pinning from the editor-tab context menu adds the file to Pinned and persists across reload; unpin removes it', async ({ page }) => {
    const state = baseState()
    state.popupContextResult = 'pinFile'
    const { prefs } = await installTreeMocks(page, state)
    await bootEditor(page, { sideBarVisibility: true })
    await injectRoot(page)
    await injectWalk(page)
    await page.waitForTimeout(300)

    // An empty Pinned panel keeps its destination.
    await expect(page.locator('[data-section="pinned"] .section-file')).toHaveCount(0)

    await page.evaluate(path => { (window as any).__shimAdoptedPinPaths = [path] }, `${ROOT}/notes.md`)
    await openFileTab(page, `${ROOT}/notes.md`, DOC)
    const source = page.locator(`.tabs-container li[title="${ROOT}/notes.md"]`)
    await source.press('Shift+F10')
    await page.locator('#sidebar-tab-pinned').click()
    const pinned = page.locator('[data-section="pinned"]')
    await expect(pinned.locator('.section-file-name')).toHaveText('notes.md')
    await expect.poll(async () => (await page.evaluate(() => (window as any).__prefsSnapshot()))['pinnedFiles']).toEqual([
      `${ROOT}/notes.md`
    ])
    expect(prefs['pinnedFiles']).toEqual([`${ROOT}/notes.md`])

    // survives a reload (mocked prefs persistence): re-boot the editor
    await page.reload()
    await page.waitForFunction(() => {
      const ls = (window as any).__shimListeners
      if (!ls) return false
      for (const m of ls.values()) if (m.event === 'mt::bootstrap-editor') return true
      return false
    }, undefined, { timeout: 15_000 })
    await page.evaluate(() => {
      ;(window as any).__emitFakeEvent('mt::bootstrap-editor', {
        addBlankTab: false,
        markdownList: [''],
        lineEnding: 'lf',
        sideBarVisibility: true,
        tabBarVisibility: true,
        sourceCodeModeEnabled: false
      })
    })
    await page.locator('.editor-with-tabs').waitFor({ state: 'visible', timeout: 15_000 })
    await page.locator('#sidebar-tab-pinned').click()
    await expect(page.locator('[data-section="pinned"] .section-file-name')).toHaveText('notes.md')

    const row = page.locator('[data-section="pinned"] .section-file').first()
    await row.locator('.section-row-actions').click()
    await page.getByRole('menuitem', { name: 'Unpin', exact: true }).click()
    await expect(page.locator('[data-section="pinned"] .section-file')).toHaveCount(0)
  })

  test('Pinned cancels a menu action when a neighbor disappears in another window', async ({ page }) => {
    const source = ROOT + '/notes.md'
    const next = ROOT + '/docs/guide.md'
    const remaining = '/tmp/other/plan.md'
    await bootTree(page, { ...baseState(), pinnedList: [source, next, remaining] })
    await page.locator('#sidebar-tab-pinned').click()
    const pinned = page.getByRole('tabpanel', { name: 'Pinned' })
    const trigger = pinned.getByRole('button', { name: 'Actions · notes.md' })
    const replacement = pinned.getByRole('button', { name: 'Actions · plan.md' })
    const menu = pinned.getByRole('menu')
    await trigger.click()
    const down = menu.getByRole('menuitem', { name: 'Move down', exact: true })
    await expect(down).toBeFocused()
    const oldButton = await down.elementHandle()

    await page.evaluate(async (paths) => {
      const fixture = window as any
      await fixture.__prefsSet('pinnedFiles', paths)
      fixture.__emitFakeEvent('mt::pins::changed', null)
    }, [source, remaining])
    await expect(pinned.locator('.section-file-name')).toHaveText(['notes.md', 'plan.md'])
    await expect(menu).toBeHidden()
    await expect(trigger).toBeFocused()

    await replacement.click()
    await oldButton!.evaluate((button) => button.dispatchEvent(new MouseEvent('click', { bubbles: true })))
    await expect(menu).toBeVisible()
    await expect(replacement).toHaveAttribute('aria-expanded', 'true')
    expect(await page.evaluate(() => (window as any).__invokeLog.filter(
      (command: string) => command === 'mt_prefs_mutate_pin'
    ))).toHaveLength(0)
  })

  test('Pinned rows drag to reorder and the order persists', async ({ page }) => {
    const state = baseState()
    state.recentList = []
    state.popupContextResult = 'pinFile'
    await bootTree(page, state)

    for (const filePath of [`${ROOT}/notes.md`, `${ROOT}/docs/guide.md`]) {
      await openFileTab(page, filePath, DOC)
      await page.locator(`.tabs-container li[title="${filePath}"]`).click({ button: 'right' })
    }
    await page.locator('#sidebar-tab-pinned').click()
    const names = page.locator('[data-section="pinned"] .section-file-name')
    await expect(names).toHaveCount(2)
    await expect(names.nth(0)).toHaveText('notes.md')

    // HTML5 drag reorder: first row dropped onto the second. Synthetic
    // DragEvents (deterministic in both engines — locator.dragTo's mouse
    // path is not reliable for HTML5 DnD in WebKit).
    await page.evaluate(() => {
      const rows = Array.from(document.querySelectorAll('[data-section="pinned"] .section-file'))
      const dt = typeof DataTransfer !== 'undefined' ? new DataTransfer() : undefined
      rows[0].dispatchEvent(new DragEvent('dragstart', { bubbles: true, dataTransfer: dt }))
      rows[1].dispatchEvent(new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer: dt }))
      const { bottom } = rows[1].getBoundingClientRect()
      rows[1].dispatchEvent(new DragEvent('drop', { bubbles: true, dataTransfer: dt, clientY: bottom - 1 }))
    })
    await expect(names.nth(0)).toHaveText('guide.md')
    await expect(names.nth(1)).toHaveText('notes.md')
    await expect.poll(async () => (await page.evaluate(() => (window as any).__prefsSnapshot()))['pinnedFiles']).toEqual([
      `${ROOT}/docs/guide.md`,
      `${ROOT}/notes.md`
    ])
  })

  test('editor tab drops pin on the header and panel without activating, reordering, or writing history', async ({ page }) => {
    const { prefs, pinWriteCount } = await installTreeMocks(page, baseState())
    await bootEditor(page, { sideBarVisibility: true })
    const firstPath = ROOT + '/notes.md'
    const secondPath = ROOT + '/docs/guide.md'
    await openFileTab(page, firstPath, DOC)
    await openFileTab(page, secondPath, DOC)

    const tabs = page.locator('.tabs-container > li:not(.gu-mirror)')
    const first = tabs.filter({ hasText: 'notes.md' })
    const second = tabs.filter({ hasText: 'guide.md' })
    const active = page.locator('.tabs-container > li.active:not(.gu-mirror)')
    const header = page.locator('[data-editor-pin-target="header"]')
    const panel = page.locator('[data-editor-pin-target="panel"]')
    const announcement = page.locator('.pin-drop-announcement')
    // Opening the fixtures can still be saving the editor session during the drag.
    const pinAndHistoryCalls = () => page.evaluate(() =>
      ((window as any).__invokeLog as string[]).filter((command) =>
        command === 'mt_prefs_mutate_pin' || /^mt_recent_(add|remove|clear|insert)/.test(command)
      )
    )
    const hoverTabOver = async (source: Locator, target: Locator) => {
      const from = await source.boundingBox()
      const to = await target.boundingBox()
      if (!from || !to) throw new Error('Drag source and target must both be visible')
      await page.mouse.move(from.x + 16, from.y + from.height / 2)
      await page.mouse.down()
      await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 8 })
    }

    const baseline = await pinAndHistoryCalls()
    await hoverTabOver(first, header)
    await expect(header).toHaveClass(/pin-drop-over/)
    await expect(page.locator('.pin-drop-cue')).toBeVisible()
    expect(await pinAndHistoryCalls()).toEqual(baseline)
    await page.mouse.up()
    await expect.poll(() => prefs.pinnedFiles).toEqual([firstPath])
    await expect(announcement).not.toBeEmpty()
    await expect(page.locator('#sidebar-tab-files')).toHaveAttribute('aria-selected', 'true')
    await expect(active).toHaveAttribute('title', secondPath)
    await expect(first).toHaveAttribute('title', firstPath)
    expect(await tabs.evaluateAll((nodes) => nodes.map((el) => el.getAttribute('title'))))
      .toEqual([firstPath, secondPath])
    await expect(page.locator('.gu-mirror, .pin-drop-cue')).toHaveCount(0)

    await header.click()
    await expect(panel.locator('.section-file-name')).toHaveText('notes.md')
    await hoverTabOver(second, panel)
    await expect(panel).toHaveClass(/pin-drop-over/)
    await page.mouse.up()
    await expect(panel.locator('.section-file-name')).toHaveText(['notes.md', 'guide.md'])

    await hoverTabOver(first, panel)
    await page.mouse.up()
    await expect(announcement).not.toBeEmpty()
    await expect(panel.locator('.section-file-name')).toHaveText(['notes.md', 'guide.md'])
    expect(pinWriteCount()).toBe(2)
    expect((await pinAndHistoryCalls()).slice(baseline.length))
      .toEqual(['mt_prefs_mutate_pin', 'mt_prefs_mutate_pin', 'mt_prefs_mutate_pin'])
    await expect(page.locator('.gu-mirror, .pin-drop-cue')).toHaveCount(0)
    await expect(header).toHaveAttribute('aria-selected', 'true')
  })

  test('Escape, a renamed source and external text cannot pin an editor file', async ({ page }) => {
    const { pinWriteCount } = await installTreeMocks(page, baseState())
    await bootEditor(page, { sideBarVisibility: true })
    const path = ROOT + '/notes.md'
    await openFileTab(page, path, DOC)
    const tab = page.locator(`.tabs-container li[title="${path}"]`)
    const target = page.locator('[data-editor-pin-target="header"]')
    const hover = async () => {
      const from = await tab.boundingBox()
      const to = await target.boundingBox()
      if (!from || !to) throw new Error('Drag source and target must both be visible')
      await page.mouse.move(from.x + 16, from.y + from.height / 2)
      await page.mouse.down()
      await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 8 })
      await expect(target).toHaveClass(/pin-drop-over/)
    }

    await hover()
    await page.keyboard.press('Escape')
    await page.mouse.up()
    await expect(page.locator('.gu-mirror, .pin-drop-cue')).toHaveCount(0)

    await hover()
    await page.evaluate((pathname) => {
      const root = document.querySelector('#app') as any
      const editor = root.__vue_app__.config.globalProperties.$pinia.state.value.editor
      editor.tabs.find((tab: { pathname: string }) => tab.pathname === pathname).pathname = pathname + '-renamed.md'
    }, path)
    await page.mouse.up()
    await expect(page.locator('.gu-mirror, .pin-drop-cue')).toHaveCount(0)

    await target.evaluate((el, pathname) => {
      const data = new DataTransfer()
      data.setData('text/plain', pathname)
      el.dispatchEvent(new DragEvent('drop', { bubbles: true, dataTransfer: data }))
    }, path)
    expect(pinWriteCount()).toBe(0)
    expect(await page.evaluate(() => (window as any).__invokeLog.includes('mt_prefs_mutate_pin'))).toBe(false)
  })

  test('Recent holds its snapshot while hovered and rejects a remotely removed path', async ({ page }) => {
    await bootTree(page, baseState())
    await page.locator('#sidebar-tab-recent').click()
    const recent = page.getByRole('tabpanel', { name: 'Recent', exact: true })
    const removed = recent.getByRole('button', { name: '/tmp/other/plan.md', exact: true })
    await expect(removed).toBeVisible()
    const point = await removed.boundingBox()
    await page.mouse.move(point!.x + 10, point!.y + 10)
    await page.mouse.down()
    await page.evaluate(() => {
      const w = window as any
      w.__openAttempts = 0
      w.__mockInvoke.mt_open_file = () => { w.__openAttempts++ }
      w.__treeState.recentList = ['/tmp/other/new.md']
      w.__emitFakeEvent('mt::recent::changed', null)
    })
    await expect(removed).toBeVisible()
    await page.mouse.up()
    await expect(removed).toBeVisible()
    expect(await page.evaluate(() => (window as any).__openAttempts)).toBe(0)
    await page.locator('#sidebar-tab-recent').focus()
    await page.locator('#sidebar-tab-recent').hover()
    await expect(removed).toHaveCount(0)
    await expect(recent.getByRole('button', { name: '/tmp/other/new.md', exact: true })).toBeVisible()
  })

  test('hiding Recent repairs selection and keeps focus outside the sidebar intact', async ({ page }) => {
    await bootTree(page, baseState())
    const files = page.locator('#sidebar-tab-files')
    const recent = page.locator('#sidebar-tab-recent')
    const pinned = page.locator('#sidebar-tab-pinned')
    const setRecentVisibility = (show: boolean) => page.evaluate((visible) => {
      const app = document.querySelector('#app') as any
      const preferences = app.__vue_app__.config.globalProperties.$pinia.state.value.preferences
      preferences.showRecentTab = visible
    }, show)

    await recent.click()
    await recent.focus()
    await setRecentVisibility(false)
    await expect(recent).toHaveCount(0)
    await expect(files).toHaveAttribute('aria-selected', 'true')
    await expect(files).toBeFocused()
    await files.press('ArrowRight')
    await expect(pinned).toBeFocused()
    await setRecentVisibility(true)
    await expect(recent).toBeVisible()
    await expect(pinned).toHaveAttribute('aria-selected', 'true')
    await setRecentVisibility(false)
    await expect(pinned).toHaveAttribute('aria-selected', 'true')

    await setRecentVisibility(true)
    await recent.click()
    await page.evaluate(() => {
      const outside = document.createElement('button')
      outside.id = 'outside-sidebar-focus'
      document.body.append(outside)
      outside.focus()
    })
    await setRecentVisibility(false)
    await expect(files).toHaveAttribute('aria-selected', 'true')
    await expect(page.locator('#outside-sidebar-focus')).toBeFocused()
  })

  test('sidebar tabs activate with the keyboard and fit a narrow window', async ({ page }) => {
    await page.setViewportSize({ width: 600, height: 400 })
    await bootTree(page, baseState())
    const files = page.getByRole('tab', { name: 'Files', exact: true })
    const recent = page.getByRole('tab', { name: 'Recent', exact: true })
    const pinned = page.getByRole('tab', { name: 'Pinned', exact: true })
    await expect(files).toHaveAttribute('aria-selected', 'true')
    await files.focus()
    await files.press('ArrowLeft')
    await expect(pinned).toBeFocused()
    const pinBody = pinned.locator('svg path[fill="currentColor"]')
    await expect(pinBody).toHaveAttribute('d', 'M5.7 1.5h4.6v1.9H9.2v3.9l1.7 1.5v1.1H5.1V8.8l1.7-1.5V3.4H5.7z')
    await expect(pinBody).toHaveAttribute('transform', 'rotate(32 8 8)')
    await expect(recent.locator('svg path')).toHaveAttribute('d', 'M2.1 7.2A5.8 5.8 0 1 1 3.3 12M2 3.9v3.5h3.4M8 4.5v3.8l2.5 1.4')
    await expect(pinned).toHaveAttribute('aria-selected', 'true')
    await expect(page.getByRole('tabpanel', { name: 'Pinned', exact: true })).toBeVisible()
    await pinned.press('Home')
    await expect(files).toBeFocused()
    await files.press('ArrowRight')
    await expect(recent).toBeFocused()
    await expect(page.getByRole('tabpanel', { name: 'Recent', exact: true })).toBeVisible()
    await recent.press('End')
    await expect(pinned).toBeFocused()
    await expect(files).toHaveAttribute('tabindex', '-1')
    const boxes = await page.locator('.side-bar-tabs button').evaluateAll((tabs) => tabs.map((tab) => {
      const { top, left, right } = tab.getBoundingClientRect()
      return { top, left, right }
    }))
    expect(boxes).toHaveLength(3)
    expect(new Set(boxes.map(({ top }) => top)).size).toBe(1)
    expect(boxes[2].right - boxes[0].left).toBeLessThan(220)
    await page.screenshot({ path: test.info().outputPath('sidebar-compact.png') })
  })
})

test.describe('sidebar polish (C-51 T-011) — chevron inset and empty state', () => {
  test('with no folder open the sidebar has no Open Folder button and no RECENT folders list', async ({ page }) => {
    const state = baseState()
    state.recentList = []
    await installTreeMocks(page, state)
    await bootEditor(page, { sideBarVisibility: true })
    await page.waitForTimeout(300)

    // The file sections column renders, but the old empty state (open
    // CTA + recent folders) is gone — both live on the welcome screen.
    const sidebar = page.locator('.side-bar')
    await expect(sidebar).toBeVisible()
    await expect(sidebar.locator('.tree-view')).toBeVisible()
    await expect(sidebar.locator('.open-project')).toHaveCount(0)
    await expect(sidebar.locator('.open-folder-btn')).toHaveCount(0)
    await expect(sidebar.locator('.recent-folders')).toHaveCount(0)
    await expect(sidebar.locator('.recent-folder-item')).toHaveCount(0)
  })

  test('pinning keeps the tree and Pinned rows free of inline pin toggles', async ({ page }) => {
    const state = baseState()
    state.popupContextResult = 'pinFile'
    await bootTree(page, state)
    await openFileTab(page, `${ROOT}/notes.md`, DOC)
    await page.locator(`.tabs-container li[title="${ROOT}/notes.md"]`).click({ button: 'right' })

    const treeRow = page.locator('.tree-view .side-bar-file', { hasText: 'notes.md' })
    await treeRow.hover()
    await expect(treeRow.locator('svg, .pin-mark')).toHaveCount(0)

    await page.locator('#sidebar-tab-pinned').click()
    const pinnedRow = page.locator('[data-section="pinned"] .section-file')
    await expect(pinnedRow).toContainText('notes.md')
    await pinnedRow.locator('.section-open').focus()
    await expect(pinnedRow.locator('.pin-mark')).toHaveCount(0)
    await expect(pinnedRow.locator('.section-row-actions')).toBeVisible()
  })

  test('the root chevron starts ≥ 10px from the sidebar left edge', async ({ page }) => {
    const state = baseState()
    state.popupContextResult = 'pinFile'
    await page.setViewportSize({ width: 1280, height: 800 })
    await bootTree(page, state)
    await openFileTab(page, `${ROOT}/notes.md`, DOC)

    const sidebarBox = await page.locator('.side-bar').boundingBox()
    expect(sidebarBox).toBeTruthy()

    const chevrons: Array<[string, Locator]> = [
      ['root folder switcher', page.locator('.project-tree > .title.folder-switcher .icon-arrow')]
    ]
    for (const [label, locator] of chevrons) {
      const box = await locator.boundingBox()
      expect(box, `${label} chevron must render`).toBeTruthy()
      expect(box.x - sidebarBox.x, `${label} chevron left inset`).toBeGreaterThanOrEqual(10)
    }

    // Evidence goes to the Playwright output dir — never into the repo.
    await page.screenshot({
      path: test.info().outputPath('sidebar-t011-chevron-inset.png'),
      type: 'png',
      clip: { x: 0, y: 0, width: 420, height: 800 }
    })
  })
})

test.describe('sidebar typography (C-51 T-013) — no file icons and one row weight', () => {
  test('file rows carry no leading icon, folders are semibold, every file row is regular — the current file included', async ({ page }) => {
    const state = baseState()
    state.popupContextResult = 'pinFile'
    await page.setViewportSize({ width: 1280, height: 800 })
    await bootTree(page, state)

    await openFileTab(page, `${ROOT}/notes.md`, DOC)
    await page.locator(`.tabs-container li[title="${ROOT}/notes.md"]`).click({ button: 'right' })
    await page.locator('#sidebar-tab-pinned').click()
    await expect(page.locator('[data-section="pinned"] .section-file-name')).toHaveText('notes.md')

    await page.locator('#sidebar-tab-recent').click()
    await expect(page.locator('[data-section="recent"] .section-file-name').first()).toBeVisible()
    await page.locator('#sidebar-tab-files').click()

    await expect(page.locator('.side-bar-file .file-icon')).toHaveCount(0)
    await expect(page.locator('.section-file .file-icon')).toHaveCount(0)
    await expect(page.locator('.side-bar-file img, .section-file img')).toHaveCount(0)
    await expect(page.locator('.tree-view .side-bar-file svg')).toHaveCount(0)
    for (const rowLocator of [
      page.locator('.side-bar-file', { hasText: 'notes.md' }).first(),
      page.locator('[data-section="recent"] .section-file-detail').first(),
      page.locator('[data-section="pinned"] .section-file-detail').first()
    ]) {
      expect(await rowLocator.evaluate((el) => el.firstElementChild?.tagName)).toBe('SPAN')
    }
    // 2) weights: folder rows and the root folder switcher semibold…
    const folderRow = page.locator('.side-bar-folder .folder-name', { hasText: 'docs' })
    await expect(folderRow).toBeVisible()
    expect(await folderRow.evaluate((el) => getComputedStyle(el).fontWeight)).toBe('600')
    expect(await folderRow.locator('span').evaluate((el) => getComputedStyle(el).fontWeight)).toBe('600')
    const switcherSpan = page.locator('.project-tree > .title.folder-switcher > span')
    expect(await switcherSpan.evaluate((el) => getComputedStyle(el).fontWeight)).toBe('600')

    // …and every file row regular in every section — the current file is
    // marked only by the pill/accent, never by bold.
    const treeCurrentName = page.locator('.side-bar-file.current > span')
    await expect(treeCurrentName).toBeVisible()
    expect(await treeCurrentName.evaluate((el) => getComputedStyle(el).fontWeight)).toBe('400')
    for (const sel of [
      '[data-section="recent"] .section-file-name',
      '[data-section="pinned"] .section-file-name'
    ]) {
      const rows = page.locator(sel)
      expect(await rows.count(), `${sel} renders rows`).toBeGreaterThan(0)
      const weights = await rows.evaluateAll((els) => els.map((el) => getComputedStyle(el).fontWeight))
      expect(weights.every((w) => w === '400'), `${sel}: every row regular, got ${weights.join(',')}`).toBe(true)
    }

    // The current row uses an accent inset and an accessible state.
    const recentCurrent = page.locator('[data-section="recent"] .section-file.current')
    await expect(recentCurrent).toHaveCount(1)
    await expect(recentCurrent.locator('.section-open')).toHaveAttribute('aria-current', 'true')
    const accent = await page.evaluate(() => {
      const probe = document.createElement('div')
      probe.style.cssText = 'position:absolute;visibility:hidden;color:var(--chromeAccent)'
      document.body.appendChild(probe)
      const v = getComputedStyle(probe).color
      probe.remove()
      return v
    })
    expect(await recentCurrent.evaluate((el) => getComputedStyle(el).boxShadow)).toContain(accent)

    // Evidence goes to the Playwright output dir — never into the repo.
    await page.screenshot({
      path: test.info().outputPath('sidebar-t013-typography.png'),
      type: 'png',
      clip: { x: 0, y: 0, width: 420, height: 800 }
    })
  })
})

test.describe('sidebar tree screenshots (C-51)', () => {
  for (const theme of ['paper', 'ink']) {
    test(`tree + sections in ${theme}`, async ({ page }) => {
      const state = baseState()
      state.popupContextResult = 'pinFile'
      await page.setViewportSize({ width: 1440, height: 900 })
      await bootTree(page, state, { theme })

      // expand docs so the guide lines + nested file show
      await page.locator('.side-bar-folder .folder-name', { hasText: 'docs' }).click()
      await openFileTab(page, `${ROOT}/notes.md`, DOC)
      await page.waitForTimeout(600)

      // Evidence goes to the Playwright output dir — never into the repo.
      await page.screenshot({
        path: test.info().outputPath(`sidebar-tree-${theme}.png`),
        type: 'png',
        clip: { x: 0, y: 0, width: 1440, height: 900 }
      })
    })
  }
})

test('resizes Files across multiple pointer moves without starting a file drag', async ({ page }) => {
  await page.setViewportSize({ width: 1050, height: 620 })
  await bootTree(page, baseState())
  for (let i = 0; i < 30; i++) {
    await emitAdd(page, ROOT + '/resize-file-' + i + '.md', true)
  }
  const sidebar = page.locator('.side-bar')
  await expect(sidebar.locator('.side-bar-file', { hasText: 'resize-file-29.md' })).toBeVisible()
  const divider = sidebar.locator('.drag-bar')
  const box = await divider.boundingBox()
  if (!box) throw new Error('The sidebar resize divider is unavailable')
  const initialWidth = await sidebar.evaluate(panel => panel.getBoundingClientRect().width)
  const dragStarts = await page.evaluateHandle(() => {
    const targets: string[] = []
    document.addEventListener('dragstart', event => {
      targets.push((event.target as HTMLElement).className)
    }, { capture: true })
    return targets
  })

  const x = box.x + box.width / 2
  const y = box.y + box.height / 2
  await page.mouse.move(x, y)
  await page.mouse.down()
  try {
    for (let offset = 8; offset <= 64; offset += 8) {
      await page.mouse.move(x + offset, y)
      await page.evaluate(() => new Promise<void>(resolve => requestAnimationFrame(() => resolve())))
    }
  } finally {
    await page.mouse.up()
  }
  expect(await dragStarts.jsonValue()).toEqual([])
  await expect.poll(() => sidebar.evaluate(panel => panel.getBoundingClientRect().width))
    .toBe(initialWidth + 64)
})

test('Files restores the same expanded tree after pane and sidebar visibility changes', async ({ page }) => {
  await page.setViewportSize({ width: 600, height: 400 })
  await bootTree(page, baseState())
  for (let i = 0; i < 16; i++) await emitAdd(page, ROOT + '/file-' + i + '.md', true)
  await expect(page.locator('.tree-view .side-bar-file')).toHaveCount(17)
  const folder = page.locator('.side-bar-folder .folder-name', { hasText: 'docs' })
  await folder.click()
  const nested = page.locator('.side-bar-file', { hasText: 'guide.md' })
  await expect(nested).toBeVisible()
  await nested.evaluate((element) => element.setAttribute('data-pane-test-sentinel', 'same-node'))
  const scrollport = page.locator('.project-tree > .tree-wrapper')
  await scrollport.evaluate((element) => { element.scrollTop = 96 })
  const offset = await scrollport.evaluate((element) => element.scrollTop)
  expect(offset).toBe(96)

  const pinned = page.getByRole('tab', { name: 'Pinned', exact: true })
  await pinned.click()
  const toggle = page.locator('.titlebar-nav-btn[title="Toggle Sidebar"]')
  await toggle.click()
  await expect(page.locator('.side-bar')).toBeHidden()
  await toggle.click()
  await expect(pinned).toHaveAttribute('aria-selected', 'true')
  await page.getByRole('tab', { name: 'Files', exact: true }).click()
  await expect(nested).toBeVisible()
  await expect(nested).toHaveAttribute('data-pane-test-sentinel', 'same-node')
  expect(await scrollport.evaluate((element) => element.scrollTop)).toBe(offset)
})

test('Files keeps the same tree row under the pointer when an editor tab opens', async ({ page }) => {
  const state = baseState()
  state.recentList = []
  await bootTree(page, state)
  const sentinel = page.locator('.project-tree .side-bar-file', { hasText: 'notes.md' })
  await expect(sentinel).toBeVisible()
  const before = await sentinel.boundingBox()
  if (!before) throw new Error('The baseline sentinel row is missing')
  await page.mouse.move(before.x + before.width / 2, before.y + before.height / 2)
  await sentinel.evaluate((row) => {
    const sidebar = row.closest('.side-bar')!
    const baseline = row.getBoundingClientRect()
    const x = baseline.left + baseline.width / 2
    const y = baseline.top + baseline.height / 2
    const samples: Array<{ top: number; hit: string | null }> = []
    const state = { sampling: true, samples }
    ;(window as any).__legacyProbe = state
    const tick = () => {
      if (!state.sampling) return
      samples.push({
        top: row.getBoundingClientRect().top - sidebar.getBoundingClientRect().top,
        hit: document.elementFromPoint(x, y)?.closest('.side-bar-file')?.textContent?.trim() ?? null
      })
      requestAnimationFrame(tick)
    }
    tick()
  })
  await openFileTab(page, '/tmp/sidebar-probe.md', DOC)
  await expect(page.locator('.tabs-container li[title="/tmp/sidebar-probe.md"]')).toBeVisible()
  const metrics = await page.evaluate(async () => {
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))
    const probe = (window as any).__legacyProbe
    probe.sampling = false
    const samples = probe.samples as Array<{ top: number; hit: string | null }>
    return {
      frames: samples.length,
      initialTop: samples[0].top,
      finalTop: samples.at(-1)?.top,
      maxExcursion: Math.max(...samples.map(({ top }) => Math.abs(top - samples[0].top))),
      hitBefore: samples[0].hit,
      hitAfter: samples.at(-1)?.hit,
      distinctHits: [...new Set(samples.map(({ hit }) => hit))]
    }
  })
  console.log('files-geometry', JSON.stringify(metrics))
  expect(metrics.hitBefore).toContain('notes.md')
  expect(metrics.maxExcursion).toBeLessThanOrEqual(1)
  expect(metrics.distinctHits).toEqual([metrics.hitBefore])
})
