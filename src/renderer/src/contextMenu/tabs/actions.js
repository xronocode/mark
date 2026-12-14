import { toRaw } from 'vue'
import bus from '../../bus'
import { useEditorStore } from '../../store/editor'
import { usePinnedStore } from '../../store/pinned'

export const closeThis = (tabId) => {
  bus.emit('TABS::close-this', tabId)
}

export const closeOthers = (tabId) => {
  bus.emit('TABS::close-others', tabId)
}

export const closeSaved = () => {
  bus.emit('TABS::close-saved')
}

export const closeAll = () => {
  bus.emit('TABS::close-all')
}

export const rename = (tabId) => {
  bus.emit('TABS::rename', tabId)
}

export const copyPath = (tabId) => {
  bus.emit('TABS::copy-path', tabId)
}

export const showInFolder = (tabId) => {
  bus.emit('TABS::show-in-folder', tabId)
}

// C-40 T-004: per-tab read-only lock (View › Lock Document twin).
export const toggleLock = (tabId) => {
  bus.emit('TABS::toggle-lock', tabId)
}

// C-40 T-004: per-tab Split View (view.split-view twin for the tab the
// menu was opened on).
export const toggleSplitView = (tabId) => {
  bus.emit('TABS::toggle-split-view', tabId)
}

export const getPinUnavailableReason = (path) => {
  if (!path) return 'contextMenu.tabs.pinUnavailableUntitled'
  if (!window.fileUtils?.hasMarkdownExtension(path)) return 'contextMenu.tabs.pinUnavailableFormat'
  if (usePinnedStore().isKnownMissing(path)) return 'contextMenu.tabs.pinUnavailableMissing'
  return null
}

export const captureTabPin = (tab) => {
  const editorStore = useEditorStore()
  const source = toRaw(tab)
  const { id, pathname: path } = tab
  return {
    path,
    isCurrent: () => editorStore.tabs.some((candidate) =>
      candidate.id === id && candidate.pathname === path && toRaw(candidate) === source)
  }
}

export const pinFile = (capture, pinned) => usePinnedStore().APPLY_PIN_INTENT(
  { kind: 'set', path: capture.path, pinned },
  () => capture.isCurrent() && (!pinned || !getPinUnavailableReason(capture.path))
)

// C-40 T-004: copy-document flavors from the tab context menu.
export const copyAsMarkdown = (tabId) => {
  bus.emit('TABS::copy-as-markdown', tabId)
}

// html | structuredText — the rendered flavors run through the live
// editor pipeline (copyAsHtmlRich / copyAsStructuredText), so the tab is
// activated first when the menu targeted a background tab.
export const copyDocumentAs = (kind, tabId) => {
  bus.emit('TABS::copy-document-as', { kind, tabId })
}

// C-EXPORT-SETTINGS-SECTION-RECOVERY: activate the target before capturing
// its current buffer and remembered export options. A stale menu callback
// cannot fall back to exporting an unrelated current tab.
export const activateThenExport = (tabId, kind) => {
  const editorStore = useEditorStore()
  const tab = (editorStore.tabs || []).find((tb) => tb.id === tabId)
  if (!tab || !tab.pathname) return
  if (editorStore.currentFile !== tab) {
    editorStore.UPDATE_CURRENT_FILE(tab)
  }
  if (kind === 'docx') {
    editorStore.EXPORT_DOCX_DOCUMENT()
    return
  }
  editorStore.EXPORT_DOCUMENT(kind)
}
