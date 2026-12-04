import { defineStore } from 'pinia'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import bus from '../bus'
import { usePreferencesStore } from './preferences'

const width = localStorage.getItem('side-bar-width')
const sideBarWidth = typeof +width === 'number' ? Math.max(+width, 220) : 280

// V-A5-2: comfortable editor content width. Final window content width is
// computed as `EDITOR_IDEAL_CONTENT_WIDTH + (showSideBar ? sideBarWidth : 0)`.
// Tuned for ~80-char prose lines plus chrome and scrollbar breathing room.
const EDITOR_IDEAL_CONTENT_WIDTH = 820
const pendingTabVisibilityChanges = new WeakMap()

async function requestWindowResize (state) {
  const sidebarPart = state.showSideBar ? state.sideBarWidth : 0
  const targetWidth = sidebarPart + EDITOR_IDEAL_CONTENT_WIDTH
  // eslint-disable-next-line no-console
  console.debug(`[Layout][TOGGLE_LAYOUT_ENTRY][BLOCK_REQUEST_RESIZE] showSideBar=${state.showSideBar} sidebarPart=${sidebarPart} targetWidth=${targetWidth}`)
  // Logging stub: the actual win.setSize(new LogicalSize(...)) call is gated
  // behind F-WINDOW-AUTO-RESIZE. We still touch the window handle here so
  // shim wiring is exercised and any Tauri-side regression surfaces early.
  // Auto-snap-on-toggle stays disabled until Stage-Manager interaction is
  // cleared per that follow-up.
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window')
    const win = getCurrentWindow()
    await win.outerSize()
  } catch (e) {
    console.warn('[layout] requestWindowResize failed', e)
  }
}

export const useLayoutStore = defineStore('layout', {
  state: () => ({
    rightColumn: 'files',
    // Local to this editor window. Only explicit Files reveal resets it.
    sideBarPane: 'files',
    showSideBar: false,
    showTabBar: false,
    sideBarWidth
  }),
  actions: {
    SET_LAYOUT(layout) {
      if (layout.showSideBar !== undefined) {
        // Persistence happens via the prefs write below; the native View ›
        // Toggle Sidebar checkmark follows through util/menuChecks (boot
        // sync in editor.js APPLY_BOOTSTRAP_EDITOR + the app.vue watcher —
        // C-40 T-005 closed the F-MENU-WIRE-TAURI gap; the backend
        // mt_update_sidebar_menu shim works again too).
        const preferencesStore = usePreferencesStore()
        preferencesStore.SET_SINGLE_PREFERENCE({
          type: 'sideBarVisibility',
          value: !!layout.showSideBar
        })
      }
      Object.assign(this, layout)
    },
    TOGGLE_LAYOUT_ENTRY(entryName) {
      if (entryName === 'showTabBar') {
        const previous = pendingTabVisibilityChanges.get(this) || Promise.resolve()
        const change = previous.then(async () => {
          const value = !this.showTabBar
          const prefs = usePreferencesStore()
          const saved = await prefs.SET_SINGLE_PREFERENCE({
            type: 'tabBarVisibility',
            value
          })
          if (saved !== false) this.showTabBar = prefs.tabBarVisibility
          return saved
        })
        const pending = change.finally(() => {
          if (pendingTabVisibilityChanges.get(this) === pending) {
            pendingTabVisibilityChanges.delete(this)
          }
        })
        pendingTabVisibilityChanges.set(this, pending)
        return pending
      }
      this[entryName] = !this[entryName]
      if (entryName === 'showSideBar') {
        const preferencesStore = usePreferencesStore()
        preferencesStore.SET_SINGLE_PREFERENCE({
          type: 'sideBarVisibility',
          value: !!this.showSideBar
        })
        requestWindowResize(this)
      }
    },

    REQUEST_INITIAL_WINDOW_RESIZE() {
      // Called once after editor bootstrap so window snaps to ideal width.
      // Main process gates on `autoSnapWindowWidth` preference + window
      // state, so this is safe to call unconditionally.
      requestWindowResize(this)
    },
    SET_SIDE_BAR_WIDTH(width) {
      // TODO: Add side bar to session (GH#732).
      localStorage.setItem('side-bar-width', Math.max(+width, 220))
      this.sideBarWidth = width
    },
    /**
     * Two IPC listeners (mt::set-view-layout + mt::toggle-view-layout-entry)
     * were menu-driven layout sync events that had no Rust emitter shipped,
     * so they were dormant; their bootstrap subscriptions live in
     * bootstrap-ipc.js, kept for future menu wiring. The bus subscription
     * stays inline here.
     */
    LISTEN_FOR_LAYOUT() {
      if (window.__TAURI_INTERNALS__) {
        void listen('mt::toggle-tabbar-menu-invoked', () => {
          void this.TOGGLE_LAYOUT_ENTRY('showTabBar')
        }, { target: { kind: 'WebviewWindow', label: getCurrentWindow().label } })
          .catch((error) => console.warn('[layout] tab visibility menu listener failed', error))
      }
      bus.on('view:toggle-layout-entry', (entryName) => {
        const change = this.TOGGLE_LAYOUT_ENTRY(entryName)
        if (entryName === 'showTabBar') return change
        // mt::view-layout-changed persists layout state via the v1-compat
        // mt_view_layout_changed Rust command (m_v1_compat.rs). We stay on
        // the ipcRenderer shim because the backend command lives in the
        // compat layer and is not surfaced through the canonical M-013-A
        // typed contract; migration to ipcInvoke would require adding a
        // v1-compat command to the canonical surface.
        const { windowId } = window.marktext.env
        window.electron.ipcRenderer.send('mt::view-layout-changed', windowId, {
          [entryName]: this[entryName]
        })
      })
    },

    DISPATCH_LAYOUT_MENU_ITEMS() {
      const { windowId } = window.marktext.env
      const { showSideBar } = this
      // Same as above — legacy ipcRenderer.send to mt_view_layout_changed.
      window.electron.ipcRenderer.send('mt::view-layout-changed', windowId, {
        showSideBar
      })
    },

    CHANGE_SIDE_BAR_WIDTH(width) {
      this.SET_SIDE_BAR_WIDTH(width)
    }
  }
})
