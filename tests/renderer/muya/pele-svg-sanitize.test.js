// FILE: tests/renderer/muya/pele-svg-sanitize.test.js
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Pin C-SEC-HYGIENE-V293 R-1 (sec F-004): pele SVG is sanitized before the cache write and the innerHTML insert. Hostile SVG through the real insert path leaves nothing active; real pele output of every supported diagram type keeps its tags, text and ids (characterization that decides the sanitizer profile: plain SVG profile plus role/rel, no foreignObject).
//   SCOPE: sanitizePeleSvg and createPelePipeline insertion; the real pele engine for the characterization cases.
//   DEPENDS: src/muya/lib/parser/render/pelePipeline.js, pele, Vitest + jsdom.
//   LINKS: .grace/changes/archive/C-SEC-HYGIENE-V293 AC-01, T-001, T-002; .grace/verification/runtime.xml V-M-012.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   DIAGRAMS - one minimal source per supported pele diagram type (22 mermaid types).
//   HOSTILE - hostile SVG strings, one per vector in AC-01.
//   PROBES - lowercase tag names that must not survive sanitization.
//   tagsAndText - element tag set and text of an SVG string, for before/after comparison.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   LAST_CHANGE: v1.0.0 - 2026-12-17 C-SEC-HYGIENE-V293 T-001/T-002: first version.
// END_CHANGE_SUMMARY

import { afterEach, describe, expect, it, vi } from 'vitest'
import { detectType, render } from 'pele'
import { createPelePipeline, sanitizePeleSvg } from 'muya/lib/parser/render/pelePipeline'

vi.mock('muya/lib/parser/render/renderBlock/expandNeed', () => ({
  updateFigureExpandNeed: vi.fn(),
  syncExpandNeed: vi.fn(),
  releaseExpandNeedObservations: vi.fn(),
  diagramNeedRule: vi.fn(() => false),
  tableNeedRule: vi.fn(() => false),
  figureNeedsExpand: vi.fn(() => false)
}))

const DIAGRAMS = {
  flowchart: 'flowchart LR\n A[Alpha] --> B{Beta}\n B -->|yes| C((C))\n click A "https://example.com" "tip"',
  sequenceDiagram: 'sequenceDiagram\n participant A\n A->>B: Hi\n Note over A,B: n',
  classDiagram: 'classDiagram\n class A{+x int}\n A <|-- B',
  'stateDiagram-v2': 'stateDiagram-v2\n [*] --> S\n S --> [*]',
  erDiagram: 'erDiagram\n A ||--o{ B : has',
  gantt: 'gantt\n title T\n dateFormat YYYY-MM-DD\n section S\n T1 :a1, 2024-01-01, 3d',
  timeline: 'timeline\n title T\n 2020 : a\n 2021 : b',
  gitGraph: 'gitGraph\n commit\n branch x\n commit\n checkout main\n merge x',
  mindmap: 'mindmap\n root((R))\n  A\n  B',
  journey: 'journey\n title J\n section S\n Task: 5: Me',
  quadrantChart: 'quadrantChart\n title Q\n x-axis L --> H\n y-axis L --> H\n A: [0.3, 0.6]',
  pie: 'pie\n"One": 1\n"Two": 2',
  'xychart-beta': 'xychart-beta\n x-axis [a,b]\n bar [1,2]',
  'sankey-beta': 'sankey-beta\nA,B,10',
  'block-beta': 'block-beta\n columns 2\n a b',
  'packet-beta': 'packet-beta\n 0-15: "Source"',
  kanban: 'kanban\n  todo[To do]\n    a[Card one]',
  'architecture-beta': 'architecture-beta\n group g(cloud)[G]\n service s(server)[S] in g',
  'radar-beta': 'radar-beta\n axis a,b,c\n curve x{1,2,3}',
  'treemap-beta': 'treemap-beta\n"A"\n "B": 3',
  requirementDiagram: 'requirementDiagram\n requirement r {\n id: 1\n text: t\n risk: low\n verifymethod: test\n }',
  C4Context: 'C4Context\n Person(a, "A")\n System(b, "B")\n Rel(a, b, "uses")'
}

const HOSTILE = {
  script: '<svg viewBox="0 0 10 10"><script>window.__pwn = 1</script><rect width="5" height="5"/></svg>',
  onload: '<svg viewBox="0 0 10 10" onload="window.__pwn = 1"><rect width="5" height="5" onclick="window.__pwn = 1"/></svg>',
  jsHref: '<svg viewBox="0 0 10 10"><a href="javascript:window.__pwn=1"><text x="1" y="5">x</text></a></svg>',
  externalImage: '<svg viewBox="0 0 10 10"><image href="https://evil.example/a.png" width="5" height="5"/></svg>',
  externalUse: '<svg viewBox="0 0 10 10"><use href="https://evil.example/s.svg#x"/><rect width="5" height="5"/></svg>',
  foreignObject: '<svg viewBox="0 0 10 10"><foreignObject width="9" height="9"><iframe src="https://evil.example"></iframe><form action="https://evil.example"><input></form></foreignObject></svg>',
  styleElement: '<svg viewBox="0 0 10 10"><style>@import url(https://evil.example/x.css); rect{fill:url(https://evil.example/p)}</style><rect width="5" height="5"/></svg>',
  styleAttribute: '<svg viewBox="0 0 10 10"><rect width="5" height="5" style="fill:url(https://evil.example/p)"/></svg>',
  presentationUrl: '<svg viewBox="0 0 10 10"><rect width="5" height="5" fill="url(https://evil.example/p)" filter="url(//evil.example/f)"/></svg>'
}

const PROBES = ['script', 'iframe', 'form', 'input', 'foreignobject', 'image', 'use', 'style']

const tagsAndText = (svg) => {
  const holder = document.createElement('div')
  holder.innerHTML = svg
  const tags = new Set()
  holder.querySelectorAll('*').forEach(el => tags.add(el.tagName.toLowerCase()))
  return { tags, text: holder.textContent }
}

afterEach(() => {
  delete window.__pwn
  document.body.innerHTML = ''
})

describe('sanitizePeleSvg: hostile SVG leaves nothing active', () => {
  for (const [name, svg] of Object.entries(HOSTILE)) {
    it(`strips the ${name} vector`, () => {
      const out = sanitizePeleSvg(svg)
      const holder = document.createElement('div')
      holder.innerHTML = out
      for (const tag of PROBES) expect(holder.querySelector(tag), tag).toBeNull()
      for (const el of holder.querySelectorAll('*')) {
        for (const attr of el.attributes) {
          expect(attr.name, `${el.tagName} ${attr.name}`).not.toMatch(/^on/i)
          expect(attr.value, `${el.tagName} ${attr.name}`).not.toMatch(/javascript:|evil\.example/i)
        }
      }
      expect(out).not.toMatch(/evil\.example/)
    })
  }

  it('keeps same-document fragment references', () => {
    const out = sanitizePeleSvg('<svg viewBox="0 0 10 10"><defs><linearGradient id="g1"><stop offset="0" stop-color="red"/></linearGradient></defs><rect width="5" height="5" fill="url(#g1)" style="fill:url(#g1)"/></svg>')
    expect(out).toContain('fill="url(#g1)"')
    expect(out).toContain('style="fill:url(#g1)"')
    expect(out).toContain('id="g1"')
  })

  it('returns an empty string for non-string input', () => {
    expect(sanitizePeleSvg(undefined)).toBe('')
    expect(sanitizePeleSvg('')).toBe('')
  })

  it('keeps flowchart links (a href https) and the role attribute', () => {
    const out = sanitizePeleSvg('<svg role="img" viewBox="0 0 1 1"><a href="https://example.com" rel="noopener"><text>t</text></a></svg>')
    expect(out).toContain('href="https://example.com"')
    expect(out).toContain('role="img"')
    expect(out).toContain('rel="noopener"')
  })
})

describe('sanitizePeleSvg: real pele output of every supported type is preserved', () => {
  for (const [type, source] of Object.entries(DIAGRAMS)) {
    it(`${type}: same tags and text, no reference to an external resource`, () => {
      expect(detectType(source)).toBeTruthy()
      const raw = render(source, { idPrefix: `san-${type}` }).svg
      const clean = sanitizePeleSvg(raw)
      const before = tagsAndText(raw)
      const after = tagsAndText(clean)
      expect([...after.tags].sort()).toEqual([...before.tags].sort())
      expect(after.text).toBe(before.text)
      expect(after.tags.has('foreignobject')).toBe(false)
      expect(clean.startsWith('<svg')).toBe(true)
    })
  }
})

describe('createPelePipeline inserts only the sanitized SVG', () => {
  it('hostile renderer output never reaches the DOM or the cache', async () => {
    const hostile = '<svg viewBox="0 0 700 200" width="700" height="200" onload="window.__pwn = 1"><script>window.__pwn = 1</script><g class="node"/><image href="https://evil.example/a.png"/></svg>'
    const fake = {
      detectType: () => 'flowchart',
      render: () => ({ svg: hostile, width: 700, height: 200, links: [], type: 'flowchart' })
    }
    const target = document.createElement('div')
    target.id = 'hostile'
    document.body.appendChild(target)
    const pipeline = createPelePipeline({ loadRenderer: async () => fake, getThemeTokens: () => ({ font: 'serif' }) })
    await pipeline.render([['#hostile', { code: 'flowchart LR\nA-->B', functionType: 'mermaid' }]])
    expect(target.querySelector('svg')).not.toBeNull()
    expect(target.querySelector('script')).toBeNull()
    expect(target.querySelector('image')).toBeNull()
    expect(target.innerHTML).not.toMatch(/onload|evil\.example/)
    expect(target.querySelector('.node')).not.toBeNull()
    // The cached copy is the sanitized one: a second insert (cache hit) stays clean.
    await pipeline.render([['#hostile', { code: 'flowchart LR\nA-->B', functionType: 'mermaid' }]])
    expect(target.innerHTML).not.toMatch(/onload|evil\.example|<script/)
    pipeline.destroy()
  })
})
