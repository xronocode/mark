// FILE: src/renderer/src/store/pinned.js
// VERSION: 1.2.0
// START_MODULE_CONTRACT
//   PURPOSE: Maintain the editor window's view of committed, manually ordered pinned file paths.
//   SCOPE: Coalesced hydration, path-keyed pin/unpin/reorder intents, localized persistence failure and guarded retry, known missing path cache.
//   DEPENDS: pinia, ipc/runtime (ipcPrefs), i18n, services/notification.
//   LINKS: components/sideBar/fileSections.vue; contextMenu/tabs; .grace/changes/active/C-SIDEBAR-FILES-RECENTS T-020/T-050; .grace/graph/runtime.xml M-011; .grace/verification/runtime.xml V-M-011.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   PINNED_FILES_KEY - the ipcPrefs persistence key ('pinnedFiles').
//   usePinnedStore - Pinia store factory for committed pins, availability and intent actions.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   LAST_CHANGE: C-SIDEBAR-FILES-RECENTS: latch an invalidated intent across a failed write and its retry.
//   v1.2.0 - 2026-12-03 C-SIDEBAR-FILES-RECENTS: reconcile backend results by reading committed preferences; retry only the latest local intent.
//   v1.0.0 - 2026-10-16 C-51 T-002: initial persisted manual order and verbatim path identity.
// END_CHANGE_SUMMARY

import { defineStore } from 'pinia'
import { watch } from 'vue'
import { ipcPrefs } from '../ipc/runtime'
import { t } from '../i18n'
import notice from '../services/notification'

export const PINNED_FILES_KEY = 'pinnedFiles'

const sanitizePinnedList = (raw) => Array.isArray(raw)
  ? [...new Set(raw.filter((entry) => typeof entry === 'string' && entry))]
  : []

const reads = new WeakMap()
const pinGuardStops = new WeakMap()
const availabilityChecks = new WeakMap()
const KNOWN_MISSING_LIMIT = 128

export const usePinnedStore = defineStore('pinned', {
  state: () => ({
    pinnedFiles: [],
    knownMissingPaths: new Set(),
    pinMutationSequence: 0,
    retryPinMutation: null
  }),

  getters: {
    isPinned: (state) => (pathname) =>
      typeof pathname === 'string' && state.pinnedFiles.includes(pathname),
    isKnownMissing: (state) => (pathname) => state.knownMissingPaths.has(pathname),
    pinWriteFailed: (state) => state.retryPinMutation !== null
  },

  actions: {
    SET_PATH_AVAILABILITY(pathname, availability) {
      availabilityChecks.get(this)?.delete(pathname)
      const paths = this.knownMissingPaths
      paths.delete(pathname)
      if (availability !== 'missing') return
      paths.add(pathname)
      if (paths.size > KNOWN_MISSING_LIMIT) paths.delete(paths.values().next().value)
    },

    async CHECK_PATH_AVAILABILITY(pathname, read, isCurrent) {
      let pending = availabilityChecks.get(this)
      if (!pending) {
        pending = new Map()
        availabilityChecks.set(this, pending)
      }
      const check = {}
      pending.set(pathname, check)
      try {
        const status = await read(pathname)
        if (pending.get(pathname) !== check || !isCurrent()) return null
        if (status !== 'unavailable') this.SET_PATH_AVAILABILITY(pathname, status)
        return status
      } finally {
        if (pending.get(pathname) === check) pending.delete(pathname)
      }
    },

    LOAD_PINNED_FILES() {
      const pending = reads.get(this)
      if (pending) {
        pending.generation += 1
        return pending.result
      }

      const read = { generation: 0, result: null }
      reads.set(this, read)
      read.result = (async () => {
        try {
          let generation
          do {
            generation = read.generation
            try {
              const raw = await ipcPrefs.get(PINNED_FILES_KEY)
              if (generation === read.generation) this.pinnedFiles = sanitizePinnedList(raw)
            } catch {
              console.debug('[PinnedStore][LOAD_PINNED_FILES][BLOCK_LOAD_FAILED]')
            }
          } while (generation !== read.generation)
          return this.pinnedFiles
        } finally {
          reads.delete(this)
        }
      })()
      return read.result
    },

    async APPLY_PIN_INTENT(intent, isCurrent = () => true) {
      if (!isCurrent()) return 'cancelled'
      const sequence = ++this.pinMutationSequence
      this.retryPinMutation = null
      pinGuardStops.get(this)?.()
      let invalidated = false
      // Keep observing through a failed write while Retry owns the intent.
      // A path that leaves and returns must not revive that old action.
      const stop = watch(isCurrent, (current) => {
        if (!current) invalidated = true
      }, { flush: 'sync', once: true })
      pinGuardStops.set(this, stop)
      const releaseGuard = () => {
        stop()
        if (pinGuardStops.get(this) === stop) pinGuardStops.delete(this)
      }
      let changed
      try {
        changed = await ipcPrefs.mutatePin(intent)
      } catch {
        await this.LOAD_PINNED_FILES()
        console.warn('[PinnedStore][APPLY_PIN_INTENT][BLOCK_PERSIST_FAILED]')
        if (this.pinMutationSequence === sequence) {
          this.retryPinMutation = () => {
            releaseGuard()
            return this.APPLY_PIN_INTENT(intent, () => !invalidated && isCurrent())
          }
          notice.notify({
            source: 'pinned',
            type: 'warning',
            title: t('sideBar.pinned.writeFailedTitle'),
            message: t('sideBar.pinned.writeFailedBody'),
            actions: [{
              label: t('sideBar.pinned.retryWrite'),
              handler: () => {
                if (this.pinMutationSequence === sequence) return this.RETRY_PIN_MUTATION()
              }
            }]
          })
        } else releaseGuard()
        return 'failed'
      }
      releaseGuard()
      await this.LOAD_PINNED_FILES()
      return changed ? 'changed' : 'unchanged'
    },

    async RETRY_PIN_MUTATION() {
      const retry = this.retryPinMutation
      this.retryPinMutation = null
      return (await retry?.()) === 'changed'
    },

    async PIN_FILE(pathname) {
      if (typeof pathname !== 'string' || !pathname) return false
      return (await this.APPLY_PIN_INTENT({ kind: 'set', path: pathname, pinned: true })) === 'changed'
    },

    async UNPIN_FILE(pathname) {
      if (typeof pathname !== 'string' || !pathname) return false
      return (await this.APPLY_PIN_INTENT({ kind: 'set', path: pathname, pinned: false })) === 'changed'
    },

    async TOGGLE_PIN(pathname) {
      if (this.isPinned(pathname)) {
        return !(await this.UNPIN_FILE(pathname))
      }
      return this.PIN_FILE(pathname)
    },

    async MOVE_PINNED({ from, to }) {
      const list = this.pinnedFiles
      if (!Number.isInteger(from) || !Number.isInteger(to) ||
          !list[from] || !list[to] || from === to) {
        return false
      }
      return this.MOVE_PINNED_BY_PATH({
        path: list[from],
        destination: list[to],
        position: from < to ? 'after' : 'before'
      })
    },

    async MOVE_PINNED_BY_PATH({ path, destination, position }) {
      return (await this.APPLY_PIN_INTENT({ kind: 'move', path, destination, position })) === 'changed'
    }
  }
})
