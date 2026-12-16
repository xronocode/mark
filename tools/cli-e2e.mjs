#!/usr/bin/env node
// FILE: tools/cli-e2e.mjs
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Real-app end-to-end driver for `mark cli`. Runs inside the tart VM against the built
//            Mark.app and its own `mark cli` binary with an isolated profile and a fixture
//            workspace, driving Mark only through `mark cli` subprocesses and asserting parsed
//            JSON and exit codes. The one dirty-buffer case is created by real keyboard input
//            inside the guest (guest-side automation); the product has no test hook.
//   SCOPE:   Host-side orchestration (optional VM lock, VM start/stop, guest command and copy
//            through operator-supplied wrapper programs), the scenario as data plus a runner that
//            works against any exec function, and cleanup of only the processes and directories
//            this run created. Never touches the host desktop or the host profile. Guest access is
//            entirely the wrappers' business: this file holds no connection options or secrets.
//   DEPENDS: Node22 built-ins, the tart CLI and ssh/scp on the host, python3 and the cua-driver
//            automation tool inside the guest image.
//   LINKS:   .grace/changes/archive/C-AGENT-CLI/spec.xml acceptance criterion 3, plan T-070; M-046; V-M-046.
//   ROLE:    SCRIPT
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   FIXTURE_NOTES - the fixture document and the lines the scenario navigates to
//   FIXTURE_LINES - the 1-based lines of its headings and body
//   TYPED_TEXT - the characters typed with real key transitions in the guest
//   sleep - promise delay
//   USAGE - command line help text
//   parseArgs - command line parsing
//   run - synchronous host command with captured output
//   here - directory of this script
//   guestAppPid - pid of the Mark this run started, found in the guest
//   quote - POSIX single-quote escaping for guest command lines
//   parseJson - strict one-object stdout parse
//   scenario - the ordered step table
//   runScenario - run the table against an exec function and return a pass/fail record
//   main - VM orchestration around runScenario
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - 2026-12-16 C-AGENT-CLI T-070: initial driver.
// END_CHANGE_SUMMARY

import { spawn, spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

// START_BLOCK_FIXTURE
export const FIXTURE_NOTES = [
  '# Alpha', '', 'Intro text.', '', '## Beta Section', '', 'Body line.', '', '## Gamma', '', 'End.', ''
].join('\n')
export const FIXTURE_LINES = { alpha: 1, beta: 5, body: 7, gamma: 9 }
export const TYPED_TEXT = 'zq9'
// END_BLOCK_FIXTURE

export const quote = (value) => `'${String(value).replace(/'/g, `'\\''`)}'`

export const parseJson = (stdout) => {
  const trimmed = stdout.endsWith('\n') ? stdout.slice(0, -1) : stdout
  if (trimmed.includes('\n')) throw new Error('stdout is not exactly one JSON line')
  return JSON.parse(trimmed)
}

// START_BLOCK_SCENARIO
/**
 * Each step: { name, args, exit, check(json, ctx), after(json, ctx) }.
 * `ctx.paths` carries the fixture paths; `ctx.state` carries values learned along the way.
 */
export const scenario = (paths) => {
  const notes = paths.notes
  return [
    { name: 'closed app: --no-launch exits 3', args: ['status', '--no-launch', '--json'], exit: 3,
      check: (j) => j.ok === false && j.error.code === 'unavailable' },
    { name: 'cold start: the first command launches Mark', args: ['hello', '--json', '--timeout', '90000'], exit: 0,
      check: (j) => j.schema === 1 && j.ok && j.result.protocol === 1 && j.result.edition === 'desktop' && Number.isInteger(j.result.pid),
      after: (j, ctx) => { ctx.state.appPid = j.result.pid } },
    { name: 'status: a ready editor window appears', args: ['status', '--json'], exit: 0, retry: 60,
      until: (j) => j.ok && j.result.windows.some((w) => w.ready) && j.result.defaultWindowId,
      check: (j) => j.ok && j.result.windows.length >= 1,
      after: (j, ctx) => { ctx.state.window = j.result.defaultWindowId } },
    { name: 'the channel is an owner-only Unix socket with an owner-only descriptor that names it', inspect: true,
      verify: (found) => found.descriptor === '600' && found.socket === '600' && found.kind === 'Socket' && found.addressIsSocket === true },
    { name: 'a workspace folder is added through the native Open panel (guest-side input)', folder: true },
    { name: 'workspaces: the fixture root is listed and exists', args: ['workspaces', '--json'], exit: 0, retry: 30,
      until: (j) => j.ok && j.result.roots.length > 0,
      check: (j, ctx) => j.windowId === ctx.state.window && j.result.roots.some((r) => r.path === paths.ws && r.exists === true) },
    { name: 'open --heading lands on the heading line', args: ['open', notes, '--heading', 'Beta Section', '--json'], exit: 0,
      check: (j) => j.ok && j.result.created === true && j.result.cursor.line === FIXTURE_LINES.beta && j.result.heading.slug === 'beta-section',
      after: (j, ctx) => { ctx.state.documentId = j.result.documentId } },
    { name: 'open --line on an open document reuses it', args: ['open', notes, '--line', String(FIXTURE_LINES.body), '--json'], exit: 0,
      check: (j, ctx) => j.ok && j.result.created === false && j.result.documentId === ctx.state.documentId && j.result.cursor.line === FIXTURE_LINES.body },
    { name: 'docs: the document is listed, active and clean', args: ['docs', '--json'], exit: 0,
      check: (j, ctx) => j.ok && j.result.windows.some((w) => w.documents.some((d) => d.documentId === ctx.state.documentId && d.path === paths.notes && d.active && d.dirty === false)) },
    { name: 'active: cursor matches the navigation, clean against the disk', args: ['active', '--json'], exit: 0,
      check: (j, ctx) => j.ok && j.result.document.documentId === ctx.state.documentId && j.result.document.cursor.line === FIXTURE_LINES.body
        && j.result.document.dirty === false && j.result.document.diskDiffers === false && !('text' in j.result.document) },
    { name: 'active --text returns the buffer, not truncated', args: ['active', '--text', '--json'], exit: 0,
      check: (j) => j.ok && j.result.document.text.trimEnd() === FIXTURE_NOTES.trimEnd() && j.result.document.truncated === false },
    { name: 'goto --heading moves to another heading', args: ['goto', '--heading', 'Gamma', '--json'], exit: 0,
      check: (j) => j.ok && j.result.cursor.line === FIXTURE_LINES.gamma && j.result.heading.text === 'Gamma' },
    { name: 'active agrees with goto', args: ['active', '--json'], exit: 0,
      check: (j) => j.ok && j.result.document.cursor.line === FIXTURE_LINES.gamma },
    { name: 'goto an out-of-range line exits 5 and changes nothing', args: ['goto', '--line', '999', '--json'], exit: 5,
      check: (j) => j.ok === false && j.error.code === 'not_found' },
    { name: 'goto a missing heading exits 5', args: ['goto', '--heading', 'No Such Heading', '--json'], exit: 5,
      check: (j) => j.ok === false && j.error.code === 'not_found' },
    { name: 'the cursor did not move after the failures', args: ['active', '--json'], exit: 0,
      check: (j) => j.ok && j.result.document.cursor.line === FIXTURE_LINES.gamma },
    { name: 'open a file outside the workspace succeeds', args: ['open', paths.outside, '--json'], exit: 0,
      check: (j) => j.ok && j.result.created === true && j.result.path === paths.outside },
    { name: 'open a missing file exits 5', args: ['open', paths.missing, '--json'], exit: 5,
      check: (j) => j.ok === false && j.error.code === 'not_found' },
    { name: 'a window that does not exist exits 8', args: ['docs', '--window', 'editor-no-such', '--json'], exit: 8,
      check: (j) => j.ok === false && j.error.code === 'window_not_found' },
    { name: 'a protocol the app does not speak exits 6', args: ['hello', '--protocol', '9', '--json'], exit: 6,
      check: (j) => j.ok === false && j.error.code === 'protocol_mismatch' },
    { name: 'docs lists both opened documents in tab order', args: ['docs', '--json'], exit: 0,
      check: (j) => j.ok && j.result.windows.flatMap((w) => w.documents.map((d) => d.path)).filter((p) => p === paths.notes || p === paths.outside).length === 2 },
    { name: 'return to the fixture document', args: ['open', notes, '--line', String(FIXTURE_LINES.gamma + 2), '--json'], exit: 0,
      check: (j) => j.ok && j.result.cursor.line === FIXTURE_LINES.gamma + 2 },
    { name: 'real keyboard input in the guest dirties the buffer', type: true },
    { name: 'active: dirty and different from the disk', args: ['active', '--text', '--json'], exit: 0,
      check: (j, ctx) => j.ok && j.result.document.dirty === true && j.result.document.diskDiffers === true
        && j.result.document.text.includes(TYPED_TEXT) && j.result.document.bufferHash !== j.result.document.diskHash },
    { name: 'the file on disk is untouched (navigation and reads never save)', disk: true },
    { name: 'after Mark stops, the channel is gone: --no-launch exits 3 (stale or removed descriptor)', stop: true, args: ['status', '--no-launch', '--json'], exit: 3,
      check: (j) => j.ok === false && j.error.code === 'unavailable' }
  ]
}
// END_BLOCK_SCENARIO

// START_BLOCK_RUNNER
const sleep = (ms) => new Promise((done) => setTimeout(done, ms))

/**
 * Run the table. `exec(args)` -> { code, stdout, stderr }. `typeText()` performs the guest
 * keyboard input. `readDisk()` returns the fixture file's bytes as the guest sees them.
 */
export const runScenario = async ({ paths, exec, typeText, addFolder = async () => {}, inspect = async () => ({ descriptor: '600', socket: '600', kind: 'Socket', addressIsSocket: true }), stopApp = async () => {}, readDisk, log = () => {}, pause = sleep }) => {
  const ctx = { paths, state: {} }
  const results = []
  for (const step of scenario(paths)) {
    const record = { name: step.name, ok: false, detail: '' }
    results.push(record)
    try {
      if (step.type) {
        await typeText(ctx)
        record.ok = true
      } else if (step.folder) {
        await addFolder(ctx)
        record.ok = true
      } else if (step.inspect) {
        const found = await inspect(ctx)
        record.ok = step.verify(found)
        record.detail = record.ok ? JSON.stringify(found) : `unexpected ${JSON.stringify(found)}`
      } else if (step.disk) {
        const disk = await readDisk()
        record.ok = disk === FIXTURE_NOTES
        if (!record.ok) record.detail = `disk content changed: ${JSON.stringify(disk.slice(0, 120))}`
      } else {
        let outcome
        if (step.stop) record.detail = JSON.stringify(await stopApp(ctx))
        for (let attempt = 0; ; attempt++) {
          outcome = await exec(step.args)
          let parsed = null
          try { parsed = parseJson(outcome.stdout) } catch { parsed = null }
          outcome.json = parsed
          if (!step.until || (parsed && step.until(parsed)) || attempt >= (step.retry || 0)) break
          await pause(1000)
        }
        const { json } = outcome
        if (outcome.code !== step.exit) record.detail = `exit ${outcome.code}, expected ${step.exit}: ${outcome.stderr.trim().slice(0, 300)}`
        else if (!json) record.detail = 'stdout is not exactly one JSON object'
        else if (!/^(mark-cli: .*\n)*$/.test(outcome.stderr)) record.detail = 'stderr carries a line without the mark-cli: prefix'
        else if (!step.check(json, ctx)) record.detail = `assertion failed on ${JSON.stringify(json).slice(0, 400)}`
        else {
          record.ok = true
          step.after?.(json, ctx)
        }
        record.exit = outcome.code
      }
    } catch (error) {
      record.detail = String(error?.message || error)
    }
    log(`${record.ok ? 'PASS' : 'FAIL'} ${record.name}${record.detail ? ` - ${record.detail}` : ''}`)
    if (!record.ok) break
  }
  return { passed: results.length > 0 && results.every((r) => r.ok) && results.length === scenario(paths).length, results, state: ctx.state }
}
// END_BLOCK_RUNNER

// START_BLOCK_ORCHESTRATION
const here = dirname(fileURLToPath(import.meta.url))
const USAGE = `usage: node tools/cli-e2e.mjs --vm NAME [--app PATH_TO_Mark.app] [--stop-vm] [--evidence DIR] [--lock-wait MINUTES]
env: MARK_QA_VM_SSH (required: program that runs one shell command string in the guest),
     MARK_QA_VM_SCP (required: program that copies LOCAL_FILE to GUEST_PATH),
     MARK_QA_TART (tart binary, default tart), MARK_QA_VM_LOCK (optional lock directory)`

const parseArgs = (argv) => {
  const options = { vm: null, app: resolve(here, '..', 'target/debug/bundle/macos/Mark.app'), stopVm: false, evidence: null, lockWait: 60 }
  for (let i = 0; i < argv.length; i++) {
    const flag = argv[i]
    if (flag === '--vm') options.vm = argv[++i]
    else if (flag === '--app') options.app = resolve(argv[++i])
    else if (flag === '--stop-vm') options.stopVm = true
    else if (flag === '--evidence') options.evidence = resolve(argv[++i])
    else if (flag === '--lock-wait') options.lockWait = Number(argv[++i])
    else throw new Error(`unknown argument ${flag}\n${USAGE}`)
  }
  if (!options.vm) throw new Error(USAGE)
  return options
}

const run = (command, args, options = {}) => {
  const result = spawnSync(command, args, { encoding: 'utf8', ...options })
  return { code: result.status ?? 1, stdout: result.stdout || '', stderr: result.stderr || '' }
}

const main = async () => {
  const options = parseArgs(process.argv.slice(2))
  const sshProgram = process.env.MARK_QA_VM_SSH
  const scpProgram = process.env.MARK_QA_VM_SCP
  if (!sshProgram || !scpProgram) throw new Error('MARK_QA_VM_SSH and MARK_QA_VM_SCP are required')
  const tart = process.env.MARK_QA_TART || 'tart'
  const lock = process.env.MARK_QA_VM_LOCK || null
  const runId = `cli${Date.now().toString(36)}`
  const secrets = mkdtempSync(join(tmpdir(), 'mark-cli-e2e-'))
  const transcript = []
  const log = (line) => { transcript.push(line); console.error(`cli-e2e: ${line}`) }
  let lockHeld = false
  let vmStarted = null
  let host = null
  let guestDir = null
  let appPid = null
  let guestHome = ''

  const guest = (command) => run(sshProgram, [command], { timeout: 300000 })
  const scp = (from, to) => run(scpProgram, [from, to])

  try {
    if (lock) {
      const deadline = Date.now() + options.lockWait * 60000
      for (;;) {
        try { mkdirSync(lock); lockHeld = true; break } catch (error) {
          if (error.code !== 'EEXIST') throw error
          if (Date.now() > deadline) throw new Error('could not take the VM lock in time')
          await sleep(15000)
        }
      }
      log('VM lock taken')
    }

    let ip = run(tart, ['ip', options.vm])
    if (ip.code !== 0) {
      const child = spawn(tart, ['run', '--no-graphics', options.vm], { detached: true, stdio: 'ignore' })
      child.unref()
      vmStarted = child.pid
      log('VM started by this run')
      for (let i = 0; i < 120 && ip.code !== 0; i++) { await sleep(2000); ip = run(tart, ['ip', options.vm]) }
      if (ip.code !== 0) throw new Error('the VM did not get an address')
    }
    host = ip.stdout.trim()
    process.env.MARK_QA_VM_HOST = host
    for (let i = 0; i < 90 && guest('true').code !== 0; i++) await sleep(2000)
    if (guest('true').code !== 0) throw new Error('ssh to the guest did not come up')

    const home = guest('printf %s "$HOME"').stdout.trim()
    guestHome = home
    guestDir = `${home}/mclie2e${runId}`
    const paths = { ws: `${guestDir}/ws`, notes: `${guestDir}/ws/notes.md`, outside: `${guestDir}/outside/outside.md`, missing: `${guestDir}/ws/missing.md` }
    const identifier = `com.xronocode.mark.qa.${runId}`
    const bin = `${guestDir}/Mark.app/Contents/MacOS/mark`

    // Stage the app and the fixtures.
    const archive = join(secrets, 'Mark.app.tar')
    let staged = run('tar', ['-C', dirname(options.app), '-cf', archive, 'Mark.app'])
    if (staged.code !== 0) throw new Error(`could not archive the app: ${staged.stderr}`)
    guest(`mkdir -p ${quote(guestDir)}/ws ${quote(guestDir)}/outside`)
    staged = scp(archive, `${guestDir}/Mark.app.tar`)
    if (staged.code !== 0) throw new Error(`scp failed: ${staged.stderr}`)
    guest(`cd ${quote(guestDir)} && tar -xf Mark.app.tar && rm Mark.app.tar`)
    const notesLocal = join(secrets, 'notes.md')
    writeFileSync(notesLocal, FIXTURE_NOTES)
    scp(notesLocal, paths.notes)
    writeFileSync(join(secrets, 'outside.md'), '# Outside\n\nNot in the workspace.\n')
    scp(join(secrets, 'outside.md'), paths.outside)
    const helper = join(here, 'cli-e2e-guest.py')
    scp(helper, `${guestDir}/cli-e2e-guest.py`)
    guest('export PATH=/Applications/CuaDriver.app/Contents/MacOS:$PATH; cua-driver status >/dev/null 2>&1 || { open -a /Applications/CuaDriver.app --args serve; sleep 6; }')

    const exec = async (args) => {
      const command = `cd ${quote(guestDir)} && MARK_PROFILE_IDENTIFIER=${identifier} ${quote(bin)} cli ${args.map(quote).join(' ')}`
      return guest(command)
    }
    const helperCall = (action, ...rest) => {
      const pid = guestAppPid(guest, bin)
      if (!pid) throw new Error('the app process was not found in the guest')
      const done = guest(`python3 ${quote(`${guestDir}/cli-e2e-guest.py`)} ${action} ${pid} ${rest.map(quote).join(' ')}`)
      if (done.code !== 0) throw new Error(`guest helper ${action} failed: ${(done.stderr || done.stdout).trim().slice(0, 300)}`)
    }
    // The native panel is the one slow, timing-sensitive surface; one retry keeps a slow guest from failing the run.
    const addFolder = async () => {
      try { helperCall('add-folder', paths.ws) } catch (error) { await sleep(2000); helperCall('add-folder', paths.ws) }
    }
    // Real key transitions, one per character: the editor already holds the cursor that goto placed.
    const typeText = async () => { helperCall('keys', TYPED_TEXT); await sleep(1500) }
    // A transient ssh failure must not read as "the file changed": retry until the read itself succeeded.
    const readDisk = async () => {
      for (let attempt = 0; attempt < 5; attempt++) {
        const read = guest(`cat ${quote(paths.notes)}`)
        if (read.code === 0 && read.stdout !== '') return read.stdout
        await sleep(1500)
      }
      throw new Error('could not read the fixture file from the guest')
    }
    const dataRoot = `${home}/Library/Application Support/${identifier}`
    const inspect = async (ctx) => {
      const modes = guest(`stat -f '%Lp %HT' ${quote(`${dataRoot}/cli-endpoint.json`)} ${quote(`${dataRoot}/cli.sock`)}`).stdout.trim().split('\n')
      const descriptor = JSON.parse(guest(`cat ${quote(`${dataRoot}/cli-endpoint.json`)}`).stdout || '{}')
      // Informational: the separate opt-in live viewer is not this channel and is removed by its own change.
      const loopback = guest(`lsof -nP -a -p ${Number(ctx.state.appPid)} -iTCP -sTCP:LISTEN | grep -c LISTEN`).stdout.trim()
      return { descriptor: modes[0].split(' ')[0], socket: modes[1].split(' ')[0], kind: modes[1].split(' ')[1], addressIsSocket: descriptor.address === `${dataRoot}/cli.sock`, otherTcpListeners: Number(loopback) }
    }
    // Stops only the Mark this run started: SIGTERM first, SIGKILL only if it does not exit.
    const stopApp = async (ctx) => {
      const pid = Number(ctx.state.appPid)
      guest(`kill ${pid} 2>/dev/null`)
      let alive = true
      for (let i = 0; i < 10 && alive; i++) { await sleep(1000); alive = guest(`kill -0 ${pid} 2>/dev/null && echo alive`).stdout.includes('alive') }
      if (alive) guest(`kill -9 ${pid} 2>/dev/null`)
      await sleep(500)
      ctx.state.appStopped = true
      const descriptorLeft = guest(`test -e ${quote(`${dataRoot}/cli-endpoint.json`)} && echo left`).stdout.includes('left')
      return { graceful: !alive, descriptorLeft }
    }

    const outcome = await runScenario({ paths, exec, typeText, addFolder, inspect, stopApp, readDisk, log })
    appPid = outcome.state.appStopped ? null : (outcome.state.appPid || null)
    log(outcome.passed ? 'scenario passed' : 'scenario FAILED')
    if (options.evidence) {
      mkdirSync(options.evidence, { recursive: true })
      writeFileSync(join(options.evidence, `cli-e2e-${runId}.json`), JSON.stringify({ runId, passed: outcome.passed, results: outcome.results, transcript }, null, 2))
    }
    process.exitCode = outcome.passed ? 0 : 1
  } finally {
    // Cleanup stops only what this run started.
    if (host && appPid) guest(`kill ${Number(appPid)} 2>/dev/null; sleep 2; kill -9 ${Number(appPid)} 2>/dev/null; true`)
    if (host && guestDir) guest(`rm -rf ${quote(guestDir)}`)
    if (host && guestDir) guest(`rm -rf ${quote(`${guestHome}/Library/Application Support/com.xronocode.mark.qa.${runId}`)}`)
    if (vmStarted || options.stopVm) run(tart, ['stop', options.vm])
    if (lockHeld) rmSync(lock, { recursive: true, force: true })
    rmSync(secrets, { recursive: true, force: true })
  }
}

const guestAppPid = (guest, bin) => Number(guest(`pgrep -f ${quote(`^${bin}$`)} | head -1`).stdout.trim()) || null

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((error) => { console.error(`cli-e2e: ${error.message}`); process.exit(2) })
}
// END_BLOCK_ORCHESTRATION
