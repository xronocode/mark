// FILE: tests/tools/cli-e2e.test.mjs
// START_MODULE_CONTRACT
//   PURPOSE: Pin the scenario table and runner of tools/cli-e2e.mjs against an in-memory fake of
//            `mark cli`, so the assertions the VM run relies on are themselves tested.
//   SCOPE: parseJson, quote, scenario and runScenario. The VM orchestration is not exercised here;
//          it needs the tart guest and is evidence-only.
//   DEPENDS: tools/cli-e2e.mjs
//   LINKS: .grace/changes/archive/C-AGENT-CLI/plan.xml T-070; V-M-046.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   paths - fixture paths
//   out - success stdout of a fake command
//   err - failure stdout and stderr of a fake command
//   fakeApp - in-memory stand-in for a running Mark behind mark cli
// END_MODULE_MAP
import { describe, expect, it } from 'vitest'
import { FIXTURE_LINES, FIXTURE_NOTES, TYPED_TEXT, parseJson, quote, runScenario, scenario } from '../../tools/cli-e2e.mjs'

const paths = { ws: '/g/ws', notes: '/g/ws/notes.md', outside: '/g/outside/outside.md', missing: '/g/ws/missing.md' }

const out = (json, code = 0, stderr = '') => ({ code, stdout: `${JSON.stringify(json)}\n`, stderr })
const err = (command, code, name, exit) => out({ schema: 1, ok: false, command, error: { code: name, message: 'm', hint: '' } }, exit, 'mark-cli: error: m\n')

const fakeApp = (mutate = {}) => {
  const state = { running: false, docs: [], cursor: 1, typed: false }
  const doc = (path) => ({ documentId: `d${state.docs.indexOf(path) + 1}`, path })
  const exec = async (args) => {
    const [command, ...rest] = args
    if (command === 'status' && rest.includes('--no-launch') && !state.running) return err('status', 3, 'unavailable', 3)
    state.running = true
    if (command === 'hello') return rest.includes('--protocol') ? err('hello', 6, 'protocol_mismatch', 6) : out({ schema: 1, ok: true, command: 'hello', result: { protocol: 1, edition: 'desktop', pid: 4242 } })
    if (command === 'status') return out({ schema: 1, ok: true, command, result: { windows: [{ windowId: 'main', ready: true, default: true }], defaultWindowId: 'main' } })
    if (command === 'workspaces') return out({ schema: 1, ok: true, command, windowId: 'main', result: { roots: [{ path: paths.ws, name: 'ws', exists: true }] } })
    if (command === 'open') {
      const path = rest[0]
      if (path === paths.missing) return err('open', 5, 'not_found', 5)
      const created = !state.docs.includes(path)
      if (created) state.docs.push(path)
      const line = rest.includes('--heading') ? FIXTURE_LINES.beta : Number(rest[rest.indexOf('--line') + 1] || 1)
      state.cursor = line
      const result = { ...doc(path), path, created, cursor: { line, column: 1 }, ...(rest.includes('--heading') ? { heading: { text: 'Beta Section', slug: 'beta-section' } } : {}) }
      return out({ schema: 1, ok: true, command, windowId: 'main', result })
    }
    if (command === 'docs') {
      if (rest.includes('--window')) return err('docs', 8, 'window_not_found', 8)
      return out({ schema: 1, ok: true, command, result: { windows: [{ windowId: 'main', documents: state.docs.map((p, i) => ({ ...doc(p), active: i === state.docs.indexOf(paths.notes) && true, dirty: state.typed })) }] } })
    }
    if (command === 'goto') {
      if (rest.includes('999') || rest.includes('No Such Heading')) return err('goto', 5, 'not_found', 5)
      state.cursor = FIXTURE_LINES.gamma
      return out({ schema: 1, ok: true, command, windowId: 'main', result: { documentId: 'd1', cursor: { line: state.cursor, column: 1 }, heading: { text: 'Gamma' } } })
    }
    if (command === 'active') {
      const document = { ...doc(paths.notes), cursor: { line: state.cursor, column: 1 }, dirty: state.typed, diskDiffers: state.typed, bufferHash: state.typed ? 'a' : 'b', diskHash: 'b' }
      if (rest.includes('--text')) { document.text = FIXTURE_NOTES + (state.typed ? TYPED_TEXT : ''); document.truncated = false }
      if (!state.typed) document.bufferHash = document.diskHash
      return out({ schema: 1, ok: true, command, windowId: 'main', result: { document } })
    }
    throw new Error(`unexpected ${args.join(' ')}`)
  }
  return { state, exec: mutate.exec ? (args) => mutate.exec(args, exec) : exec }
}

describe('cli-e2e scenario', () => {
  it('passes against a faithful fake and types exactly once, before the dirty assertions', async () => {
    const app = fakeApp()
    let typed = 0
    let folders = 0
    const outcome = await runScenario({ paths, exec: app.exec, typeText: async () => { typed++; app.state.typed = true }, addFolder: async () => { folders++ }, stopApp: async () => { app.state.running = false; return { graceful: true } }, readDisk: async () => FIXTURE_NOTES, pause: async () => {} })
    expect(outcome.results.filter((r) => !r.ok)).toEqual([])
    expect(outcome.passed).toBe(true)
    expect(typed).toBe(1)
    expect(folders).toBe(1)
    expect(outcome.state.appPid).toBe(4242)
    expect(outcome.results.length).toBe(scenario(paths).length)
  })

  it('stops at the first failing step and reports why', async () => {
    const app = fakeApp({ exec: async (args, base) => (args[0] === 'goto' && args.includes('--heading') && args.includes('Gamma') ? out({ schema: 1, ok: true, command: 'goto', result: { cursor: { line: 99 } } }) : base(args)) })
    const outcome = await runScenario({ paths, exec: app.exec, typeText: async () => {}, stopApp: async () => { app.state.running = false }, readDisk: async () => FIXTURE_NOTES, pause: async () => {} })
    expect(outcome.passed).toBe(false)
    const failed = outcome.results.at(-1)
    expect(failed.ok).toBe(false)
    expect(failed.name).toContain('goto --heading')
    expect(failed.detail).toContain('assertion failed')
  })

  it('rejects stdout that is not exactly one JSON object and stderr without the prefix', async () => {
    const noisy = fakeApp({ exec: async (args, base) => { const r = await base(args); return args[0] === 'hello' && !args.includes('--protocol') ? { ...r, stdout: `${r.stdout}${r.stdout}` } : r } })
    expect((await runScenario({ paths, exec: noisy.exec, typeText: async () => {}, readDisk: async () => '', pause: async () => {} })).results.at(-1).detail).toContain('not exactly one JSON')
    const chatty = fakeApp({ exec: async (args, base) => { const r = await base(args); return args[0] === 'hello' && !args.includes('--protocol') ? { ...r, stderr: 'BLOCK_BOOT something\n' } : r } })
    expect((await runScenario({ paths, exec: chatty.exec, typeText: async () => {}, readDisk: async () => '', pause: async () => {} })).results.at(-1).detail).toContain('mark-cli:')
  })

  it('fails when the file on disk changed', async () => {
    const app = fakeApp()
    const outcome = await runScenario({ paths, exec: app.exec, typeText: async () => { app.state.typed = true }, readDisk: async () => `${FIXTURE_NOTES}x`, pause: async () => {} })
    expect(outcome.passed).toBe(false)
    expect(outcome.results.at(-1).detail).toContain('disk content changed')
  })

  it('fails when the channel is group-readable, not a socket, or not what the descriptor names', async () => {
    for (const found of [{ descriptor: '644', socket: '600', kind: 'Socket', addressIsSocket: true }, { descriptor: '600', socket: '666', kind: 'Socket', addressIsSocket: true }, { descriptor: '600', socket: '600', kind: 'Regular File', addressIsSocket: true }, { descriptor: '600', socket: '600', kind: 'Socket', addressIsSocket: false }]) {
      const app = fakeApp()
      const outcome = await runScenario({ paths, exec: app.exec, typeText: async () => {}, inspect: async () => found, readDisk: async () => '', pause: async () => {} })
      expect(outcome.passed).toBe(false)
      expect(outcome.results.at(-1).name).toContain('owner-only')
    }
  })

  it('retries a step until its condition holds', async () => {
    let calls = 0
    const app = fakeApp({ exec: async (args, base) => (args[0] === 'status' && !args.includes('--no-launch') && ++calls < 3 ? out({ schema: 1, ok: true, command: 'status', result: { windows: [], defaultWindowId: null } }) : base(args)) })
    const outcome = await runScenario({ paths, exec: app.exec, typeText: async () => { app.state.typed = true }, stopApp: async () => { app.state.running = false }, readDisk: async () => FIXTURE_NOTES, pause: async () => {} })
    expect(outcome.passed).toBe(true)
    expect(calls).toBe(3)
  })
})

describe('helpers', () => {
  it('quotes for a POSIX shell and parses one JSON line', () => {
    expect(quote("it's")).toBe(`'it'\\''s'`)
    expect(parseJson('{"a":1}\n')).toEqual({ a: 1 })
    expect(() => parseJson('{"a":1}\n{"b":2}\n')).toThrow()
  })
})
