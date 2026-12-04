// FILE: tests/renderer/components/sideBar/openDocuments.test.js
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Verify the editor-window Open documents list and its focus and action routes.
//   SCOPE: Editor order, row activation, focus after close and dismissal, bulk actions, and the tab context-menu proxy.
//   DEPENDS: Vue Test Utils, editor store, bus, document-tab context menu.
//   LINKS: .grace/graph/runtime.xml M-011; .grace/verification/runtime.xml V-M-011; C-SIDEBAR-FILES-RECENTS T-040.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   i18n - English message fixture for the popup's accessible names.
//   makeTabs - Saved files with duplicate names plus an unsaved untitled tab.
// END_MODULE_MAP

import { flushPromises, mount } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import bus from '@/bus'
import OpenDocuments from '@/components/editorWithTabs/openDocuments.vue'
import { showContextMenu } from '@/contextMenu/tabs'
import { useEditorStore } from '@/store/editor'
import { setupTestPinia } from '../../pinia'

vi.mock('@/contextMenu/tabs', () => ({
  showContextMenu: vi.fn()
}))

const i18n = createI18n({
  legacy: false,
  locale: 'en',
  messages: {
    en: {
      menu: { view: { openDocuments: 'Open documents' } },
      openDocuments: {
        empty: 'No open documents',
        untitled: 'Untitled document',
        unsaved: 'Unsaved changes',
        closeDocument: 'Close {name}',
        saveAll: 'Save all',
        closeAll: 'Close all'
      }
    }
  }
})

const makeTabs = () => [
  { id: 'a', pathname: '/workspace/notes.md', filename: 'notes.md', isSaved: true },
  { id: 'b', pathname: '/outside/notes.md', filename: 'notes.md', isSaved: true },
  { id: 'c', filename: 'Untitled-1', isSaved: false }
]

describe('Open documents', () => {
  let wrapper, editor, welcome

  beforeEach(() => {
    const pinia = setupTestPinia()
    editor = useEditorStore()
    editor.tabs = makeTabs()
    editor.currentFile = editor.tabs[1]
    vi.spyOn(HTMLElement.prototype, 'getClientRects').mockReturnValue([{}])
    wrapper = mount(OpenDocuments, {
      attachTo: document.body,
      global: { plugins: [pinia, i18n] }
    })
    welcome = document.createElement('h1')
    welcome.className = 'welcome-heading'
    welcome.tabIndex = -1
    document.body.append(welcome)
  })

  afterEach(() => {
    wrapper.unmount()
    welcome.remove()
    vi.restoreAllMocks()
  })

  const show = async () => {
    bus.emit('mt::open-documents')
    await flushPromises()
  }

  it('opens in editor order, distinguishes duplicate names, and refocuses on repeated View calls', async () => {
    await show()
    const rows = wrapper.findAll('.document-open')
    expect(rows.map((row) => row.attributes('aria-label'))).toEqual([
      'notes.md · /workspace',
      'notes.md · /outside',
      'Untitled-1 · Untitled document · Unsaved changes'
    ])
    expect(rows[1].attributes('aria-current')).toBe('true')
    expect(document.activeElement).toBe(rows[0].element)

    rows[2].element.focus()
    await show()
    expect(document.activeElement).toBe(rows[0].element)
  })

  it('dismisses and focuses the editor only after a successful activation', async () => {
    const update = vi.spyOn(editor, 'UPDATE_CURRENT_FILE')
      .mockReturnValueOnce(false)
      .mockImplementation((tab) => { editor.currentFile = tab })
    const editorHost = document.createElement('div')
    editorHost.className = 'editor-with-tabs'
    const surface = document.createElement('div')
    surface.className = 'container'
    surface.tabIndex = -1
    editorHost.append(surface)
    document.body.append(editorHost)
    try {
      await show()
      const first = wrapper.findAll('.document-open')[0]
      await first.trigger('click')
      await flushPromises()
      expect(wrapper.isVisible()).toBe(true)

      await first.trigger('click')
      await flushPromises()
      expect(update).toHaveBeenCalledTimes(2)
      expect(editor.currentFile.id).toBe('a')
      expect(wrapper.isVisible()).toBe(false)
      expect(document.activeElement).toBe(surface)
    } finally {
      editorHost.remove()
    }
  })

  it('keeps the list open on Cancel and focuses the next row after closing', async () => {
    const close = vi.spyOn(editor, 'CLOSE_TAB')
      .mockResolvedValueOnce({ status: 'cancelled' })
      .mockImplementation(async (tab) => editor.tabs.splice(editor.tabs.indexOf(tab), 1))
    await show()
    const closeButton = wrapper.findAll('.document-close')[0]
    await closeButton.trigger('click')
    await flushPromises()
    expect(document.activeElement).toBe(closeButton.element)

    await closeButton.trigger('click')
    await flushPromises()
    expect(close).toHaveBeenCalledTimes(2)
    expect(document.activeElement).toBe(wrapper.findAll('.document-open')[0].element)
    expect(document.activeElement.getAttribute('aria-label')).toBe('notes.md · /outside')
  })

  it('runs Save all, then remains mounted through Close all and returns to Welcome on Escape', async () => {
    const save = vi.spyOn(editor, 'ASK_FOR_SAVE_ALL').mockResolvedValue({ status: 'completed' })
    const close = vi.spyOn(editor, 'CLOSE_ALL_TABS').mockImplementation(async () => {
      editor.tabs = []
      editor.currentFile = {}
    })
    await show()
    const [saveAll, closeAll] = wrapper.findAll('.document-actions button')
    await saveAll.trigger('click')
    await flushPromises()
    expect(save).toHaveBeenCalledWith(false)

    await closeAll.trigger('click')
    await flushPromises()
    expect(close).toHaveBeenCalledOnce()
    const heading = wrapper.get('h2').element
    expect(document.activeElement).toBe(heading)
    expect(wrapper.get('[role="status"]').text()).toBe('No open documents')
    expect(wrapper.findAll('.document-actions button:disabled')).toHaveLength(2)

    heading.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
    await flushPromises()
    expect(document.activeElement).toBe(welcome)
    expect(wrapper.isVisible()).toBe(false)
  })

  it('routes a hidden-strip row keyboard menu to the same tab and restores its focus', async () => {
    vi.mocked(showContextMenu).mockResolvedValue(undefined)
    await show()
    const row = wrapper.findAll('.document-open')[1]
    await row.trigger('keydown', { shiftKey: true, key: 'F10' })
    await flushPromises()
    expect(showContextMenu).toHaveBeenCalledWith(
      expect.objectContaining({ currentTarget: row.element }),
      expect.objectContaining({ id: 'b', pathname: '/outside/notes.md' })
    )
    expect(document.activeElement).toBe(row.element)
  })

  it('keeps focus on the same row through background reorder and picks a neighbor only after its removal', async () => {
    await show()
    const selected = wrapper.findAll('.document-open')[1].element
    selected.focus()
    editor.tabs = [editor.tabs[1], editor.tabs[2], editor.tabs[0]]
    await flushPromises()
    expect(wrapper.findAll('.document-open')[0].element).toBe(selected)
    expect(document.activeElement).toBe(selected)

    editor.tabs = editor.tabs.filter(({ id }) => id !== 'b')
    await flushPromises()
    expect(wrapper.isVisible()).toBe(true)
    expect(document.activeElement).toBe(wrapper.findAll('.document-open')[0].element)
    expect(document.activeElement.getAttribute('aria-label')).toContain('Untitled-1')
  })

  it('restores the originating app-menu focus on Escape and keeps an outside click destination focused', async () => {
    const original = document.createElement('button')
    const menu = document.createElement('button')
    const destination = document.createElement('button')
    menu.className = 'titlebar-nav-menu'
    document.body.append(original, menu, destination)
    try {
      original.focus()
      bus.emit('mt::application-menu-focus', original)
      menu.focus()
      await show()
      document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
      await flushPromises()
      expect(wrapper.isVisible()).toBe(false)
      expect(document.activeElement).toBe(original)

      await show()
      destination.dispatchEvent(new Event('pointerdown', { bubbles: true }))
      destination.focus()
      await flushPromises()
      expect(wrapper.isVisible()).toBe(false)
      expect(document.activeElement).toBe(destination)
    } finally {
      original.remove()
      menu.remove()
      destination.remove()
    }
  })

  it('lets the active modal receive Escape without dismissing the underlying documents list', async () => {
    const modal = document.createElement('div')
    modal.setAttribute('aria-modal', 'true')
    const cancel = document.createElement('button')
    modal.append(cancel)
    document.body.append(modal)
    let finish
    vi.spyOn(editor, 'CLOSE_TAB').mockImplementation(() => {
      cancel.focus()
      return new Promise((resolve) => { finish = resolve })
    })
    try {
      await show()
      const close = wrapper.findAll('.document-close')[0]
      await close.trigger('click')
      expect(document.activeElement).toBe(cancel)
      const escape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
      cancel.dispatchEvent(escape)
      expect(escape.defaultPrevented).toBe(false)
      expect(wrapper.isVisible()).toBe(true)

      finish({ status: 'cancelled' })
      await flushPromises()
      expect(editor.tabs).toHaveLength(3)
      expect(document.activeElement).toBe(close.element)
      expect(wrapper.isVisible()).toBe(true)
    } finally {
      modal.remove()
    }
  })
})
