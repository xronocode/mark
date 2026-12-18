// FILE: src/renderer/src/util/listedDocumentOpen.js
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Open a document from a Recent or Pinned list row through the native open and surface a failed open as a visible notice.
//   SCOPE: one invoke of 'mt::open-file' carrying the row source, so the native side can verify list membership in any editor window; a refusal the native open does not report itself reaches the existing file-open failure notice.
//   DEPENDS: window.electron.ipcRenderer (install-window-globals), store/editor (_notifyFileOpenError).
//   LINKS: .grace/changes/archive/C-RECENT-OPEN-ANY-WINDOW; src-tauri/src/m_v1_compat.rs verify_listed_open; bootstrap-ipc.js 'mt::open-file-failed'.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   LISTED_OPEN_SOURCES - row sources the native open verifies against its committed list.
//   openFailureCode - normalize an invoke rejection to its error code.
//   isReportedByOpenEvent - whether the native open already reported the code through 'mt::open-file-failed'.
//   openListedDocument - request a verified list-row open and notify on refusal; resolves true on success.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - C-RECENT-OPEN-ANY-WINDOW: initial module.
// END_CHANGE_SUMMARY

import { useEditorStore } from '@/store/editor'

export const LISTED_OPEN_SOURCES = Object.freeze(['recent', 'pinned'])

// The native open reports read and decode failures itself through
// 'mt::open-file-failed' once a delivery is reserved; notifying for them
// here too would show the same failure twice.
const EVENT_REPORTED_CODES = new Set([
  'MT_OPEN_READ_FAILED',
  'MT_OPEN_NOT_REGULAR',
  'MT_OPEN_TOO_LARGE',
  'MT_ENC_LOSSY',
  'MT_ENC_UNKNOWN',
  'MT_ENC_UNSUPPORTED'
])

export function openFailureCode(error) {
  if (typeof error === 'string') return error
  if (error && typeof error.code === 'string') return error.code
  if (error && typeof error.message === 'string') return error.message
  return String(error ?? '')
}

export function isReportedByOpenEvent(code) {
  return EVENT_REPORTED_CODES.has(code)
}

// START_BLOCK_OPEN_LISTED_DOCUMENT
export async function openListedDocument(path, source) {
  if (!LISTED_OPEN_SOURCES.includes(source)) throw new TypeError(`Unsupported list source: ${source}`)
  try {
    await window.electron.ipcRenderer.invoke('mt::open-file', path, { source })
    return true
  } catch (error) {
    const code = openFailureCode(error)
    console.warn(`[sidebar][open-file][BLOCK_LISTED_OPEN_FAILED source=${source} code=${code}]`)
    if (!isReportedByOpenEvent(code)) useEditorStore()._notifyFileOpenError(code)
    return false
  }
}
// END_BLOCK_OPEN_LISTED_DOCUMENT
