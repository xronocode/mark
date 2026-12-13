// FILE: tests/renderer/util/path-display.test.js
// VERSION: 1.2.0
// START_MODULE_CONTRACT
//   PURPOSE: Pin the middle-ellipsis shortening of long folder paths used by the welcome-screen recent-folders list (the sidebar copy is gone since C-51 T-011).
//   SCOPE: shortenMiddle, pathBasename, pathDirname in src/renderer/src/util/pathDisplay.js (POSIX and Windows separators).
//   DEPENDS: Vitest.
//   LINKS: src/renderer/src/components/recent/index.vue (C-46).
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   LONG_HOME_PATH - a home-relative project path longer than the sidebar can show.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   LAST_CHANGE: v1.2.0 - 2026-12-13 2.9.2 review: every pathname tooltip goes through displayPath.
//   v1.1.0 - 2026-10-15 C-46 review: Windows paths (C:\vol\e2e\doc.md) — basename/dirname on both separators; shortenMiddle keeps the backslash separator.
//   v1.0.0 - 2026-10-15: recent folders ran past the sidebar edge; short paths stay as-is, long ones keep the start and the last segments.
// END_CHANGE_SUMMARY

import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { shortenMiddle, pathBasename, pathDirname, displayPath } from '@/util/pathDisplay'

const LONG_HOME_PATH = '~/work/clients/acme/very-long-project-name/docs/specs'

describe('shortenMiddle', () => {
  it('keeps short paths unchanged', () => {
    expect(shortenMiddle('~/work/mark')).toBe('~/work/mark')
    expect(shortenMiddle('')).toBe('')
  })

  it('keeps the first and the last two segments of a long home path', () => {
    expect(shortenMiddle(LONG_HOME_PATH)).toBe('~/…/docs/specs')
  })

  it('keeps the root segment of an absolute path', () => {
    expect(shortenMiddle('/Volumes/External/Archive/2026/October/notes/drafts', 30)).toBe('/Volumes/…/notes/drafts')
  })

  it('falls back to the last segment alone when two do not fit', () => {
    const out = shortenMiddle('~/a/b/c/an-extremely-long-folder-name-that-will-not-fit/another-long-one', 36)
    expect(out).toBe('~/…/another-long-one')
    expect(out.length).toBeLessThanOrEqual(36)
  })
})

describe('pathBasename / pathDirname', () => {
  it('split POSIX paths', () => {
    expect(pathBasename('/vol/e2e/doc.md')).toBe('doc.md')
    expect(pathDirname('/vol/e2e/doc.md')).toBe('/vol/e2e')
    expect(pathDirname('/doc.md')).toBe('/')
    expect(pathBasename('')).toBe('')
    expect(pathDirname('')).toBe('')
  })

  it('split Windows paths on backslashes and keep the drive root', () => {
    expect(pathBasename('C:\\vol\\e2e\\doc.md')).toBe('doc.md')
    expect(pathDirname('C:\\vol\\e2e\\doc.md')).toBe('C:\\vol\\e2e')
    expect(pathDirname('C:\\doc.md')).toBe('C:\\')
    expect(pathBasename('C:/vol/e2e/doc.md')).toBe('doc.md')
  })

  it('shortens a long Windows path with its own separator', () => {
    expect(shortenMiddle('C:\\vol\\e2e\\clients\\acme\\very-long-project-name\\docs', 36))
      .toBe('C:\\…\\very-long-project-name\\docs')
  })

  it('show Windows verbatim paths without the \\\\?\\ prefix', () => {
    expect(displayPath('\\\\?\\D:\\mq\\exist.md')).toBe('D:\\mq\\exist.md')
    expect(displayPath('\\\\?\\UNC\\server\\share\\a.md')).toBe('\\\\server\\share\\a.md')
    expect(displayPath('/vol/e2e/a.md')).toBe('/vol/e2e/a.md')
    expect(pathDirname('\\\\?\\D:\\mq\\exist.md')).toBe('D:\\mq')
    expect(pathBasename('\\\\?\\D:\\mq\\exist.md')).toBe('exist.md')
    expect(shortenMiddle('\\\\?\\D:\\mq292c3\\vol-ntfs')).toBe('D:\\mq292c3\\vol-ntfs')
  })
})

describe('path tooltips', () => {
  const vueFiles = (dir) => readdirSync(dir).flatMap((name) => {
    const full = join(dir, name)
    return statSync(full).isDirectory() ? vueFiles(full) : full.endsWith('.vue') ? [full] : []
  })

  it('route every pathname tooltip through displayPath', () => {
    const offenders = []
    for (const file of vueFiles(resolve(__dirname, '../../../src/renderer/src'))) {
      for (const match of readFileSync(file, 'utf8').matchAll(/:title="([^"]*pathname[^"]*)"/g)) {
        if (!match[1].includes('displayPath(')) offenders.push(`${file}: ${match[0]}`)
      }
    }
    expect(offenders).toEqual([])
  })
})
