<template>
  <div ref="strip" class="editor-tabs">
    <div ref="tabContainer" class="scrollable-tabs">
      <ul
        ref="tabDropContainer"
        class="tabs-container"
        @pointerdown.capture="onTabPointerDown"
        @click.capture="suppressClickFromDrag"
      >
        <li
          v-for="file of tabs"
          :key="file.id"
          :title="displayPath(file.pathname)"
          :class="{ active: currentFile.id === file.id, unsaved: !file.isSaved }"
          :data-id="file.id"
          :aria-current="currentFile.id === file.id ? 'true' : undefined"
          :aria-description="pinnedStore.isPinned(file.pathname) ? t('sideBar.tree.pinned') : undefined"
          tabindex="0"
          @keydown="handleTabKeydown($event, file)"
          @click.stop="selectFile(file)"
          @click.middle="closeTab(file.id)"
          @contextmenu.prevent="handleContextMenu($event, file)"
        >
          <!-- C-40 T-004: lock badge — only an explicit lock (View ›
               Lock Document / tab menu). The Finder/CLI reading view
               shows no badge: it ends with the first click, and a badge
               on every externally opened tab read as «all locked». -->
          <chrome-icon
            v-if="file.locked"
            name="lock"
            :size="11"
            class="tab-lock-badge"
            :title="t('tabs.lockedTitle')"
          ></chrome-icon>
          <chrome-icon
            v-if="pinnedStore.isPinned(file.pathname)"
            name="pin-solid"
            :size="11"
            class="tab-lock-badge"
            :title="t('sideBar.tree.pinned')"
            aria-hidden="true"
          />
          <span>{{ file.filename }}</span>
          <!-- C-MULTI-SOURCE-WORKSPACE: duplicate-filename disambiguation —
               a dimmed owning-root (or parent-directory) suffix appears
               only while another open tab shares this filename; the full
               pathname stays in the li title tooltip. -->
          <span v-if="duplicateSuffix(file)" class="tab-owner-suffix">{{
            duplicateSuffix(file)
          }}</span>
          <!-- C-38 T-006: close glyph + unsaved marker drawn from the
               chromeIcons set; the CSS below keeps the old swap logic
               (unsaved non-active tabs show the dot, hover/active show
               the X). -->
          <chrome-icon
            name="close"
            :size="12"
            class="close-icon"
            aria-hidden="true"
            @click.stop="removeFileInTab(file)"
          ></chrome-icon>
          <chrome-icon
            name="dot"
            :size="8"
            class="unsaved-dot"
            aria-hidden="true"
          ></chrome-icon>
        </li>
      </ul>
    </div>
    <button
      v-if="tabsOverflow"
      ref="overflowButton"
      type="button"
      class="open-documents-toggle"
      tabindex="0"
      :aria-label="t('menu.view.openDocuments')"
      :title="t('menu.view.openDocuments')"
      :aria-expanded="openDocuments"
      aria-haspopup="dialog"
      aria-controls="editor-open-documents"
      @click.stop="bus.emit('mt::toggle-open-documents', $event.currentTarget)"
    >
      <chrome-icon name="documents" :size="16" aria-hidden="true" />
    </button>
    <!-- C-FIX-009-RECENTLY-CLOSED: the count-badged recovery button sits
         left of the + (owner mockup); the popover reopens one entry or
         all, and clears. Rendered only while the history is non-empty. -->
    <div
      v-if="recentlyClosedCount > 0"
      ref="recentlyClosedToggleRef"
      class="recently-closed-toggle strip-action"
      :class="{ open: recentlyClosedOpen }"
      role="button"
      tabindex="0"
      :aria-expanded="recentlyClosedOpen ? 'true' : 'false'"
      aria-haspopup="dialog"
      :aria-label="t('recent.recentlyClosed.buttonLabel', { count: recentlyClosedCount })"
      :title="t('recent.recentlyClosed.buttonLabel', { count: recentlyClosedCount })"
      @click.stop="toggleRecentlyClosed"
      @keydown.enter.prevent="toggleRecentlyClosed"
    >
      <chrome-icon name="reopen" :size="16" aria-hidden="true"></chrome-icon>
      <span class="recently-closed-badge" aria-hidden="true">{{ recentlyClosedCount }}</span>
    </div>
    <teleport v-if="recentlyClosedOpen" to="body">
      <div
        class="recently-closed-popover"
        role="dialog"
        :aria-label="t('recent.recentlyClosed.title')"
        :style="recentlyClosedPopoverStyle"
      >
        <div class="rc-header">
          <span class="rc-title">{{ t('recent.recentlyClosed.title') }}</span>
          <button type="button" class="rc-clear" @click.stop="clearRecentlyClosed">
            {{ t('recent.recentlyClosed.clear') }}
          </button>
        </div>
        <ul class="rc-list">
          <li v-for="entry in recentlyClosedEntries" :key="entry.pathname" class="rc-row">
            <button
              type="button"
              class="rc-row-button"
              :title="displayPath(entry.pathname)"
              @click.stop="reopenRecentlyClosedEntry(entry)"
            >
              <span class="rc-name">{{ entry.filename }}</span>
              <span class="rc-meta">
                {{ entry.root ? rootLabel(entry.root) + ' · ' : '' }}{{ relativeTime(entry.closedAt) }}
              </span>
            </button>
          </li>
        </ul>
        <button type="button" class="rc-reopen-all" @click.stop="reopenAllRecentlyClosed">
          {{ t('recent.recentlyClosed.reopenAll', { count: recentlyClosedCount }) }}
        </button>
      </div>
    </teleport>
    <button
      type="button"
      class="new-file strip-action"
      :aria-label="t('menu.file.newTab')"
      :title="t('menu.file.newTab')"
      @click.stop="newFile()"
    >
      <chrome-icon name="plus" :size="16" aria-hidden="true"></chrome-icon>
    </button>
  </div>
</template>

<script setup>
// FILE: src/renderer/src/components/editorWithTabs/tabs.vue
// VERSION: 1.7.0
// START_CHANGE_SUMMARY
//   - C-EDITOR-TAB-STRIP-DEFAULT T-040: ignore the release click of a cancelled tab drag until a fresh primary press.
//   - C-EDITOR-TAB-STRIP-DEFAULT T-040: restore focus if keyed projection moves the focused tab.
//   - C-EDITOR-TAB-STRIP-DEFAULT: cancel rendered copy when its captured document is no longer current.
//   - 2026-12-04 C-EDITOR-TAB-STRIP-DEFAULT T-040: render committed pins first and constrain reorder to their canonical group.
//   - 2026-12-04 C-EDITOR-TAB-STRIP-DEFAULT T-030: expose the persistent, named New Tab button to pointer and keyboard.
//   - 2026-12-03 C-SIDEBAR-FILES-RECENTS T-040: measure the intrinsic tab
//     track and expose the stationary Open documents control on overflow.
//   - 2026-10-22 v1.8.0: C-MULTI-SOURCE-WORKSPACE — duplicate-filename
//     disambiguation: while two or more open tabs share a filename, each
//     label gains a dimmed suffix naming the owning workspace root (or
//     the parent directory for rootless files); the full pathname stays
//     in the tooltip. No suffix when the filename is unique.
//   - 2026-10-21 v1.7.0: C-FIX-009-RECENTLY-CLOSED — a count-badged
//     recovery button renders left of the + while the closed-tab
//     history is non-empty; its popover (teleported past the strip's
//     overflow clip, float tokens) lists entries with root · relative
//     time, reopens one on row click, offers Reopen all N and Clear,
//     and closes on Escape / outside mousedown.
//   - 2026-10-16 v1.5.0: C-51 T-002 — the tab context menu gains
//     Pin/Unpin: TABS::pin-file resolves the tab pathname and toggles
//     the persisted Pinned sidebar list (store/pinned); untitled tabs
//     are a no-op.
//   - 2026-10-18 v1.6.0: the lock badge marks an explicit lock only
//     (tab.locked); the Finder/CLI reading view (previewMode) shows no
//     badge — every externally opened tab used to look locked.
//   - 2026-10-15 v1.4.0: C-38 T-006 N4 b/d — the close glyph, the
//     unsaved marker dot and the new-tab plus render from the drawn
//     chromeIcons set (the iconfont sprite is gone); the active-tab
//     marker follows the system accent instead of the theme green.
//   - 2026-10-15 v1.3.0: C-40 T-004 — a tab in the read-only mode
//     (locked via View › Lock Document, or Finder-opened reading view)
//     carries a lock badge (chromeIcons 'lock', 11 px) before its
//     filename; the badge stays visible at rest. The tab context menu
//     gains Lock/Unlock, Split View and the copy-document flavors
//     (Markdown exact per tab; HTML/structured activate the tab and
//     reuse the editor pipeline).
//   - 2026-09-16 v1.1.0: auto-scroll the strip so the active tab is always visible (C-6) — activation via cycling, sidebar, close-to-neighbor, restore, or reorder no longer leaves the active tab off-screen.
//   - 2026-09-16 v1.2.0: ResizeObserver on the strip re-reveals the active tab after container resize (C-7).
//   - 2026-12-03 C-SIDEBAR-FILES-RECENTS T-050: Dragula gestures can complete as a local pin or an editor tab reorder.
// END_CHANGE_SUMMARY
import { ref, computed, watch, nextTick, onMounted, onBeforeUnmount, toRaw } from 'vue'
import { useEditorStore } from '@/store/editor'
import { findOwningRoot, useProjectStore } from '@/store/project'
import { useLayoutStore } from '@/store/layout'
import { usePinnedStore } from '@/store/pinned'
import { useRecentlyClosedStore } from '@/store/recentlyClosed'
import { storeToRefs } from 'pinia'
import { useI18n } from 'vue-i18n'
import autoScroll from 'dom-autoscroller'
import dragula from 'dragula'
import { showContextMenu } from '../../contextMenu/tabs'
import { createEditorPinDrag } from '../../contextMenu/tabs/pinDrag'
import { computeActiveTabScroll } from '@/util/tabsScroll'
import { documentOwner } from '@/util/documentSnapshot'
import { formatRelativeTime } from '@/util/relativeTime'
import { displayPath, pathBasename, shortenMiddle } from '@/util/pathDisplay'
import { ChromeIcon } from '../icons/chromeIcons.js'
import bus from '../../bus'

const { t } = useI18n()

defineProps({
  openDocuments: Boolean
})

const editorStore = useEditorStore()
const layoutStore = useLayoutStore()
const recentlyClosedStore = useRecentlyClosedStore()

const pinnedStore = usePinnedStore()
const { currentFile, displayedTabs: tabs } = storeToRefs(editorStore)

const strip = ref(null)
const overflowButton = ref(null)
const tabsOverflow = ref(false)
const tabContainer = ref(null)
const tabDropContainer = ref(null)
let autoScroller = null
let drake = null
let dragSource = null
let dragDestination = null
let stopDragValidation
let suppressDragClick = false
let userScrolledPastActive = false
const pinDrag = createEditorPinDrag(() => layoutStore.showSideBar)

// Computed properties

// START_BLOCK_DUPLICATE_SUFFIX
// C-MULTI-SOURCE-WORKSPACE: when two or more open tabs share a filename,
// each shows a dimmed suffix naming the disambiguating owner — the owning
// workspace root for rooted files, the parent directory for rootless ones.
// Precomputed once per tabs change (no O(n²) scan per tab render); the
// suffix never participates in truncation (the filename span owns
// ellipsis; the suffix sits after it).
const duplicateFilenames = computed(() => {
  const counts = new Map()
  for (const tab of tabs.value) {
    counts.set(tab.filename, (counts.get(tab.filename) || 0) + 1)
  }
  return counts
})

const projectStore = useProjectStore()

const duplicateSuffix = (file) => {
  if (!file.pathname) return ''
  if ((duplicateFilenames.value.get(file.filename) || 0) < 2) return ''
  const owner = findOwningRoot(projectStore.projectTrees || [], file.pathname)
  if (owner) {
    return window.path.basename(owner.pathname) || owner.pathname
  }
  return window.path.basename(window.path.dirname(file.pathname))
}
// END_BLOCK_DUPLICATE_SUFFIX

const reorderDestination = (source, container, sibling) => {
  const groupFor = (node) => {
    const file = editorStore.tabs.find(({ id }) => id === node?.dataset.id)
    return file ? pinnedStore.isPinned(file.pathname) : undefined
  }
  const group = groupFor(source)
  if (group === undefined) return null
  const candidates = [...container.children].filter((node) => node !== source && !node.classList.contains('gu-mirror'))
  const reference = sibling === source ? source.nextElementSibling : sibling
  const index = reference && candidates.includes(reference) ? candidates.indexOf(reference) : candidates.length
  const next = candidates[index]
  if (next && groupFor(next) === group) return { toId: next.dataset.id, position: 'before' }
  const previous = candidates[index - 1]
  return previous && groupFor(previous) === group ? { toId: previous.dataset.id, position: 'after' } : null
}

const unchangedDragTab = (snapshot, id) => {
  const file = editorStore.tabs.find((tab) => tab.id === id)
  const captured = snapshot.get(id)
  return !!file && !!captured && captured.tab === toRaw(file) &&
    captured.path === file.pathname && captured.pinned === pinnedStore.isPinned(file.pathname)
}

// Methods incorporated from tabsMixins
const selectFile = (file) => {
  if (file.id !== currentFile.value.id) {
    editorStore.UPDATE_CURRENT_FILE(file)
  }
}

// A destination change can cancel the drag while the pointer is still down.
const onTabPointerDown = (event) => {
  if (event.isPrimary && event.button === 0) suppressDragClick = false
}

const suppressClickFromDrag = (event) => {
  if (!suppressDragClick || event.detail === 0) return
  event.preventDefault()
  event.stopPropagation()
}

const handleTabKeydown = (event, file) => {
  if (event.key === 'Enter' || event.key === ' ') {
    event.preventDefault()
    selectFile(file)
  } else if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) {
    event.preventDefault()
    const rect = event.currentTarget.getBoundingClientRect()
    void handleContextMenu({ clientX: rect.left, clientY: rect.bottom }, file)
  }
}

const removeFileInTab = file => editorStore.CLOSE_TAB(file)

// Original methods
const newFile = () => {
  editorStore.NEW_UNTITLED_TAB({})
}

// ── C-FIX-009-RECENTLY-CLOSED: strip recovery button + popover ──────

// START_BLOCK_RECENTLY_CLOSED_POPOVER
// The popover is pure UI over the store's actions (reopenOne/reopenAll/
// clear); Escape and an outside mousedown close it without acting, and
// the listeners live exactly as long as the popover is open.
const recentlyClosedCount = computed(() => recentlyClosedStore.count)
const recentlyClosedEntries = computed(() => recentlyClosedStore.entries)
const recentlyClosedOpen = ref(false)
const recentlyClosedPopoverStyle = ref({})
const recentlyClosedToggleRef = ref(null)

// .editor-tabs clips (overflow:hidden), so the popover teleports to
// body and anchors fixed under the toggle, right-aligned to it.
const toggleRecentlyClosed = () => {
  if (recentlyClosedOpen.value) {
    closeRecentlyClosed()
    return
  }
  const rect = recentlyClosedToggleRef.value?.getBoundingClientRect?.()
  if (rect) {
    const width = 300
    const left = Math.max(8, Math.min(rect.right - width, window.innerWidth - width - 8))
    recentlyClosedPopoverStyle.value = { left: `${Math.round(left)}px`, top: `${Math.round(rect.bottom + 6)}px` }
  }
  recentlyClosedOpen.value = true
}

const closeRecentlyClosed = () => {
  recentlyClosedOpen.value = false
}

const clearRecentlyClosed = () => {
  recentlyClosedStore.CLEAR()
  closeRecentlyClosed()
}

const reopenRecentlyClosedEntry = async (entry) => {
  closeRecentlyClosed()
  await recentlyClosedStore.REOPEN_ONE(entry)
}

const reopenAllRecentlyClosed = async () => {
  closeRecentlyClosed()
  await recentlyClosedStore.REOPEN_ALL()
}

const relativeTime = (ts) => formatRelativeTime(ts, Date.now(), t)

// The row meta shows the workspace-root basename (shortened), not the
// absolute path — the full pathname stays in the row tooltip.
const rootLabel = (root) => shortenMiddle(pathBasename(root) || root, 24)

const onRecentlyClosedKeydown = (event) => {
  if (event.key === 'Escape') closeRecentlyClosed()
}

const onRecentlyClosedOutside = (event) => {
  const toggle = event.target?.closest?.('.recently-closed-toggle')
  const popover = event.target?.closest?.('.recently-closed-popover')
  if (!toggle && !popover) closeRecentlyClosed()
}

watch(recentlyClosedOpen, (open) => {
  if (open) {
    window.addEventListener('keydown', onRecentlyClosedKeydown, true)
    window.addEventListener('mousedown', onRecentlyClosedOutside, true)
  } else {
    window.removeEventListener('keydown', onRecentlyClosedKeydown, true)
    window.removeEventListener('mousedown', onRecentlyClosedOutside, true)
  }
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onRecentlyClosedKeydown, true)
  window.removeEventListener('mousedown', onRecentlyClosedOutside, true)
})
// END_BLOCK_RECENTLY_CLOSED_POPOVER

// START_BLOCK_SCROLL_ACTIVE_TAB_INTO_VIEW
// C-6: activation can change without a click on the strip (Ctrl+Tab cycling,
// sidebar selection, close-to-neighbor, session restore, drag reorder), so
// the active tab may sit outside the visible window. The :not(.gu-mirror)
// guard matters because dragula clones the dragged li — data-id included —
// into this same ul; today the original precedes the mirror in document
// order, and the guard keeps that invariant from silently mattering.
const activeTabScrollTarget = () => {
  const container = tabContainer.value
  const activeId = currentFile.value && currentFile.value.id
  if (!container || !activeId) return null
  const activeTab = container.querySelector(`li[data-id="${activeId}"]:not(.gu-mirror)`)
  if (!activeTab) return null
  // offsetLeft is relative to the offsetParent (the position:relative ul),
  // which coincides with the scroll-content origin while the ul and
  // .scrollable-tabs keep zero padding/border/margin.
  return computeActiveTabScroll({
    activeLeft: activeTab.offsetLeft,
    activeWidth: activeTab.offsetWidth,
    scrollLeft: container.scrollLeft,
    viewportWidth: container.clientWidth
  })
}

const scrollActiveTabIntoView = () => {
  if (userScrolledPastActive) return
  const target = activeTabScrollTarget()
  if (target !== null) tabContainer.value.scrollLeft = target
}
// END_BLOCK_SCROLL_ACTIVE_TAB_INTO_VIEW

// Observe primitive sources so unchanged IDs and order do not repeat
// layout work when a document snapshot is refreshed.
watch(
  [() => currentFile.value?.id || '', () => tabs.value.map(({ id }) => id).join('\u0000')],
  ([activeId, order], [previousActiveId, previousOrder]) => {
    if (activeId !== previousActiveId) {
      userScrolledPastActive = false
    } else if (activeId && activeTabScrollTarget() !== null) {
      userScrolledPastActive = true
    }
    const focusedTab = order !== previousOrder ? document.activeElement : null
    const restoreFocus = focusedTab?.parentElement === tabDropContainer.value
    void nextTick(() => {
      scrollActiveTabIntoView()
      // Moving a keyed node can drop its native focus even though the
      // same tab survives. Leave an intentionally focused control alone.
      if (restoreFocus && document.activeElement === document.body &&
          focusedTab.parentElement === tabDropContainer.value && focusedTab.getClientRects().length) {
        focusedTab.focus({ preventScroll: true })
      }
    })
  }
)

// Re-showing the hidden tab bar (view toggle) restarts from scrollLeft 0 —
// display:none discards it — with the active tab possibly off-screen.
watch(
  () => layoutStore.showTabBar,
  (visible) => {
    if (visible) {
      userScrolledPastActive = false
      nextTick(scrollActiveTabIntoView)
    }
  }
)

// A container resize (window resize) can clip the active tab without any
// store change (C-7); feature-detected because jsdom has no ResizeObserver.
let resizeObserver = null
let fitFrame = null

// The max-content track and strip widths are independent of the button.
// Existing strip actions have fixed flex bases and are excluded from the
// full usable width. Resize observations and content changes share one pass.
const scheduleTabFit = () => {
  if (fitFrame !== null) return
  fitFrame = requestAnimationFrame(() => {
    fitFrame = null
    const stripWidth = strip.value.getBoundingClientRect().width
    const actionWidth = Array.from(strip.value.querySelectorAll('.strip-action')).reduce(
      (total, element) => total + element.getBoundingClientRect().width, 0
    )
    const overflow = layoutStore.showTabBar && tabs.value.length > 0 && stripWidth > 0 &&
      tabDropContainer.value.getBoundingClientRect().width > stripWidth - actionWidth
    if (overflow === tabsOverflow.value) return
    const wasFocused = document.activeElement === overflowButton.value
    tabsOverflow.value = overflow
    nextTick(() => {
      scrollActiveTabIntoView()
      if (wasFocused && document.activeElement === document.body) {
        bus.emit('mt::open-documents-editor-fallback')
      }
    })
  })
}

watch(() => layoutStore.showTabBar, (visible) => {
  if (!visible && document.activeElement === overflowButton.value) {
    nextTick(() => {
      if (document.activeElement === document.body) bus.emit('mt::open-documents-editor-fallback')
    })
  }
  scheduleTabFit()
})
watch(recentlyClosedCount, scheduleTabFit, { flush: 'post' })

const handleTabScroll = (event) => {
  // Use mouse wheel value first but prioritize X value more (e.g. touchpad input).
  let delta = event.deltaY
  if (event.deltaX !== 0) {
    delta = event.deltaX
  }

  const tabs = tabContainer.value
  const newLeft = Math.max(0, Math.min(tabs.scrollLeft + delta, tabs.scrollWidth))
  tabs.scrollLeft = newLeft
  userScrolledPastActive = activeTabScrollTarget() !== null
}

const closeTab = (tabId) => {
  const tab = tabs.value.find((f) => f.id === tabId)
  if (tab) {
    editorStore.CLOSE_TAB(tab)
  }
}

const closeOthers = (tabId) => {
  const tab = tabs.value.find((f) => f.id === tabId)
  if (tab) {
    editorStore.CLOSE_OTHER_TABS(tab)
  }
}

const closeSaved = () => {
  editorStore.CLOSE_SAVED_TABS()
}

const closeAll = () => {
  editorStore.CLOSE_ALL_TABS()
}

const changeMaxWidth = (width) => {
  layoutStore.CHANGE_SIDE_BAR_WIDTH(width)
}

const rename = (tabId) => {
  const tab = tabs.value.find((f) => f.id === tabId)
  if (tab && tab.pathname) {
    editorStore.RENAME_FILE(tab)
  }
}

const copyPath = (tabId) => {
  const tab = tabs.value.find((f) => f.id === tabId)
  if (tab && tab.pathname) {
    window.electron.clipboard.writeText(tab.pathname)
  }
}

const showInFolder = (tabId) => {
  const tab = tabs.value.find((f) => f.id === tabId)
  if (tab && tab.pathname) {
    window.electron.shell.showItemInFolder(tab.pathname)
  }
}

// C-40 T-004: tab context menu Lock/Unlock — toggles the specific tab's
// read-only lock (works for background tabs too, no activation switch).
const toggleLock = (tabId) => {
  const tab = tabs.value.find((f) => f.id === tabId)
  if (tab) {
    editorStore.TOGGLE_LOCK_DOCUMENT(tabId)
  }
}

// C-40 T-004: per-tab Split View from the tab context menu — the same
// tab.splitView flag the view.split-view command flips for the current
// tab (a background tab's split view shows when it is activated).
const toggleSplitView = (tabId) => {
  const tab = tabs.value.find((f) => f.id === tabId)
  if (tab) {
    tab.splitView = !tab.splitView
    console.debug(`[editor][split][BLOCK_SPLIT_TOGGLED state=${tab.splitView ? 'on' : 'off'} tab=${tabId}]`)
  }
}

// C-40 T-004: Copy as Markdown writes the clicked tab's raw markdown
// straight to the clipboard (exact for background tabs too).
const copyAsMarkdown = (tabId) => {
  const tab = tabs.value.find((f) => f.id === tabId)
  if (tab) {
    window.electron.clipboard.writeText(tab.markdown || '')
    console.debug(`[Tabs][copyAsMarkdown][BLOCK_COPY_AS_MARKDOWN tab=${tabId}]`)
  }
}

// C-40 T-004: the rendered flavors (HTML / structured text) run through
// the live editor pipeline, so a background tab is activated first and
// the handler fires after the document swap settles (the same 150 ms
// budget the command palette's focusEditorAndExecute uses).
const COPY_DOCUMENT_SETTLE_MS = 150
let pendingDocumentCopy
watch([currentFile, () => currentFile.value?.pathname], () => {
  clearTimeout(pendingDocumentCopy)
}, { flush: 'sync' })

const copyDocumentAs = ({ kind, tabId }) => {
  const tab = tabs.value.find((f) => f.id === tabId)
  if (!tab || editorStore.documentWindowClosing) return
  clearTimeout(pendingDocumentCopy)
  if (currentFile.value?.id !== tab.id && editorStore.UPDATE_CURRENT_FILE(tab) === false) return
  const owner = { ...documentOwner(tab), pathname: tab.pathname }
  pendingDocumentCopy = setTimeout(() => {
    if (editorStore.documentWindowClosing || !editorStore.tabs.includes(tab) ||
        toRaw(currentFile.value) !== toRaw(tab)) return
    bus.emit(kind === 'html' ? 'copyAsHtmlRich' : 'copyAsStructuredText', owner)
  }, COPY_DOCUMENT_SETTLE_MS)
}

const handleContextMenu = (event, tab) => {
  if (tab.id) {
    showContextMenu(event, tab)
  }
}

onMounted(() => {
  bus.on('TABS::close-this', closeTab)
  bus.on('TABS::close-others', closeOthers)
  bus.on('TABS::close-saved', closeSaved)
  bus.on('TABS::close-all', closeAll)
  bus.on('TABS::rename', rename)
  bus.on('TABS::copy-path', copyPath)
  bus.on('TABS::show-in-folder', showInFolder)
  bus.on('TABS::toggle-lock', toggleLock)
  bus.on('TABS::toggle-split-view', toggleSplitView)
  bus.on('TABS::copy-as-markdown', copyAsMarkdown)
  bus.on('TABS::copy-document-as', copyDocumentAs)
  bus.on('EDITOR_TABS::change-max-width', changeMaxWidth)

  const tabs = tabContainer.value

  // Allow to scroll through the tabs by mouse wheel or touchpad.
  tabs.addEventListener('wheel', handleTabScroll)

  // Allow tab drag and drop to reorder tabs.
  drake = dragula([tabDropContainer.value], {
    direction: 'horizontal',
    revertOnSpill: true,
    mirrorContainer: tabDropContainer.value,
    ignoreInputTextSelection: false,
    accepts: (element, target, _source, sibling) => {
      dragDestination = reorderDestination(element, target, sibling)
      return !!dragDestination
    }
  }).on('drag', (el) => {
    const tab = editorStore.tabs.find(({ id }) => id === el.dataset.id)
    if (!tab) return
    suppressDragClick = true
    dragSource = {
      id: tab.id,
      element: el,
      next: el.nextElementSibling,
      focused: document.activeElement === el,
      snapshot: new Map(editorStore.tabs.map((item) => [item.id, {
        tab: toRaw(item),
        path: item.pathname,
        pinned: pinnedStore.isPinned(item.pathname)
      }]))
    }
    const { id, snapshot } = dragSource
    pinDrag.start(tab, () => drake.cancel(true))
    stopDragValidation?.()
    stopDragValidation = watch([
      () => pinnedStore.pinnedFiles.slice(),
      () => editorStore.tabs.map((item) => [item, item.pathname])
    ], () => {
      if (!unchangedDragTab(snapshot, id) ||
          (dragDestination && !unchangedDragTab(snapshot, dragDestination.toId))) pinDrag.cancel()
    }, { flush: 'sync' })
  }).on('dragend', () => {
    const finished = dragSource
    stopDragValidation?.()
    stopDragValidation = undefined
    pinDrag.end()
    dragSource = null
    dragDestination = null
    if (finished?.focused) {
      void nextTick(() => {
        if (document.activeElement !== document.body) return
        if (finished.element.isConnected && finished.element.getClientRects().length) {
          finished.element.focus({ preventScroll: true })
        } else {
          bus.emit('mt::open-documents-editor-fallback')
        }
      })
    }
  }).on('drop', (el, _target, source, sibling) => {
    pinDrag.end()
    // A dropped tab without an id, or a real (non-mirror) sibling without an id,
    // is a DOM shape the reorder cannot map back to a tab. Log it; the DOM is
    // still restored below and no move is applied. The drag mirror as sibling
    // is a valid boundary (see reorderDestination).
    const siblingInvalid = !!sibling && !sibling.classList.contains('gu-mirror') && !sibling.getAttribute('data-id')
    if (!el.getAttribute('data-id') || siblingInvalid) {
      console.error('Tab reorder error: invalid tab IDs')
    }
    const original = dragSource
    if (!original) return
    const destination = reorderDestination(el, source, sibling)
    // Dragula moves the live DOM node. Restore the old order before Vue
    // applies the canonical move so it can keep each keyed tab on its node.
    source.insertBefore(el, original.next?.parentNode === source ? original.next : null)
    if (destination && unchangedDragTab(original.snapshot, el.dataset.id) &&
        unchangedDragTab(original.snapshot, destination.toId)) {
      editorStore.EXCHANGE_TABS_BY_ID({ fromId: el.dataset.id, ...destination })
    }
  })

  // Scroll when dragging a tab to the beginning or end of the tab container.
  autoScroller = autoScroll([tabs], {
    margin: 20,
    maxSpeed: 6,
    scrollWhenOutside: false,
    autoScroll: () => {
      return autoScroller.down && drake.dragging
    }
  })

  // A restored session can start with the active tab beyond the fold.
  nextTick(scrollActiveTabIntoView)

  if (typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver((entries) => {
      scheduleTabFit()
      const entry = entries[entries.length - 1]
      // display:none reports zero width; the showTabBar watcher owns that
      // transition instead.
      if (entry && entry.contentRect.width > 0) {
        nextTick(scrollActiveTabIntoView)
      }
    })
    resizeObserver.observe(tabs)
    resizeObserver.observe(strip.value)
    resizeObserver.observe(tabDropContainer.value)
  }
  scheduleTabFit()
})

onBeforeUnmount(() => {
  const tabs = tabContainer.value
  if (tabs) {
    tabs.removeEventListener('wheel', handleTabScroll)
  }

  if (autoScroller) {
    // Force destroy
    autoScroller.destroy(true)
  }
  if (resizeObserver) {
    resizeObserver.disconnect()
  }
  if (fitFrame !== null) cancelAnimationFrame(fitFrame)
  if (document.activeElement === overflowButton.value) {
    nextTick(() => {
      if (document.activeElement === document.body) bus.emit('mt::open-documents-editor-fallback')
    })
  }
  stopDragValidation?.()
  if (drake) {
    pinDrag.cancel()
    drake.destroy()
  }
  clearTimeout(pendingDocumentCopy)

  // Remove event listeners
  bus.off('TABS::close-this', closeTab)
  bus.off('TABS::close-others', closeOthers)
  bus.off('TABS::close-saved', closeSaved)
  bus.off('TABS::close-all', closeAll)
  bus.off('TABS::rename', rename)
  bus.off('TABS::copy-path', copyPath)
  bus.off('TABS::show-in-folder', showInFolder)
  bus.off('TABS::toggle-lock', toggleLock)
  bus.off('TABS::toggle-split-view', toggleSplitView)
  bus.off('TABS::copy-as-markdown', copyAsMarkdown)
  bus.off('TABS::copy-document-as', copyDocumentAs)
  bus.off('EDITOR_TABS::change-max-width', changeMaxWidth)
})
</script>

<style scoped>
/* C-38 T-006: the close glyph and the unsaved dot are two glyphs from
   the chromeIcons set. Same visibility contract as the old single-svg
   pair: hidden at rest, dot always on unsaved non-active tabs, X on
   hover and on the active tab. */
svg.close-icon {
  transition: all 0.15s ease-in-out;
  cursor: pointer;
  color: var(--editorColor50);
}

/* C-MULTI-SOURCE-WORKSPACE: dimmed owning-root suffix on duplicate
   filenames — never truncates the label (the filename span owns
   ellipsis; this sits after it). */
.tab-owner-suffix {
  margin-left: 4px;
  font-size: 11px;
  color: var(--editorColor50);
}

svg.close-icon:hover {
  color: var(--focusColor);
}

svg.unsaved-dot {
  position: absolute;
  top: 50%;
  right: 10px;
  transform: translateY(-50%);
  color: var(--themeColor);
  display: none;
}

.editor-tabs {
  position: relative;
  display: flex;
  flex-direction: row;
  height: var(--editor-tab-strip-height, 35px);
  flex-shrink: 0;
  user-select: none;
  box-shadow: 0px 0px 9px 2px rgba(0, 0, 0, 0.1);
  overflow: hidden;
}
.scrollable-tabs {
  flex: 0 1 auto;
  min-width: 0;
  height: 35px;
  overflow: hidden;
}
.tabs-container {
  width: max-content;
  list-style: none;
  margin: 0;
  padding: 0;
  height: 35px;
  position: relative;
  display: flex;
  flex-direction: row;
  overflow-y: hidden;
  z-index: 2;
  &::-webkit-scrollbar:horizontal {
    display: none;
  }
  & > li {
    transition: all 0.15s ease-in-out;
    position: relative;
    padding: 0 8px;
    color: var(--editorColor50);
    font-size: 12px;
    line-height: 35px;
    height: 35px;
    flex: 0 0 auto;
    max-width: 280px;
    border-top-right-radius: 15px;
    border-top-left-radius: 15px;
    display: flex;
    align-items: center;
    &[aria-grabbed='true'] {
      color: var(--editorColor30) !important;
    }
    & > svg {
      opacity: 0;
    }
    /* C-40 T-004: the lock badge is always visible (unlike the close
       icon, which appears on hover) — a read-only tab must be legible
       at rest. */
    & > svg.tab-lock-badge {
      opacity: 1;
      flex-shrink: 0;
      margin-right: 2px;
      color: var(--editorColor50);
    }
    &:focus-visible {
      outline: 2px solid var(--chromeAccent);
      outline-offset: -3px;
    }
    &:hover {
      background: var(--floatBgColor) !important;
    }
    &:hover > svg {
      opacity: 1;
    }
    &:hover > svg.unsaved-dot {
      display: none !important;
    }
    & > span {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      margin-right: 3px;
    }
  }
  & > li.unsaved:not(.active) {
    & > svg.close-icon {
      opacity: 0;
    }
    & > svg.unsaved-dot {
      display: block;
      opacity: 1;
    }
  }
  & > li.active {
    background: var(--itemBgColor);
    z-index: 3;
    &:after {
      content: '';
      position: absolute;
      left: 0;
      bottom: 0;
      right: 0;
      height: 2px;
      background: var(--chromeAccent);
    }
    & > svg {
      opacity: 1;
    }
    & > svg.unsaved-dot {
      display: none;
    }
  }
}
.open-documents-toggle {
  flex: 0 0 32px;
  min-height: 28px;
  margin-left: auto;
  border: 0;
  border-radius: 6px;
  align-self: center;
  display: grid;
  place-items: center;
  background: transparent;
  color: var(--editorColor80);
}
.open-documents-toggle:hover,
.open-documents-toggle[aria-expanded='true'] {
  background: var(--floatHoverColor);
}
.open-documents-toggle:focus-visible {
  outline: 2px solid var(--chromeAccent);
  outline-offset: -2px;
}

.editor-tabs > .new-file {
  flex: 0 0 35px;
  width: 35px;
  height: 35px;
  border: 0;
  padding: 0;
  background: transparent;
  display: flex;
  align-items: center;
  justify-content: space-around;
  cursor: pointer;
  color: var(--editorColor50);
}

.editor-tabs > .new-file:focus-visible {
  outline: 2px solid var(--chromeAccent);
  outline-offset: -2px;
}

.editor-tabs > .new-file:hover {
  transition: all 0.15s ease-in-out;
  & > svg {
    color: var(--focusColor);
  }
}

/* dragula effects */
.gu-mirror {
  position: fixed !important;
  margin: 0 !important;
  z-index: 9999 !important;
  opacity: 0.8;
  cursor: grabbing;
  pointer-events: none;
}
.gu-hide {
  display: none !important;
}
.gu-unselectable {
  user-select: none !important;
}
.gu-transit {
  opacity: 0.2;
}

/* ── C-FIX-009-RECENTLY-CLOSED: recovery button + teleported popover ── */

.recently-closed-toggle {
  position: relative;
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  margin-right: 2px;
  color: var(--editorColor60, var(--editorColor50));
  cursor: pointer;
  border-radius: 6px;
}

.recently-closed-toggle:hover,
.recently-closed-toggle.open {
  color: var(--editorColor);
  background: var(--itemBgColor, var(--sideBarItemHoverBgColor));
}

.recently-closed-toggle:focus-visible {
  outline: 2px solid var(--focusColor, var(--themeColor));
  outline-offset: -2px;
}

.recently-closed-badge {
  position: absolute;
  top: 2px;
  right: 0;
  min-width: 13px;
  height: 13px;
  padding: 0 3px;
  border-radius: 7px;
  background: var(--themeColor);
  color: var(--buttonPrimaryFontColor, #fff);
  font-size: 9px;
  font-weight: 700;
  line-height: 13px;
  text-align: center;
  box-sizing: border-box;
}

/* Teleported to body (the strip clips), positioned fixed by the
   toggle's rect — float tokens per FIX-007 dialog theming. */
.recently-closed-popover {
  position: fixed;
  z-index: 3000;
  width: 300px;
  max-height: 60vh;
  display: flex;
  flex-direction: column;
  border-radius: 10px;
  background: var(--floatBgColor, var(--editorBgColor));
  color: var(--floatFontColor, var(--editorColor));
  border: 1px solid var(--tableBorderColor, var(--editorColor10));
  box-shadow: 0 10px 28px -10px var(--floatShadow, rgba(0, 0, 0, 0.4));
  overflow: hidden;
}

.rc-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 10px 12px 8px;
}

.rc-title {
  font-size: 12px;
  font-weight: 600;
  letter-spacing: 0.02em;
}

.rc-clear {
  border: none;
  background: none;
  padding: 2px 4px;
  font-size: 11.5px;
  color: var(--editorColor60, var(--editorColor50));
  cursor: pointer;
  border-radius: 4px;
}

.rc-clear:hover {
  color: var(--editorColor);
  background: color-mix(in srgb, var(--editorColor) 8%, transparent);
}

.rc-list {
  list-style: none;
  margin: 0;
  padding: 0 4px;
  overflow-y: auto;
  flex: 1;
}

.rc-row-button {
  display: grid;
  gap: 1px;
  width: 100%;
  box-sizing: border-box;
  padding: 6px 8px;
  border: none;
  border-radius: 7px;
  background: transparent;
  color: var(--editorColor);
  text-align: left;
  cursor: pointer;
}

.rc-row-button:hover,
.rc-row-button:focus-visible {
  background: var(--inputBgColor, var(--sideBarItemHoverBgColor));
}

.rc-row-button:focus-visible {
  outline: 2px solid var(--focusColor, var(--themeColor));
  outline-offset: -2px;
}

.rc-name {
  font-size: 13px;
  font-weight: 500;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.rc-meta {
  font-size: 11px;
  color: var(--editorColor50, var(--editorColor60));
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.rc-reopen-all {
  margin: 8px 12px 12px;
  padding: 0 12px;
  height: 30px;
  border: none;
  border-radius: 7px;
  background: var(--buttonPrimaryBgColor, var(--themeColor));
  color: var(--buttonPrimaryFontColor, #fff);
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
}

.rc-reopen-all:hover {
  background: var(--buttonPrimaryBgColorHover, var(--themeColor));
}
</style>
