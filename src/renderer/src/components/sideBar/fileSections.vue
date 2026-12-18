<template>
  <div v-show="activePane !== 'files'" class="sidebar-sections">
    <!-- START_BLOCK_SECTION_RECENT -->
    <section
      v-show="activePane === 'recent'"
      id="sidebar-pane-recent"
      ref="recentPanel"
      class="sidebar-section"
      data-section="recent"
      role="tabpanel"
      aria-labelledby="sidebar-tab-recent"
      :tabindex="recentGroups.length || recentReadFailed || recentFailure ? undefined : 0"
      :aria-description="t('sideBar.panes.historyDates')"
      @pointerenter="pointerInRecent = true"
      @pointerleave="leaveRecent"
      @focusout="releaseRecentFocus"
    >
      <div class="section-title">
        <h2 tabindex="-1">{{ t('sideBar.tree.recentFiles') }}</h2>
        <button
          v-if="recentGroups.length"
          type="button"
          class="section-action"
          :disabled="recentMutationPending"
          :title="t('sideBar.tree.clearRecent')"
          :aria-label="t('sideBar.tree.clearRecent')"
          @click="runRecentMutation()"
        >
          <chrome-icon name="broom" :size="14" aria-hidden="true" />
        </button>
      </div>
      <div v-if="!recentReadFailed && !recentFailure && recentLoaded && !recentGroups.length" class="section-empty">
        <strong>{{ t('sideBar.panes.historyEmpty') }}</strong>
        <p>{{ t('sideBar.panes.historyEmptyHint') }}</p>
      </div>
      <div v-if="recentGroups.length" class="section-list">
        <div v-for="group in recentGroups" :key="group.day" class="section-day">
          <button
            type="button"
            class="section-day-toggle"
            :aria-expanded="!foldedDays.has(group.day)"
            :aria-controls="`sidebar-recent-day-${group.day}`"
            @click="toggleDay(group.day)"
          >
            <chrome-icon name="chevron-right" :size="12" aria-hidden="true" />
            {{ group.label }}
          </button>
          <div :id="`sidebar-recent-day-${group.day}`" :hidden="foldedDays.has(group.day)">
            <div
              v-for="row in group.rows"
              :key="row.path"
              class="section-file"
              :class="{ missing: isMissing(row.path), current: isCurrent(row.path) }"
              :data-path="row.path"
            >
              <button
                type="button"
                class="section-open"
                :aria-current="isCurrent(row.path) || undefined"
                :aria-disabled="isMissing(row.path) || undefined"
                :aria-label="row.path"
                :aria-description="rowDescription(row)"
                :title="rowTitle(row)"
                @pointerdown="captureRecentPointer($event, row.path, 'open')"
                @click="activateRecent($event, row.path, 'open')"
              >
                <span class="section-file-detail">
                  <span class="section-file-name">{{ row.name }}</span>
                  <span v-if="rowDetail(row)" class="section-subtitle">{{ rowDetail(row) }}</span>
                </span>
                <span v-if="isDirty(row.path)" class="section-dirty" aria-hidden="true" />
                <time v-if="row.time" class="section-time" :datetime="row.dateTime">{{ row.time }}</time>
              </button>
              <button
                type="button"
                class="section-remove"
                :title="t('sideBar.panes.removeHistory', { name: row.name })"
                :aria-label="t('sideBar.panes.removeHistory', { name: row.name })"
                :aria-disabled="recentMutationPending || undefined"
                @pointerdown="captureRecentPointer($event, row.path, 'remove')"
                @click="activateRecent($event, row.path, 'remove')"
              >
                <chrome-icon name="close" :size="13" aria-hidden="true" />
              </button>
            </div>
          </div>
        </div>
      </div>
      <div v-if="recentReadFailed || recentFailure" class="section-message">
        <p role="status">
          {{ t(recentFailure ? 'sideBar.panes.historyWriteFailed' : 'sideBar.panes.historyReadFailed') }}
        </p>
        <button type="button" @click="retryRecent($event.currentTarget)">{{ t('sideBar.panes.retry') }}</button>
      </div>
    </section>
    <!-- END_BLOCK_SECTION_RECENT -->

    <!-- START_BLOCK_SECTION_PINNED -->
    <section
      v-show="activePane === 'pinned'"
      id="sidebar-pane-pinned"
      ref="pinnedPanel"
      class="sidebar-section"
      data-section="pinned"
      data-editor-pin-target="panel"
      :class="{ 'pin-drop-ready': editorPinDrag.eligible, 'pin-drop-over': editorPinDrag.target === 'panel' }"
      role="tabpanel"
      aria-labelledby="sidebar-tab-pinned"
      :tabindex="pinnedRows.length || pinnedStore.pinWriteFailed ? undefined : 0"
      @scroll="dismissPinMenu()"
    >
      <div class="section-title">
        <h2 tabindex="-1">{{ t('sideBar.tree.pinnedFiles') }}</h2>
      </div>
      <div v-if="pinnedStore.pinWriteFailed" class="section-message">
        <p role="status">{{ t('sideBar.pinned.writeFailedTitle') }}</p>
        <button type="button" @click="pinnedStore.RETRY_PIN_MUTATION()">
          {{ t('sideBar.panes.retry') }}
        </button>
      </div>
      <div v-if="!pinnedRows.length" class="section-empty">
        <strong>{{ t('sideBar.panes.noPinnedTitle') }}</strong>
        <p>{{ t(tabStripVisible ? 'sideBar.panes.noPinned' : 'sideBar.panes.noPinnedHidden', { action: t('contextMenu.tabs.pin') }) }}</p>
        <button
          v-if="currentPinTarget"
          ref="pinCurrentButton"
          type="button"
          class="section-pin-current"
          :title="displayPath(currentPinTarget.pathname)"
          @pointerdown="capturePinCurrent"
          @keydown="handlePinCurrentKeydown"
          @click="pinCurrentFile"
        >
          <chrome-icon name="pin-solid" :size="14" aria-hidden="true" />
          <span>{{ t('contextMenu.tabs.pin') }} · {{ currentPinTarget.filename }}</span>
        </button>
      </div>
      <div v-else class="section-list">
        <div
          v-for="row in pinnedRows"
          :key="row.path"
          class="section-file"
          :class="{ missing: isMissing(row.path), current: isCurrent(row.path) }"
          :data-path="row.path"
          draggable="true"
          @dragstart="onDragStart(row.path, $event)"
          @dragend="dragFrom = null"
          @dragover="onDragOver($event)"
          @drop="onDrop(row.path, $event)"
        >
          <span class="section-grip" aria-hidden="true">⠿</span>
          <button
            type="button"
            class="section-open"
            :aria-current="isCurrent(row.path) || undefined"
            :aria-disabled="isMissing(row.path) || undefined"
            :aria-label="row.path"
            :aria-description="rowDescription(row)"
            :title="rowTitle(row)"
            @click="pinnedStore.pinnedFiles.includes(row.path) && openPath(row.path, 'pinned')"
          >
            <span class="section-file-detail">
              <span class="section-file-name">{{ row.name }}</span>
              <span v-if="rowDetail(row)" class="section-subtitle">{{ rowDetail(row) }}</span>
            </span>
            <span v-if="isDirty(row.path)" class="section-dirty" aria-hidden="true" />
          </button>
          <button
            type="button"
            class="section-row-actions"
            aria-haspopup="menu"
            :aria-expanded="pinMenu?.path === row.path"
            :aria-controls="pinMenu?.path === row.path ? 'sidebar-pin-menu' : undefined"
            :aria-label="t('sideBar.panes.rowActions', { name: row.name })"
            :title="t('sideBar.panes.rowActions', { name: row.name })"
            @click="togglePinMenu(row.path, $event.currentTarget)"
          >
            <span aria-hidden="true">⋯</span>
          </button>
        </div>
      </div>
      <div
        v-if="pinMenu"
        :key="pinMenu.id"
        :data-menu-id="pinMenu.id"
        id="sidebar-pin-menu"
        ref="pinMenuElement"
        class="section-pin-menu"
        role="menu"
        :aria-label="pinMenu.trigger.getAttribute('aria-label')"
        :style="pinMenu.style"
        @keydown="handlePinMenuKeys"
      >
        <button
          type="button"
          role="menuitem"
          :disabled="!pinMenu.before"
          @click="usePinMenu('before', $event)"
        >
          <chrome-icon name="arrow-up" :size="14" aria-hidden="true" />
          {{ t('sideBar.panes.moveUp') }}
        </button>
        <button
          type="button"
          role="menuitem"
          :disabled="!pinMenu.after"
          @click="usePinMenu('after', $event)"
        >
          <chrome-icon name="arrow-down" :size="14" aria-hidden="true" />
          {{ t('sideBar.panes.moveDown') }}
        </button>
        <button type="button" role="menuitem" @click="usePinMenu('unpin', $event)">
          <chrome-icon name="close" :size="14" aria-hidden="true" />
          {{ t('sideBar.tree.unpin') }}
        </button>
      </div>
    </section>
    <!-- END_BLOCK_SECTION_PINNED -->
  </div>
</template>

<script setup>
// FILE: src/renderer/src/components/sideBar/fileSections.vue
// VERSION: 1.6.0
// START_MODULE_CONTRACT
//   PURPOSE: Present window-local Recent and Pinned panes over the authoritative dated history and persisted pin order.
//   SCOPE: Local-calendar history groups, guarded Recent snapshots and path actions, Pinned action menu and drag reorder, focus recovery and shared bounded file availability checks.
//   DEPENDS: vue, pinia, store/editor, store/pinned, IPC runtime and listener contract, util/listedDocumentOpen, chromeIcons.js, vue-i18n.
//   LINKS: .grace/changes/archive/C-SIDEBAR-FILES-RECENTS T-030; .grace/graph/runtime.xml M-011; .grace/verification/runtime.xml V-M-011.
//   ROLE: RUNTIME
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   openPath - select a local tab or request a verified native open with its Recent or Pinned row source; a refused open shows a notice.
//   recentGroups - the visible foldable snapshot, separate from the latest dated list.
//   refreshRecent - coalesce invalidations and reject obsolete responses.
//   connectHistory - recover a failed invalidation listener while Recent is visible.
//   activateRecent - validate the captured target against current history before dispatch.
//   runRecentMutation - apply just the successful local change and reconcile on release.
//   visiblePaths / pathsToStat / pumpStats - bound verification of visible rows and missing open documents.
//   restoreRowFocus - focus a surviving row or heading after a focused row disappears.
//   pinnedRows / usePinMenu / onDrop - display stored order and dispatch path-keyed pin intent.
//   nextPinMenuId - bind each rendered menu and its handlers to one opening.
//   onPinMenuEscapeRelease - keep Find from taking focus after Pinned actions closes on Escape.
//   tabStripVisible - use effective editor readiness and document count for the empty Pinned hint.
//   currentPinTarget / capturePinCurrent / pinCurrentFile - capture the eligible current document and pin it from the empty pane.
//   handlePinCurrentKeydown - capture the same current document for keyboard activation.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - C-RECENT-OPEN-ANY-WINDOW: Recent rows open with a verified 'recent' source in any editor window, and a refused Recent or Pinned open shows the file-open notice.
//   - FIX-292-WATCH-RETRY (review B8): retry a failed file-event subscription every second until it succeeds or the pane unmounts.
//   - FIX-292-VERBATIM-PATH-DISPLAY: show Windows paths without the \\?\ verbatim prefix.
//   - C-EDITOR-MULTIWINDOW-REBASED: keep the restored pinned action trigger focused through Escape release.
//   - C-SIDEBAR-FILES-RECENTS T-030: retry a failed history listener while Recent is visible and reconcile missed changes after reconnecting.
//   - C-EDITOR-TAB-STRIP-DEFAULT: use the effective tab strip for the Pinned prompt on Welcome.
//   - C-SIDEBAR-FILES-RECENTS T-030: expire pinned menus with their captured rows and bind actions to one opening.
//   - C-SIDEBAR-FILES-RECENTS T-030: invalidate unfinished availability checks when their paths stop being eligible.
//   - C-SIDEBAR-FILES-RECENTS T-030: run bounded initial availability checks for preloaded pins.
//   - C-SIDEBAR-FILES-RECENTS: recheck missing open documents after watcher invalidation.
//   LAST_CHANGE: v1.5.0 - 2026-12-03 C-SIDEBAR-FILES-RECENTS T-030: grouped, stable Recent history and keyboard and pointer actions for manual pin ordering.
//   v1.4.0 - 2026-12-03 C-SIDEBAR-FILES-RECENTS T-010: independent mounted panes replace persisted collapse sections.
//   v1.3.0 - 2026-10-19 C-67: Clear Recent broom in the Recent header.
//   v1.2.0 - 2026-10-17 C-51 T-013: rows align with the tree text grid, drop file icons and use accent text for the current file.
//   v1.1.0 - 2026-10-16 C-51 T-011: shared sidebar inset for section headers.
//   v1.0.0 - 2026-10-16 C-51 T-002: initial Recent and Pinned sections.
// END_CHANGE_SUMMARY

import { ref, computed, watch, nextTick, onMounted, onUnmounted } from 'vue'
import { storeToRefs } from 'pinia'
import { useI18n } from 'vue-i18n'
import { useMainStore } from '@/store'
import { useEditorStore } from '@/store/editor'
import { usePinnedStore } from '@/store/pinned'
import { useLayoutStore } from '@/store/layout'
import { showEditorTabStrip } from '@/util/editorTabVisibility'
import { displayPath } from '@/util/pathDisplay'
import { captureTabPin, getPinUnavailableReason, pinFile } from '@/contextMenu/tabs/actions'
import { editorPinDrag } from '@/contextMenu/tabs/pinDrag'
import { useIpcListener } from '../../ipc/contract'
import { ipcFs, ipcRecent, WATCH_EVENT_CHANNEL } from '../../ipc/runtime'
import { isMissingPathError } from '../../ipc/runtime/fs'
import { ChromeIcon } from '../icons/chromeIcons.js'
import { openListedDocument } from '@/util/listedDocumentOpen'

const MAX_RECENT_ROWS = 10
const STAT_CONCURRENCY = 4

const props = defineProps({
  activePane: { type: String, required: true }
})

const { t, locale } = useI18n()
const editorStore = useEditorStore()
const pinnedStore = usePinnedStore()
const { showTabBar } = storeToRefs(useLayoutStore())
const { currentFile, tabs } = storeToRefs(editorStore)
const { init } = storeToRefs(useMainStore())
const tabStripVisible = computed(() => showEditorTabStrip({
  ready: init.value,
  documents: tabs.value.length,
  preference: showTabBar.value
}))
const dirtyTabs = computed(() => tabs.value.filter((tab) => tab.pathname && tab.isSaved === false))

const recentPanel = ref(null)
const pinnedPanel = ref(null)
const pinCurrentButton = ref(null)
let pinPress = null
const recentGroups = ref([])
const recentLoaded = ref(false)
const recentReadFailed = ref(false)
const recentFailure = ref(null)
const recentMutationPending = ref(false)
const foldedDays = ref(new Set())
const pinMenuElement = ref(null)
const pinMenu = ref(null)
let nextPinMenuId = 0
const dragFrom = ref(null)
let pointerInRecent = false
let pressed = null
const windowActive = ref(true)
let disposed = false

// START_BLOCK_SECTION_STATE
function rowNames(paths) {
  const names = paths.map((path) => window.path.basename(path))
  const observed = new Set()
  const duplicates = new Set()
  for (const name of names) {
    if (observed.has(name)) duplicates.add(name)
    observed.add(name)
  }
  return paths.map((path, i) => ({
    path,
    name: names[i],
    parent: duplicates.has(names[i]) ? displayPath(window.path.dirname(path)) : ''
  }))
}

function samePath(a, b) {
  return a === b || window.fileUtils?.isSamePathSync?.(a, b)
}

function isCurrent(path) {
  return Boolean(samePath(currentFile.value?.pathname, path))
}

function isDirty(path) {
  return dirtyTabs.value.some((tab) => samePath(tab.pathname, path))
}

function openPath(path, source) {
  if (isMissing(path)) return
  if (pathStatuses.value.get(path) === 'unavailable') {
    checkedStats.delete(path)
    scheduleStats(pathsToStat.value)
  }
  const openedTab = tabs.value.find((tab) => samePath(tab.pathname, path))
  if (openedTab) {
    if (!isCurrent(path)) editorStore.UPDATE_CURRENT_FILE(openedTab)
    return
  }
  void openListedDocument(path, source)
}

function availabilityDescription(path) {
  const status = pathStatuses.value.get(path)
  if (status === 'missing') return t('sideBar.panes.fileMissing')
  if (status === 'unavailable') return t('sideBar.panes.fileUnavailable')
  return ''
}

function rowDetail(row) {
  return [row.parent, availabilityDescription(row.path)].filter(Boolean).join(' · ')
}

function rowDescription(row) {
  return [row.fullDate, isDirty(row.path) && t('openDocuments.unsaved'), availabilityDescription(row.path)]
    .filter(Boolean).join(' · ') || undefined
}

function rowTitle(row) {
  return [displayPath(row.path), rowDescription(row)].filter(Boolean).join('\n')
}

function getVisibleRows(panel) {
  return [...panel.querySelectorAll('.section-file')].filter((row) => !row.closest('[hidden]'))
}

function captureRowFocus(panel) {
  const active = document.activeElement
  if (!panel?.contains(active)) return null
  const row = active.closest('.section-file')
  return {
    active,
    index: getVisibleRows(panel).indexOf(row),
    path: row?.dataset.path,
    control: [...active.classList].find((name) =>
      ['section-open', 'section-remove', 'section-row-actions'].includes(name))
  }
}

async function restoreRowFocus(panel, focus, selector) {
  if (!focus) return
  await nextTick()
  if (!windowActive.value || !panel?.isConnected || props.activePane !== panel.dataset.section) return
  if (document.activeElement !== document.body && document.activeElement !== focus.active) return
  if (focus.active.isConnected && !focus.active.closest('[hidden]')) return
  const rows = getVisibleRows(panel)
  const surviving = rows.find((row) => row.dataset.path === focus.path)
  const successor = rows[Math.min(focus.index, rows.length - 1)]
  const target = (focus.control && surviving?.querySelector(`.${focus.control}`)) ??
    successor?.querySelector(selector) ?? panel.querySelector('h2')
  target?.focus()
}
// END_BLOCK_SECTION_STATE

// START_BLOCK_RECENT_DATES
function localDay(date) {
  return date.getFullYear() * 10000 + (date.getMonth() + 1) * 100 + date.getDate()
}

function localDayLabel(date, today, yesterday, dateFormat) {
  const day = localDay(date)
  if (day === today) return t('sideBar.panes.today')
  if (day === yesterday) return t('sideBar.panes.yesterday')
  return dateFormat.format(date)
}

function datedEntries(list) {
  const unique = new Map()
  for (const entry of list) {
    const { path, promotedAt } = entry ?? {}
    if (typeof path !== 'string' || !path || unique.has(path)) continue
    const date = Number.isFinite(promotedAt) ? new Date(promotedAt) : null
    unique.set(path, Number.isFinite(date?.getTime()) ? date : null)
    if (unique.size === MAX_RECENT_ROWS) break
  }
  return unique
}

function groupRecent(entries) {
  const now = new Date()
  const today = localDay(now)
  now.setDate(now.getDate() - 1)
  const yesterday = localDay(now)
  const dateFormat = new Intl.DateTimeFormat(locale.value, { dateStyle: 'medium' })
  const timestamp = new Intl.DateTimeFormat(locale.value, { dateStyle: 'full', timeStyle: 'short' })
  const timeFormat = new Intl.DateTimeFormat(locale.value, { timeStyle: 'short' })
  const groups = new Map()
  for (const row of rowNames([...entries.keys()])) {
    const date = entries.get(row.path)
    const day = date ? localDay(date) : 'unknown'
    if (!groups.has(day)) {
      const label = date ? localDayLabel(date, today, yesterday, dateFormat) : t('sideBar.panes.unknownDate')
      groups.set(day, { day, label, rows: [] })
    }
    groups.get(day).rows.push({
      ...row,
      time: date ? timeFormat.format(date) : '',
      dateTime: date?.toISOString(),
      fullDate: date ? timestamp.format(date) : ''
    })
  }
  // Within a day, order by absolute instant (newest first): list order and wall-clock order can diverge across a DST change.
  for (const group of groups.values()) {
    group.rows.sort((a, b) => (Date.parse(b.dateTime) || 0) - (Date.parse(a.dateTime) || 0))
  }
  const dayOrder = (day) => day === 'unknown' ? Number.MIN_SAFE_INTEGER : day
  return [...groups.values()].sort((a, b) => dayOrder(b.day) - dayOrder(a.day))
}

let midnightTimer
function scheduleNextDay() {
  clearTimeout(midnightTimer)
  if (props.activePane !== 'recent' || !windowActive.value) return
  const now = new Date()
  const nextDay = new Date(now)
  nextDay.setHours(24, 0, 0, 0)
  midnightTimer = setTimeout(() => {
    refreshRecentDates()
    scheduleNextDay()
  }, nextDay.getTime() - now.getTime())
}

function toggleDay(day) {
  if (foldedDays.value.has(day)) foldedDays.value.delete(day)
  else foldedDays.value.add(day)
}

watch(locale, refreshRecentDates)
// END_BLOCK_RECENT_DATES

// START_BLOCK_RECENT_LIST
let latestRecent = null
let recentVersion = 0
let settledVersion = -1
let recentRead
const rebuildOnEntry = ref(true)
let recentView = 0
let recentPresentationDirty = true

function refreshRecentDates() {
  recentPresentationDirty = true
  applyRecent()
}

function canReadRecent() {
  return !disposed && windowActive.value && props.activePane === 'recent'
}

function applyRecent() {
  if (!canReadRecent() || !latestRecent || settledVersion !== recentVersion) return
  if (!recentPresentationDirty) return
  if (!rebuildOnEntry.value && (pointerInRecent || recentPanel.value?.contains(document.activeElement))) return
  const focus = captureRowFocus(recentPanel.value)
  const groups = groupRecent(latestRecent)
  const present = new Set(groups.map(({ day }) => day))
  foldedDays.value = new Set([...foldedDays.value].filter((day) => present.has(day)))
  recentGroups.value = groups
  recentLoaded.value = true
  rebuildOnEntry.value = false
  recentPresentationDirty = false
  void restoreRowFocus(recentPanel.value, focus, '.section-open')
}

function refreshRecent() {
  if (!canReadRecent() || settledVersion === recentVersion) return recentRead
  if (recentRead) return recentRead

  // Yield before reading so consecutive events share one request. An event
  // during a read invalidates its result and schedules one replacement.
  recentRead = Promise.resolve().then(async () => {
    try {
      await historySubscription
      while (canReadRecent() && settledVersion !== recentVersion) {
        const version = recentVersion
        try {
          const entries = datedEntries(await ipcRecent.listDated())
          if (version !== recentVersion || !canReadRecent()) continue
          latestRecent = entries
          settledVersion = version
          recentReadFailed.value = false
          refreshRecentDates()
        } catch {
          if (version !== recentVersion || !canReadRecent()) continue
          latestRecent = null
          settledVersion = version
          recentReadFailed.value = true
        }
      }
    } finally {
      recentRead = null
    }
  })
  return recentRead
}

function invalidateRecent() {
  recentVersion += 1
  void refreshRecent()
}

function leaveRecent() {
  pointerInRecent = false
  applyRecent()
}

function releaseRecentFocus() {
  queueMicrotask(applyRecent)
}

function captureRecentPointer(event, path, action) {
  pressed = event.button === 0 && event.isPrimary !== false ? { path, action, view: recentView } : null
}

async function activateRecent(event, path, action) {
  if (event.detail > 0 && (pressed?.path !== path || pressed.action !== action || pressed.view !== recentView)) {
    pressed = null
    return
  }
  pressed = null
  const view = recentView
  if (!canReadRecent() || recentMutationPending.value) return
  // A native change notification may still be in transit from the other
  // window. Validate against a read started after this activation.
  invalidateRecent()
  await refreshRecent()
  if (view !== recentView || !canReadRecent() || settledVersion !== recentVersion || recentMutationPending.value) return
  if (!latestRecent?.has(path)) {
    if (!recentReadFailed.value && recentFailure.value?.path === path) recentFailure.value = null
    return
  }
  if (action === 'open') openPath(path, 'recent')
  else await runRecentMutation(path)
}

async function runRecentMutation(path = null) {
  if (!canReadRecent() || recentMutationPending.value) return
  const view = recentView
  const panel = recentPanel.value
  const focus = captureRowFocus(panel)
  recentMutationPending.value = true
  recentFailure.value = null
  try {
    if (path === null) await ipcRecent.clear()
    else if ((await ipcRecent.remove(path)) === null) return
    if (view === recentView && canReadRecent()) {
      recentGroups.value = path === null ? [] : recentGroups.value
        .map((group) => ({ ...group, rows: group.rows.filter((row) => row.path !== path) }))
        .filter((group) => group.rows.length)
      // The heading is the fallback when the clear button disappears.
      void restoreRowFocus(panel, focus, '.section-open')
    }
  } catch {
    recentFailure.value = { path }
  } finally {
    recentMutationPending.value = false
    invalidateRecent()
  }
}

async function retryRecent(trigger) {
  const restoreFocus = document.activeElement === trigger
  if (recentFailure.value) {
    const { path } = recentFailure.value
    if (path === null) await runRecentMutation()
    else await activateRecent({ detail: 0 }, path, 'remove')
  } else {
    invalidateRecent()
    await refreshRecent()
  }
  await nextTick()
  if (restoreFocus && !trigger.isConnected && canReadRecent() && document.activeElement === document.body) {
    recentPanel.value?.querySelector('h2')?.focus()
  }
  applyRecent()
}
// END_BLOCK_RECENT_LIST

// START_BLOCK_MISSING_DETECTION
const pathStatuses = ref(new Map())
let runningStats = 0
const queuedStats = new Map()
const checkedStats = new Map()
const pinnedRows = computed(() => rowNames(pinnedStore.pinnedFiles))
const currentPinTarget = computed(() => {
  const tab = currentFile.value
  if (pinnedRows.value.length || !tab?.id || getPinUnavailableReason(tab.pathname)) return null
  return tab
})

function capturePinCurrent() {
  if (!currentPinTarget.value) return
  pinPress = { capture: captureTabPin(currentPinTarget.value), valid: true }
}

function handlePinCurrentKeydown(event) {
  if (!event.repeat && ['Enter', ' '].includes(event.key)) capturePinCurrent()
}

function pinCurrentFile() {
  const target = currentPinTarget.value
  const pressed = pinPress
  pinPress = null
  if (!target || (pressed && !pressed.valid)) return
  return pinFile(pressed?.capture ?? captureTabPin(target), true)
}

watch(
  () => [currentPinTarget.value?.id, currentPinTarget.value?.pathname],
  () => {
    if (pinPress) pinPress.valid = false
  },
  { flush: 'sync' }
)

watch(currentPinTarget, async (target, former) => {
  if (target || !former || document.activeElement !== pinCurrentButton.value) return
  const previousPath = former.pathname
  await nextTick()
  const panel = pinnedPanel.value
  if (currentPinTarget.value || !panel?.isConnected || !windowActive.value ||
      props.activePane !== 'pinned' || document.activeElement !== document.body) return
  const rows = getVisibleRows(panel)
  const next = rows.find((row) => row.dataset.path === previousPath) ?? rows[0]
  const focus = next?.querySelector('.section-open') ?? panel.querySelector('h2')
  focus?.focus({ preventScroll: true })
})

const visiblePaths = computed(() => {
  if (!windowActive.value) return new Set()
  if (props.activePane === 'pinned') return new Set(pinnedStore.pinnedFiles)
  if (props.activePane !== 'recent' || rebuildOnEntry.value) return new Set()
  return new Set(recentGroups.value.flatMap((group) =>
    foldedDays.value.has(group.day) ? [] : group.rows.map(({ path }) => path)
  ))
})

const pathsToStat = computed(() => {
  if (!windowActive.value) return visiblePaths.value
  const paths = new Set(visiblePaths.value)
  for (const { pathname } of tabs.value) {
    if (pinnedStore.isKnownMissing(pathname)) paths.add(pathname)
  }
  return paths
})

function isMissing(path) {
  return pathStatuses.value.get(path) === 'missing'
}

async function statPath(path) {
  try {
    const stat = await ipcFs.stat(path)
    return stat?.isFile === false ? 'missing' : 'present'
  } catch (error) {
    return isMissingPathError(error) ? 'missing' : 'unavailable'
  }
}

function pumpStats() {
  while (!disposed && windowActive.value && runningStats < STAT_CONCURRENCY && queuedStats.size) {
    const [path, job] = queuedStats.entries().next().value
    queuedStats.delete(path)
    if (!pathsToStat.value.has(path)) {
      checkedStats.delete(path)
      continue
    }
    runningStats += 1
    const isCurrent = () => !disposed && checkedStats.get(path) === job && pathsToStat.value.has(path)
    void pinnedStore.CHECK_PATH_AVAILABILITY(path, statPath, isCurrent).then((status) => {
      if (checkedStats.get(path) === job) {
        if (status && pathsToStat.value.has(path)) {
          job.settled = true
          if (visiblePaths.value.has(path)) pathStatuses.value.set(path, status)
        } else {
          checkedStats.delete(path)
        }
      }
      runningStats -= 1
      pumpStats()
    })
  }
}

function scheduleStats(paths) {
  // Keep confirmed results cached. An unfinished check loses ownership
  // when its path stops being eligible, even if it becomes eligible again
  // before the underlying IPC request settles and frees its slot.
  for (const [path, job] of checkedStats) {
    if (job.settled || paths.has(path)) continue
    queuedStats.delete(path)
    checkedStats.delete(path)
  }
  for (const path of paths) {
    if (checkedStats.has(path)) continue
    const job = { settled: false }
    checkedStats.set(path, job)
    queuedStats.set(path, job)
  }
  pumpStats()
}

function resetStats() {
  queuedStats.clear()
  checkedStats.clear()
  pathStatuses.value.clear()
}

function onFileChanged({ kind, paths }) {
  if (!Array.isArray(paths) || !['create', 'modify', 'remove', 'any'].includes(kind)) return
  for (const path of paths) {
    checkedStats.delete(path)
    queuedStats.delete(path)
    if (kind === 'remove') {
      if (visiblePaths.value.has(path)) pathStatuses.value.set(path, 'missing')
    } else if (pathStatuses.value.get(path) !== 'missing') {
      pathStatuses.value.delete(path)
    }
    if (kind === 'remove' && (visiblePaths.value.has(path) || pinnedStore.isPinned(path) ||
        pinnedStore.isKnownMissing(path) || tabs.value.some((tab) => tab.pathname === path))) {
      pinnedStore.SET_PATH_AVAILABILITY(path, 'missing')
    }
  }
  scheduleStats(pathsToStat.value)
}

watch(pathsToStat, scheduleStats)
// END_BLOCK_MISSING_DETECTION

// START_BLOCK_PINNED_LIST
watch(() => pinnedStore.pinnedFiles.slice(), (paths) => {
  if (props.activePane !== 'pinned') return
  const focus = captureRowFocus(pinnedPanel.value)
  const menu = pinMenu.value
  if (menu && [menu.path, menu.before, menu.after].some((path) => path && !paths.includes(path))) {
    const focusWasInMenu = pinMenuElement.value?.contains(document.activeElement)
    dismissPinMenu(focusWasInMenu)
    const target = focusWasInMenu ? captureRowFocus(pinnedPanel.value) : focus
    void restoreRowFocus(pinnedPanel.value, target, '.section-row-actions')
    return
  }
  void restoreRowFocus(pinnedPanel.value, focus, '.section-row-actions')
})

async function togglePinMenu(path, trigger) {
  if (pinMenu.value?.path === path) return dismissPinMenu(true)
  const index = pinnedStore.pinnedFiles.indexOf(path)
  if (index < 0) return
  const rect = trigger.getBoundingClientRect()
  const id = ++nextPinMenuId
  pinMenu.value = {
    id,
    path,
    trigger,
    before: pinnedStore.pinnedFiles[index - 1],
    after: pinnedStore.pinnedFiles[index + 1],
    style: { right: `${Math.max(4, window.innerWidth - rect.right)}px` }
  }
  await nextTick()
  const menu = pinMenuElement.value
  if (pinMenu.value?.id !== id || !menu) return
  const height = menu.offsetHeight
  menu.style.top = `${Math.max(4, rect.bottom + height < window.innerHeight ? rect.bottom : rect.top - height)}px`
  menu.querySelector('button:not(:disabled)')?.focus({ preventScroll: true })
}

function dismissPinMenu(restoreFocus = false) {
  const menu = pinMenu.value
  pinMenu.value = null
  if (restoreFocus) menu?.trigger.focus({ preventScroll: true })
}

function usePinMenu(action, event) {
  const menu = pinMenu.value
  if (!menu || event.currentTarget.closest('.section-pin-menu')?.dataset.menuId !== String(menu.id)) return
  const { path, [action]: destination } = menu
  dismissPinMenu(true)
  if (!pinnedStore.isPinned(path)) return
  if (action === 'unpin') return pinnedStore.UNPIN_FILE(path)
  if (pinnedStore.isPinned(destination)) return pinnedStore.MOVE_PINNED_BY_PATH({ path, destination, position: action })
}

function clearPinMenuEscapeRelease() {
  window.removeEventListener('keyup', onPinMenuEscapeRelease, true)
}

function onPinMenuEscapeRelease(event) {
  if (event.key !== 'Escape') return
  // Find handles Escape on keyup and otherwise takes focus back into the editor.
  event.stopPropagation()
  clearPinMenuEscapeRelease()
}

function handlePinMenuKeys(event) {
  if (event.key === 'Escape' || event.key === 'Tab') {
    if (event.key === 'Escape') {
      window.addEventListener('keyup', onPinMenuEscapeRelease, true)
      event.preventDefault()
      event.stopPropagation()
    }
    dismissPinMenu(true)
    return
  }
  const buttons = [...event.currentTarget.querySelectorAll('button:not(:disabled)')]
  const index = buttons.indexOf(document.activeElement)
  const last = buttons.length - 1
  const target = { ArrowUp: (index + last) % buttons.length, ArrowDown: (index + 1) % buttons.length, Home: 0, End: last }[event.key]
  if (target === undefined) return
  event.preventDefault()
  buttons[target]?.focus()
}
// END_BLOCK_PINNED_LIST

// START_BLOCK_DRAG_REORDER
function onDragStart(path, event) {
  if (event.target.closest('.section-row-actions')) {
    event.preventDefault()
    return
  }
  clearGestures()
  dismissPinMenu()
  dragFrom.value = path
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = 'move'
    event.dataTransfer.setData('text/plain', 'mark-pinned-row')
  }
}

function onDragOver(event) {
  if (!dragFrom.value) return
  event.preventDefault()
  if (event.dataTransfer) event.dataTransfer.dropEffect = 'move'
}

function onDrop(destination, event) {
  const path = dragFrom.value
  dragFrom.value = null
  if (!path) return
  event.preventDefault()
  event.stopPropagation()
  if (path === destination) return
  const rect = event.currentTarget.getBoundingClientRect()
  const position = event.clientY < rect.top + rect.height / 2 ? 'before' : 'after'
  return pinnedStore.MOVE_PINNED_BY_PATH({ path, destination, position })
}
// END_BLOCK_DRAG_REORDER

// START_BLOCK_PANE_LIFECYCLE
function clearGestures() {
  if (pinPress) pinPress.valid = false
  pressed = null
  dragFrom.value = null
}

function onGlobalPointerDown(event) {
  pinPress = null
  pressed = null
  const menu = pinMenu.value
  if (menu && !menu.trigger.contains(event.target) && !pinMenuElement.value?.contains(event.target)) {
    dismissPinMenu()
  }
}

function onWindowBlur() {
  clearPinMenuEscapeRelease()
  windowActive.value = false
  updateHistoryRetry()
  scheduleStats(pathsToStat.value)
  clearGestures()
  dismissPinMenu()
  pointerInRecent = false
  recentView += 1
  clearTimeout(midnightTimer)
  if (props.activePane === 'recent') rebuildOnEntry.value = true
  recentVersion += 1
}

function onWindowFocus() {
  windowActive.value = true
  if (props.activePane === 'recent') {
    invalidateRecent()
    updateHistoryRetry()
    scheduleNextDay()
  }
  scheduleStats(pathsToStat.value)
}

const ipcDisposers = []
let historyListening = false
let historyConnecting = false
let historyRetryTimer
let watchRetryTimer
const historySubscription = connectHistory()
void connectWatch()

// A failed watch subscription is retried so file events resume without a remount.
async function connectWatch() {
  if (await subscribe(WATCH_EVENT_CHANNEL, onFileChanged) || disposed) return
  watchRetryTimer = setTimeout(() => void connectWatch(), 1000)
}

function updateHistoryRetry() {
  clearTimeout(historyRetryTimer)
  if (!historyListening && !historyConnecting && canReadRecent()) {
    historyRetryTimer = setTimeout(() => void connectHistory(true), 1000)
  }
}

async function connectHistory(reconnecting = false) {
  historyConnecting = true
  historyListening = await subscribe('mt::recent::changed', invalidateRecent)
  historyConnecting = false
  if (historyListening && reconnecting && canReadRecent()) invalidateRecent()
  updateHistoryRetry()
}

watch(() => props.activePane, (pane) => {
  clearGestures()
  dismissPinMenu()
  pointerInRecent = false
  recentView += 1
  resetStats()
  recentVersion += 1
  rebuildOnEntry.value = true
  if (pane === 'recent') void refreshRecent()
  updateHistoryRetry()
  scheduleNextDay()
}, { immediate: true, flush: 'sync' })

const windowListeners = [
  ['blur', onWindowBlur],
  ['focus', onWindowFocus],
  ['pointerdown', onGlobalPointerDown, true],
  ['pointercancel', clearGestures],
  ['keydown', (event) => { if (event.key === 'Escape') clearGestures() }],
  ['resize', () => dismissPinMenu(true)]
]

async function subscribe(channel, handler) {
  try {
    const dispose = await useIpcListener(channel, handler, { manual: true })
    if (disposed) dispose()
    else ipcDisposers.push(dispose)
    return true
  } catch {
    return false
  }
}

onMounted(() => {
  for (const args of windowListeners) window.addEventListener(...args)
  scheduleStats(visiblePaths.value)
})

onUnmounted(() => {
  clearPinMenuEscapeRelease()
  disposed = true
  clearTimeout(historyRetryTimer)
  clearTimeout(watchRetryTimer)
  clearTimeout(midnightTimer)
  resetStats()
  for (const args of windowListeners) window.removeEventListener(...args)
  for (const dispose of ipcDisposers) dispose()
})
// END_BLOCK_PANE_LIFECYCLE
</script>

<style scoped>
.sidebar-sections {
  flex: 1;
  min-height: 0;
  display: flex;
  font-size: 13px;
  color: var(--sideBarColor);
}

.sidebar-section {
  position: relative;
  flex: 1;
  min-width: 0;
  overflow: auto;
  padding: 0 6px 6px;
}

.section-title {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 4px;
  min-height: 34px;
  padding-inline: 6px 2px;
  user-select: none;
}

.section-title h2 {
  min-width: 0;
  margin: 0;
  font: inherit;
  font-weight: 600;
  overflow-wrap: anywhere;
}

.section-empty,
.section-message {
  margin: 12px 6px;
  line-height: 1.5;
}

.section-empty p,
.section-message p {
  margin: 4px 0;
}

.section-day + .section-day {
  margin-top: 10px;
}

.sidebar-section button {
  font: inherit;
  color: inherit;
  border: 0;
  background: transparent;
  border-radius: 4px;
  cursor: pointer;
}

.sidebar-section button:focus-visible,
.section-title h2:focus-visible {
  outline: 2px solid var(--chromeAccent);
  outline-offset: -2px;
}

.sidebar-section button:hover:not(:disabled):not(.section-open) {
  background: var(--sideBarItemHoverBgColor);
}

.sidebar-section button:disabled,
.sidebar-section button[aria-disabled='true'] {
  cursor: default;
}

.section-action,
.section-remove,
.section-row-actions {
  flex: none;
  display: grid;
  place-items: center;
  width: 24px;
  min-height: 24px;
  padding: 0;
}

.section-action {
  width: 28px;
  min-height: 28px;
}

.section-file {
  display: flex;
  align-items: center;
  min-height: 44px;
  padding-inline: 4px 2px;
  font-weight: 400;
  border-radius: 4px;
}

.section-file:hover {
  background: var(--sideBarItemHoverBgColor);
}

.section-file.current {
  background: var(--chromeAccentSoft);
  box-shadow: inset 2px 0 var(--chromeAccent);
}

.section-file.missing .section-file-name {
  text-decoration: line-through;
}

.section-open {
  flex: 1;
  min-width: 0;
  min-height: 32px;
  padding: 4px;
  display: flex;
  gap: 6px;
  align-items: center;
  text-align: start;
}

.section-file-detail {
  display: block;
  flex: 1;
  min-width: 0;
}

.section-file-name,
.section-subtitle {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.section-subtitle,
.section-time {
  font-size: 11px;
}

.section-pin-current {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 28px;
  max-width: 100%;
  text-align: start;
}

.section-pin-current span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.section-pin-current svg {
  flex: none;
}

.section-dirty {
  flex: 0 0 6px;
  height: 6px;
  border-radius: 50%;
  background: currentColor;
}

.section-time {
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}

.section-day-toggle {
  display: flex;
  width: 100%;
  align-items: center;
  gap: 6px;
  min-height: 28px;
  padding: 2px 5px;
  text-align: start;
}

.section-day-toggle[aria-expanded='true'] svg {
  transform: rotate(90deg);
}

.section-grip {
  flex: none;
  cursor: grab;
  padding-inline-start: 2px;
}

.section-row-actions span {
  font-size: 17px;
  line-height: 1;
}

.pin-drop-ready {
  outline: 1px dashed var(--chromeAccent);
  outline-offset: -2px;
}

.pin-drop-over {
  outline: 2px solid var(--chromeAccent);
}

.section-pin-menu {
  position: fixed;
  z-index: 10;
  display: grid;
  width: max-content;
  max-width: calc(100vw - 8px);
  max-height: calc(100vh - 8px);
  overflow: auto;
  padding: 4px;
  color: var(--floatFontColor);
  background: var(--floatBgColor);
  border: 1px solid var(--floatBorderColor);
  border-radius: 6px;
  box-shadow: 0 4px 12px var(--floatShadow);
}

.section-pin-menu button {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 28px;
  padding: 4px 8px;
  text-align: start;
}

.section-pin-menu button:disabled {
  opacity: 0.5;
}

.section-message button {
  min-height: 24px;
  text-decoration: underline;
}
</style>
