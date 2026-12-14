// step-8g: @electron/remote.Menu / MenuItem / getCurrentWindow gone.
// The native context menu is now spawned by main via the
// mt::window-popup-context-menu IPC; renderer only serializes the
// menu spec and dispatches the local click handler by id.
import { watch } from 'vue'
import {
  SEPARATOR,
  getCLOSE_THIS,
  getCLOSE_OTHERS,
  getCLOSE_SAVED,
  getCLOSE_ALL,
  getRENAME,
  getCOPY_PATH,
  getSHOW_IN_FOLDER,
  getEXPORT_PDF,
  getEXPORT_HTML,
  getEXPORT_DOCX,
  getLOCK,
  getSPLIT_VIEW,
  getPIN,
  getCOPY_AS_MARKDOWN,
  getCOPY_AS_HTML,
  getCOPY_AS_STRUCTURED,
  HANDLERS
} from './menuItems'
import { usePinnedStore } from '../../store/pinned'
import { captureTabPin, getPinUnavailableReason } from './actions'

export const showContextMenu = async (event, tab) => {
  const { id, pathname } = tab
  const capture = captureTabPin(tab)
  const pinned = usePinnedStore().isPinned(pathname)
  const pinItem = getPIN(pinned, pinned ? null : getPinUnavailableReason(pathname))
  const items = [
    pinItem,
    SEPARATOR,
    getCLOSE_THIS(),
    getCLOSE_OTHERS(),
    getCLOSE_SAVED(),
    getCLOSE_ALL(),
    SEPARATOR,
    // C-40 T-004: per-tab read-only lock (works on untitled tabs too).
    // The label keys on tab.locked — a Finder-opened tab in plain
    // reading view is not locked yet and still offers Lock (which makes
    // the read-only state sticky against the click-to-exit gesture).
    getLOCK(!!tab.locked),
    // C-40 T-004: the R-2 document tools stay reachable here (option A
    // removed them from the title bar): Split View and the copy-document
    // flavors.
    getSPLIT_VIEW(),
    getCOPY_AS_MARKDOWN(),
    getCOPY_AS_HTML(),
    getCOPY_AS_STRUCTURED(),
    SEPARATOR,
    { ...getRENAME(), enabled: !!pathname },
    { ...getCOPY_PATH(), enabled: !!pathname },
    { ...getSHOW_IN_FOLDER(), enabled: !!pathname },
    SEPARATOR,
    // C-NATIVE-DOCX-RTF-EXPORT R-2: the export group — gated exactly like
    // the file block above it; one behavior, two doors with the File menu.
    { ...getEXPORT_PDF(), enabled: !!pathname },
    { ...getEXPORT_HTML(), enabled: !!pathname },
    { ...getEXPORT_DOCX(), enabled: !!pathname }
  ]

  const canUsePin = () => capture.isCurrent() && (pinned || !getPinUnavailableReason(pathname))
  let livePin = canUsePin()
  const stop = watch(canUsePin, (current) => {
    livePin &&= current
  }, { flush: 'sync' })
  let clickedId
  try {
    clickedId = await window.electron.ipcRenderer.invoke(
      'mt::window-popup-context-menu',
      { items, x: event.clientX, y: event.clientY, withIcons: true }
    )
  } finally {
    stop()
  }

  const handler = HANDLERS[clickedId]
  if (clickedId === 'pinFile') {
    if (pinItem.enabled && livePin) await handler(capture, !pinned)
  } else if (handler) {
    handler(id)
  }
}
