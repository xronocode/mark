// FILE: tests/renderer/i18n/locale-keys.test.js
// VERSION: 1.6.0
// START_MODULE_CONTRACT
//   PURPOSE: C-TITLEBAR-MODE-CHIPS T-003 pin — the titleBar.modeChips
//            namespace carries exactly fifteen families in all ten
//            locales, each value is non-empty native copy; and the
//            C-LOCALE-MIN-TWIN-REMOVAL guard — static/locales ships
//            exactly the ten full locale tables and no .min.json twin
//            (the retired byte-parity law's inverted successor); and
//            the C-RENDER-REVIEW-FIXES rollback-feedback pin — the
//            seven rollback/notification feedback keys present and
//            non-empty in all ten locales.
//   SCOPE: Locale tables/inventory and a gallery failure fixture with mocked IPC.
//   DEPENDS: vitest, node:fs, Vue Test Utils, ExtensionGallery.
//   LINKS: .grace/changes/archive/C-TITLEBAR-MODE-CHIPS/spec.xml R-4;
//          .grace/changes/archive/C-RENDER-REVIEW-FIXES plan T-002.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   ROOT - repository root resolved from process.cwd().
//   LOCALES - the ten shipped locale codes.
//   FAMILIES - the fifteen modeChips keys R-4 inventories.
//   FEEDBACK_KEYS - rollback and extension-disable feedback dotted key paths.
//   UPDATER_KEYS - updater failure/in-progress dotted key paths.
//   SAVE_FAILURE_REASONS - classified save failure notice keys.
//   readTable - parse one locale file.
//   readKey - resolve one dotted key path inside a locale table.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - C-LINK-REFUSAL-NOTICE: linkRefusal notice keys nonempty in all ten locales.
//   - C-FS-SAVE-DURABILITY-NOTICE: distinguish uncertain durability from generic save failure in every shipped locale.
//   - 2026-11-23 v1.6.0 C-PREFS-WRITE-TRUTH: the write-failure notice
//     pin — preferences.writeFailure.title and
//     preferences.writeFailure.body present and non-empty in all ten
//     locale tables (the SET_SINGLE_PREFERENCE write-truth rollback
//     voice: the notice never claims a save and carries no raw error
//     text).
//   - 2026-11-23 v1.5.0 C-SESSION-DURABILITY: the recently-closed
//     transient-notice pin — recent.recentlyClosed.unverifiedNotice and
//     recent.recentlyClosed.someUnverifiedNotice present and non-empty
//     in all ten locale tables, each distinct from its confirmed-missing
//     twin (the cannot-tell state never borrows the confirmed-missing
//     voice).
//   - 2026-11-23 v1.4.0 C-UPDATER-NET-BOUNDS T-003: the updater
//     install-feedback pin — updater.failureTitle/Body and
//     updater.inProgressTitle/Body present and non-empty in all ten
//     locale tables (the shared install flow's localized failure and
//     in-progress-refusal voice).
//   - 2026-11-09 v1.3.0 C-SEC-AUDIT-FIXES T-004: require localized extension-disable failure feedback.
//   LAST_CHANGE: v1.2.0 - 2026-11-03 C-RENDER-REVIEW-FIXES: the
//   rollback-feedback pin — rollback.restoreFailedTitle/Body,
//   rollback.prefsSkippedTitle/Body, notifications.actionFailedTitle/
//   Body and notifications.source.rollback present and non-empty in
//   all ten locale tables.
//   v1.1.0 - 2026-10-28 C-LOCALE-MIN-TWIN-REMOVAL: the
//   min-twin byte-parity law retired with the twins themselves; the
//   directory guard (ten full tables, no .min.json) takes its place;
//   the stale seventeen-family header count corrected to fifteen.
//   v1.0.0 - 2026-10-27 C-TITLEBAR-MODE-CHIPS: presence and parity of
//   the modeChips families.
// END_CHANGE_SUMMARY

import { readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it, vi } from 'vitest'

const ROOT = process.cwd()
const LOCALES = ['de', 'en', 'es', 'fr', 'ja', 'ko', 'pt', 'ru', 'zh-CN', 'zh-TW']
const FAMILIES = [
  'split', 'source', 'changes', 'typewriter', 'focus',
  'standard',
  'hintStandard', 'hintSplit', 'hintSource', 'hintChanges',
  'hintTypewriter', 'hintFocus',
  'viewGroup', 'writingGroup', 'narrowNote'
]
const FEEDBACK_KEYS = [
  'rollback.restoreFailedTitle', 'rollback.restoreFailedBody',
  'rollback.prefsSkippedTitle', 'rollback.prefsSkippedBody',
  'notifications.actionFailedTitle', 'notifications.actionFailedBody',
  'notifications.source.rollback',
  'extensions.disableFailed',
  'extensions.revokePending',
  'workspace.fileOwnedByAnotherEditor'
]
const UPDATER_KEYS = [
  'updater.failureTitle', 'updater.failureBody',
  'updater.inProgressTitle', 'updater.inProgressBody'
]

const readTable = (locale) =>
  JSON.parse(readFileSync(join(ROOT, 'static/locales', `${locale}.json`), 'utf8'))

const readKey = (table, dotted) =>
  dotted.split('.').reduce((node, segment) => (node == null ? node : node[segment]), table)

describe('titleBar.modeChips locale families (C-TITLEBAR-MODE-CHIPS T-003)', () => {
  it('ships exactly the fifteen families in every locale', () => {
    for (const locale of LOCALES) {
      const chips = readTable(locale).titleBar?.modeChips
      expect(chips, locale).toBeTypeOf('object')
      expect(Object.keys(chips).sort(), locale).toEqual([...FAMILIES].sort())
    }
  })

  it('writes non-empty native copy everywhere', () => {
    for (const locale of LOCALES) {
      const chips = readTable(locale).titleBar.modeChips
      for (const family of FAMILIES) {
        expect(typeof chips[family], `${locale}.${family}`).toBe('string')
        expect(chips[family].trim().length, `${locale}.${family}`).toBeGreaterThan(0)
      }
    }
  })

  it('keeps the short chip labels within the truncation range', () => {
    for (const locale of LOCALES) {
      const chips = readTable(locale).titleBar.modeChips
      for (const family of ['split', 'source', 'changes', 'typewriter', 'focus']) {
        expect(chips[family].length, `${locale}.${family}`).toBeLessThanOrEqual(20)
      }
    }
  })

  it('ships exactly the ten full locale tables and no min twin (C-LOCALE-MIN-TWIN-REMOVAL)', () => {
    const files = readdirSync(join(ROOT, 'static/locales')).sort()
    expect(files, 'static/locales inventory').toEqual([...LOCALES].map((locale) => `${locale}.json`).sort())
    const twins = files.filter((file) => file.endsWith('.min.json'))
    expect(twins, 'min twins were removed by C-LOCALE-MIN-TWIN-REMOVAL; regenerate nothing, edit the full table').toEqual([])
  })
})

describe('rollback and extension feedback locale keys', () => {
  it('carries the required feedback keys in every locale', () => {
    for (const locale of LOCALES) {
      const table = readTable(locale)
      for (const key of FEEDBACK_KEYS) {
        expect(readKey(table, key), `${locale}.${key}`).toBeTypeOf('string')
      }
    }
  })

  it('writes non-empty native copy everywhere', () => {
    for (const locale of LOCALES) {
      const table = readTable(locale)
      for (const key of FEEDBACK_KEYS) {
        expect(readKey(table, key).trim().length, `${locale}.${key}`).toBeGreaterThan(0)
      }
    }
  })

  it('keeps revocation failure visible after refreshing the disabled extension', async () => {
    const fixture = {
      id: 'dummy.gallery-extension', name: 'Dummy extension', version: '1.0.0',
      enabled: true, healthy: true, capabilities: ['text.insert']
    }
    const invoke = vi.fn(async (command) => {
      if (command === 'mt_ext_list') return [{ ...fixture }]
      if (command === 'mt_ext_disable') {
        fixture.enabled = false
        throw 'ext_disable_revoke_failed'
      }
      throw new Error(`Unexpected fixture command: ${command}`)
    })
    vi.doMock('@tauri-apps/api/core', () => ({ invoke }))
    vi.doMock('vue-i18n', () => ({
      useI18n: () => ({ t: (key, fallback) => key === 'extensions.disableFailed' ? 'Localized revocation failure' : fallback })
    }))
    const { mount, flushPromises } = await import('@vue/test-utils')
    const { default: Gallery } = await import('../../../src/renderer/src/components/extensionGallery/index.vue')
    const wrapper = mount(Gallery)
    try {
      await flushPromises()
      await wrapper.get('input[type="checkbox"]').setValue(false)
      await flushPromises()
      expect(wrapper.get('.gallery-error').text()).toBe('Localized revocation failure')
      expect(wrapper.get('input[type="checkbox"]').element.checked).toBe(false)
    } finally {
      wrapper.unmount()
      vi.doUnmock('@tauri-apps/api/core')
      vi.doUnmock('vue-i18n')
    }
  })
})

describe('updater install-feedback locale keys (C-UPDATER-NET-BOUNDS T-003)', () => {
  it('carries the updater feedback keys in every locale', () => {
    for (const locale of LOCALES) {
      const table = readTable(locale)
      for (const key of UPDATER_KEYS) {
        expect(readKey(table, key), `${locale}.${key}`).toBeTypeOf('string')
      }
    }
  })

  it('writes non-empty native copy everywhere', () => {
    for (const locale of LOCALES) {
      const table = readTable(locale)
      for (const key of UPDATER_KEYS) {
        expect(readKey(table, key).trim().length, `${locale}.${key}`).toBeGreaterThan(0)
      }
    }
  })
})

describe('recent.recentlyClosed transient notices (C-SESSION-DURABILITY)', () => {
  // The cannot-tell (unverified) transient state must NOT borrow the
  // confirmed-missing copy — the transient notice is its own localized
  // voice in all ten locales.
  const UNVERIFIED_KEYS = [
    'recent.recentlyClosed.unverifiedNotice',
    'recent.recentlyClosed.someUnverifiedNotice'
  ]

  it('carries the unverified-transient keys in every locale', () => {
    for (const locale of LOCALES) {
      const table = readTable(locale)
      for (const key of UNVERIFIED_KEYS) {
        expect(readKey(table, key), `${locale}.${key}`).toBeTypeOf('string')
      }
    }
  })

  it('writes non-empty native copy everywhere, distinct from the confirmed-missing copy', () => {
    for (const locale of LOCALES) {
      const table = readTable(locale)
      for (const key of UNVERIFIED_KEYS) {
        expect(readKey(table, key).trim().length, `${locale}.${key}`).toBeGreaterThan(0)
      }
      expect(readKey(table, 'recent.recentlyClosed.unverifiedNotice'), `${locale}.unverifiedNotice`)
        .not.toBe(readKey(table, 'recent.recentlyClosed.missingNotice'))
      expect(readKey(table, 'recent.recentlyClosed.someUnverifiedNotice'), `${locale}.someUnverifiedNotice`)
        .not.toBe(readKey(table, 'recent.recentlyClosed.someMissingNotice'))
    }
  })
})

describe('preferences.writeFailure notice keys (C-PREFS-WRITE-TRUTH)', () => {
  // The SET_SINGLE_PREFERENCE write-truth rollback voice: exactly one
  // localized error notice per rejected write, never claiming a save and
  // never carrying raw error text (console-only).
  const WRITE_FAILURE_KEYS = [
    'preferences.writeFailure.title',
    'preferences.writeFailure.body'
  ]

  it('carries the write-failure keys in every locale', () => {
    for (const locale of LOCALES) {
      const table = readTable(locale)
      for (const key of WRITE_FAILURE_KEYS) {
        expect(readKey(table, key), `${locale}.${key}`).toBeTypeOf('string')
      }
    }
  })

  it('writes non-empty native copy everywhere, distinct from any other failure family', () => {
    for (const locale of LOCALES) {
      const table = readTable(locale)
      for (const key of WRITE_FAILURE_KEYS) {
        expect(readKey(table, key).trim().length, `${locale}.${key}`).toBeGreaterThan(0)
      }
      expect(readKey(table, 'preferences.writeFailure.body'), `${locale}.writeFailure.body`)
        .not.toBe(readKey(table, 'rollback.prefsSkippedBody'))
    }
  })
})

it.each(LOCALES)('explains uncertain save durability separately from generic failure in %s', (locale) => {
  const table = readTable(locale)
  const notice = readKey(table, 'documentOperations.durability-uncertain')
  expect(notice).toBeTypeOf('string')
  expect(notice.trim()).not.toBe('')
  expect(notice).toContain('{names}')
  expect(notice).not.toBe(readKey(table, 'documentOperations.failed'))
})

it.each(LOCALES)('explains an incompatible save destination separately from generic failure in %s', (locale) => {
  const table = readTable(locale)
  const notice = readKey(table, 'documentOperations.incompatible')
  expect(notice).toBeTypeOf('string')
  expect(notice.trim()).not.toBe('')
  expect(notice).toContain('{names}')
  expect(notice).not.toBe(readKey(table, 'documentOperations.failed'))
})

const SAVE_FAILURE_REASONS = ['permission-denied', 'read-only', 'disk-full', 'is-folder', 'locked', 'sandbox-denied', 'hard-linked']

it.each(LOCALES)('explains each classified save failure with its own message in %s', (locale) => {
  const table = readTable(locale)
  const generic = readKey(table, 'documentOperations.failed')
  const seen = new Set([generic, readKey(table, 'documentOperations.incompatible'), readKey(table, 'documentOperations.durability-uncertain')])
  for (const reason of SAVE_FAILURE_REASONS) {
    const notice = readKey(table, `documentOperations.${reason}`)
    expect(notice, `${locale}.${reason}`).toBeTypeOf('string')
    expect(notice.trim(), `${locale}.${reason}`).not.toBe('')
    expect(notice, `${locale}.${reason}`).toContain('{names}')
    expect(seen.has(notice), `${locale}.${reason} repeats another notice`).toBe(false)
    seen.add(notice)
  }
})

it.each(LOCALES)('names the same Pin action when the tab Pin item is unavailable in %s', (locale) => {
  const table = readTable(locale)
  const action = readKey(table, 'contextMenu.tabs.pin')
  for (const reason of ['pinUnavailableUntitled', 'pinUnavailableFormat', 'pinUnavailableMissing']) {
    const label = readKey(table, `contextMenu.tabs.${reason}`)
    expect(label.startsWith(action), `${reason}: ${label}`).toBe(true)
    expect(label.length).toBeGreaterThan(action.length)
  }
})

it.each(LOCALES)('carries the link refusal notice strings in %s', (locale) => {
  const table = readTable(locale)
  for (const key of ['refusedTitle', 'refusedBody', 'missingTitle', 'missingBody']) {
    const value = readKey(table, 'linkRefusal.' + key)
    expect(typeof value === 'string' && value.length > 0, key).toBe(true)
  }
  expect(readKey(table, 'linkRefusal.refusedBody')).toContain('{name}')
  expect(readKey(table, 'linkRefusal.missingBody')).toContain('{name}')
})

describe('locale key parity with en.json (B13)', () => {
  // CLDR plural categories are language-specific: ru carries few/many forms
  // that en does not, and en carries one/other forms. Parity compares the
  // base key paths, with a trailing plural category collapsed onto its base.
  const PLURAL_CATEGORIES = new Set(['zero', 'one', 'two', 'few', 'many', 'other'])
  const flattenKeys = (node, prefix = '', out = new Set()) => {
    for (const [key, value] of Object.entries(node)) {
      const path = prefix ? `${prefix}.${key}` : key
      if (value !== null && typeof value === 'object' && !Array.isArray(value)) {
        flattenKeys(value, path, out)
      } else {
        const parts = path.split('.')
        if (parts.length > 1 && PLURAL_CATEGORIES.has(parts[parts.length - 1])) parts.pop()
        out.add(parts.join('.'))
      }
    }
    return out
  }
  const keySet = (locale) => flattenKeys(readTable(locale))
  const PARITY_LOCALES = ['de', 'ru']

  it.each(PARITY_LOCALES)('%s has exactly the key set of en.json', (locale) => {
    const expected = [...keySet('en')].sort()
    const actual = [...keySet(locale)].sort()
    const missing = expected.filter((key) => !actual.includes(key))
    const extra = actual.filter((key) => !expected.includes(key))
    expect({ missing, extra }, locale).toEqual({ missing: [], extra: [] })
  })
})
