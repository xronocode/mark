/**
 * tauri-shim.ts — Phase-6 renderer-integration test harness.
 *
 * The reborn-mark renderer uses `@tauri-apps/api` directly AND through
 * a window.electron / window.fileUtils contextBridge surface installed
 * by `_shims/install-window-globals.js`. The Tauri SDK looks up
 * `window.__TAURI_INTERNALS__.{invoke,transformCallback,...}` and will
 * throw at script-eval time if those are missing.
 *
 * `installTauriShim(page)` calls `page.addInitScript(...)` so a stub
 * `__TAURI_INTERNALS__` (plus a tiny event bus for plugin:event|listen)
 * is installed BEFORE the renderer's `<script type="module">` runs.
 *
 * Per-test handler overrides:
 *   await page.addInitScript(() => {
 *     ;(window as any).__mockInvoke = {
 *       mt_prefs_get_all: () => ({ theme: 'ink' })
 *     }
 *   })
 *
 * NOTE: This is renderer-only. No real Tauri IPC, no cross-window flow.
 * Multi-window features (theme broadcast to settings window etc.) WILL
 * NOT exercise — that's Phase-7 CI on a Linux runner with `tauri dev`.
 *
 * D3 contract fixtures exercise pin ownership, recent receipts and the primary-only legacy projection.
 *
 * 2026-11-23 C-SESSION-DURABILITY: a default mt_prefs_get_many fanout
 * handler rides beside the mt_prefs_set_many one — a get_many without
 * its own override fans each requested key through the resolved
 * mt_prefs_get handler, so specs seeding the lastSession* keys via
 * mt_prefs_get keep working unchanged (unanswered keys map to null).
 */

import type { Page } from '@playwright/test'

export async function installTauriShim(page: Page, label = 'main'): Promise<void> {
  await page.addInitScript((label) => {
    // Per-spec override map; defaults below cover boot.
    if (!(window as any).__mockInvoke) (window as any).__mockInvoke = {}

    let pinnedFiles: string[] = []
    let filePositions: unknown = null
    let pinWrites: Promise<boolean> = Promise.resolve(false)
    const sessionKeys = {
      lastSessionTabs: 'tabs',
      lastSessionActive: 'active',
      lastSessionFolders: 'folders',
      lastSessionFormats: 'formats'
    } as const
    let ownSession: { revision: number; snapshot: Record<string, unknown> } | undefined
    let sessionWrites: Promise<null> = Promise.resolve(null)
    const recentHistory = () => (window as any).__shimRecentHistory as {
      paths: string[]; epoch: number; promotions: Record<string, number>
    } | undefined
    // Default fake handler table — return-on-call. Tests override via
    // window.__mockInvoke[cmd] = () => ...
    const defaults: Record<string, (args: any) => any> = {
      // Link transport double: only an opt-in exact fixture map can emit a
      // document. Rust tests, not this lookup, prove real path validation.
      mt_format_link_click: ({data,dirname}: any) => {
        const w = window as any
        if (!w.__linkDocuments) return undefined
        w.__linkRequests.push({href:data.href,dirname})
        const target = w.__linkDocuments[data.href]
        if (target === false) throw new Error('fixture document read failed')
        if (target) w.__emitFakeEvent('mt::open-new-tab', {...target,filename:target.pathname.split('/').pop(),previewMode:false})
        return undefined
      },
      // Shared native-open double for renderer routing. Text and metadata here are
      // explicit fixture assumptions, never detector or native-byte evidence.
      mt_open_file: async ({args}: any) => {
        const w=window as any
        const pathname=Array.isArray(args)?args[0]:args.pathname
        const options=Array.isArray(args)?args[1]:args.options
        const markdown=await (w.__mockInvoke.mt_fs_read || defaults.mt_fs_read)({path:pathname})
        const fixture=w.__metadataOpenDocuments?.[pathname]
        w.__emitFakeEvent('mt::open-new-tab',{
          pathname,filename:pathname.split('/').pop(),markdown:typeof markdown==='string'?markdown:markdown?.text || '',
          encoding:{encoding:'utf8',isBom:false},lineEnding:'lf',trimTrailingNewline:3,isMixedLineEndings:false,
          ...fixture,options:options || {}
        })
      },
      // Correlated save-only responses. These are renderer doubles, not disk evidence.
      mt_document_choose_save_target: () => null,
      mt_document_write_snapshot: ({request}: any) => {
        if (!request.format || typeof request.format.isBom !== 'boolean' || ![0,1,3].includes(request.format.finalNewline)) throw Error('Invalid required format fixture')
        return {...request,format:{...request.format},pathname:request.targetPath,filename:request.targetPath.split('/').pop()}
      },
      // backend prefs/keybindings — used at boot by install-window-globals
      // and bootstrap-ipc.
      // Honor per-spec prefs storage while exercising the new pin-intent contract.
      mt_prefs_get: ({ key }) => {
        if (key === 'pinnedFiles') return pinnedFiles
        return key === 'filePositions' ? structuredClone(filePositions) : null
      },
      mt_prefs_set: ({ key, value, positionCompare }) => {
        if (positionCompare && key !== 'filePositions') throw Error('MT_PREFS_POSITION_COMPARE_KEY')
        if (key !== 'filePositions') return null
        if (positionCompare && JSON.stringify(positionCompare.expected) !== JSON.stringify(filePositions)) return false
        filePositions = structuredClone(value)
        return positionCompare ? true : null
      },
      mt_prefs_mutate_pin: ({ intent }) => {
        const mutate = async () => {
          const w = window as any
          const overrides = w.__mockInvoke
          // Contract fixtures supply exact adopted paths for this editor.
          // UI-only fixtures can still focus on rendering and gestures.
          const adopted = w.__shimAdoptedPinPaths as string[] | undefined
          if (adopted && intent.kind === 'set' && intent.pinned &&
              (!adopted.includes(intent.path) ||
               !/\.(md|markdown|mmd|mkd|mkdn|mdown|mdtxt|mdtext|mdx|text|txt)$/i.test(intent.path))) {
            throw new Error('MT_DOCUMENT_PATH_DENIED')
          }
          const stored = await (overrides.mt_prefs_get || defaults.mt_prefs_get)({ key: 'pinnedFiles' })
          const before: string[] = Array.isArray(stored)
            ? [...new Set(stored.filter(path => typeof path === 'string' && path && !path.includes('\0')))]
            : []
          const paths = [...before]
          const index = paths.indexOf(intent.path)
          if (intent.kind === 'set') {
            if (intent.pinned && index === -1) paths.push(intent.path)
            if (!intent.pinned && index !== -1) paths.splice(index, 1)
          } else if (index !== -1 && intent.path !== intent.destination && paths.includes(intent.destination)) {
            const [path] = paths.splice(index, 1)
            const destination = paths.indexOf(intent.destination)
            paths.splice(destination + Number(intent.position === 'after'), 0, path)
          }
          if (paths.length === before.length && paths.every((path, index) => path === before[index])) return false
          if (overrides.mt_prefs_set) await overrides.mt_prefs_set({ key: 'pinnedFiles', value: paths })
          else pinnedFiles = paths
          w.__emitFakeEvent('mt::pins::changed', null)
          return true
        }
        const request = pinWrites.then(mutate, mutate)
        pinWrites = request
        return request
      },
      mt_recent_list: () => recentHistory()?.paths.slice() || [],
      mt_recent_list_dated: async () => {
        const list = (window as any).__mockInvoke.mt_recent_list || defaults.mt_recent_list
        const paths: string[] = await list({})
        return (paths || []).map(path => ({ path, promotedAt: recentHistory()?.promotions[path] ?? null }))
      },
      mt_recent_remove_with_receipt: async ({ path }) => {
        const history = recentHistory()
        if (!history) return null
        const index = history.paths.indexOf(path)
        if (index < 0) return null
        const receipt = { path, index, promotedAt: history.promotions[path] ?? null, epoch: history.epoch }
        history.paths.splice(index, 1)
        delete history.promotions[path]
        await (window as any).__recentRemove?.(path)
        ;(window as any).__emitFakeEvent('mt::recent::changed', null)
        return receipt
      },
      mt_recent_restore: async ({ receipt }) => {
        await (window as any).__recentRestore?.(receipt)
        const history = recentHistory()
        if (!history || receipt.epoch !== history.epoch || history.paths.includes(receipt.path) ||
            typeof receipt.path !== 'string' || !receipt.path || receipt.path.includes('\0')) return false
        history.paths.splice(Math.min(receipt.index, history.paths.length), 0, receipt.path)
        history.paths.length = Math.min(history.paths.length, 10)
        if (Number.isSafeInteger(receipt.promotedAt) && receipt.promotedAt >= 0 &&
            receipt.promotedAt <= 8_640_000_000_000_000) history.promotions[receipt.path] = receipt.promotedAt
        ;(window as any).__emitFakeEvent('mt::recent::changed', null)
        return true
      },
      mt_recent_clear: () => {
        const history = recentHistory()
        if (!history) return
        history.paths.length = 0
        history.promotions = {}
        history.epoch++
        ;(window as any).__emitFakeEvent('mt::recent::changed', null)
      },
      mt_menu_set_open_documents_label: () => null,
      mt_prefs_get_all: () => ({
        theme: 'paper',
        autoSave: false,
        autoSaveDelay: 5000,
        titleBarStyle: 'custom',
        openFilesInNewWindow: false,
        openFolderInNewWindow: false,
        hideScrollbar: false,
        sideBarVisibility: true,
        tabBarVisibility: true,
        sourceCodeModeEnabled: false,
        searchExclusions: [],
        searchMaxFileSize: '',
        searchIncludeHidden: false,
        searchNoIgnore: false,
        searchFollowSymlinks: false,
        watcherUsePolling: false,
        spellcheckerEnabled: false,
        spellcheckerNoUnderline: false,
        spellcheckerLanguage: 'en-US',
        language: 'en',
        endOfLine: 'default',
        textDirection: 'ltr',
        codeFontSize: '14px',
        codeFontFamily: 'DejaVu Sans Mono',
        editorFontFamily: 'Open Sans',
        fontSize: 16,
        editorLineWidth: '',
        listIndentation: 1,
        frontmatterType: '-',
        followSystemTheme: false,
        lightModeTheme: 'paper',
        darkModeTheme: 'ink',
        customCss: '',
        bulletListMarker: '-',
        orderListDelimiter: '.',
        preferLooseListItem: true,
        tabSize: 4,
        lineHeight: 1.6,
        fontWeight: 'normal',
        trimUnnecessaryCodeBlockEmptyLines: false,
        sequenceTheme: 'hand'
      }),
      mt_request_keybindings_response: () => ({}),
      mt_set_user_preference: () => null,
      mt_pandoc_status: () => ({ available: false }),
      // C-38 T-007: Windows 11 Mica surface — default inactive so every
      // other spec sees today's opaque chrome; window-mica.spec.ts
      // overrides both handlers per test.
      mt_window_effects_state: () => ({ mica: false }),
      mt_window_set_mica_theme: () => ({ mica: false }),
      // C-40 T-005: native View-menu checkmark sync — default resolves
      // false (not applied: no native menu in the renderer-only harness)
      // so other specs are unaffected; view-menu-checks.spec.ts overrides
      // it to record invocations.
      mt_menu_set_checked: () => false,
      mt_fonts_list: () => [],
      mt_fs_read: () => '',
      mt_fs_write: () => null,
      mt_fs_write_binary: () => null,
      // C-56 T-006: the embedded-image copy transport reads local files
      // through the same read-binary bridge as the display (specs override
      // to feed real PNG/JPEG bytes or simulate a broken read).
      mt_fs_read_binary: () => null,
      mt_fs_stat: () => ({ isFile: false, isDirectory: false }),
      mt_fs_readdir: () => [],
      mt_fs_unlink: () => null,
      // C-61: print / export-to-PDF backend surface — no-op defaults so
      // other specs see a quiet success; print-export.spec.ts overrides
      // them per test to capture invocations. The dialog plugin commands
      // cancel by default (open/save → null), matching a user dismissing
      // the picker.
      mt_print_webview: () => null,
      mt_export_pdf: () => null,
      // C-SEARCH-RESULT-CONTRACT T-006: quiet-by-default search doubles —
      // spawn resolves a no-op search without side effects and cancel
      // resolves null, so every other spec keeps seeing quiet success.
      // Specs override both via window.__mockInvoke[cmd] and feed
      // realistic envelopes through __emitSearchEvent(searchId, payload).
      mt_search_spawn: () => null,
      mt_search_cancel: () => null,
      'plugin:dialog|open': () => null,
      // C-56 diagram/chart picture export: the native context menu
      // resolves "nothing clicked" by default (specs override to capture
      // the items payload and/or return a clicked id), the clipboard
      // image write and the dialog save no-op (specs override to capture
      // the PNG bytes / return a save path).
      'mt_window_popup_context_menu': () => null,
      'plugin:clipboard-manager|write_image': () => null,
      'plugin:dialog|save': () => null,
      // Tauri runtime built-ins
      'plugin:path|resolve_directory': () => '/tmp/mark-e2e-fake-localdata',
      'plugin:path|resolve': () => '/tmp/mark-e2e-fake-localdata',
      'plugin:event|listen': (args: any) => {
        // Return a fake listener id; handler id is the callback id stored
        // by transformCallback. Index by event name so emitFakeEvent can
        // find all subscribers for a given mt:: channel.
        const id = ++(window as any).__shimListenerId
        const event = args?.event ?? '<unknown>'
        const handlerId = args?.handler ?? null
        ;(window as any).__shimListeners.set(id, { event, handlerId, target: args?.target })
        return id
      },
      'plugin:event|unlisten': (args: any) => {
        ;(window as any).__shimListeners.delete(args?.eventId ?? args?.event)
        return null
      },
      'plugin:event|emit': () => null,
      'plugin:event|emit_to': () => null,
      'plugin:webview|internal_on_drag_drop_event_handler': () => null
    }

    ;(window as any).__shimListenerId = 0
    ;(window as any).__shimListeners = new Map()
    ;(window as any).__shimCallbacks = new Map()
    let __callbackId = 0

    // Include WebView-local listeners in the readiness probes used by the specs.
    const localPrefix = 'mark:native:'
    const localListeners = new Map<string, Map<EventListenerOrEventListenerObject, symbol>>()
    const addListener = window.addEventListener.bind(window)
    const removeListener = window.removeEventListener.bind(window)
    window.addEventListener = (type, listener, options) => {
      addListener(type, listener, options)
      if (!type.startsWith(localPrefix) || !listener) return
      const event = type.slice(localPrefix.length)
      let listeners = localListeners.get(event)
      if (!listeners) {
        listeners = new Map()
        localListeners.set(event, listeners)
      }
      if (listeners.has(listener)) return
      const id = Symbol(event)
      listeners.set(listener, id)
      ;(window as any).__shimListeners.set(id, { event, local: true })
    }
    window.removeEventListener = (type, listener, options) => {
      removeListener(type, listener, options)
      if (!type.startsWith(localPrefix) || !listener) return
      const listeners = localListeners.get(type.slice(localPrefix.length))
      const id = listeners?.get(listener)
      if (id !== undefined) (window as any).__shimListeners.delete(id)
      listeners?.delete(listener)
    }

    // @tauri-apps/api/event.js#_unlisten reads this object before the
    // already-mocked plugin:event|unlisten invoke. Real Tauri 2.6+ injects
    // it on the host; the harness must too, or any listener teardown
    // (liveViewer unmount, titleBar onResized cleanup) throws a pageerror.
    // Probed 2026-10-27 against node_modules/@tauri-apps/api/event.js:43.
    ;(window as any).__TAURI_EVENT_PLUGIN_INTERNALS__ = {
      unregisterListener: (_event: string, _eventId: number) => null
    }

    ;(window as any).__TAURI_INTERNALS__ = {
      metadata: {
        currentWindow: { label },
        currentWebview: { label, windowLabel: label },
        windows: [{ label }],
        webviews: [{ label, windowLabel: label }]
      },
      transformCallback: (cb: (msg: unknown) => void, _once?: boolean) => {
        const id = ++__callbackId
        ;(window as any).__shimCallbacks.set(id, cb)
        return id
      },
      unregisterCallback: (id: number) => {
        ;(window as any).__shimCallbacks.delete(id)
      },
      convertFileSrc: (path: string, _protocol?: string) =>
        `asset://localhost/${encodeURIComponent(path)}`,
      invoke: async (cmd: string, args: unknown) => {
        // C-61: opt-in invocation-order trace — a spec sets
        // window.__invokeLog = [] in addInitScript and every command
        // name is appended in call order (invoke-order assertions).
        ;(window as any).__invokeLog?.push(cmd)
        const overrides = (window as any).__mockInvoke || {}
        // C-SESSION-WRITE-ATOMICITY: the session profile writes through one
        // batch command now. Specs that override mt_prefs_set (e.g. the
        // session-restore sessionStorage store) keep working unchanged — a
        // set_many without its own override fans each entry through the
        // resolved mt_prefs_set handler.
        if (cmd === 'mt_commit_editor_session' && !overrides[cmd]) {
          const next = args as { revision: number; snapshot: Record<string, unknown> }
          const commit = async () => {
            if (label !== 'main' && !label.startsWith('editor-')) throw new Error('MT_EDITOR_UNAVAILABLE')
            if (!Number.isSafeInteger(next.revision) || next.revision <= (ownSession?.revision ?? 0)) {
              throw new Error('MT_EDITOR_SESSION_STALE')
            }
            const perKey = overrides['mt_prefs_set'] || defaults['mt_prefs_set']
            if (label === 'main' && perKey) {
              for (const [key, field] of Object.entries(sessionKeys)) {
                await Promise.resolve(perKey({ key, value: next.snapshot[field] }))
              }
            }
            ownSession = next
            return null
          }
          const request = sessionWrites.then(commit, commit)
          sessionWrites = request
          return request
        }
        if (cmd === 'mt_prefs_set_many' && !overrides[cmd]) {
          const perKey = overrides['mt_prefs_set'] || defaults['mt_prefs_set']
          if (!perKey) return null // no per-key double installed — quiet no-op success
          const entries: Array<{ key: string; value: unknown }> = args?.entries ?? []
          for (const entry of entries) await Promise.resolve(perKey({ key: entry.key, value: entry.value }))
          return null
        }
        // C-SESSION-DURABILITY: the session profile reads through one
        // batch command now. A get_many without its own override fans
        // each requested key through the resolved mt_prefs_get handler
        // (override or default) — the set_many fanout precedent — so
        // every spec seeding the lastSession* keys via mt_prefs_get keeps
        // working unchanged. Unlike the write fanout's quiet null, a read
        // answers the backend's absent-key semantics: each unanswered key
        // maps to null.
        if (cmd === 'mt_prefs_get_many' && !overrides[cmd]) {
          const perKey = overrides['mt_prefs_get'] || defaults['mt_prefs_get']
          const keys: string[] = args?.keys ?? []
          const out: Record<string, unknown> = {}
          for (const key of keys) {
            out[key] = ownSession && Object.hasOwn(sessionKeys, key)
              ? ownSession.snapshot[sessionKeys[key as keyof typeof sessionKeys]]
              : (perKey ? await Promise.resolve(perKey({ key })) : null)
          }
          return out
        }
        const handler = overrides[cmd] || defaults[cmd]
        if (!handler) {
          // Unknown command — log + resolve undefined so the renderer
          // shim's "not found" branch hits and the call degrades.
          // eslint-disable-next-line no-console
          console.warn(`[tauri-shim] unhandled invoke: ${cmd}`, args)
          return undefined
        }
        try {
          const out = handler(args)
          return await Promise.resolve(out)
        } catch (e) {
          // eslint-disable-next-line no-console
          console.error(`[tauri-shim] handler ${cmd} threw:`, e)
          throw e
        }
      }
    }

    // Helper exposed for tests: emit a fake Tauri event to all
    // matching listeners. Returns the number of listeners notified.
    ;(window as any).__emitFakeEvent = (event: string, payload: unknown, targetLabel?: string) => {
      const receivers = localListeners.get(event)
      if (receivers) {
        if (targetLabel !== undefined && targetLabel !== label) return 0
        window.dispatchEvent(new CustomEvent(localPrefix + event, { detail: payload }))
        return receivers.size
      }
      let n = 0
      for (const meta of (window as any).__shimListeners.values()) {
        if (meta.event !== event) continue
        // Tauri's Any listeners receive addressed events from every window.
        if (targetLabel !== undefined && meta.target?.kind !== 'Any' && meta.target?.label !== targetLabel) continue
        const cb = (window as any).__shimCallbacks.get(meta.handlerId)
        if (typeof cb === 'function') {
          cb({ event, payload, id: meta.handlerId, windowLabel: label })
          n++
        }
      }
      return n
    }

    // C-SEARCH-RESULT-CONTRACT T-006: feed a realistic mt::search-event
    // envelope to every subscribed searcher — payload is the event body
    // without searchId (kind, hits, seq, ...).
    ;(window as any).__emitSearchEvent = (searchId: string, payload: Record<string, unknown>) => {
      return (window as any).__emitFakeEvent('mt::search-event', { searchId, ...payload })
    }

    // Mock dragDropEvent listener registration: the renderer shim does
    // `await webview.onDragDropEvent(...)`; that resolves through the
    // 'plugin:event|listen' fake above and returns an unlisten fn.
    // Nothing else to do — events never fire in tests.

    // Tauri's webview.getCurrentWebview().onDragDropEvent uses the
    // event listen path, which is intercepted above. The renderer's
    // top-level-await import('@tauri-apps/api/webview') resolves fine
    // because the module's getCurrentWebview() reads metadata we set.

    // eslint-disable-next-line no-console
    console.info('[tauri-shim] installed')
  }, label)
}
