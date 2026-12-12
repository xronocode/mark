// FILE: tests/renderer/components/titleBar-popover.test.js
// VERSION: 1.2.0
// START_MODULE_CONTRACT
//   PURPOSE: Verify the C-40 T-002 title-bar trim and document info popover — exact Linux button set, «?» guide entry, popover contents (name, ~-folder, size, edited-relative, stats), actions (Rename / reveal / copy path), untitled gating, and Esc/outside-click close.
//   SCOPE: Vue/jsdom component tests with mocked platform (linux), bus, clipboard plugin, and the setup.ts window.fileUtils/window.electron doubles.
//   DEPENDS: Vue Test Utils, Vitest, Pinia test setup, i18n, titleBar/index.vue, @tauri-apps/plugin-clipboard-manager mock.
//   LINKS: .grace/verification/runtime.xml V-M-011 scenario-53; .grace/changes/archive/C-40 T-002.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   i18n - shared vue-i18n instance carrying the titleBar.popover and recent tables.
//   writeClipboardTextMock - spy for the native clipboard plugin write.
//   mountBar - mount titleBar with the default saved-file fixture.
//   openPopover - click the title button and settle the async stat load.
//   MARKDOWN_21_LINES - 21-line markdown fixture for the lines stat.
//   TitleBar - the component under test (loaded per test).
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-11-12 C-EXPORT-SETTINGS-SECTION-RECOVERY: quick exports capture remembered options and skip the modal.
//   - 2026-11-07 v1.2.0 C-DOC-POPOVER-EXPORT-HUB: quick-export row pins
//     (PDF/HTML dialog commands, Word store action, untitled gating) and
//     the Rename press now finds its button by label.

//   - 2026-10-21 v2.x C-WINDOWS-TITLEBAR-ALIGNMENT: cluster selector
//     updates for the amendment-5 bar (no «?»; Linux svg caption
//     fallback assertions).

//   LAST_CHANGE: v1.1.0 - 2026-10-18 fix: a press on the empty title bar
//   closes the popover although Tauri drag.js stops mousedown propagation
//   (the closer listens on window in the capture phase).
//   v1.0.0 - 2026-10-15 C-40 T-002 initial pins: trimmed button
//   set, guide bus event, popover stats/meta/actions, untitled gating, close
//   paths, reading-time and size formatting.
// END_CHANGE_SUMMARY

import { shallowMount, flushPromises } from '@vue/test-utils'
import { setupTestPinia } from '../pinia'
import { createI18n } from 'vue-i18n'

const { writeClipboardTextMock } = vi.hoisted(() => ({
  writeClipboardTextMock: vi.fn(async () => {})
}))

vi.mock('@tauri-apps/plugin-clipboard-manager', () => ({
  writeText: writeClipboardTextMock
}))

vi.mock('@/bus', () => ({
  default: { on: vi.fn(), off: vi.fn(), emit: vi.fn() }
}))

vi.mock('@/config', () => ({
  PATH_SEPARATOR: '/',
  themePairs: { light: 'dark', dark: 'light' },
  isDarkTheme: vi.fn((t) => /dark/i.test(t))
}))

vi.mock('@/util', () => ({
  isOsx: false,
  isWindows: false,
  isLinux: true,
  animatedScrollTo: vi.fn()
}))

// __APP_VERSION__ is a define'd global in the real build
globalThis.__APP_VERSION__ = '2.0.0-test'

const i18n = createI18n({
  legacy: false,
  locale: 'en',
  messages: {
    en: {
      menu: {
        view: { toggleSidebar: 'Toggle Sidebar' },
        counter: { words: 'Words' },
        file: { exportPdf: 'Export as PDF', exportHtml: 'Export as HTML' }
      },
      sideBar: { icons: { files: 'Files', toc: 'TOC', settings: 'Settings' } },
      titleBar: {
        share: 'Share',
        guide: 'Mark Guide',
        documentInfo: 'Document info',
        themeMode: { auto: 'Theme: Auto', light: 'Theme: Light', dark: 'Theme: Dark' },
        popover: {
          words: 'words',
          characters: 'characters',
          lines: 'lines',
          reading: 'reading',
          minutes: '{count} min',
          rename: 'Rename…',
          edited: 'edited {time}',
          exportWord: 'Export to Word'
        }
      },
      recent: {
        showInFinder: 'Show in Finder',
        showInExplorer: 'Show in Explorer',
        showInFolder: 'Show in folder',
        copyPath: 'Copy path',
        time: {
          justNow: 'just now',
          minutesAgo: '{count} min ago',
          todayAt: 'today {time}',
          yesterday: 'yesterday',
          daysAgo: '{count} days ago'
        }
      },
      contextMenu: { tabs: { copyPath: 'Copy Path', pin: 'Add to Pinned', unpin: 'Remove from Pinned', pinUnavailableMissing: 'File is missing' } }
    }
  }
})

const MARKDOWN_21_LINES = ['# Release notes 2.3.2', '', 'Mark is a calm Markdown editor.', '', '## What changed', '']
  .concat(Array.from({ length: 15 }, (_, i) => `line ${i + 1}`))
  .join('\n')

let TitleBar = null

const mountBar = (propsOverride = {}) => {
  // setup.ts installs window.fileUtils/window.electron fresh per test;
  // homeDir is mocked to /tmp/home; the synthetic child stays portable.
  return shallowMount(TitleBar, {
    props: {
      project: null,
      filename: 'notes.md',
      pathname: '/tmp/home/<fixture>/Notes/notes.md',
      active: true,
      wordCount: { word: 58, character: 312, paragraph: 5, all: 400 },
      markdown: MARKDOWN_21_LINES,
      platform: 'linux',
      isSaved: true,
      ...propsOverride
    },
      global: {
        plugins: [setupTestPinia(), i18n],
        // ChromeIcon must render for real: the chevron pin reads its svg.
        stubs: { ElTooltip: true, ChromeIcon: false }
      }
  })
}

const openPopover = async (wrapper) => {
  await wrapper.find('.titlebar-title-btn').trigger('click')
  await flushPromises()
  return wrapper.find('.doc-info-popover')
}

describe('titleBar trim + document info popover (C-40 T-002)', () => {
  let bus

  beforeEach(async () => {
    writeClipboardTextMock.mockClear()
    bus = (await import('@/bus')).default
    TitleBar = (await import('@/components/titleBar/index.vue')).default
  })

  // START_BLOCK_TRIMMED_BUTTON_SET
  describe('trimmed button set (linux frameless)', () => {
    it('left cluster = app menu + sidebar toggle + Settings (amendment 5); right = share only', () => {
      // Amendment 5: ☰ and ⚙ returned after a day of palette-only
      // reachability proved undiscoverable; the guide button stays gone.
      const wrapper = mountBar()
      const left = wrapper.findAll('.titlebar-nav .titlebar-nav-btn')
      expect(left.length).toBe(3)
      expect(left[0].classes()).toContain('titlebar-nav-menu')
      expect(left[2].attributes('title')).toBe('Settings')

      // Amendment 3: the right cluster holds Share only on Win/Linux
      // (theme rides the caption row; the guide button is gone).
      const right = wrapper.findAll('.titlebar-right .titlebar-nav-btn')
      expect(right.length).toBe(1)
      expect(right[0].attributes('title')).toBe('Share')
      // Non-Windows frameless keeps the drawn SVG fallback in the caption
      // cells (the Segoe code points are the Windows-only path) and the
      // 4th theme cell is present in the strip.
      expect(wrapper.findAll('.caption-glyph').length).toBe(0)
      expect(wrapper.find('.frameless-titlebar-theme').exists()).toBe(true)
      expect(wrapper.find('.right-toolbar svg').exists()).toBe(true)
    })

    it('passes the prior focus owner when the application menu gains keyboard focus', async () => {
      const wrapper = mountBar()
      const { usePreferencesStore } = await import('@/store/preferences')
      usePreferencesStore().titleBarStyle = 'custom'
      await flushPromises()
      const previous = document.createElement('button')
      bus.emit.mockClear()
      try {
        const menu = wrapper.get('.titlebar-nav-menu')
        await menu.trigger('focus', { relatedTarget: previous })
        expect(bus.emit).toHaveBeenCalledExactlyOnceWith('mt::application-menu-focus', previous)
      } finally {
        wrapper.unmount()
      }
    })

    it('the Files and TOC buttons, the breadcrumb and the word count are gone', () => {
      const wrapper = mountBar()
      expect(wrapper.findAll('.titlebar-nav-btn[title="Files"]').length).toBe(0)
      expect(wrapper.findAll('.titlebar-nav-btn[title="TOC"]').length).toBe(0)
      expect(wrapper.find('.title-path').exists()).toBe(false)
      expect(wrapper.find('.word-count').exists()).toBe(false)
      expect(wrapper.find('.titlebar-title-name').text()).toBe('notes.md')
      // The chevron and the unsaved dot live in the title button.
      expect(wrapper.find('.titlebar-title-btn svg').exists()).toBe(true)
    })

    it('shows the plain app name when no document is open (no title button)', () => {
      const wrapper = mountBar({ filename: '', pathname: '', wordCount: null, markdown: '' })
      expect(wrapper.find('.title').text()).toContain('Mark')
      expect(wrapper.find('.titlebar-title-btn').exists()).toBe(false)
    })
  })
  // END_BLOCK_TRIMMED_BUTTON_SET

  // START_BLOCK_GUIDE_BUTTON
  describe('«?» Mark Guide entry (removed by amendment 3)', () => {
    it('is gone — Help › Mark Guide in the window menu bar covers it', () => {
      const wrapper = mountBar()
      expect(wrapper.find('.titlebar-guide-btn').exists()).toBe(false)
    })
  })
  // END_BLOCK_GUIDE_BUTTON

  // START_BLOCK_POPOVER_CONTENT
  describe('popover contents', () => {
    it('opens from the file name with aria-expanded and the hover state', async () => {
      const wrapper = mountBar()
      const btn = wrapper.find('.titlebar-title-btn')
      expect(btn.attributes('aria-expanded')).toBe('false')
      await btn.trigger('click')
      expect(wrapper.find('.doc-info-popover').exists()).toBe(true)
      expect(btn.attributes('aria-expanded')).toBe('true')
      expect(btn.classes()).toContain('open')
      expect(wrapper.find('.doc-info-popover').attributes('role')).toBe('dialog')
    })

    it('shows name, ~-abbreviated folder, size and edited-relative mtime', async () => {
      // Pin the clock to midday: near local midnight «4 min ago» crosses the
      // calendar day and the formatter says «yesterday» (CI ran at 00:02).
      vi.useFakeTimers({ toFake: ['Date'] })
      vi.setSystemTime(new Date(2026, 9, 16, 12, 0, 0))
      window.fileUtils.stat.mockResolvedValue({
        isFile: true,
        isDirectory: false,
        size: 2150,
        mtimeMs: Date.now() - 4 * 60_000,
        mode: 0,
        isSymbolicLink: false
      })
      const wrapper = mountBar()
      await openPopover(wrapper)
      expect(wrapper.find('.doc-info-name').text()).toBe('notes.md')
      // The synthetic child of mocked /tmp/home abbreviates beneath ~.
      expect(wrapper.find('.doc-info-meta').text()).toBe('~/<fixture>/Notes · 2.1 KB · edited 4 min ago')
      vi.useRealTimers()
    })

    it('stats come from wordCount + markdown: words, characters, lines, reading time', async () => {
      const wrapper = mountBar()
      await openPopover(wrapper)
      const numbers = wrapper.findAll('.doc-info-stat b').map((n) => n.text())
      expect(numbers).toEqual(['58', '312', '21', '1 min'])
      const labels = wrapper.findAll('.doc-info-stat span').map((n) => n.text())
      expect(labels).toEqual(['words', 'characters', 'lines', 'reading'])
    })

    it('reading time = words/230 rounded up, minimum 1', () => {
      const zero = mountBar({ wordCount: { word: 0, character: 0, paragraph: 0, all: 0 } })
      expect(zero.vm.readingLabel).toBe('1 min')
      const justOver = mountBar({ wordCount: { word: 231, character: 5, paragraph: 1, all: 5 } })
      expect(justOver.vm.readingLabel).toBe('2 min')
      const exact = mountBar({ wordCount: { word: 460, character: 5, paragraph: 1, all: 5 } })
      expect(exact.vm.readingLabel).toBe('2 min')
      const long = mountBar({ wordCount: { word: 461, character: 5, paragraph: 1, all: 5 } })
      expect(long.vm.readingLabel).toBe('3 min')
    })

    it('counts lines from the markdown prop and tolerates a missing wordCount', () => {
      const wrapper = mountBar({ wordCount: null, markdown: 'a\nb\nc' })
      expect(wrapper.vm.statLines).toBe(3)
      expect(wrapper.vm.statWords).toBe(0)
      expect(wrapper.vm.statCharacters).toBe(0)
    })
  })
  // END_BLOCK_POPOVER_CONTENT

  // START_BLOCK_POPOVER_UNTITLED
  describe('untitled documents', () => {
    it('show stats and Rename only — no meta line, no file actions', async () => {
      window.fileUtils.stat.mockClear()
      const wrapper = mountBar({ filename: 'Untitled-1', pathname: '', markdown: '' })
      await openPopover(wrapper)
      expect(wrapper.find('.doc-info-meta').exists()).toBe(false)
      // C-DOC-POPOVER-EXPORT-HUB: PDF/HTML stay available (their
      // File-menu gating is none); Word hides without a pathname.
      const exports = wrapper.findAll('.doc-info-export .doc-info-action')
      expect(exports.map((a) => a.text())).toEqual(['Export as PDF', 'Export as HTML'])
      const actions = wrapper.findAll('.doc-info-action')
      expect(actions.length).toBe(3)
      expect(actions[2].text()).toBe('Rename…')
      // No stat call for a pathname-less tab.
      expect(window.fileUtils.stat).not.toHaveBeenCalled()
    })
  })
  // END_BLOCK_POPOVER_UNTITLED

  // START_BLOCK_POPOVER_ACTIONS
  describe('popover actions', () => {
    it.each([
      ['changed', 'Add to Pinned', false],
      ['unchanged', 'Remove from Pinned', true],
      ['failed', 'Add to Pinned', false]
    ])('handles a %s write from %s for the captured file', async (result, label, wasPinned) => {
      const path = '/tmp/notes.md'
      const wrapper = mountBar({ pathname: path })
      const { useEditorStore } = await import('@/store/editor')
      const { usePinnedStore } = await import('@/store/pinned')
      const editor = useEditorStore()
      editor.tabs = [{ id: 'notes', pathname: path }]
      editor.currentFile = editor.tabs[0]
      const pins = usePinnedStore()
      pins.pinnedFiles = wasPinned ? [path] : []
      const apply = vi.spyOn(pins, 'APPLY_PIN_INTENT').mockResolvedValue(result)

      await openPopover(wrapper)
      const button = wrapper.get('.document-info-pin')
      expect(button.text()).toBe(label)
      await button.trigger('click')
      await flushPromises()

      expect(apply).toHaveBeenCalledWith({ kind: 'set', path, pinned: !wasPinned }, expect.any(Function))
      expect(wrapper.find('.doc-info-popover').exists()).toBe(result === 'failed')
      wrapper.unmount()
    })

    it('requires a fresh disclosure after a missing file becomes available again', async () => {
      const path = '/tmp/notes.md'
      const wrapper = mountBar({ pathname: path })
      const { useEditorStore } = await import('@/store/editor')
      const { usePinnedStore } = await import('@/store/pinned')
      const editor = useEditorStore()
      editor.tabs = [{ id: 'notes', pathname: path }]
      editor.currentFile = editor.tabs[0]
      const pins = usePinnedStore()
      const apply = vi.spyOn(pins, 'APPLY_PIN_INTENT').mockResolvedValue('changed')
      try {
        await openPopover(wrapper)
        expect(wrapper.get('.document-info-pin').attributes('aria-disabled')).toBeUndefined()

        pins.SET_PATH_AVAILABILITY(path, 'missing')
        await flushPromises()
        expect(wrapper.get('.document-info-pin').attributes('aria-disabled')).toBe('true')
        expect(wrapper.get('.doc-info-popover').text()).toContain('File is missing')

        pins.SET_PATH_AVAILABILITY(path, 'present')
        await flushPromises()
        const stale = wrapper.get('.document-info-pin')
        expect(stale.attributes('aria-disabled')).toBe('true')
        await stale.trigger('click')
        expect(apply).not.toHaveBeenCalled()

        pins.SET_PATH_AVAILABILITY(path, 'missing')
        await wrapper.get('.titlebar-title-btn').trigger('click')
        await openPopover(wrapper)
        expect(wrapper.get('.document-info-pin').attributes('aria-disabled')).toBe('true')
        pins.SET_PATH_AVAILABILITY(path, 'present')
        await flushPromises()
        expect(wrapper.get('.document-info-pin').attributes('aria-disabled')).toBe('true')

        await wrapper.get('.titlebar-title-btn').trigger('click')
        await openPopover(wrapper)
        const fresh = wrapper.get('.document-info-pin')
        expect(fresh.attributes('aria-disabled')).toBeUndefined()
        await fresh.trigger('click')
        await flushPromises()
        expect(apply).toHaveBeenCalledExactlyOnceWith({ kind: 'set', path, pinned: true }, expect.any(Function))
      } finally {
        apply.mockRestore()
        wrapper.unmount()
      }
    })

    it('Rename reuses RESPONSE_FOR_RENAME and closes the popover', async () => {
      // Mount first: each mount installs a fresh pinia, and the component
      // binds the editor store of that instance.
      const wrapper = mountBar()
      const { useEditorStore } = await import('@/store/editor')
      const editorStore = useEditorStore()
      editorStore.RESPONSE_FOR_RENAME = vi.fn()
      await openPopover(wrapper)
      const rename = wrapper.findAll('.doc-info-action').find((a) => a.text() === 'Rename…')
      await rename.trigger('click')
      expect(editorStore.RESPONSE_FOR_RENAME).toHaveBeenCalled()
      expect(wrapper.find('.doc-info-popover').exists()).toBe(false)
    })

    it('reveal uses window.electron.shell.showItemInFolder with the label per OS', async () => {
      const wrapper = mountBar()
      await openPopover(wrapper)
      const reveal = wrapper.findAll('.doc-info-action').find((a) => a.text() === 'Show in folder')
      expect(reveal).toBeTruthy()
      await reveal.trigger('click')
      expect(window.electron.shell.showItemInFolder).toHaveBeenCalledWith('/tmp/home/<fixture>/Notes/notes.md')
      expect(wrapper.find('.doc-info-popover').exists()).toBe(false)
    })

    it('quick-export PDF and HTML dispatch remembered snapshots and close the popover', async () => {
      const wrapper = mountBar()
      const bus = (await import('@/bus')).default
      const { useEditorStore } = await import('@/store/editor')
      const editorStore = useEditorStore()
      editorStore.EXPORT_DOCUMENT = vi.fn()
      bus.emit.mockClear()
      await openPopover(wrapper)
      const pdf = wrapper.findAll('.doc-info-action').find((a) => a.text() === 'Export as PDF')
      expect(pdf).toBeTruthy()
      await pdf.trigger('click')
      expect(editorStore.EXPORT_DOCUMENT).toHaveBeenCalledWith('pdf')
      expect(wrapper.find('.doc-info-popover').exists()).toBe(false)

      await openPopover(wrapper)
      const html = wrapper.findAll('.doc-info-action').find((a) => a.text() === 'Export as HTML')
      expect(html).toBeTruthy()
      await html.trigger('click')
      expect(editorStore.EXPORT_DOCUMENT).toHaveBeenCalledWith('styledHtml')
      expect(bus.emit).not.toHaveBeenCalledWith('showExportDialog', expect.anything())
      expect(wrapper.find('.doc-info-popover').exists()).toBe(false)
    })

    it('quick-export Word rides EXPORT_DOCX_DOCUMENT and closes the popover', async () => {
      const wrapper = mountBar()
      const { useEditorStore } = await import('@/store/editor')
      const editorStore = useEditorStore()
      editorStore.EXPORT_DOCX_DOCUMENT = vi.fn()
      await openPopover(wrapper)
      const word = wrapper.findAll('.doc-info-action').find((a) => a.text() === 'Export to Word')
      expect(word).toBeTruthy()
      await word.trigger('click')
      expect(editorStore.EXPORT_DOCX_DOCUMENT).toHaveBeenCalled()
      expect(wrapper.find('.doc-info-popover').exists()).toBe(false)
    })

    it('copy path writes through the native clipboard plugin and closes', async () => {
      const wrapper = mountBar()
      await openPopover(wrapper)
      const copy = wrapper.findAll('.doc-info-action').find((a) => a.text() === 'Copy path')
      expect(copy).toBeTruthy()
      await copy.trigger('click')
      await flushPromises()
      expect(writeClipboardTextMock).toHaveBeenCalledWith('/tmp/home/<fixture>/Notes/notes.md')
      expect(wrapper.find('.doc-info-popover').exists()).toBe(false)
    })

    it('ignores a delayed Copy path click after the active document becomes untitled', async () => {
      const wrapper = mountBar()
      await openPopover(wrapper)
      const formerCopy = wrapper.findAll('.doc-info-action').find((action) => action.text() === 'Copy path')
      expect(formerCopy).toBeTruthy()
      writeClipboardTextMock.mockClear()

      await wrapper.setProps({ pathname: '', filename: 'Untitled-1' })
      await openPopover(wrapper)
      expect(wrapper.findAll('.doc-info-action').some((action) => action.text() === 'Copy path')).toBe(false)
      await formerCopy.trigger('click')
      await flushPromises()

      expect(writeClipboardTextMock).not.toHaveBeenCalled()
      expect(wrapper.get('.doc-info-name').text()).toBe('Untitled-1')
      expect(wrapper.get('.titlebar-title-btn').attributes('aria-expanded')).toBe('true')
    })

    it.each([
      { outcome: 'successful', changeFile: true },
      { outcome: 'failed', changeFile: false }
    ])('keeps the next disclosure open after a $outcome clipboard reply', async ({ outcome, changeFile }) => {
      const path = '/tmp/notes.md'
      const wrapper = mountBar({ pathname: path })
      const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
      let resolveCopy, rejectCopy
      writeClipboardTextMock.mockImplementationOnce(() => new Promise((resolve, reject) => {
        resolveCopy = resolve
        rejectCopy = reject
      }))
      try {
        await openPopover(wrapper)
        const copy = wrapper.findAll('.doc-info-action').find((action) => action.text() === 'Copy path')
        await copy.trigger('click')
        expect(writeClipboardTextMock).toHaveBeenCalledExactlyOnceWith(path)

        if (changeFile) await wrapper.setProps({ pathname: '/tmp/other.md', filename: 'other.md' })
        else await wrapper.get('.titlebar-title-btn').trigger('click')
        await openPopover(wrapper)
        expect(wrapper.get('.titlebar-title-btn').attributes('aria-expanded')).toBe('true')

        if (outcome === 'successful') resolveCopy()
        else rejectCopy(new Error('Clipboard unavailable'))
        await flushPromises()

        expect(wrapper.get('.titlebar-title-btn').attributes('aria-expanded')).toBe('true')
        expect(wrapper.get('.doc-info-name').text()).toBe(changeFile ? 'other.md' : 'notes.md')
        if (outcome === 'failed') {
          expect(warning).toHaveBeenCalledWith('[TitleBar][handleCopyPathClick][BLOCK_COPY_PATH] copied=false', expect.any(Error))
        }
      } finally {
        warning.mockRestore()
        wrapper.unmount()
      }
    })
  })
  // END_BLOCK_POPOVER_ACTIONS

  // START_BLOCK_POPOVER_CLOSE
  describe('close behavior', () => {
    it('dismisses document info when Open documents takes ownership', async () => {
      const wrapper = mountBar()
      try {
        await openPopover(wrapper)
        await wrapper.setProps({ openDocuments: true })
        expect(wrapper.find('.doc-info-popover').exists()).toBe(false)

        await wrapper.setProps({ openDocuments: false })
        expect(wrapper.get('.titlebar-title-btn').attributes('aria-expanded')).toBe('false')
      } finally {
        wrapper.unmount()
      }
    })

    it('Escape closes the popover', async () => {
      const wrapper = mountBar()
      await openPopover(wrapper)
      document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
      await flushPromises()
      expect(wrapper.find('.doc-info-popover').exists()).toBe(false)
    })

    it('consumes only the disclosure Escape release and clears it on blur or unmount', async () => {
      for (const interruption of [null, 'blur', 'unmount']) {
        const wrapper = mountBar()
        document.body.append(wrapper.element)
        const releases = vi.fn()
        document.addEventListener('keyup', releases)
        try {
          await openPopover(wrapper)
          const action = wrapper.get('.doc-info-popover button').element
          action.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
          await flushPromises()
          const release = (key) => document.activeElement.dispatchEvent(
            new KeyboardEvent('keyup', { key, bubbles: true })
          )

          release('Tab')
          expect(releases).toHaveBeenCalledTimes(1)
          if (interruption === 'blur') window.dispatchEvent(new Event('blur'))
          if (interruption === 'unmount') wrapper.unmount()
          release('Escape')
          expect(releases).toHaveBeenCalledTimes(interruption ? 2 : 1)
          release('Escape')
          expect(releases).toHaveBeenCalledTimes(interruption ? 3 : 2)
        } finally {
          document.removeEventListener('keyup', releases)
          if (interruption !== 'unmount') wrapper.unmount()
        }
      }
    })

    it('lets the active modal consume Escape before closing the underlying disclosure', async () => {
      const wrapper = mountBar()
      const modal = document.createElement('div')
      modal.setAttribute('aria-modal', 'true')
      const cancel = document.createElement('button')
      modal.append(cancel)
      document.body.append(wrapper.element, modal)
      try {
        await openPopover(wrapper)
        cancel.focus()
        const modalEscape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
        cancel.dispatchEvent(modalEscape)
        await flushPromises()
        expect(modalEscape.defaultPrevented).toBe(false)
        expect(wrapper.get('.doc-info-popover').isVisible()).toBe(true)
        expect(document.activeElement).toBe(cancel)

        modal.remove()
        wrapper.get('.doc-info-popover button').element.dispatchEvent(
          new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })
        )
        await flushPromises()
        expect(wrapper.find('.doc-info-popover').exists()).toBe(false)
        expect(document.activeElement).toBe(wrapper.get('.titlebar-title-btn').element)
      } finally {
        modal.remove()
        wrapper.unmount()
      }
    })

    it.each([false, true])('settles Escape before queued disclosure focus (reopen: %s)', async (reopen) => {
      const wrapper = mountBar()
      document.body.append(wrapper.element)
      const trigger = wrapper.get('.titlebar-title-btn')
      const restore = vi.spyOn(trigger.element, 'focus')
      try {
        window.fileUtils.stat.mockResolvedValue({ size: 4096 })
        const pending = trigger.trigger('click')
        document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))
        if (reopen) await trigger.trigger('click')
        await pending
        await flushPromises()

        expect(trigger.attributes('aria-expanded')).toBe(String(reopen))
        const target = reopen ? wrapper.get('.doc-info-popover button') : trigger
        expect(document.activeElement).toBe(target.element)
        expect(restore).toHaveBeenCalledTimes(reopen ? 0 : 1)
      } finally {
        restore.mockRestore()
        wrapper.unmount()
      }
    })

    it('an outside click closes; clicks inside the popover or on the title do not', async () => {
      const wrapper = mountBar()
      await openPopover(wrapper)

      document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }))
      await flushPromises()
      expect(wrapper.find('.doc-info-popover').exists()).toBe(false)

      // Reopen: a press inside the popover must survive.
      await openPopover(wrapper)
      wrapper.find('.doc-info-popover').element.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }))
      await flushPromises()
      expect(wrapper.find('.doc-info-popover').exists()).toBe(true)

      // A press on the title button must survive the closer so the
      // click can toggle the popover closed.
      wrapper.find('.titlebar-title-btn').element.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }))
      await flushPromises()
      expect(wrapper.find('.doc-info-popover').exists()).toBe(true)

      // The click itself toggles it closed.
      await wrapper.find('.titlebar-title-btn').trigger('click')
      expect(wrapper.find('.doc-info-popover').exists()).toBe(false)
    })

    it('a press on the empty title bar closes it even when Tauri drag.js stops propagation', async () => {
      // Mimic drag.js: a document-level mousedown listener, registered at
      // page load (before the component mounts), that stops immediate
      // propagation for data-tauri-drag-region targets.
      const dragJs = (e) => {
        if (e.target?.getAttribute?.('data-tauri-drag-region') !== null) e.stopImmediatePropagation()
      }
      document.addEventListener('mousedown', dragJs)
      const wrapper = mountBar()
      await openPopover(wrapper)
      try {
        const bar = document.createElement('div')
        bar.setAttribute('data-tauri-drag-region', '')
        document.body.appendChild(bar)
        bar.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }))
        await flushPromises()
        expect(wrapper.find('.doc-info-popover').exists()).toBe(false)
        bar.remove()
      } finally {
        document.removeEventListener('mousedown', dragJs)
      }
    })

    it.each([false, true])('discards a stale stat after a new opening (same file: %s)', async (sameFile) => {
      let resolveFirst
      window.fileUtils.stat.mockReset()
      window.fileUtils.stat.mockImplementationOnce(() => new Promise((resolve) => { resolveFirst = resolve }))
      window.fileUtils.stat.mockResolvedValueOnce({ size: 4096 })
      const wrapper = mountBar()
      await wrapper.find('.titlebar-title-btn').trigger('click')
      if (sameFile) {
        await wrapper.find('.titlebar-title-btn').trigger('click')
      } else {
        await wrapper.setProps({ pathname: '/tmp/home/<fixture>/Docs/other.md', filename: 'other.md' })
      }
      expect(wrapper.find('.doc-info-popover').exists()).toBe(false)
      expect(window.fileUtils.stat).toHaveBeenCalledTimes(1)
      await openPopover(wrapper)
      expect(wrapper.find('.doc-info-meta').text()).toContain('4.0 KB')
      resolveFirst({ size: 1024 })
      await flushPromises()
      expect(wrapper.find('.doc-info-meta').text()).toContain('4.0 KB')
    })

    it('keeps the current disclosure usable when its own metadata request fails', async () => {
      const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
      const failure = new Error('File metadata could not be read')
      window.fileUtils.stat.mockRejectedValueOnce(failure)
      const wrapper = mountBar()
      try {
        await openPopover(wrapper)

        expect(wrapper.get('.doc-info-name').text()).toBe('notes.md')
        expect(wrapper.get('.doc-info-meta').text()).not.toMatch(/KB|bytes/)
        expect(warning).toHaveBeenCalledWith('[TitleBar][refreshDocInfo][BLOCK_DOC_INFO_STAT] failed=true', failure)
        expect(wrapper.findAll('.doc-info-action').some((action) => action.text() === 'Copy path')).toBe(true)
      } finally {
        warning.mockRestore()
        wrapper.unmount()
      }
    })

    it('ignores a failed metadata request from a previous opening', async () => {
      const warning = vi.spyOn(console, 'warn').mockImplementation(() => {})
      let rejectFirst
      window.fileUtils.stat.mockReset()
      window.fileUtils.stat.mockImplementationOnce(() => new Promise((_, reject) => { rejectFirst = reject }))
      window.fileUtils.stat.mockResolvedValueOnce({ size: 4096 })
      const wrapper = mountBar()
      try {
        await wrapper.get('.titlebar-title-btn').trigger('click')
        await wrapper.get('.titlebar-title-btn').trigger('click')
        await openPopover(wrapper)
        rejectFirst(new Error('File no longer available'))
        await flushPromises()

        expect(wrapper.get('.doc-info-meta').text()).toContain('4.0 KB')
        expect(warning).not.toHaveBeenCalledWith('[TitleBar][refreshDocInfo][BLOCK_DOC_INFO_STAT] failed=true', expect.anything())
      } finally {
        warning.mockRestore()
        wrapper.unmount()
      }
    })
  })
  // END_BLOCK_POPOVER_CLOSE
})
