// Restore historical acceptance sources that are missing from the checkout.
import { execFileSync, spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'

const isSha = sha => typeof sha === 'string' && /^[0-9a-f]{40}$/.test(sha)
const hasCommit = sha => {
  const result = spawnSync('git', ['cat-file', '-e', `${sha}^{commit}`], { stdio: 'ignore' })
  if (result.error) throw result.error
  return result.status === 0
}

const registry = JSON.parse(readFileSync('docs/acceptance/registry.json', 'utf8'))
const missing = new Set()
for (const { source } of registry.artifacts) {
  if (!isSha(source.sha)) throw new Error('Invalid acceptance source commit')
  if (hasCommit(source.sha)) continue
  if (Number.isInteger(source.pullRequest) && isSha(source.mergedAs) && hasCommit(source.mergedAs)) continue
  missing.add(source.sha)
}
if (missing.size) {
  execFileSync('git', ['fetch', '--no-tags', '--no-write-fetch-head', '--filter=tree:0', 'origin', ...missing], {
    stdio: 'inherit'
  })
}
