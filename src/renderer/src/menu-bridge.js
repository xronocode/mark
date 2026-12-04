// MODULE_CONTRACT
//   PURPOSE: Bridge `mt::menu-invoked` events emitted by the Tauri
//            backend's on_menu_event handler (m009_menu.rs +
//            main.rs Builder.on_menu_event) to the renderer's static
//            command registry in `src/renderer/src/commands/index.js`.
//   SCOPE:   Listen on `mt::menu-invoked`, look up the command by id
//            (depth-first walk including subcommands), invoke its
//            `execute()`. Logs an error if no matching id is found.
//   DEPENDS: window.electron.ipcRenderer.on (provided by
//            _shims/install-window-globals.js — must be loaded
//            BEFORE this module).
//   LINKS:   .grace/graph/runtime.xml M-009 (PhaseRef Phase-B4-pre-alpha) step-1
//            (closes F-MENU-WIRE-TAURI together with backend changes
//            in src-tauri/src/m009_menu.rs + main.rs).
//
// CHANGE_SUMMARY:
//   - 2026-05-08 B4-pre-alpha-step-1: initial bridge.

import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import staticCommands from './commands'

// Exported for C-WINDOWS-MENU-ACCELERATORS (windowMenuAccelerators.js):
// the same registry walk the mt::menu-invoked bridge uses, so the
// accelerator dispatcher and the native menu execute identical commands.
// findCommandInRegistry is the single-arg form the dispatcher calls.
export const findCommandInRegistry = (id) => findCommandById(staticCommands, id)

export const findCommandById = (commands, id, parent = null) => {
  for (const c of commands) {
    if (c?.id === id) return { command: c, parent }
    if (Array.isArray(c?.subcommands)) {
      const nested = findCommandById(c.subcommands, id, c)
      if (nested) return nested
    }
  }
  return null
}

export const installMenuBridge = () => {
  const ipc = window?.electron?.ipcRenderer
  if (!ipc?.on) {
    console.warn('[menu-bridge] window.electron.ipcRenderer.on missing — skipping')
    return
  }

  const dispatch = async (_event, payload) => {
    // Backend emits the id as a plain string; defensive against
    // shape evolution (some Tauri versions wrap into {id}).
    const id =
      typeof payload === 'string'
        ? payload
        : typeof payload?.id === 'string'
          ? payload.id
          : ''
    if (!id) {
      console.warn('[menu-bridge] received menu event with no id', payload)
      return
    }

    const result = findCommandById(staticCommands, id)
    if (!result) {
      console.warn(`[menu-bridge] no command for menu id "${id}" — ignoring`)
      return
    }
    const { command, parent } = result
    try {
      if (typeof command.execute === 'function') {
        await command.execute()
      } else if (parent && typeof parent.executeSubcommand === 'function' && command.value !== undefined) {
        await parent.executeSubcommand(null, command.value)
      } else {
        console.warn(`[menu-bridge] command "${id}" has no execute() — ignoring`)
      }
    } catch (e) {
      console.error(`[menu-bridge] command "${id}" execute failed:`, e)
    }
  }

  ipc.on('mt::menu-invoked', dispatch)
  if (window.__TAURI_INTERNALS__) {
    // A generic listener receives 'Any' events in every webview. This
    // listener's Window target matches only the native command's recipient.
    void getCurrentWebviewWindow().listen('mt::editor-menu-state-requested', async () => {
      const { syncViewMenuChecks } = await import('./util/menuChecks')
      await syncViewMenuChecks()
    }).catch((error) => console.warn('[menu-bridge] Menu state listener failed:', error))
    void getCurrentWebviewWindow().listen('mt::editor-menu-invoked', (event) => {
      void dispatch(event, event.payload)
    }).catch((error) => console.warn('[menu-bridge] Addressed menu listener failed:', error))
    void getCurrentWebviewWindow().listen('mt::open-documents-menu-invoked', (event) => {
      void dispatch(event, event.payload)
    }).catch((error) => console.warn('[menu-bridge] Open documents listener failed:', error))
  }
}
