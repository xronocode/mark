// FILE: src/renderer/src/util/editorTabVisibility.js
// START_MODULE_CONTRACT
//   PURPOSE: Determine committed tab visibility and when it can render.
//   SCOPE: Canonical boolean preference, default, editor readiness and live document count.
//   DEPENDS: None.
//   LINKS: M-011, V-M-011, C-EDITOR-TAB-STRIP-DEFAULT T-010 and VIS-01.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   resolveTabBarPreference - resolve the persisted canonical value.
//   showEditorTabStrip - determine whether to render the strip for this editor frame.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   LAST_CHANGE: 2026-12-03 C-EDITOR-TAB-STRIP-DEFAULT: define default-on strip visibility.
// END_CHANGE_SUMMARY

export function resolveTabBarPreference(stored) {
  return typeof stored === 'boolean' ? stored : true
}

export function showEditorTabStrip({ ready, documents, preference }) {
  return ready && documents > 0 && preference
}
