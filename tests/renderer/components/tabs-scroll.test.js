/**
 * C-6: active-tab strip auto-scroll.
 *
 * Pins every branch of the pure geometry helper computeActiveTabScroll and
 * the tabs.vue integration (watcher on [currentFile.id, tab id order] plus
 * the post-mount call) using stubbed offsetLeft/offsetWidth/clientWidth —
 * jsdom has no layout, so geometry is defined per element.
 */
// FILE: tests/renderer/components/tabs-scroll.test.js
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Verify the C-6 active-tab auto-scroll behavior end to end at the component level.
//   SCOPE: computeActiveTabScroll pure branches; tabs.vue watcher, mount hook, guards.
//   DEPENDS: @/util/tabsScroll, @/components/editorWithTabs/tabs.vue, test pinia
//   LINKS: M-011, V-M-011 scenario-24, .grace/changes/archive/C-6
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   i18n - shared vue-i18n instance for component mounts
//   resizeObservers - captured ResizeObserverStub instances (C-7 resize trigger)
//   ResizeObserverStub - global ResizeObserver stand-in capturing callbacks, observed elements, disconnect
//   stubElement - define jsdom geometry properties (offsetLeft/offsetWidth/clientWidth/scrollLeft) on an element
//   makeTabs - build the shared 5-tab strip fixture (100px tabs, 250px viewport)
//   seedAndMount - seed the editor store with the strip and mount tabs.vue with stubbed geometry
// END_MODULE_MAP
import { mount, shallowMount } from '@vue/test-utils'
import { h, nextTick } from 'vue'
import { setupTestPinia } from '../pinia'
import { createI18n } from 'vue-i18n'
import { computeActiveTabScroll } from '@/util/tabsScroll'
import { useEditorStore } from '@/store/editor'
import { useLayoutStore } from '@/store/layout'
import { usePinnedStore } from '@/store/pinned'
import { showContextMenu } from '@/contextMenu/tabs'
import Tabs from '@/components/editorWithTabs/tabs.vue'
import dragula from 'dragula'
import bus from '@/bus'

vi.mock('@/bus', () => ({
  default: { on: vi.fn(), off: vi.fn(), emit: vi.fn() }
}))

vi.mock('dom-autoscroller', () => ({
  default: vi.fn(() => ({ down: false, destroy: vi.fn() }))
}))

vi.mock('dragula', () => ({
  default: vi.fn(() => {
    const handlers = new Map()
    return {
      on(event, handler) {
        handlers.set(event, handler)
        return this
      },
      emit(event, ...args) {
        handlers.get(event)(...args)
      },
      cancel: vi.fn(() => handlers.get('dragend')()),
      destroy: vi.fn(),
      dragging: false
    }
  })
}))

vi.mock('@/contextMenu/tabs', () => ({
  showContextMenu: vi.fn()
}))

const i18n = createI18n({ legacy: false, locale: 'en', messages: { en: {} } })

/* ── geometry stubbing (jsdom has no layout) ─────────────────────── */
const stubElement = (el, props) => {
  for (const [key, value] of Object.entries(props)) {
    if (key === 'scrollLeft') {
      let backing = value
      Object.defineProperty(el, 'scrollLeft', {
        configurable: true,
        get: () => backing,
        set: (v) => {
          backing = v
        }
      })
    } else {
      Object.defineProperty(el, key, { configurable: true, get: () => value })
    }
  }
}

/* ── ResizeObserver stub (C-7) ───────────────────────────────────── */
const resizeObservers = []
class ResizeObserverStub {
  constructor(callback) {
    this.callback = callback
    this.observed = []
    this.disconnect = vi.fn()
    resizeObservers.push(this)
  }
  observe(el) {
    this.observed.push(el)
  }
  unobserve() {}
}
vi.stubGlobal('ResizeObserver', ResizeObserverStub)

/* ── shared 5-tab strip: tabs are 100px wide, viewport 250px ─────── */
const makeTabs = () =>
  [1, 2, 3, 4, 5].map((n) => ({
    id: `tab-${n}`,
    filename: `file${n}.md`,
    pathname: `/tmp/file${n}.md`,
    isSaved: true
  }))

const seedAndMount = async ({ currentFileIndex = 0, initialScrollLeft = 0, attachTo } = {}) => {
  const pinia = setupTestPinia()
  const editorStore = useEditorStore()
  const strip = makeTabs()
  editorStore.tabs = strip
  editorStore.currentFile = strip[currentFileIndex]

  const wrapper = shallowMount(Tabs, { attachTo, global: { plugins: [pinia, i18n] } })

  const container = wrapper.find('.scrollable-tabs').element
  stubElement(container, { clientWidth: 250, scrollLeft: initialScrollLeft })
  wrapper.findAll('li').forEach((li, i) => {
    stubElement(li.element, { offsetLeft: i * 100, offsetWidth: 100 })
  })

  return { wrapper, editorStore, layoutStore: useLayoutStore(), container, strip }
}

describe('tab keyboard actions', () => {
  it.each(['Enter', ' '])('activates the focused tab on %j without handling unrelated keys', async (key) => {
    const { wrapper, editorStore } = await seedAndMount()
    const activate = vi.spyOn(editorStore, 'UPDATE_CURRENT_FILE').mockImplementation((tab) => { editorStore.currentFile = tab })
    try {
      const tab = wrapper.get('[data-id="tab-2"]').element
      const unrelated = new KeyboardEvent('keydown', { key: 'F10', bubbles: true, cancelable: true })
      tab.dispatchEvent(unrelated)
      expect(unrelated.defaultPrevented).toBe(false)
      expect(activate).not.toHaveBeenCalled()
      expect(showContextMenu).not.toHaveBeenCalled()

      const activation = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true })
      tab.dispatchEvent(activation)
      await nextTick()
      expect(activation.defaultPrevented).toBe(true)
      expect(activate).toHaveBeenCalledExactlyOnceWith(editorStore.tabs[1])
      expect(wrapper.get('[aria-current="true"]').attributes('data-id')).toBe('tab-2')
    } finally {
      activate.mockRestore()
      wrapper.unmount()
    }
  })

  it.each([['ContextMenu', false], ['F10', true]])('routes %s to the focused tab without activating it', async (key, shiftKey) => {
    const { wrapper, editorStore } = await seedAndMount({ attachTo: document.body })
    try {
      const tab = wrapper.get('[data-id="tab-2"]').element
      stubElement(tab, { getBoundingClientRect: () => ({ left: 120, bottom: 60 }) })
      tab.focus()
      const menu = new KeyboardEvent('keydown', { key, shiftKey, bubbles: true, cancelable: true })
      tab.dispatchEvent(menu)

      expect(menu.defaultPrevented).toBe(true)
      expect(showContextMenu).toHaveBeenCalledExactlyOnceWith({ clientX: 120, clientY: 60 }, editorStore.tabs[1])
      expect(editorStore.currentFile.id).toBe('tab-1')
      expect(document.activeElement).toBe(tab)
    } finally {
      wrapper.unmount()
    }
  })
})

describe('tab strip overflow focus', () => {
  let host
  let wrapper
  let layoutStore
  let measureStrip
  let observer
  let outside

  const settleFrame = async () => {
    vi.advanceTimersToNextFrame()
    await nextTick()
  }

  beforeEach(async () => {
    vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame'] })
    outside = document.createElement('button')
    document.body.append(outside)
    const pinia = setupTestPinia()
    const editorStore = useEditorStore()
    editorStore.tabs = makeTabs()
    editorStore.currentFile = editorStore.tabs[0]
    layoutStore = useLayoutStore()
    layoutStore.showTabBar = true
    host = mount({
      props: { visible: Boolean },
      setup: (props) => () => props.visible ? h(Tabs) : null
    }, {
      attachTo: document.body,
      props: { visible: true },
      global: { plugins: [pinia, i18n] }
    })
    wrapper = host.getComponent(Tabs)
    measureStrip = vi.spyOn(wrapper.element, 'getBoundingClientRect').mockReturnValue({ width: 500 })
    stubElement(wrapper.get('.tabs-container').element, { getBoundingClientRect: () => ({ width: 500 }) })
    stubElement(wrapper.get('.new-file').element, { getBoundingClientRect: () => ({ width: 28 }) })
    observer = resizeObservers.at(-1)
    await settleFrame()
    bus.emit.mockClear()
  })

  afterEach(() => {
    host?.unmount()
    host = undefined
    outside?.remove()
    vi.useRealTimers()
  })

  it('opens the document list from the visible overflow control and passes its focus anchor', async () => {
    const toggle = wrapper.get('.open-documents-toggle')
    expect(toggle.attributes('aria-expanded')).toBe('false')

    await toggle.trigger('click')

    expect(bus.emit).toHaveBeenCalledExactlyOnceWith('mt::toggle-open-documents', toggle.element)
  })

  it.each([true, false])('coalesces an exact-fit resize and restores focus only if overflow held it (%s)', async (focusOverflow) => {
    const toggle = wrapper.get('.open-documents-toggle').element
    const focused = focusOverflow ? toggle : outside
    focused.focus()
    expect(document.activeElement).toBe(focused)
    measureStrip.mockClear()
    measureStrip.mockReturnValue({ width: 528 })
    observer.callback([{ contentRect: { width: 528 } }])
    observer.callback([{ contentRect: { width: 528 } }])
    await settleFrame()

    expect(measureStrip).toHaveBeenCalledOnce()
    expect(wrapper.find('.open-documents-toggle').exists()).toBe(false)
    if (focusOverflow) {
      expect(bus.emit).toHaveBeenCalledExactlyOnceWith('mt::open-documents-editor-fallback')
    } else {
      expect(document.activeElement).toBe(outside)
      expect(bus.emit).not.toHaveBeenCalledWith('mt::open-documents-editor-fallback')
    }
  })

  it('preserves an outside focus destination when the strip is hidden', async () => {
    wrapper.get('.open-documents-toggle').element.focus()
    layoutStore.showTabBar = false
    await nextTick()
    outside.focus()
    await settleFrame()

    expect(wrapper.find('.open-documents-toggle').exists()).toBe(false)
    expect(document.activeElement).toBe(outside)
    expect(bus.emit).not.toHaveBeenCalledWith('mt::open-documents-editor-fallback')
  })

  it('hands off focus when hiding the strip leaves focus on the document body', async () => {
    const overflow = wrapper.get('.open-documents-toggle').element
    overflow.focus()
    layoutStore.showTabBar = false
    await nextTick()
    overflow.blur()
    await nextTick()
    await settleFrame()

    expect(wrapper.find('.open-documents-toggle').exists()).toBe(false)
    expect(bus.emit).toHaveBeenCalledExactlyOnceWith('mt::open-documents-editor-fallback')
  })

  it('preserves outside focus set by the parent while unmounting the overflow control', async () => {
    wrapper.get('.open-documents-toggle').element.focus()
    const change = host.setProps({ visible: false })
    await change
    outside.focus()
    await settleFrame()

    expect(document.activeElement).toBe(outside)
    expect(bus.emit).not.toHaveBeenCalledWith('mt::open-documents-editor-fallback')
  })

  it('hands off focus and cancels a queued measurement when the strip unmounts', async () => {
    wrapper.get('.open-documents-toggle').element.focus()
    measureStrip.mockClear()
    observer.callback([{ contentRect: { width: 520 } }])
    await host.setProps({ visible: false })
    await settleFrame()

    expect(measureStrip).not.toHaveBeenCalled()
    expect(bus.emit).toHaveBeenCalledExactlyOnceWith('mt::open-documents-editor-fallback')
  })
})

describe('tab drag reorder', () => {
  const tabIds = (editorStore) => editorStore.displayedTabs.map(({ id }) => id)

  it('refuses a drag that starts after the stored tab has closed', async () => {
    const { wrapper, editorStore } = await seedAndMount()
    try {
      const group = wrapper.get('.tabs-container').element
      const staleTab = wrapper.get('[data-id="tab-2"]').element
      const drake = dragula.mock.results.at(-1).value
      const { accepts } = dragula.mock.calls.at(-1)[1]
      const exchange = vi.spyOn(editorStore, 'EXCHANGE_TABS_BY_ID')
      editorStore.tabs.splice(1, 1)
      expect(staleTab.parentElement).toBe(group)

      drake.emit('drag', staleTab)
      expect(accepts(staleTab, group, group, null)).toBe(false)
      drake.emit('drop', staleTab, group, group, null)
      await nextTick()

      expect(exchange).not.toHaveBeenCalled()
      expect(tabIds(editorStore)).toEqual(['tab-1', 'tab-3', 'tab-4', 'tab-5'])
    } finally {
      wrapper.unmount()
    }
  })

  it('commits a drop at the end of the same group and preserves the active tab', async () => {
    const { wrapper, editorStore } = await seedAndMount({ currentFileIndex: 1 })
    try {
      const group = wrapper.get('.tabs-container').element
      const dragged = wrapper.get('[data-id="tab-2"]').element
      const drake = dragula.mock.results.at(-1).value
      const { accepts } = dragula.mock.calls.at(-1)[1]
      drake.emit('drag', dragged)
      expect(accepts(dragged, group, group, null)).toBe(true)

      group.append(dragged)
      drake.emit('drop', dragged, group, group, null)
      drake.emit('dragend', dragged)
      await nextTick()

      expect(tabIds(editorStore)).toEqual(['tab-1', 'tab-3', 'tab-4', 'tab-5', 'tab-2'])
      expect(wrapper.findAll('li').map((tab) => tab.attributes('data-id'))).toEqual(tabIds(editorStore))
      expect(wrapper.get('[aria-current="true"]').attributes('data-id')).toBe('tab-2')
    } finally {
      wrapper.unmount()
    }
  })

  it('refuses a cross-group drop and cancels when the accepted destination becomes pinned', async () => {
    const { wrapper, editorStore } = await seedAndMount()
    try {
      const pins = usePinnedStore()
      pins.pinnedFiles = ['/tmp/file1.md']
      await nextTick()
      const group = wrapper.get('.tabs-container').element
      const pinned = wrapper.get('[data-id="tab-1"]').element
      const dragged = wrapper.get('[data-id="tab-2"]').element
      const destination = wrapper.get('[data-id="tab-4"]').element
      const drake = dragula.mock.results.at(-1).value
      const { accepts } = dragula.mock.calls.at(-1)[1]

      drake.emit('drag', dragged)
      expect(accepts(dragged, group, group, pinned)).toBe(false)
      expect(accepts(dragged, group, group, destination)).toBe(true)
      pins.pinnedFiles.push('/tmp/file4.md')
      expect(drake.cancel).toHaveBeenCalledExactlyOnceWith(true)

      drake.emit('drop', dragged, group, group, destination)
      expect(editorStore.tabs.map(({ id }) => id)).toEqual(['tab-1', 'tab-2', 'tab-3', 'tab-4', 'tab-5'])
      expect(tabIds(editorStore)).toEqual(['tab-1', 'tab-4', 'tab-2', 'tab-3', 'tab-5'])
    } finally {
      wrapper.unmount()
    }
  })

  it('drops a trailing pointer click from a drag and accepts the next ordinary pointer interaction', async () => {
    const { wrapper, editorStore } = await seedAndMount()
    try {
      const dragged = wrapper.get('[data-id="tab-2"]').element
      const next = wrapper.get('[data-id="tab-3"]').element
      const drake = dragula.mock.results.at(-1).value
      drake.emit('drag', dragged)
      drake.emit('dragend', dragged)

      const secondaryButton = Object.assign(new Event('pointerdown', { bubbles: true }), { isPrimary: true, button: 2 })
      next.dispatchEvent(secondaryButton)
      const trailing = new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1 })
      next.dispatchEvent(trailing)
      expect(trailing.defaultPrevented).toBe(true)
      expect(editorStore.currentFile.id).toBe('tab-1')

      const keyboard = new MouseEvent('click', { bubbles: true, cancelable: true, detail: 0 })
      next.dispatchEvent(keyboard)
      expect(editorStore.currentFile.id).toBe('tab-3')

      const pointer = Object.assign(new Event('pointerdown', { bubbles: true }), { isPrimary: true, button: 0 })
      dragged.dispatchEvent(pointer)
      dragged.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, detail: 1 }))
      expect(editorStore.currentFile.id).toBe('tab-2')
    } finally {
      wrapper.unmount()
    }
  })

  it('restores focus when moving the keyed tab blurs the same node', async () => {
    const { wrapper, editorStore } = await seedAndMount({ attachTo: document.body })
    const group = wrapper.get('.tabs-container').element
    const focused = wrapper.get('[data-id="tab-2"]').element
    const nativeInsertBefore = group.insertBefore.bind(group)
    stubElement(focused, { getClientRects: () => [focused.getBoundingClientRect()] })
    const moving = vi.spyOn(group, 'insertBefore').mockImplementation((element, before) => {
      if (document.activeElement === focused) focused.blur()
      return nativeInsertBefore(element, before)
    })
    try {
      focused.focus()
      expect(document.activeElement).toBe(focused)
      editorStore.EXCHANGE_TABS_BY_ID({ fromId: 'tab-2', toId: 'tab-4', position: 'after' })
      await nextTick()
      await nextTick()
      expect(moving).toHaveBeenCalled()
      expect(wrapper.get('[data-id="tab-2"]').element).toBe(focused)
      expect(document.activeElement).toBe(focused)
    } finally {
      moving.mockRestore()
      wrapper.unmount()
    }
  })

  it('keeps a tab drag through descendant blur and cancels when the window loses focus', async () => {
    const { wrapper } = await seedAndMount({ currentFileIndex: 1, attachTo: document.body })
    const tab = wrapper.get('[data-id="tab-2"]').element
    const drake = dragula.mock.results.at(-1).value
    try {
      tab.focus()
      drake.emit('drag', tab)
      tab.blur()
      expect(document.activeElement).toBe(document.body)
      expect(drake.cancel).not.toHaveBeenCalled()

      window.dispatchEvent(new Event('blur'))
      expect(drake.cancel).toHaveBeenCalledExactlyOnceWith(true)
      window.dispatchEvent(new Event('blur'))
      expect(drake.cancel).toHaveBeenCalledTimes(1)
    } finally {
      wrapper.unmount()
    }
  })

  it('returns focus to the editor when the focused dragged tab disappears', async () => {
    const { wrapper, editorStore } = await seedAndMount({ currentFileIndex: 1, attachTo: document.body })
    try {
      const dragged = wrapper.get('[data-id="tab-2"]').element
      const drake = dragula.mock.results.at(-1).value
      bus.emit.mockClear()
      dragged.focus()
      expect(document.activeElement).toBe(dragged)

      drake.emit('drag', dragged)
      editorStore.tabs.splice(1, 1)
      await nextTick()

      expect(drake.cancel).toHaveBeenCalledExactlyOnceWith(true)
      expect(wrapper.find('[data-id="tab-2"]').exists()).toBe(false)
      expect(bus.emit).toHaveBeenCalledWith('mt::open-documents-editor-fallback')
    } finally {
      wrapper.unmount()
    }
  })

  it.each([
    { state: 'temporarily loses focus', movesFocus: false },
    { state: 'hands focus to another control', movesFocus: true }
  ])('settles a surviving drag when its tab $state', async ({ movesFocus }) => {
    const outside = document.createElement('button')
    document.body.append(outside)
    const { wrapper } = await seedAndMount({ currentFileIndex: 1, attachTo: document.body })
    try {
      const dragged = wrapper.get('[data-id="tab-2"]').element
      const drake = dragula.mock.results.at(-1).value
      stubElement(dragged, { getClientRects: () => [dragged.getBoundingClientRect()] })
      bus.emit.mockClear()
      dragged.focus()
      drake.emit('drag', dragged)
      if (movesFocus) outside.focus()
      else dragged.blur()
      drake.emit('dragend', dragged)
      await nextTick()

      expect(document.activeElement).toBe(movesFocus ? outside : dragged)
      expect(bus.emit).not.toHaveBeenCalledWith('mt::open-documents-editor-fallback')
    } finally {
      wrapper.unmount()
      outside.remove()
    }
  })
})

describe('computeActiveTabScroll (pure geometry)', () => {
  it('returns null when the tab is already fully visible', () => {
    expect(
      computeActiveTabScroll({ activeLeft: 100, activeWidth: 100, scrollLeft: 0, viewportWidth: 250 })
    ).toBeNull()
  })

  it('left-clipped tab aligns its left edge with the viewport', () => {
    expect(
      computeActiveTabScroll({ activeLeft: 100, activeWidth: 100, scrollLeft: 250, viewportWidth: 250 })
    ).toBe(100)
  })

  it('right-clipped tab aligns its right edge with the viewport', () => {
    expect(
      computeActiveTabScroll({ activeLeft: 400, activeWidth: 100, scrollLeft: 0, viewportWidth: 250 })
    ).toBe(250)
  })

  it('clamps the target at 0 (left edge of the strip)', () => {
    expect(
      computeActiveTabScroll({ activeLeft: 0, activeWidth: 100, scrollLeft: 250, viewportWidth: 250 })
    ).toBe(0)
  })

  it('tab wider than the viewport left-aligns and stays idempotent', () => {
    expect(
      computeActiveTabScroll({ activeLeft: 30, activeWidth: 400, scrollLeft: 0, viewportWidth: 250 })
    ).toBe(30)
    // Re-triggering from the scrolled position returns the same target (no
    // oscillation between the two clip branches).
    expect(
      computeActiveTabScroll({ activeLeft: 30, activeWidth: 400, scrollLeft: 30, viewportWidth: 250 })
    ).toBe(30)
  })
})

describe('tabs.vue — active tab auto-scroll (C-6)', () => {
  it('switching to an off-screen right tab scrolls the strip to reveal it', async () => {
    const { editorStore, container } = await seedAndMount()
    await nextTick() // flush the mount hook (tab-1 visible → no-op)
    expect(container.scrollLeft).toBe(0)

    editorStore.currentFile = editorStore.tabs[4] // tab-5 at 400..500, viewport 250
    await nextTick()
    await nextTick()
    expect(container.scrollLeft).toBe(250)
  })

  it('switching to a left-clipped tab scrolls the strip left', async () => {
    // Start on tab-2 with scrollLeft 100 (window 100..350 → tab-2 visible,
    // so the mount hook must not move the strip).
    const { editorStore, container } = await seedAndMount({
      currentFileIndex: 1,
      initialScrollLeft: 100
    })
    await nextTick()
    expect(container.scrollLeft).toBe(100)

    editorStore.currentFile = editorStore.tabs[0] // tab-1 at 0..100, clipped left
    await nextTick()
    await nextTick()
    expect(container.scrollLeft).toBe(0)
  })

  it('switching between fully visible tabs does not scroll', async () => {
    // Window 50..300: tab-3 (200..300) and tab-2 (100..200) both visible.
    const { editorStore, container } = await seedAndMount({
      currentFileIndex: 2,
      initialScrollLeft: 50
    })
    await nextTick()
    expect(container.scrollLeft).toBe(50)

    editorStore.currentFile = editorStore.tabs[1]
    await nextTick()
    await nextTick()
    expect(container.scrollLeft).toBe(50)
  })

  it('reorder that moves the active tab off-screen scrolls even though its id is unchanged', async () => {
    const { wrapper, editorStore, container } = await seedAndMount()
    const strip = editorStore.tabs
    editorStore.currentFile = strip[4]
    await nextTick()
    await nextTick()
    expect(container.scrollLeft).toBe(250)

    // Drag tab-5 (still active) to the front of the strip: left 0..100.
    editorStore.tabs = [strip[4], strip[0], strip[1], strip[2], strip[3]]
    await nextTick() // DOM patched; watcher schedules the scroll callback

    // Vue moved the same keyed nodes, so the static geometry stubs are stale —
    // re-stub for the new visual order before the callback runs.
    wrapper.findAll('li').forEach((li, i) => {
      stubElement(li.element, { offsetLeft: i * 100, offsetWidth: 100 })
    })
    await nextTick()
    expect(container.scrollLeft).toBe(0)
  })

  it('real in-place splice reorder (EXCHANGE_TABS_BY_ID) triggers the scroll', async () => {
    const { wrapper, editorStore, container } = await seedAndMount()
    editorStore.currentFile = editorStore.tabs[4]
    await nextTick()
    await nextTick()
    expect(container.scrollLeft).toBe(250)

    // The production drag-drop path mutates the array in place (splice), not
    // by replacement — this pins the reactive dependency on reindexing.
    editorStore.EXCHANGE_TABS_BY_ID({ fromId: 'tab-5', toId: 'tab-1' })
    expect(editorStore.tabs[0].id).toBe('tab-5')
    await nextTick()

    wrapper.findAll('li').forEach((li, i) => {
      stubElement(li.element, { offsetLeft: i * 100, offsetWidth: 100 })
    })
    await nextTick()
    expect(container.scrollLeft).toBe(0)
  })

  it('clears the selected tab when the last document in the editor closes', async () => {
    const { wrapper, editorStore } = await seedAndMount()
    try {
      const active = editorStore.tabs[0]
      editorStore.tabs = [active]
      await nextTick()
      expect(wrapper.get('[aria-current="true"]').attributes('data-id')).toBe(active.id)

      editorStore.FORCE_CLOSE_TAB(active, undefined, undefined, { recordHistory: false })
      await nextTick()

      expect(wrapper.find('[aria-current="true"]').exists()).toBe(false)
      expect(wrapper.findAll('li')).toHaveLength(0)
      expect(wrapper.get('.new-file').exists()).toBe(true)
    } finally {
      wrapper.unmount()
    }
  })

  it('replacing currentFile with a clone of the same id does not re-scroll', async () => {
    // Start on visible tab-2 at scrollLeft 0, then manually wheel to 250 —
    // if the watcher fired on the clone (same join string), tab-2 would be
    // left-clipped and the strip would jump to 100; it must stay at 250.
    const { editorStore, container } = await seedAndMount({ currentFileIndex: 1 })
    await nextTick()
    container.scrollLeft = 250

    editorStore.currentFile = { ...editorStore.tabs[1] }
    await nextTick()
    await nextTick()
    expect(container.scrollLeft).toBe(250)
  })

  it('keeps the user’s scroll position when a pin change moves an off-screen active tab', async () => {
    const { editorStore, container } = await seedAndMount({ currentFileIndex: 1 })
    await nextTick()
    container.scrollLeft = 250
    usePinnedStore().pinnedFiles = ['/tmp/file5.md']

    await nextTick()
    await nextTick()
    expect(editorStore.displayedTabs[0].id).toBe('tab-5')
    expect(editorStore.currentFile.id).toBe('tab-2')
    expect(container.scrollLeft).toBe(250)
  })

  it('re-showing the hidden tab bar scrolls the active tab back into view', async () => {
    const { layoutStore, editorStore, container } = await seedAndMount({ currentFileIndex: 4 })
    await nextTick()
    await nextTick()
    expect(container.scrollLeft).toBe(250)

    // display:none discards scrollLeft in a real browser; simulate that.
    layoutStore.showTabBar = false
    await nextTick()
    container.scrollLeft = 0

    layoutStore.showTabBar = true
    await nextTick()
    await nextTick()
    expect(container.scrollLeft).toBe(250)
  })

  it('a transient active id with no matching tab is a silent no-op', async () => {
    const { editorStore, container } = await seedAndMount({
      currentFileIndex: 2,
      initialScrollLeft: 100
    })
    await nextTick()
    expect(container.scrollLeft).toBe(100)

    editorStore.currentFile = { id: 'ghost', filename: 'g.md', pathname: '/tmp/g.md', isSaved: true }
    await nextTick()
    await nextTick()
    expect(container.scrollLeft).toBe(100)
  })

  it('initial mount scrolls a restored active tab beyond the fold into view', async () => {
    // seedAndMount stubs geometry synchronously right after mount, i.e.
    // before the post-mount nextTick(scrollActiveTabIntoView) runs.
    const { container } = await seedAndMount({ currentFileIndex: 4 })
    await nextTick()
    expect(container.scrollLeft).toBe(250)
  })

  it('container resize re-reveals the active tab (C-7)', async () => {
    // Active tab-5 aligned at scrollLeft 250 with a 250px viewport; the
    // strip then shrinks to 120px → tab-5 (400..500) must re-align to 380.
    const { container } = await seedAndMount({ currentFileIndex: 4 })
    await nextTick()
    expect(container.scrollLeft).toBe(250)

    const observer = resizeObservers[resizeObservers.length - 1]
    expect(observer.observed).toContain(container)

    stubElement(container, { clientWidth: 120, scrollLeft: 250 })
    observer.callback([{ contentRect: { width: 120 } }])
    await nextTick()
    await nextTick()
    expect(container.scrollLeft).toBe(380)
  })

  it('zero-width resize (display:none) never scrolls (C-7)', async () => {
    const { container } = await seedAndMount({ currentFileIndex: 1, initialScrollLeft: 100 })
    await nextTick()
    const observer = resizeObservers[resizeObservers.length - 1]
    observer.callback([{ contentRect: { width: 0 } }])
    await nextTick()
    await nextTick()
    expect(container.scrollLeft).toBe(100)
  })

  it('resize observer disconnects on unmount (C-7)', async () => {
    const { wrapper } = await seedAndMount()
    const observer = resizeObservers[resizeObservers.length - 1]
    wrapper.unmount()
    expect(observer.disconnect).toHaveBeenCalled()
  })
})
