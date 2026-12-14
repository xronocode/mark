import { shallowMount, flushPromises } from '@vue/test-utils'
import { listen } from '@tauri-apps/api/event'
import { setupTestPinia } from '../pinia'
import { createI18n } from 'vue-i18n'
import { nextTick } from 'vue'

const { executeCommandByIdMock, listenCommandCenterBusMock } = vi.hoisted(() => ({
  executeCommandByIdMock: vi.fn(),
  listenCommandCenterBusMock: vi.fn(async () => {})
}))

// C-48: the What's New gate and the review request run detached IPC work
// after mount; left real, a previous test's still-pending startup leaks
// into the next test's fresh pinia (order-dependent failures).
vi.mock('@/whatsNew/gate', () => ({
  snapshotBootPrefs: vi.fn(async () => null),
  initWhatsNew: vi.fn(async () => ({ show: false })),
  getRunningVersion: vi.fn(() => '2.3.1')
}))
vi.mock('@/review/reviewRequest', () => ({ initReviewRequest: vi.fn(async () => {}) }))
vi.mock('@/bus', () => ({
  default: { on: vi.fn(), off: vi.fn(), emit: vi.fn() }
}))

// C-SEC-COVERAGE-IMPORTS: stub shell child modules at import as well as at mount.
// Rendering stubs alone still compile the unused production editor/dialog trees.
vi.mock('@/components/recent', () => ({ default: { name: 'Recent', template: '<div />' } }))
vi.mock('@/components/editorWithTabs', () => ({ default: { name: 'EditorWithTabs', template: '<div />' } }))
vi.mock('@/components/titleBar', () => ({ default: { name: 'TitleBar', template: '<div />' } }))
vi.mock('@/components/sideBar', () => ({ default: { name: 'SideBar', template: '<div />' } }))
vi.mock('@/components/about', () => ({ default: { name: 'AboutDialog', template: '<div />' } }))
vi.mock('@/components/commandPalette', () => ({ default: { name: 'CommandPalette', template: '<div />' } }))
vi.mock('@/components/projectSearch', () => ({ default: { name: 'ProjectSearch', template: '<div />' } }))
vi.mock('@/components/problems', () => ({ default: { name: 'ProblemsPanel', template: '<div />' } }))
vi.mock('@/components/exportSettings', () => ({ default: { name: 'ExportSettingDialog', template: '<div />' } }))
vi.mock('@/components/rename', () => ({ default: { name: 'Rename', template: '<div />' } }))
vi.mock('@/components/tweet', () => ({ default: { name: 'Tweet', template: '<div />' } }))
vi.mock('@/components/import', () => ({ default: { name: 'ImportModal', template: '<div />' } }))
vi.mock('@/components/liveViewer', () => ({ default: { name: 'LiveViewer', template: '<div />' } }))
vi.mock('@/components/zoomIndicator', () => ({ default: { name: 'ZoomIndicator', template: '<div />' } }))
vi.mock('@/components/updateNotice', () => ({ default: { name: 'UpdateNotice', template: '<div />' } }))
vi.mock('@/components/rollbackConfirm', () => ({ default: { name: 'RollbackConfirm', template: '<div />' } }))
vi.mock('@/components/notificationStack', () => ({ default: { name: 'NotificationStack', template: '<div />' } }))
vi.mock('@/components/notificationsHistory', () => ({ default: { name: 'NotificationsHistory', template: '<div />' } }))
vi.mock('@/components/whatsNew', () => ({ default: { name: 'WhatsNewDialog', template: '<div />' } }))
vi.mock('@/components/sideBar/workspaceModeDialog.vue', () => ({ default: { name: 'WorkspaceModeDialog', template: '<div />' } }))

vi.mock('@/util/theme', () => ({
  addCommonStyle: vi.fn(),
  addThemeStyle: vi.fn(),
  addCustomStyle: vi.fn()
}))

vi.mock('@/config', () => ({
  DEFAULT_STYLE: {
    theme: 'light',
    codeFontFamily: 'monospace',
    codeFontSize: '14px',
    hideScrollbar: false
  },
  // C-38 T-007: app.vue re-tints Mica through isDarkTheme in the theme
  // watcher / boot block.
  isDarkTheme: vi.fn(() => false)
}))

vi.mock('@/store/tweet', () => ({
  useTweetStore: () => ({ LISTEN_FOR_TWEET: vi.fn() })
}))
vi.mock('@/store/listenForMain', () => ({
  useListenForMainStore: () => ({ LISTEN_FOR_EDIT: vi.fn() })
}))
vi.mock('@/store/commandCenter', () => ({
  useCommandCenterStore: () => ({
    LISTEN_COMMAND_CENTER_BUS: listenCommandCenterBusMock,
    EXECUTE_COMMAND_BY_ID: executeCommandByIdMock,
    rootCommand: {}
  })
}))

const i18n = createI18n({ legacy: false, locale: 'en', messages: { en: {} } })

const makeStubs = () => ({
  SideBar: true,
  TitleBar: true,
  EditorWithTabs: true,
  Recent: true,
  CommandPalette: true,
  AboutDialog: true,
  ExportSettingDialog: true,
  Rename: true,
  Tweet: true,
  ImportModal: true
})

describe('App.vue page — deep coverage', () => {
  let pinia, bus, AppPage, _wrapper

  beforeEach(async () => {
    executeCommandByIdMock.mockClear()
    listenCommandCenterBusMock.mockReset()
    listenCommandCenterBusMock.mockResolvedValue()
    pinia = setupTestPinia()
    bus = (await import('@/bus')).default

    window.marktext = {
      initialState: null,
      env: { type: 'editor', windowId: 1, debug: false, paths: { userDataPath: '/tmp/mt-test' } }
    }

    AppPage = (await import('@/pages/app.vue')).default
  })

  afterEach(() => {
    if (_wrapper) {
      _wrapper.unmount()
      _wrapper = null
    }
  })

  // store/editor.js schedules command registration 400 ms + 100 ms after
  // mount; under a loaded full run the last timer could fire after jsdom
  // teardown ("window is not defined", an unhandled error that fails the
  // run). Let those real timers drain while the environment still exists.
  afterAll(async () => {
    vi.useRealTimers()
    await new Promise((resolve) => setTimeout(resolve, 600))
  })

  const mountComponent = () => {
    _wrapper = shallowMount(AppPage, {
      global: {
        plugins: [pinia, i18n],
        stubs: makeStubs()
      }
    })
    return _wrapper
  }

  describe('computed properties', () => {
    it('hasCurrentFile is true when markdown is defined', async () => {
      const { useEditorStore } = await import('@/store/editor')
      const editorStore = useEditorStore()
      editorStore.currentFile = {
        id: 'tab-1',
        markdown: '# Hello',
        pathname: '/tmp/test.md',
        filename: 'test.md',
        isSaved: true,
        cursor: null,
        wordCount: null,
        muyaIndexCursor: null
      }

      const wrapper = mountComponent()
      expect(wrapper.vm.hasCurrentFile).toBe(true)
    })

    it('hasCurrentFile is false when markdown is undefined', async () => {
      const { useEditorStore } = await import('@/store/editor')
      const editorStore = useEditorStore()
      editorStore.currentFile = { id: 'tab-1' }

      const wrapper = mountComponent()
      expect(wrapper.vm.hasCurrentFile).toBe(false)
    })

    it('pathname computed derives from currentFile', async () => {
      const { useEditorStore } = await import('@/store/editor')
      const editorStore = useEditorStore()
      editorStore.currentFile = { pathname: '/tmp/doc.md' }

      const wrapper = mountComponent()
      expect(wrapper.vm.pathname).toBe('/tmp/doc.md')
    })

    it('filename computed derives from currentFile', async () => {
      const { useEditorStore } = await import('@/store/editor')
      const editorStore = useEditorStore()
      editorStore.currentFile = { filename: 'doc.md' }

      const wrapper = mountComponent()
      expect(wrapper.vm.filename).toBe('doc.md')
    })

    it('isSaved computed derives from currentFile', async () => {
      const { useEditorStore } = await import('@/store/editor')
      const editorStore = useEditorStore()
      editorStore.currentFile = { isSaved: false }

      const wrapper = mountComponent()
      expect(wrapper.vm.isSaved).toBe(false)
    })
  })

  describe('theme watcher', () => {
    it('calls addThemeStyle when theme changes', async () => {
      const { addThemeStyle } = await import('@/util/theme')
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.theme = 'light'

      const wrapper = mountComponent()
      addThemeStyle.mockClear()

      prefStore.theme = 'dark'
      await nextTick()

      expect(addThemeStyle).toHaveBeenCalledWith('dark')
    })

    it('handles theme watcher error', async () => {
      const { addThemeStyle } = await import('@/util/theme')
      addThemeStyle.mockImplementation(() => { throw new Error('fail') })

      const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => {})

      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.theme = 'light'

      const wrapper = mountComponent()
      addThemeStyle.mockClear()

      prefStore.theme = 'broken-theme'
      await nextTick()

      addThemeStyle.mockImplementation(() => {})
      errorSpy.mockRestore()
    })
  })

  describe('customCss watcher', () => {
    it('calls addCustomStyle when customCss changes', async () => {
      const { addCustomStyle } = await import('@/util/theme')
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.customCss = ''

      const wrapper = mountComponent()
      addCustomStyle.mockClear()

      prefStore.customCss = 'body { color: red; }'
      await nextTick()

      expect(addCustomStyle).toHaveBeenCalledWith({
        customCss: 'body { color: red; }'
      })
    })
  })

  describe('zoom watcher', () => {
    it('emits mt::window-zoom when zoom changes', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.zoom = 1.0

      const wrapper = mountComponent()
      bus.emit.mockClear()

      prefStore.zoom = 1.5
      await nextTick()

      expect(bus.emit).toHaveBeenCalledWith('mt::window-zoom', 1.5)
    })
  })

  describe('conditional rendering', () => {
    it('shows editor-placeholder initially (init is false by default)', async () => {
      const wrapper = mountComponent()
      await nextTick()

      expect(wrapper.find('.editor-placeholder').exists()).toBe(true)
    })

    it('shows editor content when init becomes true', async () => {
      const { useMainStore } = await import('@/store')
      const mainStore = useMainStore()
      // Set init to true before mounting
      mainStore.init = true

      const { useEditorStore } = await import('@/store/editor')
      const editorStore = useEditorStore()
      editorStore.currentFile = {} // no markdown — show Recent

      const wrapper = mountComponent()
      await nextTick()

      // Should not show placeholder
      expect(wrapper.find('.editor-placeholder').exists()).toBe(false)
    })

    it('renders the initialized editor and closes Open Documents when document info opens', async () => {
      const { useMainStore } = await import('@/store')
      const { useEditorStore } = await import('@/store/editor')
      const OpenDocuments = (await import('@/components/editorWithTabs/openDocuments.vue')).default
      useMainStore().init = true
      useEditorStore().currentFile = { id: 'doc', filename: 'doc.md', pathname: '/test/doc.md', markdown: 'body' }

      const wrapper = mountComponent()
      await nextTick()
      expect(wrapper.getComponent({ name: 'EditorWithTabs' }).exists()).toBe(true)
      const documents = wrapper.getComponent(OpenDocuments)
      documents.vm.$emit('update:open', true)
      await nextTick()
      expect(wrapper.vm.openDocuments).toBe(true)

      wrapper.getComponent({ name: 'TitleBar' }).vm.$emit('document-info-opened')
      await nextTick()
      expect(wrapper.vm.openDocuments).toBe(false)
    })

    it('hides placeholder when init is true', async () => {
      const { useMainStore } = await import('@/store')
      const mainStore = useMainStore()
      mainStore.init = true

      const wrapper = mountComponent()
      await nextTick()

      expect(wrapper.find('.editor-placeholder').exists()).toBe(false)
    })
  })

  it('applies authoritative tab visibility to the mounted editor layout', async () => {
    const { usePreferencesStore } = await import('@/store/preferences')
    const { useLayoutStore } = await import('@/store/layout')
    const preferences = usePreferencesStore()
    const layout = useLayoutStore()
    mountComponent()
    await flushPromises()

    await preferences.SET_TAB_BAR_VISIBILITY(false)
    await nextTick()
    expect(layout.showTabBar).toBe(false)

    await preferences.SET_TAB_BAR_VISIBILITY(true)
    await nextTick()
    expect(layout.showTabBar).toBe(true)
  })

  it.each([false, true])('does not refresh a retired editor when pin listener setup fails (unmounted: %s)', async (unmounted) => {
    const { usePinnedStore } = await import('@/store/pinned')
    const load = vi.spyOn(usePinnedStore(), 'LOAD_PINNED_FILES').mockResolvedValue()
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const failedListener = Promise.withResolvers()
    const defaultListener = listen.getMockImplementation()
    listen.mockImplementation((event, handler) => event === 'mt::pins::changed'
      ? failedListener.promise
      : defaultListener(event, handler))
    try {
      const wrapper = mountComponent()
      expect(listen).toHaveBeenCalledWith('mt::pins::changed', expect.any(Function))
      if (unmounted) {
        wrapper.unmount()
        _wrapper = null
      }
      failedListener.reject(new Error('Pins listener unavailable'))
      await flushPromises()

      expect(warning).toHaveBeenCalledWith('[app][pins][BLOCK_LISTENER_SETUP_FAILED]')
      expect(load).toHaveBeenCalledTimes(unmounted ? 0 : 1)
    } finally {
      listen.mockImplementation(defaultListener)
      warning.mockRestore()
      load.mockRestore()
    }
  })

  describe('ctrl+wheel font-size handler (C-15 Phase W QA)', () => {
    const flush = () => new Promise(r => setTimeout(r, 0))

    const fireWheel = (deltaY, ctrlKey = true) => {
      const evt = new WheelEvent('wheel', { deltaY, ctrlKey, bubbles: true, cancelable: true })
      document.dispatchEvent(evt)
      return evt.defaultPrevented
    }

    it('increases fontSize on negative deltaY (zoom-in gesture)', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 16

      mountComponent()
      await flush()

      expect(fireWheel(-20)).toBe(true)
      expect(prefStore.fontSize).toBe(17)
    })

    it('decreases fontSize on positive deltaY (zoom-out gesture)', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 16

      mountComponent()
      await flush()

      fireWheel(20)
      expect(prefStore.fontSize).toBe(15)
    })

    it('ignores wheel events without ctrlKey', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 16

      mountComponent()
      await flush()

      expect(fireWheel(-20, false)).toBe(false)
      expect(prefStore.fontSize).toBe(16)
    })

    it('does not grow past FONT_SIZE_MAX (36)', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 36

      mountComponent()
      await flush()

      fireWheel(-20)
      expect(prefStore.fontSize).toBe(36)
    })

    it('does not shrink past FONT_SIZE_MIN (12)', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 12

      mountComponent()
      await flush()

      fireWheel(20)
      expect(prefStore.fontSize).toBe(12)
    })

    it('accumulates delta below threshold without changing fontSize', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 16

      mountComponent()
      await flush()

      fireWheel(-5)
      expect(prefStore.fontSize).toBe(16)
    })

    it('persists the final fontSize once, after the debounce', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 16
      const persistSpy = vi.spyOn(prefStore, 'SET_SINGLE_PREFERENCE')

      mountComponent()
      await flush()

      // C-5: fake timers so the 150 ms persist debounce never races wall
      // time on a loaded runner. The C-2-era flake ("pinch-to-zoom handler >
      // accumulates delta below threshold without emitting") targeted the
      // pre-C-15 handler; accumulation is synchronous now and did not fail
      // in 20 runs under parallel suite load (2026-10-13).
      vi.useFakeTimers()
      try {
        fireWheel(-20)
        fireWheel(-20)
        fireWheel(-20)
        expect(prefStore.fontSize).toBe(19)
        expect(persistSpy).not.toHaveBeenCalled()

        vi.advanceTimersByTime(149)
        expect(persistSpy).not.toHaveBeenCalled()
        vi.advanceTimersByTime(1)
        expect(persistSpy).toHaveBeenCalledTimes(1)
        expect(persistSpy).toHaveBeenCalledWith({ type: 'fontSize', value: 19 })
      } finally {
        vi.useRealTimers()
      }
    })
  })

  describe('zoom-keys font-size handler (C-15 Phase W QA)', () => {
    const flush = () => new Promise(r => setTimeout(r, 0))
    const settleDebounce = () => new Promise(r => setTimeout(r, 220))

    const fireKeydown = (key, { code = '', metaKey = false, ctrlKey = false, altKey = false, shiftKey = false } = {}) => {
      const evt = new KeyboardEvent('keydown', {
        key,
        code,
        metaKey,
        ctrlKey,
        altKey,
        shiftKey,
        bubbles: true,
        cancelable: true
      })
      const prevented = { value: false }
      const origPreventDefault = evt.preventDefault.bind(evt)
      Object.defineProperty(evt, 'preventDefault', {
        value: () => { prevented.value = true; origPreventDefault() }
      })
      document.dispatchEvent(evt)
      return prevented.value
    }

    it('increases fontSize on Cmd+= and prevents default', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 16

      mountComponent()
      await flush()

      expect(fireKeydown('=', { metaKey: true })).toBe(true)
      expect(prefStore.fontSize).toBe(17)
    })

    it('decreases fontSize on Cmd+-', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 16

      mountComponent()
      await flush()

      expect(fireKeydown('-', { metaKey: true })).toBe(true)
      expect(prefStore.fontSize).toBe(15)
    })

    it('resets fontSize to 16 on Cmd+0', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 22

      mountComponent()
      await flush()

      expect(fireKeydown('0', { metaKey: true })).toBe(true)
      expect(prefStore.fontSize).toBe(16)
    })

    it('also handles the plus key and Ctrl variants', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 16

      mountComponent()
      await flush()

      expect(fireKeydown('+', { ctrlKey: true })).toBe(true)
      expect(prefStore.fontSize).toBe(17)
      expect(fireKeydown('-', { ctrlKey: true })).toBe(true)
      expect(prefStore.fontSize).toBe(16)
      expect(fireKeydown('0', { ctrlKey: true })).toBe(true)
      expect(prefStore.fontSize).toBe(16)
    })

    it('does NOT prevent or change anything for regular keys', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 16

      mountComponent()
      await flush()

      expect(fireKeydown('=', {})).toBe(false)
      expect(fireKeydown('a', { metaKey: true })).toBe(false)
      expect(prefStore.fontSize).toBe(16)
    })

    it('persists key-driven changes after the debounce', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.fontSize = 16
      const persistSpy = vi.spyOn(prefStore, 'SET_SINGLE_PREFERENCE')

      mountComponent()
      await flush()

      fireKeydown('=', { ctrlKey: true })
      fireKeydown('=', { ctrlKey: true })
      expect(prefStore.fontSize).toBe(18)
      await settleDebounce()
      expect(persistSpy).toHaveBeenCalledWith({ type: 'fontSize', value: 18 })
    })
  })

  describe('Command Palette shortcut (FIX-010)', () => {
    const flush = () => new Promise(r => setTimeout(r, 0))

    it.runIf(process.platform === 'darwin')('dispatches the root palette by physical KeyP on Shift+Command+P', async () => {
      mountComponent()
      await flush()

      const event = new KeyboardEvent('keydown', {
        key: 'P', code: 'KeyP', metaKey: true, shiftKey: true,
        bubbles: true, cancelable: true
      })
      document.dispatchEvent(event)

      expect(event.defaultPrevented).toBe(true)
      expect(executeCommandByIdMock).toHaveBeenCalledWith('view.command-palette')
    })

    it.runIf(process.platform === 'darwin')('ignores composing, repeated and mismatched chords', async () => {
      mountComponent()
      await flush()
      executeCommandByIdMock.mockClear()

      document.dispatchEvent(new KeyboardEvent('keydown', {
        key: 'P', code: 'KeyP', metaKey: true, shiftKey: false, bubbles: true
      }))
      const composing = new KeyboardEvent('keydown', {
        key: 'P', code: 'KeyP', metaKey: true, shiftKey: true, bubbles: true
      })
      Object.defineProperty(composing, 'isComposing', { value: true })
      document.dispatchEvent(composing)
      document.dispatchEvent(new KeyboardEvent('keydown', {
        key: 'P', code: 'KeyP', metaKey: true, shiftKey: true, repeat: true, bubbles: true
      }))
      document.dispatchEvent(new KeyboardEvent('keydown', {
        key: 'P', code: 'KeyP', metaKey: true, shiftKey: true, ctrlKey: true, bubbles: true
      }))
      document.dispatchEvent(new KeyboardEvent('keydown', {
        key: 'P', code: 'KeyP', metaKey: true, shiftKey: true, altKey: true, bubbles: true
      }))

      expect(executeCommandByIdMock).not.toHaveBeenCalled()
    })

    it.runIf(process.platform === 'darwin')('removes the capture route on unmount', async () => {
      const wrapper = mountComponent()
      await flush()
      wrapper.unmount()
      _wrapper = null
      executeCommandByIdMock.mockClear()

      document.dispatchEvent(new KeyboardEvent('keydown', {
        key: 'P', code: 'KeyP', metaKey: true, shiftKey: true, bubbles: true
      }))

      expect(executeCommandByIdMock).not.toHaveBeenCalled()
    })

    it.runIf(process.platform === 'darwin')('does not install the route after an interrupted mount', async () => {
      let finishRegistration
      listenCommandCenterBusMock.mockImplementationOnce(() => new Promise((resolve) => {
        finishRegistration = resolve
      }))
      const wrapper = mountComponent()
      wrapper.unmount()
      _wrapper = null
      finishRegistration()
      await flush()

      document.dispatchEvent(new KeyboardEvent('keydown', {
        key: 'P', code: 'KeyP', metaKey: true, shiftKey: true, bubbles: true
      }))

      expect(executeCommandByIdMock).not.toHaveBeenCalled()
    })
  })

  describe('setupDragDropHandler', () => {
    const flush = () => new Promise(r => setTimeout(r, 0))

    const fireDragover = (types, items = []) => {
      const evt = new Event('dragover', { bubbles: true, cancelable: true })
      evt.dataTransfer = {
        types,
        items,
        dropEffect: '',
        get effectAllowed() { return 'all' }
      }
      evt.preventDefault = vi.fn()
      evt.stopPropagation = vi.fn()
      window.dispatchEvent(evt)
      return evt
    }

    // C-46: the import dialog only opens while a document is open; with
    // no file open the welcome screen owns the drop affordance and
    // forwards drops itself, so these tests open a file first.
    const openAFile = async () => {
      const { useEditorStore } = await import('@/store/editor')
      const editorStore = useEditorStore()
      editorStore.currentFile = {
        id: 'tab-drag',
        markdown: '# open',
        pathname: '/tmp/drag.md',
        filename: 'drag.md',
        isSaved: true,
        cursor: null,
        wordCount: null,
        muyaIndexCursor: null
      }
    }

    it('ignores dragover with no dataTransfer types', async () => {
      await openAFile()
      mountComponent()
      await flush()
      bus.emit.mockClear()

      const evt = fireDragover([])

      expect(bus.emit).not.toHaveBeenCalledWith('importDialog', expect.anything())
    })

    it('shows import dialog for non-image file drag', async () => {
      await openAFile()
      mountComponent()
      await flush()
      bus.emit.mockClear()

      const evt = fireDragover(
        ['Files'],
        [{ type: 'text/plain' }, { type: 'text/plain' }]
      )

      expect(evt.preventDefault).toHaveBeenCalled()
      expect(bus.emit).toHaveBeenCalledWith('importDialog', true)
      expect(evt.dataTransfer.dropEffect).toBe('copy')
    })

    it('sets dropEffect to copy for single image drag', async () => {
      await openAFile()
      mountComponent()
      await flush()
      bus.emit.mockClear()

      const evt = fireDragover(
        ['Files'],
        [{ type: 'image/png' }]
      )

      expect(evt.dataTransfer.dropEffect).toBe('copy')
    })

    it('stops propagation for non-file drag', async () => {
      await openAFile()
      mountComponent()
      await flush()
      bus.emit.mockClear()

      const evt = fireDragover(['text/plain'])

      expect(evt.stopPropagation).toHaveBeenCalled()
      expect(evt.dataTransfer.dropEffect).toBe('none')
    })

    it('does not open the import dialog while the welcome screen is up (C-46)', async () => {
      const { useEditorStore } = await import('@/store/editor')
      const editorStore = useEditorStore()
      editorStore.currentFile = { id: 'tab-none' } // no markdown → welcome screen
      mountComponent()
      await flush()
      bus.emit.mockClear()

      const evt = fireDragover(
        ['Files'],
        [{ type: 'text/plain' }, { type: 'text/plain' }]
      )

      // Still a valid drop target — the welcome screen handles it.
      expect(evt.preventDefault).toHaveBeenCalled()
      expect(evt.dataTransfer.dropEffect).toBe('copy')
      expect(bus.emit).not.toHaveBeenCalledWith('importDialog', expect.anything())
    })

    it('clears existing timer on repeated drag', async () => {
      const flushInner = () => new Promise(r => setTimeout(r, 0))
      await openAFile()
      mountComponent()
      await flushInner()
      bus.emit.mockClear()

      const fireDrag = () => {
        const evt = new Event('dragover', { bubbles: true, cancelable: true })
        evt.dataTransfer = {
          types: ['Files'],
          items: [{ type: 'text/plain' }, { type: 'text/plain' }],
          dropEffect: ''
        }
        evt.preventDefault = vi.fn()
        window.dispatchEvent(evt)
      }

      fireDrag()
      fireDrag()

      expect(bus.emit).toHaveBeenCalledWith('importDialog', true)
    })

    it('emits importDialog false after timer fires', async () => {
      const flushInner = () => new Promise(r => setTimeout(r, 0))
      await openAFile()
      mountComponent()
      await flushInner()
      bus.emit.mockClear()

      vi.useFakeTimers()

      const evt = new Event('dragover', { bubbles: true, cancelable: true })
      evt.dataTransfer = {
        types: ['Files'],
        items: [{ type: 'text/plain' }, { type: 'text/plain' }],
        dropEffect: ''
      }
      evt.preventDefault = vi.fn()
      window.dispatchEvent(evt)

      vi.advanceTimersByTime(300)

      expect(bus.emit).toHaveBeenCalledWith('importDialog', false)
      vi.useRealTimers()
    })
  })

  describe('onMounted', () => {
    it('hydrates preferences from initialState', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.SET_USER_PREFERENCE = vi.fn()

      window.marktext.initialState = { theme: 'dark', fontSize: 16 }

      mountComponent()
      await nextTick()

      expect(prefStore.SET_USER_PREFERENCE).toHaveBeenCalledWith({ theme: 'dark', fontSize: 16 })
    })

    it('does not call SET_USER_PREFERENCE when no initialState', async () => {
      const { usePreferencesStore } = await import('@/store/preferences')
      const prefStore = usePreferencesStore()
      prefStore.SET_USER_PREFERENCE = vi.fn()

      window.marktext.initialState = null

      mountComponent()
      await nextTick()

      expect(prefStore.SET_USER_PREFERENCE).not.toHaveBeenCalled()
    })

    it('handles addCommonStyle error gracefully', async () => {
      const flush = () => new Promise(r => setTimeout(r, 0))
      const { addCommonStyle } = await import('@/util/theme')
      addCommonStyle.mockImplementation(() => { throw new Error('style-fail') })
      const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => {})

      mountComponent()
      await flush()

      expect(errorSpy).toHaveBeenCalledWith(
        '[app][addCommonStyle] failed:',
        expect.any(Object),
        expect.any(Error)
      )
      addCommonStyle.mockImplementation(() => {})
      errorSpy.mockRestore()
    })
  })
})
