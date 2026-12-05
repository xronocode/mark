import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { execFileSync, spawn } from 'node:child_process'
import { createWriteStream } from 'node:fs'
import { mkdir, readFile, realpath, rm, stat, writeFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { setTimeout } from 'node:timers/promises'
import { nativeAdapter } from '../../../tools/qa-artifact-smoke.mjs'

const projectionPath = join(dirname(fileURLToPath(import.meta.url)), 'candidate-projection.json')
const fixture = JSON.parse(await readFile(projectionPath, 'utf8'))
const tree = 'd70714006b8efce5231a19cde20e6dfcf06267bc'
const revision = 'bdc1c6da2ef3821d5f53d3e0d2af32f6ccc68e55'
const oldArchiveSha = '96b3ab1095855d2fb4f7e9a910b4217883ed1985561727850390f4ed46311273'
const oldRelease = 'v2.9.1'
const identifier = 'com.xronocode.mark'
const [output, archive] = process.argv.slice(2)
const candidate = resolve(output)
const fixtureDir = join(candidate, 'inputs')
const filenames = { 'Primary.md': '# Primary session QA\n', 'Secondary.md': '# Secondary session QA\n' }
const files = Object.fromEntries(Object.keys(filenames).map(name => [`fixture:${name}`, join(fixtureDir, name)]))
const primary = files['fixture:Primary.md']
const peer = files['fixture:Secondary.md']
const sha = input => createHash('sha256').update(input).digest('hex')
const readJson = async path => JSON.parse(await readFile(path, 'utf8'))
const writeJson = (path, data) => writeFile(path, JSON.stringify(data, null, 2) + '\n')
const exists = path => stat(path).then(() => true, error => {
  if (error.code === 'ENOENT') return false
  throw error
})
assert.deepEqual([fixture.revision, fixture.tree], [revision, tree])
assert.match(fixture.candidateCaptureSha256, /^[\da-f]{64}$/)
function rebase(value) {
  if (Array.isArray(value)) return value.map(rebase)
  if (value && typeof value === 'object') {
    return Object.fromEntries(Object.entries(value).map(([key, entry]) => [rebase(key), rebase(entry)]))
  }
  if (typeof value !== 'string' || !value.startsWith('fixture:')) return value
  assert.ok(Object.hasOwn(files, value))
  return files[value]
}
const prefs = { ...rebase(fixture.profile), autoSave: false, autoUpdate: false, language: 'en',
  restoreSessionOnLaunch: true, spellcheckerEnabled: false }
assert.deepEqual(prefs.lastSessionTabs, [primary])
assert.equal(prefs.lastSessionActive, primary)
assert.equal(prefs.editorSessionsV1.records.length, 2)
assert.deepEqual(prefs.editorSessionsV1.records.find(r => r.id === prefs.editorSessionsV1.primary).snapshot.tabs, [primary])
assert.ok(prefs.editorSessionsV1.records.some(r => r.snapshot.tabs.includes(peer)))
await mkdir(fixtureDir, { recursive: true })
for (const [name, contents] of Object.entries(filenames)) await writeFile(join(fixtureDir, name), contents, { flag: 'wx' })
await writeJson(join(candidate, 'portable-input-profile.json'), prefs)
if (archive === '--fixture-only') process.exit(0)

assert.equal(process.env.GITHUB_ACTIONS, 'true')
assert.equal(process.platform, 'darwin')
assert.equal(process.arch, 'arm64')
assert.ok(process.env.RUNNER_TEMP && candidate.startsWith((await realpath(process.env.RUNNER_TEMP)) + '/'))
assert.equal(sha(await readFile(archive)), oldArchiveSha)
const app = join(candidate, 'Mark.app')
execFileSync('/usr/bin/tar', ['-xzf', archive, '-C', candidate])
nativeAdapter.verify(app)
const meta = nativeAdapter.metadata(app)
assert.equal(meta.identifier, identifier)
assert.equal(execFileSync('/usr/libexec/PlistBuddy',
  ['-c', 'Print :CFBundleShortVersionString', join(app, 'Contents/Info.plist')], { encoding: 'utf8' }).trim(), '2.9.1')
assert.deepEqual(nativeAdapter.processes(app, identifier), [])
const image = join(app, 'Contents/MacOS', meta.executable)
const releaseBinarySha256 = sha(await readFile(image))
const user = homedir()
const owned = [
  ...['Caches', 'Application Support', 'Logs', 'WebKit', 'HTTPStorages'].map(directory => join(user, 'Library', directory, identifier)),
  join(user, 'Library/Saved Application State', identifier + '.savedState'),
]
for (const path of owned) assert.equal(await exists(path), false, 'The disposable runner has an existing Mark profile')
const cache = owned[0]
await mkdir(cache, { recursive: true })
const profile = join(cache, 'preferences.json')
await writeJson(profile, prefs)
const launchLog = join(candidate, 'previous-version-native.log')
await writeFile(launchLog, '', { flag: 'wx' })
const stream = createWriteStream(launchLog, { flags: 'a' })
let failure
const child = spawn(image, [], { cwd: candidate, stdio: ['ignore', 'pipe', 'pipe'] })
child.once('error', error => { failure = error })
child.stdout.pipe(stream, { end: false })
child.stderr.pipe(stream, { end: false })
const ended = new Promise(resolveClose => child.once('close', (code, signal) => {
  stream.end(() => resolveClose({ code, signal }))
}))
let observed
let quit
let openEvents
async function awaitState(check, timeout, description) {
  const deadline = Date.now() + timeout
  while (Date.now() < deadline) {
    const result = await check()
    if (result) return result
    await setTimeout(250)
  }
  throw new Error(description)
}
try {
  observed = await awaitState(async () => {
    if (failure) throw failure
    assert.equal(child.exitCode, null, 'The previous version exited before proving restoration')
    const rows = nativeAdapter.probe(app, identifier, [child.pid])
    if (rows.length === 0) return null
    assert.equal(rows.length, 1)
    const [owner] = rows
    assert.deepEqual([owner.pid, owner.bundlePath, owner.executablePath, owner.identifier],
      [child.pid, app, image, identifier])
    const lines = (await readFile(launchLog, 'utf8')).split('\n')
    openEvents = lines.filter(line => line.includes('[v1_compat][open_new_tab][BLOCK_OPENED'))
    return owner.windows > 0 && openEvents.some(line => line.includes(`path=${primary} preview=false`)) ? owner : null
  }, 45000, 'The previous version did not open the primary session document in a native window')
  assert.equal(openEvents.some(line => line.includes(peer)), false)
  quit = nativeAdapter.quit(observed)
  const result = await awaitState(async () => {
    if (child.exitCode === null) return null
    return ended
  }, 18000, 'The previous version did not finish normal Quit')
  assert.deepEqual(result, { code: 0, signal: null })
  openEvents = (await readFile(launchLog, 'utf8')).split('\n')
    .filter(line => line.includes('[v1_compat][open_new_tab][BLOCK_OPENED'))
  assert.equal(openEvents.filter(line => line.includes(`path=${primary} preview=false`)).length, 1)
  assert.equal(openEvents.some(line => line.includes(peer)), false)
  assert.deepEqual(nativeAdapter.processes(app, identifier, [child.pid]), [])
  assert.deepEqual(await readJson(profile).then(data => [data.lastSessionTabs, data.lastSessionActive]), [[primary], primary])
  assert.deepEqual(await Promise.all(Object.keys(filenames).map(name => readFile(join(fixtureDir, name), 'utf8'))),
    Object.values(filenames))
} finally {
  if (child.pid && nativeAdapter.pidAlive(child.pid)) {
    const ownedProcess = nativeAdapter.processes(app, identifier, [child.pid])
      .find(row => row.pid === child.pid && row.bundlePath === app && row.executablePath === image)
    if (ownedProcess) nativeAdapter.quit(ownedProcess)
    await awaitState(() => !nativeAdapter.pidAlive(child.pid), 12000, 'Owned previous-version process remained alive')
  }
  await rm(app, { recursive: true })
  for (const path of owned) await rm(path, { force: true, recursive: true })
}
await writeJson(join(candidate, 'verified-previous-version-session.json'), {
  status: 'passed', revision, tree, oldRelease, oldArchiveSha, releaseBinarySha256,
  candidateCaptureSha256: fixture.candidateCaptureSha256,
  runtimePid: observed.pid, nativeWindowCount: observed.windows, quitConfirmed: quit.requested,
  openedPrimaryOnce: true, ignoredSecondaryRecord: true, legacySelectionPreserved: true,
  fixtureBytesPreserved: true, isolatedBundleAndProfileRemoved: !(await exists(app)) &&
    (await Promise.all(owned.map(exists))).every(present => !present),
})
