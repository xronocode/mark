// FILE: tests/renderer/muya/load-image-async.test.js
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: Pin the C-LOCAL-IMAGE-FAIL-STATE outcome of muya loadImageAsync for local file:// images — a refused read through window.__markImageLoader ends in the failed state instead of a file:// fallback that leaves the block loading forever; a served read still shows the image.
//   SCOPE: src/muya/lib/parser/render/renderInlines/loadImageAsync.js against jsdom with a stubbed __markImageLoader.
//   DEPENDS: vitest + jsdom; muya/lib/parser/render/renderInlines/loadImageAsync; muya/lib/config CLASS_OR_ID.
//   LINKS: .grace/changes/active/C-LOCAL-IMAGE-FAIL-STATE; .grace/verification/runtime.xml V-M-012.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   SRC - the local file:// image source under test.
//   makeRenderer - the this-context loadImageAsync reads (loadImageMap, urlMap).
//   mountInlineImage - the inline image wrapper markup muya renders for an id.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   LAST_CHANGE: v1.0.0 - 2026-12-15 C-LOCAL-IMAGE-FAIL-STATE: first version.
// END_CHANGE_SUMMARY

import { afterEach, describe, expect, it, vi } from 'vitest'
import loadImageAsync from '../../../src/muya/lib/parser/render/renderInlines/loadImageAsync'
import { CLASS_OR_ID } from '../../../src/muya/lib/config'

const SRC = 'file:///docs/step3/evidence/shade/phrase-1040.png'

const makeRenderer = () => ({ loadImageMap: new Map(), urlMap: new Map() })

const mountInlineImage = (id) => {
  const wrapper = document.createElement('span')
  wrapper.id = id
  wrapper.className = `ag-inline-image ${CLASS_OR_ID.AG_IMAGE_LOADING}`
  const container = document.createElement('span')
  container.className = 'ag-image-container'
  wrapper.appendChild(container)
  document.body.appendChild(wrapper)
  return wrapper
}

afterEach(() => {
  delete window.__markImageLoader
  document.body.innerHTML = ''
  vi.restoreAllMocks()
})

describe('loadImageAsync local images', () => {
  it('ends a refused local read in the failed state with no file:// request', async () => {
    window.__markImageLoader = vi.fn(() => Promise.reject(new Error('MT_FS_PATH_DENIED')))
    const renderer = makeRenderer()
    const { id } = loadImageAsync.call(renderer, { src: SRC }, {})
    const wrapper = mountInlineImage(id)

    await vi.waitFor(() => expect(renderer.loadImageMap.get(SRC)?.isSuccess).toBe(false))

    expect(window.__markImageLoader).toHaveBeenCalledWith('/docs/step3/evidence/shade/phrase-1040.png')
    expect(wrapper.classList.contains(CLASS_OR_ID.AG_IMAGE_LOADING)).toBe(false)
    expect(wrapper.classList.contains(CLASS_OR_ID.AG_IMAGE_FAIL)).toBe(true)
    expect(wrapper.querySelector('img')).toBeNull()
  })

  it('points the image at the served blob URL when the read succeeds', async () => {
    window.__markImageLoader = vi.fn(() => Promise.resolve('blob:mark/served'))
    const renderer = makeRenderer()
    loadImageAsync.call(renderer, { src: SRC }, {})

    await vi.waitFor(() => expect(renderer.loadImageMap.get(SRC)?.domsrc).toBe('blob:mark/served'))
  })
})
