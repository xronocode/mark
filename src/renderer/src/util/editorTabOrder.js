// FILE: src/renderer/src/util/editorTabOrder.js
// START_MODULE_CONTRACT
//   PURPOSE: Project editor tab order and calculate group-local moves and close successors.
//   SCOPE: Stable grouping by authoritative pathname membership and tab ID order.
//   DEPENDS: Exact-path pin membership supplied by the caller.
//   LINKS: M-011, V-M-011, C-EDITOR-TAB-STRIP-DEFAULT T-010, ORD-01 and DRAG-01.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   projectEditorTabs - group pinned tab objects before ordinary tab objects.
//   moveTabWithinGroup - reorder only canonical slots belonging to the source group.
//   findCloseSuccessor - select the next then previous survivor in the pre-close display.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   LAST_CHANGE: 2026-12-03 C-EDITOR-TAB-STRIP-DEFAULT: define group-preserving order operations.
// END_CHANGE_SUMMARY

export function projectEditorTabs(tabs, isPinned) {
  const pinned = []
  const ordinary = []
  for (const tab of tabs) {
    const group = isPinned(tab.pathname) ? pinned : ordinary
    group.push(tab)
  }
  return pinned.concat(ordinary)
}

export function moveTabWithinGroup(tabs, isPinned, { sourceId, destinationId, position }) {
  if (sourceId === destinationId || (position !== 'before' && position !== 'after')) return tabs

  const source = tabs.find(({ id }) => id === sourceId)
  if (!source) return tabs

  const sourcePinned = isPinned(source.pathname)
  const slots = []
  const group = []
  tabs.forEach((tab, index) => {
    if (isPinned(tab.pathname) === sourcePinned) {
      slots.push(index)
      group.push(tab)
    }
  })

  const destinationIndex = group.findIndex(({ id }) => id === destinationId)
  if (destinationIndex === -1) return tabs

  const sourceIndex = group.indexOf(source)
  const indexAfterRemoval = sourceIndex < destinationIndex ? destinationIndex - 1 : destinationIndex
  const insertionIndex = position === 'after' ? indexAfterRemoval + 1 : indexAfterRemoval
  if (insertionIndex === sourceIndex) return tabs

  group.splice(sourceIndex, 1)
  group.splice(insertionIndex, 0, source)
  const reordered = tabs.slice()
  slots.forEach((slot, index) => {
    reordered[slot] = group[index]
  })
  return reordered
}

export function findCloseSuccessor(displayed, activeId, removedIds) {
  const activeIndex = displayed.findIndex(({ id }) => id === activeId)
  if (activeIndex === -1) return undefined

  for (let i = activeIndex + 1; i < displayed.length; i++) {
    if (!removedIds.has(displayed[i].id)) return displayed[i]
  }
  for (let i = activeIndex - 1; i >= 0; i--) {
    if (!removedIds.has(displayed[i].id)) return displayed[i]
  }
  return undefined
}
