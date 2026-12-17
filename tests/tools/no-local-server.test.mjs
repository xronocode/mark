// FILE: tests/tools/no-local-server.test.mjs
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Deterministic source and policy gate for C-REMOVE-LOCAL-SERVER: Mark opens no network listener, the axum dependency and the server entitlement are gone, no source names the removed server or extension host, the IPC registries carry no extension channel, and the policy text makes no listener claim.
//   SCOPE: Static facts about Cargo.toml, Cargo.lock, Entitlements.plist, non-test Rust sources, tracked sources and tests, PRIVACY.md and tools/release/asc-metadata.md. No runtime probing (the built-app listener probe is a release-train witness).
//   DEPENDS: Vitest, node:fs, git ls-files.
//   LINKS: .grace/changes/archive/C-REMOVE-LOCAL-SERVER AC-03, AC-05, AC-07; .grace/verification/runtime.xml V-M-001.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   ROOT - repository root.
//   read - read a tracked file as UTF-8.
//   tracked - list tracked files under the given pathspecs.
//   TEST_CFG - matches a cfg attribute that gates an item on test builds.
//   outsideTestModules - Rust TcpListener hits that are not inside a top-level test-only module.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   LAST_CHANGE: v1.0.0 - 2026-12-17 C-REMOVE-LOCAL-SERVER T-005: first version.
// END_CHANGE_SUMMARY

import { describe, expect, it } from 'vitest'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const read = (rel) => readFileSync(resolve(ROOT, rel), 'utf8')
const tracked = (...specs) =>
  execFileSync('git', ['ls-files', '-z', '--', ...specs], { cwd: ROOT, encoding: 'utf8' })
    .split('\0')
    .filter(Boolean)

const TEST_CFG = /^\s*#\[cfg\((?:all\()?[^\]]*\btest\b[^\]]*\)\]\s*$/

const outsideTestModules = (source) => {
  const lines = source.split('\n')
  const hits = []
  lines.forEach((line, index) => {
    if (!/\bTcpListener\b/.test(line)) return
    let owner = index
    while (owner >= 0 && !/^mod \w+ \{/.test(lines[owner])) owner -= 1
    let attr = owner - 1
    while (attr >= 0 && lines[attr].trim() === '') attr -= 1
    const inTestModule = owner >= 0 && attr >= 0 && TEST_CFG.test(lines[attr])
    if (!inTestModule) hits.push(index + 1)
  })
  return hits
}

describe('no local server: build and entitlements', () => {
  it('has no axum in Cargo.toml or Cargo.lock', () => {
    expect(read('src-tauri/Cargo.toml')).not.toMatch(/\baxum\b/)
    expect(read('Cargo.lock')).not.toMatch(/name = "axum/)
  })

  it('has no network.server entitlement', () => {
    expect(read('src-tauri/Entitlements.plist')).not.toContain('network.server')
  })

  it('keeps the outbound network.client entitlement (audited before store submission)', () => {
    expect(read('src-tauri/Entitlements.plist')).toContain('com.apple.security.network.client')
  })
})

describe('no local server: sources', () => {
  it('binds no TCP listener outside test-only modules', () => {
    for (const file of tracked('src-tauri/src/*.rs', 'src-tauri/src/**/*.rs')) {
      expect(outsideTestModules(read(file)), file).toEqual([])
    }
  })

  it('the detector finds a listener outside a test module and ignores one inside', () => {
    expect(outsideTestModules('fn serve() {\n    let l = TcpListener::bind("0.0.0.0:0");\n}\n')).toEqual([2])
    expect(
      outsideTestModules('#[cfg(all(test, not(feature = "app-store")))]\nmod fixture {\n    use std::net::TcpListener;\n}\n')
    ).toEqual([])
  })

  it('no tracked source or test names the removed server or extension host', () => {
    const allowed = new Set([
      'src-tauri/src/m001_legacy_server_cleanup.rs',
      'tests/tools/no-local-server.test.mjs'
    ])
    const pattern = /m045_ext|live_server|live-endpoint|start_live_server|mt_ext_|mt::ext::/
    const offenders = tracked('src', 'src-tauri/src', 'test', 'tests')
      .filter((file) => !allowed.has(file) && !/\.(png|jpg|ico|icns|woff2?|gz|zip)$/.test(file))
      .filter((file) => pattern.test(read(file)))
    expect(offenders).toEqual([])
  })

  it('the IPC fixture, contract types and startup registry carry no extension channel', () => {
    expect(read('test/fixtures/ipc-channels/tauri.v2.json')).not.toMatch(/mt::ext::|mt_ext_/)
    expect(read('src/renderer/src/ipc/contract/types.ts')).not.toMatch(/mt::ext::/)
    expect(read('src-tauri/src/main.rs')).not.toMatch(/mt_ext_|m045_ext|ExtRegistry/)
  })

  it('the removed surfaces are gone from disk', () => {
    const files = tracked('src', 'src-tauri/src')
    for (const gone of ['src-tauri/src/m045_ext/', 'components/liveViewer/', 'components/extensionGallery/', 'sheets/extensionsSheet.vue']) {
      expect(files.filter((file) => file.includes(gone)), gone).toEqual([])
    }
  })
})

describe('no local server: policy text', () => {
  it('PRIVACY.md states there is no network listener and makes no loopback or live viewer claim', () => {
    const text = read('PRIVACY.md')
    expect(text).toMatch(/opens no network listener/)
    expect(text).not.toContain('127.0.0.1')
    expect(text).not.toMatch(/live viewer/i)
    expect(text).not.toContain('live-endpoint')
  })

  it('App Review notes carry no listener or live viewer claim', () => {
    const text = read('tools/release/asc-metadata.md')
    expect(text).toMatch(/opens no\s+network listener/)
    expect(text).not.toContain('127.0.0.1')
    expect(text).not.toMatch(/live viewer/i)
  })
})
