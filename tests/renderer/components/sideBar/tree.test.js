import { shallowMount } from '@vue/test-utils'
import { setupTestPinia } from '../../pinia'
import { createI18n } from 'vue-i18n'

vi.mock('@/bus', () => ({
  default: { on: vi.fn(), off: vi.fn(), emit: vi.fn() }
}))

const i18n = createI18n({ legacy: false, locale: 'en', messages: { en: {} } })

describe('sideBar/tree.vue', () => {
  let pinia

  beforeEach(() => {
    pinia = setupTestPinia()
  })

  it('mounts without errors', async () => {
    const Tree = (await import('@/components/sideBar/tree.vue')).default
    const wrapper = shallowMount(Tree, {
      global: {
        plugins: [pinia, i18n],
        stubs: {
          Folder: true,
          File: true
        }
      }
    })
    expect(wrapper.exists()).toBe(true)
    expect(wrapper.find('.tree-view').exists()).toBe(true)
  })

  it('renders no Open Folder button and no recent-folders list when no projects are open (C-51 T-011)', async () => {
    const Tree = (await import('@/components/sideBar/tree.vue')).default
    const wrapper = shallowMount(Tree, {
      global: {
        plugins: [pinia, i18n],
        stubs: {
          Folder: true,
          File: true
        }
      }
    })
    // The sidebar empty state lost its Open Folder button and RECENT
    // folders list — both live on the welcome screen (C-46) now.
    expect(wrapper.find('.open-project').exists()).toBe(false)
    expect(wrapper.find('.open-folder-btn').exists()).toBe(false)
    expect(wrapper.find('.recent-folders').exists()).toBe(false)
    expect(wrapper.find('.recent-folder-item').exists()).toBe(false)
    // The tree column itself still mounts (the file sections live in
    // fileSections.vue, stubbed here).
    expect(wrapper.find('.tree-view').exists()).toBe(true)
  })

  it('keeps editor tabs out of the Files tree', async () => {
    const { useEditorStore } = await import('@/store/editor')
    const editor = useEditorStore()
    editor.tabs = [{ id: 'tab-1', filename: 'open-only.md', isSaved: true }]
    const Tree = (await import('@/components/sideBar/tree.vue')).default
    const wrapper = shallowMount(Tree, { global: { plugins: [pinia, i18n] } })
    expect(wrapper.find('.opened-files').exists()).toBe(false)
    expect(wrapper.text()).not.toContain('open-only.md')
  })
})
