/**
 * Tests for src/renderer/src/ipc/runtime/prefs.ts
 *
 * Covers: ipcPrefs.get, set, setMany, getAll, ipcWorkspace.set.
 */

import { invoke as tauriInvoke } from '@tauri-apps/api/core'
import { ipcPrefs, ipcWorkspace } from '@/ipc/runtime/prefs'

// Mock vue
vi.mock('vue', () => ({ onUnmounted: vi.fn() }))

describe('ipcPrefs', () => {
  it('sends a path-keyed pin edit and returns the backend change verdict', async () => {
    const intent = { kind: 'move', path: '/a.md', destination: '/b.md', position: 'after' } as const
    ;(tauriInvoke as any).mockResolvedValueOnce(false)
    await expect(ipcPrefs.mutatePin(intent)).resolves.toBe(false)
    expect(tauriInvoke).toHaveBeenCalledWith('mt_prefs_mutate_pin', { intent })
  })

  describe('get', () => {
    it('calls ipcInvoke with mt::prefs::get and returns value', async () => {
      ;(tauriInvoke as any).mockResolvedValueOnce('dark')

      const result = await ipcPrefs.get('theme')

      expect(tauriInvoke).toHaveBeenCalledWith('mt_prefs_get', { key: 'theme' })
      expect(result).toBe('dark')
    })

    it('returns null for absent key', async () => {
      ;(tauriInvoke as any).mockResolvedValueOnce(null)

      const result = await ipcPrefs.get('nonexistent')
      expect(result).toBeNull()
    })

    it('supports generic type parameter', async () => {
      ;(tauriInvoke as any).mockResolvedValueOnce(42)

      const result = await ipcPrefs.get<number>('fontSize')
      expect(result).toBe(42)
    })

    it('propagates errors', async () => {
      ;(tauriInvoke as any).mockRejectedValueOnce('error')
      await expect(ipcPrefs.get('key')).rejects.toThrow()
    })
  })

  describe('set', () => {
    it('calls ipcInvoke with mt::prefs::set and key/value', async () => {
      ;(tauriInvoke as any).mockResolvedValueOnce(undefined)

      await ipcPrefs.set('theme', 'light')

      expect(tauriInvoke).toHaveBeenCalledWith('mt_prefs_set', {
        key: 'theme',
        value: 'light'
      })
    })

    it('handles object values', async () => {
      ;(tauriInvoke as any).mockResolvedValueOnce(undefined)

      await ipcPrefs.set('editor', { tabSize: 4, wordWrap: true })

      expect(tauriInvoke).toHaveBeenCalledWith('mt_prefs_set', {
        key: 'editor',
        value: { tabSize: 4, wordWrap: true }
      })
    })
  })

  describe('setMany', () => {
    // C-SESSION-WRITE-ATOMICITY: the batch wrapper dispatches the raw
    // Tauri invoke ('mt_prefs_set_many') with the { entries } argument
    // shape, mirroring the existing mt_prefs_set pin style.
    it('calls the raw transport with mt_prefs_set_many and the { entries } argument shape', async () => {
      ;(tauriInvoke as any).mockResolvedValueOnce(undefined)

      const entries = [
        { key: 'lastSessionTabs', value: ['/a.md', '/b.md'] },
        { key: 'lastSessionActive', value: '/b.md' },
        { key: 'lastSessionFolders', value: ['/proj'] },
        { key: 'lastSessionFormats', value: [{ pathname: '/a.md', format: {}, dirty: false }] }
      ]
      await ipcPrefs.setMany(entries)

      expect(tauriInvoke).toHaveBeenCalledWith('mt_prefs_set_many', { entries })
    })

    it('propagates transport errors', async () => {
      ;(tauriInvoke as any).mockRejectedValueOnce(new Error('mt_prefs_set_many failed'))
      await expect(
        ipcPrefs.setMany([{ key: 'lastSessionTabs', value: [] }])
      ).rejects.toThrow('mt_prefs_set_many failed')
    })
  })

  describe('getMany', () => {
    // C-SESSION-DURABILITY: the read-batch wrapper dispatches the raw
    // Tauri invoke ('mt_prefs_get_many') with the { keys } argument
    // shape, mirroring the setMany raw-invoke pin style.
    it('calls the raw transport with mt_prefs_get_many and the { keys } argument shape', async () => {
      ;(tauriInvoke as any).mockResolvedValueOnce({
        lastSessionTabs: ['/a.md'],
        lastSessionActive: null,
        lastSessionFolders: [],
        lastSessionFormats: null
      })

      const keys = ['lastSessionTabs', 'lastSessionActive', 'lastSessionFolders', 'lastSessionFormats']
      const result = await ipcPrefs.getMany(keys)

      expect(tauriInvoke).toHaveBeenCalledWith('mt_prefs_get_many', { keys })
      expect(result).toEqual({
        lastSessionTabs: ['/a.md'],
        lastSessionActive: null,
        lastSessionFolders: [],
        lastSessionFormats: null
      })
    })

    it('propagates transport errors', async () => {
      ;(tauriInvoke as any).mockRejectedValueOnce(new Error('mt_prefs_get_many failed'))
      await expect(
        ipcPrefs.getMany(['lastSessionTabs'])
      ).rejects.toThrow('mt_prefs_get_many failed')
    })
  })

  describe('getAll', () => {
    it('calls ipcInvoke with mt::prefs::get_all and empty args', async () => {
      const prefs = { theme: 'dark', fontSize: 14 }
      ;(tauriInvoke as any).mockResolvedValueOnce(prefs)

      const result = await ipcPrefs.getAll()

      expect(tauriInvoke).toHaveBeenCalledWith('mt_prefs_get_all', {})
      expect(result).toEqual(prefs)
    })
  })
})

describe('ipcWorkspace', () => {
  it('set calls ipcInvoke with mt::workspace::set and path', async () => {
    ;(tauriInvoke as any).mockResolvedValueOnce(undefined)

    await ipcWorkspace.set('/Users/dev/project')

    expect(tauriInvoke).toHaveBeenCalledWith('mt_workspace_set', {
      path: '/Users/dev/project'
    })
  })

  it('propagates errors from backend', async () => {
    ;(tauriInvoke as any).mockRejectedValueOnce('path not found')
    await expect(ipcWorkspace.set('/invalid')).rejects.toThrow()
  })
})
