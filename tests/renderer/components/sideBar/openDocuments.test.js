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
import { watch } from 'vue'
import { createI18n } from 'vue-i18n'
import { invoke } from '@tauri-apps/api/core'
import bus from '@/bus'
import OpenDocuments from '@/components/editorWithTabs/openDocuments.vue'
import { showContextMenu } from '@/contextMenu/tabs'
import { useEditorStore } from '@/store/editor'
import { usePinnedStore } from '@/store/pinned'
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
      sideBar: { tree: { pinned: 'Pinned' } },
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
    const dialog = wrapper.get('[role="dialog"]')
    expect(dialog.classes()).not.toContain('below-tabs')
    await wrapper.setProps({ stripVisible: true })
    expect(dialog.classes()).toContain('below-tabs')
    expect(dialog.get('#open-documents-title').text()).toBe('Open documents')
    expect(dialog.attributes('aria-labelledby')).toBe('open-documents-title')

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

  it('keeps the editable control focused when the editor handles document activation', async () => {
    const host = document.createElement('div')
    host.className = 'editor-with-tabs'
    const surface = document.createElement('div')
    surface.className = 'container'
    surface.tabIndex = -1
    const editable = document.createElement('textarea')
    surface.append(editable)
    host.append(surface)
    document.body.append(host)
    const focusEditable = () => editable.focus()
    bus.on('editor-focus', focusEditable)
    try {
      await show()
      await wrapper.get('[data-document-id="b"] .document-open').trigger('click')
      await flushPromises()

      expect(wrapper.isVisible()).toBe(false)
      expect(document.activeElement).toBe(editable)
    } finally {
      bus.off('editor-focus', focusEditable)
      host.remove()
    }
  })

  it('announces pin membership on the exact path when filenames match', async () => {
    const pinned = usePinnedStore()
    pinned.pinnedFiles = ['/outside/notes.md']
    await show()
    const workspace = wrapper.get('[data-document-id="a"] .document-open')
    const outside = wrapper.get('[data-document-id="b"] .document-open')

    expect(workspace.attributes('aria-label')).toBe('notes.md · /workspace')
    expect(outside.attributes('aria-label')).toBe('notes.md · /outside · Pinned')

    pinned.pinnedFiles = []
    await flushPromises()
    expect(outside.attributes('aria-label')).toBe('notes.md · /outside')
    expect(wrapper.isVisible()).toBe(true)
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
    expect(saveAll.text()).toBe('Save all')
    expect(closeAll.text()).toBe('Close all')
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

  it('blocks overlapping actions during Save all and restores focus after a write failure', async () => {
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
    let rejectSave
    const save = vi.spyOn(editor, 'ASK_FOR_SAVE_ALL').mockImplementationOnce(() => new Promise((_, reject) => {
      rejectSave = reject
    }))
    const closeAll = vi.spyOn(editor, 'CLOSE_ALL_TABS').mockResolvedValue({ status: 'completed' })
    const update = vi.spyOn(editor, 'UPDATE_CURRENT_FILE')
    await show()
    const [saveButton, closeButton] = wrapper.findAll('.document-actions button')
    await saveButton.trigger('click')
    await saveButton.trigger('click')
    await closeButton.trigger('click')
    await wrapper.findAll('.document-open')[0].trigger('click')
    document.body.dispatchEvent(new Event('pointerdown', { bubbles: true }))
    bus.emit('mt::toggle-open-documents')
    await show()

    expect(save).toHaveBeenCalledOnce()
    expect(closeAll).not.toHaveBeenCalled()
    expect(update).not.toHaveBeenCalled()
    expect(wrapper.isVisible()).toBe(true)
    expect(document.activeElement).toBe(saveButton.element)

    const error = new Error('fixture write failed')
    rejectSave(error)
    await flushPromises()
    expect(warning).toHaveBeenCalledWith('[openDocuments] document operation failed:', error)
    expect(editor.tabs).toHaveLength(3)
    expect(wrapper.isVisible()).toBe(true)
    expect(document.activeElement).toBe(saveButton.element)
  })

  it('routes a hidden-strip row keyboard menu to the same tab and restores its focus', async () => {
    vi.mocked(showContextMenu).mockClear().mockResolvedValue(undefined)
    await show()
    const row = wrapper.findAll('.document-open')[1]
    await row.trigger('keydown', { key: 'F10' })
    expect(showContextMenu).not.toHaveBeenCalled()

    await row.trigger('keydown', { shiftKey: true, key: 'F10' })
    await flushPromises()
    expect(showContextMenu).toHaveBeenCalledOnce()
    expect(showContextMenu).toHaveBeenCalledWith(
      expect.objectContaining({ currentTarget: row.element }),
      expect.objectContaining({ id: 'b', pathname: '/outside/notes.md' })
    )
    expect(document.activeElement).toBe(row.element)
  })

  it('dismisses from the overflow toggle and restores focus to that button', async () => {
    const overflow = document.createElement('button')
    overflow.className = 'open-documents-toggle'
    document.body.append(overflow)
    try {
      overflow.focus()
      bus.emit('mt::toggle-open-documents', overflow)
      await flushPromises()
      expect(document.activeElement).toBe(wrapper.findAll('.document-open')[0].element)

      bus.emit('mt::toggle-open-documents', overflow)
      await flushPromises()
      expect(wrapper.isVisible()).toBe(false)
      expect(document.activeElement).toBe(overflow)
    } finally {
      overflow.remove()
    }
  })

  it('skips restoring overflow focus when View reopens the list during dismissal', async () => {
    const overflow = document.createElement('button')
    overflow.className = 'open-documents-toggle'
    document.body.append(overflow)
    const restoreFocus = vi.spyOn(overflow, 'focus')
    try {
      overflow.focus()
      bus.emit('mt::toggle-open-documents', overflow)
      await flushPromises()
      restoreFocus.mockClear()

      bus.emit('mt::toggle-open-documents', overflow)
      await show()

      expect(wrapper.isVisible()).toBe(true)
      expect(restoreFocus).not.toHaveBeenCalled()
      expect(document.activeElement).toBe(wrapper.get('.document-open').element)
    } finally {
      overflow.remove()
    }
  })

  it('keeps the document row focused when its context menu fails', async () => {
    const error = new Error('fixture menu failed')
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
    vi.mocked(showContextMenu).mockRejectedValueOnce(error)
    await show()
    const row = wrapper.get('[data-document-id="b"] .document-open')

    await row.trigger('contextmenu')
    await flushPromises()

    expect(warning).toHaveBeenCalledWith('[openDocuments] context menu failed:', error)
    expect(document.activeElement).toBe(row.element)
    expect(wrapper.isVisible()).toBe(true)
  })

  it.each(['Save all', 'the native context menu'])('keeps focus outside after %s finishes in a closed list', async (action) => {
    let finish
    const pending = new Promise((resolve) => { finish = resolve })
    await wrapper.setProps({ open: true })
    const saveAll = action === 'Save all'
    const trigger = wrapper.get(saveAll ? '.document-actions button' : '.document-open')
    if (saveAll) vi.spyOn(editor, 'ASK_FOR_SAVE_ALL').mockReturnValueOnce(pending)
    else vi.mocked(showContextMenu).mockReturnValueOnce(pending)
    await trigger.trigger(saveAll ? 'click' : 'contextmenu')

    const restoreFocus = vi.spyOn(trigger.element, 'focus')
    await wrapper.setProps({ open: false })
    expect(wrapper.isVisible()).toBe(false)
    welcome.focus()

    finish()
    await flushPromises()
    expect(wrapper.isVisible()).toBe(false)
    expect(document.activeElement).toBe(welcome)
    expect(restoreFocus).not.toHaveBeenCalled()
  })

  it('updates the native View label on language changes without moving document focus', async () => {
    const messages = i18n.global.getLocaleMessage('en')
    const previousFrench = i18n.global.getLocaleMessage('fr')
    vi.stubGlobal('__TAURI_INTERNALS__', {})
    vi.mocked(invoke).mockClear().mockResolvedValueOnce(undefined)
    try {
      await show()
      const focused = wrapper.get('[data-document-id="b"] .document-open').element
      focused.focus()
      i18n.global.setLocaleMessage('fr', {
        ...messages,
        menu: { view: { openDocuments: 'Documents ouverts' } }
      })
      i18n.global.locale.value = 'fr'
      await flushPromises()

      expect(invoke).toHaveBeenCalledWith('mt_menu_set_open_documents_label', { label: 'Documents ouverts' })
      expect(wrapper.get('h2').text()).toBe('Documents ouverts')
      expect(document.activeElement).toBe(focused)
    } finally {
      vi.unstubAllGlobals()
      i18n.global.locale.value = 'en'
      i18n.global.setLocaleMessage('fr', previousFrench)
      await flushPromises()
    }
  })

  it('keeps the localized list usable when the native View label write fails', async () => {
    const messages = i18n.global.getLocaleMessage('en')
    const previousFrench = i18n.global.getLocaleMessage('fr')
    const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const error = new Error('native menu closed during label update')
    vi.stubGlobal('__TAURI_INTERNALS__', {})
    vi.mocked(invoke).mockRejectedValueOnce(error)
    try {
      await show()
      const focused = wrapper.get('[data-document-id="b"] .document-open').element
      focused.focus()
      i18n.global.setLocaleMessage('fr', {
        ...messages,
        menu: { view: { openDocuments: 'Documents ouverts' } }
      })
      i18n.global.locale.value = 'fr'
      await flushPromises()

      expect(warning).toHaveBeenCalledWith('[openDocuments] native menu label sync failed:', error)
      expect(wrapper.get('h2').text()).toBe('Documents ouverts')
      expect(document.activeElement).toBe(focused)
    } finally {
      vi.unstubAllGlobals()
      i18n.global.locale.value = 'en'
      i18n.global.setLocaleMessage('fr', previousFrench)
      await flushPromises()
    }
  })

  it('keeps a new outside focus after a background close removes the focused row', async () => {
    await show()
    const focused = wrapper.get('[data-document-id="b"] .document-open').element
    focused.focus()
    const stop = watch(() => editor.tabs.length, () => welcome.focus(), { flush: 'post' })
    try {
      editor.tabs = editor.tabs.filter(({ id }) => id !== 'b')
      await flushPromises()

      expect(wrapper.isVisible()).toBe(true)
      expect(wrapper.find('[data-document-id="b"]').exists()).toBe(false)
      expect(document.activeElement).toBe(welcome)
    } finally {
      stop()
    }
  })

  it.each([
    ['a', ['b', 'c'], 'b'],
    ['c', ['a', 'b'], 'b'],
    ['a', [], null]
  ])('restores focus if context-menu dispatch removes row %s', async (id, surviving, next) => {
    vi.mocked(showContextMenu).mockImplementationOnce(async () => {
      editor.tabs = editor.tabs.filter((tab) => surviving.includes(tab.id))
    })
    await show()
    const row = wrapper.get(`[data-document-id="${id}"] .document-open`)
    await row.trigger('contextmenu')
    await flushPromises()

    expect(wrapper.isVisible()).toBe(true)
    expect(wrapper.find(`[data-document-id="${id}"]`).exists()).toBe(false)
    const expectedFocus = next ? wrapper.get(`[data-document-id="${next}"] .document-open`) : wrapper.get('h2')
    expect(document.activeElement).toBe(expectedFocus.element)
  })

  it('keeps outside focus if a document context menu finishes after its row disappears', async () => {
    let finishMenu
    vi.mocked(showContextMenu).mockImplementationOnce(() => new Promise((resolve) => { finishMenu = resolve }))
    await show()
    await wrapper.get('[data-document-id="a"] .document-open').trigger('contextmenu')
    welcome.focus()
    editor.tabs = editor.tabs.filter(({ id }) => id !== 'a')
    finishMenu()
    await flushPromises()

    expect(wrapper.isVisible()).toBe(true)
    expect(document.activeElement).toBe(welcome)
  })

  it('preserves modal focus when a document context menu finishes', async () => {
    const modal = document.createElement('div')
    modal.setAttribute('aria-modal', 'true')
    const cancel = document.createElement('button')
    modal.append(cancel)
    document.body.append(modal)
    let finishMenu
    vi.mocked(showContextMenu).mockClear()
    vi.mocked(showContextMenu).mockImplementationOnce(() => new Promise((resolve) => {
      finishMenu = resolve
    }))
    try {
      await show()
      const [first, second] = wrapper.findAll('.document-open')
      await first.trigger('contextmenu')
      await second.trigger('contextmenu')
      expect(showContextMenu).toHaveBeenCalledOnce()

      cancel.focus()
      finishMenu()
      await flushPromises()

      expect(document.activeElement).toBe(cancel)
      expect(wrapper.isVisible()).toBe(true)
    } finally {
      modal.remove()
    }
  })

  it('focuses the active tab after Escape when the overflow button disappears', async () => {
    const strip = document.createElement('ul')
    strip.className = 'editor-tabs'
    const activeTab = document.createElement('li')
    activeTab.className = 'active'
    activeTab.tabIndex = 0
    strip.append(activeTab)
    const overflow = document.createElement('button')
    overflow.className = 'open-documents-toggle'
    document.body.append(strip, overflow)
    try {
      overflow.focus()
      bus.emit('mt::toggle-open-documents', overflow)
      await flushPromises()
      overflow.remove()

      await wrapper.get('.document-open').trigger('keydown', { key: 'Escape' })
      await flushPromises()

      expect(wrapper.isVisible()).toBe(false)
      expect(document.activeElement).toBe(activeTab)
    } finally {
      overflow.remove()
      strip.remove()
    }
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

  it('consumes only the Escape release after dismissing the documents list', async () => {
    const keyup = vi.fn()
    document.addEventListener('keyup', keyup)
    try {
      await show()
      document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
      await flushPromises()

      welcome.dispatchEvent(new KeyboardEvent('keyup', { key: 'Shift', bubbles: true }))
      welcome.dispatchEvent(new KeyboardEvent('keyup', { key: 'Escape', bubbles: true }))
      welcome.dispatchEvent(new KeyboardEvent('keyup', { key: 'Escape', bubbles: true }))

      expect(keyup.mock.calls.map(([event]) => event.key)).toEqual(['Shift', 'Escape'])
      expect(document.activeElement).toBe(welcome)
      expect(wrapper.isVisible()).toBe(false)
    } finally {
      document.removeEventListener('keyup', keyup)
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
