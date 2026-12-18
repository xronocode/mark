// FILE: tests/renderer/util/listed-document-open.test.js
// START_MODULE_CONTRACT
//   PURPOSE: Verify that Recent and Pinned row opens carry their source and never fail silently.
//   SCOPE: openListedDocument payload, refusal notice through the real editor store, and no duplicate for codes the native open reports itself.
//   DEPENDS: util/listedDocumentOpen, store/editor, services/notification (mocked), i18n.
//   LINKS: .grace/changes/archive/C-RECENT-OPEN-ANY-WINDOW; V-M-011.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   DENIED - the native refusal code for a path outside the verified list.
// END_MODULE_MAP
import { describe, it, expect, vi, beforeEach } from 'vitest'
import { setupTestPinia } from '../pinia'
import { i18n } from '@/i18n'
import notice from '@/services/notification'
import { openListedDocument, openFailureCode, isReportedByOpenEvent } from '@/util/listedDocumentOpen'

vi.mock('@/services/notification', () => ({ default: { notify: vi.fn() } }))

const DENIED = 'MT_DOCUMENT_PATH_DENIED'

describe('util/listedDocumentOpen', () => {
  beforeEach(() => {
    setupTestPinia()
    vi.spyOn(console, 'warn').mockImplementation(() => {})
  })

  it.each(['recent', 'pinned'])('requests a %s row open with its source and reports success', async (source) => {
    await expect(openListedDocument('/docs/note.md', source)).resolves.toBe(true)
    expect(window.electron.ipcRenderer.invoke).toHaveBeenCalledExactlyOnceWith('mt::open-file', '/docs/note.md', { source })
    expect(notice.notify).not.toHaveBeenCalled()
  })

  it('rejects an unknown source before any native request', async () => {
    await expect(openListedDocument('/docs/note.md', 'history')).rejects.toThrow(TypeError)
    expect(window.electron.ipcRenderer.invoke).not.toHaveBeenCalled()
  })

  it('shows the access notice when the native open refuses the row', async () => {
    window.electron.ipcRenderer.invoke.mockRejectedValueOnce(DENIED)
    await expect(openListedDocument('/docs/other.md', 'recent')).resolves.toBe(false)
    expect(notice.notify).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
      severity: 'error',
      title: i18n.global.t('workspace.fileOpenFailedTitle'),
      message: i18n.global.t('fileFormat.errors.accessDenied')
    }))
    expect(i18n.global.t('fileFormat.errors.accessDenied')).not.toBe('fileFormat.errors.accessDenied')
  })

  it.each(['MT_EDITOR_UNAVAILABLE', 'MT_DOCUMENT_INVALID_PATH', 'unexpected failure'])(
    'shows the generic open notice for %s', async (code) => {
      window.electron.ipcRenderer.invoke.mockRejectedValueOnce(new Error(code))
      await expect(openListedDocument('/docs/note.md', 'pinned')).resolves.toBe(false)
      expect(notice.notify).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({
        title: i18n.global.t('workspace.fileOpenFailedTitle'),
        message: i18n.global.t('fileFormat.errors.readFailed')
      }))
    })

  it.each(['MT_OPEN_READ_FAILED', 'MT_OPEN_NOT_REGULAR', 'MT_OPEN_TOO_LARGE', 'MT_ENC_LOSSY', 'MT_ENC_UNKNOWN', 'MT_ENC_UNSUPPORTED'])(
    'leaves %s to the native open-file-failed notice', async (code) => {
      window.electron.ipcRenderer.invoke.mockRejectedValueOnce(code)
      await expect(openListedDocument('/docs/note.md', 'recent')).resolves.toBe(false)
      expect(isReportedByOpenEvent(code)).toBe(true)
      expect(notice.notify).not.toHaveBeenCalled()
    })

  it('normalizes rejection shapes to a code', () => {
    expect(openFailureCode(DENIED)).toBe(DENIED)
    expect(openFailureCode({ code: 'MT_EDITOR_UNAVAILABLE', message: 'gone' })).toBe('MT_EDITOR_UNAVAILABLE')
    expect(openFailureCode(new Error('MT_OPEN_TOO_LARGE'))).toBe('MT_OPEN_TOO_LARGE')
    expect(openFailureCode(undefined)).toBe('')
    expect(isReportedByOpenEvent(DENIED)).toBe(false)
  })
})
