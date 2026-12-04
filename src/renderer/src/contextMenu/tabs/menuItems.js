import * as contextMenu from './actions'
import { t } from '../../i18n'

// step-8g: split spec from handlers.
// - getXxx() factories return SERIALIZABLE specs ({label, id, type?})
//   — no `click` field, since we now pass these through IPC to main.
// - HANDLERS maps id → renderer-side function. After main popups the
//   native menu and resolves with the clicked id, index.js looks up
//   the handler here and calls it with the contextual argument
//   (a tab id, derived from event payload, not the menu).

export const SEPARATOR = {
  type: 'separator'
}

export const getCLOSE_THIS = () => ({
  label: t('contextMenu.tabs.close'),
  id: 'closeThisTab'
})

export const getCLOSE_OTHERS = () => ({
  label: t('contextMenu.tabs.closeOthers'),
  id: 'closeOtherTabs'
})

export const getCLOSE_SAVED = () => ({
  label: t('contextMenu.tabs.closeSavedTabs'),
  id: 'closeSavedTabs'
})

export const getCLOSE_ALL = () => ({
  label: t('contextMenu.tabs.closeAllTabs'),
  id: 'closeAllTabs'
})

export const getRENAME = () => ({
  label: t('contextMenu.tabs.rename'),
  id: 'renameFile'
})

export const getCOPY_PATH = () => ({
  label: t('contextMenu.tabs.copyPath'),
  id: 'copyPath'
})

export const getSHOW_IN_FOLDER = () => ({
  label: t('contextMenu.tabs.showInFolder'),
  id: 'showInFolder'
})

// C-NATIVE-DOCX-RTF-EXPORT R-2: the export group — labels identical to
// the File menu items (one action, one name, two doors); the caller
// gates all three on !!pathname exactly like the file block.
export const getEXPORT_PDF = () => ({
  label: t('contextMenu.tabs.exportPdf'),
  id: 'tabExportPdf'
})

export const getEXPORT_HTML = () => ({
  label: t('contextMenu.tabs.exportHtml'),
  id: 'tabExportHtml'
})

export const getEXPORT_DOCX = () => ({
  label: t('contextMenu.tabs.exportDocx'),
  id: 'tabExportDocx'
})

// C-40 T-004: Lock Document / Unlock Document (per-tab read-only lock).
// The label reflects the tab's lock state at popup time; one id — the
// handler toggles.
export const getLOCK = (locked) => ({
  label: locked ? t('contextMenu.tabs.unlock') : t('contextMenu.tabs.lock'),
  id: 'lockDocument',
  appearance: locked ? 'unlock' : 'lock'
})

// C-40 T-004: the R-2 document tools stay reachable from the tab context
// menu (option A moved them out of the title bar): Split View per tab and
// the copy-document flavors.
export const getSPLIT_VIEW = () => ({
  label: t('contextMenu.tabs.splitView'),
  id: 'splitView'
})

// A disabled Pin item explains which constraint prevents adding the path.
export const getPIN = (pinned, unavailableReason) => ({
  label: t(pinned ? 'contextMenu.tabs.unpin' : unavailableReason || 'contextMenu.tabs.pin'),
  id: 'pinFile',
  appearance: pinned ? 'unpin' : 'pin',
  enabled: pinned || !unavailableReason
})

export const getCOPY_AS_MARKDOWN = () => ({
  label: t('contextMenu.tabs.copyAsMarkdown'),
  id: 'copyAsMarkdown'
})

export const getCOPY_AS_HTML = () => ({
  label: t('contextMenu.tabs.copyAsHtml'),
  id: 'copyAsHtml'
})

export const getCOPY_AS_STRUCTURED = () => ({
  label: t('contextMenu.tabs.copyAsStructuredText'),
  id: 'copyAsStructuredText'
})

// id → handler. Each receives the active tab id at click dispatch time.
// Items whose action ignores the tab id (close-saved / close-all)
// simply discard the argument.
export const HANDLERS = {
  closeThisTab: (tabId) => contextMenu.closeThis(tabId),
  closeOtherTabs: (tabId) => contextMenu.closeOthers(tabId),
  closeSavedTabs: () => contextMenu.closeSaved(),
  closeAllTabs: () => contextMenu.closeAll(),
  renameFile: (tabId) => contextMenu.rename(tabId),
  copyPath: (tabId) => contextMenu.copyPath(tabId),
  showInFolder: (tabId) => contextMenu.showInFolder(tabId),
  lockDocument: (tabId) => contextMenu.toggleLock(tabId),
  splitView: (tabId) => contextMenu.toggleSplitView(tabId),
  pinFile: (capture, pinned) => contextMenu.pinFile(capture, pinned),
  copyAsMarkdown: (tabId) => contextMenu.copyAsMarkdown(tabId),
  copyAsHtml: (tabId) => contextMenu.copyDocumentAs('html', tabId),
  copyAsStructuredText: (tabId) => contextMenu.copyDocumentAs('structuredText', tabId),
  tabExportPdf: (tabId) => contextMenu.activateThenExport(tabId, 'pdf'),
  tabExportHtml: (tabId) => contextMenu.activateThenExport(tabId, 'styledHtml'),
  tabExportDocx: (tabId) => contextMenu.activateThenExport(tabId, 'docx')
}

// Backwards-compat shape kept for any external import sites; click is
// no longer present, so direct RemoteMenuItem construction is no
// longer supported (those import sites must migrate via showContextMenu).
export const CLOSE_THIS = getCLOSE_THIS()
export const CLOSE_OTHERS = getCLOSE_OTHERS()
export const CLOSE_SAVED = getCLOSE_SAVED()
export const CLOSE_ALL = getCLOSE_ALL()
export const RENAME = getRENAME()
export const COPY_PATH = getCOPY_PATH()
export const SHOW_IN_FOLDER = getSHOW_IN_FOLDER()
export const LOCK = getLOCK(false)
