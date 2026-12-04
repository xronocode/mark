import { describe, expect, it } from 'vitest'
import {
  findCloseSuccessor,
  moveTabWithinGroup,
  projectEditorTabs
} from '../../../src/renderer/src/util/editorTabOrder'

const a = { id: 'a', pathname: '/a/same.md' }
const b = { id: 'b', pathname: '/b/same.md' }
const c = { id: 'c', pathname: '/c/file.md' }
const untitled = { id: 'untitled', pathname: '' }
const unsupported = { id: 'unsupported', pathname: '/file.txt' }
const canonical = Object.freeze([b, a, untitled, c, unsupported])
const isPinned = (path) => path === a.pathname || path === c.pathname

describe('editor display order', () => {
  it('groups exact paths on the left and preserves canonical order and identity', () => {
    const display = projectEditorTabs(canonical, isPinned)
    expect(display).toEqual([a, c, b, untitled, unsupported])
    expect(display[0]).toBe(a)
    expect(display[2]).toBe(b)
    expect(canonical).toEqual([b, a, untitled, c, unsupported])
  })

  it('preserves order for empty, one, all and no pinned tabs', () => {
    expect(projectEditorTabs([], isPinned)).toEqual([])
    expect(projectEditorTabs([a], isPinned)).toEqual([a])
    expect(projectEditorTabs([c, a], isPinned)).toEqual([c, a])
    expect(projectEditorTabs([untitled, b], isPinned)).toEqual([untitled, b])
  })

  it('reprojects on membership changes without copying tabs or editing canonical order', () => {
    const paths = new Set([a.pathname, c.pathname])
    const contains = (path) => paths.has(path)
    expect(projectEditorTabs(canonical, contains)).toEqual([a, c, b, untitled, unsupported])
    paths.delete(a.pathname)
    paths.add(b.pathname)
    const display = projectEditorTabs(canonical, contains)
    expect(display).toEqual([b, c, a, untitled, unsupported])
    expect(display[2]).toBe(a)
    expect(canonical).toEqual([b, a, untitled, c, unsupported])
  })
})

describe('tab reorder', () => {
  it.each([
    ['a', 'c', 'after', [b, c, untitled, a, unsupported]],
    ['c', 'a', 'before', [b, c, untitled, a, unsupported]],
    ['unsupported', 'b', 'before', [unsupported, a, b, c, untitled]],
    ['b', 'unsupported', 'after', [untitled, a, unsupported, c, b]],
    ['untitled', 'unsupported', 'after', [b, a, unsupported, c, untitled]]
  ])('moves %s relative to %s (%s) using only slots in its own group', (sourceId, destinationId, position, expected) => {
    expect(moveTabWithinGroup(canonical, isPinned, { sourceId, destinationId, position })).toEqual(expected)
    expect(canonical).toEqual([b, a, untitled, c, unsupported])
  })

  it.each([
    ['a', 'untitled', 'after'],
    ['missing', 'a', 'before'],
    ['a', 'missing', 'before'],
    ['a', 'a', 'after'],
    ['a', 'c', 'before'],
    ['c', 'a', 'after'],
    ['a', 'c', 'unknown']
  ])('preserves canonical identity for invalid or redundant %s → %s (%s)', (sourceId, destinationId, position) => {
    expect(moveTabWithinGroup(canonical, isPinned, { sourceId, destinationId, position })).toBe(canonical)
  })
})

describe('tab selection after close', () => {
  const display = projectEditorTabs(canonical, isPinned)

  it('uses the next surviving tab in the pre-close display order', () => {
    expect(findCloseSuccessor(display, a.id, new Set([a.id, c.id]))).toBe(b)
  })

  it('falls back to the preceding surviving tab', () => {
    expect(findCloseSuccessor(display, untitled.id, new Set([untitled.id, unsupported.id, b.id]))).toBe(c)
  })

  it('returns no successor when all close or the previous active tab is unknown', () => {
    expect(findCloseSuccessor(display, a.id, new Set(display.map(({ id }) => id)))).toBeUndefined()
    expect(findCloseSuccessor(display, 'missing', new Set())).toBeUndefined()
  })
})
