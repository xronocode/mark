<template>
  <section
    v-show="open"
    id="editor-open-documents"
    ref="dialog"
    class="open-documents"
    :class="{ 'below-tabs': stripVisible }"
    role="dialog"
    aria-labelledby="open-documents-title"
    @click.stop
  >
    <h2 id="open-documents-title" ref="heading" tabindex="-1">{{ t('menu.view.openDocuments') }}</h2>
    <div class="document-list">
      <p v-if="!tabs.length" class="document-empty" role="status">{{ t('openDocuments.empty') }}</p>
      <ul v-else>
        <li v-for="tab in tabs" :key="tab.id" class="document-row" :data-document-id="tab.id">
          <button
            type="button"
            tabindex="0"
            class="document-open"
            :aria-current="currentFile.id === tab.id ? 'true' : undefined"
            :aria-label="documentLabel(tab)"
            :title="tab.pathname || t('openDocuments.untitled')"
            aria-haspopup="menu"
            @click="activateDocument(tab)"
            @contextmenu.prevent.stop="openContextMenu($event, tab)"
            @keydown="handleRowKeydown($event, tab)"
          >
            <chrome-icon name="file-markdown" :size="15" aria-hidden="true" />
            <span class="document-label">
              <span class="document-name">{{ tab.filename }}</span>
              <span class="document-directory">{{ shortenMiddle(documentDirectory(tab), 40) }}</span>
            </span>
            <span v-if="!tab.isSaved" class="document-dirty" aria-hidden="true"></span>
          </button>
          <button
            type="button"
            tabindex="0"
            class="document-close"
            :aria-label="t('openDocuments.closeDocument', { name: tab.filename })"
            :title="t('openDocuments.closeDocument', { name: tab.filename })"
            @click="runDocumentOperation($event, () => editorStore.CLOSE_TAB(tab), tab.id)"
          >
            <chrome-icon name="close" :size="12" aria-hidden="true" />
          </button>
        </li>
      </ul>
    </div>
    <div class="document-actions">
      <button
        type="button"
        tabindex="0"
        :disabled="!hasUnsaved"
        @click="runDocumentOperation($event, () => editorStore.ASK_FOR_SAVE_ALL(false))"
      >{{ t('openDocuments.saveAll') }}</button>
      <button
        type="button"
        tabindex="0"
        :disabled="!tabs.length"
        @click="runDocumentOperation($event, () => editorStore.CLOSE_ALL_TABS())"
      >{{ t('openDocuments.closeAll') }}</button>
    </div>
  </section>
</template>

<script setup>
// FILE: src/renderer/src/components/editorWithTabs/openDocuments.vue
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Present the editor window's open documents and their existing actions.
//   SCOPE: Nonmodal popup navigation, dismissal, focus recovery and native menu label synchronization.
//   DEPENDS: Vue, vue-i18n, editor and pinned stores, document-tab context menu, bus, Tauri menu.
//   LINKS: .grace/graph/runtime.xml M-011, M-009; .grace/verification/runtime.xml V-M-011; C-SIDEBAR-FILES-RECENTS T-040.
//   ROLE: RUNTIME
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { storeToRefs } from 'pinia'
import { useI18n } from 'vue-i18n'
import { invoke } from '@tauri-apps/api/core'
import { useEditorStore } from '@/store/editor'
import { usePinnedStore } from '@/store/pinned'
import { showContextMenu } from '@/contextMenu/tabs'
import { ChromeIcon } from '@/components/icons/chromeIcons.js'
import { pathDirname, shortenMiddle } from '@/util/pathDisplay'
import bus from '@/bus'

defineProps({ stripVisible: Boolean })
const open = defineModel('open', { type: Boolean, default: false })
const { t } = useI18n()
const editorStore = useEditorStore()
const pinnedStore = usePinnedStore()
const { currentFile } = storeToRefs(editorStore)
const tabs = computed(() => editorStore.displayedTabs ?? editorStore.tabs)
const dialog = ref(null)
const heading = ref(null)
const hasUnsaved = computed(() => tabs.value.some((tab) => !tab.isSaved))
let origin = null
let applicationMenuOrigin = null
let awaitingAction = false

const documentDirectory = (tab) => tab.pathname
  ? pathDirname(tab.pathname)
  : t('openDocuments.untitled')

const documentLabel = (tab) => [
  tab.filename,
  documentDirectory(tab),
  !tab.isSaved && t('openDocuments.unsaved'),
  pinnedStore.isPinned(tab.pathname) && t('sideBar.tree.pinned')
].filter(Boolean).join(' · ')

const canFocus = (element) => element instanceof HTMLElement &&
  element !== document.body && element.isConnected && !element.matches(':disabled') &&
  element.getClientRects().length > 0

const focusEditorSurface = () => {
  const editor = document.querySelector('.editor-with-tabs > .container')
  if (editor) {
    bus.emit('editor-focus')
    if (!editor.contains(document.activeElement)) editor.focus({ preventScroll: true })
  } else {
    document.querySelector('.welcome-heading')?.focus({ preventScroll: true })
  }
}

const focusEditorFallback = () => {
  const active = document.querySelector('.editor-tabs li.active:not(.gu-mirror)')
  if (canFocus(active)) active.focus()
  else focusEditorSurface()
}

const focusRow = (index) => {
  const rows = dialog.value.querySelectorAll('.document-open')
  const next = rows[Math.min(index, rows.length - 1)]
  if (next) next.focus()
  else heading.value.focus({ preventScroll: true })
}

const openList = async (invoker = document.activeElement) => {
  if (!open.value) {
    origin = invoker?.matches?.('.titlebar-nav-menu') ? applicationMenuOrigin : invoker
    open.value = true
  }
  await nextTick()
  if (open.value && !awaitingAction) focusRow(0)
}

const dismiss = async (restoreFocus = false) => {
  open.value = false
  const original = origin
  origin = null
  if (!restoreFocus) return
  await nextTick()
  if (open.value) return
  if (canFocus(original)) original.focus({ preventScroll: true })
  else focusEditorFallback()
}

const toggleList = (button) => {
  if (awaitingAction) return
  if (open.value) void dismiss(true)
  else void openList(button)
}

const activateDocument = async (tab) => {
  if (awaitingAction) return
  if (currentFile.value.id !== tab.id && editorStore.UPDATE_CURRENT_FILE(tab) === false) return
  await dismiss()
  await nextTick()
  focusEditorSurface()
}

const runDocumentOperation = async (event, operation, id) => {
  if (awaitingAction) return
  const trigger = event.currentTarget
  const index = id ? Math.max(0, tabs.value.findIndex((tab) => tab.id === id)) : 0
  trigger.focus({ preventScroll: true })
  awaitingAction = true
  try {
    await operation()
  } catch (error) {
    console.warn('[openDocuments] document operation failed:', error)
  } finally {
    awaitingAction = false
    await nextTick()
    if (!open.value) return
    if (canFocus(trigger)) trigger.focus({ preventScroll: true })
    else focusRow(index)
  }
}

const openContextMenu = async (event, tab) => {
  if (awaitingAction) return
  const trigger = event.currentTarget
  const index = Math.max(0, tabs.value.findIndex(({ id }) => id === tab.id))
  trigger.focus({ preventScroll: true })
  awaitingAction = true
  try {
    await showContextMenu(event, tab)
  } catch (error) {
    console.warn('[openDocuments] context menu failed:', error)
  } finally {
    awaitingAction = false
    await nextTick()
    const panel = dialog.value
    if (!open.value || !panel) return
    const focused = document.activeElement
    if (focused?.closest('[aria-modal="true"]')) return
    if (canFocus(trigger) && (focused === document.body || panel.contains(focused))) {
      trigger.focus({ preventScroll: true })
    } else if (!trigger.isConnected && focused === document.body) {
      focusRow(index)
    }
  }
}

const handleRowKeydown = (event, tab) => {
  if (event.key !== 'ContextMenu' && !(event.shiftKey && event.key === 'F10')) return
  event.preventDefault()
  const rect = event.currentTarget.getBoundingClientRect()
  void openContextMenu({
    currentTarget: event.currentTarget, clientX: rect.left, clientY: rect.bottom
  }, tab)
}

const clearEscapeRelease = () => {
  window.removeEventListener('keyup', handleEscapeRelease, true)
  window.removeEventListener('blur', clearEscapeRelease)
}

const handleEscapeRelease = (event) => {
  if (event.key !== 'Escape') return
  // Find handles Escape on keyup and restores editor selection. Consume the
  // release of a popup (or its save dialog) Escape to preserve restored focus.
  event.stopPropagation()
  clearEscapeRelease()
}

const handleEscape = (event) => {
  if (event.key !== 'Escape') return
  window.addEventListener('keyup', handleEscapeRelease, true)
  window.addEventListener('blur', clearEscapeRelease, { once: true })
  if (awaitingAction || event.target?.closest?.('[aria-modal="true"]')) return
  event.preventDefault()
  event.stopPropagation()
  void dismiss(true)
}

const handleOutside = (event) => {
  if (!awaitingAction && !dialog.value.contains(event.target) &&
      !event.target?.closest?.('.open-documents-toggle')) void dismiss()
}

const handleApplicationMenuFocus = (previous) => {
  applicationMenuOrigin = previous
}

watch(open, (visible) => {
  if (visible) {
    window.addEventListener('keydown', handleEscape, true)
    window.addEventListener('pointerdown', handleOutside, true)
  } else {
    window.removeEventListener('keydown', handleEscape, true)
    window.removeEventListener('pointerdown', handleOutside, true)
  }
})

watch(() => tabs.value.map((tab) => tab.id), async (ids, previous) => {
  if (!open.value || awaitingAction) return
  const focused = document.activeElement
  if (!dialog.value.contains(focused)) return
  const id = focused.closest('[data-document-id]')?.dataset.documentId
  if (id && !ids.includes(id)) {
    await nextTick()
    if (open.value && document.activeElement === document.body) focusRow(previous.indexOf(id))
  }
})

watch(() => t('menu.view.openDocuments'), async (label) => {
  if (!window.__TAURI_INTERNALS__) return
  try {
    await invoke('mt_menu_set_open_documents_label', { label })
  } catch (error) {
    console.warn('[openDocuments] native menu label sync failed:', error)
  }
}, { immediate: true })

onMounted(() => {
  bus.on('mt::open-documents', openList)
  bus.on('mt::toggle-open-documents', toggleList)
  bus.on('mt::open-documents-editor-fallback', focusEditorFallback)
  bus.on('mt::application-menu-focus', handleApplicationMenuFocus)
})

onBeforeUnmount(() => {
  bus.off('mt::open-documents', openList)
  bus.off('mt::toggle-open-documents', toggleList)
  bus.off('mt::open-documents-editor-fallback', focusEditorFallback)
  bus.off('mt::application-menu-focus', handleApplicationMenuFocus)
  clearEscapeRelease()
  window.removeEventListener('keydown', handleEscape, true)
  window.removeEventListener('pointerdown', handleOutside, true)
})
</script>

<style scoped>
.open-documents {
  --anchor-top: 0px;
  position: absolute;
  top: var(--anchor-top);
  right: 5px;
  z-index: 20;
  display: flex;
  flex-direction: column;
  width: min(326px, calc(100% - 16px));
  max-height: calc(100% - var(--anchor-top) - 8px);
  box-sizing: border-box;
  padding: 8px;
  border: 1px solid var(--floatBorderColor);
  border-radius: 10px;
  background: var(--floatBgColor, var(--editorBgColor));
  color: var(--editorColor);
  box-shadow: 0 8px 25px var(--shadowColor, #0003);
  font-size: 13px;
}
.open-documents.below-tabs {
  --anchor-top: var(--editor-tab-strip-height, 35px);
}
.open-documents h2 {
  margin: 0;
  padding: 3px 6px 6px;
  font-size: 14px;
  font-weight: 600;
}
.document-list {
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
}
.document-list ul {
  margin: 0;
  padding: 0;
  list-style: none;
}
.document-empty {
  margin: 0;
  padding: 8px 6px;
  color: var(--editorColor80);
}
.document-row {
  display: flex;
  align-items: center;
  min-height: 36px;
  border-radius: 5px;
  padding: 0 3px;
}
.document-row:has([aria-current='true']) {
  background: var(--itemBgColor);
  box-shadow: inset 2px 0 var(--chromeAccent);
}
.document-row:hover,
.document-row:focus-within {
  background: var(--floatHoverColor);
}
.document-open,
.document-close,
.document-actions button {
  color: inherit;
  background: transparent;
  border: 0;
  border-radius: 5px;
  font: inherit;
}
.document-open {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  min-height: 36px;
  padding: 3px 5px;
  text-align: left;
}
.document-open > svg {
  flex-shrink: 0;
  color: var(--editorColor80);
}
.document-label {
  flex: 1;
  min-width: 0;
}
.document-name,
.document-directory {
  display: block;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.document-directory {
  font-size: 11px;
  color: var(--editorColor80);
}
.document-dirty {
  width: 6px;
  height: 6px;
  flex-shrink: 0;
  border-radius: 50%;
  background: var(--chromeAccent);
}
.document-close {
  width: 28px;
  height: 28px;
  display: grid;
  place-items: center;
  opacity: 0;
}
.document-row:hover .document-close,
.document-row:focus-within .document-close,
.document-row:has([aria-current='true']) .document-close {
  opacity: 1;
}
@media (hover: none) {
  .document-close {
    opacity: 1;
  }
}
.document-actions {
  display: flex;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 3px 8px;
  border-top: 1px solid var(--floatBorderColor);
  margin-top: 5px;
  padding: 7px 3px 1px;
}
.document-actions button {
  padding: 4px 7px;
  border: 1px solid var(--floatBorderColor);
}
.document-actions button:disabled {
  color: var(--editorColor50);
}
.document-close:hover,
.document-actions button:not(:disabled):hover {
  background: var(--floatHoverColor);
}
.open-documents :is(h2, button):focus-visible {
  outline: 2px solid var(--chromeAccent);
  outline-offset: -2px;
}
</style>
