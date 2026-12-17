// FILE: src/renderer/src/contextMenu/tabs/pinDrag.js
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Give an in-window Dragula editor-tab gesture one exclusive pin or reorder outcome.
//   SCOPE: Capture the originating tab, preview local drop targets, revalidate before release, cancel the Dragula move before committing a pin, and release temporary listeners.
//   DEPENDS: vue, i18n, contextMenu/tabs/actions.js, Dragula ownership supplied by the tab strip.
//   LINKS: components/editorWithTabs/tabs.vue; components/sideBar/index.vue; .grace/changes/archive/C-SIDEBAR-FILES-RECENTS R-PIN-DROP/R-DRAG-ROUTING.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   editorPinDrag - eligibility, hit target, and announcement for the sidebar surfaces.
//   createEditorPinDrag - tab-strip-owned Dragula gesture integration.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-12-08 C-EDITOR-TAB-STRIP-DEFAULT: cancel only on window blur while a dragged tab moves.
//   LAST_CHANGE: v1.0.0 - 2026-12-03 C-SIDEBAR-FILES-RECENTS: route local tab gestures to the shared pin intent.
// END_CHANGE_SUMMARY

import { reactive, readonly, watch } from 'vue'
import { t } from '../../i18n'
import { captureTabPin, getPinUnavailableReason, pinFile } from './actions'

const preview = reactive({ eligible: false, target: null, announcement: '' })
export const editorPinDrag = readonly(preview)

export const createEditorPinDrag = (isSidebarVisible) => {
  let active = null
  let gesture = 0

  const end = () => {
    if (!active) return
    const { stop, listeners } = active
    active = null
    listeners.abort()
    stop()
    preview.eligible = false
    preview.target = null
  }

  const cancel = () => {
    if (!active) return
    const { cancelDrag } = active
    end()
    cancelDrag()
  }

  const hit = (event) => {
    if (!preview.eligible) return null
    const point = event.changedTouches?.[0] || event
    const element = document.elementFromPoint(point.clientX, point.clientY)
    const target = element?.closest('[data-editor-pin-target]')?.dataset.editorPinTarget
    return target === 'header' || target === 'panel' ? target : null
  }

  const move = (event) => {
    if (!event.isTrusted) return
    if (event.touches?.length > 1) {
      cancel()
      return
    }
    preview.target = hit(event)
  }

  const release = (event) => {
    if (!active || !event.isTrusted || (event.button !== undefined && event.button !== 0)) return
    const { capture, eligible } = active
    if (!eligible() || !hit(event)) {
      end()
      return
    }

    // Suppress the editor sort and restore the Dragula source before IPC.
    const startedGesture = gesture
    cancel()
    void pinFile(capture, true).then((result) => {
      if (startedGesture !== gesture) return
      if (result === 'changed') preview.announcement = t('sideBar.pinned.dropAdded')
      if (result === 'unchanged') preview.announcement = t('sideBar.pinned.dropAlreadyPinned')
      if (result === 'failed') preview.announcement = t('sideBar.pinned.writeFailedTitle')
    })
  }

  const onKey = (event) => {
    if (event.key !== 'Escape') return
    event.preventDefault()
    event.stopPropagation()
    cancel()
  }

  const start = (tab, cancelDrag) => {
    end()
    const capture = captureTabPin(tab)
    if (!capture.isCurrent()) return
    gesture += 1
    preview.announcement = ''
    const listeners = new AbortController()
    const options = { capture: true, signal: listeners.signal }
    const eligible = () => isSidebarVisible() && capture.isCurrent() &&
      !getPinUnavailableReason(capture.path)
    const initiallyEligible = eligible()
    const stop = watch([capture.isCurrent, eligible], ([current, canPin]) => {
      if (!current || (initiallyEligible && !canPin)) {
        cancel()
        return
      }
      preview.eligible = canPin
      if (!canPin) preview.target = null
    }, { flush: 'sync' })
    active = { capture, eligible, cancelDrag, listeners, stop }
    preview.eligible = eligible()
    if (navigator.pointerEnabled) {
      window.addEventListener('pointermove', move, options)
      window.addEventListener('pointerup', release, options)
      window.addEventListener('pointercancel', cancel, options)
    } else {
      window.addEventListener('mousemove', move, options)
      window.addEventListener('mouseup', release, options)
      window.addEventListener('touchstart', (event) => {
        if (event.touches.length > 1) cancel()
      }, options)
      window.addEventListener('touchmove', move, options)
      window.addEventListener('touchend', release, options)
      window.addEventListener('touchcancel', cancel, options)
    }
    // Chromium blurs a focused tab when Dragula moves it in the strip.
    // Do not capture descendant blur events while watching window deactivation.
    window.addEventListener('blur', cancel, { signal: listeners.signal })
    window.addEventListener('keydown', onKey, options)
  }

  return { start, end, cancel }
}
