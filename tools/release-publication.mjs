// FILE: tools/release-publication.mjs
// START_MODULE_CONTRACT
//   PURPOSE: Restore and verify the exact signed 2.9.0 publication bundle.
//   SCOPE: Local byte verification and reconstruction of the omitted inventory.
//   DEPENDS: Node.js fs, path, crypto.
//   LINKS: M-046; V-M-046.
//   ROLE: SCRIPT
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   digest - Compute the SHA-256 of an archived file or inventory.
//   assertEntries - Require the exact set of regular entries in a directory.
//   restorePublication - Verify an extracted publication archive before restoring its sealed inventory.
// END_MODULE_MAP

import { createHash } from 'node:crypto'
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'

const digest = (bytes) => createHash('sha256').update(bytes).digest('hex')

function assertEntries(path, expected, directories = []) {
  const entries = readdirSync(path, { withFileTypes: true })
  if (
    entries.length !== expected.length ||
    entries.some((entry) =>
      !expected.includes(entry.name) ||
      (directories.includes(entry.name) ? !entry.isDirectory() : !entry.isFile())
    )
  ) {
    throw new Error('Publication archive contains missing, extra or non-regular entries')
  }
}

export function restorePublication(root) {
  const manifestName = 'release-assets.sha256'
  const assetsName = 'release-assets'
  const bodyName = 'release-body.md'
  const sealName = 'publication.sha256'
  assertEntries(root, [assetsName, bodyName, sealName], [assetsName])
  const seal = readFileSync(join(root, sealName), 'utf8')
  const rows = seal.trimEnd().split('\n').map((line) => {
    const match = /^([a-f0-9]{64})  ([-a-zA-Z0-9_./]+)$/.exec(line)
    if (!match) throw new Error('Invalid publication seal line')
    return [match[2], match[1]]
  })
  const hashes = new Map(rows)
  const names = rows
    .map(([name]) => name)
    .filter((name) => name.startsWith(assetsName + '/'))
    .map((name) => name.slice(assetsName.length + 1))
    .sort()
  if (
    new Set(names).size !== names.length ||
    names.length !== 12 ||
    hashes.size !== rows.length ||
    hashes.size !== names.length + 2 ||
    !hashes.has(bodyName) ||
    !hashes.has(manifestName) ||
    names.some((name) => !/^[-a-zA-Z0-9_.]+$/.test(name) || name === '.' || name === '..')
  ) throw new Error('Publication seal inventory is invalid')

  assertEntries(join(root, assetsName), names)
  for (const name of [bodyName, ...names.map((asset) => assetsName + '/' + asset)]) {
    const bytes = readFileSync(join(root, name))
    if (bytes.length === 0 || digest(bytes) !== hashes.get(name)) {
      throw new Error('Publication digest mismatch: ' + name)
    }
  }
  const inventory = names.map((name) => hashes.get(assetsName + '/' + name) + '  ' + name + '\n').join('')
  if (digest(inventory) !== hashes.get(manifestName)) {
    throw new Error('Restored inventory does not match the original publication seal')
  }
  writeFileSync(join(root, manifestName), inventory, { flag: 'wx' })
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  restorePublication(process.argv[2])
}
