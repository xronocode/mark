// FILE: tests/renderer/webkit-floor.test.js
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Guard the macOS App Store WebKit floor by forbidding Safari 15.4+ runtime APIs in renderer sources.
//   SCOPE: Recursive source scan of src/renderer/src for Object.hasOwn( and findLast/findLastIndex/at calls.
//   DEPENDS: Vitest, node:fs, node:path.
//   LINKS: FIX-292-WEBKIT-FLOOR; src-tauri/tauri.mas.conf.json (bundle.macOS.minimumSystemVersion 12.0, WebKit Safari 15.0-15.3).
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   collectSourceFiles - recursively lists .js/.ts/.vue files, skipping node_modules
//   SRC_ROOT - renderer source directory scanned by the guard
//   EXTENSIONS - source file extensions included in the scan
//   FORBIDDEN - runtime APIs absent from Safari 15.0-15.3 (added in Safari 15.4)
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - FIX-292-WEBKIT-FLOOR: new guard. The macOS App Store build declares minimum macOS 12.0,
//     whose WebKit lacks Object.hasOwn, Array.prototype.findLast/findLastIndex and Array/String.prototype.at. Transpilation
//     does not polyfill these, so the renderer must not call them.
// END_CHANGE_SUMMARY

import { readdirSync, readFileSync } from 'node:fs'
import { join, resolve, extname } from 'node:path'

// Floor: macOS 12.0 (tauri.mas.conf.json minimumSystemVersion) ships WebKit Safari 15.0-15.3,
// which predates Object.hasOwn, findLast/findLastIndex and .at() (Safari 15.4).
const SRC_ROOT = resolve(import.meta.dirname, '../../src/renderer/src')
const EXTENSIONS = new Set(['.js', '.ts', '.vue'])
const FORBIDDEN = [/Object\.hasOwn\(/, /\.findLast\(/, /\.findLastIndex\(/, /\.at\(/]

function collectSourceFiles(dir) {
  const out = []
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === 'node_modules') continue
    const full = join(dir, entry.name)
    if (entry.isDirectory()) out.push(...collectSourceFiles(full))
    else if (EXTENSIONS.has(extname(entry.name))) out.push(full)
  }
  return out
}

describe('macOS 12.0 WebKit floor (FIX-292-WEBKIT-FLOOR)', () => {
  const files = collectSourceFiles(SRC_ROOT)

  it('finds renderer sources to scan', () => {
    expect(files.length).toBeGreaterThan(0)
  })

  it('contains no Safari 15.4+ APIs (Object.hasOwn, findLast, findLastIndex, at)', () => {
    const offenders = []
    for (const file of files) {
      const text = readFileSync(file, 'utf8')
      for (const pattern of FORBIDDEN) {
        if (pattern.test(text)) offenders.push(`${file}: ${pattern.source}`)
      }
    }
    expect(offenders).toEqual([])
  })
})
