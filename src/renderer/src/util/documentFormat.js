// FILE: src/renderer/src/util/documentFormat.js
// START_MODULE_CONTRACT
//   PURPOSE: Capture and compare the complete immutable document byte policy.
//   SCOPE: Exact supported UI codec, BOM, EOL and final-newline validation; the m014 encode mirror (serializedSavedText) over the saved snapshot for FIX-024 echo comparison; saved-checkpoint stability across reload reads.
//   DEPENDS: common/encoding capability catalog.
//   LINKS: M-011, M-014; C-METADATA-SAVE-SAFETY T-001/T-002.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   captureDocumentFormat - defensive immutable policy from tab fields or a wire value.
//   sameDocumentFormat - compare complete valid policies, refusing incomplete values.
//   recomputeDocumentSaved - reconcile text/format checkpoints and explicit retry.
//   captureSavedCheckpoint - capture saved text and format identity and return a predicate to recheck them after I/O.
//   serializedSavedText - disk text of the tab's last save (m014 encode mirror) for echo comparison.
//   captureRestoredFormat - validate an untrusted restored policy and dirty intent.
//   captureFormatChoice - snapshot selected format intent without text or disk proof.
//   captureSessionFormats - validate and scope named session records.
//   applyDocumentFormat - mutate only effective byte policy and one revision.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - 2026-12-02 C-RELOAD-SAVED-CHECKPOINT: own the stability check for saved checkpoints across reload reads.
//   - 2026-11-30 FIX-024 (C-FIX-024-SAVE-ECHO-SUPPRESSION): add
//     serializedSavedText — the renderer-side mirror of m014
//     encode_document over tab.savedMarkdown (EOL normalization, the
//     final-newline policy, CRLF re-expansion; null for mixed EOL where
//     the backend refuses to write) so the save-echo probe compares
//     against the text actually written to disk, not the raw buffer.
//     Review round 3: the policy reads tab.savedFormat — the last
//     successful save — falling back to the captured (load-verified)
//     format for tabs not yet saved in this session, so a post-save
//     line-ending switch can neither disguise an echo nor swallow a
//     converted external edit.
//   LAST_CHANGE: 2026-12-02 C-RELOAD-SAVED-CHECKPOINT: shared saved-checkpoint stability check.
// END_CHANGE_SUMMARY
import { getEncodingCapability } from 'common/encoding'

export const captureDocumentFormat = tab => {
  const legacyEncoding = tab?.encoding && typeof tab.encoding === 'object'
  const encoding = legacyEncoding ? tab.encoding.encoding : tab?.encoding
  const isBom = legacyEncoding ? tab.encoding.isBom : tab?.isBom
  const lineEnding = tab?.isMixedLineEndings ? 'mixed' : tab?.lineEnding
  const finalNewline = tab?.finalNewline ?? tab?.trimTrailingNewline
  const capability = getEncodingCapability(encoding)
  if (!capability) throw Error('MT_ENC_UNKNOWN')
  if (!capability.supported) throw Error('MT_ENC_UNSUPPORTED')
  if (typeof isBom !== 'boolean' || (isBom && !['utf8', 'utf16le', 'utf16be'].includes(encoding)) ||
      !['lf', 'crlf', 'mixed'].includes(lineEnding) || ![0, 1, 3].includes(finalNewline)) {
    throw Error('MT_ENC_INVALID_POLICY')
  }
  return Object.freeze({ encoding, isBom, lineEnding, finalNewline })
}

export const sameDocumentFormat = (a, b) => {
  try {
    const left = captureDocumentFormat(a); const right = captureDocumentFormat(b)
    return ['encoding', 'isBom', 'lineEnding', 'finalNewline'].every(key => left[key] === right[key])
  } catch { return false }
}

// An equal-valued replacement format still marks a different save checkpoint.
export const captureSavedCheckpoint = tab => {
  const { savedMarkdown, savedFormat } = tab
  return current => current.savedMarkdown === savedMarkdown && current.savedFormat === savedFormat
}

export const recomputeDocumentSaved = tab => {
  let matches = false
  try {
    matches = typeof tab.savedMarkdown === 'string' && tab.markdown === tab.savedMarkdown &&
      sameDocumentFormat(captureDocumentFormat(tab), tab.savedFormat)
  } catch { /* Invalid format cannot establish a saved checkpoint. */ }
  tab.isSaved = !tab.requiresExplicitSave && matches
  return tab.isSaved
}

// FIX-024 (C-FIX-024-SAVE-ECHO-SUPPRESSION): the exact text the backend
// (m014 encode_document) writes for tab.savedMarkdown under the byte
// policy of the LAST SUCCESSFUL SAVE — EOL normalization (CRLF and lone
// CR to LF), the final-newline policy (0 strips the ending, 1 leaves
// exactly one, 3 keeps it) and the CRLF re-expansion. Review round 2:
// comparing the raw saved buffer would mistake a converted save for an
// external edit (and an external final-newline change for an echo).
// Review round 3: the policy comes from tab.savedFormat, not the tab's
// current selection — a post-save switch to LF must not drop a real
// external LF conversion nor dialog on a late CRLF echo. A tab that has
// not saved in this session falls back to its captured format: decode
// verified these exact bytes at load. Null when equality cannot be
// proven — a mixed-EOL policy (encode_document refuses to write, so no
// echo can exist) or an invalid one — and the caller keeps its legacy
// flow.
export const serializedSavedText = tab => {
  try {
    const format = tab?.savedFormat
      ? captureDocumentFormat(tab.savedFormat)
      : captureDocumentFormat(tab)
    if (format.lineEnding === 'mixed') return null
    let text = String(tab.savedMarkdown).replace(/\r\n/g, '\n').replace(/\r/g, '\n')
    if (format.finalNewline !== 3) {
      while (text.endsWith('\n')) text = text.slice(0, -1)
      if (format.finalNewline === 1) text += '\n'
    }
    if (format.lineEnding === 'crlf') text = text.replace(/\n/g, '\r\n')
    return text
  } catch {
    return null
  }
}

// The caller inspects composition before invoking a pure policy mutation.
export const applyDocumentFormat = (tab, patch) => {
  const before = captureDocumentFormat(tab)
  const next = captureDocumentFormat({ ...before, ...patch })
  if (sameDocumentFormat(before, next)) return false
  tab.encoding = { encoding: next.encoding, isBom: next.isBom }
  tab.lineEnding = next.lineEnding
  tab.isMixedLineEndings = next.lineEnding === 'mixed'
  tab.trimTrailingNewline = next.finalNewline
  tab.adjustLineEndingOnSave = next.lineEnding === 'crlf'
  tab.contentRevision = (tab.contentRevision || 0) + 1
  recomputeDocumentSaved(tab)
  return true
}

// A restorable choice is selected policy plus intent, never prior disk proof or text.
export const captureRestoredFormat = value => {
  if (!value || typeof value.dirty !== 'boolean') throw Error('MT_ENC_INVALID_POLICY')
  return Object.freeze({ format: captureDocumentFormat(value.format), dirty: value.dirty })
}

export const captureFormatChoice = tab => Object.freeze({
  format: captureDocumentFormat(tab),
  dirty: !!tab.requiresExplicitSave || !sameDocumentFormat(captureDocumentFormat(tab), tab.savedFormat)
})

export const captureSessionFormats = (records, paths) => {
  const allowed = new Set(paths)
  const seen = new Set()
  const formats = []
  let rejected = 0
  if (records == null) return { formats, rejected }
  if (!Array.isArray(records)) return { formats, rejected: 1 }
  for (const record of records) {
    try {
      if (!record || !allowed.has(record.pathname) || seen.has(record.pathname)) throw Error('MT_ENC_INVALID_POLICY')
      const choice = captureRestoredFormat(record)
      formats.push(Object.freeze({ pathname: record.pathname, ...choice }))
      seen.add(record.pathname)
    } catch { rejected++ }
  }
  return { formats, rejected }
}
