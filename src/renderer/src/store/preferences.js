// FILE: src/renderer/src/store/preferences.js
// VERSION: 2.3.0
// START_MODULE_CONTRACT
//   PURPOSE: Pinia store for persistent user preferences, their hydration, persistence, the unified fontSize zoom actions (C-49), the UI-language application paths (concrete or 'system'), the retired-theme id migration (C-41 T-002), the C-38 T-004 «Restore all defaults» reset, the C-51 T-001 treeShowAllFiles preference, the C-LARGE-DOC-WAVE-A T-004 experimental progressive-mount toggle plus its session-only served-opens counters, and the C-PAGE-WIDTH-TABLES T-006 table preferences (the default table mode under the existing muya option name tableFullWidthDefault and the rememberTableColumnSizes switch — the quick-settings Tables tab writes them through the same SET_SINGLE_PREFERENCE path as every other row).
//   SCOPE: Supported-codec default validation with visible retained legacy values; C-PREFS-TRUTH (F-007) schema-driven hydration validation with one-shot in-memory repair (the documented _shims/preferences/schema.json keys only, legacy consumer value forms preserved); default state, SET_USER_PREFERENCE / SET_SINGLE_PREFERENCE, the C-49 zoom actions (APPLY_FONT_SIZE / ZOOM_STEP / ZOOM_ACTUAL_SIZE) and the one-time legacy `zoom` migration, the C-41 T-002 retired-theme migration in ASK_FOR_USER_PREFERENCE, ASK_FOR_USER_PREFERENCE boot hydration, buildCapabilities + default-handler queries, LISTEN_SYSTEM_LANGUAGE re-resolution (C-45), RESET_PREFERENCES_TO_DEFAULTS (C-38 T-004), treeShowAllFiles default + resettable membership (C-51 T-001), the experimental session-only surface (SET_EXPERIMENTAL_PROGRESSIVE_MOUNT / RECORD_EXPERIMENTAL_MOUNT_SERVED / LISTEN_EXPERIMENTAL_PROGRESSIVE_MOUNT, the hydration strip of EXPERIMENTAL_SESSION_ONLY_KEYS and the mt::experimental-progressive-* cross-window events; never persisted, never resettable).
//   DEPENDS: pinia, @tauri-apps/api/core, @tauri-apps/api/event (listen/emit — experimental cross-window sync only), bus, services/notification, i18n/index.js, i18n/systemLocale.js, util/autoTheme.js, util/themeMigration.js, util/docStats.js, common/encoding capability catalog.
//   LINKS: _shims/preferences/schema.json defaults; pages/app.vue boot + zoom keys/wheel; components/zoomIndicator; store/treeFilter.js (consumer); prefComponents/tabs/experimental (the Experimental tab); components/editorWithTabs/editor.vue (the open-path consumer); components/titleBar/quickSettings/tablesTab.vue (the T-006 writer of the table preference keys); src/muya/lib/config/index.js tableFullWidthDefault (the option the tri-state preference feeds from plan T-007); .grace/changes/archive/C-49; .grace/changes/archive/C-38 T-004; .grace/changes/archive/C-51 T-001; .grace/changes/archive/C-LARGE-DOC-WAVE-A; .grace/changes/archive/C-PAGE-WIDTH-TABLES.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   usePreferencesStore - Pinia store factory (state defaults, hydration, persistence, C-49 zoom actions, LISTEN_* wiring incl. LISTEN_SYSTEM_LANGUAGE; MIGRATE_CODE_BLOCK_LINE_NUMBERS one-time default flip; RESET_PREFERENCES_TO_DEFAULTS bulk reset; the C-LARGE-DOC-WAVE-A experimental session-only actions SET_EXPERIMENTAL_PROGRESSIVE_MOUNT / RECORD_EXPERIMENTAL_MOUNT_SERVED / LISTEN_EXPERIMENTAL_PROGRESSIVE_MOUNT).
//   preferenceDefaults - the fresh state factory, reused by RESET_PREFERENCES_TO_DEFAULTS so the reset always reads the code-level defaults (C-38 T-004); includes the experimentalProgressiveMount flag and the progressive/legacy served-opens counters, which are SESSION-ONLY state (see EXPERIMENTAL_SESSION_ONLY_KEYS — they never persist).
//   RESETTABLE_PREFERENCE_KEYS - the user-visible preference keys «Restore all defaults» resets (schema-backed settings only; user data like the image folder, uploaders and recent files are never touched; the experimental session-only keys are excluded).
//   EXPERIMENTAL_SESSION_ONLY_KEYS - the C-LARGE-DOC-WAVE-A T-004 in-memory-only state keys (toggle + served-opens counters), stripped from hydration and never written through mt_prefs_set.
//   FONT_SIZE_MIN - unified-zoom lower clamp bound (C-49).
//   FONT_SIZE_MAX - unified-zoom upper clamp bound (C-49).
//   FONT_SIZE_DEFAULT - unified-zoom base unit (C-49).
//   clampFontSize - round + clamp helper shared by the zoom actions and the legacy-zoom migration (C-49).
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - FIX-292-WEBKIT-FLOOR: replace Safari 15.4 APIs (Object.hasOwn, findLast) for the macOS 12.0 floor.
//   - C-EDITOR-MULTIWINDOW: apply public preference snapshots in native capture order.
//   - C-EDITOR-TAB-STRIP-DEFAULT: reconcile a committed visibility write after a racing read.
//   LAST_CHANGE: v2.3.0 - 2026-11-23 C-PREFS-WRITE-TRUTH: the
//   SET_SINGLE_PREFERENCE write-truth rollback boundary — the optimistic
//   apply and the happy path stay byte-identical, but a rejected
//   mt_prefs_set restores the pre-write store value, reverts the
//   language side effect, drops the boot-dirty mark and surfaces exactly
//   one localized preferences.writeFailure.* notice (source 'settings',
//   severity error); the raw error stays console-only
//   ([PREFERENCES][BLOCK_PREFS_WRITE_ROLLED_BACK key=... + the existing
//   BLOCK_INVOKE_FAILED line), no retry and no write loop — the watcher
//   replay of the restored value is declarative and idempotent.
//   - 2026-11-21 C-PREFS-TRUTH (F-007): the single
//   hydration load point (SET_USER_PREFERENCE) validates every key
//   documented in _shims/preferences/schema.json against its declared
//   type/enum/minimum/maximum/pattern and repairs an invalid value IN
//   MEMORY to the schema default exactly once, with a loud
//   [PREFERENCES][BLOCK_PREFERENCES_REPAIR] key=... raw=... reason=...
//   marker (reason type|enum|min|max|pattern). Conservative scope: keys
//   outside the schema, the session-only experimental keys and null /
//   undefined values keep today's pass-through (the C-38 T-004 null
//   guard stays); a documented legacy consumer value form is NOT
//   repaired — codeFontSize stored as the '14px' string (the C-49
//   contract parsed by util/theme.js addCommonStyle) passes through
//   unvalidated until its schema entry is honest. Repair never rewrites
//   the preferences file: it persists only when the user next saves that
//   key through SET_SINGLE_PREFERENCE, and the m005_prefs.rs backend
//   keeps its loose-typed load_from contract ("Schema validation is the
//   renderer's job").
//   - 2026-11-17 C-AUTOSAVE-DEFAULT-ON: the write-through autosave default
//     flips to true (external-tester expectation, Obsidian parity); an
//     explicitly persisted false still keeps it off, the delay and the
//     requiresExplicitSave guards are unchanged.
//   - 2026-11-11 C-METADATA-SAVE-SAFETY: supported-codec default guard, with unavailable stored defaults retained and surfaced.
//   v2.1.0 - 2026-11-02 C-PAGE-WIDTH-TABLES T-006: two new
//   persisted, resettable keys for the quick-settings Tables tab —
//   tableFullWidthDefault (the tri-state 'auto'|'fit'|'full' default
//   table mode under the EXISTING muya option name; 'auto' per owner
//   gate №5; muya consumes it from plan T-007) and
//   rememberTableColumnSizes (default true — today's C-65 sizes-memory
//   behaviour; user-facing copy says "column sizes", R-12c).
//   v2.0.0 - 2026-11-02 C-LARGE-DOC-WAVE-A T-004: the
//   experimental progressive-mount surface — in-memory-only state
//   (experimentalProgressiveMount, default false; the progressive/legacy
//   served-opens counters), the SET/RECORD/LISTEN actions, and the
//   content-free mt::experimental-progressive-* cross-window events so a
//   Settings-window flip reaches the editor windows without any persistence
//   (session-latched: a relaunch returns to off; EXPERIMENTAL_SESSION_ONLY_KEYS
//   are stripped from hydration and never enter SET_SINGLE_PREFERENCE,
//   RESETTABLE_PREFERENCE_KEYS or any mt_prefs_set write).
//   v1.9.0 - 2026-10-19 C-69 T-002: restoreSessionOnLaunch
//   (default true, Settings › General › Startup, resettable) — read by
//   store/editor.js BOOT_SESSION on a cold launch without files.
//   v1.8.0 - 2026-10-19 C-66 T-003: three new persisted
//   keys for the launch-time update check — autoCheckUpdates (default
//   true, the Settings › General › Updates switch, joins
//   RESETTABLE_PREFERENCE_KEYS) plus the lastUpdateCheckAt /
//   skippedUpdateVersion state keys (written by store/autoUpdates.js
//   through the ipcPrefs facade; deliberately NOT resettable).
//   v1.7.0 - 2026-10-16 C-51 T-001: new persisted
//   treeShowAllFiles preference (default false) — the sidebar tree shows
//   only Markdown files and folders with Markdown below; the Settings ›
//   Files «Show all files» switch (prefComponents/tabs/general) restores
//   the everything-visible tree. Schema-backed and user-visible, so it
//   joins RESETTABLE_PREFERENCE_KEYS.
//   v1.6.0 - 2026-10-15 C-40 T-004: new persisted
//   statusBarVisibility preference backing the optional status bar —
//   per-OS default (off on macOS, on elsewhere) resolved lazily through
//   util/docStats.defaultStatusBarVisibility at store creation / reset
//   time; a Settings › Appearance row, so it joins
//   RESETTABLE_PREFERENCE_KEYS (unlike the view-state outlineRailVisible).
//   v1.5.0 - 2026-10-15 C-40 T-003: new persisted
//   outlineRailVisible preference (default true) backing the «On this
//   page» outline rail and its View › Outline toggle; view state like
//   sideBarVisibility, so it stays out of RESETTABLE_PREFERENCE_KEYS.
//   v1.4.0 - 2026-10-15 C-38 T-004: (1) SET_USER_PREFERENCE
//   skips null values — bootstrap.js builds initialState with nulls for
//   absent URL params and the old `!== 'undefined'` guard let them
//   null-stomp codeFontSize/codeFontFamily/titleBarStyle before the first
//   hydration (IA §5 bug 15); (2) [review: reverted — image upload stays
//   retired in every edition, see START_BLOCK_IMAGE_UPLOAD_RETIRED]
//   returns with the redesigned Advanced tab; (3) state moves to the
//   named preferenceDefaults factory and RESET_PREFERENCES_TO_DEFAULTS
//   resets the RESETTABLE_PREFERENCE_KEYS user settings to those
//   defaults, persisting each key (documents, user data and window
//   state are untouched).
//   v1.3.0 - 2026-10-15 C-38 T-005 (#1648): the default for
//   codeBlockLineNumbers is false for new profiles, and a one-time migration
//   (MIGRATE_CODE_BLOCK_LINE_NUMBERS, run at the end of ASK_FOR_USER_PREFERENCE
//   — the single place stored prefs load, after initialState and hydration)
//   flips a stored true to false once and records codeBlockLineNumbersMigrated;
//   the stored value was the never-user-settable old default (muya force-off
//   made the old switch a no-op), and after the flag is stored the user's
//   choice is kept.
//   v1.2.2 - 2026-10-15 C-41 T-002: ASK_FOR_USER_PREFERENCE
//   (the single load point where stored preferences enter the store — both
//   the editor and the Settings window hydrate through it) rewrites the
//   three persisted theme keys via util/themeMigration.js before hydration
//   applies them and persists each changed key exactly once; valid stored
//   ids are never rewritten.
//   v1.2.1 - 2026-10-15 C-41 fix: SET_USER_PREFERENCE re-resolves
//   the Auto member after applying a payload, so the full-snapshot echo of a
//   followSystemTheme write cannot leave the last manual theme (Auto → Light →
//   Dark → Auto stayed dark on a light Mac).
//   v1.2.0 - 2026-10-15 C-49 T-001: one clear zoom — fontSize is
//   the only zoom (⌘+/⌘−/⌘0, pinch, View menu all route through
//   APPLY_FONT_SIZE / ZOOM_STEP / ZOOM_ACTUAL_SIZE with a 12–36 clamp and the
//   150 ms debounced persistence that used to live in pages/app.vue); new
//   persisted `baseFontSize` (the Settings size) is mirrored when fontSize
//   arrives via hydration/Settings broadcasts without its own value and is
//   restored by ⌘0 Actual Size; a stored legacy `zoom` ≠ 1 migrates once into
//   clamp(round(16 × zoom)) for both fontSize and baseFontSize and resets
//   zoom to 1 (MIGRATE_LEGACY_ZOOM); each applied step emits
//   mt::zoom-level-changed for the transient indicator.
//   v1.1.0 - C-45 T-001: default language 'system' for new profiles (stored values untouched); LISTEN_SYSTEM_LANGUAGE re-resolves on window languagechange/focus and applies only when the effective locale changed.
// END_CHANGE_SUMMARY

import { getEncodingCapability } from 'common/encoding'
import { defineStore } from 'pinia'
import { invoke } from '@tauri-apps/api/core'
// C-LARGE-DOC-WAVE-A T-004: listen/emit carry ONLY the experimental
// session-only sync (content-free payloads); preference persistence itself
// stays on mt_prefs_set (invoke) exactly as before.
import { listen as tauriListen, emit as tauriEmit } from '@tauri-apps/api/event'
import bus from '../bus'
import notice from '../services/notification'
import { setLanguage, getCurrentLanguage, t } from '../i18n'
import { SYSTEM_LANGUAGE, resolveSystemLocale } from '../i18n/systemLocale'
import { resolveAutoTheme } from '../util/autoTheme'
import { migrateThemePreferences } from '../util/themeMigration'
import { defaultStatusBarVisibility } from '../util/docStats'
import { resolveTabBarPreference } from '../util/editorTabVisibility'
// C-PREFS-TRUTH (F-007): the documented preference schema is the hydration
// validation source (see START_BLOCK_HYDRATION_VALIDATION below).
import preferenceSchema from '../_shims/preferences/schema.json'

// C-49: the unified zoom clamps the editor font size to 12–36 px. 16 px is
// the base unit — --mark-zoom (fontSize / 16) scales pele diagrams with
// it, and the legacy percentage-zoom migration derives fontSize from it.
export const FONT_SIZE_MIN = 12
export const FONT_SIZE_MAX = 36
export const FONT_SIZE_DEFAULT = 16

export const clampFontSize = (value) =>
  Math.max(FONT_SIZE_MIN, Math.min(FONT_SIZE_MAX, Math.round(value)))

// Debounced fontSize persistence (moved from pages/app.vue, C-49): rapid
// ⌘+/⌘−/pinch steps collapse into one mt_prefs_set write. Module-scoped so
// Pinia never proxies the timer id.
const FONT_PERSIST_DEBOUNCE_MS = 150
let fontSizePersistTimer = null

// Boot-stomp guard (see ASK_FOR_USER_PREFERENCE): preference keys the
// user has changed since store creation. Module-scoped so Pinia never
// proxies it; cleared after the one boot hydration.
const bootDirtyKeys = new Set()
const nativePreferenceSnapshots = new WeakMap()
const tabVisibilityRevisions = new WeakMap()
const tabVisibilityBootstrapped = new WeakSet()
const tabVisibilityReads = new WeakMap()
const tabVisibilityWrites = new WeakMap()

// C-45: window languagechange/focus listeners bind once per renderer
// (module scope — not Pinia state — so repeated LISTEN_SYSTEM_LANGUAGE
// calls from remounts never stack duplicate listeners).
let systemLanguageListenersBound = false

// Guard audit f-008: the build-capabilities install guard, keyed by the
// store instance (a WeakMap so a fresh Pinia instance — a fresh webview
// or a fresh test store — always starts uninstalled). bootstrap-ipc fires
// FETCH_BUILD_MODE as the canonical boot fetch and the app shell awaits
// it again in the C-48 startup chain; the guard makes both entries share
// one mt_build_mode round-trip instead of racing two.
const buildModeInstallGuards = new WeakMap()

// START_BLOCK_EXPERIMENTAL_SESSION_STATE
// C-LARGE-DOC-WAVE-A T-004 (R-4): the experimental progressive-mount
// surface is LOCAL, DEFAULT-OFF and SESSION-LATCHED — it never persists.
// The Settings window and the editor windows are separate webviews with
// separate Pinia instances, so flips and served-opens counts travel on
// two content-free Tauri events instead of mt_prefs_set:
//   mt::experimental-progressive-mount  { enabled: boolean }
//   mt::experimental-progressive-served { served: 'progressive' | 'legacy' }
// Persistence-leak proof (the exact mechanisms verified):
//   (1) mt_prefs_set is invoked only by SET_SINGLE_PREFERENCE /
//       SET_USER_DATA / the migrations / the reset — none of which ever
//       name these keys (the Experimental tab calls
//       SET_EXPERIMENTAL_PROGRESSIVE_MOUNT, not SET_SINGLE_PREFERENCE);
//   (2) RESET_PREFERENCES_TO_DEFAULTS maps over RESETTABLE_PREFERENCE_KEYS
//       only, and these keys are not members;
//   (3) ASK_FOR_USER_PREFERENCE strips EXPERIMENTAL_SESSION_ONLY_KEYS from
//       the hydration payload, so even a hand-edited prefs.json entry can
//       never resurrect the flag across a relaunch;
//   (4) the backend broadcast (mt::user-preference) echoes only what
//       prefs.json holds, and these keys never enter it.
export const EXPERIMENTAL_SESSION_ONLY_KEYS = Object.freeze([
  'experimentalProgressiveMount',
  'progressiveMountServedProgressiveCount',
  'progressiveMountServedLegacyCount'
])

const EXPERIMENTAL_PROGRESSIVE_MOUNT_EVENT = 'mt::experimental-progressive-mount'
const EXPERIMENTAL_PROGRESSIVE_SERVED_EVENT = 'mt::experimental-progressive-served'

// Bind-once guard (per store instance — the C-45 systemLanguage pattern,
// keyed by instance so each window's single store binds exactly once while
// remounts never stack listeners): every hydrating window registers the
// two listeners through LISTEN_EXPERIMENTAL_PROGRESSIVE_MOUNT at boot.
const storesWithExperimentalListeners = new WeakSet()
// END_BLOCK_EXPERIMENTAL_SESSION_STATE

// START_BLOCK_PREFERENCE_DEFAULTS
// The state factory is named (not inline) so RESET_PREFERENCES_TO_DEFAULTS
// can read the code-level defaults after hydration has mutated the store.
export const preferenceDefaults = () => ({
    // C-15 T-115: capability flags from mt_build_mode. Desktop defaults
    // so shims/old backends render the full UI; app-store builds flip
    // them off at boot (FETCH_BUILD_MODE). `share` is macOS-only
    // (m032 NSSharingServicePicker) — flipped off on Windows/Linux.
    // C-48: `review` (m053 SKStoreReviewController) exists only in the
    // App Store build on macOS — desktop default is false and the
    // review flow treats "not explicitly true" as absent.
    buildCapabilities: {
      mode: 'desktop',
      exportPandoc: true,
      screenshot: true,
      setDefaultHandler: true,
      projectSearchRipgrep: true,
      updater: true,
      share: true,
      review: false
    },
    // C-AUTOSAVE-DEFAULT-ON (external tester, 2026-11-16): write-through
    // autosave is the expected default (Obsidian parity); an explicit
    // persisted false keeps it off.
    autoSave: true,
    autoSaveDelay: 5000,
    liveReload: true,
    // C-17: markdownlint-subset validation (problems panel recomputation gate).
    markdownLint: true,
    titleBarStyle: 'custom',
    openFilesInNewWindow: false,
    openFolderInNewWindow: false,
    zoom: 1.0,
    hideScrollbar: false,
    wordWrapInToc: false,
    // C-51 T-001: the sidebar folder tree shows only Markdown files (and
    // folders with Markdown anywhere below) by default; this Settings ›
    // Files switch restores the pre-C-51 everything-visible tree.
    treeShowAllFiles: false,
    showRecentTab: true,
    fileSortBy: 'created',
    startUpAction: 'openLastFolder',
    restoreLayoutState: true,
    defaultDirectoryToOpen: '',
    lastOpenedFolder: '',
    treePathExcludePatterns: [],
    // C-45 T-001: brand default for NEW profiles — 'system' follows the
    // OS preferred languages (i18n/systemLocale.js resolver). Stored
    // values are never migrated: a profile that pinned 'en' or 'ru'
    // keeps its choice; only a profile with no stored language gets
    // 'system'.
    language: SYSTEM_LANGUAGE,

    editorFontFamily: 'Open Sans',
    fontSize: 16,
    // C-49: the Settings font size — ⌘0 "Actual Size" returns here. Zoom
    // steps (ZOOM_STEP) only write fontSize, so the user's Settings choice
    // is never lost. Mirrored by SET_USER_PREFERENCE when a fontSize
    // arrives from Settings/hydration without its own baseFontSize.
    baseFontSize: 16,
    lineHeight: 1.6,
    codeFontSize: 14,
    codeFontFamily: 'DejaVu Sans Mono',
    // C-38 T-005 (#1648): line numbers are opt-in now. The old default was
    // true, but muya force-disabled the feature, so no user ever saw it —
    // MIGRATE_CODE_BLOCK_LINE_NUMBERS flips a stored true once.
    codeBlockLineNumbers: false,
    // C-38 T-005: one-time marker that the codeBlockLineNumbers default
    // migration ran; once stored, the user's choice is kept verbatim.
    codeBlockLineNumbersMigrated: false,
    trimUnnecessaryCodeBlockEmptyLines: true,
    wrapCodeBlocks: true,
    editorLineWidth: '',

    // C-PAGE-WIDTH-TABLES T-006: the default table mode — the tri-state
    // ('auto' | 'fit' | 'full') preference under the EXISTING muya option
    // name tableFullWidthDefault, so plan T-007 consumes one stored
    // value with no second source of truth. 'auto' is the owner-gated
    // default (gate №5); until muya consumes the tri-state (T-007), the
    // muya-side boolean default behaviour is unchanged.
    tableFullWidthDefault: 'auto',
    // C-PAGE-WIDTH-TABLES T-006: the "Remember column sizes" switch —
    // default true, today's C-65 behaviour (per-table sizes remembered).
    rememberTableColumnSizes: true,

    autoPairBracket: true,
    autoPairMarkdownSyntax: true,
    autoPairQuote: true,
    endOfLine: 'default',
    defaultEncoding: 'utf8',
    // Internal session choices; excluded from resettable preferences. No document text.
    lastSessionFormats: [],
    autoGuessEncoding: true,
    autoNormalizeLineEndings: false,

    trimTrailingNewline: 2,
    textDirection: 'ltr',
    hideQuickInsertHint: false,
    imageInsertAction: 'folder',
    imagePreferRelativeDirectory: true,
    imageRelativeDirectoryName: 'assets',
    hideLinkPopup: false,
    autoCheck: false,

    preferLooseListItem: true,
    bulletListMarker: '-',
    orderListDelimiter: '.',
    preferHeadingStyle: 'atx',
    tabSize: 4,
    listIndentation: 1,
    frontmatterType: '-',
    frontmatterProperties: true,
    superSubScript: false,
    footnote: true,
    mathEnabled: true,
    isHtmlEnabled: true,
    isGitlabCompatibilityEnabled: false,
    sequenceTheme: 'hand',

    // C-41 T-001: brand defaults for NEW profiles — Auto follows
    // prefers-color-scheme (paper for light, ink for dark) via
    // util/autoTheme.js + the app.vue matchMedia listener. Stored
    // preferences always win: SET_USER_PREFERENCE only overwrites keys
    // present in the hydrated payload, so an existing user's theme /
    // followSystemTheme=false never changes on upgrade. (The alpha.6.2
    // flip of followSystemTheme to false was for the unimplemented
    // follow-system flow; C-41 T-001 ships that flow, so Auto returns
    // as the out-of-the-box default.)
    theme: 'paper',
    followSystemTheme: true,
    lightModeTheme: 'paper',
    darkModeTheme: 'ink',
    customCss: '',

    spellcheckerEnabled: false,
    spellcheckerNoUnderline: false,
    spellcheckerLanguage: 'en-US',

    // Default values that are overwritten with the entries below.
    sideBarVisibility: false,
    tabBarVisibility: true,
    // C-40 T-003: the «On this page» outline rail is on by default
    // (View › Outline toggles it; the rail self-hides below 1000 px of
    // editor width, in source/split/diff modes, and on short documents).
    outlineRailVisible: true,
    // C-40 T-004: the status bar ships off on macOS and on on Windows/
    // Linux (approved canvas, option A). The per-OS default is resolved
    // lazily at store creation / reset time via util/docStats — never at
    // module import, where tests have not installed window.electron yet.
    // A user choice persists and always wins over the platform default.
    statusBarVisibility: defaultStatusBarVisibility(),
    sourceCodeModeEnabled: false,
    diffMode: false,
    // C-29 Split View: left pane share (0.1–0.9) and whether rich is on the left.
    splitViewRatio: 0.5,
    splitViewSwapped: false,

    searchExclusions: [],
    searchMaxFileSize: '',
    searchIncludeHidden: false,
    searchNoIgnore: false,
    searchFollowSymlinks: true,

    watcherUsePolling: false,

    // M-022 mt-preview-mode: when true (default) Finder/CLI opened files
    // enter preview mode (read-only + sidebar collapsed) on first load;
    // user can disable via Settings later. Honoured by bootstrap-ipc.js
    // (gate before APPLY_PREVIEW_MODE) and by APPLY_PREVIEW_MODE itself
    // (so direct programmatic callers also respect it).
    previewModeOnFinderOpen: true,

    // C-69: a cold launch without files reopens the last session (open
    // project roots + tabs + active tab). Settings › General › Startup.
    restoreSessionOnLaunch: true,

    // C-66 launch-time update check. autoCheckUpdates is the Settings ›
    // General › Updates switch (default on); lastUpdateCheckAt (ISO) and
    // skippedUpdateVersion are runtime state written by
    // store/autoUpdates.js through the ipcPrefs facade. Only the switch
    // is a user-visible row, so only it joins RESETTABLE_PREFERENCE_KEYS
    // — «Restore all defaults» must not un-skip a skipped version or
    // reset the 24 h clock.
    autoCheckUpdates: true,
    lastUpdateCheckAt: '',
    skippedUpdateVersion: '',

    // START_BLOCK_EXPERIMENTAL_DEFAULTS
    // C-LARGE-DOC-WAVE-A T-004 (R-4): experimental progressive mount —
    // LOCAL, DEFAULT-OFF, SESSION-LATCHED. These keys are Pinia state for
    // reactivity ONLY (same precedent as typewriter/focus/sourceCode —
    // «not part of persistent settings»): nothing ever writes them through
    // mt_prefs_set, they are not resettable, hydration strips them, and a
    // relaunch therefore always returns to off. The counters are
    // content-free per-session counts of opens served by the progressive
    // path vs the legacy path (R-4: an enabled user can see when the
    // experiment did not serve an open). editor.vue feeds them from the
    // muya BLOCK_MOUNT_SERVED marker; the Experimental tab displays them.
    experimentalProgressiveMount: false,
    progressiveMountServedProgressiveCount: 0,
    progressiveMountServedLegacyCount: 0,
    // END_BLOCK_EXPERIMENTAL_DEFAULTS

    // --------------------------------------------------------------------------

    // Edit modes of the current window (not part of persistent settings)
    typewriter: false, // typewriter mode
    focus: false, // focus mode
    sourceCode: false, // source code mode

    // user configration
    imageFolderPath: '',
    webImages: [],
    cloudImages: [],
    currentUploader: 'none',
    githubToken: '',
    imageBed: {
      github: {
        owner: '',
        repo: '',
        branch: ''
      }
    },
    cliScript: '',

    // M-021 default-handler — F-1 status (queried, not persisted).
    // Shape matches Rust DefaultHandlerInfo (camelCase via serde).
    defaultMdHandler: { isDefault: false, currentHandler: null }
  }
)
// END_BLOCK_PREFERENCE_DEFAULTS

// START_BLOCK_RESETTABLE_KEYS
// C-38 T-004 «Restore all defaults»: exactly the user-visible Settings
// rows (schema-backed preferences + the exposed previewModeOnFinderOpen).
// Deliberately excluded: user data (imageFolderPath, currentUploader,
// imageBed, githubToken, cliScript), window/view state
// (sideBarVisibility, sourceCodeModeEnabled,
// splitView*), search internals, behavior keys toggled from menus
// (liveReload, markdownLint, diffMode), the one-time migration marker
// (codeBlockLineNumbersMigrated) and the retired zoom key.
export const RESETTABLE_PREFERENCE_KEYS = Object.freeze([
  'autoSave',
  'autoSaveDelay',
  'previewModeOnFinderOpen',
  'restoreSessionOnLaunch',
  'autoCheckUpdates',
  'language',
  'defaultEncoding',
  'endOfLine',
  'editorFontFamily',
  'fontSize',
  'baseFontSize',
  'lineHeight',
  'editorLineWidth',
  'tableFullWidthDefault',
  'rememberTableColumnSizes',
  'hideScrollbar',
  'wordWrapInToc',
  'treeShowAllFiles',
  'showRecentTab',
  'tabBarVisibility',
  'titleBarStyle',
  'statusBarVisibility',
  'autoPairBracket',
  'autoPairQuote',
  'autoPairMarkdownSyntax',
  'autoCheck',
  'hideQuickInsertHint',
  'hideLinkPopup',
  'textDirection',
  'tabSize',
  'spellcheckerEnabled',
  'spellcheckerNoUnderline',
  'spellcheckerLanguage',
  'codeFontFamily',
  'codeFontSize',
  'codeBlockLineNumbers',
  'wrapCodeBlocks',
  'trimUnnecessaryCodeBlockEmptyLines',
  'preferLooseListItem',
  'bulletListMarker',
  'orderListDelimiter',
  'listIndentation',
  'footnote',
  'mathEnabled',
  'superSubScript',
  'frontmatterType',
  'frontmatterProperties',
  'isHtmlEnabled',
  'isGitlabCompatibilityEnabled',
  'sequenceTheme',
  'imageInsertAction',
  'imagePreferRelativeDirectory',
  'imageRelativeDirectoryName',
  'theme',
  'lightModeTheme',
  'darkModeTheme',
  'followSystemTheme',
  'customCss'
])
// END_BLOCK_RESETTABLE_KEYS

// START_BLOCK_HYDRATION_VALIDATION
// C-PREFS-TRUTH (F-007, plan T-001): schema-driven hydration validation at
// the single load point. The renderer — not the Rust store (m005_prefs.rs
// keeps its loose-typed load_from) — checks every value a hydration payload
// carries for a key DOCUMENTED in _shims/preferences/schema.json against
// the declared type / enum / minimum / maximum / pattern, and repairs an
// invalid value in memory to the schema default (preferenceDefaults()
// factory value where the schema entry omits one) exactly once, with a
// loud [PREFERENCES][BLOCK_PREFERENCES_REPAIR] marker. Conservative
// scope, per the C-PREFS-TRUTH spec:
//   - keys outside the documented schema pass through untouched;
//   - the session-only experimental keys are stripped from hydration
//     before this runs (EXPERIMENTAL_SESSION_ONLY_KEYS) and are not
//     documented in the schema, so they stay untouched either way;
//   - null/undefined values keep the C-38 T-004 pass-through;
//   - a documented LEGACY consumer value form is NOT "repaired": where
//     the schema and a shipped consumer contract disagree, the consumer
//     contract wins and the key stays unvalidated until its schema entry
//     is honest. Concretely codeFontSize may be stored as the legacy
//     '14px' string (the C-49 contract parsed by util/theme.js
//     addCommonStyle via Number.parseFloat) even though the schema
//     declares type number — it passes through unvalidated and unmarked.
// Repair is in-memory at load time only: the preferences file is never
// rewritten here; the corrected value persists exactly when the user next
// saves that key through the existing SET_SINGLE_PREFERENCE path.
const SCHEMA_VALIDATION_SKIP_KEYS = new Set([
  // codeFontSize: schema declares number, the C-49 consumer contract also
  // accepts the legacy '14px' string form — consumer contract wins.
  'codeFontSize',
  // zoom: RETIRED (C-49) — the one-time legacy migration owns its own
  // clamp into fontSize and resets to 1; nothing reads it afterwards, so
  // hydration validation must not touch it.
  'zoom'
])

// Returns the violation reason (type|enum|min|max|pattern) or null when the
// value satisfies the schema entry (or the key is not schema-validated).
const preferenceViolation = (key, value) => {
  const entry = preferenceSchema[key]
  if (!entry || SCHEMA_VALIDATION_SKIP_KEYS.has(key)) return null
  if (entry.type === 'boolean' && typeof value !== 'boolean') return 'type'
  if (entry.type === 'number') {
    if (typeof value !== 'number' || !Number.isFinite(value)) return 'type'
    if (typeof entry.minimum === 'number' && value < entry.minimum) return 'min'
    if (typeof entry.maximum === 'number' && value > entry.maximum) return 'max'
  }
  if (entry.type === 'string' && typeof value !== 'string') return 'type'
  if (entry.type === 'array' && !Array.isArray(value)) return 'type'
  if (Array.isArray(entry.enum) && !entry.enum.includes(value)) return 'enum'
  if (
    typeof entry.pattern === 'string' &&
    typeof value === 'string' &&
    !new RegExp(entry.pattern).test(value)
  ) {
    return 'pattern'
  }
  return null
}

// The schema default, else the named factory default (same fallback rule
// RESET_PREFERENCES_TO_DEFAULTS uses for the code-level truth).
const repairedPreferenceValue = (key) => {
  const entry = preferenceSchema[key]
  if (entry && typeof entry.default !== 'undefined') return entry.default
  return preferenceDefaults()[key]
}

// C-PREFS-TRUTH: a numeric value beyond its documented bound clamps to the
// bound itself (min/max), preserving the C-49 clamp semantics instead of a
// default reset.
const clampedPreferenceValue = (key, value, reason) => {
  const entry = preferenceSchema[key]
  if (entry && entry.type === 'number' && typeof value === 'number' && Number.isFinite(value)) {
    if (reason === 'min' && typeof entry.minimum === 'number') return entry.minimum
    if (reason === 'max' && typeof entry.maximum === 'number') return entry.maximum
  }
  return repairedPreferenceValue(key)
}
// END_BLOCK_HYDRATION_VALIDATION

export const usePreferencesStore = defineStore('preferences', {
  state: preferenceDefaults,

  getters: {
    getAll: (state) => state
  },

  actions: {
    // C-15 T-M5: query the backend once at boot; failures keep the
    // fail-open desktop defaults (dev shims, older binaries).
    // Guard audit f-008: once the capabilities are installed the guard
    // early-returns the settled answer, so the bootstrap floating fetch
    // and the app shell's awaited second entry share one round-trip. A
    // failed install (rejection or non-object answer) leaves the guard
    // open, so the next caller retries — the C-38 T-003 review tolerance.
    async FETCH_BUILD_MODE() {
      if (!buildModeInstallGuards.has(this)) {
        buildModeInstallGuards.set(
          this,
          (async () => {
            try {
              const { invoke } = await import('@tauri-apps/api/core')
              const capabilities = await invoke('mt_build_mode')
              // C-38 T-003 review: a non-object answer (dev shim, older
              // binary) keeps the defaults too — Settings reads
              // capabilities.* directly.
              if (capabilities && typeof capabilities === 'object') {
                this.buildCapabilities = capabilities
                return true
              }
            } catch {
              // keep defaults
            }
            return false
          })()
        )
      }
      if (!(await buildModeInstallGuards.get(this))) {
        buildModeInstallGuards.delete(this)
      }
    },
    ACCEPT_NATIVE_PREFERENCE_SNAPSHOT(payload, hydrating = false) {
      if (!payload || typeof payload !== 'object' || Array.isArray(payload)) return null
      const latest = nativePreferenceSnapshots.get(this)
      if (!Object.prototype.hasOwnProperty.call(payload, 'preferencesRevision')) {
        return latest ? (hydrating ? latest.preferences : null) : payload
      }
      const { preferencesRevision, preferences } = payload
      if (!Number.isSafeInteger(preferencesRevision) || preferencesRevision < 1 ||
          !preferences || typeof preferences !== 'object' || Array.isArray(preferences)) return null
      if (latest && latest.preferencesRevision >= preferencesRevision) {
        return hydrating ? latest.preferences : null
      }
      nativePreferenceSnapshots.set(this, { preferencesRevision, preferences })
      return preferences
    },

    SET_USER_PREFERENCE(preference) {
      const oldLanguage = this.language

      const prefKeys = preference && typeof preference === 'object' ? Object.keys(preference) : []
      prefKeys.forEach((key) => {
        if (key === 'tabBarVisibility') return
        // C-38 T-004 (IA §5 bug 15): bootstrap.js fills absent URL params
        // with null; a null must never stomp a real default (it used to
        // null-stomp codeFontSize/codeFontFamily/titleBarStyle before the first
        // hydration because only `undefined` was filtered).
        if (
          preference[key] !== null &&
          typeof preference[key] !== 'undefined' &&
          typeof this[key] !== 'undefined'
        ) {
          // C-PREFS-TRUTH (F-007): schema-driven hydration validation —
          // a value failing its documented schema constraints is repaired
          // in memory to the schema default exactly once per key, with a
          // loud marker; valid values, undocumented keys and legacy
          // consumer forms keep the byte-for-byte pass-through.
          const reason = preferenceViolation(key, preference[key])
          if (reason === 'min' || reason === 'max') {
            // Range violations CLAMP to the documented bound — the C-49
            // zoom contract (fontSize 400 → 36, never a default reset).
            this[key] = clampedPreferenceValue(key, preference[key], reason)
            console.log(
              `[PREFERENCES][BLOCK_PREFERENCES_REPAIR] key=${key} raw=${JSON.stringify(preference[key])} reason=${reason}`
            )
          } else if (reason) {
            this[key] = repairedPreferenceValue(key)
            console.log(
              `[PREFERENCES][BLOCK_PREFERENCES_REPAIR] key=${key} raw=${JSON.stringify(preference[key])} reason=${reason}`
            )
          } else {
            this[key] = preference[key]
          }
        }
      })

      // Retain legacy stored values for diagnosis; never silently migrate a default.
      if (preference?.defaultEncoding != null && !getEncodingCapability(preference.defaultEncoding)?.supported) {
        notice.notify({ source:'settings', severity:'error', title:t('fileFormat.title'),
          message:t(getEncodingCapability(preference.defaultEncoding) ? 'fileFormat.errors.unsupported' : 'fileFormat.errors.unknown'),
          dedupKey:'file-format-default-unavailable' })
      }

      // START_BLOCK_AUTO_THEME_ON_BROADCAST
      // Every mt_prefs_set broadcasts the FULL snapshot, whose persisted
      // `theme` is the last manual pick. In Auto that stale value must not
      // win: Auto → Light → Dark → Auto stayed on the dark member because
      // the echo of the followSystemTheme write put `theme` back to ink
      // after app.vue had resolved paper (the follow flag did not change
      // again, so its watcher never re-ran).
      if (this.followSystemTheme) {
        const resolved = resolveAutoTheme(this)
        if (resolved && this.theme !== resolved) {
          this.theme = resolved
        }
      }
      // END_BLOCK_AUTO_THEME_ON_BROADCAST

      // START_BLOCK_BASE_FONT_SIZE_MIRROR
      // C-49: a fontSize arriving from boot hydration or a Settings-window
      // broadcast (payloads that carry no baseFontSize of their own) re-bases
      // "Actual Size" — ⌘+/⌘− steps must never overwrite the user's Settings
      // size. Payloads from post-C-49 profiles carry baseFontSize and apply
      // it verbatim above. Fire-and-forget persist: once written, every
      // later hydration carries the key and the mirror stops firing.
      const incomingFontSize = Number(preference && this.fontSize)
      if (
        preference &&
        preference.baseFontSize === undefined &&
        Number.isFinite(incomingFontSize) &&
        this.baseFontSize !== clampFontSize(incomingFontSize)
      ) {
        this.baseFontSize = clampFontSize(incomingFontSize)
        invoke('mt_prefs_set', { key: 'baseFontSize', value: this.baseFontSize }).catch(() => {})
        console.log(
          `[prefs][zoom][BLOCK_BASE_FONT_SIZE_MIRRORED baseFontSize=${this.baseFontSize}]`
        )
      }
      // END_BLOCK_BASE_FONT_SIZE_MIRROR

      // START_BLOCK_IMAGE_UPLOAD_RETIRED
      // 2026-10-15 (user decision, 0c17da80): image upload (PicGo / CLI
      // script / GitHub) is removed from every edition for now. A stored
      // 'upload' falls back to the default: copy the image next to the
      // document. (C-38 T-004 review: the agent had narrowed this to GitHub
      // only, reversing that decision — restored.)
      if (this.imageInsertAction === 'upload') {
        this.imageInsertAction = 'folder'
      }
      // END_BLOCK_IMAGE_UPLOAD_RETIRED
      // Update i18n language if language preference changed (the corrected
      // store value — C-PREFS-TRUTH: a repaired language must not re-run
      // setLanguage with its raw invalid payload form).
      if (this.language && this.language !== oldLanguage) {
        setLanguage(this.language)
      }
    },
    SEED_TAB_BAR_VISIBILITY(stored, editorBootstrap = false) {
      if (!tabVisibilityRevisions.has(this) && !tabVisibilityBootstrapped.has(this)) {
        this.tabBarVisibility = resolveTabBarPreference(stored)
      }
      if (editorBootstrap) tabVisibilityBootstrapped.add(this)
      return this.tabBarVisibility
    },
    REFRESH_TAB_BAR_VISIBILITY() {
      const pending = tabVisibilityReads.get(this)
      if (pending) {
        pending.generation++
        return pending.result
      }
      const read = { generation: 0, result: null }
      tabVisibilityReads.set(this, read)
      read.result = (async () => {
        try {
          let generation
          do {
            generation = read.generation
            try {
              const stored = await invoke('mt_prefs_get', { key: 'tabBarVisibility' })
              if (generation === read.generation) {
                tabVisibilityRevisions.set(this, (tabVisibilityRevisions.get(this) || 0) + 1)
                this.tabBarVisibility = resolveTabBarPreference(stored)
              }
            } catch (error) {
              console.warn('[prefs][tab-visibility][BLOCK_READ_FAILED]', error)
            }
          } while (generation !== read.generation)
        } finally {
          tabVisibilityReads.delete(this)
        }
      })()
      return read.result
    },
    SET_TAB_BAR_VISIBILITY(value) {
      const previous = tabVisibilityWrites.get(this) || Promise.resolve()
      const operation = previous.then(async () => {
        if (this.tabBarVisibility === value) return
        const revision = tabVisibilityRevisions.get(this)
        try {
          await invoke('mt_prefs_set', { key: 'tabBarVisibility', value })
          const pendingRead = tabVisibilityReads.get(this)
          if (pendingRead) pendingRead.generation++
          if (revision === tabVisibilityRevisions.get(this)) {
            tabVisibilityRevisions.set(this, (revision || 0) + 1)
            this.tabBarVisibility = value
          } else {
            // A read completed during the write. Read again after the
            // commit, even if its cross-window event was lost.
            await this.REFRESH_TAB_BAR_VISIBILITY()
          }
        } catch (error) {
          console.error('[ipc][prefs_set][BLOCK_INVOKE_FAILED key=tabBarVisibility]', error)
          notice.notify({ source: 'settings', severity: 'error',
            title: t('preferences.writeFailure.title'),
            message: t('preferences.writeFailure.body') })
          return false
        }
      })
      tabVisibilityWrites.set(this, operation)
      return operation
    },
    SET_MODE({ type, checked }) {
      this[type] = checked
    },
    TOGGLE_VIEW_MODE(entryName) {
      this[entryName] = !this[entryName]
    },
    /**
     * Pull initial prefs via direct invoke. The cross-window broadcast
     * listener for mt::user-preference is registered ONCE at boot in
     * bootstrap-ipc.js — it stays warm for the app's lifetime and
     * catches all SET_* from other windows, avoiding a listener race.
     *
     * Boot-stomp guard (Windows cold-start regression): a preference the user
     * already changed since mount (e.g. the theme toggle clicked while
     * the first prefs read was still in flight — slow on a cold Windows
     * profile) is NEVER overwritten by the hydration payload, and the
     * SET_SINGLE_PREFERENCE call has already persisted the new value.
     */
    async ASK_FOR_USER_PREFERENCE() {
      // C-LARGE-DOC-WAVE-A T-004: both window kinds (editor via app.vue,
      // Settings via preference.vue) hydrate through this action, so this
      // is the single place to bind the experimental cross-window
      // listeners once per renderer (idempotent, module-scope guard).
      this.LISTEN_EXPERIMENTAL_PROGRESSIVE_MOUNT()
      try {
        const snapshot = await invoke('mt_prefs_get_all', { includeRevision: true })
        const prefs = this.ACCEPT_NATIVE_PREFERENCE_SNAPSHOT(snapshot, true)
        if (prefs && typeof prefs === 'object') {
          const hydrated = { ...prefs }
          for (const key of bootDirtyKeys) {
            delete hydrated[key]
          }
          // C-LARGE-DOC-WAVE-A T-004 (R-4 session-latch): the experimental
          // keys are in-memory only. Strip them from the hydration payload
          // so even a hand-edited prefs.json cannot resurrect the flag (or
          // seed bogus counters) across a relaunch — the toggle always
          // returns to off.
          for (const key of EXPERIMENTAL_SESSION_ONLY_KEYS) {
            delete hydrated[key]
          }
          // START_BLOCK_MIGRATE_RETIRED_THEMES
          // C-41 T-002: this action is the single load point where stored
          // preferences enter the store (both windows hydrate through it),
          // so retired theme ids are rewritten in the payload BEFORE
          // hydration applies them — SET_USER_PREFERENCE and the Auto
          // re-resolution only ever see valid ids. Each changed key is
          // persisted exactly once; the next hydration (this or any other
          // window) finds valid values and writes nothing. Keys protected
          // by the boot-stomp guard above were already deleted from the
          // payload, so a raced user pick is never overwritten.
          const themeChanges = migrateThemePreferences(hydrated)
          // END_BLOCK_MIGRATE_RETIRED_THEMES
          this.SEED_TAB_BAR_VISIBILITY(hydrated.tabBarVisibility)
          this.SET_USER_PREFERENCE(hydrated)
          if (themeChanges.length > 0) {
            try {
              await Promise.all(
                themeChanges.map(({ key, to }) => invoke('mt_prefs_set', { key, value: to }))
              )
              console.log(
                `[prefs][theme-migration][BLOCK_RETIRED_THEMES_MIGRATED ${themeChanges
                  .map((c) => `${c.key}:${c.from}->${c.to}`)
                  .join(' ')}]`
              )
            } catch (e) {
              // In-memory state is already migrated; persistence retries next boot.
              console.error('[prefs][theme-migration][BLOCK_RETIRED_THEMES_MIGRATE_FAILED]', e)
            }
          }
        }
        // Protection covers the boot hydration only — afterwards,
        // cross-window broadcasts (SET_USER_PREFERENCE) must keep
        // applying every key unconditionally.
        bootDirtyKeys.clear()
        // C-38 T-005: flip the never-user-settable line-numbers default
        // once, after every boot hydration source has been applied. This is
        // the single place stored preferences load, so the migration runs
        // in every window that hydrates (editor and Settings alike) and is
        // idempotent through the persisted flag.
        await this.MIGRATE_CODE_BLOCK_LINE_NUMBERS()
        console.log('[ipc][prefs_get_all][BLOCK_INVOKE_OK]')
      } catch (e) {
        console.error('[ipc][prefs_get_all][BLOCK_INVOKE_FAILED]', e)
      }
    },

    // START_BLOCK_WRITE_TRUTH_ROLLBACK
    // C-PREFS-WRITE-TRUTH: the optimistic apply stays instant and the
    // happy path byte-identical, but a rejected mt_prefs_set never
    // becomes truth: the pre-write store value is restored, the language
    // side effect is reverted, the boot-dirty mark is dropped (the honest
    // hydration payload must be able to correct the key again), a loud
    // rollback marker names the key, and exactly one localized notice is
    // surfaced — the raw error stays console-only in the existing
    // BLOCK_INVOKE_FAILED line. No retry and no further persistence
    // attempt: the rollback is a direct state restore, and the watcher
    // replay it triggers is a declarative, idempotent re-assertion of the
    // restored value (a failed write broadcasts nothing cross-window).
    // Guard audit f-003: the restore runs only while the store still
    // holds the value this attempt wrote — a key re-edited while the
    // write was in flight is owned by the later write, so the stale
    // refusal skips the restore and logs the distinct
    // BLOCK_PREFS_WRITE_ROLLBACK_SUPERSEDED marker instead.
    async SET_SINGLE_PREFERENCE({ type, value }) {
      if (type === 'tabBarVisibility') return this.SET_TAB_BAR_VISIBILITY(value)
      if (type === 'defaultEncoding' && !getEncodingCapability(value)?.supported) {
        notice.notify({ source:'settings', severity:'error', title:t('fileFormat.title'),
          message:t(getEncodingCapability(value) ? 'fileFormat.errors.unsupported' : 'fileFormat.errors.unknown') })
        return false
      }

      if (typeof this[type] === 'undefined') {
        if (import.meta.env.DEV) {
          console.warn(`[prefs] SET_SINGLE_PREFERENCE: unknown key "${type}"`)
        }
        return
      }
      const previousValue = this[type]
      // Preserve the current pane until the visibility change commits.
      const commitFirst = type === 'showRecentTab'
      if (!commitFirst) this[type] = value
      bootDirtyKeys.add(type)

      if (type === 'language') {
        setLanguage(value)
      }

      try {
        await invoke('mt_prefs_set', { key: type, value })
        if (commitFirst && this[type] === previousValue) this[type] = value
        console.log(`[ipc][prefs_set][BLOCK_INVOKE_OK key=${type}]`)
      } catch (e) {
        // Guard audit f-003: roll back only while the store still holds
        // the value THIS attempt wrote. A later write owns the slot — its
        // own optimistic apply and boot-dirty mark stand, and restoring
        // this attempt's pre-write value would clobber the user's
        // confirmed re-edit. The failed attempt itself still surfaces the
        // localized notice and answers false.
        if (commitFirst) {
          bootDirtyKeys.delete(type)
        } else if (this[type] === value) {
          this[type] = previousValue
          if (type === 'language') {
            setLanguage(previousValue)
          }
          bootDirtyKeys.delete(type)
          console.error(`[PREFERENCES][BLOCK_PREFS_WRITE_ROLLED_BACK key=${type}]`)
        } else {
          console.error(`[PREFERENCES][BLOCK_PREFS_WRITE_ROLLBACK_SUPERSEDED key=${type}]`)
        }
        console.error(`[ipc][prefs_set][BLOCK_INVOKE_FAILED key=${type}]`, e)
        notice.notify({ source: 'settings', severity: 'error',
          title: t('preferences.writeFailure.title'),
          message: t('preferences.writeFailure.body') })
        return false
      }
    },
    // END_BLOCK_WRITE_TRUTH_ROLLBACK

    async SET_USER_DATA({ type, value }) {
      try {
        await invoke('mt_prefs_set', { key: type, value })
      } catch (e) {
        console.error(`[ipc][prefs_set][BLOCK_INVOKE_FAILED user_data key=${type}]`, e)
      }
    },

    // ─── C-49 unified zoom ────────────────────────────────────────────
    // One zoom for everything: ⌘+/⌘−/⌘0 shortcuts, Ctrl+wheel/pinch (app.vue),
    // and the View-menu commands (view.zoom-in/out/actual-size) all land
    // here. The live fontSize state write applies instantly (editor.vue
    // watch → muya setFont); persistence is debounced. Each applied change
    // emits mt::zoom-level-changed for the transient zoom indicator.

    // START_BLOCK_APPLY_FONT_SIZE
    APPLY_FONT_SIZE(value) {
      const next = clampFontSize(value)
      if (next === this.fontSize) return
      this.fontSize = next
      bus.emit('mt::zoom-level-changed', {
        fontSize: next,
        baseFontSize: clampFontSize(this.baseFontSize)
      })
      if (fontSizePersistTimer) {
        clearTimeout(fontSizePersistTimer)
      }
      fontSizePersistTimer = setTimeout(() => {
        fontSizePersistTimer = null
        this.SET_SINGLE_PREFERENCE({ type: 'fontSize', value: next })
      }, FONT_PERSIST_DEBOUNCE_MS)
    },
    // END_BLOCK_APPLY_FONT_SIZE

    ZOOM_STEP(delta) {
      this.APPLY_FONT_SIZE(this.fontSize + delta)
    },

    // ⌘0 "Actual Size": back to the user's Settings size, never a hard 16.
    ZOOM_ACTUAL_SIZE() {
      this.APPLY_FONT_SIZE(this.baseFontSize)
    },

    // START_BLOCK_MIGRATE_LEGACY_ZOOM
    // One-time retirement of the palette percentage zoom (C-49 R-4): a
    // stored `zoom` ≠ 1 becomes an equivalent fontSize
    // (clamp(round(16 × zoom)), baseFontSize likewise) and zoom resets to
    // 1 so the mt::window-zoom path stays harmless. Called once from
    // pages/app.vue after boot hydration; returns whether a migration ran.
    async MIGRATE_LEGACY_ZOOM() {
      const legacyZoom = Number(this.zoom)
      if (!Number.isFinite(legacyZoom) || legacyZoom === 1) {
        return false
      }
      const migrated = clampFontSize(FONT_SIZE_DEFAULT * legacyZoom)
      this.fontSize = migrated
      this.baseFontSize = migrated
      this.zoom = 1
      try {
        await Promise.all([
          invoke('mt_prefs_set', { key: 'fontSize', value: migrated }),
          invoke('mt_prefs_set', { key: 'baseFontSize', value: migrated }),
          invoke('mt_prefs_set', { key: 'zoom', value: 1 })
        ])
        console.log(
          `[prefs][zoom-migration][BLOCK_LEGACY_ZOOM_MIGRATED zoom=${legacyZoom} fontSize=${migrated}]`
        )
      } catch (e) {
        // In-memory state is already migrated; persistence retries next boot.
        console.error('[prefs][zoom-migration][BLOCK_LEGACY_ZOOM_MIGRATE_FAILED]', e)
      }
      return true
    },
    // END_BLOCK_MIGRATE_LEGACY_ZOOM

    // START_BLOCK_MIGRATE_CODE_LINE_NUMBERS
    // C-38 T-005 (#1648): code-block line numbers come back as an opt-in
    // switch. The pre-C-38 default was true, but muya force-disabled the
    // feature, so a stored true is the old default and was never a real user
    // choice. Flip it to the new default false exactly once and persist the
    // codeBlockLineNumbersMigrated marker; afterwards the stored value is
    // the user's choice and is never touched again. Runs at the end of
    // ASK_FOR_USER_PREFERENCE (the single place stored prefs load) in every
    // hydrating window; the persisted flag makes repeat runs no-ops.
    // Returns whether a stored true was flipped.
    async MIGRATE_CODE_BLOCK_LINE_NUMBERS() {
      if (this.codeBlockLineNumbersMigrated) {
        return false
      }
      const flipped = this.codeBlockLineNumbers === true
      this.codeBlockLineNumbersMigrated = true
      if (flipped) {
        this.codeBlockLineNumbers = false
      }
      try {
        if (flipped) {
          await invoke('mt_prefs_set', { key: 'codeBlockLineNumbers', value: false })
        }
        await invoke('mt_prefs_set', { key: 'codeBlockLineNumbersMigrated', value: true })
        console.log(
          `[prefs][code-line-numbers-migration][BLOCK_CODE_LINE_NUMBERS_MIGRATED flipped=${flipped}]`
        )
      } catch (e) {
        // In-memory state is already migrated; persistence retries next boot
        // (a later user choice persists through the same channel, so the
        // retry can never clobber a durable user preference).
        console.error('[prefs][code-line-numbers-migration][BLOCK_CODE_LINE_NUMBERS_MIGRATE_FAILED]', e)
      }
      return flipped
    },
    // END_BLOCK_MIGRATE_CODE_LINE_NUMBERS

    async SET_IMAGE_FOLDER_PATH(value) {
      if (value === undefined) {
        const { open } = await import('@tauri-apps/plugin-dialog')
        const selected = await open({ directory: true, multiple: false })
        if (selected) {
          this.SET_SINGLE_PREFERENCE({ type: 'imageFolderPath', value: selected })
        }
        return
      }
      this.SET_SINGLE_PREFERENCE({ type: 'imageFolderPath', value })
    },

    async SELECT_DEFAULT_DIRECTORY_TO_OPEN() {
      const { open } = await import('@tauri-apps/plugin-dialog')
      const selected = await open({ directory: true, multiple: false })
      if (selected) {
        this.SET_SINGLE_PREFERENCE({ type: 'defaultDirectoryToOpen', value: selected })
      }
    },

    // Toggle a view option and notify main process to toggle menu item.
    LISTEN_TOGGLE_VIEW() {
      bus.on('view:toggle-view-entry', (entryName) => {
        this.TOGGLE_VIEW_MODE(entryName)
        this.DISPATCH_EDITOR_VIEW_STATE({ [entryName]: this[entryName] })
      })
    },

    // C-45 T-001: while the language preference is 'system', re-resolve
    // the effective UI locale when the webview reports 'languagechange'
    // or the window regains focus, so a system language change applies
    // without a restart. Applies only when the effective locale actually
    // changed, and never persists — the stored preference stays
    // 'system'. The immediate reResolve at bind time also covers a fresh
    // profile whose prefs.json has no language key at all (boot
    // hydration delivers nothing, so setLanguage never ran and the
    // store default 'system' rules).
    LISTEN_SYSTEM_LANGUAGE() {
      // START_BLOCK_SYSTEM_LANGUAGE_BIND
      if (systemLanguageListenersBound) return
      systemLanguageListenersBound = true
      const reResolve = () => {
        if (this.language !== SYSTEM_LANGUAGE) return
        const target = resolveSystemLocale()
        if (target !== getCurrentLanguage()) {
          setLanguage(target)
        }
      }
      window.addEventListener('languagechange', reResolve)
      window.addEventListener('focus', reResolve)
      reResolve()
      // END_BLOCK_SYSTEM_LANGUAGE_BIND
    },

    // ─── C-LARGE-DOC-WAVE-A T-004: experimental progressive mount ──────
    // Local, default-off, session-latched (R-4). None of these actions
    // persist anything: flips and served-opens travel on the content-free
    // mt::experimental-progressive-* events so every open webview follows
    // the same session state without a single mt_prefs_set write.

    // START_BLOCK_SET_EXPERIMENTAL_PROGRESSIVE_MOUNT
    // The Experimental tab switch calls this (NOT SET_SINGLE_PREFERENCE —
    // persistence is forbidden for the experiment). The flip takes effect
    // for documents opened after the flip only; already-open tabs are
    // never remounted (editor.vue reads the flag at open time).
    SET_EXPERIMENTAL_PROGRESSIVE_MOUNT(enabled) {
      const value = enabled === true
      this.experimentalProgressiveMount = value
      // Best-effort fan-out to the other windows (and this one — the
      // listener re-applies the same value idempotently; it never emits,
      // so there is no loop). A failed emit (plain-browser dev shims)
      // leaves this window's in-memory flag correct.
      tauriEmit(EXPERIMENTAL_PROGRESSIVE_MOUNT_EVENT, { enabled: value }).catch(() => {})
    },
    // END_BLOCK_SET_EXPERIMENTAL_PROGRESSIVE_MOUNT

    // START_BLOCK_RECORD_EXPERIMENTAL_MOUNT_SERVED
    // editor.vue calls this from the muya BLOCK_MOUNT_SERVED marker
    // (served: 'progressive' | 'legacy', content-free). The action only
    // emits; every window's LISTEN handler (including this one, via the
    // event echo) increments its own counters exactly once — that keeps
    // the Settings-window counter a live sum over all editor windows
    // without any persisted state.
    RECORD_EXPERIMENTAL_MOUNT_SERVED(served) {
      if (served !== 'progressive' && served !== 'legacy') return
      tauriEmit(EXPERIMENTAL_PROGRESSIVE_SERVED_EVENT, { served }).catch(() => {})
    },
    // END_BLOCK_RECORD_EXPERIMENTAL_MOUNT_SERVED

    // START_BLOCK_LISTEN_EXPERIMENTAL_PROGRESSIVE_MOUNT
    // Idempotent per store instance (WeakSet guard), bound at boot from
    // ASK_FOR_USER_PREFERENCE in every window kind. Handlers only apply
    // in-memory state — they never emit (no echo loop) and never persist.
    LISTEN_EXPERIMENTAL_PROGRESSIVE_MOUNT() {
      if (storesWithExperimentalListeners.has(this)) return
      storesWithExperimentalListeners.add(this)
      tauriListen(EXPERIMENTAL_PROGRESSIVE_MOUNT_EVENT, (event) => {
        this.experimentalProgressiveMount = !!(event && event.payload && event.payload.enabled)
      })
      tauriListen(EXPERIMENTAL_PROGRESSIVE_SERVED_EVENT, (event) => {
        const served = event && event.payload && event.payload.served
        if (served === 'progressive') {
          this.progressiveMountServedProgressiveCount += 1
        } else if (served === 'legacy') {
          this.progressiveMountServedLegacyCount += 1
        }
      })
    },
    // END_BLOCK_LISTEN_EXPERIMENTAL_PROGRESSIVE_MOUNT

    DISPATCH_EDITOR_VIEW_STATE(viewState) {
      // mt::view-layout-changed routes through the v1-compat command
      // mt_view_layout_changed (m_v1_compat.rs) for view-state
      // persistence. Migration to a canonical module is deferred —
      // backend remains alive and functional.
      const { windowId } = window.marktext.env
      window.electron.ipcRenderer.send('mt::view-layout-changed', windowId, viewState)
    },

    // ─── M-021 default-handler (macOS Integration) ────────────────────
    // Three actions wrap the m021_default_handler Tauri commands:
    //   mt_get_default_md_handler   → { isDefault, currentHandler }  (camelCase via serde)
    //   mt_set_default_md_handler   → register Mark for .md
    //   mt_unset_default_md_handler → unregister
    // F-1 status is queried (not persisted in prefs.json); state is
    // refreshed on Settings panel mount and after each set/unset.
    async REFRESH_DEFAULT_MD_HANDLER() {
      try {
        const result = await invoke('mt_get_default_md_handler')
        if (result && typeof result === 'object') {
          this.defaultMdHandler = {
            isDefault: !!result.isDefault,
            currentHandler: result.currentHandler ?? null
          }
          console.debug(
            `[prefs][handler][BLOCK_QUERY_OK isDefault=${this.defaultMdHandler.isDefault}]`
          )
        } else {
          console.warn('[prefs][handler][BLOCK_QUERY_UNEXPECTED_RESULT]', result)
        }
      } catch (e) {
        console.error('[prefs][handler][BLOCK_QUERY_FAILED]', e)
      }
    },

    async _mutateDefaultHandler(cmd, okMsg, failMsg) {
      try {
        await invoke(cmd)
        console.debug(`[prefs][handler][BLOCK_${cmd.replace('mt_', '').toUpperCase()}_OK]`)
        await this.REFRESH_DEFAULT_MD_HANDLER()
        try { notice.notify({ title: 'macOS Integration', type: 'primary', message: okMsg }) } catch (_) {}
      } catch (e) {
        console.error(`[prefs][handler][BLOCK_${cmd.replace('mt_', '').toUpperCase()}_FAILED]`, e)
        try { notice.notify({ title: 'macOS Integration', type: 'error', message: failMsg }) } catch (_) {}
      }
    },

    async SET_DEFAULT_MD_HANDLER() {
      return this._mutateDefaultHandler(
        'mt_set_default_md_handler',
        'Mark is now the default app for .md files',
        'Failed to set Mark as the default app for .md files'
      )
    },

    async UNSET_DEFAULT_MD_HANDLER() {
      return this._mutateDefaultHandler(
        'mt_unset_default_md_handler',
        'Mark is no longer the default app for .md files',
        'Failed to remove Mark as the default app for .md files'
      )
    },

    // START_BLOCK_RESET_PREFERENCES_TO_DEFAULTS
    // C-38 T-004 «Restore all defaults…» (Advanced › Reset, confirmed in
    // an in-app dialog): every user-visible preference returns to the
    // code-level default from the preferenceDefaults factory and is
    // persisted individually (Promise.allSettled so one failed write
    // never aborts the rest; a failed key retries nowhere — the user can
    // re-run the reset). Documents, user data (image folder, uploaders,
    // recent files) and window state are untouched. The language reset
    // re-applies the effective locale ('system' resolves through
    // setLanguage); the theme reset is picked up by the preference.vue
    // theme/Auto watchers.
    async RESET_PREFERENCES_TO_DEFAULTS() {
      const defaults = preferenceDefaults()
      const results = await Promise.allSettled(
        RESETTABLE_PREFERENCE_KEYS.map(async (key) => {
          if (key === 'showRecentTab' || key === 'tabBarVisibility') {
            if (await this.SET_SINGLE_PREFERENCE({ type: key, value: defaults[key] }) === false) {
              throw new Error('The visibility preference was not saved')
            }
            return
          }
          this[key] = defaults[key]
          await invoke('mt_prefs_set', { key, value: defaults[key] })
        })
      )
      const failed = results.filter((r) => r.status === 'rejected').length
      if (this.language !== undefined) {
        try {
          await setLanguage(this.language)
        } catch (e) {
          console.warn('[prefs][reset][BLOCK_RESET_LANGUAGE_FAILED]', e)
        }
      }
      console.log(
        `[prefs][reset][BLOCK_PREFERENCES_RESET keys=${RESETTABLE_PREFERENCE_KEYS.length} failed=${failed}]`
      )
      return failed === 0
    }
    // END_BLOCK_RESET_PREFERENCES_TO_DEFAULTS
  }
})
