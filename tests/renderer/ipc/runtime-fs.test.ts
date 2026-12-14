/**
 * Tests for src/renderer/src/ipc/runtime/fs.ts
 *
 * Covers: ipcFs.read, write, stat, readdir, unlink — all delegate
 * to ipcInvoke with the correct command and args.
 */

import { invoke as tauriInvoke } from '@tauri-apps/api/core'
import { ipcFs, isMissingPathError } from '@/ipc/runtime/fs'
import { statFileExists } from '@/util/filePositionStore'

// Mock vue
vi.mock('vue', () => ({ onUnmounted: vi.fn() }))

describe('ipcFs', () => {
  describe('read', () => {
    it('calls ipcInvoke with mt::fs::read and path arg', async () => {
      ;(tauriInvoke as any).mockResolvedValueOnce('file content')

      const result = await ipcFs.read('/test.md')

      expect(tauriInvoke).toHaveBeenCalledWith('mt_fs_read', { path: '/test.md' })
      expect(result).toBe('file content')
    })

    it('propagates errors', async () => {
      ;(tauriInvoke as any).mockRejectedValueOnce('missing field `path`')
      await expect(ipcFs.read('')).rejects.toThrow()
    })
  })

  describe('write', () => {
    it('calls ipcInvoke with mt::fs::write and path/content args', async () => {
      ;(tauriInvoke as any).mockResolvedValueOnce(undefined)

      await ipcFs.write('/out.md', '# Hello')

      expect(tauriInvoke).toHaveBeenCalledWith('mt_fs_write', {
        path: '/out.md',
        content: '# Hello'
      })
    })

    it('propagates errors', async () => {
      ;(tauriInvoke as any).mockRejectedValueOnce('permission denied')
      await expect(ipcFs.write('/root/x', 'data')).rejects.toThrow()
    })
  })

  describe('stat', () => {
    it('calls ipcInvoke with mt::fs::stat and returns FsStat', async () => {
      const mockStat = {
        size: 1024,
        mode: 33188,
        mtimeMs: Date.now(),
        isFile: true,
        isDirectory: false,
        isSymbolicLink: false
      }
      ;(tauriInvoke as any).mockResolvedValueOnce(mockStat)

      const result = await ipcFs.stat('/test.md')

      expect(tauriInvoke).toHaveBeenCalledWith('mt_fs_stat', { path: '/test.md' })
      expect(result).toEqual(mockStat)
    })

    it.each([
      [{ code: 'MT_FS_PATH_DENIED', message: 'path traversal: /tmp/No such file/doc.md' }, false],
      [{ code: 'MT_FS_NOT_FOUND', message: 'File no longer exists' }, true],
      ['MT_FS_NOT_FOUND: No such file or directory', true],
      [new Error('Permission denied'), false]
    ])('classifies the stat rejection after IPC normalization (%s)', async (error, missing) => {
      vi.mocked(tauriInvoke).mockRejectedValueOnce(error)
      await expect(ipcFs.stat('/tmp/doc.md').catch(isMissingPathError)).resolves.toBe(missing)
    })

    it('preserves missing and unverified verdicts through the real stat adapter', async () => {
      const original = window.fileUtils
      window.fileUtils = { ...original, stat: ipcFs.stat }
      try {
        vi.mocked(tauriInvoke).mockRejectedValueOnce({
          code: 'MT_FS_NOT_FOUND',
          message: 'File no longer exists'
        })
        await expect(statFileExists('/tmp/missing.md')).resolves.toBe(false)

        vi.mocked(tauriInvoke).mockRejectedValueOnce('MT_FS_NOT_FOUND: File no longer exists')
        await expect(statFileExists('/tmp/legacy-missing.md')).resolves.toBe(false)

        vi.mocked(tauriInvoke).mockRejectedValueOnce({
          code: 'MT_FS_PATH_DENIED',
          message: 'No such file or directory'
        })
        await expect(statFileExists('/tmp/unverified.md')).resolves.toBeUndefined()
      } finally {
        window.fileUtils = original
      }
    })
  })

  describe('readdir', () => {
    it('calls ipcInvoke with mt::fs::readdir and returns string[]', async () => {
      ;(tauriInvoke as any).mockResolvedValueOnce(['a.md', 'b.md', 'c.txt'])

      const result = await ipcFs.readdir('/docs')

      expect(tauriInvoke).toHaveBeenCalledWith('mt_fs_readdir', { path: '/docs' })
      expect(result).toEqual(['a.md', 'b.md', 'c.txt'])
    })
  })

  describe('unlink', () => {
    it('calls ipcInvoke with mt::fs::unlink', async () => {
      ;(tauriInvoke as any).mockResolvedValueOnce(undefined)

      await ipcFs.unlink('/tmp/dead.md')

      expect(tauriInvoke).toHaveBeenCalledWith('mt_fs_unlink', { path: '/tmp/dead.md' })
    })

    it('propagates errors', async () => {
      ;(tauriInvoke as any).mockRejectedValueOnce('is a directory')
      await expect(ipcFs.unlink('/dir')).rejects.toThrow()
    })
  })
})
