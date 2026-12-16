// MODULE_CONTRACT
//   PURPOSE: Boot-time Tauri event listener registration. Replaces the
//            per-action `ipcRenderer.on()` pattern in store/preferences.js,
//            store/index.js, i18n/index.js with a SINGLE registration
//            call at app boot. Eliminates the listener-race bug that
//            produced the theme-broken-after-Settings-click smoke
//            regression.
//   SCOPE:   Only listeners that need to fire BEFORE any invoke() can
//            arrive (cross-window broadcasts + initial-state pushes
//            from main process). Per-component listeners that fire
//            AFTER user interaction stay in their component as bus.on
//            or local listen() calls.
//   DEPENDS: Vue watch, @tauri-apps/api/event, @tauri-apps/api/core, @tauri-apps/api/window,
//            services/notification,
//            util/bookmarkPersistenceWarning, pinia stores
//            (preferences, project, editor) and the dynamically imported
//            store/recentlyClosed (C-FIX-009: the mt::open-new-tab
//            arrival consumes the matching closed-tab history entry).
//   LINKS:   .grace/verification/runtime.xml V-M-011 scenario-75 and
//            V-M-025 (pending-opens markers); the GRACE 3
//            verification-plan.xml V-Phase-Bclean-W1 reference is
//            retained as migration provenance.
//
// CHANGE_SUMMARY:
//   - 2.9.2 review: mt::open-new-tab passes its arrival time to the closed-tab consume, so closing the tab before the arrival finishes keeps its history entry.
//   - C-EDITOR-MULTIWINDOW: sync the New Window menu label when the active translation changes.
//   - C-COLD-OPEN-POSITION-SNAPSHOT: prune positions after successful startup adoption.
//   - C-EDITOR-MULTIWINDOW: drop stale native preference broadcasts before any view refresh.
//   - C-EDITOR-MULTIWINDOW T-003: discard an unconfirmed tab only through the ticket-aware store action.
//   - C-EDITOR-MULTIWINDOW: cover bookmark warning recovery in a ready secondary editor.
//   - 2026-12-05 C-EDITOR-MULTIWINDOW: register native Close before reporting editor readiness.
//   - 2026-11-15 C-BOOKMARK-PERSISTENCE-DURABILITY: queued permission warnings
//     recover after pending opens and on content-free live wakeups.
//   - 2026-11-11 C-METADATA-SAVE-SAFETY: shared strict-open refusal notification;
//     unchanged parallel drain and successful tab arrival ordering.
//   - 2026-10-25 C-FILE-POSITION-MEMORY: the mt::open-new-tab arrival
//                awaits the now-async NEW_TAB_WITH_CONTENT (position
//                restore leg) so the recently-closed consume and the
//                watchMode/diffMode/previewMode flags resolve against the
//                created tab id instead of racing an empty store.
//   - 2026-10-21 C-FIX-009-RECENTLY-CLOSED: the mt::open-new-tab arrival
//                consumes a matching closed-tab history entry — every
//                open surface (popover, ⇧⌘T, Reopen all, Recent files,
//                dialog, drag-drop, clipboard) funnels through this
//                handler, so the recovery list can never go stale.
//   - 2026-05-09 W1 initial: prefs broadcast + window-active-status +
//                language-changed listeners.
//   - 2026-05-09 audit-M-1: delete 37 dead listeners (24 menu-driven +
//                13 never-wired); see docs/path-b-clean-audit.md
//   - 2026-05-10 M-025 perf-pending-opens-parallel: relocate
//                mt_drain_pending_opens invoke from inside the
//                mt::bootstrap-editor handler (sequential after Vue mount
//                + IPC roundtrip) to setupIpcListeners() top-level
//                (parallel with Vue mount). Saves ~150ms cold-launch on
//                Finder double-click. Adds BLOCK_LISTENERS_READY,
//                BLOCK_DRAIN_INVOKED, BLOCK_DRAIN_RESPONSE_RECEIVED,
//                BLOCK_DRAIN_EMPTY, BLOCK_NEW_TAB_RECEIVED markers with
//                elapsed_ms (window.__BOOT_T0__ anchor when present, else
//                performance.now() origin). See V-M-025 ordering invariants.

import { watch } from 'vue'
import { listen } from '@tauri-apps/api/event'
import { invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import bus from './bus'
import { setLanguage, t } from './i18n'
import notice from './services/notification'
import { createBookmarkPersistenceWarningDrain } from './util/bookmarkPersistenceWarning'
import { loadFilePosition } from './util/filePositionStore'
import { ipcFs } from './ipc/runtime'
import { ipcInvoke } from './ipc/contract'
import { listenEditorEvent } from './ipc/contract/listener'
import { initTextOpsListener } from './components/extensionGallery/textOps'
import { createCliHandlers, installCliBridge } from './util/cliBridge'

let installed = false
let installPromise = null

/**
 * V-M-025/V-M-030: render `elapsed_ms` for boot-stage markers.
 * Uses window.__BOOT_T0__ (set in index.html <head>) as origin when
 * available. Falls back to a module-local origin so the marker still
 * renders in non-browser test environments (jsdom may or may not have
 * window.__BOOT_T0__ depending on the test setup).
 */
const _BOOT_FALLBACK_T0 =
  (typeof performance !== 'undefined' && typeof performance.now === 'function')
    ? performance.now()
    : 0
const _elapsedMs = () => {
  const t0 =
    (typeof window !== 'undefined' && typeof window.__BOOT_T0__ === 'number')
      ? window.__BOOT_T0__
      : _BOOT_FALLBACK_T0
  const now =
    (typeof performance !== 'undefined' && typeof performance.now === 'function')
      ? performance.now()
      : 0
  // performance.now() and window.__BOOT_T0__ share the same time origin
  // (DOMHighResTimeStamp), so subtracting yields elapsed-since-origin.
  return Math.max(0, Math.round(now - t0))
}

/**
 * Defensive: confirm a Pinia instance is currently active. setupIpcListeners
 * MUST run after `app.use(pinia)` (see main.js); if a future regression
 * inverts that order, several `useFooStore()` calls below would throw with
 * a non-obvious "no active Pinia" error. This wrapper logs
 * BLOCK_PINIA_NOT_READY first so the failure is greppable.
 */
const _safeUseStore = async (label, importer) => {
  try {
    const mod = await importer()
    return mod
  } catch (err) {
    console.error(
      `[boot][pending_opens][BLOCK_PINIA_NOT_READY elapsed_ms=${_elapsedMs()}] store=${label}`,
      err
    )
    throw err
  }
}

/**
 * Register every Tauri event listener that the app needs at boot.
 * Idempotent — second call is a no-op + warning. The Tauri-side
 * unlisten handles are NOT collected (app-lifetime listeners; freed
 * on process exit).
 *
 * Boot-stage contract: this function MUST resolve before any
 * `invoke()` call that could trigger a backend broadcast. Otherwise
 * the broadcast lands before the listener is ready and the event is
 * lost.
 *
 * V-M-025: drain order — register every listener first
 * (`Promise.all([...])`), emit BLOCK_LISTENERS_READY, THEN invoke
 * `mt_drain_pending_opens`. This guarantees the renderer's
 * mt::open-new-tab listener is live before the backend emits, and runs
 * the drain in parallel with Vue mount (the caller in main.js does NOT
 * await this Promise — it returns to mount the app).
 */
const setupIpcListenersImpl = async () => {
  if (installed) {
    console.warn('[boot][ipc] setupIpcListeners called twice — ignoring')
    return
  }
  // Lazy-import Pinia stores so they're created in the calling app
  // context (must run AFTER app.use(pinia) but BEFORE app.mount).
  const prefsMod = await _safeUseStore('preferences', () =>
    import('./store/preferences')
  )
  const projectMod = await _safeUseStore('project', () => import('./store/project'))
  const editorMod = await _safeUseStore('editor', () => import('./store/editor'))
  const { usePinnedStore } = await _safeUseStore('pinned', () => import('./store/pinned'))
  const { usePreferencesStore } = prefsMod
  const { useProjectStore } = projectMod
  const { useEditorStore } = editorMod

  const prefs = usePreferencesStore()
  const projectStore = useProjectStore()
  const editorStore = useEditorStore()
  const label = getCurrentWindow().label
  const isEditor = label === 'main' || label.startsWith('editor-')
  const drainBookmarkWarning = isEditor
    ? createBookmarkPersistenceWarningDrain({
      invoke, notify: (options) => notice.notify(options), translate: t
    })
    : null

  // C-15 T-M5: fetch build capabilities once at boot — MAS builds hide
  // sandbox-hostile surfaces (command registry + settings UI). The store
  // keeps fail-open desktop defaults, so the gate only prunes when the
  // backend explicitly reports app-store. Optional-chain: test doubles
  // of the store predate this action and must not break listener setup.
  Promise.resolve(prefs.FETCH_BUILD_MODE?.())
    .then(() => {
      if (typeof prefs.buildCapabilities === 'object' && prefs.buildCapabilities) {
        return import('./commands').then(({ applyCapabilityGate }) => {
          applyCapabilityGate(prefs.buildCapabilities)
        })
      }
      return undefined
    })
    .catch(() => {
      // capability fetch is best-effort; boot must not depend on it
    })

  // Register every listener in parallel. Promise.all guarantees we have
  // ALL handlers wired before BLOCK_LISTENERS_READY fires; the V-M-025
  // ordering invariant requires this to precede BLOCK_DRAIN_INVOKED.
  const registrations = [
    // mt::user-preference — fires on every cross-window pref change
    // (broadcast from backend mt_set_user_preference). When Settings
    // window changes theme, editor window receives this and updates.
    ...(drainBookmarkWarning ? [listenEditorEvent('mt::bookmark-persistence-warning', drainBookmarkWarning)] : []),
    // C-AGENT-CLI: answer `mark cli` requests routed to this editor window.
    ...(isEditor
      ? [installCliBridge({
          listenEditorEvent,
          ipcInvoke,
          handlers: createCliHandlers({
            editor: editorStore,
            project: projectStore,
            pinned: { isKnownMissing: (path) => usePinnedStore().isKnownMissing(path) },
            bus,
            readFile: (path) => ipcFs.read(path)
          })
        })]
      : []),
    listen('mt::user-preference', (event) => {
      const payload = event?.payload
      if (!payload || typeof payload !== 'object' || Array.isArray(payload)) return
      const snapshot = Object.prototype.hasOwnProperty.call(payload, 'preferencesRevision')
        ? prefs.ACCEPT_NATIVE_PREFERENCE_SNAPSHOT(payload)
        : payload
      if (!snapshot) return
      prefs.SET_USER_PREFERENCE(snapshot)
      if (Object.prototype.hasOwnProperty.call(snapshot, 'tabBarVisibility')) {
        void prefs.REFRESH_TAB_BAR_VISIBILITY?.()
      }
    }),

    // mt::current-language — language change broadcast
    listen('mt::current-language', (event) => {
      const lang = event?.payload
      if (typeof lang === 'string' && lang) {
        void setLanguage(lang)
        bus.emit('language-changed', lang)
      }
    }),

    // tree-walk events from open-folder backend. Streamed during recursive
    // walk; the store COALESCES them (C-MULTI-SOURCE-WORKSPACE fix wave —
    // a whole cloud drive froze the webview when each of ~30k events was
    // folded synchronously) and folds each batch into the sidebar tree
    // via _processTreeEvent.
    listenEditorEvent('mt::update-object-tree', (event) => {
      const payload = event?.payload
      if (payload && typeof payload === 'object' && payload.type) {
        projectStore.ENQUEUE_TREE_EVENT(payload)
      }
    }),

    // Per-tab batch-save events. Single-tab save flow folds these into
    // the invoke return (FILE_SAVE etc.), but mt_save_and_close_tabs
    // still emits per-tab during batch close. Boot-time registration so
    // cross-window batch saves (e.g., another window's "Save All" flow)
    // update this window's tab state correctly.
    listen('mt::tab-saved', () => { /* Uncorrelated legacy event: no authority. */ }),
    listen('mt::tab-save-failure', (event) => {
      // Backend emits as Vec<(String, String)> tuple; serializes to
      // [id, msg]. event.payload may be either array shape or object.
      const p = event?.payload
      let id = ''
      let msg = ''
      if (Array.isArray(p)) {
        id = String(p[0] || '')
        msg = String(p[1] || '')
      } else if (p && typeof p === 'object') {
        id = String(p.id || '')
        msg = String(p.msg || p.message || '')
      }
      if (id) editorStore.APPLY_TAB_SAVE_FAILURE(id, msg)
    }),
    listen('mt::set-pathname', () => { /* Path adoption requires an owned invoke result. */ }),

    // Editor-event listeners. Live channels: bootstrap-editor +
    // open-new-tab. Other editor listeners (close-tab, tab-cycle,
    // switch-tab, new-untitled-tab, screenshot) were deleted in audit-M-1:
    // those flow through mt::menu-invoked → install-menu-bridge.js and
    // have no direct backend emitter.
    //
    // M-025: the drain invoke that was here previously is now hoisted
    // out of this handler to setupIpcListeners() top-level (below).
    // bootstrap-editor stays a thin APPLY_BOOTSTRAP_EDITOR forwarder.
    listenEditorEvent('mt::bootstrap-editor', (event) => {
      if (event?.payload) editorStore.APPLY_BOOTSTRAP_EDITOR(event.payload)
    }),
    ...(isEditor ? [
      // Native Close can arrive as soon as the pending-open handshake marks this editor ready.
      listenEditorEvent('mt::ask-for-close', (event) => {
        void editorStore.APPLY_WINDOW_CLOSE(event?.payload)
      }),
      listenEditorEvent('mt::prepare-app-quit', (event) => {
        void editorStore.PREPARE_APP_QUIT(event?.payload?.request)
      }),
      listenEditorEvent('mt::cancel-app-quit', (event) => {
        editorStore.CANCEL_APP_QUIT(event?.payload?.request)
      }),
      listenEditorEvent('mt::restore-editor-folders', async (event) => {
        const { token, folders } = event?.payload || {}
        if (typeof token !== 'string' || !Array.isArray(folders)) return
        let count = 0
        for (const path of folders) {
          if (typeof path !== 'string') continue
          try {
            await projectStore.OPEN_RECENT_FOLDER(path)
            if (projectStore.projectTrees.some(root => window.fileUtils.isSamePathSync(root.pathname, path))) {
              count++
            }
          } catch (error) {
            console.warn('[boot][session][BLOCK_RESTORE_FOLDER_FAILED]', error)
          }
        }
        await invoke('mt_confirm_editor_restore_folders', { token, count })
      }),
      listenEditorEvent('mt::open-file-failed', (event) => {
        const { code, openTicket, notify } = event?.payload || {}
        if (typeof openTicket === 'string') editorStore.REJECT_UNCONFIRMED_OPEN(openTicket)
        if (notify !== false) editorStore._notifyFileOpenError(code)
      }),
      listenEditorEvent('mt::activate-owned-document', (event) => {
        const { pathname, openTicket } = event?.payload || {}
        if (typeof pathname !== 'string') return
        const tab = editorStore.tabs.find(file => typeof openTicket === 'string'
          ? file.nativeOpenTicket === openTicket
          : window.fileUtils.isSamePathSync(file.pathname, pathname))
        if (tab) editorStore.UPDATE_CURRENT_FILE(tab)
      }),
      listenEditorEvent('mt::open-new-tab', async (event) => {
        // Taken before the tab exists: a close of this tab during the awaits
        // below must survive the history consume at the end of the arrival.
        const arrivedAt = Date.now()
        // V-M-025 trace: every tab arrival (drain OR direct-emit) emits
        // this marker so invariant (3)/(6) — "every queued path appears
        // in exactly one NEW_TAB_RECEIVED" — is grep-checkable.
        const _p = event?.payload
        const _basename =
          _p && typeof _p === 'object' && typeof _p.pathname === 'string'
            ? String(_p.pathname).split('/').pop() || _p.pathname
            : '<no-path>'
        const _previewModeFlag =
          _p && typeof _p === 'object' && typeof _p.previewMode === 'boolean'
            ? _p.previewMode
            : false
        // eslint-disable-next-line no-console
        console.log(
          `[boot][pending_opens][BLOCK_NEW_TAB_RECEIVED elapsed_ms=${_elapsedMs()} path=${_basename} previewMode=${_previewModeFlag}]`
        )
        // FIX-002: attribute the sidebar-click open latency — when a click
        // mark exists, this diff covers the click → backend read → event
        // arrival leg (tab creation itself is synchronous below).
        if (typeof window !== 'undefined' && typeof window.__openFileClickAt === 'number') {
          const sinceClick = Math.round(performance.now() - window.__openFileClickAt)
          // eslint-disable-next-line no-console
          console.log(
            `[boot][pending_opens][BLOCK_OPEN_FILE_ARRIVAL since_click_ms=${sinceClick} path=${_basename}]`
          )
          // Hand the arrival time to the tab-creation and first-paint
          // markers (editor store / editor.vue) — same renderer clock.
          window.__openFileArrivalAt = performance.now()
          window.__openFileClickAt = undefined
        }

        // v1 sent (markdownDocument, options, selected); via Tauri the
        // payload is a single object — pick fields tolerantly.
        const p = event?.payload
        if (!p || typeof p !== 'object') {
          // F-01: malformed payload (string / null / missing) — log marker
          // for verification and bail without touching tabs.
          // eslint-disable-next-line no-console
          console.debug('[editor][preview][BLOCK_PAYLOAD_INVALID reason=missing-field]')
          return
        }
        const markdownDocument =
          p.markdown !== undefined || p.pathname ? p : p.markdownDocument
        const options = p.options || {}
        const selected = typeof p.selected === 'boolean' ? p.selected : true
        const ticket = typeof p.openTicket === 'string' ? p.openTicket : null
        const acknowledge = (action) => ipcInvoke('mt::document::transition', { ticket, action }, {
          timeoutMs: Infinity
        })
        if (ticket && (!markdownDocument || !await acknowledge('begin'))) return

        let adopted
        try {
          if (markdownDocument) {
            // Wait for position restoration before confirming the local tab.
            adopted = await editorStore.NEW_TAB_WITH_CONTENT({
              markdownDocument, options, selected, ...(ticket ? { nativeOpenTicket: ticket } : {})
            })
          } else {
            editorStore.NEW_UNTITLED_TAB({})
          }
        } catch (error) {
          if (ticket) await acknowledge('decline')
          throw error
        }
        if (ticket) {
          if (!adopted) {
            await acknowledge('decline')
            return
          }
          if (!await acknowledge('commit')) {
            editorStore.REJECT_UNCONFIRMED_OPEN(ticket)
            return
          }
          if (markdownDocument.pathname && Object.prototype.hasOwnProperty.call(markdownDocument, 'startupFilePosition')) {
            // Preserve normal pruning without waiting for it or moving the
            // already restored cursor when a later preference read finishes.
            void loadFilePosition(markdownDocument.pathname).catch((error) => {
              console.warn(`[editor][position][BLOCK_POSITION_PRUNE_FAILED] ${error}`)
            })
          }
        }
        // C-FIX-009-RECENTLY-CLOSED: every open path funnels through this
        // arrival, so an independently opened file consumes its closed-tab
        // history entry here (popover rows, ⇧⌘T, Reopen all, Recent files,
        // dialog, drag-drop and clipboard all land on mt::open-new-tab).
        // Harness contexts exercise this listener without an active pinia
        // (no UI history to update) — skip rather than fail the arrival.
        if (p.pathname) {
          try {
            const { useRecentlyClosedStore } = await import('./store/recentlyClosed')
            useRecentlyClosedStore().CONSUME(p.pathname, undefined, arrivedAt)
          } catch { /* no active pinia — nothing to consume */ }
        }
        const tabs = Array.isArray(editorStore.tabs) ? editorStore.tabs : []
        const targetTab = adopted ?? (selected ? editorStore.currentFile : tabs[tabs.length - 1])
        const targetTabId = targetTab?.id
        // M-022: preview-mode flag is set by Agent A's backend hook on
        // Finder/CLI-launched files. Apply AFTER tab creation so the new
        // tab id resolves through editorStore.currentFile (or the last
        // pushed tab when selected=false). We gate on the user pref so the
        // setting takes effect immediately without a relaunch.
        if (p.watchMode) {
          const tab = editorStore.tabs.find((item) => item.id === targetTabId)
          if (tab) tab.watchMode = true
        }
        if (p.diffMode) {
          const tab = editorStore.tabs.find((item) => item.id === targetTabId)
          if (tab) tab.diffMode = true
        }
        if (p.previewMode) {
          const { usePreferencesStore: _usePref } = await import('./store/preferences')
          const _prefs = _usePref()
          if (typeof p.previewMode !== 'boolean') {
            // eslint-disable-next-line no-console
            console.debug('[editor][preview][BLOCK_PAYLOAD_INVALID reason=wrong-type]')
            return
          }
          if (!_prefs.previewModeOnFinderOpen) return
          const newTabId = targetTabId
          if (newTabId) {
            // eslint-disable-next-line no-console
            console.log(`[editor][preview][BLOCK_PREVIEW_MODE tab=${newTabId} path=${_basename}]`)
            editorStore.APPLY_PREVIEW_MODE(newTabId, true)
          }
        }
        // Auto-detect .before sidecar: if file has a {path}.before neighbor
        // and diffMode wasn't explicitly set, auto-enable diff view.
        if (!p.diffMode && p.pathname) {
          ipcFs.stat(p.pathname + '.before').then((st) => {
            if (!st || !st.isFile) return
            const tab = editorStore.tabs.find((item) => item.id === targetTabId)
            if (tab && tab.pathname === p.pathname && !tab.diffMode) {
              // eslint-disable-next-line no-console
              console.log(`[editor][diff][BLOCK_AUTO_DIFF_TRIGGERED path=${_basename}]`)
              tab.diffMode = true
            }
          }).catch((err) => console.debug(`[editor][diff][BLOCK_BEFORE_STAT_FAILED path=${_basename}]`, err))
        }
      }),
    ] : []),

    // Live cross-window listener kept after audit-M-1. Other channels
    // (file-save{,-as}, move/rename-file, set-line-ending, window-zoom,
    // image-cache, export-success, context-menu,
    // spelling) were deleted: they are menu-driven and now flow through
    // mt::menu-invoked → install-menu-bridge.js, or have no backend
    // emitter at all.
    listen('mt::force-close-tabs-by-id', () => { /* Bare ids cannot close live documents. */ }),
    // C-1 fix: the legacy mt::update-file listener was dead. Backend
    // emits file-watcher events on mt::watch::event (see m013b/watch.rs);
    // the renderer subscribes through ipcWatch in project.js#ADD_PROJECT,
    // which translates kind=create/modify/remove into _processTreeEvent
    // + APPLY_FILE_CHANGE calls. No boot-time listener is needed for
    // file-watch — subscriptions are per-root and scoped to project life.

    // Additional listeners (listenForMain edit-action, about-dialog,
    // show-export-dialog, editor-paragraph-action, editor-format-action,
    // layout set-view-layout / toggle-view-layout-entry, commandCenter
    // keybindings-response / execute-command-by-id, notifications
    // show-notification / pandoc-not-exists) were deleted in audit-M-1:
    // all are either menu-driven (route through mt::menu-invoked →
    // install-menu-bridge.js) or have no Rust emitter. See
    // docs/path-b-clean-audit.md.

    // M-045 extension text operations (text.insert / text.transform).
    initTextOpsListener(),
  ]
  await Promise.all(registrations)
  installed = true
  // Retained legacy marker for backwards-compat with smoke-script grep.
  console.log('[boot][ipc][BLOCK_PREFS_LISTENER_REGISTERED]')
  console.log('[boot][ipc][BLOCK_ALL_LISTENERS_REGISTERED]')

  // V-M-025 invariant (1): LISTENERS_READY immediately precedes
  // DRAIN_INVOKED. Count includes the two extension text-operation listeners.
  console.log(
    `[boot][pending_opens][BLOCK_LISTENERS_READY elapsed_ms=${_elapsedMs()} count=${registrations.length + 1}]`
  )

  if (!isEditor) return

  // The native queue drains after its destination has registered listeners.
  // setupIpcListeners runs in parallel with Vue mount.
  // V-M-025 invariant (2): exactly one of {DRAIN_RESPONSE_RECEIVED,
  // DRAIN_FAILED} follows DRAIN_INVOKED. Invariant (5) parallelism:
  // BLOCK_DRAIN_INVOKED.elapsed_ms < BLOCK_APP_MOUNTED.elapsed_ms — this
  // setupIpcListeners() Promise is NOT awaited by main.js, which calls
  // app.mount() concurrently.
  console.log(
    `[boot][pending_opens][BLOCK_DRAIN_INVOKED elapsed_ms=${_elapsedMs()}]`
  )
  try {
    const paths = await invoke('mt_drain_pending_opens')
    const count = Array.isArray(paths) ? paths.length : 0
    console.log(
      `[boot][pending_opens][BLOCK_DRAIN_RESPONSE_RECEIVED elapsed_ms=${_elapsedMs()} count=${count} errors=0]`
    )
    if (count > 0) {
      // Existing marker preserved for back-compat (smoke scripts grep).
      console.log(`[boot][pending_opens][BLOCK_DRAINED count=${count}]`)
    } else {
      // V-M-025 invariant (4): empty queue ⇒ DRAIN_EMPTY (NOT DRAINED
      // count=0). Suppresses the count=0 log spam on every cold launch
      // without queued files.
      console.log(
        `[boot][pending_opens][BLOCK_DRAIN_EMPTY elapsed_ms=${_elapsedMs()}]`
      )
    }
  } catch (e) {
    // Existing marker preserved.
    console.debug('[boot][pending_opens][BLOCK_DRAIN_FAILED]', e)
  }

  // Recover failures queued before any renderer listener existed. The original
  // pending-open invoke remains first and retains its startup timing contract.
  await drainBookmarkWarning?.()
  if (label === 'main') {
    void invoke('mt_prefs_get', { key: 'editorSessionRecoveryPending' }).then(pending => {
      if (pending !== true) return
      notice.notify({
        severity: 'warning',
        source: 'file',
        sticky: true,
        dedupKey: 'editor-session-recovery',
        title: t('workspace.sessionRecoveryTitle'),
        message: t('workspace.sessionRecoveryMessage')
      })
    }).catch(() => console.warn('[boot][session][BLOCK_RECOVERY_NOTICE_FAILED]'))
  }
  if (isEditor) {
    // Startup preferences can load the locale after IPC listeners are ready.
    watch(() => t('commands.file.newWindow'), (label) => {
      void invoke('mt_menu_set_new_window_label', { label })
        .catch(error => console.warn('[boot][menu][BLOCK_NEW_WINDOW_LABEL_FAILED]', error))
    }, { immediate: true })
  }
  setTimeout(() => editorStore.END_BOOT_PHASE(), 0)
}

export const setupIpcListeners = () => {
  if (installed) {
    console.warn('[boot][ipc] setupIpcListeners called twice — ignoring')
    return Promise.resolve()
  }
  if (!installPromise) {
    installPromise = setupIpcListenersImpl().catch((error) => {
      installed = false
      installPromise = null
      console.error('[boot][ipc][BLOCK_LISTENER_SETUP_FAILED]', error)
      throw error
    })
  }
  return installPromise
}
