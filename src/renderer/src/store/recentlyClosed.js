// FILE: src/renderer/src/store/recentlyClosed.js
// VERSION: 1.2.0
// START_MODULE_CONTRACT
//   PURPOSE: Pinia store for the FIX-009 current-run "Recently closed"
//            tab history — a bounded, session-scoped (memory-only) list
//            of restorable saved-file tabs closed since this window
//            started, powering the tab-strip recovery button, the
//            welcome-screen recovery block and the ⇧⌘T chord.
//   SCOPE: RECORD_CLOSE (dedup-by-pathname to the newest close, bound
//          25), CONSUME on any open arrival, REOPEN_ONE / REOPEN_NEWEST /
//          REOPEN_ALL (deterministic strip order, active-tab metadata,
//          tri-state stat verdicts — an entry drops ONLY on a confirmed
//          missing verdict; a cannot-tell verdict keeps the entry behind
//          its own localized notice, recent.recentlyClosed.
//          unverifiedNotice / someUnverifiedNotice), CLEAR; validated pending format choices
//          survive recovery without text or old disk checkpoints.
//   DEPENDS: pinia, ipc/runtime (ipcFs), services/notification,
//            i18n, bus-free (opening goes through the mt::open-file IPC
//            path exactly like every other open surface).
//   LINKS: store/editor.js FORCE_CLOSE_TAB (record funnel) and
//          bootstrap-ipc.js mt::open-new-tab (consume funnel);
//          components/editorWithTabs/tabs.vue (the popover renders inline — teleported past the strip clip; no separate popover module);
//          components/recent/index.vue; commands/index.js
//          file.reopen-closed-tab; .grace/changes/archive/
//          C-FIX-009-RECENTLY-CLOSED; .grace/graph/runtime.xml M-011;
//          .grace/verification/runtime.xml V-M-011.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   RECENTLY_CLOSED_MAX - bound of retained entries (25).
//   useRecentlyClosedStore - Pinia store factory (state/getters/actions below).
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-12-11 2.9.2 review: CONSUME takes the open arrival time and keeps a close of the same file recorded while that open was still arriving.
//   - 2026-12-05 C-EDITOR-MULTIWINDOW: consume history entries only for native reopen successes and select the document reported by the batch receipt.
//   - 2026-11-21 C-DOCS-SYNC: C-FIX-009-RECENTLY-CLOSED link repointed to .grace/changes/archive/ (the change archived); no behavior change.
//   - 2026-11-23 C-SESSION-DURABILITY: the stat verdict in REOPEN_ONE /
//     REOPEN_ALL is the shared exported tri-state statFileExists (the
//     filePositionStore discipline) — an entry drops ONLY on a confirmed
//     missing verdict (isFile:false or an MT_FS_NOT_FOUND-coded
//     rejection); a cannot-tell verdict (EACCES, evicted volume, IPC
//     hiccup, flagless answer, no capability) keeps the entry behind its
//     own localized notice (new recent.recentlyClosed.unverifiedNotice /
//     someUnverifiedNotice keys, all ten locales) and never erases a
//     recoverable entry. missing counts confirmed-missing only; the
//     REOPEN_ALL empty-list early return keeps its exact
//     { reopened: 0, missing: 0 } shape without an active key; the
//     BLOCK_REOPEN_ALL marker gains an unverified=N count field.
//   LAST_CHANGE: v1.1.0 - 2026-11-23 C-SESSION-DURABILITY (tri-state
//     verdicts + the transient notice keys).
//   v1.0.0 - 2026-10-21 C-FIX-009-RECENTLY-CLOSED: initial
//     store. Memory-only by design — "clear it on the next cold launch"
//     holds by construction; nothing here persists.
// END_CHANGE_SUMMARY

import { defineStore } from 'pinia'
import { captureRestoredFormat } from '../util/documentFormat'
import { statFileExists } from '../util/filePositionStore'
import notice from '../services/notification'
import i18n from '../i18n'

// Owner decision (2.5.x-next, FIX-009): the list is bounded. 25 keeps a
// long closing run recoverable while every operation stays trivially
// cheap and the popover scrolls.
export const RECENTLY_CLOSED_MAX = 25

// Entry shape: { pathname, filename, stripIndex, wasActive, root, closedAt }
// - stripIndex: the closed tab's position in the strip at close time —
//   REOPEN_ALL reopens in ascending order so the strip comes back the
//   way it was, regardless of the order the tabs were closed in.
// - wasActive: the tab was the selected one at close time; the newest
//   such entry becomes the active tab after Reopen all.
// - root: workspace root pathname the file sat under ('' when none) —
//   display metadata only; a removed root never blocks reopening.
const makeEntry = (input) => ({
  pathname: String(input.pathname || ''),
  filename: String(input.filename || ''),
  stripIndex: Number.isFinite(input.stripIndex) ? input.stripIndex : 0,
  wasActive: !!input.wasActive,
  root: String(input.root || ''),
  closedAt: Number.isFinite(input.closedAt) ? input.closedAt : Date.now(),
  ...(() => { try { return { restoredFormat: captureRestoredFormat(input.restoredFormat) } } catch { return {} } })()
})

function reopenOptions(entry) {
  return entry.restoredFormat ? { restoredFormat: captureRestoredFormat(entry.restoredFormat) } : {}
}

async function reopenClosedFiles(entries, selectFallback = false) {
  if (!entries.length) return { reopened: [], selectedIndex: null }
  if (window.electron.reopenClosedFiles) {
    try {
      return await window.electron.reopenClosedFiles(entries.map(entry => ({
        pathname: entry.pathname, wasActive: entry.wasActive, ...reopenOptions(entry)
      })))
    } catch (error) {
      console.warn('[RecentlyClosed][reopen][BLOCK_REOPEN_FAILED]', error)
      return { reopened: [], selectedIndex: null }
    }
  }

  // Older host bridges deliver the selection through the invoking editor.
  const reopened = []
  let selectedIndex = null
  for (const [index, entry] of entries.entries()) {
    try {
      await window.electron.ipcRenderer.invoke('mt::open-file', entry.pathname, reopenOptions(entry))
      reopened.push(true)
      if (entry.wasActive || !entries[selectedIndex]?.wasActive) selectedIndex = index
    } catch (error) {
      console.warn('[RecentlyClosed][reopen][BLOCK_REOPEN_FAILED]', error)
      reopened.push(false)
    }
  }
  if (selectedIndex !== null && selectFallback) {
    const { default: bus } = await import('../bus')
    bus.emit('mt::recently-closed-select', { pathname: entries[selectedIndex].pathname })
  }
  return { reopened, selectedIndex }
}

export const useRecentlyClosedStore = defineStore('recentlyClosed', {
  state: () => ({
    // Newest close first (index 0 = ⇧⌘T's next candidate).
    entries: []
  }),

  getters: {
    count: (state) => state.entries.length,
    isEmpty: (state) => state.entries.length === 0,
    newest: (state) => state.entries[0] || null
  },

  actions: {
    // START_BLOCK_RECORD_CLOSE
    // Dedup rule (owner): a repeatedly closed pathname keeps only its
    // NEWEST entry — the older close is replaced, not stacked. Newest
    // stays at the head so ⇧⌘T and the popover always lead with the
    // most recent close.
    RECORD_CLOSE(input) {
      const entry = makeEntry(input)
      if (!entry.pathname) return
      this.entries = [entry, ...this.entries.filter((e) => e.pathname !== entry.pathname)]
        .slice(0, RECENTLY_CLOSED_MAX)
    },
    // END_BLOCK_RECORD_CLOSE

    // Any open path (popover, ⇧⌘T, Reopen all, Recent files, dialog,
    // drag-drop, clipboard) lands in mt::open-new-tab; consuming there
    // makes the entry vanish from every surface reactively.
    // arrivedAt (optional): when the open arrival began. A close recorded
    // at or after that moment happened while the tab was still arriving,
    // so it is a newer close of that tab and stays in the history.
    CONSUME(pathname, requestedEntry, arrivedAt) {
      if (!pathname) return
      this.entries = this.entries.filter((entry) =>
        entry.pathname !== pathname || (requestedEntry && entry !== requestedEntry) ||
        (Number.isFinite(arrivedAt) && entry.closedAt >= arrivedAt)
      )
    },

    CLEAR() {
      this.entries = []
    },

    // START_BLOCK_REOPEN_ONE
    // Missing-file handling (C-SESSION-DURABILITY): the verdict is the
    // shared tri-state stat (true / false = CONFIRMED not-a-file,
    // including MT_FS_NOT_FOUND-coded rejections / undefined = cannot
    // tell). A confirmed-missing verdict keeps today's exact drop
    // behavior (drop + missingNotice + the basename-only marker). A
    // cannot-tell verdict (EACCES, evicted volume, IPC hiccup, flagless
    // answer, no stat capability) NEVER erases a recoverable entry: it
    // stays in the list, nothing opens, and the transient state surfaces
    // through its own localized notice — a failure class never
    // masquerades as a confirmed deletion. The entry is consumed only
    // after a successful open request, so a failed invoke keeps it
    // recoverable.
    async REOPEN_ONE(entry) {
      if (!entry?.pathname) return false
      const verdict = await statFileExists(entry.pathname)
      if (verdict === undefined) {
        notice.notify({
          title: i18n.global.t('recent.recentlyClosed.title'),
          message: i18n.global.t('recent.recentlyClosed.unverifiedNotice', { name: entry.filename || entry.pathname }),
          type: 'warning',
          time: 6000
        })
        console.info(
          // Basename only in markers — the repo logging convention keeps
          // full paths out of the console (bootstrap-ipc's
          // BLOCK_NEW_TAB_RECEIVED does the same).
          `[RecentlyClosed][REOPEN_ONE][BLOCK_REOPEN_UNVERIFIED] file=${entry.filename || entry.pathname.split('/').pop()}`
        )
        return false
      }
      if (verdict === false) {
        this.CONSUME(entry.pathname, entry)
        notice.notify({
          title: i18n.global.t('recent.recentlyClosed.title'),
          message: i18n.global.t('recent.recentlyClosed.missingNotice', { name: entry.filename || entry.pathname }),
          type: 'warning',
          time: 6000
        })
        console.info(
          `[RecentlyClosed][REOPEN_ONE][BLOCK_REOPEN_MISSING] file=${entry.filename || entry.pathname.split('/').pop()}`
        )
        return false
      }
      const receipt = await reopenClosedFiles([entry])
      if (receipt?.reopened?.[0] !== true) return false
      this.CONSUME(entry.pathname, entry)
      return true
    },
    // END_BLOCK_REOPEN_ONE

    REOPEN_NEWEST() {
      if (this.isEmpty) return Promise.resolve(false)
      return this.REOPEN_ONE(this.newest)
    },

    // START_BLOCK_REOPEN_ALL
    // Reopen in ascending strip order. The native route selects the
    // rightmost successfully reopened active entry, or the last success.
    // C-SESSION-DURABILITY: the same single concurrent stat pass, now
    // classified with the shared tri-state verdict. true opens; false =
    // CONFIRMED missing is dropped up front, counted in missing and
    // reported by the existing combined notice; undefined = cannot tell
    // is neither opened nor consumed — the entry stays in the list for
    // the next attempt and is reported by its own localized notice
    // (missing counts confirmed-missing only; the return shape keys stay
    // exactly { reopened, missing, active }).
    async REOPEN_ALL() {
      if (this.isEmpty) return { reopened: 0, missing: 0 }
      const ordered = [...this.entries].sort((a, b) => a.stripIndex - b.stripIndex)
      const verdicts = await Promise.all(ordered.map((e) => statFileExists(e.pathname)))
      const live = ordered.filter((_, i) => verdicts[i] === true)
      const missingEntries = ordered.filter((_, i) => verdicts[i] === false)
      const unverifiedEntries = ordered.filter((_, i) => verdicts[i] === undefined)
      const missing = missingEntries.length
      // Confirmed-missing files are dropped up front: a path that is
      // gone has nothing left to recover, so it must not linger in the
      // list. A cannot-tell entry keeps its place — a transient failure
      // must never erase a recoverable entry.
      for (const entry of missingEntries) this.CONSUME(entry.pathname, entry)
      const receipt = await reopenClosedFiles(live, true)
      let reopenedCount = 0
      live.forEach((entry, index) => {
        if (receipt?.reopened?.[index] !== true) return
        reopenedCount++
        this.CONSUME(entry.pathname, entry)
      })
      const activeTarget = live[receipt?.selectedIndex]
      if (missing > 0) {
        notice.notify({
          title: i18n.global.t('recent.recentlyClosed.title'),
          message: i18n.global.t('recent.recentlyClosed.someMissingNotice', { count: missing }),
          type: 'warning',
          time: 6000
        })
      }
      if (unverifiedEntries.length > 0) {
        notice.notify({
          title: i18n.global.t('recent.recentlyClosed.title'),
          message: i18n.global.t('recent.recentlyClosed.someUnverifiedNotice', { count: unverifiedEntries.length }),
          type: 'warning',
          time: 6000
        })
      }
      console.info(
        `[RecentlyClosed][REOPEN_ALL][BLOCK_REOPEN_ALL] reopened=${reopenedCount} missing=${missing} unverified=${unverifiedEntries.length}` +
          (activeTarget ? ` active=${activeTarget.filename || activeTarget.pathname.split('/').pop()}` : '')
      )
      return { reopened: reopenedCount, missing, active: activeTarget?.pathname || null }
    }
    // END_BLOCK_REOPEN_ALL
  }
})
