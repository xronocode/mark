import { describe, expect, it } from 'vitest'
import {
  resolveTabBarPreference,
  showEditorTabStrip
} from '../../../src/renderer/src/util/editorTabVisibility'

describe('tab strip visibility', () => {
  it.each([
    [undefined, true],
    [null, true],
    ['false', true],
    [0, true],
    [{}, true],
    [true, true],
    [false, false]
  ])('resolves stored canonical value %j to %j', (stored, expected) => {
    expect(resolveTabBarPreference(stored)).toBe(expected)
  })

  const visibilityCases = [false, true].flatMap((ready) =>
    [0, 1, 3].flatMap((documents) =>
      [false, true].map((preference) => ({
        ready, documents, preference, expected: ready && documents > 0 && preference
      }))
    )
  )

  it.each(visibilityCases)('settled=$ready, documents=$documents, choice=$preference', (scenario) => {
    expect(showEditorTabStrip(scenario)).toBe(scenario.expected)
  })
})
