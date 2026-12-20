// FILE: tests/renderer/util/link-refusal-notice.test.js
// VERSION: 1.1.0
// START_MODULE_CONTRACT
//   PURPOSE: C-LINK-REFUSAL-NOTICE: refused and missing local link targets produce a notice; reveal only with an in-folder path.
//   SCOPE: Pure notice helper with injected effects.
//   DEPENDS: vitest, util/linkRefusalNotice.
//   LINKS: .grace/changes/active/C-LINK-REFUSAL-NOTICE/spec.xml
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   run - drive the helper with a rejection and recording doubles.
// END_MODULE_MAP
import { describe, it, expect, vi } from 'vitest'
import { parseLinkRefusal, noticeLinkRefusal } from '@/util/linkRefusalNotice'

const run = (error, platform = {}) => {
  const notify = vi.fn()
  const reveal = vi.fn()
  const spoke = noticeLinkRefusal({ error, href: 'docs/a.html', notify, t: (k) => k, reveal, ...platform })
  return { spoke, notify, reveal }
}

describe('link refusal notice', () => {
  it('ignores unrelated failures', () => {
    expect(parseLinkRefusal('Failed to open path')).toBeNull()
    expect(parseLinkRefusal('LINK_REFUSAL:{bad')).toBeNull()
    expect(run('boom').spoke).toBe(false)
  })

  it('explains a refused target and reveals it with a platform label', async () => {
    const { spoke, notify, reveal } = run('LINK_REFUSAL:{"kind":"refused","reveal":"/d/a.html"}', { isOsx: true })
    expect(spoke).toBe(true)
    const opts = notify.mock.calls[0][0]
    expect(opts.title).toBe('linkRefusal.refusedTitle')
    expect(opts.message).toBe('linkRefusal.refusedRevealBody')
    expect(opts.actions.map((a) => a.label)).toEqual(['recent.showInFinder'])
    await opts.actions[0].handler()
    expect(reveal).toHaveBeenCalledWith('/d/a.html')
  })

  it('uses Explorer and generic labels', () => {
    const lbl = (p) => run('LINK_REFUSAL:{"kind":"refused","reveal":"/x"}', p).notify.mock.calls[0][0].actions[0].label
    expect(lbl({ isWindows: true })).toBe('recent.showInExplorer')
    expect(lbl({})).toBe('recent.showInFolder')
  })

  it('missing and outside-folder targets carry no reveal action', () => {
    const missing = run('LINK_REFUSAL:{"kind":"missing","reveal":null}').notify.mock.calls[0][0]
    expect(missing.title).toBe('linkRefusal.missingTitle')
    expect(missing.actions).toEqual([])
    const outside = run('LINK_REFUSAL:{"kind":"refused","reveal":null}').notify.mock.calls[0][0]
    expect(outside.title).toBe('linkRefusal.refusedTitle')
    expect(outside.message).toBe('linkRefusal.refusedBody')
    expect(outside.actions).toEqual([])
    expect(missing.message).toBe('linkRefusal.missingBody')
  })
})
