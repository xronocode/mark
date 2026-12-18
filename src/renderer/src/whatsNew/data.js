// FILE: src/renderer/src/whatsNew/data.js
// VERSION: 1.8.0
// START_MODULE_CONTRACT
//   PURPOSE: C-48/C-53 What's New sheet content — per-release entries
//            (max 4 items, icon + i18n title/text keys) keyed by the
//            normalized version string, plus the release-wide «Also»
//            line and «See everything new» external-link keys and the
//            GitHub release URL each entry links to.
//   SCOPE: static content tables + lookups; no logic beyond the lookups,
//          the max-4 clamp and the latest-with-content fallback.
//   DEPENDS: util/version.js (normalizeVersion, compareVersions).
//   LINKS: .grace/changes/archive/C-56, C-61 and archive/C-62 (2.5.0
//          sheet — diagram pictures, per-diagram look, direct print/PDF,
//          image copy); .grace/changes/archive/C-55 (2.4.0 sheet);
//          .grace/changes/archive/C-53 (2.3.1 sheet); components/
//          whatsNew renders the items, the also line and the release link;
//          locales whatsNew.v2_6_0.* carry the current text.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   WHATS_NEW_MAX_ITEMS - 4 — per-release item cap (board 3 layout).
//   WHATS_NEW_CONTENT - version → items table (icon + titleKey + textKey).
//   WHATS_NEW_ALSO_KEY - locale key of the one-line «Also» summary under the items.
//   WHATS_NEW_SEE_EVERYTHING_KEY - locale key of the «See everything new» footer link.
//   WHATS_NEW_CHANGELOG_URL - the changelog page on the Mark website.
//   WHATS_NEW_RELEASE_DATES - version → release date, the date of its CHANGELOG heading.
//   changelogAnchor - the site's anchor for the heading «## [version] - date».
//   getWhatsNewItems - normalized-version lookup, sliced to the 4-item cap.
//   getWhatsNewReleaseUrl - the changelog section URL for a version ('' → hide the link).
//   resolveWhatsNewVersion - the version itself when it has content, else the newest version that does (Help › What's New fallback).
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   LAST_CHANGE: 2026-12-18 release 2.9.3 preparation: explained save errors, stable macOS window closing, mark cli and no network listener.
//   PREV: 2026-12-14 release 2.9.2 preparation: two windows, atomic saves, the three-view sidebar and macOS restart with drafts.
//   PREV: 2026-12-03 release 2.9.1 preparation: four verified fixes.
//   LAST_CHANGE: v1.8.0 - 2026-11-22 release 2.9.0 draft: the sheet shows
//   the four 2.9.0 items (Word export, the titlebar page-width button and
//   honest table modes, titlebar mode chips, one-step rollback) and the
//   «Also» line names autosave, themes/notices, reading positions and the
//   Windows repairs.
//   PREV: v1.7.0 - 2026-10-25 «See everything new» opens the
//   release's section of the website changelog (version → release date →
//   heading anchor) instead of a GitHub release page.
//   PREV: v1.6.0 - 2026-10-20 release 2.6.0 draft: the sheet shows
//   tables as pictures, wide-table controls, comparison with the opened
//   version and restored editing shortcuts, and points at the future
//   v2.6.0 release URL. Publication remains separately authorized.
//   v1.5.0 - 2026-10-19 release 2.5.3: the sheet shows the
//   four 2.5.3 items (session restore C-69, wide tables at full width
//   C-65, remembered column widths C-65, daily update check C-66) and
//   points at the v2.5.3 release; the also line names the Clear Recent
//   broom (C-67) and ⌘W closing Settings.
//   v1.4.0 - 2026-10-18 release 2.5.0: the sheet shows
//   the four 2.5.0 items (diagrams as pictures, a look per diagram,
//   direct print and PDF, copy images back out) and points at the v2.5.0
//   release; the also line names instant footnotes and the site gallery.
//   v1.3.1 - 2026-10-18 C-55: the release URL retargets to
//   the stable v2.4.0 tag — the beta suffix was dropped before launch.
//   PREV: v1.3.0 - 2026-10-18 C-55: the 2.4.0 sheet — the pele
//   engine swap (engine/theme/types/lighter), the release URL pointed at
//   v2.4.0-beta, and the also line moved to the 2.4.0 locales.
//   PREV: v1.2.0 - 2026-10-17 C-53 T-001/R-1: replaced the
//   2026-10-15 board-3 items (diagram zoom, agent diff, Paper/Ink,
//   fitting tables) with the four D-1 items the user approved for the
//   2.3.1 release (native look + themes, home screen, themed diagrams,
//   Markdown-only folders), and added the release-wide «Also» line key,
//   the «See everything new» link key and WHATS_NEW_RELEASE_URLS with
//   getWhatsNewReleaseUrl (opened through window.electron.shell by the
//   sheet component).
//   PREV: v1.1.0 - 2026-10-15 C-48 review fix: resolveWhatsNewVersion
//   so Help › What's New on a version without its own entry (patch with
//   no notes, dev build) shows the newest release notes instead of
//   nothing; MODULE_MAP lists WHATS_NEW_MAX_ITEMS.
//   PREV: v1.0.0 - 2026-10-15 C-48 T-001: 2.3.1 items (diagram zoom,
//   agent diff, Paper/Ink themes, fitting tables) per the approved board 3.
// END_CHANGE_SUMMARY

import { normalizeVersion, compareVersions } from '../util/version'

export const WHATS_NEW_MAX_ITEMS = 4

// START_BLOCK_WHATS_NEW_CONTENT
// 2.4.0 (C-55): the pele engine swap — honest about the changed look,
// loud about what it buys. Icons in the board-3 glyph style: ◔ engine,
// ◐ theme, ✳ new types, ⤓ lighter. Text lives in the locale tables
// under whatsNew.v2_4_0.* so each language ships its own copy.
export const WHATS_NEW_CONTENT = {
  '2.9.3': [
    {
      icon: '⤓',
      titleKey: 'whatsNew.v2_9_3.saves.title',
      textKey: 'whatsNew.v2_9_3.saves.text'
    },
    {
      icon: '⧉',
      titleKey: 'whatsNew.v2_9_3.windows.title',
      textKey: 'whatsNew.v2_9_3.windows.text'
    },
    {
      icon: '❯',
      titleKey: 'whatsNew.v2_9_3.cli.title',
      textKey: 'whatsNew.v2_9_3.cli.text'
    },
    {
      icon: '⊘',
      titleKey: 'whatsNew.v2_9_3.network.title',
      textKey: 'whatsNew.v2_9_3.network.text'
    }
  ],
  '2.9.2': [
    {
      icon: '⧉',
      titleKey: 'whatsNew.v2_9_2.windows.title',
      textKey: 'whatsNew.v2_9_2.windows.text'
    },
    {
      icon: '⤓',
      titleKey: 'whatsNew.v2_9_2.saves.title',
      textKey: 'whatsNew.v2_9_2.saves.text'
    },
    {
      icon: '☰',
      titleKey: 'whatsNew.v2_9_2.sidebar.title',
      textKey: 'whatsNew.v2_9_2.sidebar.text'
    },
    {
      icon: '⏻',
      titleKey: 'whatsNew.v2_9_2.quit.title',
      textKey: 'whatsNew.v2_9_2.quit.text'
    }
  ],
  '2.9.1': [
    {
      icon: '☰',
      titleKey: 'whatsNew.v2_9_1.sheet.title',
      textKey: 'whatsNew.v2_9_1.sheet.text'
    },
    {
      icon: '⌫',
      titleKey: 'whatsNew.v2_9_1.delete.title',
      textKey: 'whatsNew.v2_9_1.delete.text'
    },
    {
      icon: '◫',
      titleKey: 'whatsNew.v2_9_1.tabs.title',
      textKey: 'whatsNew.v2_9_1.tabs.text'
    },
    {
      icon: '↳',
      titleKey: 'whatsNew.v2_9_1.outline.title',
      textKey: 'whatsNew.v2_9_1.outline.text'
    }
  ],
  '2.9.0': [
    {
      icon: '⎘',
      titleKey: 'whatsNew.v2_9_0.word.title',
      textKey: 'whatsNew.v2_9_0.word.text'
    },
    {
      icon: '◫',
      titleKey: 'whatsNew.v2_9_0.pages.title',
      textKey: 'whatsNew.v2_9_0.pages.text'
    },
    {
      icon: '☰',
      titleKey: 'whatsNew.v2_9_0.modes.title',
      textKey: 'whatsNew.v2_9_0.modes.text'
    },
    {
      icon: '↺',
      titleKey: 'whatsNew.v2_9_0.rollback.title',
      textKey: 'whatsNew.v2_9_0.rollback.text'
    }
  ],
  '2.8.2': [
    {
      icon: '☰',
      titleKey: 'whatsNew.v2_8_2.changelog.title',
      textKey: 'whatsNew.v2_8_2.changelog.text'
    }
  ],
  '2.8.1': [
    {
      icon: '⎙',
      titleKey: 'whatsNew.v2_8_1.pdfFix.title',
      textKey: 'whatsNew.v2_8_1.pdfFix.text'
    }
  ],
  '2.8.0': [
    {
      icon: '▣',
      titleKey: 'whatsNew.v2_8_0.folders.title',
      textKey: 'whatsNew.v2_8_0.folders.text'
    },
    {
      icon: '☁',
      titleKey: 'whatsNew.v2_8_0.cloud.title',
      textKey: 'whatsNew.v2_8_0.cloud.text'
    },
    {
      icon: '⌕',
      titleKey: 'whatsNew.v2_8_0.search.title',
      textKey: 'whatsNew.v2_8_0.search.text'
    },
    {
      icon: '⌘',
      titleKey: 'whatsNew.v2_8_0.quit.title',
      textKey: 'whatsNew.v2_8_0.quit.text'
    }
  ],
  '2.7.0': [
    {
      icon: '↺',
      titleKey: 'whatsNew.v2_7_0.session.title',
      textKey: 'whatsNew.v2_7_0.session.text'
    },
    {
      icon: '▤',
      titleKey: 'whatsNew.v2_7_0.htmlExport.title',
      textKey: 'whatsNew.v2_7_0.htmlExport.text'
    },
    {
      icon: '⌘',
      titleKey: 'whatsNew.v2_7_0.shortcuts.title',
      textKey: 'whatsNew.v2_7_0.shortcuts.text'
    },
    {
      icon: '▦',
      titleKey: 'whatsNew.v2_7_0.windowsBar.title',
      textKey: 'whatsNew.v2_7_0.windowsBar.text'
    }
  ],
  '2.6.0': [
    {
      icon: '▦',
      titleKey: 'whatsNew.v2_6_0.tableImages.title',
      textKey: 'whatsNew.v2_6_0.tableImages.text'
    },
    {
      icon: '↔',
      titleKey: 'whatsNew.v2_6_0.wideTables.title',
      textKey: 'whatsNew.v2_6_0.wideTables.text'
    },
    {
      icon: '◫',
      titleKey: 'whatsNew.v2_6_0.compare.title',
      textKey: 'whatsNew.v2_6_0.compare.text'
    },
    {
      icon: '⌘',
      titleKey: 'whatsNew.v2_6_0.shortcuts.title',
      textKey: 'whatsNew.v2_6_0.shortcuts.text'
    }
  ],
  '2.5.3': [
    {
      icon: '↺',
      titleKey: 'whatsNew.v2_5_3.session.title',
      textKey: 'whatsNew.v2_5_3.session.text'
    },
    {
      icon: '↔',
      titleKey: 'whatsNew.v2_5_3.tables.title',
      textKey: 'whatsNew.v2_5_3.tables.text'
    },
    {
      icon: '▥',
      titleKey: 'whatsNew.v2_5_3.columns.title',
      textKey: 'whatsNew.v2_5_3.columns.text'
    },
    {
      icon: '⟳',
      titleKey: 'whatsNew.v2_5_3.updates.title',
      textKey: 'whatsNew.v2_5_3.updates.text'
    }
  ],
  '2.5.0': [
    {
      icon: '⧉',
      titleKey: 'whatsNew.v2_5_0.export.title',
      textKey: 'whatsNew.v2_5_0.export.text'
    },
    {
      icon: '◐',
      titleKey: 'whatsNew.v2_5_0.look.title',
      textKey: 'whatsNew.v2_5_0.look.text'
    },
    {
      icon: '⎙',
      titleKey: 'whatsNew.v2_5_0.print.title',
      textKey: 'whatsNew.v2_5_0.print.text'
    },
    {
      icon: '▣',
      titleKey: 'whatsNew.v2_5_0.images.title',
      textKey: 'whatsNew.v2_5_0.images.text'
    }
  ]
}
// END_BLOCK_WHATS_NEW_CONTENT

// START_BLOCK_WHATS_NEW_EXTRAS
// C-53 R-1: the sheet-wide additions under the four items — a one-line
// «Also» summary and a «See everything new» link opened through the app's
// external-link path (window.electron.shell.openExternal). The link opens
// the release's section of the changelog on the Mark website: the date
// below is the date of the release's CHANGELOG heading «## [version] -
// date», and the anchor is the site's slug of that heading.
export const WHATS_NEW_ALSO_KEY = 'whatsNew.also'
export const WHATS_NEW_SEE_EVERYTHING_KEY = 'whatsNew.seeEverything'
export const WHATS_NEW_CHANGELOG_URL = 'https://mark.xronocode.com/changelog'
export const WHATS_NEW_RELEASE_DATES = {
  '2.9.3': '2026-12-18',
  '2.9.2': '2026-12-14',
  '2.9.1': '2026-12-03',
  '2.9.0': '2026-11-29',
  '2.8.2': '2026-10-24',
  '2.8.1': '2026-10-23',
  '2.8.0': '2026-10-23',
  '2.7.0': '2026-10-22',
  '2.6.0': '2026-10-20',
  '2.5.3': '2026-10-19',
  '2.5.0': '2026-10-18',
  '2.4.0': '2026-10-18',
  '2.3.1': '2026-10-17'
}

export const changelogAnchor = (version, date) =>
  `_${version}-${date}`.toLowerCase().replace(/[^0-9a-z_]+/g, '-')

// '' when the version (after normalization) has no changelog section — the
// component hides the link rather than opening a dead URL.
export const getWhatsNewReleaseUrl = (version) => {
  const normalized = normalizeVersion(version)
  const date = WHATS_NEW_RELEASE_DATES[normalized]
  return date ? `${WHATS_NEW_CHANGELOG_URL}#${changelogAnchor(normalized, date)}` : ''
}
// END_BLOCK_WHATS_NEW_EXTRAS

// START_BLOCK_GET_WHATS_NEW_ITEMS
// Prerelease decorations collapse first ("2.3.1-beta" → the 2.3.1 list).
// An unknown version returns [] — the gate then records silently instead
// of showing an empty sheet.
export const getWhatsNewItems = (version) => {
  const items = WHATS_NEW_CONTENT[normalizeVersion(version)]
  if (!Array.isArray(items)) return []
  return items.slice(0, WHATS_NEW_MAX_ITEMS)
}
// END_BLOCK_GET_WHATS_NEW_ITEMS

// START_BLOCK_RESOLVE_WHATS_NEW_VERSION
// Help › What's New must never be a dead menu item: when the running
// version has no entry, fall back to the newest version that has one.
// Returns '' only when the table is empty.
export const resolveWhatsNewVersion = (version) => {
  const normalized = normalizeVersion(version)
  if (getWhatsNewItems(normalized).length > 0) return normalized
  const withContent = Object.keys(WHATS_NEW_CONTENT).filter(
    (v) => getWhatsNewItems(v).length > 0
  )
  if (!withContent.length) return ''
  return withContent.sort(compareVersions)[withContent.length - 1]
}
// END_BLOCK_RESOLVE_WHATS_NEW_VERSION
