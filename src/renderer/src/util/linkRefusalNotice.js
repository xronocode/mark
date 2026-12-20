// FILE: src/renderer/src/util/linkRefusalNotice.js
// VERSION: 1.1.0
// START_MODULE_CONTRACT
//   PURPOSE: Turn a refused or missing local link target into one localized notice with an optional reveal action, so following a link is never silent.
//   SCOPE: Parse the native LINK_REFUSAL rejection, pick the missing or refused message, and attach a platform-labeled reveal action only when the native side supplied an in-folder path. It never opens a target and never changes link policy. No store or window imports; effects are injected.
//   DEPENDS: injected notify, t, reveal and platform flags.
//   LINKS: .grace/changes/active/C-LINK-REFUSAL-NOTICE; src-tauri/src/m_v1_compat.rs classify_link_refusal; store/editor.js FORMAT_LINK_CLICK.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   parseLinkRefusal - the structured refusal inside a native rejection, or null for any other failure.
//   noticeLinkRefusal - show the notice for a parsed refusal; returns true when it spoke.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-12-20 v1.1.0 C-LINK-REFUSAL-NOTICE T-003: a refused notice mentions
//     the file manager only when it carries the reveal action (refusedRevealBody);
//     without one it uses refusedBody, which makes no such promise.
//   - 2026-12-16 v1.0.0 C-LINK-REFUSAL-NOTICE: created.
// END_CHANGE_SUMMARY

const PREFIX = 'LINK_REFUSAL:'

// START_BLOCK_PARSE_LINK_REFUSAL
export const parseLinkRefusal = (error) => {
  const text = String((error && error.message) || error || '')
  const at = text.indexOf(PREFIX)
  if (at < 0) return null
  try {
    const parsed = JSON.parse(text.slice(at + PREFIX.length))
    if (parsed && (parsed.kind === 'missing' || parsed.kind === 'refused')) {
      return { kind: parsed.kind, reveal: typeof parsed.reveal === 'string' ? parsed.reveal : null }
    }
  } catch {
    /* an unreadable payload is treated as any other failure */
  }
  return null
}
// END_BLOCK_PARSE_LINK_REFUSAL

// START_BLOCK_NOTICE_LINK_REFUSAL
export const noticeLinkRefusal = ({ error, href, notify, t, reveal, isOsx, isWindows }) => {
  const refusal = parseLinkRefusal(error)
  if (!refusal) return false
  const name = String(href || '').split(/[\\/]/).filter(Boolean).pop() || String(href || '')
  const missing = refusal.kind === 'missing'
  const actions = []
  if (refusal.reveal) {
    const label = isOsx ? 'recent.showInFinder' : isWindows ? 'recent.showInExplorer' : 'recent.showInFolder'
    actions.push({ label: t(label), handler: () => reveal(refusal.reveal) })
  }
  notify({
    type: 'warning',
    source: 'file',
    title: t(missing ? 'linkRefusal.missingTitle' : 'linkRefusal.refusedTitle'),
    message: t(
      missing
        ? 'linkRefusal.missingBody'
        : actions.length
          ? 'linkRefusal.refusedRevealBody'
          : 'linkRefusal.refusedBody',
      { name }
    ),
    actions,
    dedupKey: 'link-refusal:' + refusal.kind + ':' + href
  })
  return true
}
// END_BLOCK_NOTICE_LINK_REFUSAL
