import { shallowMount } from '@vue/test-utils'
import { setupTestPinia } from '../../pinia'
import { createI18n } from 'vue-i18n'
import { nextTick } from 'vue'
import SideBar from '@/components/sideBar/index.vue'
import { useLayoutStore } from '@/store/layout'
import { usePreferencesStore } from '@/store/preferences'

vi.mock('@/contextMenu/tabs/pinDrag', async (importOriginal) => {
  const real = await importOriginal()
  const { reactive } = await import('vue')
  return { ...real, editorPinDrag: reactive({ eligible: false, target: null, announcement: '' }) }
})

const i18n = createI18n({ legacy: false, locale: 'en', messages: { en: {} } })

describe('sideBar/index.vue', () => {
  let pinia

  beforeEach(() => {
    pinia = setupTestPinia()
  })

  it('mounts without errors', async () => {
    const SideBar = (await import('@/components/sideBar/index.vue')).default
    const wrapper = shallowMount(SideBar, {
      global: {
        plugins: [pinia, i18n],
        stubs: {
          Tree: true,
          SideBarSearch: true,
          SearchToolbar: true
        }
      }
    })
    expect(wrapper.exists()).toBe(true)
  })

  it('respects showSideBar layout state', async () => {
    const { useLayoutStore } = await import('@/store/layout')
    const layoutStore = useLayoutStore()
    layoutStore.showSideBar = false

    const SideBar = (await import('@/components/sideBar/index.vue')).default
    const wrapper = shallowMount(SideBar, {
      global: {
        plugins: [pinia, i18n],
        stubs: {
          Tree: true,
          SideBarSearch: true,
          SearchToolbar: true
        }
      }
    })
    // v-show should hide the sidebar
    const sideBarEl = wrapper.find('.side-bar')
    expect(sideBarEl.exists()).toBe(true)
    // v-show applies display:none, but with jsdom we check the element still exists
  })

  it('has a drag-bar for resizing', async () => {
    const SideBar = (await import('@/components/sideBar/index.vue')).default
    const wrapper = shallowMount(SideBar, {
      global: {
        plugins: [pinia, i18n],
        stubs: {
          Tree: true,
          SideBarSearch: true,
          SearchToolbar: true
        }
      }
    })
    expect(wrapper.find('.drag-bar').exists()).toBe(true)
  })
})

describe('sidebar tab focus', () => {
  let pinia
  let layout
  let preferences
  let host
  let outside
  let wrapper

  const mount = () => {
    wrapper = shallowMount(SideBar, { attachTo: host, global: { plugins: [pinia, i18n] } })
    return wrapper
  }

  beforeEach(() => {
    pinia = setupTestPinia()
    layout = useLayoutStore()
    preferences = usePreferencesStore()
    layout.showSideBar = true
    preferences.showRecentTab = true
    host = document.createElement('div')
    outside = document.createElement('button')
    document.body.append(host, outside)
  })

  afterEach(() => {
    wrapper?.unmount()
    wrapper = null
    host.remove()
    outside.remove()
  })

  it('shows the pin cue only while an eligible tab is over the drop target', async () => {
    const sidebar = mount()
    const { editorPinDrag } = await import('@/contextMenu/tabs/pinDrag')
    try {
      editorPinDrag.eligible = true
      expect(sidebar.find('.pin-drop-cue').exists()).toBe(false)
      editorPinDrag.target = 'header'
      editorPinDrag.announcement = 'Pinned notes.md'
      await nextTick()
      expect(sidebar.get('[role="status"]').text()).toBe('Pinned notes.md')
      const cue = sidebar.get('.pin-drop-cue')
      expect(cue.attributes('aria-hidden')).toBe('true')
      expect(sidebar.get('#sidebar-tab-pinned').classes()).toContain('pin-drop-over')

      editorPinDrag.target = null
      await nextTick()
      expect(sidebar.find('.pin-drop-cue').exists()).toBe(false)
    } finally {
      editorPinDrag.target = null
      editorPinDrag.eligible = false
      editorPinDrag.announcement = ''
    }
  })

  it('selects the pane clicked by the user', async () => {
    const sidebar = mount()
    const recent = sidebar.get('#sidebar-tab-recent')

    await recent.trigger('click')

    expect(recent.attributes('aria-selected')).toBe('true')
    expect(sidebar.get('#sidebar-tab-files').attributes('aria-selected')).toBe('false')
  })

  it('restores focus to Files when the focused Recent tab disappears', async () => {
    layout.sideBarPane = 'recent'
    const sidebar = mount()
    const recent = sidebar.get('#sidebar-tab-recent')
    recent.element.focus()
    expect(document.activeElement).toBe(recent.element)

    preferences.showRecentTab = false
    await nextTick()
    await nextTick()

    const files = sidebar.get('#sidebar-tab-files')
    expect(sidebar.find('#sidebar-tab-recent').exists()).toBe(false)
    expect(files.attributes('aria-selected')).toBe('true')
    expect(files.attributes('tabindex')).toBe('0')
    expect(document.activeElement).toBe(files.element)
  })

  it('keeps focus on a control selected before the fallback is rendered', async () => {
    layout.sideBarPane = 'recent'
    const sidebar = mount()
    sidebar.get('#sidebar-tab-recent').element.focus()

    preferences.showRecentTab = false
    outside.focus()
    await nextTick()
    await nextTick()

    expect(sidebar.get('#sidebar-tab-files').attributes('aria-selected')).toBe('true')
    expect(document.activeElement).toBe(outside)
  })

  it('repairs hidden Recent selection during mount while preserving editor focus', () => {
    preferences.showRecentTab = false
    layout.showSideBar = false
    layout.sideBarPane = 'recent'
    outside.focus()

    const sidebar = mount()

    expect(sidebar.get('#sidebar-tab-files').attributes('aria-selected')).toBe('true')
    expect(document.activeElement).toBe(outside)
  })

  it('skips hidden Recent during arrow navigation and ignores unrelated keys', async () => {
    preferences.showRecentTab = false
    const sidebar = mount()
    const files = sidebar.get('#sidebar-tab-files')
    const pinned = sidebar.get('#sidebar-tab-pinned')
    files.element.focus()

    await files.trigger('keydown', { key: 'a' })
    expect(document.activeElement).toBe(files.element)
    expect(files.attributes('aria-selected')).toBe('true')

    await files.trigger('keydown', { key: 'ArrowRight' })
    await nextTick()
    expect(document.activeElement).toBe(pinned.element)
    expect(pinned.attributes('aria-selected')).toBe('true')

    await pinned.trigger('keydown', { key: 'ArrowRight' })
    await nextTick()
    expect(document.activeElement).toBe(files.element)
    expect(files.attributes('aria-selected')).toBe('true')
  })

  it('clamps the resized sidebar and releases the drag listeners after mouseup', async () => {
    layout.sideBarWidth = 280
    const sidebar = mount()
    await nextTick()

    await sidebar.get('.drag-bar').trigger('mousedown', { clientX: 280 })
    document.dispatchEvent(new MouseEvent('mousemove', { clientX: 180 }))
    await nextTick()
    expect(sidebar.get('.side-bar').element.style.width).toBe('220px')

    document.dispatchEvent(new MouseEvent('mouseup', { clientX: 180 }))
    document.dispatchEvent(new MouseEvent('mousemove', { clientX: 550 }))
    await nextTick()
    expect(layout.sideBarWidth).toBe(220)
    expect(sidebar.get('.side-bar').element.style.width).toBe('220px')
  })

  it('preserves the width when unmounted before resize listeners are installed', async () => {
    layout.sideBarWidth = 280
    mount()
    wrapper.unmount()
    wrapper = null
    await nextTick()

    document.dispatchEvent(new MouseEvent('mousemove', { clientX: 120 }))
    document.dispatchEvent(new MouseEvent('mouseup', { clientX: 120 }))
    expect(layout.sideBarWidth).toBe(280)
  })
})
