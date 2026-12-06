// FILE: tests/tools/release-publication-recovery.test.mjs
// START_MODULE_CONTRACT
//   PURPOSE: Check exact reconstruction and recovery workflow boundaries.
//   SCOPE: Synthetic sealed files, no network or publication operations.
//   DEPENDS: Vitest, YAML parser and tools/release-publication.mjs.
//   LINKS: M-046; V-M-046.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   digest - Compute a fixture digest.
//   row - Format a fixture checksum row.
//   withArchive - Create and remove a sealed synthetic publication.
// END_MODULE_MAP

import { createHash } from 'node:crypto'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { expect, it } from 'vitest'
import { parse } from 'yaml'
import { restorePublication } from '../../tools/release-publication.mjs'

const digest = (bytes) => createHash('sha256').update(bytes).digest('hex')
const row = (name, bytes) => digest(bytes) + '  ' + name + '\n'

function withArchive(check) {
  const root = mkdtempSync(join(tmpdir(), 'mark-publication-recovery-'))
  try {
    const assets = join(root, 'release-assets')
    mkdirSync(assets)
    const body = 'Reviewed notes\n'
    writeFileSync(join(root, 'release-body.md'), body)
    const files = Array.from({ length: 12 }, (_, i) => 'file-' + String(i).padStart(2, '0'))
    const manifest = files.map((name) => row(name, name)).join('')
    for (const name of files) writeFileSync(join(assets, name), name)
    const seal = row('release-body.md', body) + row('release-assets.sha256', manifest) +
      files.map((name) => row('release-assets/' + name, name)).join('')
    writeFileSync(join(root, 'publication.sha256'), seal)
    check({ root, assets, manifest, seal })
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
}

it('restores the byte-identical inventory', () => {
  withArchive(({ root, manifest }) => {
    restorePublication(root)
    expect(readFileSync(join(root, 'release-assets.sha256'), 'utf8')).toBe(manifest)
  })
})

it.each(['extra', 'missing', 'tampered', 'changed seal'])('rejects %s archive contents', (variant) => {
  withArchive(({ root, assets, seal }) => {
    if (variant === 'extra') writeFileSync(join(assets, 'unlisted'), 'extra')
    if (variant === 'missing') rmSync(join(assets, 'file-00'))
    if (variant === 'tampered') writeFileSync(join(assets, 'file-00'), 'different')
    if (variant === 'changed seal') {
      writeFileSync(join(root, 'publication.sha256'), seal.replace(/^[a-f0-9]{64}/m, '0'.repeat(64)))
    }
    expect(() => restorePublication(root)).toThrow(/entries|digest/)
  })
})

it('binds the original evidence and requires owner approval before publish', () => {
  const workflow = parse(readFileSync(resolve('.github/workflows/recover-release-2.9.0.yml'), 'utf8'))
  expect(workflow.on).toBe('workflow_dispatch')
  expect(workflow.env).toMatchObject({
    TAG: 'v2.9.0',
    ORIGINAL_RUN: '46658099564',
    ARTIFACT_ID: '15496101769',
    RELEASE_SEAL: 'eaff6f1736d3cdbfca2d56389e7c05c61b5d4312'
  })
  expect(workflow.jobs.verify.permissions).toEqual({ actions: 'read', contents: 'read' })
  expect(workflow.jobs.publish).toMatchObject({ needs: 'verify', environment: 'release' })
  expect(workflow.jobs.publish.steps[1].run).toContain('sha256sum -c publication.sha256')
  expect(workflow.jobs['publish-cask']).toMatchObject({ needs: ['verify', 'publish'], environment: 'release-cask' })
})

it('reuses the tagged publisher’s draft and read-back checks', () => {
  const recovery = parse(readFileSync(resolve('.github/workflows/recover-release-2.9.0.yml'), 'utf8'))
  const normal = parse(readFileSync(resolve('.github/workflows/release.yml'), 'utf8'))
  const normalPublisher = normal.jobs.publish.steps.slice(2).map(({ name, run }) => ({ name, run }))
  const recoveryPublisher = recovery.jobs.publish.steps.slice(2).map(({ name, run }) => ({ name, run }))
  expect(recoveryPublisher).toEqual(normalPublisher)
})
