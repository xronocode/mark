<template>
  <div
    v-show="showSideBar"
    ref="sideBar"
    class="side-bar"
    :style="{ width: `${finalSideBarWidth}px` }"
  >
    <div class="side-bar-content">
      <!-- START_BLOCK_SIDEBAR_TABS -->
      <div class="side-bar-tabs" role="tablist" :aria-label="t('sideBar.panes.label')">
        <button
          v-for="pane in panes"
          :id="`sidebar-tab-${pane.id}`"
          :key="pane.id"
          type="button"
          role="tab"
          :aria-controls="`sidebar-pane-${pane.id}`"
          :aria-selected="sideBarPane === pane.id"
          :tabindex="sideBarPane === pane.id ? 0 : -1"
          :aria-label="t(pane.label)"
          :title="t(pane.label)"
          :data-editor-pin-target="pane.id === 'pinned' ? 'header' : undefined"
          :class="{
            'pin-drop-ready': pane.id === 'pinned' && editorPinDrag.eligible,
            'pin-drop-over': pane.id === 'pinned' && editorPinDrag.target === 'header'
          }"
          @click="sideBarPane = pane.id"
          @keydown="movePaneFocus($event, pane.id)"
        >
          <chrome-icon :name="pane.icon" :size="16" aria-hidden="true" />
        </button>
      </div>
      <div class="side-bar-body">
        <div
          v-show="sideBarPane === 'files'"
          id="sidebar-pane-files"
          class="side-bar-files"
          role="tabpanel"
          aria-labelledby="sidebar-tab-files"
          tabindex="0"
        >
          <tree />
        </div>
        <file-sections :active-pane="showSideBar ? sideBarPane : 'files'" />
      </div>
      <span v-if="editorPinDrag.target" class="pin-drop-cue" aria-hidden="true">
        {{ t('sideBar.panes.pinDropCue') }}
      </span>
      <!-- END_BLOCK_SIDEBAR_TABS -->
    </div>
    <div ref="dragBar" class="drag-bar"></div>
  </div>
  <span class="pin-drop-announcement" role="status">{{ editorPinDrag.announcement }}</span>
</template>

<script setup>
// FILE: src/renderer/src/components/sideBar/index.vue
// VERSION: 2.3.1
// START_MODULE_CONTRACT
//   PURPOSE: Sidebar shell for Files, Recent and Pinned with a fixed accessible tablist.
//   SCOPE: Sidebar visibility, width, available tabs and focus, persistent mounted pane projections, and editor-tab pin drop surfaces.
//   DEPENDS: layout and preferences stores, tab pin drag, tree.vue, fileSections.vue, chromeIcons.js and vue-i18n.
//   LINKS: .grace/changes/archive/C-40 T-003; .grace/graph/runtime.xml M-011.
//   ROLE: RUNTIME
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_CHANGE_SUMMARY
//   - 2026-12-05 v2.3.1: C-SIDEBAR-FILES-RECENTS — keep a resize gesture from starting a file drag.
//   - 2026-12-03 v2.3.0: C-SIDEBAR-FILES-RECENTS — hide Recent via preferences with focus-aware fallback and expose the Pinned drop target.
//   - 2026-12-03 v2.2.0: C-SIDEBAR-FILES-RECENTS T-010 — compose fixed pane tabs and route keyboard selection to per-window layout state.
//   - 2026-10-16 v2.1.0: C-51 T-011 — the shell now owns the one shared
//     row inset token (--sideBarRowInset: 12px) that section-header and
//     root-row chevrons read, so no sidebar chevron touches the left edge.
//   - 2026-10-15 v2.0.0: C-40 T-003 — retire the sidebar TOC panel and the
//     right-column 'toc' mode (outline lives in the editor-area rail now);
//     the tree renders unconditionally, so a 'toc' rightColumn value
//     (title-bar button until T-002 removes it) falls back to Files.
// END_CHANGE_SUMMARY
import { ref, computed, watch, onMounted, onUnmounted, nextTick } from 'vue'
import { storeToRefs } from 'pinia'
import { useI18n } from 'vue-i18n'
import { useLayoutStore } from '@/store/layout'
import { usePreferencesStore } from '@/store/preferences'
import { editorPinDrag } from '@/contextMenu/tabs/pinDrag'
import Tree from './tree.vue'
import FileSections from './fileSections.vue'
import { ChromeIcon } from '../icons/chromeIcons.js'

const layoutStore = useLayoutStore()
const { t } = useI18n()
const preferencesStore = usePreferencesStore()

const sideBar = ref(null)
const dragBar = ref(null)

const sideBarViewWidth = ref(280)

const { showSideBar, sideBarWidth, sideBarPane } = storeToRefs(layoutStore)

const allPanes = [
  { id: 'files', label: 'sideBar.icons.files', icon: 'folder' },
  { id: 'recent', label: 'sideBar.tree.recentFiles', icon: 'history' },
  { id: 'pinned', label: 'sideBar.tree.pinnedFiles', icon: 'pin-solid' }
]

const showRecentTab = computed(() => preferencesStore.showRecentTab !== false)
const panes = computed(() => showRecentTab.value ? allPanes : allPanes.filter(({ id }) => id !== 'recent'))

watch([showRecentTab, sideBarPane], async ([showRecent, activePane]) => {
  if (showRecent || activePane !== 'recent') return
  const focused = document.activeElement
  const recentHadFocus = showSideBar.value && document.hasFocus() && sideBar.value?.contains(focused) &&
    focused?.closest('#sidebar-tab-recent, #sidebar-pane-recent')

  sideBarPane.value = 'files'
  if (!recentHadFocus) return
  await nextTick()
  if (showSideBar.value && document.hasFocus() &&
      (document.activeElement === focused || document.activeElement === document.body)) {
    sideBar.value?.querySelector('#sidebar-tab-files')?.focus({ preventScroll: true })
  }
}, { immediate: true, flush: 'sync' })

const movePaneFocus = async (event, paneId) => {
  const available = panes.value
  const current = available.findIndex(({ id }) => id === paneId)
  const last = available.length - 1
  const nextIndex = {
    ArrowLeft: (current + last) % available.length,
    ArrowRight: (current + 1) % available.length,
    Home: 0,
    End: last
  }[event.key]
  if (!Number.isInteger(nextIndex)) return
  event.preventDefault()
  sideBarPane.value = available[nextIndex].id
  await nextTick()
  sideBar.value?.querySelector(`#sidebar-tab-${sideBarPane.value}`)?.focus()
}

const finalSideBarWidth = computed(() => {
  if (!showSideBar.value) return 0
  return sideBarViewWidth.value < 220 ? 220 : sideBarViewWidth.value
})

let stopResize
onMounted(async () => {
  await nextTick()
  const dragBarEl = dragBar.value
  if (!dragBarEl) return

  let startX = 0
  let currentSideBarWidth = +sideBarWidth.value
  let startWidth = currentSideBarWidth
  sideBarViewWidth.value = currentSideBarWidth

  const removeResizeListeners = () => {
    document.removeEventListener('mousemove', mouseMoveHandler)
    document.removeEventListener('mouseup', mouseUpHandler)
  }

  const mouseUpHandler = () => {
    removeResizeListeners()
    layoutStore.CHANGE_SIDE_BAR_WIDTH(Math.max(220, currentSideBarWidth))
  }

  const mouseMoveHandler = (event) => {
    const offset = event.clientX - startX
    currentSideBarWidth = startWidth + offset
    sideBarViewWidth.value = currentSideBarWidth
  }

  const mouseDownHandler = (event) => {
    // The moving divider can expose a draggable file row at the pressed point.
    event.preventDefault()
    startX = event.clientX
    startWidth = +sideBarWidth.value
    document.addEventListener('mousemove', mouseMoveHandler)
    document.addEventListener('mouseup', mouseUpHandler)
  }

  dragBarEl.addEventListener('mousedown', mouseDownHandler)
  stopResize = () => {
    dragBarEl.removeEventListener('mousedown', mouseDownHandler)
    removeResizeListeners()
  }
})

onUnmounted(() => stopResize?.())
</script>

<style scoped>
.side-bar {
  /* C-51 T-011: shared inset for the sidebar tabs and folder tree rows. */
  --sideBarRowInset: 12px;
  display: flex;
  flex-shrink: 0;
  flex-grow: 0;
  width: 280px;
  height: 100vh;
  min-width: 220px;
  position: relative;
  color: var(--sideBarColor);
  user-select: none;
  -webkit-app-region: no-drag;
  background: var(--sideBarBgColor);
  border-right: 1px solid var(--itemBgColor);
}
.side-bar-content {
  flex: 1;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  /* Leave room for the titlebar so the search toolbar isn't tucked under
     macOS traffic lights or the custom title region. */
  padding-top: var(--titleBarHeight);
}
.side-bar-tabs {
  display: flex;
  flex: 0 0 40px;
  align-items: center;
  gap: 4px;
  padding-inline: var(--sideBarRowInset);
  border-bottom: 1px solid var(--itemBgColor);
}
.side-bar-tabs button {
  display: grid;
  place-items: center;
  position: relative;
  width: 37px;
  height: 32px;
  border: 0;
  border-radius: 6px;
  color: inherit;
  background: transparent;
  cursor: pointer;
}
.side-bar-tabs button:hover,
.side-bar-tabs button[aria-selected='true'] {
  background: var(--itemBgColor);
}
.side-bar-tabs button[aria-selected='true'] {
  color: var(--chromeAccent);
}
.side-bar-tabs button[aria-selected='true']::after {
  position: absolute;
  bottom: 2px;
  width: 14px;
  height: 2px;
  border-radius: 1px;
  background: currentColor;
  content: '';
}
.side-bar-tabs button:focus-visible {
  outline: 2px solid currentColor;
  outline-offset: -2px;
}
.side-bar-tabs button.pin-drop-ready {
  outline: 1px dashed var(--chromeAccent);
  outline-offset: -2px;
}
.side-bar-tabs button.pin-drop-over {
  outline: 2px solid var(--chromeAccent);
}
.pin-drop-cue {
  position: absolute;
  inset-inline: 6px;
  bottom: 6px;
  padding: 6px;
  border: 1px solid var(--chromeAccent);
  border-radius: 4px;
  background: var(--sideBarBgColor);
  text-align: center;
  pointer-events: none;
}
.pin-drop-announcement {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
  white-space: nowrap;
}
.side-bar-files {
  flex: 1;
  min-height: 0;
}
.side-bar-body {
  flex: 1;
  overflow: hidden;
  display: flex;
  flex-direction: column;
}
.drag-bar {
  position: absolute;
  top: 0;
  right: 0;
  bottom: 0;
  height: 100%;
  width: 3px;
  cursor: col-resize;
}
.drag-bar:hover {
  border-right: 2px solid var(--iconColor);
}
</style>
