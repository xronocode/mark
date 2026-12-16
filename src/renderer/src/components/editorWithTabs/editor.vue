<template>
  <div
    class="editor-wrapper"
    :class="[
      { typewriter: typewriter, focus: focus, source: sourceCode && !splitActive && !mirror },
      { 'is-preview': isPreviewMode, 'is-mirror': mirror },
      // C-LARGE-DOC-WAVE-A T-004: reserved-space indication while a
      // progressive tail is pending (see the .ag-tail-pending style).
      { 'ag-tail-pending': progressiveTailPending && !mirror }
    ]"
      :style="{
      lineHeight: lineHeight,
      fontSize: `${fontSize}px`,
      'font-family': editorFontFamily
        ? `${editorFontFamily}, ${defaultFontFamily}`
        : `${defaultFontFamily}`
      }"
      :dir="textDirection"
      @mousedown.capture="handlePreviewMousedown"
      @keydown.capture="handleEditorSurfaceKeydown"
      @click.capture="guardReadOnlyClick"
      @paste.capture="guardReadOnlyMutation"
      @drop.capture="guardReadOnlyMutation"
  >
    <div
      ref="editorRef"
      class="editor-component"
      :contenteditable="isReadOnlySurface ? 'false' : 'true'"
    ></div>
    <el-dialog
      v-model="dialogTableVisible"
      :show-close="isShowClose"
      :modal="true"
      custom-class="ag-dialog-table"
      width="454px"
      center
      dir="ltr"
      @opened="handleDialogTableOpened"
      @open-auto-focus="handleDialogTableTrapFocused"
    >
      <template #title>
        <div class="dialog-title">{{ t('editor.insertTable.title') }}</div>
      </template>
      <el-form :model="tableChecker" :inline="true">
        <el-form-item :label="t('editor.insertTable.rows')">
          <el-input-number
            ref="rowInput"
            v-model="tableChecker.rows"
            size="mini"
            controls-position="right"
            :min="1"
            :max="30"
          ></el-input-number>
        </el-form-item>
        <el-form-item :label="t('editor.insertTable.columns')">
          <el-input-number
            v-model="tableChecker.columns"
            size="mini"
            controls-position="right"
            :min="1"
            :max="20"
          ></el-input-number>
        </el-form-item>
      </el-form>
      <template #footer>
        <div class="dialog-footer">
          <el-button @click="dialogTableVisible = false">{{ t('common.cancel') }}</el-button>
          <el-button type="primary" @click="handleDialogTableConfirm">{{
            t('common.ok')
          }}</el-button>
        </div>
      </template>
    </el-dialog>
    <editor-search v-if="!sourceCode"></editor-search>
  </div>
</template>

<script setup>
// FILE: src/renderer/src/components/editorWithTabs/editor.vue
// VERSION: 1.38.1
// START_MODULE_CONTRACT
//   PURPOSE: Host the Muya WYSIWYG surface and coordinate document rendering, selection, scroll, preview, editor tools, and store/bus integration; the insert-table dialog's initial row-input focus is owned by handleDialogTableOpened — claimed immediately after the Element Plus focus trap's own container focus (the dialog's open-auto-focus → double-nextTick chain, with @opened as the guarded fallback) (C-TABLE-DIALOG-CREATION-VERIFICATION); with the C-LARGE-DOC-WAVE-A T-004 experimental toggle ON, plain document opens mount progressively (visible region first, tail in bounded slices).
//   SCOPE: C-SURFACE-OWNERSHIP: the four surface answers — the read-only axis (preview || locked || mirror), the mirror axis, the split/source axis (followsStore/unified/sourceFocused) and the rendered-identity axis (renderedTabId/renderedDocumentOwner with the mismatch rule) — are owned in one place (START_BLOCK_SURFACE_OWNERSHIP; the save-authority axis stays in the OWNED_SAVE_SNAPSHOT registration), and every guard site consumes these owned answers instead of re-deriving them. C-SPLIT-SAVE-AUTHORITY: committed rich Split snapshots remain eligible with a retained Source preference, subject to pane focus, mirror, owner and IME guards. Unified split document history, focused-pane commands, per-surface caret/IME coordination and render-only synchronization; renderer-side Muya lifecycle and UI orchestration, including active/rendered document ownership, missed-activation recovery and invalidating tab block caches after a footnote grammar change; the C-LARGE-DOC-WAVE-A T-004 orchestration (progressive open-path branch for plain content loads only, scroll-driven prefetch ~3 viewports ahead, the reserved-space ag-tail-pending indication, marker-fed session counters, explicit-scroll gating while a tail is pending); does not own Markdown parsing rules or backend file persistence.
//   DEPENDS: Muya, muya/lib BLOCK_MOUNT_SERVED/BLOCK_SYNC_REGION_DONE/BLOCK_TAIL_MOUNT_DONE markers (C-LARGE-DOC-WAVE-A T-003), Pinia preferences/editor/project/layout stores, bus, renderer services/utilities, window.electron compatibility facade, @tauri-apps/plugin-clipboard-manager (writeHtml + writeImage), @tauri-apps/plugin-dialog (save), muya/lib/utils/diagramExport (C-56 picture export + image-copy helpers), muya/lib/utils/getImageInfo (C-56 T-006 DOM image info), window.__markImageLoader (the existing read-binary bridge, C-56 T-006), util/tableLayoutStore (C-65 per-file table layout persistence), util/pageWidth + util/pageWidthStore (C-PAGE-WIDTH-TABLES — the width resolution pipeline and the per-document store this host applies), util/autoTheme (the Auto-aware global theme restore behind a pinned surface theme).
//   LINKS: .grace/changes/archive/C-STABILIZE-PRODUCT-REPAIRS; .grace/graph/runtime.xml M-011.fn-reconcileActiveDocument and M-012/M-063; .grace/verification/runtime.xml V-M-011 scenario-68 and V-M-012; .grace/changes/archive/C-56 (diagram export, embedded-image copy); .grace/changes/archive/C-65 T-001 (the table layout prefs host wiring); .grace/changes/archive/C-LARGE-DOC-WAVE-A (T-004); .grace/changes/archive/C-PAGE-WIDTH-TABLES (the page-width host wiring).
//   ROLE: RUNTIME
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   START_BLOCK_SURFACE_OWNERSHIP - the single definition owner of the four surface answers (read-only, mirror, split/source, rendered identity); every guard site consumes these owned answers, the save-authority axis staying consumed verbatim from the OWNED_SAVE_SNAPSHOT registration.
//   editor - shallowRef holding the Muya instance; no template, computed or watch source reads the engine's internals, so the engine never runs through a reactive Proxy.
//   setMarkdownToEditor - Loads only the selected document; equal store text may skip rendering only when Muya already belongs to that tab; with the experimental toggle ON a plain load (no cursor) routes through muya.progressiveMount.
//   renderedTabId - Identity of the successfully rendered Muya buffer, independent of active-tab selection.
//   handleFileChange - Restores only the active tab's document, cursor, history and scroll; tracks the owner of successfully rendered content; plain content loads (no cursor/blocks/muyaIndexCursor — T-003's marker-counted set) route through muya.progressiveMount when the experimental toggle is ON; all restores stay byte-identical legacy.
//   reconcileActiveDocument - Restores the selected tab after a missed activation event, without duplicating a successful synchronous render.
//   scrollToCords - Restores saved scrollTop without leaving the editor hidden behind a delayed animation frame.
//   scrollToCordsAfterReload - Clamps the pre-edit scrollTop into a reloaded document's real scrollable range (no phantom padding, no blank viewport).
//   refreshProgressiveTailPending - C-LARGE-DOC-WAVE-A T-004: recomputes the tail-pending flag from muya.progressive.info() after every mount-path call and open-path marker.
//   shouldUseProgressiveMount - C-LARGE-DOC-WAVE-A T-004 gate: the experimental toggle is ON, this is the primary (non-mirror) surface.
//   mountDocumentProgressively - C-LARGE-DOC-WAVE-A T-004: muya.progressiveMount entry with a legacy belt (T-003 never throws, but a broken entry must still open the document).
//   handleProgressiveScrollPrefetch - C-LARGE-DOC-WAVE-A T-004: throttled scroll-time prefetch mounting ~3 viewports ahead of the reading position while a progressive tail is pending (R-2).
//   progressiveTailPending - C-LARGE-DOC-WAVE-A T-004: reactive flag driving the reserved-space ag-tail-pending indication and the scroll-write gating.
//   syncPreviewSurface - Mirrors previewMode onto Muya's real replacement container and restores caret focus on exit.
//   imageAction - Applies configured local/upload image insertion behavior; with the relative preference on a saved document it writes straight into the relative folder (C-24).
//   handleDropImage - Inserts an image dropped from Finder (mt::drop-image) at the cursor through imageAction (C-24 R-4).
//   handleExport - Routes supported export formats to renderer services; C-61 splits print (direct native panel, remembered options) from pdf (settings → save dialog → mt_export_pdf, container cleared on every outcome); C-SELF-CONTAINED-HTML-EXPORT runs the M-065 embedLocalImages pass (local images → data-URLs, skipped-count warning) on the styledHtml branch only.
//   requestScopeConsent - C-EXPORT-BOUNDARIES embed consent card (dedupKey 'export-embed-consent'): sticky dedupKey singleton through notice.notify listing the deduplicated resolved out-of-scope image paths with their count and the document directory; Confirm grants exactly the listed files, Cancel/dismiss grants none; never persisted.
//   requestPlantUMLExportConsent - C-EXPORT-BOUNDARIES PlantUML consent card (dedupKey 'export-plantuml-consent'): names https://www.plantuml.com/plantuml and the per-diagram count (what leaves: the diagram source text); Confirm/Cancel resolve the decision into plantumlRemoteConsent for exportStyledHTML in the styledHtml and docx branches; BLOCK_PLANTUML_EXPORT_CONSENT/_DECLINED markers carry counts only.
//   captureExportPin - C-EXPORT-DOCUMENT-PIN: one immutable per-run pin captured at handleExport entry (owner, contentRevision, pathname, documentDir, filename, firstHeading, baselineDigest, baselineStat) and never re-derived from live state.
//   verifyExportPin - C-EXPORT-DOCUMENT-PIN: post-await identity guard compared against the pin (rendered surface once established plus live tab token/revision); refusal = exactly one localized notice plus the count-only BLOCK_EXPORT_PIN_MISMATCH marker, no dispatch and no embed pass.
//   handleCopyAsHtml - Copies selection (or whole document) to the clipboard as rich text/html (C-3).
//   matchesRenderedCopy - Validates a tab-menu copy request against the selected and rendered document lifetimes.
//   copyRenderedAsPlainText - Shared C-12/C-32 render → convert → single text/plain write pipeline.
//   diffGuarded - M-031: document-mutating bus handlers become no-ops while the diff view replaces the editing surface.
//   handleCopyAsPlainText - Copies selection (or whole document) as markup-free plain text (C-12).
//   handleCopyAsStructuredText - Copies selection (or whole document) as plain text that keeps paragraphs, bullets, link targets and table rows (C-32).
//   handleCopyAsMarkdown - Copies selection (or whole document) as raw Markdown text (C-40 T-004).
//   handleDiagramExportAction - C-56 picture export transport: a rendered Pele diagram / Vega-Lite chart block leaves Mark as a 2× PNG on the clipboard (writeImage) or a PNG/SVG file (save dialog + fs write); owns the toast and failure notices.
//   handleImageCopyAction - C-56 T-006 embedded-image copy transport: an already-inserted ![](…) image goes back on the clipboard as a picture — local files through the existing read-binary bridge, remotes via fetch, PNG bytes as-is, other formats re-encoded on a canvas; serves the muya image toolbar button and the editor context-menu item.
//   handleEditorSurfaceKeydown - FIX-005/FIX-006 wrapper keydown entry: runs the paragraph shortcut wave, then the preview Cmd+\ chord.
//   handleParagraphShortcutKeys - FIX-005/FIX-006: physical-code chords inside the WYSIWYG surface — ⇧⌘D duplicate, ⇧⌘N new paragraph, ⇧⌘⌫ delete paragraph, ⌘1–6 heading levels (visual-regression-plan 13C; ⇧⌘P stays reserved for UC-025 Command Palette).
//   currentFile float teardown - FIX-IMAGE-TOOLBAR-RESIDUE: every currentFile transition (including the falsy one that closes the last tab onto the home screen) clears the muya float overlays — toolbars and transformer circles no longer linger over the start screen.
//   handleInlineFormatShortcutKeys - FIX-SIDEBAR-BOLD-CONFLICT: delivers the format picker's advertised Bold ⌘B chord (physical KeyB, no shift/alt) to muya's contentState.format('strong') on the WYSIWYG surface; read-only/locked/composing surfaces are inert, and the sidebar now rides ⇧⌘B in the native menu.
//   handlePreviewKeydown - Cmd+\ preview-aware sidebar toggle (V-M-022 E-05 keeps other keys from exiting preview).
//   renderFromStore - Debounced, IME-fenced render-only follow; no history, dirty or autosave echo.
//   ensureUnified - Activate the single Muya history once per tab using one raw payload per entry.
//   handleSourceEdit - Commit one source operation to Muya-owned history and the owning tab.
//   flushSplit - Complete a pending owner transaction at focus, command and tab boundaries.
//   focusSplit - Preserve each surface selection while changing focused command ownership.
//   routeSource - Send source-owned commands to the mounted CodeMirror surface.
//   handleSplitBeforeTab - Save the outgoing unified tab history and caret metadata before activation.
//   scheduleDocumentDiagnostics - Debounce source and rich raw snapshots through the existing problems/link pipeline.
//   reanchorSplit - C-SPLIT-SCROLL-SYNC: on split layout transitions keeps the reading anchor (caret block, else last stable fraction) centered in this pane and aligns the other pane to the same fraction; a ResizeObserver re-anchors through divider drags.
//   handleEditorContextMenu - Native right-click menu: undo/redo, cut/copy/paste/select-all roles, Copy as HTML / Plain Text / Structured Text, the C-56 Copy as Image / Save as PNG… / Save as SVG… items (diagram/chart blocks only), Share (C-10/C-11/C-12/C-32/C-56).
//   Muya options wiring - disableTableColumnResize is set from the mirror prop: the read-only Split View mirror pane gets no column-resize handles (C-39 T-002); reading/locked tabs keep them. C-PAGE-WIDTH-TABLES T-007: the options also carry the Tables-tab preferences under the names muya's table model consumes — tableFullWidthDefault (tri-state 'auto'|'fit'|'full') and rememberTableColumnSizes — with watchers forwarding changes (the mode default re-renders, the gate does not).
//   handleTableLayoutsChange - C-65 T-001: muya-table-layouts dispatches (fired by muya only after a real resize / reset / Full width toggle) are saved under the active tab's pathname through util/tableLayoutStore; the mirror never persists and untitled tabs never persist.
//   handleDialogTableOpened - C-TABLE-DIALOG-CREATION-VERIFICATION T-001: the insert-table dialog's initial row-input focus — claimed one tick after the Element Plus FocusTrap's own container focus (handleDialogTableTrapFocused chains the dialog's openAutoFocus → nextTick ×2), guarded so a still-open dialog and a trap-default focus (container/overlay/body) are required and a deliberate user move is never stolen back; @opened runs the same guarded claim as fallback.
//   handleDialogTableTrapFocused - C-TABLE-DIALOG-CREATION-VERIFICATION T-001: the @open-auto-focus entry (the FocusTrap's focus-after-trapped commit) chaining two nextTicks so the row-input claim lands immediately after the trap's container focus in the same microtask FIFO; no timers, no retries, no trap interference.
//   applyStoredTableLayouts - C-65 T-001: load the active file's persisted table layouts (prune + cap inside the store util) and hand them to muya.tableResize.applyPersistedLayouts; sequenced per tab so a slow load cannot land on a switched document.
//   applyHostPageState - C-PAGE-WIDTH-TABLES: the open/tab-switch funnel — re-read the active document's pageWidths entry (prune + cap inside the store util, seq-guarded per tab like applyStoredTableLayouts) and apply the effective width (document > global; the canvas clamp never writes the store) plus the pinned per-document theme; untitled tabs and entry-less documents clear to the global tier without stealing the variable from the legacy writer.
//   reapplyHostWidthFromCache - C-PAGE-WIDTH-TABLES corner C-3: one --editorAreaWidth property write from the cached entry on canvas changes (window resize, sidebar show/hide/drag commit) — never a content re-render, no store IO on the tick.
//   applyDocumentSurfaceTheme - C-PAGE-WIDTH-TABLES R-4: apply a pinned themeOverride to the document surface (C-PREFS-TRUTH F-004: scoped via addDocumentThemeStyle to the editor host — variables, dark classification, color-scheme; the shell keeps the global mode — plus the muya diagram classification mirroring the shipped watch(theme) branch); restore the Auto-aware global theme when the pin leaves.
//   syncDiagramClassification - C-PAGE-WIDTH-TABLES: the muya mermaid/vega options follow the applied surface theme (dark regex classification — the shipped watch(theme) branch); safe to re-run once the Muya instance exists.
//   extBindingMatchesRendered - C-SEC-EDIT-TARGETING: drops ext insert/transform/undo bus events whose document binding (documentId + documentGeneration from the wire) does not match the rendered tab identity (renderedTabId + renderedDocumentOwner.documentToken) before any mutation — including the whole-document setMarkdown fallback; the ext-context-request response names the rendered instance via document_id/document_generation or explicit nulls.
//   handleDocumentPageStateChanged - C-PAGE-WIDTH-TABLES: the panel's mt::document-page-state-changed handler — a Page/View tab write re-reads the entry so a fresh pin reaches the surface without waiting for a tab switch and the host cache never goes stale behind a panel write.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - C-EDITOR-TAB-STRIP-DEFAULT: guard rendered tab-menu copy and its fallback with document ownership.
//   2026-11-24 heading-jump alignment fix: a heading jump (scroll-to-header — outline rail, Go to Heading, anchor links, guide deep link, problems panel) lands its heading 60 px below the scroll container's top edge (HEADING_JUMP_OFFSET_Y, measured from the same edge as the C-19 scrollspy band, now the named TOC_ACTIVE_BAND_Y = 80). The jump used to land the heading at the viewport-absolute STANDAR_Y (320) — below the 80 px band — so the outline kept the PREVIOUS section current after a click. Search-highlight and cursor scrolls keep STANDAR_Y.
//   2026-11-24 C-SURFACE-OWNERSHIP (v1.37.0): the four surface answers are
//   owned in one place — the START_BLOCK_SURFACE_OWNERSHIP block defines
//   the read-only computed, the mirror answer (isMirrorSurface), the
//   split/source trio (followsStore/unified/sourceFocused) and the
//   rendered-identity pair with its writeRenderedIdentity writer, and
//   every guard site consumes the owned answers instead of re-deriving
//   them (isAuthoritative keeps its exact arrow inside the
//   OWNED_SAVE_SNAPSHOT registration, consumed verbatim). Four provably
//   redundant disjuncts are absorbed by inclusion: the inline-format and
//   paragraph shortcut guards drop their locked disjunct and the undo/redo
//   guards drop their mirror disjunct — each already a member of the
//   read-only predicate they sit beside; every site with a non-member term
//   (id-equality, checkbox-target, imagePath/editor, isDiffMode,
//   isRenderingFromStore, the jumpClick conjuncts) keeps its extra terms
//   and only re-sources the shared answers. Behavior-preserving by
//   inclusion — no guard semantics, marker or answer channel changes; the
//   ext targeting zone START_BLOCK_EXT_TEXT_OPS stays byte-identical. The
//   one live-document closure delta of this change lives in the store
//   file's own CHANGE_SUMMARY entry (editor.js).
//   2026-11-23 tab-switch render cost (v1.38.0): the Muya instance is held in a
//   shallowRef. The deep ref handed Muya a reactive Proxy as `this`, so
//   every editor.value call — a tab switch renders the whole document —
//   ran through Proxy traps (the sourceCode.vue CodeMirror precedent).
//   Behavior is unchanged: nothing reactive reads the engine's internals.
//   2026-11-23 C-EXPORT-DOCUMENT-PIN: handleExport captures one immutable export pin at entry (after flushSplit, before the first consent card) — documentOwner identity, contentRevision, pathname/documentDir, pinned filename plus first-heading fallback, and for a titled document a baseline SHA-256 over the on-disk bytes (crypto.subtle.digest over the ipcFs.readBinary binary bridge — keeping the C-SELF-CONTAINED-HTML-EXPORT no-UTF-8-read invoke-log pin intact; no new dependency, no new IPC); verifyExportPin re-checks the rendered surface identity plus the live tab token/revision after every await that can observe a document change in all four branches (pdf/print pin before their single render and verify before mt_export_pdf/mt_print_webview while still never running either consent gate — the stricter refusal inside their narrower windows is the accepted Goal-4 trade-off); the embed directory and the requestScopeConsent card's {dir} are re-sourced per export from exportPin.documentDir (the two live currentFile re-reads are gone); the dispatches carry the additive optional exportPin; a mismatch raises exactly one localized editor.export.pinMismatch notice plus the count-only [export][pin][BLOCK_EXPORT_PIN_MISMATCH class=identity] marker with no EXPORT dispatch, no embed pass and no gate re-run against another document. Residual (documented 2026-11-23, closed 2026-11-26 complexity f-002): content committed to the muya model but not yet synced into tab.markdown can no longer render into the artifact silently — the pin freezes the model snapshot (modelMarkdown) and verifyExportPin re-compares the live model against it.
//   2026-11-22 C-EXT-EDIT-PROOF: every request-tagged ext mutation answers
//   one ack/nack verdict through the additive renderer-to-backend Tauri
//   event mt::ext::text_op_ack ({request_id, op_index, applied, reason},
//   emitted via the dynamic @tauri-apps/api/event import, like the context
//   response). The unchanged extBindingMatchesRendered gate stays the
//   single fail-closed authority: a refused event (foreign/stale/null/
//   absent binding, no rendered identity, or the diff guard drop — the ext
//   handlers ride a guard variant that answers) nacks with the stable
//   content-free reason "targeting_gate_refused"; a Muya apply exception
//   nacks with "apply_failed", never raw error text; the applied ack
//   follows the Muya call, never precedes it; an event without requestId
//   behaves exactly as before with no ack. The verdict correlation pair
//   (requestId/opIndex) arrives through the textOps relay.
//   2026-11-21 C-PREFS-TRUTH (frontend F-004): the pinned per-document
//   theme stays on the document. applyDocumentSurfaceTheme no longer runs
//   the global addThemeStyle shell path for the pinned id — the pin
//   applies through addDocumentThemeStyle scoped to the editor host (the
//   .editor-component surface: its CSS variables, dark classification and
//   color-scheme), while root-level variables, body.dark, the document
//   color-scheme, the native window theme, the file sidebar, the title bar
//   and the quick-settings panel keep following the global mode. Unpin,
//   tab switch and unmount clear the scoped pin first
//   (removeDocumentThemeStyle) and restore the global theme exactly as
//   before; the width pipeline, the single writer and the R-4 model are
//   untouched.
//   2026-11-21 C-EXPORT-BOUNDARIES: both export consent gates ride the notice.notify facade into the shared notification stack (components/rollbackConfirm pattern re-expressed inline: sticky entry, dedupKey singleton, Confirm/Cancel actions resolving a local Promise, DISMISS on decision) — 'export-embed-consent' lists the deduplicated resolved out-of-scope image paths, their count and the document directory for the T-001 requestScopeConsent seam, 'export-plantuml-consent' names exactly https://www.plantuml.com/plantuml plus the per-diagram count before exportStyledHTML carries the opaque plantumlRemoteConsent key in both the styledHtml and docx branches (count 0 skips the dialog and passes false); markers BLOCK_PLANTUML_EXPORT_CONSENT/_DECLINED stay count-only, decisions are never persisted, the declined PlantUML artifact is muya's pre.ag-plantuml-export-source placeholder, and pdf/print never run either gate.
//   2026-11-20 C-SEC-EDIT-TARGETING: the ext insert/transform/undo handlers run extBindingMatchesRendered (renderedTabId + renderedDocumentOwner.documentToken) as their FIRST statement and log BLOCK_EXT_TARGETING_MISMATCH, returning before any mutation — insertParagraph, replace and the whole-document setMarkdown fallback included; unbound events (documentId undefined, e.g. /ext/text-insert or the text_ops.rs commands) never match, fail-closed. handleExtContextRequest adds document_id (renderedTabId) + document_generation (renderedDocumentOwner.documentToken) — explicit nulls when there is no rendered identity — to the context response. Typing between context and apply never invalidates a matched apply: the generation is the instance token, not a content revision.
//   2026-11-19 C-TABLE-DIALOG-CREATION-VERIFICATION T-001: the insert-table dialog's initial row-input focus moves from a pre-trap nextTick claim (overwritten by the Element Plus FocusTrap's opening container focus) to a claim that runs immediately AFTER that container focus — the @open-auto-focus handler chains two nextTicks (the trap registers its container focus on the first), guarded by dialog visibility and trap-default focus, with @opened re-running the same guarded claim as fallback; no timers, no retries, no trap interference, no focus theft after a deliberate user focus move.
//   EXPORT: 2026-11-12 C-EXPORT-SETTINGS-SECTION: pass the captured Word operation through pageOptions to conversion.
//   2026-11-11 C-SPLIT-SAVE-AUTHORITY: preserve rich-pane save authority in active Split with a retained Source preference.
//   - 2026-11-10 C-MD-LINK-TABS: instance-owned link activation validates rendered lifetime/path; link gestures retain read-only Preview and scoped split ownership.
//   - 2026-11-09 C-STABILIZE-SPLIT-DUAL-EDIT: Own unified raw-Markdown history, rich/source focused commands, adaptive render-only follows, both caret snapshots and rich IME fencing; retain page-width/progressive/export paths.
//   LAST_CHANGE: 2026-11-09 C-STABILIZE-PRODUCT-REPAIRS: accepted owner smoke repairs integrated; lifecycle, sizing and accessible controls verified by focused gates.
//   PREV: v1.34.0 - 2026-11-02 C-PAGE-WIDTH-TABLES T-007: the
//   Tables-tab preferences reach muya — the Muya options carry the
//   tri-state tableFullWidthDefault ('auto' | 'fit' | 'full') and the
//   rememberTableColumnSizes gate over the tableLayouts bridge, and two
//   watchers forward the changes (the mode default re-renders; the gate
//   is a plain setOptions).
//   PREV: v1.33.0 - 2026-11-03 C-PAGE-WIDTH-TABLES host wiring
//   (scope amendment wave 3): the width system now applies OUTSIDE the
//   open panel. applyHostPageState funnels open/tab-switch (immediate
//   watcher on the active tab id, seq-guarded like the table-layout
//   loads): the document's pageWidths entry resolves through the
//   pipeline (document > global) onto the single inline --editorAreaWidth
//   property, entry-less and untitled documents clear it so the legacy
//   global writer owns the variable again, and unmount (last document
//   closed) clears it too. Canvas changes (window resize, sidebar
//   show/hide/drag commit) re-apply the cached pipeline value with one
//   property write (C-3) plus one trailing re-read (the panel writes the
//   store directly; its Page/View writes announce on
//   mt::document-page-state-changed so a fresh pin or width lands
//   immediately and the cache never goes stale). The R-4 pinned
//   per-document theme now reaches the surface: applyDocumentSurfaceTheme
//   applies entry.themeOverride through addThemeStyle (with the muya
//   diagram classification mirroring the shipped watch(theme) branch) and
//   restores the Auto-aware global theme when the pin leaves or the
//   component unmounts; a global theme cycle while a pin is on the
//   surface re-asserts the pin and never rewrites the stored entry.
//   - 2026-11-02 v1.32.0 C-LARGE-DOC-WAVE-A T-004 —
//   experimental progressive-mount orchestration. Plain document opens
//   (the T-003 marker-counted set: no cursor/blocks/muyaIndexCursor)
//   route through muya.progressiveMount when the session-latched toggle
//   is ON; restores (cursor, blocks cache, muyaIndexCursor, tab switches,
//   live reload) stay byte-identical legacy. Scroll-driven prefetch
//   mounts ~3 viewports ahead while a tail is pending; the
//   ag-tail-pending class reserves ~2 viewports of bottom space (the
//   document never appears truncated); scrollToCursor(0) is gated on
//   !tailPending; the BLOCK_MOUNT_SERVED marker feeds the per-session
//   counters (mirror panes excluded). Toggle OFF = the legacy path
//   unchanged.
//   - 2026-10-26 C-FILE-POSITION-MEMORY review wave: the flush debounce
//     passes the false sentinel when getMuyaIndexCursor THROWS (logged with
//     BLOCK_POSITION_CURSOR_COMPUTE_FAILED — the stale stored cursor never
//     impersonates a fresh one) and undefined when it merely returns null;
//     the mt::collect-position bus round-trip (handleCollectPosition)
//     refreshes tab.muyaIndexCursor on demand for the close/quit flush —
//     pure arrow-key navigation persists its caret too; unregistered on
//     unmount with the other bus handlers.
//   LAST_CHANGE: v1.32.0 - 2026-10-27 C-SPLIT-SCROLL-SYNC: the muya surface
//   joins the splitScrollSync pair ('rich') and re-anchors on every split
//   layout transition (splitActive watch + container ResizeObserver): the
//   caret block — else the last stable scroll fraction — centers in the
//   pane typewriter-style and the source pane aligns to the same reading
//   fraction; the scroll listener stashes that fraction for the no-caret
//   fallback.
//   PREV: v1.31.0 - 2026-10-22 C-SELF-CONTAINED-HTML-EXPORT: the
//   styledHtml export runs embedLocalImages (M-065) over the generated
//   HTML before saving — local images become base64 data-URLs so the
//   single .html file is self-contained; a warning notice reports the
//   embedded/total counts when some images were skipped. pdf/print
//   branches never run the pass (their print container resolves image
//   src itself at print time).
//   PREV: v1.30.0 - 2026-10-20 FIX-005/FIX-006: the desktop
//   paragraph shortcuts are wired through a capture keydown on the
//   editor wrapper (handleEditorSurfaceKeydown →
//   handleParagraphShortcutKeys): ⇧⌘D duplicate, ⇧⌘N new paragraph,
//   ⇧⌘⌫ delete paragraph and ⌘1–6 → Heading 1–6, matched by physical
//   key code so Russian layouts work; scoped to the WYSIWYG surface and
//   suppressed on read-only surfaces, the locked tab and the fullscreen
//   viewer. ⇧⌘P is no longer displayed for duplicate (UC-025 keeps it
//   reserved for the Command Palette).
//   PREV: v1.29.0 - C-TAB-CLOSE-OWNERSHIP: reject other-tab renders, track the displayed document owner, recover missed activation and prevent stale-surface changes/scroll from reaching a different tab.
//   PREV: v1.28.1 - 2026-10-19 fix: a fresh open whose content the store already holds still applies the stored table layouts (the early return skipped them).
//   - 2026-10-18 v1.28.0: C-65 T-001 — persistent table column widths and
//     the per-table Full width mode. applyStoredTableLayouts runs after
//     every document load (file-loaded / file-changed): the store util
//     loads the file's profile entry (pruning files that no longer exist
//     and capping the store) and muya.tableResize.applyPersistedLayouts
//     adopts it into the fresh block keys. handleTableLayoutsChange saves
//     the muya-table-layouts dispatches (only muya fires them, only after
//     a real user action) under the active pathname. A sequence counter
//     drops loads that resolve after the tab switched; the mirror and
//     untitled tabs opt out entirely.
//   - 2026-10-18 v1.27.0: C-56 T-006 — Copy image for embedded Markdown
//     images. handleImageCopyAction({ imageInfo }) is the single transport:
//     resolveImageCopySource classifies the raw Markdown src (local
//     path/file:///asset:// resolved against the document, remote http(s),
//     data:); local bytes come through the EXISTING read-binary bridge
//     (window.__markImageLoader → mt::fs::read_binary — no new fs scope),
//     remotes via fetch; imageCopyPngBytes passes real PNG bytes through
//     and re-encodes JPEG/WebP/GIF/SVG on a canvas at natural size; the
//     clipboard write reuses T-002's writeImage capability and the
//     «Copied»/«Could not copy the image» notices. Entry points: the muya
//     image toolbar's new Copy-image button (muya-image-copy event) and a
//     Copy Image item in the editor context menu (only when the
//     right-click target is an img inside a muya image wrapper).
//   - 2026-10-18 v1.26.1: C-56 T-005 — doc only, no code change: the
//     muya-diagram-export event gained a third producer (the diagram
//     corner pill's Copy-as-image button dispatches { action:
//     'copyImage', element: FIGURE } from muya clickEvent
//     START_BLOCK_TOOLBAR_CLICK); this handler already serves it
//     unchanged.
//   - 2026-10-18 v1.26.0: C-56 — per-block diagram/chart picture export.
//     handleDiagramExportAction({ action, element }) is the single
//     transport (clipboard writeImage of the 2× PNG, save dialog + binary
//     fs write for PNG/SVG) behind BOTH entry points: the editor context
//     menu (three new items below the copy items, present only when the
//     right-click target is inside a MERMAID/VEGA-LITE figure — corner-3 —
//     and disabled when the block never rendered — corner-4) and the
//     fullscreen block viewer toolbar (muya-diagram-export event carries
//     the LIVE source, so the viewer's zoom/pan never leaks — corner-2).
//     The standalone SVG itself is built by the new muya util
//     diagramExport.js; capabilities gain exactly one permission
//     (clipboard-manager:allow-write-image) in default.json and mas.json.
//   - 2026-10-18 v1.25.0: C-61 — handleExport splits Print from Export to
//     PDF. The pdf case remembers the dialog options
//     (editorStore.REMEMBER_EXPORT_OPTIONS), passes page size/orientation
//     AND margins in pageOptions, awaits the store flow (native save
//     dialog → silent mt_export_pdf) and clears the print container on
//     every outcome (save-cancel included). The print case keeps driving
//     mt_print_webview directly and now clears the container after the
//     invoke resolves on macOS (the backend resolves when the panel
//     closes); on Windows the WebView2 print UI keeps a live preview, so
//     the container is replaced by the next export instead.
//   - 2026-10-18 v1.24.0: C-60 — footnote toggles reparse Muya's current
//     buffer; drop saved tab block caches so tab activation uses the new
//     grammar too. Markdown, history, isSaved and disk files are unchanged.
//   - 2026-10-15 v1.23.0: C-39 T-002 — the Muya options carry
//     disableTableColumnResize: props.mirror, so the read-only Split View
//     mirror pane renders no table column-resize handles. Reading/locked
//     tabs keep the handles: resizing is view-only session state in
//     muya.tableResize and never marks the document dirty.
//   - 2026-10-15 v1.22.0: C-38 T-006 N4 d — the image-viewer close glyph
//     renders from the drawn chromeIcons set (the assets/icons/close.svg
//     import is gone); the viewer keeps its size and colour.
//   - 2026-10-15 v1.21.0: C-40 T-004 — the preview-exit gestures (mousedown
//     on the document, plain Cmd/Ctrl+\) are suppressed while the active
//     tab is locked, so a lock survives interaction and only View › Lock
//     Document / the palette / the tab context menu unlock it; new
//     copyAsMarkdown bus handler (edit.copy-as-markdown — raw Markdown
//     selection-or-document clipboard write).
//   - 2026-08-07 v1.1.0: fix first-paint blankness and synchronize preview/caret state on Muya's actual surface for UC-030 and UC-031.
//   - 2026-08-10 v1.2.0: bind preview exit gestures to Muya's replacement surface; Finder-opened files no longer remain permanently read-only.
//   - 2026-08-10 v1.3.0: hydrate the Muya surface from the already-selected tab on mount; agent/Finder opens cannot lose their first file-loaded event during boot.
//   - 2026-08-10 v1.4.0: ignore stale file-changed payloads that would replace unsaved Muya edits when focus moves inside the document.
//   - 2026-08-10 v1.5.0: ignore stale file-loaded payloads from a different active tab and avoid reloading identical content over a live selection.
//   - 2026-08-14 v1.6.0: reset scrollTop synchronously for tabs with no saved scroll position so an agent-opened tab cannot inherit a stale scrollTop from the previously active tab and read as blank until manual scroll.
//   - 2026-09-16 v1.7.0: add copyAsHtmlRich bus handler — native clipboard-manager writeHtml puts text/html + text/plain on the clipboard for email paste, with execCommand copyAsRich fallback (C-3).
//   - 2026-09-17 v1.8.0: handleEditorContextMenu — native right-click menu (Copy / Copy as HTML / Select All) replaces the WKWebView default on the WYSIWYG surface (C-10).
//   - 2026-09-17 v1.9.0: full context menu — native cut/copy/paste/select-all roles, Muya undo/redo, Share via mt_share_file (C-11).
//   - 2026-09-17 v1.10.0: handleCopyAsPlainText — marked+sanitize+textContent pipeline writes a single plain-text flavor; context menu, Edit menu, palette (C-12).
//   - 2026-09-21 v1.11.0: scrollToCordsAfterReload — file-changed payloads with contentReloaded (loadChange live-reload, incl. background-tab activation via UPDATE_CURRENT_FILE/CLOSE fallbacks) clamp the pre-edit scrollTop into the reloaded document's range, drop leftover first-paint padding, and sync the tab's saved offset immediately; handleResetPaddingBottom now clears the padding on #ag-editor-id where it was actually set (upstream cleared the container — phantom padding stuck forever).
//   - 2026-09-22 v1.12.0: C-17 — debounced doc-markdown-changed feeds the problems panel; formatDocument bus handler applies formatMarkdown via setMarkdown (one-step undo via the cursor-setter history push).
//   - 2026-09-23 v1.13.0: C-18 — Print drives the native WKWebView print panel via mt_print_webview (window.print is ignored by WKWebView); no eager print-container clearup (the modal can outlive the call).
//   - 2026-09-23 v1.14.0: C-19 — debounced toc-active-heading scrollspy (fixed 80px band; doc-end pins the final heading; above-first-heading clears; re-armed on content change); Go-to-Heading palette command (static registry twin with dynamic-import execute).
//   - 2026-09-24 v1.15.0: C-20 — LinkPathPicker plugin registered; filePathAutoComplete option wired (md+dirs); imagePathAutoComplete wrapper fixed to a passthrough (the old f.type/f.file mapping produced "undefined" items).
//   - 2026-09-24 v1.16.0: C-21 — async dead-link validation rides the doc-markdown-changed debounce and emits doc-deadlinks for the problems panel; the same edit restores the C-19 edit-driven scrollspy re-arm that was lost in the 11e350dd handler edit (two bare clearTimeouts replaced the setTimeout re-arm), and the lint snapshot now carries the tab pathname so a tab switch inside the debounce window cannot resolve links against the wrong directory.
//   - 2026-10-13 v1.17.0: C-24 — imageAction writes pasted/dropped images straight into the relative assets/ folder (the old global staging copy wrote to a cwd-relative path when imageFolderPath was empty, so paste failed on a fresh install); the global folder falls back to <userData>/images; mt::drop-image now has a listener (dropped images used to vanish); in the App Store sandbox a denied assets/ write asks once for folder access (mt_grant_folder_access) and otherwise saves globally with a notice.
//   - 2026-10-13 v1.18.0: C-29 — `mirror` prop: in Split View with source mode on, the muya pane is visible, read-only (contenteditable=false), re-rendered from the tab markdown 150 ms after edits without focus or cursor, and its change events never reach the store; undo/redo, checkbox clicks, paste and drop are inert on it.
//   - 2026-10-14 v1.19.0: C-32 — handleCopyAsStructuredText: C-12 render pipeline + htmlToStructuredText (bullets, "text (url)" links, quotes, " | " table rows) as one text/plain flavor; context menu, Edit menu, palette, bus. C-12 and C-32 share copyRenderedAsPlainText, which now also catches render failures (previously an unhandled rejection).
//   - 2026-10-14 v1.19.1: review follow-up — diffGuarded drops document-mutating bus commands (undo/redo, format, paragraph, replace, image insert, extension edits, Format Document) while the diff view hides the editor (BLOCK_DIFF_EDIT_BLOCKED).
//   - 2026-10-15 v1.20.0: C-38 T-005 — wrapCodeBlocks and codeFontSize watchers call muya.refreshCodeBlockLineNumbers(): both are pure CSS changes that re-render nothing, so the line-number gutters must be re-measured (or reset to natural heights when wrapping turns off) explicitly.
// END_CHANGE_SUMMARY

import { createCompositionFence, translateAndClamp, preserveSourceSyntax } from '@/util/splitDualEdit'
import { ref, shallowRef, reactive, watch, onMounted, onBeforeUnmount, nextTick, computed } from 'vue'
import log from 'electron-log'
import Muya from 'muya/lib'
// C-LARGE-DOC-WAVE-A T-004: the T-003 content-free open-path marker names,
// re-exported from muya's public surface ('muya/lib' — the same entry the
// editor already imports Muya from).
import { BLOCK_MOUNT_SERVED, BLOCK_SYNC_REGION_DONE, BLOCK_TAIL_MOUNT_DONE } from 'muya/lib'
import { formatMarkdown } from '@/util/markdownFormat'
import { checkMarkdownLinks } from '@/util/linkCheck'
import { htmlToStructuredText, structuredMarkedOptions } from '@/util/structuredText'
import {
  splitScrollSync,
  scrollFraction,
  setScrollFraction,
  computeAnchorTarget,
  contentOffsetOfRect
} from '@/util/splitScrollSync'
import TablePicker from 'muya/lib/ui/tablePicker'
import QuickInsert from 'muya/lib/ui/quickInsert'
import CodePicker from 'muya/lib/ui/codePicker'
import EmojiPicker from 'muya/lib/ui/emojiPicker'
import ImagePathPicker from 'muya/lib/ui/imagePicker'
import LinkPathPicker from 'muya/lib/ui/linkPathPicker'
import ImageSelector from 'muya/lib/ui/imageSelector'
import ImageToolbar from 'muya/lib/ui/imageToolbar'
import Transformer from 'muya/lib/ui/transformer'
import FormatPicker from 'muya/lib/ui/formatPicker'
import LinkTools from 'muya/lib/ui/linkTools'
import FootnoteTool from 'muya/lib/ui/footnoteTool'
import TableBarTools from 'muya/lib/ui/tableTools'
import FrontMenu from 'muya/lib/ui/frontMenu'
import BlockViewer from 'muya/lib/ui/blockViewer'
import EditorSearch from '../search'
import bus from '@/bus'
import { documentOwner, registerDocumentSurface } from '@/util/documentSnapshot'
import { DEFAULT_EDITOR_FONT_FAMILY } from '@/config'
import notice from '@/services/notification'
import Printer from '@/services/printService'
import { SpellcheckerLanguageCommand } from '@/commands'
import { SpellChecker } from '@/spellchecker'
import { isOsx, animatedScrollTo } from '@/util'
import {
  moveImageToFolder,
  resolveImageFolder,
  saveImageToRelativeFolder,
  saveImageWithFolderAccess,
  uploadImage
} from '@/util/fileSystem'
import { guessClipboardFilePath } from '@/util/clipboard'
// C-56: pure DOM/string picture-export helpers (no clipboard/dialog/fs I/O
// inside muya — the transports live in this component). diagramExport has
// no import-time window access and its module graph is already part of
// muya's static bundle.
import {
  buildStandaloneSvg,
  diagramExportSvg,
  EXPORTABLE_FIGURE_SELECTOR,
  imageCopyPngBytes,
  nearestHeadingText,
  rasterizeSvg,
  resolveDiagramExportFigure,
  resolveImageCopySource,
  suggestFileName
} from 'muya/lib/utils/diagramExport'
import { buildTableSvg, resolveTableExportTable, TABLE_EXPORT_FIGURE_SELECTOR } from 'muya/lib/utils/tableExport'
// C-56 T-006: muya's DOM-side image info (tokenizes the wrapper's raw
// Markdown) for the right-click Copy Image item.
import { getImageInfo as getDomImageInfo } from 'muya/lib/utils/getImageInfo'
import { getCssForOptions, getHtmlToc } from '@/util/pdf'
// C-EXPORT-BOUNDARIES: the embed pass (M-065) and the pure PlantUML
// fence counter that decides whether the export-plantuml-consent card
// is raised. The consent decision rides exportStyledHTML's options bag.
import { embedLocalImages } from '@/util/exportImages'
// C-EXPORT-DOCUMENT-PIN: the pin's baseline digest reads the document
// bytes through the binary bridge. Static import (the module is already
// in this file's graph via the stores) so the entry capture never
// delays the consent cards behind a first-eval dynamic import.
import { ipcFs } from '@/ipc/runtime'
import { countPlantUMLFences } from 'muya/lib/utils/exportHtml'
import { loadTableLayoutsFor, saveTableLayoutsFor } from '@/util/tableLayoutStore'
import { addCommonStyle, addThemeStyle, addDocumentThemeStyle, removeDocumentThemeStyle, setEditorWidth, setWrapCodeBlocks } from '@/util/theme'
// C-PAGE-WIDTH-TABLES (host wiring): the resolution pipeline (pure maths +
// the single --editorAreaWidth writer), the per-document store and the
// Auto-theme resolver the pinned-theme restore rides.
import {
  applyEditorWidth,
  clearAppliedEditorWidth,
  computeCanvasWidth,
  parseWidth,
  resolveEffectiveWidth
} from '@/util/pageWidth'
import { loadPageWidthFor } from '@/util/pageWidthStore'
import { resolveAutoTheme } from '@/util/autoTheme'
import { usePreferencesStore } from '@/store/preferences'
import { useEditorStore } from '@/store/editor'
import { useProjectStore } from '@/store/project'
import { useLayoutStore } from '@/store/layout'
// C-EXPORT-BOUNDARIES: consent cards are raised through the notice
// facade; the store is used only to DISMISS the entry on decision.
import { useNotificationsStore } from '@/store/notifications'
import { storeToRefs } from 'pinia'
import { useI18n } from 'vue-i18n'
import { placeCursorAtLine } from '../../util/cliCursor'

import 'muya/themes/default.css'
import '@/assets/themes/codemirror/one-dark.css'

const { t } = useI18n()
const STANDAR_Y = 320
// C-19 scrollspy (emitActiveHeading): a heading is the current section
// once its top is within TOC_ACTIVE_BAND_Y px of the scroll container's
// top edge.
const TOC_ACTIVE_BAND_Y = 80
// scrollToHeader lands a jumped heading this far below the same edge. It
// must stay strictly inside the activation band — with slack for scrollTop
// snapping — or the outline keeps the previous section current after a jump.
const HEADING_JUMP_OFFSET_Y = 60
// C-FILE-POSITION-MEMORY (spec D-2): the position flush debounce window.
const POSITION_FLUSH_DEBOUNCE_MS = 1500

const props = defineProps({
  markdown: String,
  cursor: Object,
  textDirection: {
    type: String,
    required: true
  },
  platform: String,
  // C-29: Split View with source mode on — this muya pane is the read-only
  // mirror of the CodeMirror pane and must never write to the store.
  mirror: {
    type: Boolean,
    default: false
  },
  // C-SPLIT-SCROLL-SYNC: Split View is active (both panes visible) — drives
  // anchor re-centering on layout transitions and scroll pairing.
  splitActive: {
    type: Boolean,
    default: false
  }
})

// Get stores
const preferencesStore = usePreferencesStore()
const editorStore = useEditorStore()
const projectStore = useProjectStore()
const layoutStore = useLayoutStore()
const notificationsStore = useNotificationsStore()

// Use storeToRefs to extract reactive properties from the stores
const {
  // Preferences
  preferences,
  preferLooseListItem,
  autoPairBracket,
  autoPairMarkdownSyntax,
  autoPairQuote,
  bulletListMarker,
  orderListDelimiter,
  tabSize,
  listIndentation,
  frontmatterType,
  frontmatterProperties,
  superSubScript,
  footnote,
  isHtmlEnabled,
  mathEnabled,
  isGitlabCompatibilityEnabled,
  lineHeight,
  fontSize,
  codeFontSize,
  codeFontFamily,
  codeBlockLineNumbers,
  trimUnnecessaryCodeBlockEmptyLines,
  editorFontFamily,
  hideQuickInsertHint,
  hideLinkPopup,
  autoCheck,
  editorLineWidth,
  wrapCodeBlocks,
  tableFullWidthDefault,
  rememberTableColumnSizes,
  imageInsertAction,
  imagePreferRelativeDirectory,
  imageRelativeDirectoryName,
  imageFolderPath,
  theme,
  sequenceTheme,
  hideScrollbar,
  spellcheckerEnabled,
  spellcheckerNoUnderline,
  spellcheckerLanguage,

  // Edit modes
  typewriter,
  focus,
  sourceCode
} = storeToRefs(preferencesStore)

// Editor store refs
const { currentFile } = storeToRefs(editorStore)

// Project store refs
const { projectTree } = storeToRefs(projectStore)

// Layout store refs — the canvas model (canvas = window − sidebar) the
// width pipeline rides (C-PAGE-WIDTH-TABLES host wiring).
const { showSideBar, sideBarWidth } = storeToRefs(layoutStore)

// Component state
const defaultFontFamily = DEFAULT_EDITOR_FONT_FAMILY
const selectionChange = ref(null)
// shallowRef: a deep ref would hand Muya a reactive Proxy as `this`, so
// every editor.value call (a tab switch renders the whole document) would
// run through Proxy traps. Nothing reactive reads the engine's internals.
const editor = shallowRef(null)
const isShowClose = ref(false)
const dialogTableVisible = ref(false)
const tableChecker = reactive({
  rows: 4,
  columns: 3
})

// Template refs
const editorRef = ref(null)
const rowInput = ref(null)

// Non-reactive variables
let printer = null
let spellchecker = null
let switchLanguageCommand = null

// M-022 mt-preview-mode: derive preview state from the active tab so
// the .is-preview class flips reactively when APPLY_PREVIEW_MODE /
// EXIT_PREVIEW_MODE mutate currentFile.previewMode.
const isPreviewMode = computed(() => !!currentFile.value?.previewMode)

// START_BLOCK_SURFACE_OWNERSHIP
// C-SURFACE-OWNERSHIP: the single definition owner of the four surface
// answers. Every guard site in this file consumes these owned answers
// instead of re-deriving them:
//   - read-only axis: isReadOnlySurface (preview || locked || mirror);
//   - mirror axis: isMirrorSurface (the props.mirror surface decisions);
//   - split/source axis: followsStore / unified / sourceFocused;
//   - rendered-identity axis: renderedTabId + renderedDocumentOwner with
//     the writeRenderedIdentity writer (the mismatch rule stays owned by
//     START_BLOCK_RENDER_OWNER_MISMATCH in handleFileChange).
// The save-authority axis (isAuthoritative) keeps its exact arrow inside
// the START_BLOCK_OWNED_SAVE_SNAPSHOT registerDocumentSurface registration
// — C-SPLIT-SAVE-AUTHORITY's answer is owned there, consumed verbatim,
// never redefined.
const isReadOnlySurface = computed(() => isPreviewMode.value || !!currentFile.value?.locked || props.mirror)
const isMirrorSurface = computed(() => props.mirror)
const followsStore = () => props.mirror || props.splitActive || !!sourceCode.value
const unified = () => !!splitSession()?.unified
const sourceFocused = () => unified() && splitSession().focused === 'source'
// This identity belongs to the Muya buffer, independently of the selected tab.
// It changes only after a document render succeeds.
let renderedTabId = null
let renderedDocumentOwner = null
const writeRenderedIdentity = (tab) => {
  renderedTabId = tab?.id || null
  renderedDocumentOwner = tab?.id ? documentOwner(tab) : null
}
// END_BLOCK_SURFACE_OWNERSHIP

// START_CONTRACT: syncPreviewSurface
//   PURPOSE: Keep previewMode synchronized with Muya's actual replacement container and restore an editable caret immediately on preview exit.
//   INPUTS: { preview: Boolean - desired read-only preview state, restoreCaret: Boolean - whether to restore Muya focus/selection }
//   OUTPUTS: { void }
//   SIDE_EFFECTS: Mutates contenteditable/aria-readonly/caret-color on the Muya container and may focus it.
//   LINKS: docs/verification-plan.xml V-M-011 scenario-16; docs/knowledge-graph.xml M-011.fn-syncPreviewSurface
// END_CONTRACT: syncPreviewSurface
// START_BLOCK_PREVIEW_SURFACE_SYNC
const syncPreviewSurface = (preview, restoreCaret = false) => {
  const surface = editor.value?.container
  if (!surface) return

  surface.setAttribute('contenteditable', String(!preview))
  // Vue removes the wrapper's `.is-preview` class on its next DOM patch.
  // Keep an explicit editable color meanwhile so the same mousedown that
  // exits preview cannot place a caret hidden by the still-present class.
  surface.style.caretColor = preview ? 'transparent' : 'var(--editorColor)'
  if (preview) {
    surface.setAttribute('aria-readonly', 'true')
  } else {
    surface.removeAttribute('aria-readonly')
  }

  const shouldRestoreCaret = restoreCaret && !preview && !sourceCode.value
  if (shouldRestoreCaret) {
    editor.value.focus()
  }

  console.debug(
    `[Editor][syncPreviewSurface][BLOCK_PREVIEW_SURFACE_SYNC] preview=${preview} editable=${!preview} restoredCaret=${shouldRestoreCaret}`
  )
}

watch(
  isReadOnlySurface,
  (preview, previousPreview) => {
    syncPreviewSurface(preview, previousPreview === true && preview === false)
  },
  { flush: 'sync' }
)
// END_BLOCK_PREVIEW_SURFACE_SYNC

// E-04 ORDERING NOTE: handler runs on `mousedown` (NOT mouseup / click).
// Reason: the user's drag-select gesture starts at mousedown — exiting
// preview at mouseup would leave the first click in a no-op limbo where
// caret-color is still transparent. By firing EXIT immediately on
// mousedown, the contenteditable flag flips before the browser starts
// extending the selection, and drag-select works on the very first
// gesture out of preview. DO NOT "fix" this to mouseup/click.
const handlePreviewMousedown = (event) => {
  if (!isPreviewMode.value) return
  // C-40 T-004: a locked tab stays read-only — a click inside the
  // document must not silently unlock it (only View › Lock Document /
  // the palette / the tab context menu unlock).
  if (currentFile.value?.locked) return
  // E-02: right-click (contextmenu) shouldn't exit preview. mousedown
  // fires for button=2 too, so gate on left button.
  if (event && typeof event.button === 'number' && event.button !== 0) return
  if (editor.value?.linkInteraction?.isLinkTarget(event?.target)) return
  const tabId = currentFile.value && currentFile.value.id
  if (tabId) editorStore.EXIT_PREVIEW_MODE(tabId, 'click')
}

// Cmd+\\ handler — preview-aware sidebar toggle. When in preview, the
// chord exits preview AND toggles the sidebar in one gesture (the
// EXIT_PREVIEW_MODE call already restores sidebar visibility per the
// `previewModeOnFinderOpen` pref, so we run TOGGLE_LAYOUT_ENTRY only
// when NOT in preview to avoid flipping the user-restored value back).
// Other key events (arrows, Escape, plain typing) must not exit preview
// per V-M-022 E-05.
const handlePreviewKeydown = (event) => {
  if (!event) return
  // C-29: Cmd/Ctrl+Alt+\ is Split View — only the plain chord is ours.
  const isCmdBackslash =
    event.key === '\\' && (event.metaKey || event.ctrlKey) && !event.altKey
  if (!isCmdBackslash) return
  if (isPreviewMode.value) {
    // C-40 T-004: a locked tab stays read-only — the chord degrades to
    // the plain sidebar toggle instead of exiting the lock.
    if (!currentFile.value?.locked) {
      const tabId = currentFile.value && currentFile.value.id
      if (tabId) {
        editorStore.EXIT_PREVIEW_MODE(tabId, 'cmd-toggle')
        // EXIT already adjusted sidebar per pref; do not double-toggle.
        event.preventDefault()
        return
      }
    }
  }
  // Not in preview (or locked) → plain sidebar toggle.
  layoutStore.TOGGLE_LAYOUT_ENTRY('showSideBar')
  event.preventDefault()
}

// Wrapper keydown entry: the paragraph shortcut wave runs first, then
// the preview Cmd+\ chord. FIX-005/FIX-006.
const handleEditorSurfaceKeydown = (event) => {
  if (unified() && !event.isComposing && (isOsx ? event.metaKey : event.ctrlKey) && !event.altKey && (event.code === 'KeyZ' || event.code === 'KeyY')) {
    event.preventDefault()
    event.stopPropagation()
    if (event.shiftKey || event.code === 'KeyY') handleRedo()
    else handleUndo()
    return
  }
  handleParagraphShortcutKeys(event)
  handleInlineFormatShortcutKeys(event)
  handlePreviewKeydown(event)
}

// START_BLOCK_INLINE_FORMAT_SHORTCUTS
// FIX-SIDEBAR-BOLD-CONFLICT (2026-11-17): the format picker advertises
// Bold ⌘B, but no layer delivered the chord — the native menu used to
// claim plain Cmd+B for the sidebar and swallow it before the webview
// (the sidebar now rides ⇧⌘B, m009_menu.rs). This capture handler is the
// desktop shortcut path for advertised inline formats, mirroring the
// FIX-005/FIX-006 paragraph pattern: physical `code` matching so the
// chord survives non-Latin layouts.
const handleInlineFormatShortcutKeys = (event) => {
  if (!event || event.isComposing) return
  const cmdOrCtrl = isOsx ? event.metaKey : event.ctrlKey
  if (!cmdOrCtrl || event.altKey || event.shiftKey) return
  const target = event.target
  if (!target || !target.closest || !target.closest('.editor-component')) return
  if (target.closest('.ag-block-viewer')) return
  if (isReadOnlySurface.value) return
  if (event.code === 'KeyB') {
    event.preventDefault()
    const muya = editor.value
    if (muya?.contentState) muya.contentState.format('strong')
  }
}
// END_BLOCK_INLINE_FORMAT_SHORTCUTS

// START_BLOCK_PARAGRAPH_SHORTCUTS
// FIX-005/FIX-006 (2026-10-20): the paragraph front menu advertised
// ⇧⌘P duplicate / ⇧⌘N new paragraph / ⇧⌘D delete, and the test plan
// promised Cmd+1–6 → Heading 1–6, but no layer ever dispatched them —
// the native menu intentionally keeps paragraph commands palette-only
// (menu-consistency RENDERER_ONLY_ALLOWLIST), so this capture handler is
// the desktop shortcut path. Canonical bindings follow
// docs/visual-regression-plan.md 13C: duplicate ⇧⌘D, delete ⇧⌘⌫,
// new paragraph ⇧⌘N, headings ⌘1–6; ⇧⌘P stays reserved for the Command
// Palette (UC-025). Physical `code` matching keeps the chords working
// on non-Latin (e.g. Russian) layouts, mirroring the KeyZ undo rule.
const handleParagraphShortcutKeys = (event) => {
  if (!event || event.isComposing) return
  const cmdOrCtrl = isOsx ? event.metaKey : event.ctrlKey
  if (!cmdOrCtrl || event.altKey) return
  // Only chords typed into the WYSIWYG surface itself: not the search
  // bar, not the fullscreen block viewer (it owns its +/−/0/1 keys).
  const target = event.target
  if (!target || !target.closest || !target.closest('.editor-component')) return
  if (target.closest('.ag-block-viewer')) return
  // Read-only surfaces (preview / Split View mirror / locked tab) must
  // not transform the document underneath.
  if (isReadOnlySurface.value) return
  if (event.shiftKey) {
    if (event.code === 'KeyD') {
      event.preventDefault()
      bus.emit('duplicate', 'duplicate')
      return
    }
    if (event.code === 'KeyN') {
      event.preventDefault()
      bus.emit('createParagraph', 'createParagraph')
      return
    }
    if (event.code === 'Backspace') {
      event.preventDefault()
      bus.emit('deleteParagraph', 'deleteParagraph')
      return
    }
    return
  }
  const headingLevel = /^Digit([1-6])$/.exec(event.code)
  if (headingLevel) {
    event.preventDefault()
    bus.emit('paragraph', `heading ${headingLevel[1]}`)
  }
}
// END_BLOCK_PARAGRAPH_SHORTCUTS

// START_CONTRACT: renderFromStore
//   PURPOSE: C-SPLIT-DUAL-EDIT — while Split View is on (either mode) or the full-window source mode owns the document, re-render this muya pane from the tab markdown (debounced: 150 ms, or twice the last render time up to 2 s on heavy documents) as a render-only update under the isRenderingFromStore guard; the external change enters muya's history as exactly one undoable entry (noHistory cursor + commitExternal).
//   INPUTS: { props.splitActive: Boolean, props.markdown: String, sourceCode preference }
//   OUTPUTS: { void }
//   SIDE_EFFECTS: muya setMarkdown (render-only; the change event it dispatches is dropped by the guard in the change listener), history flushPendingExternal + commitExternal.
//   LINKS: .grace/changes/archive/C-STABILIZE-SPLIT-DUAL-EDIT; .grace/changes/archive/C-29 T-222 (superseded mirror); splitView.vue.
// END_CONTRACT: renderFromStore
// START_BLOCK_SPLIT_FOLLOW_SYNC
const FOLLOW_SYNC_DELAY_MS = 150
const FOLLOW_SYNC_MAX_DELAY_MS = 2000
let followSyncTimer = null
let followedMarkdown = null
// Heavy documents: wait at least twice the last render so a typing pause
// shorter than one render never lands in the middle of a stall.
let lastFollowRenderMs = 0
// True while a store-driven re-render is in flight: muya's own change and
// selection events under it are render-only echoes and never reach the
// store (the C-29 static mirror guard, generalized per surface state).
let isRenderingFromStore = false
const followSyncDelay = () =>
  Math.min(FOLLOW_SYNC_MAX_DELAY_MS, Math.max(FOLLOW_SYNC_DELAY_MS, lastFollowRenderMs * 2))

// START_BLOCK_SPLIT_DOCUMENT_HISTORY
const richComposition = createCompositionFence()
let richSerialization = null
const splitSession = () => currentFile.value?.splitSession
const ensureUnified = () => {
  const file = currentFile.value
  const muya = editor.value
  if (!file || !muya || renderedTabId !== file.id || (!props.splitActive && !file.splitSession?.unified)) return
  if (muya.contentState.history.unified) return
  file.splitSession ||= { unified: true, focused: sourceCode.value ? 'source' : 'rich', rich: file.muyaIndexCursor || muya.contentState.getMuyaIndexCursor(), source: null }
  muya.contentState.history.enableUnified(file.markdown, file.splitSession)
  file.history = muya.getHistory()
  richSerialization = muya.getMarkdown()
}
// START_BLOCK_OWNED_SAVE_SNAPSHOT
const unregisterSaveSurface = registerDocumentSurface(() => renderedDocumentOwner, {
  isComposing: () => richComposition.isArmed(),
  isAuthoritative: () => !props.mirror && (props.splitActive || !sourceCode.value) && !sourceFocused(),
  captureCommitted: () => {
    const muya = editor.value
    if (!muya || renderedTabId !== currentFile.value?.id) return null
    const serialized = muya.getMarkdown()
    const file = currentFile.value
    const markdown = preserveSourceSyntax(file.markdown, richSerialization ?? serialized, serialized)
    if (markdown !== file.markdown) {
      if (unified()) muya.contentState.history.commitDocument(markdown, splitSession(), true)
      editorStore.LISTEN_FOR_CONTENT_CHANGE({
        id: file.id,
        markdown,
        wordCount: muya.getWordCount(markdown),
        history: muya.getHistory()
      })
    }
    richSerialization = serialized
    return file.markdown
  }
})
// END_BLOCK_OWNED_SAVE_SNAPSHOT
const flushSplit = () => {
  if (!unified() || !editor.value) return
  editor.value.contentState.history.commitPending()
  if (followSyncTimer) clearTimeout(followSyncTimer)
  followSyncTimer = null
  renderFromStore()
  currentFile.value.history = editor.value.getHistory()
}
const focusSplit = (surface) => {
  if (!unified()) return
  if (splitSession().focused !== surface) {
    if (splitSession().focused === 'rich') splitSession().rich = editor.value.contentState.getMuyaIndexCursor()
    editor.value.contentState.history.commitDocument(currentFile.value.markdown, splitSession())
    flushSplit()
  }
  splitSession().focused = surface
  bus.emit('split:selection-changed')
}
const handleSplitAsset = async ({ image, alt, id, complete }) => {
  if (id !== currentFile.value?.id || isReadOnlySurface.value) return
  try { complete(await imageAction(image, null, alt)) } catch (error) {
    notice.notify({ title: 'Image', message: String(error), type: 'warning' })
  }
}
const handleSourceEdit = ({ id, markdown, selection, cursor, wordCount }) => {
  if (id !== currentFile.value?.id || isReadOnlySurface.value) return
  ensureUnified()
  if (!unified()) return
  const session = splitSession()
  session.source = selection
  session.focused = 'source'
  editor.value.contentState.history.commitDocument(markdown, session, true)
  editorStore.LISTEN_FOR_CONTENT_CHANGE({ id, markdown, muyaIndexCursor: cursor, wordCount, history: editor.value.getHistory() })
  scheduleDocumentDiagnostics(id, markdown)
}
const renderFromStore = () => {
  followSyncTimer = null
  const muya = editor.value
  if (!muya || (!followsStore() && !unified())) return
  const markdown = isMirrorSurface.value ? props.markdown : currentFile.value?.markdown
  if (typeof markdown !== 'string' || markdown === followedMarkdown) return
  if (richComposition.markDeferred()) return
  const surface = muya.container
  const scrollTop = surface?.scrollTop || 0
  const started = performance.now()
  isRenderingFromStore = true
  const session = splitSession()
  let caret = session?.rich
  if (caret && followedMarkdown != null) {
    caret = { anchor: translateAndClamp(caret.anchor, followedMarkdown, markdown), focus: translateAndClamp(caret.focus, followedMarkdown, markdown) }
    session.rich = caret
  }
  if (isMirrorSurface.value) muya.setMarkdown(markdown, null, false)
  else muya.setMarkdown(markdown, null, false, caret, undefined, { renderOnly: true })
  if (unified()) {
    richSerialization = muya.getMarkdown()
    editorStore.UPDATE_SPLIT_OUTLINE({ id: currentFile.value.id, toc: muya.getTOC() })
  }
  writeRenderedIdentity(currentFile.value)
  richSerialization = editor.value.getMarkdown()
  followedMarkdown = markdown
  if (surface) surface.scrollTop = scrollTop
  lastFollowRenderMs = performance.now() - started
  isRenderingFromStore = false
}
const handleSplitBeforeTab = () => {
  if (!unified()) return
  flushSplit()
  const session = splitSession()
  if (session.focused === 'rich') {
    session.rich = editor.value.contentState.getMuyaIndexCursor()
  }
  currentFile.value.history = editor.value.getHistory()
}
const handleSplitCommand = (request) => {
  if (!unified()) return
  request.handled = true
  flushSplit()
  focusEditor()
  request.execute()
}
const guardReadOnlyMutation = event => {
  if (isReadOnlySurface.value) { event.preventDefault(); event.stopPropagation() }
}
const guardReadOnlyClick = event => {
  if (isReadOnlySurface.value && event.target?.closest?.('input[type=checkbox]')) guardReadOnlyMutation(event)
}
const handleRichFocus = () => focusSplit('rich')
const handleRichCompositionStart = () => richComposition.arm()
const handleRichCompositionEnd = () => { if (richComposition.release()) scheduleFollowSync(true) }
// C-EXT-EDIT-PROOF: an ext op routed to the source pane carries its verdict
// correlation in `ack` ({ requestId, opIndex, extensionId, emit }) — the
// source surface answers the backend channel through it (applied verdict or
// honest refusal), so a source-pane edit is never a silent apply + 504.
const routeSource = (command, payload, ack) => {
  if (!sourceFocused()) return false
  bus.emit('split:source-command', { command, payload, ack })
  return true
}
const focusedCopyData = () => {
  if (!sourceFocused()) return editor.value.getCopyData()
  const request = { text: '' }
  bus.emit('split:source-selection', request)
  return request
}
// END_BLOCK_SPLIT_DOCUMENT_HISTORY

const scheduleFollowSync = (immediate = false) => {
  if (followSyncTimer) clearTimeout(followSyncTimer)
  followSyncTimer = null
  if (!followsStore() && !unified()) return
  if (immediate) {
    renderFromStore()
  } else {
    followSyncTimer = setTimeout(renderFromStore, followSyncDelay())
  }
}

watch(() => props.mirror, () => { followedMarkdown = null; scheduleFollowSync(true) })

watch(
  () => [props.splitActive, sourceCode.value],
  () => {
    ensureUnified()
    if (unified() && !props.splitActive) splitSession().focused = sourceCode.value ? 'source' : 'rich'
    lastFollowRenderMs = 0
    scheduleFollowSync(true)
  }
)

watch(
  () => props.markdown,
  () => scheduleFollowSync(false)
)
// END_BLOCK_SPLIT_FOLLOW_SYNC

// START_CONTRACT: reanchorSplit
//   PURPOSE: C-SPLIT-SCROLL-SYNC — on split layout transitions (toggle on/off, width re-activation, divider drag) keep the reading anchor centered in this pane: the caret block when one exists, else the last stable scroll fraction; then align the other pane to the same reading fraction.
//   INPUTS: { props.splitActive: Boolean, props.mirror: Boolean, fallbackFraction: Number|null }
//   OUTPUTS: { void }
//   SIDE_EFFECTS: writes scrollTop on the muya container and, via splitScrollSync.align, on the source pane scroller; both writes are echo-guarded by the controller.
//   LINKS: .grace/changes/archive/C-SPLIT-SCROLL-SYNC T-302; util/splitScrollSync.js; the muya scroll listener that stashes lastSurfaceFraction.
// END_CONTRACT: reanchorSplit
// START_BLOCK_SPLIT_ANCHOR_SYNC
let anchorWidthObserver = null
// Last fraction seen on a real scroll of this surface — the pre-transition
// reading position for the no-caret fallback. Reading it from the scroll
// listener (not from the watcher) guarantees it reflects the OLD layout.
let lastSurfaceFraction = null

const afterSplitLayout = (fn) => {
  // Two frames: the re-wrap from the flex change settles before we measure.
  nextTick(() => requestAnimationFrame(() => requestAnimationFrame(fn)))
}

const caretContentOffset = (surface) => {
  const sel = window.getSelection()
  if (!sel || sel.rangeCount === 0) return null
  const range = sel.getRangeAt(0)
  if (!range.startContainer || !surface.contains(range.startContainer)) return null
  const rect = range.getBoundingClientRect()
  let top = rect && Number.isFinite(rect.top) ? rect.top : NaN
  if (!Number.isFinite(top)) {
    const rects = range.getClientRects()
    if (rects && rects.length > 0) top = rects[0].top
  }
  if (!Number.isFinite(top)) return null
  // Only a caret inside (or near) the viewport anchors the transition —
  // an out-of-view caret (e.g. parked at the document start while the
  // reader is mid-document) must not teleport the reading position.
  const topInSurface = top - surface.getBoundingClientRect().top
  if (topInSurface < -64 || topInSurface > surface.clientHeight + 64) return null
  return contentOffsetOfRect(surface, { top })
}

const reanchorSplit = (fallbackFraction = null) => {
  const surface = editor.value?.container
  if (!surface) return
  if (isMirrorSurface.value) {
    // Source-mode split: the editable CodeMirror pane owns the anchor; this
    // mirror surface only follows its reading fraction.
    splitScrollSync.align('rich', splitScrollSync.fractionOf('source') ?? 0)
    return
  }
  const caretOffset = caretContentOffset(surface)
  if (caretOffset !== null) {
    surface.scrollTop = computeAnchorTarget({
      anchorOffset: caretOffset,
      viewportHeight: surface.clientHeight,
      scrollHeight: surface.scrollHeight
    })
  } else if (fallbackFraction !== null) {
    setScrollFraction(surface, fallbackFraction)
  }
  splitScrollSync.align('source', scrollFraction(surface))
}

const observeAnchorWidth = () => {
  const surface = editor.value?.container
  if (!surface || typeof ResizeObserver !== 'function') return
  let lastWidth = surface.clientWidth
  anchorWidthObserver = new ResizeObserver(() => {
    const width = surface.clientWidth
    if (width === lastWidth) return
    lastWidth = width
    if (!props.splitActive) return
    // Divider drag / pane re-wrap: keep the anchor visible continuously.
    reanchorSplit(scrollFraction(surface))
  })
  anchorWidthObserver.observe(surface)
}

watch(
  () => props.splitActive,
  () => {
    afterSplitLayout(() => reanchorSplit(lastSurfaceFraction))
  }
)
// END_BLOCK_SPLIT_ANCHOR_SYNC

// Watchers
watch(typewriter, (value) => {
  if (value) {
    scrollToCursor()
  }
})

watch(focus, (value) => {
  if (editor.value) {
    editor.value.setFocusMode(value)
  }
})

watch(fontSize, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setFont({ fontSize: value })
  }
})

watch(lineHeight, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setFont({ lineHeight: value })
  }
})

watch(preferLooseListItem, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({
      preferLooseListItem: value
    })
  }
})

watch(tabSize, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setTabSize(value)
  }
})

watch(theme, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    // Agreement：Any black series theme needs to contain dark `word`.
    if (/dark/i.test(value)) {
      editor.value.setOptions(
        {
          mermaidTheme: 'dark',
          vegaTheme: 'dark'
        },
        true
      )
    } else {
      editor.value.setOptions(
        {
          mermaidTheme: 'default',
          vegaTheme: 'latimes'
        },
        true
      )
    }
  }
})

watch(sequenceTheme, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ sequenceTheme: value }, true)
  }
})

watch(listIndentation, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setListIndentation(value)
  }
})

watch(frontmatterType, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ frontmatterType: value })
  }
})

watch(frontmatterProperties, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ frontmatterProperties: value }, true)
  }
})

watch(superSubScript, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ superSubScript: value }, true)
  }
})

watch(footnote, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ footnote: value }, true)
    // START_BLOCK_FOOTNOTE_TAB_CACHE_INVALIDATION
    // Background tabs still carry blocks from the previous grammar.
    // Their Markdown/source cursor/history remain available for activation.
    // Also needed when this is the read-only Split View mirror: cache
    // invalidation never writes source content or changes its save state.
    for (const tab of editorStore.tabs) delete tab.blocks
    // END_BLOCK_FOOTNOTE_TAB_CACHE_INVALIDATION
  }
})

watch(mathEnabled, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ math: value }, true)
  }
})

watch(isHtmlEnabled, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ disableHtml: !value }, true)
  }
})

watch(isGitlabCompatibilityEnabled, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ isGitlabCompatibilityEnabled: value }, true)
  }
})

watch(hideQuickInsertHint, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ hideQuickInsertHint: value })
  }
})

watch(editorLineWidth, (value, oldValue) => {
  if (value !== oldValue) {
    setEditorWidth(value)
  }
})

// C-PAGE-WIDTH-TABLES T-007: the Tables-tab default mode re-renders so
// every table without an explicit choice re-resolves its mode (the
// explicit per-table choices in muya.tableResize.modes are untouched).
watch(tableFullWidthDefault, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ tableFullWidthDefault: value }, true)
  }
})

// The «Remember column sizes» switch only gates the persistence bridge —
// no re-render, the live session layout is untouched.
watch(rememberTableColumnSizes, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ rememberTableColumnSizes: value })
  }
})

watch(wrapCodeBlocks, (value, oldValue) => {
  if (value !== oldValue) {
    setWrapCodeBlocks(value)
    // C-38 T-005: the wrap mode flips .ag-code-content white-space via CSS
    // only — no muya re-render — so re-measure the line-number gutters
    // explicitly (heights are cleared back to natural rows when wrap is off).
    if (editor.value) {
      editor.value.refreshCodeBlockLineNumbers()
    }
  }
})

watch(autoPairBracket, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ autoPairBracket: value })
  }
})

watch(autoPairMarkdownSyntax, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ autoPairMarkdownSyntax: value })
  }
})

watch(autoPairQuote, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ autoPairQuote: value })
  }
})

watch(trimUnnecessaryCodeBlockEmptyLines, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ trimUnnecessaryCodeBlockEmptyLines: value })
  }
})

watch(bulletListMarker, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ bulletListMarker: value })
  }
})

watch(orderListDelimiter, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ orderListDelimiter: value })
  }
})

watch(hideLinkPopup, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ hideLinkPopup: value })
  }
})

watch(autoCheck, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ autoCheck: value })
  }
})

watch(codeFontSize, (value, oldValue) => {
  if (value !== oldValue) {
    addCommonStyle({
      codeFontSize: value,
      codeFontFamily: codeFontFamily.value,
      hideScrollbar: hideScrollbar.value
    })
    // C-38 T-005: CSS-only change again — wrapped lines change height, so
    // the measured gutters must be recomputed.
    if (editor.value) {
      editor.value.refreshCodeBlockLineNumbers()
    }
  }
})

watch(codeBlockLineNumbers, (value, oldValue) => {
  if (value !== oldValue && editor.value) {
    editor.value.setOptions({ codeBlockLineNumbers: value }, true)
  }
})

watch(codeFontFamily, (value, oldValue) => {
  if (value !== oldValue) {
    addCommonStyle({
      codeFontSize: codeFontSize.value,
      codeFontFamily: value,
      hideScrollbar: hideScrollbar.value
    })
  }
})

watch(hideScrollbar, (value, oldValue) => {
  if (value !== oldValue) {
    addCommonStyle({
      codeFontSize: codeFontSize.value,
      codeFontFamily: codeFontFamily.value,
      hideScrollbar: value
    })
  }
})

watch(spellcheckerEnabled, (value, oldValue) => {
  if (value !== oldValue) {
    // Set Muya's spellcheck container attribute.
    editor.value.setOptions({ spellcheckEnabled: value })

    // Disable native spell checker
    if (value) {
      spellchecker.activateSpellchecker(spellcheckerLanguage.value)
    } else {
      spellchecker.deactivateSpellchecker()
    }
  }
})

watch(spellcheckerNoUnderline, (value, oldValue) => {
  if (value !== oldValue) {
    // Set Muya's spellcheck container attribute.
    editor.value.setOptions({ spellcheckEnabled: !value })
  }
})

watch(spellcheckerLanguage, (value, oldValue) => {
  if (value !== oldValue) {
    spellchecker.lang = value
  }
})

// START_BLOCK_FLOAT_TOOLS_TEARDOWN
// FIX-IMAGE-TOOLBAR-RESIDUE (external tester, 2026-11-16): closing the
// last tab leaves currentFile null and the previous watch skipped the
// hide on that falsy transition — the muya float overlays (format/image
// toolbars and the transformer's resize circles, all registered in
// keyboard.shownFloat) lingered over the home screen and survived file
// reopen. Every real currentFile transition now clears them.
watch(currentFile, (value, oldValue) => {
  if (value && value !== oldValue) {
    scrollToCursor(0)
  }
  if (value !== oldValue && editor.value) {
    editor.value.hideAllFloatTools()
  }
})
// END_BLOCK_FLOAT_TOOLS_TEARDOWN

watch(sourceCode, (value, oldValue) => {
  if (value && value !== oldValue) {
    if (editor.value) {
      editor.value.hideAllFloatTools()
    }
  }
})

// A lifetime/path/mode change invalidates delayed link work even when an
// identical-text tab switch does not need a Muya document import.
watch(() => [currentFile.value?.id, currentFile.value?.documentToken, currentFile.value?.pathname, sourceCode.value, props.mirror], () => {
  editor.value?.linkInteraction?.invalidate('owner')
}, { flush: 'sync' })

// Methods
const photoCreatorClick = (url) => {
  window.electron.shell.openExternal(url)
}

const jumpClick = (linkInfo, epoch, sourceMuya) => {
  const file = currentFile.value
  if (!linkInfo?.href || !sourceMuya || sourceMuya !== editor.value ||
      epoch !== sourceMuya.linkInteraction?.epoch || isMirrorSurface.value || isDiffMode.value ||
      (!props.splitActive && sourceCode.value) || sourceFocused() || !file?.id ||
      renderedTabId !== file.id || renderedDocumentOwner?.documentToken !== documentOwner(file).documentToken ||
      editorStore.documentWindowClosing || richComposition.isArmed()) return false
  editorStore.FORMAT_LINK_CLICK({ data: { href: linkInfo.href }, dirname: file.pathname ? window.path.dirname(file.pathname) : '' })
  return true
}

const imagePathAutoComplete = async (src) => {
  // The store returns display-ready items ({text, iconClass}); the old
  // f.type/f.file mapping produced "undefined" entries (latent breakage
  // from the Tauri store rewrite) — pass them through.
  return editorStore.ASK_FOR_IMAGE_AUTO_PATH(src)
}

// C-20: link-destination autocomplete (markdown files + directories).
const filePathAutoComplete = async (src) => {
  return editorStore.ASK_FOR_FILE_PATH(src, { exts: ['md', 'markdown'] })
}

const imageAction = async (image, id, alt = '') => {
  // TODO(Refactor): Refactor this method.
  const { filename, pathname: currentPathname } = currentFile.value

  // Save an image relative to the file if the relative image directory include the filename variable.
  // The image is save relative to the root folder without a variable.
  const saveRelativeToFile = () => {
    return /\${filename}/.test(imageRelativeDirectoryName.value)
  }

  // Figure out the current working directory.
  const isTabSavedOnDisk = !!currentPathname
  let relativeBasePath = isTabSavedOnDisk ? window.path.dirname(currentPathname) : null
  if (isTabSavedOnDisk && !saveRelativeToFile() && projectTree.value) {
    const { pathname: rootPath } = projectTree.value
    if (rootPath && window.fileUtils.isChildOfDirectory(rootPath, currentPathname)) {
      // Save assets relative to root directory.
      relativeBasePath = rootPath
    }
  }

  const getResolvedImagePath = (imagePath) => {
    const replacement = isTabSavedOnDisk
      ? // Filename w/o extension
        filename.replace(/\.[^/.]+$/, '')
      : ''
    return imagePath.replace(/\${filename}/g, replacement)
  }

  // Resolved only when used: the relative-folder path never needs it.
  const globalImageFolder = () =>
    resolveImageFolder(getResolvedImagePath(imageFolderPath.value), window.marktext?.paths?.userDataPath)
  const resolvedImageRelativeDirectoryName = getResolvedImagePath(imageRelativeDirectoryName.value)
  const useRelativeFolder = isTabSavedOnDisk && imagePreferRelativeDirectory.value
  // C-24: write straight into the document's relative folder (no staging copy
  // in the global folder) and return a document-relative path.
  const saveGlobally = (input) => moveImageToFolder(currentPathname, input, globalImageFolder())
  const saveImage = (input) =>
    useRelativeFolder
      ? saveImageWithFolderAccess({
        save: () => saveImageToRelativeFolder(relativeBasePath, resolvedImageRelativeDirectoryName, currentPathname, input),
        fallback: () => saveGlobally(input),
        dir: relativeBasePath,
        target: window.path.resolve(relativeBasePath, resolvedImageRelativeDirectoryName || 'assets'),
        isAppStore: preferencesStore.buildCapabilities?.mode === 'app-store',
        requestAccess: async (dir) => {
          const { invoke } = await import('@tauri-apps/api/core')
          return invoke('mt_grant_folder_access', { dir })
        },
        notify: (message) => notice.notify({ title: 'Image', type: 'warning', message })
      })
      : saveGlobally(input)
  let destImagePath = ''
  switch (imageInsertAction.value) {
    case 'upload': {
      try {
        // 传入完整的首选项状态对象，避免对不存在的 .value 解引用
        destImagePath = await uploadImage(currentPathname, image, preferencesStore.$state)
      } catch (err) {
        notice.notify({
          title: 'Upload Image',
          type: 'warning',
          message: err
        })
        destImagePath = await moveImageToFolder(currentPathname, image, globalImageFolder())
      }
      break
    }
    case 'folder': {
      destImagePath = await saveImage(image)
      break
    }
    case 'path': {
      if (typeof image === 'string') {
        // Input is a local path.
        destImagePath = image
      } else {
        // Binary input (pasted bitmap) has no path of its own: save it.
        destImagePath = await saveImage(image)
      }
      break
    }
  }

  if (id && sourceCode.value) {
    bus.emit('image-action', {
      id,
      result: destImagePath,
      alt
    })
  }
  return destImagePath
}

const imagePathPicker = () => {
  return editorStore.ASK_FOR_IMAGE_PATH()
}

const switchSpellcheckLanguage = (languageCode) => {
  const { isEnabled } = spellchecker

  // This method is also called from bus, so validate state before continuing.
  if (!isEnabled) {
    throw new Error(t('editor.spellcheck.disabledError'))
  }

  spellchecker
    .switchLanguage(languageCode)
    .then((langCode) => {
      if (!langCode) {
        // Unable to switch language due to missing dictionary. The spell checker is now in an invalid state.
        notice.notify({
          title: t('editor.spellcheck.title'),
          type: 'warning',
          message: t('editor.spellcheck.languageMissing', { languageCode })
        })
      }
    })
    .catch((error) => {
      log.error(t('editor.spellcheck.errorSwitchingLanguage', { languageCode }))
      log.error(error)

      notice.notify({
        title: t('editor.spellcheck.title'),
        type: 'error',
        message: t('editor.spellcheck.switchError', { languageCode, error: error.message })
      })
    })
}

const handleInvalidateImageCache = () => {
  if (editor.value) {
    editor.value.invalidateImageCache()
  }
}

const openSpellcheckerLanguageCommand = () => {
  if (!isOsx) {
    bus.emit('show-command-palette', switchLanguageCommand)
  }
}

const replaceMisspelling = ({ word, replacement }) => {
  if (editor.value) {
    editor.value._replaceCurrentWordInlineUnsafe(word, replacement)
  }
}

const handleUndo = () => {
  if (isReadOnlySurface.value) return
  flushSplit()
  if (editor.value) {
    editor.value.undo()
    if (unified()) {
      const meta = editor.value.contentState.history.stack[editor.value.contentState.history.index]?.meta
      if (meta) Object.assign(splitSession(), { rich: meta.rich, source: meta.source })
      bus.emit('split:history-restored', meta)
      if (!sourceFocused()) editor.value.focus()
    }
  }
}

const handleRedo = () => {
  if (isReadOnlySurface.value) return
  flushSplit()
  if (editor.value) {
    editor.value.redo()
    if (unified()) {
      const meta = editor.value.contentState.history.stack[editor.value.contentState.history.index]?.meta
      if (meta) Object.assign(splitSession(), { rich: meta.rich, source: meta.source })
      bus.emit('split:history-restored', meta)
      if (!sourceFocused()) editor.value.focus()
    }
  }
}

const handleSelectAll = () => {
  if (routeSource('selectAll')) return
  if (sourceCode.value && !props.splitActive) {
    return
  }

  const activeElement = document.activeElement
  const nodeName = activeElement.nodeName
  if (nodeName === 'INPUT' || nodeName === 'TEXTAREA') {
    if (typeof activeElement.select === 'function') {
      activeElement.select()
    }
    return
  }

  if (editor.value) {
    editor.value.selectAll()
  }
}

// Custom copyAsRich copyAsHtml pasteAsPlainText
const handleCopyPaste = (type) => {
  if (sourceFocused()) {
    if (type === 'pasteAsPlainText') { bus.emit('split:source-command', { command: 'pasteAsPlainText' }); return }
    return handleCopyAsHtml()
  }
  if (editor.value) {
    editor.value[type]()
  }
}

// START_CONTRACT: handleCopyAsHtml
//   PURPOSE: Put the selection (or whole document when nothing is selected) on the clipboard as rich HTML for email paste.
//   INPUTS: { optional owner - require the exact rendered tab-menu target; reads Muya selection state (range / table cells / image) }
//   OUTPUTS: { Promise<void> - resolves after the clipboard write attempt }
//   SIDE_EFFECTS: Regenerates HTML from the markdown via muya's marked (editor options), sanitizes with DOMPurify EXPORT config, writes text/html + text/plain via the native clipboard-manager plugin; on plugin failure warns, notifies, and retries through Muya's execCommand copy event if the editor is still alive.
//   LINKS: C-3; .grace/graph/runtime.xml M-011 fn-handleCopyAsHtml; commands/index.js edit.copy-as-html
// END_CONTRACT: handleCopyAsHtml
// START_BLOCK_COPY_AS_HTML
const matchesRenderedCopy = (owner) => {
  if (!owner) return true
  const file = currentFile.value
  return !isMirrorSurface.value && !editorStore.documentWindowClosing &&
    renderedTabId === owner.id && renderedDocumentOwner?.documentToken === owner.documentToken &&
    file?.documentToken === owner.documentToken && file?.pathname === owner.pathname
}

const handleCopyAsHtml = async (owner) => {
  const ed = editor.value
  if (!ed || !matchesRenderedCopy(owner)) return
  // Markdown text of whatever is selected — DOM range, table cells,
  // or image (muya getCopyData mirrors the copy handlers' special
  // cases). Falls back to the whole document when nothing is selected.
  const selectionData = focusedCopyData()
  const hasSelection = !!(selectionData && selectionData.text)
  const text = hasSelection ? selectionData.text : ed.getMarkdown()
  if (!text) return
  const [{ default: marked }, { sanitize }, { EXPORT_DOMPURIFY_CONFIG }] =
    await Promise.all([
      import('muya/lib/parser/marked'),
      import('muya/lib/utils'),
      import('muya/lib/config')
    ])
  // One pipeline for every path: marked with the editor's muya options
  // (superSubScript/footnote/... respected), then DOMPurify — Markdown
  // may contain raw HTML blocks, so never write unsanitized markup.
  const html = sanitize(marked(text, ed.options), EXPORT_DOMPURIFY_CONFIG, false)
  try {
    // Native write works from menu events where no webview user
    // gesture exists (execCommand would be denied there).
    const { writeHtml } = await import('@tauri-apps/plugin-clipboard-manager')
    await writeHtml(html, text)
  } catch (e) {
    console.warn(
      `[Editor][handleCopyAsHtml][BLOCK_COPY_AS_HTML] native writeHtml failed, falling back to execCommand copy: ${e}`
    )
    // execCommand only works under a webview gesture (command palette);
    // from the menu it will silently no-op, so always tell the user.
    notice.notify({ title: t('error.copyError'), type: 'warning' })
    if (editor.value && matchesRenderedCopy(owner)) {
      editor.value.copyAsRich()
    }
  }
}
// END_BLOCK_COPY_AS_HTML

// START_CONTRACT: copyRenderedAsPlainText
//   PURPOSE: Shared C-12/C-32 pipeline — render the selection (or whole document) through marked + DOMPurify EXPORT and write convert(html) as the single text/plain flavor.
//   INPUTS: { convert: (html: string) => string - HTML → plain text; marker: string - log anchor of the calling handler; markedOptions: object - extra marked render hooks over the editor options }
//   OUTPUTS: { Promise<void> - resolves after the clipboard write attempt }
//   SIDE_EFFECTS: Native clipboard-manager writeText; any render or write failure warns with `${marker} copy failed` and notifies.
//   LINKS: C-12 handleCopyAsPlainText; C-32 handleCopyAsStructuredText; C-3 handleCopyAsHtml (same render pipeline)
// END_CONTRACT: copyRenderedAsPlainText
const copyRenderedAsPlainText = async (convert, marker, markedOptions = null) => {
  const ed = editor.value
  if (!ed) return
  const selectionData = focusedCopyData()
  const text = selectionData && selectionData.text ? selectionData.text : ed.getMarkdown()
  if (!text) return
  try {
    const [{ default: marked }, { sanitize }, { EXPORT_DOMPURIFY_CONFIG }] = await Promise.all([
      import('muya/lib/parser/marked'),
      import('muya/lib/utils'),
      import('muya/lib/config')
    ])
    const options = markedOptions ? { ...ed.options, ...markedOptions } : ed.options
    const plain = convert(sanitize(marked(text, options), EXPORT_DOMPURIFY_CONFIG, false))
    if (!plain) return
    const { writeText } = await import('@tauri-apps/plugin-clipboard-manager')
    await writeText(plain)
  } catch (e) {
    console.warn(`${marker} copy failed: ${e}`)
    notice.notify({ title: t('error.copyError'), type: 'warning' })
  }
}

// START_CONTRACT: handleCopyAsPlainText
//   PURPOSE: Put the selection (or whole document) on the clipboard as markup-free plain text — no HTML tags, no Markdown syntax.
//   INPUTS: { none - reads Muya selection state via getCopyData }
//   OUTPUTS: { Promise<void> - resolves after the clipboard write attempt }
//   SIDE_EFFECTS: copyRenderedAsPlainText with a textContent extraction; failure warns with the anchored marker and notifies.
//   LINKS: C-12; C-3 handleCopyAsHtml (shared pipeline); commands/index.js edit.copy-as-plain-text
// END_CONTRACT: handleCopyAsPlainText
// START_BLOCK_COPY_AS_PLAIN_TEXT
const handleCopyAsPlainText = () =>
  copyRenderedAsPlainText((html) => {
    // marked emits newlines between block elements, so textContent keeps
    // block separation while every tag and Markdown marker disappears.
    // Hard breaks (<br>, incl. the literal <br/> muya stores in table
    // cells) must become newlines BEFORE parsing — textContent drops <br>
    // and would glue the surrounding words together.
    const doc = new DOMParser().parseFromString(html.replace(/<br\b[^>]*>/gi, '\n'), 'text/html')
    return doc.body.textContent.replace(/\n{3,}/g, '\n\n').trim()
  }, '[Editor][handleCopyAsPlainText][BLOCK_COPY_AS_PLAIN_TEXT]')
// END_BLOCK_COPY_AS_PLAIN_TEXT

// START_CONTRACT: handleCopyAsStructuredText
//   PURPOSE: Put the selection (or whole document) on the clipboard as plain text that keeps the document structure.
//   INPUTS: { optional owner - require the exact rendered tab-menu target; reads Muya selection state via getCopyData }
//   OUTPUTS: { Promise<void> - resolves after the clipboard write attempt }
//   SIDE_EFFECTS: copyRenderedAsPlainText with util/structuredText.js htmlToStructuredText; failure warns with the anchored marker and notifies.
//   LINKS: C-32; util/structuredText.js; C-12 handleCopyAsPlainText; commands/index.js edit.copy-as-structured-text
// END_CONTRACT: handleCopyAsStructuredText
// START_BLOCK_COPY_AS_STRUCTURED_TEXT
const handleCopyAsStructuredText = (owner) => {
  if (!matchesRenderedCopy(owner)) return
  return copyRenderedAsPlainText(
    htmlToStructuredText,
    '[Editor][handleCopyAsStructuredText][BLOCK_COPY_AS_STRUCTURED_TEXT]',
    structuredMarkedOptions
  )
}
// END_BLOCK_COPY_AS_STRUCTURED_TEXT

// START_CONTRACT: handleCopyAsMarkdown
//   PURPOSE: Put the selection (or whole document) on the clipboard as raw Markdown text — the document flavor of R-2's copy-document tools (C-40 T-004).
//   INPUTS: { none - reads the focused selection and owned document text }
//   OUTPUTS: { Promise<void> - resolves after the clipboard write attempt }
//   SIDE_EFFECTS: Native clipboard-manager writeText; failure warns with the anchored marker and notifies.
//   LINKS: C-40 T-004; commands/index.js edit.copy-as-markdown; contextMenu/tabs copyAsMarkdown (whole-document flavor over the tab markdown).
// END_CONTRACT: handleCopyAsMarkdown
// START_BLOCK_COPY_AS_MARKDOWN
const handleCopyAsMarkdown = async () => {
  const ed = editor.value
  if (!ed) return
  const selectionData = focusedCopyData()
  const file = currentFile.value
  let text = selectionData?.text
  if (!text && file?.id && renderedTabId === file.id) {
    text = file.markdown
    if (!sourceFocused() && !richComposition.isArmed()) {
      const serialized = ed.getMarkdown()
      text = preserveSourceSyntax(text, richSerialization ?? serialized, serialized)
    }
  } else if (!text && !file?.id) {
    text = ed.getMarkdown()
  }
  if (!text) return
  try {
    const { writeText } = await import('@tauri-apps/plugin-clipboard-manager')
    await writeText(text)
  } catch (e) {
    console.warn(`[Editor][handleCopyAsMarkdown][BLOCK_COPY_AS_MARKDOWN] copy failed: ${e}`)
    notice.notify({ title: t('error.copyError'), type: 'warning' })
  }
}
// END_BLOCK_COPY_AS_MARKDOWN

// START_CONTRACT: handleDiagramExportAction
//   PURPOSE: C-56 — let a rendered diagram (```mermaid → Pele) or chart (```vega-lite) block leave Mark as a picture: copied to the clipboard as a 2× PNG, or saved to disk as PNG/SVG.
//   INPUTS: { action: 'copyImage' | 'savePng' | 'saveSvg', element: Element - anything inside the exportable block (context-menu target), the live preview div (the block viewer dispatch) or the figure itself (the C-56 T-005 corner-pill Copy-as-image dispatch) }
//   OUTPUTS: { Promise<void> - resolves after the transport attempt; never rejects }
//   SIDE_EFFECTS: Native clipboard-manager writeImage (2× PNG); plugin-dialog save + fs write (binary PNG / text SVG); success/failure notices; failures and cancels warn with the anchored marker and write nothing (corner-5).
//   LINKS: C-56 R-1..R-5 + T-005 (the corner pill); muya/lib/utils/diagramExport (buildStandaloneSvg/rasterizeSvg/suggestFileName/nearestHeadingText); ui/blockViewer muya-diagram-export; muya clickEvent START_BLOCK_TOOLBAR_CLICK; clipboard-manager:allow-write-image capability.
// END_CONTRACT: handleDiagramExportAction
// START_BLOCK_DIAGRAM_EXPORT
const DIAGRAM_EXPORT_MARKER = '[Editor][handleDiagramExportAction][BLOCK_DIAGRAM_EXPORT]'

// 1-based index of the figure among the exportable blocks of the document
// (the <doc>-diagram-N fallback name, corner-6).
const diagramIndexInDoc = (figure) => {
  const root = figure.closest
    ? figure.closest('#ag-editor-id') || figure.parentElement
    : figure.parentElement
  if (!root || typeof root.querySelectorAll !== 'function') return 1
  const figures = Array.from(root.querySelectorAll(EXPORTABLE_FIGURE_SELECTOR))
  const index = figures.indexOf(figure)
  return index >= 0 ? index + 1 : 1
}

// C-70: 1-based index of a table figure among the document's tables (the
// <doc>-table-N fallback name).
const tableIndexInDoc = (figure) => {
  const root = figure && figure.closest ? figure.closest('#ag-editor-id') : null
  if (!root) return 1
  const figures = Array.from(root.querySelectorAll(TABLE_EXPORT_FIGURE_SELECTOR))
  const index = figures.indexOf(figure)
  return index >= 0 ? index + 1 : 1
}

// The picture source of the block: a C-56 diagram SVG made standalone, or
// (C-70) a table drawn from its live layout. null → nothing to export.
const resolveExportPicture = (element) => {
  const isTable = !!(element.closest && element.closest(TABLE_EXPORT_FIGURE_SELECTOR)) ||
    element.tagName === 'TABLE'
  if (isTable) {
    const table = resolveTableExportTable(element)
    const built = table ? buildTableSvg(table) : null
    if (!built) return null
    const figure = table.closest('figure')
    return { standalone: built.svg, figure, index: tableIndexInDoc(figure), noun: 'table' }
  }
  const svg = diagramExportSvg(element)
  if (!svg) return null
  const figure = svg.closest('figure')
  return { svgEl: svg, figure, index: diagramIndexInDoc(figure), noun: 'diagram' }
}

const handleDiagramExportAction = async ({ action, element } = {}) => {
  if (!action || !element) return
  if (!editor.value) return
  const picture = resolveExportPicture(element)
  if (!picture) {
    // Never-rendered blocks never reach here from the disabled menu items;
    // the viewer dispatches only rendered clones — defensive, not silent.
    console.warn(`${DIAGRAM_EXPORT_MARKER} no rendered svg, action ignored`, { action })
    return
  }
  const { figure } = picture
  const standaloneOf = () => picture.standalone || buildStandaloneSvg(picture.svgEl)

  if (action === 'copyImage') {
    try {
      const standalone = standaloneOf()
      if (!standalone) return
      const { bytes, width, height } = await rasterizeSvg(standalone, { scale: 2 })
      const { writeImage } = await import('@tauri-apps/plugin-clipboard-manager')
      await writeImage(bytes)
      // A table rides the same export path; the notice must not call it a
      // diagram (owner live smoke 2026-11-05).
      const fromTable = figure && figure.dataset && figure.dataset.role === 'TABLE'
      notice.notify({
        title: t(fromTable ? 'editor.tableExport.title' : 'editor.diagramExport.title'),
        message: t(fromTable ? 'editor.tableExport.copied' : 'editor.diagramExport.copied')
      })
      console.debug(`${DIAGRAM_EXPORT_MARKER} copied png`, { width, height })
    } catch (e) {
      // corner-5: rejected clipboard write → failure notice + marker, no
      // unhandled rejection.
      console.warn(`${DIAGRAM_EXPORT_MARKER} copy failed: ${e}`)
      notice.notify({
        title: t('editor.diagramExport.title'),
        type: 'warning',
        message: t('editor.diagramExport.copyFailed')
      })
    }
    return
  }

  const kind = action === 'saveSvg' ? 'svg' : 'png'
  try {
    const standalone = standaloneOf()
    if (!standalone) return
    const fileName = suggestFileName({
      headingText: nearestHeadingText(figure),
      // An unsaved tab's display name (Untitled-N) is not a document name.
      docName: currentFile.value && currentFile.value.pathname ? currentFile.value.filename : '',
      index: picture.index,
      ext: kind,
      noun: picture.noun
    })
    const { save } = await import('@tauri-apps/plugin-dialog')
    // The user-selected path is the sandbox-safe write target (works in
    // the App Store build, corner-7 — no new entitlement involved).
    const filePath = await save({
      title: t('editor.diagramExport.title'),
      defaultPath: fileName,
      filters: [{ name: kind.toUpperCase(), extensions: [kind] }]
    })
    if (!filePath) return
    if (kind === 'svg') {
      await window.fileUtils.writeFile(filePath, standalone)
    } else {
      const { bytes } = await rasterizeSvg(standalone, { scale: 2 })
      await window.fileUtils.writeFile(filePath, bytes, 'binary')
    }
    notice.notify({
      title: t('store.editor.exportSuccessTitle'),
      message: t('store.editor.exportSuccessMessage', {
        name: window.path.basename(filePath)
      })
    })
    console.debug(`${DIAGRAM_EXPORT_MARKER} saved ${kind}`, { filePath })
  } catch (e) {
    console.warn(`${DIAGRAM_EXPORT_MARKER} save failed: ${e}`)
    notice.notify({
      title: t('editor.diagramExport.title'),
      type: 'warning',
      message: t('editor.diagramExport.saveFailed')
    })
  }
}
// END_BLOCK_DIAGRAM_EXPORT

// START_CONTRACT: handleImageCopyAction
//   PURPOSE: C-56 T-006 — put an already-inserted ![](…) image back on the clipboard as a picture (PNG).
//   INPUTS: { imageInfo: object - muya image info whose token.attrs.src is the raw Markdown source (from the image toolbar dispatch or the context-menu item) }
//   OUTPUTS: { Promise<void> - resolves after the transport attempt; never rejects }
//   SIDE_EFFECTS: Local images read through the existing read-binary bridge (window.__markImageLoader — the same mt::fs::read_binary path the display uses; no new fs scope); remote http(s) images fetched; non-PNG bytes re-encoded on a canvas at natural size; clipboard-manager writeImage; the T-002 «Copied» toast or the existing «Could not copy the image» failure notice with the anchored marker (CORS/network/decode failures never reject).
//   LINKS: C-56 T-006; muya ui/imageToolbar (muya-image-copy dispatch); muya/lib/utils/diagramExport resolveImageCopySource/imageCopyPngBytes; clipboard-manager:allow-write-image (the T-002 capability — nothing new).
// END_CONTRACT: handleImageCopyAction
// START_BLOCK_IMAGE_COPY
const IMAGE_COPY_MARKER = '[Editor][handleImageCopyAction][BLOCK_IMAGE_COPY]'

// Bytes + content type of a classified source. Local reads go through the
// existing binary bridge: __markImageLoader wraps the exact mt::fs::
// read_binary bytes in a blob: URL, and fetching that URL in-page returns
// the identical bytes (CSP blocks file:// img-src, so the bridge is the
// only reader — same one the display uses).
const readImageCopyBytes = async (source) => {
  if (source.kind === 'data') {
    return { bytes: source.bytes, mime: source.mime }
  }
  if (source.kind === 'remote') {
    // A CORS rejection or network failure rejects here → the shared
    // catch-all notice below (never an unhandled rejection).
    const response = await fetch(source.url)
    if (!response.ok) {
      throw new Error(`HTTP ${response.status}`)
    }
    const blob = await response.blob()
    return { bytes: new Uint8Array(await blob.arrayBuffer()), mime: blob.type || 'image/png' }
  }
  if (typeof window.__markImageLoader !== 'function') {
    throw new Error('no binary image reader available')
  }
  const blobUrl = await window.__markImageLoader(source.path)
  try {
    const blob = await (await fetch(blobUrl)).blob()
    return { bytes: new Uint8Array(await blob.arrayBuffer()), mime: blob.type || '' }
  } finally {
    if (typeof URL !== 'undefined' && typeof URL.revokeObjectURL === 'function') {
      URL.revokeObjectURL(blobUrl)
    }
  }
}

const handleImageCopyAction = async ({ imageInfo } = {}) => {
  if (!editor.value) return
  const rawSrc = imageInfo && imageInfo.token && imageInfo.token.attrs
    ? imageInfo.token.attrs.src
    : ''
  try {
    const source = resolveImageCopySource(rawSrc, {
      docPath: currentFile.value && currentFile.value.pathname ? currentFile.value.pathname : ''
    })
    if (!source) {
      throw new Error('unresolvable image source')
    }
    const { bytes, mime } = await readImageCopyBytes(source)
    if (!bytes || bytes.length === 0) {
      throw new Error('empty image bytes')
    }
    // PNG bytes pass through untouched; every other format is re-encoded
    // on a canvas at natural size (muya util).
    const { bytes: pngBytes } = await imageCopyPngBytes(bytes, { mime })
    const { writeImage } = await import('@tauri-apps/plugin-clipboard-manager')
    await writeImage(pngBytes)
    notice.notify({
      title: t('editor.image.copyTitle'),
      message: t('editor.diagramExport.copied')
    })
    console.debug(`${IMAGE_COPY_MARKER} copied png`, { source: source.kind })
  } catch (e) {
    console.warn(`${IMAGE_COPY_MARKER} copy failed: ${e}`)
    notice.notify({
      title: t('editor.image.copyTitle'),
      type: 'warning',
      message: t('editor.diagramExport.copyFailed')
    })
  }
}
// END_BLOCK_IMAGE_COPY

// START_CONTRACT: handleEditorContextMenu
//   PURPOSE: Replace WKWebView's default right-click menu with a full native menu: undo/redo (Muya history), cut/copy/paste/select-all roles, Copy as HTML, the C-56 picture-export items on diagram/chart blocks, the C-56 T-006 Copy Image item on embedded ![](…) images, and Share.
//   INPUTS: { event: Event - the DOM contextmenu event Muya re-dispatches }
//   OUTPUTS: { Promise<void> - resolves after the native popup resolves and the clicked id is dispatched }
//   SIDE_EFFECTS: Suppresses the webview default menu; roles act via the responder chain; copyAsHtml writes the clipboard; diagram items run handleDiagramExportAction; copyEmbeddedImage runs handleImageCopyAction; share opens the native share sheet.
//   LINKS: C-10/C-11; muya eventHandler/clickEvent.js 'contextmenu' dispatch; mt::window-popup-context-menu (m009 roles); C-3 handleCopyAsHtml; mt_share_file; C-56 handleDiagramExportAction; C-56 T-006 handleImageCopyAction + muya utils/getImageInfo
// END_CONTRACT: handleEditorContextMenu
// START_BLOCK_EDITOR_CONTEXT_MENU
const handleEditorContextMenu = async (event) => {
  if (!event || typeof event.preventDefault !== 'function') return
  event.preventDefault()
  const ed = editor.value
  if (!ed) return
  const pathname = currentFile.value && currentFile.value.pathname
  // C-56: the picture-export items appear ONLY when the right-click
  // target is inside a rendered Pele diagram (```mermaid) or Vega-Lite
  // chart block (corner-3 — paragraphs/tables/code/math/follow-up
  // diagram roles get nothing), and are DISABLED when the block has no
  // rendered SVG yet (corner-4). A keep-last-good stale SVG is a rendered
  // SVG — it exports.
  const diagramFigure = resolveDiagramExportFigure(event.target)
  const diagramRendered = !!(
    diagramFigure &&
    diagramFigure.querySelector('div.ag-container-preview svg')
  )
  // C-56 T-006: Copy Image appears ONLY when the right-click target is a
  // rendered img inside a muya image wrapper (a failed image has its img
  // removed and gets nothing). muya's DOM-side getImageInfo tokenizes the
  // wrapper's raw Markdown so the transport sees the original src.
  let contextImageInfo = null
  try {
    const imageWrapper = event.target && typeof event.target.closest === 'function' &&
      event.target.tagName === 'IMG'
      ? event.target.closest('span.ag-inline-image')
      : null
    contextImageInfo = imageWrapper ? getDomImageInfo(imageWrapper) : null
  } catch (_) {
    contextImageInfo = null
  }
  // C-11: cut/copy/paste are native roles — OS-localized labels, auto
  // enablement, and responder-chain behavior identical to the Edit
  // menu's native items. Undo/redo/selectAll stay custom: Muya owns
  // history (the app deliberately routes Cmd+Z away from the webview
  // undo), and Muya's selectAll is context-aware (a table selects the
  // table, a code block its content) unlike the native role, which
  // would always grab the whole document. Undo/redo are always enabled
  // — Muya no-ops an empty history. Share reuses the title-bar
  // mt_share_file path and only exists for saved files.
  const items = [
    { label: t('contextMenu.editor.undo'), id: 'undo' },
    { label: t('contextMenu.editor.redo'), id: 'redo' },
    { type: 'separator' },
    { role: 'cut' },
    { role: 'copy' },
    // Whole-document fallback lives inside handleCopyAsHtml (C-3).
    { label: t('contextMenu.editor.copyAsHtml'), id: 'copyAsHtml' },
    { label: t('contextMenu.editor.copyAsPlainText'), id: 'copyAsPlainText' },
    { label: t('contextMenu.editor.copyAsStructuredText'), id: 'copyAsStructuredText' },
    { role: 'paste' },
    // C-56: below copy/paste, diagram/chart blocks only.
    ...(diagramFigure
      ? [
          { type: 'separator' },
          {
            label: t('contextMenu.editor.copyAsImage'),
            id: 'copyAsImage',
            enabled: diagramRendered
          },
          {
            label: t('contextMenu.editor.saveAsPng'),
            id: 'saveDiagramPng',
            enabled: diagramRendered
          },
          {
            label: t('contextMenu.editor.saveAsSvg'),
            id: 'saveDiagramSvg',
            enabled: diagramRendered
          }
        ]
      : []),
    // C-56 T-006: embedded ![](…) images get their own copy group.
    ...(contextImageInfo
      ? [
          { type: 'separator' },
          {
            label: t('contextMenu.editor.copyImage'),
            id: 'copyEmbeddedImage'
          }
        ]
      : []),
    { type: 'separator' },
    { label: t('contextMenu.editor.selectAll'), id: 'selectAll' }
  ]
  if (pathname) {
    items.push({ type: 'separator' }, { label: t('contextMenu.editor.share'), id: 'shareFile' })
  }
  let clickedId
  try {
    clickedId = await window.electron.ipcRenderer.invoke(
      'mt::window-popup-context-menu',
      { items, x: event.clientX, y: event.clientY }
    )
  } catch (e) {
    console.warn(
      `[Editor][handleEditorContextMenu][BLOCK_EDITOR_CONTEXT_MENU] popup failed: ${e}`
    )
    return
  }
  if (clickedId === 'undo') {
    handleUndo()
  } else if (clickedId === 'redo') {
    handleRedo()
  } else if (clickedId === 'selectAll') {
    handleSelectAll()
  } else if (clickedId === 'copyAsHtml') {
    await handleCopyAsHtml()
  } else if (clickedId === 'copyAsPlainText') {
    await handleCopyAsPlainText()
  } else if (clickedId === 'copyAsStructuredText') {
    await handleCopyAsStructuredText()
  } else if (clickedId === 'copyAsImage') {
    // C-56: the figure element carries the block context into the shared
    // transport (the same handler serves the block viewer dispatch).
    await handleDiagramExportAction({ action: 'copyImage', element: diagramFigure })
  } else if (clickedId === 'saveDiagramPng') {
    await handleDiagramExportAction({ action: 'savePng', element: diagramFigure })
  } else if (clickedId === 'saveDiagramSvg') {
    await handleDiagramExportAction({ action: 'saveSvg', element: diagramFigure })
  } else if (clickedId === 'copyEmbeddedImage') {
    // C-56 T-006: the muya image info carries the raw Markdown src into
    // the shared transport (the same handler serves the toolbar button).
    await handleImageCopyAction({ imageInfo: contextImageInfo })
  } else if (clickedId === 'shareFile') {
    try {
      const { invoke } = await import('@tauri-apps/api/core')
      await invoke('mt_share_file', { path: pathname })
    } catch (e) {
      console.warn(
        `[Editor][handleEditorContextMenu][BLOCK_EDITOR_CONTEXT_MENU] share failed: ${e}`
      )
    }
  }
}
// END_BLOCK_EDITOR_CONTEXT_MENU

const insertImage = (src) => {
  if (routeSource('insert', `![](${src})`)) return
  if (!sourceCode.value || props.splitActive) {
    editor.value && editor.value.insertImage({ src })
  }
}

// START_BLOCK_DROP_IMAGE
// C-24 R-4: Tauri intercepts OS file drops and the window shim emits
// mt::drop-image for image files; nothing listened before, so a dropped image
// silently vanished. Insert it at the cursor through the same imageAction
// pipeline as paste (copy into assets/, relative link).
let offDropImage = null
const handleDropImage = async (_event, payload) => {
  const imagePath = payload && payload.path
  if (!imagePath || !editor.value || isReadOnlySurface.value) return
  if (sourceFocused()) {
    const alt = window.path.basename(imagePath).replace(/\.[^/.]+$/, '').replace(/[[\]\\]/g, '\\$&')
    routeSource('insertAsset', { image: imagePath, alt })
    return
  }
  if (sourceCode.value && !props.splitActive) return
  const name = window.path.basename(imagePath)
  // Brackets in a file name would end the alt text early.
  const alt = name.replace(/\.[^/.]+$/, '').replace(/[[\]\\]/g, '\\$&')
  const result = await editor.value.insertImageFromPath(imagePath, alt)
  if (result === null) {
    notice.notify({ title: 'Image', type: 'warning', message: `${name}: this image type cannot be inserted (use PNG, JPEG, GIF, SVG or WebP)` })
  } else if (result === '') {
    notice.notify({ title: 'Image', type: 'warning', message: `Could not insert ${name} here` })
  }
}
// END_BLOCK_DROP_IMAGE

const handleSearch = ({ value, opt }) => {
  if (routeSource('search', { value, opt })) return
  const searchMatches = editor.value.search(value, opt)
  editorStore.SEARCH(searchMatches)
  scrollToHighlight()
}

const handReplace = ({ value, opt }) => {
  if (routeSource('replace', { value, opt })) return
  const searchMatches = editor.value.replace(value, opt)
  editorStore.SEARCH(searchMatches)
}

const handleUploadedImage = (url, deletionUrl) => {
  insertImage(url)
  editorStore.SHOW_IMAGE_DELETION_URL(deletionUrl)
}

const scrollToCursor = (duration = 300) => {
  nextTick(() => {
    if (!editor.value) return
    const { container } = editor.value
    if (!container) return
    const { y } = editor.value.getSelection().cursorCoords
    // The DOM selection may not yet be inside the freshly rendered document
    // (e.g. right after setMarkdown for a tab with no saved scrollTop), in
    // which case cursorCoords can report a stale/invalid y. Skip the
    // animation rather than scroll to a meaningless offset.
    if (!Number.isFinite(y)) return
    animatedScrollTo(container, container.scrollTop + y - STANDAR_Y, duration)
  })
}

// START_CONTRACT: scrollToCords
//   PURPOSE: Restore a saved editor scroll position without allowing delayed animation-frame scheduling to leave the document hidden.
//   INPUTS: { y: Number - saved scrollTop in CSS pixels }
//   OUTPUTS: { void }
//   SIDE_EFFECTS: May add temporary bottom padding, observes editor size, updates scrollTop, visibility, and pointer-events.
//   LINKS: docs/verification-plan.xml V-M-011 scenario-15; docs/knowledge-graph.xml M-011.fn-scrollToCords
// END_CONTRACT: scrollToCords
// START_BLOCK_FIRST_PAINT_SCROLL_RESTORE
const scrollToCords = (y) => {
  const { container } = editor.value
  // Depending on how much the user previously scrolled, sometimes the container has not fully rendered all elements.
  // Hence, container.scrollHeight < [saved scrollTop]
  // What we need to do is to temporarily add a padding to the container so that we can actually set the scrollTop without getting clamped.

  const maxScrollHeight = container.scrollHeight - container.clientHeight // max scroll height is actually calculated as such
  if (y > maxScrollHeight) {
    const editorId = container.firstElementChild
    editorId.style.paddingBottom = `${y - maxScrollHeight + 100}px` // 100px is the default ag-editor-id padding
    // attach a resize observer so we know when to remove the padding when it is of the "correct" height
    resizeObserverForEditor.observe(editorId)
  }

  // WKWebView may throttle requestAnimationFrame while a new window is
  // backgrounded. Reveal and position synchronously so the document can
  // never remain blank until the first keyboard/pointer event.
  container.scrollTop = y
  container.style.visibility = 'visible'
  container.style.pointerEvents = 'auto'
  console.debug(
    `[Editor][scrollToCords][BLOCK_SCROLL_RESTORED] scrollTop=${y} phase=sync`
  )

  // Re-apply once after layout settles; correctness no longer depends on it.
  requestAnimationFrame(() => {
    if (!container) return
    container.scrollTop = y
  })
}
// END_BLOCK_FIRST_PAINT_SCROLL_RESTORE

// START_CONTRACT: scrollToCordsAfterReload
//   PURPOSE: Restore scroll after a disk content reload by clamping the pre-edit scrollTop into the reloaded document's real scrollable range.
//   INPUTS: { y: Number - scrollTop saved before the external content change, tabId?: string - optional emitting tab id for immediate store sync }
//   OUTPUTS: { void }
//   SIDE_EFFECTS: Clears leftover first-paint padding, updates scrollTop, visibility, pointer-events, and the tab's saved scrollTop in the store, schedules one defensive re-clamp on the next animation frame.
//   LINKS: .grace/verification/runtime.xml V-M-011 scenario-29; .grace/graph/runtime.xml M-011 Interface fn-scrollToCordsAfterReload
// END_CONTRACT: scrollToCordsAfterReload
// START_BLOCK_RELOAD_SCROLL_CLAMPED
const scrollToCordsAfterReload = (y, tabId) => {
  const { container } = editor.value
  // The pre-edit scrollTop belongs to the OLD document. The reloaded document
  // can be shorter, so restoring it unclamped parks the viewport past the end
  // of the new content and reads as blank until the user scrolls. Leftover
  // first-paint padding from a previous same-document restore would inflate
  // scrollHeight and defeat the clamp, so drop it before measuring.
  const editorId = container.firstElementChild
  if (editorId && editorId.style.paddingBottom) {
    editorId.style.paddingBottom = ''
    resizeObserverForEditor.unobserve(editorId)
  }
  const maxScrollHeight = container.scrollHeight - container.clientHeight
  const clamped = Math.max(0, Math.min(y, maxScrollHeight))
  container.scrollTop = clamped
  container.style.visibility = 'visible'
  container.style.pointerEvents = 'auto'
  // Sync the tab's saved offset immediately: muya's scroll listener is
  // debounced (100ms) and never fires when the clamp equals the current
  // offset, so the store would keep the stale pre-edit value and hand it back
  // to a later same-document restore (tab switch away and back).
  if (tabId) editorStore.updateScrollPosition(tabId, clamped)
  console.debug(
    `[Editor][scrollToCordsAfterReload][BLOCK_RELOAD_SCROLL_CLAMPED] requested=${y} applied=${clamped}`
  )
  // The post-reload layout can still settle shorter (font metrics, collapsed
  // widgets). Keep the restored offset inside the valid range; never scroll
  // further down than the real content allows, and keep the store in step so
  // a later same-document restore cannot re-apply the pre-adjustment value.
  requestAnimationFrame(() => {
    const max = container.scrollHeight - container.clientHeight
    if (container.scrollTop > max) {
      const adjusted = Math.max(0, max)
      container.scrollTop = adjusted
      if (tabId) editorStore.updateScrollPosition(tabId, adjusted)
    }
  })
}
// END_BLOCK_RELOAD_SCROLL_CLAMPED

const scrollToHighlight = () => {
  return scrollToElement('.ag-highlight')
}

const scrollToHeader = (slug) => {
  if (!slug) return
  return scrollToElement(`#${slug}`, { offsetY: HEADING_JUMP_OFFSET_Y, fromContainerTop: true })
}

// `offsetY` is a viewport coordinate by default (search highlights keep
// the upstream STANDAR_Y); `fromContainerTop` measures it from the scroll
// container's top edge instead — the origin the C-19 scrollspy band uses.
const scrollToElement = (selector, { offsetY = STANDAR_Y, fromContainerTop = false } = {}) => {
  // Scroll to search highlight word
  const { container } = editor.value
  let anchor
  try {
    anchor = document.querySelector(selector)
  } catch (e) {
    // Invalid CSS selector (e.g. '#' from an empty heading slug). See #4087.
    return
  }
  if (anchor) {
    const { y } = anchor.getBoundingClientRect()
    const origin = fromContainerTop ? container.getBoundingClientRect().top : 0
    const DURATION = 300
    animatedScrollTo(container, container.scrollTop + y - origin - offsetY, DURATION)
  }
}

const handleFindAction = (action) => {
  if (routeSource('find', action)) return
  const searchMatches = editor.value.find(action)
  editorStore.SEARCH(searchMatches)
  scrollToHighlight()
}

// ──────────────────────────────────────────────────────────────────────
// START_BLOCK_EXPORT_CONSENT_GATES
// C-EXPORT-BOUNDARIES: per-export consent cards for the two outbound
// export boundaries, raised through the notice.notify facade into the
// shared notification stack (the components/rollbackConfirm pattern
// re-expressed inline: sticky entry, dedupKey singleton, Confirm/Cancel
// actions resolving a local Promise, DISMISS on decision). Decisions are
// never persisted — no settings entry, no remembered consent. Console
// markers stay count-only per the V-M-065 privacy convention: resolved
// paths appear solely inside the card message the user approves.
// ──────────────────────────────────────────────────────────────────────
const PLANTUML_EXPORT_ADDRESS = 'https://www.plantuml.com/plantuml'

const dismissConsentCard = (dedupKey) => {
  const entry = notificationsStore.stack.find((e) => e.dedupKey === dedupKey)
  if (entry) notificationsStore.DISMISS(entry.id)
}

// Image embed scope (M-065 T-001 seam): the callback receives the
// deduplicated resolved out-of-scope paths and resolves with the granted
// subset — Confirm grants exactly the listed files, Cancel/dismiss none.
// C-EXPORT-DOCUMENT-PIN: the document directory arrives as a parameter
// (re-sourced per export from the pin), so the card's {dir} always
// describes exactly the pinned document.
const requestScopeConsent = (candidatePaths, documentDir) => {
  return new Promise((resolve) => {
    notice.notify({
      title: t('editor.export.embedConsentTitle'),
      message: t('editor.export.embedConsentMessage', {
        count: candidatePaths.length,
        dir: documentDir || '—',
        paths: candidatePaths.join('\n')
      }),
      type: 'warning',
      sticky: true,
      dedupKey: 'export-embed-consent',
      actions: [
        {
          label: t('editor.export.embedConsentConfirm'),
          style: 'primary',
          handler: () => {
            dismissConsentCard('export-embed-consent')
            resolve(candidatePaths)
          }
        },
        {
          label: t('editor.export.embedConsentCancel'),
          handler: () => {
            dismissConsentCard('export-embed-consent')
            resolve([])
          }
        }
      ]
    })
  })
}

// PlantUML remote render: count 0 skips the dialog entirely and the
// export proceeds declined; a positive count raises the card naming the
// exact remote address and what leaves the machine (the diagram source
// text). The decision becomes the opaque plantumlRemoteConsent options
// key for exportStyledHTML.
const requestPlantUMLExportConsent = async (diagramCount) => {
  if (!diagramCount) return false
  return new Promise((resolve) => {
    notice.notify({
      title: t('editor.export.plantumlConsentTitle'),
      message: t('editor.export.plantumlConsentMessage', {
        count: diagramCount,
        address: PLANTUML_EXPORT_ADDRESS
      }),
      type: 'warning',
      sticky: true,
      dedupKey: 'export-plantuml-consent',
      actions: [
        {
          label: t('editor.export.plantumlConsentConfirm'),
          style: 'primary',
          handler: () => {
            // Counts only — never diagram text (console-privacy).
            // eslint-disable-next-line no-console
            console.debug(`[export][plantuml][BLOCK_PLANTUML_EXPORT_CONSENT diagrams=${diagramCount}]`)
            dismissConsentCard('export-plantuml-consent')
            resolve(true)
          }
        },
        {
          label: t('editor.export.plantumlConsentCancel'),
          handler: () => {
            // eslint-disable-next-line no-console
            console.debug(`[export][plantuml][BLOCK_PLANTUML_EXPORT_DECLINED diagrams=${diagramCount}]`)
            dismissConsentCard('export-plantuml-consent')
            resolve(false)
          }
        }
      ]
    })
  })
}
// END_BLOCK_EXPORT_CONSENT_GATES

// ──────────────────────────────────────────────────────────────────────
// START_BLOCK_EXPORT_DOCUMENT_PIN
// C-EXPORT-DOCUMENT-PIN: one exported artifact comes from one document.
// captureExportPin runs once at handleExport entry (after flushSplit,
// before the first consent raise) and freezes one immutable pin for the
// active document: the save-side document owner identity, the tab's
// content revision, the pathname/document directory, the default-name
// pieces (filename plus the first-heading fallback) and — for a titled
// document — the baseline SHA-256 digest over the on-disk bytes via
// window.fileUtils.readFile + crypto.subtle.digest('SHA-256') (no new
// dependency, no new IPC). Every later export stage consumes only the
// pin; the pin is never re-derived from live state. verifyExportPin
// re-checks the rendered surface identity (renderedTabId /
// renderedDocumentOwner vocabulary) plus the live tab's revision after
// every await that can observe a document change and refuses with
// exactly one localized notice plus the count-only
// BLOCK_EXPORT_PIN_MISMATCH marker — no dispatch, no embed pass, no gate
// re-run against another document.
// Residual closed (2026-11-26, complexity f-002 residual): the pin also
// freezes the muya model snapshot (modelMarkdown) and verifyExportPin
// re-compares the live model against it. Content committed to the model
// but not yet synced into tab.markdown moves no contentRevision, so the
// model itself — not the tab revision — is the pinned export snapshot.
// ──────────────────────────────────────────────────────────────────────
const exportPinDigest = async (pathname) => {
  // Decision (recorded in the contract): the baseline bytes ride the
  // binary bridge (ipc.fs.read_binary), not the UTF-8 readFile surface —
  // the digest needs raw bytes anyway, and the C-SELF-CONTAINED-HTML-EXPORT
  // flow pins "no UTF-8 read" in its invoke log.
  const raw = await ipcFs.readBinary(pathname)
  const bytes = raw instanceof Uint8Array ? raw : new Uint8Array(raw)
  const digest = await crypto.subtle.digest('SHA-256', bytes)
  return Array.from(new Uint8Array(digest)).map((b) => b.toString(16).padStart(2, '0')).join('')
}

const captureExportPin = async () => {
  const tab = editorStore.currentFile
  if (!tab || !tab.id) return null
  const pathname = tab.pathname || null
  // Derived once from the pinned pathname — never re-read from live state.
  const pinnedDir = pathname ? window.path.dirname(pathname) : null
  // Default-name pieces: the document's own name plus the same
  // first-heading fallback walk the store's styledHtml leg uses.
  const toc = editor.value?.getTOC?.() || []
  let firstHeading = ''
  if (toc.length > 0) {
    let headerRef = toc[0]
    const len = Math.min(toc.length, 6)
    for (let i = 1; i < len; ++i) {
      if (headerRef.lvl === 1) break
      const header = toc[i]
      if (headerRef.lvl > header.lvl) headerRef = header
    }
    firstHeading = headerRef.content || ''
  }
  let baselineDigest = null
  let baselineStat = null
  if (pathname) {
    try {
      const stat = await window.fileUtils.stat(pathname)
      baselineStat = `${stat?.size ?? ''}:${stat?.mtimeMs ?? stat?.mtime_ms ?? ''}`
    } catch {
      baselineStat = null
    }
    try {
      baselineDigest = await exportPinDigest(pathname)
    } catch {
      // Unreadable at capture: the disk predicate stays off for this run;
      // identity, revision and pathname stay pinned.
      baselineDigest = null
    }
  }
  return Object.freeze({
    owner: documentOwner(tab),
    contentRevision: tab.contentRevision || 0,
    pathname,
    documentDir: pinnedDir,
    filename: tab.filename || '',
    firstHeading,
    // Residual closure: the export snapshot is the muya model itself.
    // flushSplit has already drained the split pane at this point, so the
    // model markdown is the bytes exportStyledHTML would serialize.
    modelMarkdown: editor.value?.getMarkdown?.() || '',
    baselineDigest,
    baselineStat
  })
}

const verifyExportPin = (exportPin) => {
  if (!exportPin) return true
  const tab = editorStore.tabs.find((t) => t.id === exportPin.owner.id) || null
  const liveOwner = tab ? documentOwner(tab) : null
  // The rendered-surface check applies only once a rendered identity is
  // established; before that the live tab token/revision carry the guard
  // and the store's pre-write surface check (currentFile.id equality)
  // closes the remainder of the window.
  const renderedMatch =
    renderedTabId === null ||
    (renderedTabId === exportPin.owner.id &&
      renderedDocumentOwner?.documentToken === exportPin.owner.documentToken)
  const tokenMatch = !!liveOwner && liveOwner.documentToken === exportPin.owner.documentToken
  const revisionMatch = !!tab && (tab.contentRevision || 0) === exportPin.contentRevision
  // Residual closure: a model-side commit that never synced into
  // tab.markdown moves no contentRevision, so the live model is compared
  // against the pinned snapshot directly. Pins captured before this check
  // existed carry no modelMarkdown and keep today's behavior.
  const modelMatch =
    typeof exportPin.modelMarkdown !== 'string' ||
    editor.value?.getMarkdown?.() === exportPin.modelMarkdown
  if (renderedMatch && tokenMatch && revisionMatch && modelMatch) return true
  notice.notify({
    title: t('editor.export.pinMismatchTitle'),
    message: t('editor.export.pinMismatchMessage'),
    type: 'error'
  })
  // Count-only marker — never document or path text (console-privacy).
  // eslint-disable-next-line no-console
  console.debug('[export][pin][BLOCK_EXPORT_PIN_MISMATCH class=identity]')
  return false
}
// END_BLOCK_EXPORT_DOCUMENT_PIN

const handleExport = async (options) => {
  flushSplit()
  const { type, header, footer, headerFooterStyled, htmlTitle } = options

  if (!/^pdf|print|styledHtml|docx$/.test(type)) {
    throw new Error(`Invalid type to export: "${type}".`)
  }

  // C-EXPORT-DOCUMENT-PIN: one immutable pin for the active document,
  // captured before the first consent raise; every later stage consumes
  // only this pin.
  const exportPin = await captureExportPin()

  const extraCss = await getCssForOptions(options)
  const htmlToc = getHtmlToc(editor.value.getTOC(), options)

  switch (type) {
    case 'styledHtml': {
      try {
        // C-EXPORT-BOUNDARIES: the PlantUML consent decision rides the
        // opaque plantumlRemoteConsent options key into the muya export
        // (count 0 → no dialog, declined); muya renders the remote
        // plantuml.com img on consent, the pinned source placeholder on
        // decline. This branch only — pdf/print never run either gate.

        const plantumlRemoteConsent = await requestPlantUMLExportConsent(
          countPlantUMLFences(editor.value.getMarkdown())
        )
        if (!verifyExportPin(exportPin)) return

        const rawHtml = await editor.value.exportStyledHTML({
          title: htmlTitle || '',
          printOptimization: false,
          extraCss,
          toc: htmlToc,
          plantumlRemoteConsent
        })
        if (!verifyExportPin(exportPin)) return

        // C-SELF-CONTAINED-HTML-EXPORT R-1..R-5: embed locally readable
        // images as data-URLs so the single .html carries them; remote
        // and already-embedded sources stay untouched. C-EXPORT-BOUNDARIES:
        // out-of-scope references are consent-gated here through
        // requestScopeConsent (declined refs keep their src and count
        // skipped). Only this branch and docx run the pass — pdf/print
        // containers resolve src at print time (corner C-12).
        // C-EXPORT-DOCUMENT-PIN: the directory and the consent callback
        // are re-sourced from the pin, never from a live currentFile read.
        const { html, embedded, total, skipped } = await embedLocalImages(rawHtml, exportPin.documentDir, {
          requestScopeConsent: (candidatePaths) => requestScopeConsent(candidatePaths, exportPin.documentDir)
        })

        if (!verifyExportPin(exportPin)) return

        // Counts only, never paths (console-privacy convention).
        // eslint-disable-next-line no-console
        console.debug(`[export][embed-images][BLOCK_EMBED_IMAGES] embedded=${embedded} total=${total} skipped=${skipped}`)
        if (skipped > 0) {
          notice.notify({
            title: t('editor.export.imagesEmbeddedTitle'),
            message: t('editor.export.imagesEmbeddedMessage', { embedded, total }),
            type: 'warning'
          })
        }
        editorStore.EXPORT({ type, content: html, exportPin })
      } catch (err) {
        log.error('Failed to export document:', err)
        notice.notify({
          title: t('editor.export.failed', { type: htmlTitle || 'html' }),
          type: 'error',
          message: err.message || t('editor.export.error')
        })
      }
      break
    }
    case 'docx': {
      // C-NATIVE-DOCX-RTF-EXPORT R-3: the same styled-HTML source as the
      // HTML export (muya render + M-065 embed pass) feeds the store's
      // modal-less Word branch (save dialog → lazy docx conversion →
      // binary write). No settings dialog, no print container (both
      // pinned in export-office.spec.ts). C-EXPORT-BOUNDARIES: the same
      // two consent gates run here — the converter consumes the
      // post-consent HTML with no gate of its own (M-066 unchanged).
      try {

        const plantumlRemoteConsent = await requestPlantUMLExportConsent(
          countPlantUMLFences(editor.value.getMarkdown())
        )
        if (!verifyExportPin(exportPin)) return

        const rawHtml = await editor.value.exportStyledHTML({
          title: htmlTitle || '',
          printOptimization: false,
          extraCss,
          plantumlRemoteConsent
        })
        if (!verifyExportPin(exportPin)) return

        // C-EXPORT-DOCUMENT-PIN: the directory and the consent callback are
        // re-sourced from the pin, never from a live currentFile read.
        const { html, embedded, total, skipped } = await embedLocalImages(rawHtml, exportPin.documentDir, {
          requestScopeConsent: (candidatePaths) => requestScopeConsent(candidatePaths, exportPin.documentDir)
        })

        if (!verifyExportPin(exportPin)) return

        // eslint-disable-next-line no-console
        console.debug(`[export][embed-images][BLOCK_EMBED_IMAGES] embedded=${embedded} total=${total} skipped=${skipped}`)
        if (skipped > 0) {
          notice.notify({
            title: t('editor.export.imagesEmbeddedTitle'),
            message: t('editor.export.imagesEmbeddedMessage', { embedded, total }),
            type: 'warning'
          })
        }
        editorStore.EXPORT({ type, content: html, pageOptions: options, exportPin })
      } catch (err) {
        log.error('Failed to export document:', err)
        notice.notify({
          title: t('editor.export.failed', { type: 'Word' }),
          type: 'error',
          message: err.message || t('editor.export.error')
        })
      }
      break
    }
    case 'pdf': {
      // C-EXPORT-SETTINGS-SECTION: the immutable remembered snapshot goes
      // straight to Save and silent mt_export_pdf; no print panel. Page
      // size/orientation and margins travel in pageOptions (the backend
      // maps them onto the PDF page box; the shared @page CSS carries the
      // visible margins).
      try {
        const {
          pageSize,
          pageSizeWidth,
          pageSizeHeight,
          isLandscape,
          pageMarginTop,
          pageMarginRight,
          pageMarginBottom,
          pageMarginLeft
        } = options
        const pageOptions = {
          pageSize,
          pageSizeWidth,
          pageSizeHeight,
          isLandscape,
          pageMarginTop,
          pageMarginRight,
          pageMarginBottom,
          pageMarginLeft
        }

        // C-EXPORT-DOCUMENT-PIN: identity is pinned at entry (before this
        // single render) and verified before the dispatch; neither consent
        // gate runs here (corner C-12 unchanged). An edit landing inside
        // this narrower window refuses an export whose artifact might have
        // been fine — accepted trade-off (Goal 4).
        const html = await editor.value.exportStyledHTML({
          title: '',
          printOptimization: true,
          extraCss,
          toc: htmlToc,
          header,
          footer,
          headerFooterStyled
        })
        if (!verifyExportPin(exportPin)) return
        printer.renderMarkdown(html, true)
        // Settings owns persistence. Rendering an older operation must not
        // overwrite defaults changed in another window while CSS was loading.
        await editorStore.EXPORT({ type, pageOptions, exportPin })
        // The flow is over — saved, cancelled in the save dialog (corner-2:
        // nothing written, no notice), or a notified failure. The container
        // goes in every case.
        handlePrintServiceClearup()
      } catch (err) {
        log.error('Failed to export document:', err)
        notice.notify({
          title: t('editor.export.failed', { type: 'PDF' }),
          type: 'error',
          message: t('editor.export.errorExporting', { type: htmlTitle || 'PDF' })
        })
        handlePrintServiceClearup()
      }
      break
    }
    case 'print': {
      // C-61 R-1: ⌘P arrives here straight from editorStore.PRINT_DOCUMENT
      // (remembered options; no export-settings dialog). Page size and
      // orientation belong to the native panel.
      try {
        // C-EXPORT-DOCUMENT-PIN: identity is pinned at entry (before this
        // single render) and verified before the invoke; no consent gate
        // runs here (corner C-12 unchanged); accepted stricter trade-off
        // (Goal 4) as in the pdf branch.
        const html = await editor.value.exportStyledHTML({
          title: '',
          printOptimization: true,
          extraCss,
          toc: htmlToc,
          header,
          footer,
          headerFooterStyled
        })
        if (!verifyExportPin(exportPin)) return
        printer.renderMarkdown(html, true)
        // window.print() is silently ignored by WKWebView — drive the
        // native print panel from the backend instead.
        const { invoke } = await import('@tauri-apps/api/core')
        await invoke('mt_print_webview')
        // On macOS the backend resolves only after the panel closes, so
        // the container can go. On Windows the WebView2 print UI keeps a
        // live preview bound to this DOM — the container is replaced by
        // the next export instead (C-18 semantics).
        if (isOsx) {
          handlePrintServiceClearup()
        }
      } catch (err) {
        log.error('Failed to export document:', err)
        notice.notify({
          title: t('editor.print.failed'),
          type: 'error',
          message: t('editor.print.error', { title: htmlTitle || '' })
        })
        handlePrintServiceClearup()
      }
      break
    }
  }
}

const handlePrintServiceClearup = () => {
  printer.clearup()
}

const handleEditParagraph = (type) => {
  if (type !== 'table' && routeSource('paragraph', type)) return
  if (isMirrorSurface.value) return
  if (type === 'table') {
    tableChecker.rows = 4
    tableChecker.columns = 3
    dialogTableVisible.value = true
  } else if (editor.value) {
    editor.value.updateParagraph(type)
  }
}

// Initial row-input focus rides the Element Plus focus trap's own opening
// sequence. startTrap() commits to the opening focus by dispatching
// focus-trap.focus-after-trapped — re-emitted by the dialog as
// `openAutoFocus` — and registers its container focus
// (focus-start-el="container") on the immediately following tick.
// Chaining two nextTicks from that event places the claim one position
// after the trap's container focus in the same microtask FIFO: the first
// lifecycle point provably later than the trap's opening focus, with no
// timers and no retries. The same guarded claim body also runs from
// @opened as a fallback; once the row input or a deliberate user move
// holds focus, the trap-default guard declines, so nothing is stolen back.
const handleDialogTableOpened = () => {
  if (!dialogTableVisible.value) return
  const active = document.activeElement
  // The FocusTrap's opening focus lands on the dialog container. In
  // element-plus 2.x the `custom-class` binding reaches the DOM as a
  // plain `custom-class` attribute on the .el-dialog root (not as a
  // class), so the container's real class is `el-dialog`; ag-dialog-table
  // stays accepted for environments where it ships as a class, and
  // el-overlay defensively covers a mask-focused trap default. A
  // deliberate user move to the columns input or a footer button never
  // matches these defaults, so no focus is stolen.
  const trapDefault = active === null || active === document.body ||
    (active instanceof Element && (
      active.classList.contains('el-dialog') ||
      active.classList.contains('ag-dialog-table') ||
      active.classList.contains('el-overlay')
    ))
  if (!trapDefault) return
  rowInput.value?.focus()
}

const handleDialogTableTrapFocused = () => {
  nextTick(() => {
    nextTick(handleDialogTableOpened)
  })
}

// handle `duplicate`, `delete`, `create paragraph below`
const handleParagraph = (type) => {
  if (routeSource(type)) return
  if (editor.value) {
    switch (type) {
      case 'duplicate': {
        return editor.value.duplicate()
      }
      case 'createParagraph': {
        return editor.value.insertParagraph('after', '', true)
      }
      case 'deleteParagraph': {
        return editor.value.deleteParagraph()
      }
      default:
        console.error(`unknow paragraph edit type: ${type}`)
    }
  }
}

const handleInlineFormat = (type) => {
  if (routeSource('format', type)) return
  if (isMirrorSurface.value) return
  editor.value && editor.value.format(type)
}

const handleDialogTableConfirm = () => {
  dialogTableVisible.value = false
  if (routeSource('table', { ...tableChecker })) return
  editor.value && editor.value.createTable(tableChecker)
}

// START_CONTRACT: applyStoredTableLayouts / handleTableLayoutsChange
//   PURPOSE: C-65 T-001 — the host side of persistent table layouts: load the active file's stored widths + Full width modes into muya after every document load, and save muya's dispatches (fired only after a real resize / reset / mode toggle) back into the profile.
//   INPUTS: { none - reads currentFile (id + pathname) and the muya-table-layouts event payload { entries } }
//   OUTPUTS: { Promise<void> / Promise<boolean> }
//   SIDE_EFFECTS: ipcPrefs reads/writes of the tableLayouts key (through util/tableLayoutStore: prune missing files, cap the store); muya.tableResize.applyPersistedLayouts adoption (DOM widths/classes, never markdown/history/isSaved); console markers BLOCK_TABLE_LAYOUTS_APPLIED / BLOCK_TABLE_LAYOUTS_SAVED.
//   LINKS: C-65 R-1/R-6; util/tableLayoutStore.js; muya lib/tableResize (the identity/serialize counterpart); store/editor.js RENAME/RENAME_IF_NEEDED (the rename move).
// END_CONTRACT: applyStoredTableLayouts / handleTableLayoutsChange
// START_BLOCK_TABLE_LAYOUTS_HOST
const tableLayoutsSeq = { tabId: null, seq: 0 }

const applyStoredTableLayouts = async () => {
  const muya = editor.value
  if (!muya || !muya.tableResize || isMirrorSurface.value) return
  const file = currentFile.value
  const tabId = file && file.id
  const pathname = file && file.pathname
  const seq = ++tableLayoutsSeq.seq
  tableLayoutsSeq.tabId = tabId || null
  if (!pathname) {
    // Untitled/unsaved document: no profile entry, and stale entries from
    // the previously loaded file must not leak into this one.
    muya.tableResize.applyPersistedLayouts(null)
    return
  }
  let entries = {}
  try {
    entries = await loadTableLayoutsFor(pathname)
  } catch (e) {
    console.warn(`[Editor][applyStoredTableLayouts][BLOCK_TABLE_LAYOUTS_APPLY_FAILED] ${e}`)
  }
  if (seq !== tableLayoutsSeq.seq || currentFile.value?.id !== tabId || editor.value !== muya) return
  muya.tableResize.applyPersistedLayouts(entries)
  console.debug(
    `[Editor][applyStoredTableLayouts][BLOCK_TABLE_LAYOUTS_APPLIED] tab=${tabId} tables=${Object.keys(entries).length}`
  )
}

const handleTableLayoutsChange = async ({ entries } = {}) => {
  if (isMirrorSurface.value) return
  const pathname = currentFile.value && currentFile.value.pathname
  if (!pathname || !entries || typeof entries !== 'object') return
  const saved = await saveTableLayoutsFor(pathname, entries)
  if (saved) {
    console.debug(
      `[Editor][handleTableLayoutsChange][BLOCK_TABLE_LAYOUTS_SAVED] tables=${Object.keys(entries).length}`
    )
  }
}
// END_BLOCK_TABLE_LAYOUTS_HOST

// START_CONTRACT: applyHostPageState / reapplyHostWidthFromCache
//   PURPOSE: C-PAGE-WIDTH-TABLES — the document host side of the page-width system: every active-document change (open, tab switch, close-to-unmount) re-reads the document's pageWidths entry and applies the effective width (document > global through the resolution pipeline) plus the pinned per-document theme (entry.themeOverride) to the document surface; canvas changes re-apply the pipeline value from the cached entry with one custom-property write, never a content re-render.
//   INPUTS: { none — reads currentFile, editorLineWidth, the layout store, and the quick-settings panel's mt::document-page-state-changed bus announcements }
//   OUTPUTS: { Promise<void> }
//   SIDE_EFFECTS: ipcPrefs read of the pageWidths key (through util/pageWidthStore.loadPageWidthFor: prune + cap inside the store util); one inline --editorAreaWidth custom property write on the document root (util/pageWidth applyEditorWidth / clearAppliedEditorWidth); C-PREFS-TRUTH (F-004): addDocumentThemeStyle of the pinned theme id SCOPED to the document surface (the editor host element's variables, dark classification and color-scheme) while a pin governs it, and removeDocumentThemeStyle + the global addThemeStyle (Auto-aware) when the pin leaves; muya mermaid/vega classification following the applied theme (mirrors the shipped watch(theme) branch).
//   LINKS: .grace/changes/archive/C-PAGE-WIDTH-TABLES (plan T-002/T-005, corners C-1/C-2/C-3); util/pageWidth.js (the resolution pipeline and the single writer); util/pageWidthStore.js (the per-document store this block reads); util/theme.js addThemeStyle (re-applies the pipeline value after every theme switch); store/editor.js RENAME/RENAME_IF_NEEDED (the rename move).
// END_CONTRACT: applyHostPageState / reapplyHostWidthFromCache
// START_BLOCK_PAGE_WIDTH_HOST
// The window width is a ref so the canvas recompute stays reactive; the
// sidebar drag commits its width to the layout store on mouseup, so the
// committed geometry is what the pipeline sees (same model the panel uses).
const HOST_WIDTH_FRESHEN_DELAY_MS = 150
const hostWindowWidth = ref(typeof window !== 'undefined' ? window.innerWidth : 1280)
const onHostWindowResize = () => {
  hostWindowWidth.value = window.innerWidth
}
const hostCanvasWidth = computed(() =>
  computeCanvasWidth(hostWindowWidth.value, {
    sidebarVisible: showSideBar.value,
    sidebarWidth: sideBarWidth.value
  })
)

// Sequence guard (the applyStoredTableLayouts precedent): a slow entry
// load that lands after the tab switched must not paint the previous
// document's width or pinned theme.
let hostPageWidthSeq = 0
// The active document's entry, cached for the hot resize re-applies (no
// store IO per resize tick). Null = the global tier owns the variable
// through the legacy writer (theme.js setEditorWidth) and the host only
// ever clears the pipeline value.
let hostPageWidthEntry = null
// The theme id the host pinned onto the surface. Null = the global theme
// governs and app.vue's watchers own its application; a global cycle while
// a pin is on the surface is re-asserted here (the stored entry is only
// ever rewritten by the View tab, never by a cycle — R-4).
let hostSurfaceThemeId = null
let hostWidthFreshenTimer = null

const syncDiagramClassification = (themeId) => {
  // The diagram themes follow the APPLIED surface theme, not the (untouched)
  // global preference — the same classification the shipped watch(theme)
  // branch performs.
  if (!editor.value) return
  if (/dark/i.test(themeId)) {
    editor.value.setOptions({ mermaidTheme: 'dark', vegaTheme: 'dark' }, true)
  } else {
    editor.value.setOptions({ mermaidTheme: 'default', vegaTheme: 'latimes' }, true)
  }
}

const applySurfaceTheme = (themeId) => {
  addThemeStyle(themeId)
  syncDiagramClassification(themeId)
}

// C-PREFS-TRUTH (frontend F-004): the document surface element the pin
// scopes to — .editor-component, Muya's contenteditable host. The boot
// funnel runs at setup, before the element exists (addDocumentThemeStyle
// no-ops on a null host); the mount funnel re-runs applyHostPageState so
// the scoped application lands once the surface is live.
const documentSurfaceEl = () => editorRef.value

// The pinned id applies SCOPED to the document surface (its CSS variables,
// dark classification and color-scheme on the host element only); the
// shared shell surfaces — root-level variables, body.dark, the document
// color-scheme, the native window theme, the file sidebar, the title bar
// and the quick-settings panel — keep following the global mode. The muya
// diagram classification still follows the applied surface theme.
const applyDocumentTheme = (themeId) => {
  addDocumentThemeStyle(themeId, documentSurfaceEl())
  syncDiagramClassification(themeId)
}

const restoreGlobalSurfaceTheme = () => {
  hostSurfaceThemeId = null
  // C-PREFS-TRUTH: the scoped pin must GO before the global mode
  // re-applies, or the host's inline variables would keep out-ranking the
  // restored root values for the editor subtree.
  removeDocumentThemeStyle(documentSurfaceEl())
  const globalTheme = preferencesStore.followSystemTheme
    ? resolveAutoTheme(preferencesStore)
    : preferencesStore.theme
  if (globalTheme) applySurfaceTheme(globalTheme)
}

const applyDocumentSurfaceTheme = (entry) => {
  const pinned =
    entry && typeof entry.themeOverride === 'string' && entry.themeOverride
      ? entry.themeOverride
      : null
  if (pinned) {
    if (pinned !== hostSurfaceThemeId) {
      applyDocumentTheme(pinned)
      hostSurfaceThemeId = pinned
    } else if (editorRef.value) {
      // C-PREFS-TRUTH: the boot funnel ran at setup, before the surface
      // element existed, so the scoped application no-oped on a null host
      // — land it now that the surface is live (the scoped application is
      // idempotent: stale scoped variables are removed before re-set), and
      // sync the diagram classification with it.
      applyDocumentTheme(pinned)
    } else {
      // The scoped theme is already on the surface; only the muya
      // classification may still be missing (editor.value was null on the
      // first pass).
      syncDiagramClassification(pinned)
    }
    return
  }
  if (hostSurfaceThemeId) restoreGlobalSurfaceTheme()
}

const applyHostPageState = async () => {
  if (isMirrorSurface.value) return
  const file = currentFile.value
  const tabId = file && file.id
  const pathname = file && file.pathname
  const seq = ++hostPageWidthSeq
  let entry = null
  if (pathname) {
    try {
      entry = await loadPageWidthFor(pathname)
    } catch (e) {
      console.warn(`[Editor][applyHostPageState][BLOCK_PAGE_WIDTH_APPLY_FAILED] ${e}`)
      entry = null
    }
  }
  if (seq !== hostPageWidthSeq || currentFile.value?.id !== tabId) return
  hostPageWidthEntry = entry
  if (entry) {
    // The document tier: the pipeline writer owns the inline variable. The
    // clamp is a render-time projection — the stored value never mutates
    // (corner C-2).
    const effective = resolveEffectiveWidth(
      { document: entry, theme: null, global: parseWidth(editorLineWidth.value) },
      hostCanvasWidth.value
    )
    if (effective) applyEditorWidth(effective)
  } else {
    // Untitled tabs and documents without an entry resolve through the
    // global tier: the inline property must GO so the legacy writer
    // (theme.js setEditorWidth via the shipped editorLineWidth watcher)
    // owns the variable again — exactly one writer ever owns it.
    clearAppliedEditorWidth()
  }
  applyDocumentSurfaceTheme(entry)
}

// Hot canvas path (corner C-3): one custom-property write from the cached
// entry — no store IO on the resize tick. Global-tier documents follow the
// theme CSS variable and need nothing here.
const reapplyHostWidthFromCache = () => {
  if (!hostPageWidthEntry) return
  const effective = resolveEffectiveWidth(
    { document: hostPageWidthEntry, theme: null, global: parseWidth(editorLineWidth.value) },
    hostCanvasWidth.value
  )
  if (effective) applyEditorWidth(effective)
}

// Freshness: the panel writes the store directly, so after any canvas or
// global-setting change the host re-reads the entry once — trailing-
// debounced so a resize burst costs one re-read. The panel also announces
// its writes on the bus (handleDocumentPageStateChanged) so a fresh pin or
// width reaches the surface immediately.
const scheduleHostWidthFreshen = () => {
  if (hostWidthFreshenTimer) clearTimeout(hostWidthFreshenTimer)
  hostWidthFreshenTimer = setTimeout(() => {
    hostWidthFreshenTimer = null
    void applyHostPageState()
  }, HOST_WIDTH_FRESHEN_DELAY_MS)
}

const handleDocumentPageStateChanged = ({ pathname } = {}) => {
  if (isMirrorSurface.value) return
  if (pathname && pathname !== currentFile.value?.pathname) return
  void applyHostPageState()
}

// Open / tab switch / close funnel (the panel is the apply path while it
// is open; the host owns every state change outside it).
watch(
  () => currentFile.value?.id,
  () => {
    void applyHostPageState()
  },
  { immediate: true }
)

// A global theme cycle (title bar, Settings, Auto resolution, cross-window
// echo) must never move a pinned document's surface: re-assert the pin —
// C-PREFS-TRUTH: scoped to the document surface, the shell follows the cycle.
watch(
  () => [
    theme.value,
    preferencesStore.followSystemTheme,
    preferencesStore.lightModeTheme,
    preferencesStore.darkModeTheme
  ],
  () => {
    if (hostSurfaceThemeId) applyDocumentTheme(hostSurfaceThemeId)
  }
)

// Canvas changes (window resize, sidebar show/hide/drag commit): re-apply
// the cached pipeline value live, then re-read once at the burst's end.
watch([hostWindowWidth, showSideBar, sideBarWidth], () => {
  if (isMirrorSurface.value) return
  reapplyHostWidthFromCache()
  scheduleHostWidthFreshen()
})

// The global setting moved (Settings window, or the panel's global write —
// which also rewrote the document entry): re-read the document tier.
watch(editorLineWidth, () => {
  if (isMirrorSurface.value) return
  scheduleHostWidthFreshen()
})

bus.on('mt::document-page-state-changed', handleDocumentPageStateChanged)
window.addEventListener('resize', onHostWindowResize)
// END_BLOCK_PAGE_WIDTH_HOST

// START_BLOCK_POSITION_FLUSH_DEBOUNCE
// C-FILE-POSITION-MEMORY (spec D-2): one debounced disk write per 1.5 s of
// activity. The muyaIndexCursor is computed ONCE here at flush time —
// getMuyaIndexCursor runs a full ExportMarkdown pass and must never sit on
// the per-event path (corner C-9). The selectionChange and scroll handlers
// arm this; tab close and quit flush through the store without the debounce.
// Review wave №6: a THROWN computation is a hard failure — it logs the
// anchored marker and passes the false sentinel so the store never writes
// the stale stored cursor impersonating a fresh one (scroll-only entry
// instead). A null RETURN merely means «no valid block right now» — pass
// undefined so the store falls back to the stored value.
let positionFlushTimer = null
const schedulePositionFlush = () => {
  if (isMirrorSurface.value) return
  if (positionFlushTimer) clearTimeout(positionFlushTimer)
  positionFlushTimer = setTimeout(() => {
    positionFlushTimer = null
    const id = renderedTabId
    if (!id || id !== currentFile.value?.id) return
    let muyaIndexCursor
    try {
      muyaIndexCursor = editor.value?.contentState?.getMuyaIndexCursor?.() || undefined
    } catch (e) {
      console.warn(`[Editor][position][BLOCK_POSITION_CURSOR_COMPUTE_FAILED] ${e}`)
      muyaIndexCursor = false
    }
    void editorStore.SAVE_ACTIVE_FILE_POSITION({ id, muyaIndexCursor })
  }, POSITION_FLUSH_DEBOUNCE_MS)
}

// Review wave №5: the close/quit flush asks the live editor for a fresh
// cursor through this synchronous bus round-trip — muya refreshes
// tab.muyaIndexCursor only on click/edit 'change' events, so pure arrow-key
// navigation ended by a close inside the debounce window must not persist
// the last click's cursor. getMuyaIndexCursor runs once here (same cost
// class as the debounced flush).
const handleCollectPosition = ({ id } = {}) => {
  if (!id || id !== renderedTabId) return
  try {
    const fresh = editor.value?.contentState?.getMuyaIndexCursor?.()
    if (fresh && fresh.anchor && fresh.focus) {
      editorStore.updateMuyaIndexCursor(id, fresh)
    }
  } catch (e) {
    console.warn(`[Editor][position][BLOCK_POSITION_CURSOR_COMPUTE_FAILED] ${e}`)
  }
}
bus.on('mt::collect-position', handleCollectPosition)

// START_BLOCK_CLI_GOTO_LINE
// C-AGENT-CLI T-050: `mark cli goto/open` moves the cursor of the rendered tab
// to a markdown source line. Cursor and scroll only: no text edit, no history
// entry, no dirty flag. Silent until this surface renders the requested tab, so
// the caller retries; the answer is the cursor read back from the editor.
const handleCliGotoLine = ({ id, line, respond } = {}) => {
  if (typeof respond !== 'function') return
  if (!id || id !== renderedTabId || !editor.value?.contentState) return
  try {
    const point = placeCursorAtLine(editor.value.contentState, line)
    if (!point) {
      respond({ ok: false })
      return
    }
    scrollToCursor()
    respond({ ok: true, cursor: editor.value.contentState.getMuyaIndexCursor?.()?.focus || null })
  } catch (e) {
    console.warn(`[Editor][cli][BLOCK_CLI_GOTO_FAILED] ${e}`)
    respond({ ok: false })
  }
}
bus.on('mt::cli-goto-line', handleCliGotoLine)
// END_BLOCK_CLI_GOTO_LINE
// END_BLOCK_POSITION_FLUSH_DEBOUNCE

// START_BLOCK_EXPERIMENTAL_PROGRESSIVE_ORCHESTRATION
// C-LARGE-DOC-WAVE-A T-004 (R-2/R-4): the experimental progressive-mount
// orchestration. The session-latched toggle lives in store/preferences
// (in-memory only); with it ON, PLAIN document opens — exactly the
// content-load set the T-003 BLOCK_MOUNT_SERVED marker counts (no cursor,
// no blocks cache, no muyaIndexCursor) — route through
// muya.progressiveMount: the document parses whole, the visible region
// mounts synchronously and the remaining tail mounts in bounded
// cooperative slices. Every restore-shaped load (cursor restore, blocks
// cache, muyaIndexCursor position restore, tab switches, live reload)
// keeps the legacy path byte-identically: those loads re-parse through
// setMarkdown's cursor-DNA / block-restore branches which the progressive
// entry deliberately does not replicate, and "no remount of open tabs"
// means the flip only affects documents opened after it. Toggle OFF =
// today's behavior with zero extra work on the mount path.
const PROGRESSIVE_PREFETCH_VIEWPORTS = 3
const PROGRESSIVE_PREFETCH_THROTTLE_MS = 150

const progressiveTailPending = ref(false)
let progressivePrefetchAt = 0

// Single source of truth for the pending flag: ask the T-003 controller.
// Called after every mount-path call (both branches) and on every
// open-path marker, so a tail that ends by fallback, completion,
// cancellation or a legacy setMarkdown replacement clears the indication.
const refreshProgressiveTailPending = () => {
  const muya = editor.value
  if (!muya) {
    progressiveTailPending.value = false
    return
  }
  const info = muya.progressive && typeof muya.progressive.info === 'function'
    ? muya.progressive.info()
    : null
  progressiveTailPending.value = !!(info && info.status === 'tailing')
}

const shouldUseProgressiveMount = () =>
  !props.mirror && preferencesStore.experimentalProgressiveMount === true

// A plain content load (the marker-counted open set). Mirrors T-003's
// own served=legacy condition in setMarkdown so the counter and the
// routed set can never diverge.
const isPlainContentLoad = (markdown, cursor, blocks, muyaIndexCursor) =>
  typeof markdown === 'string' &&
  !!markdown &&
  !cursor &&
  !blocks &&
  !muyaIndexCursor

const mountDocumentProgressively = (markdown) => {
  const muya = editor.value
  if (!muya || typeof muya.progressiveMount !== 'function') return false
  try {
    // T-003 contract: parse whole (model complete from parse onward —
    // word count/TOC/search/save see the full document), mount the sync
    // region, hand the tail to the cooperative scheduler, fall back to
    // the legacy single-pass mount on any internal failure. `done`
    // settles on completion, fallback or cancellation — nothing here
    // needs to await it; markers drive the UI state.
    muya.progressiveMount(markdown)
  } catch (err) {
    // Belt only: the T-003 catch-all makes a throw from this entry
    // unreachable, but a broken entry must never leave a blank editor.
    console.warn('[Editor][progressive][BLOCK_PROGRESSIVE_ENTRY_FAILED]', err)
    muya.setMarkdown(markdown)
  }
  refreshProgressiveTailPending()
  return true
}

// R-2 prefetch: while a tail is pending, keep mounted content ahead of a
// normally scrolling reader (~3 viewports). Rides muya's already-debounced
// scroll event (100 ms) plus this light throttle, and maps the pixel
// position ahead onto a whole-model block (contentState.blocks — block
// keys only) through the public mountToBlockKey; the call itself is
// bounded by the T-003 slice budget. Fast scrolls that cross into the
// reserved space simply mount toward the end (catch-up).
const handleProgressiveScrollPrefetch = () => {
  if (!progressiveTailPending.value || props.mirror) return
  const muya = editor.value
  if (!muya) return
  const info = muya.progressive && typeof muya.progressive.info === 'function'
    ? muya.progressive.info()
    : null
  if (!info || info.status !== 'tailing') {
    progressiveTailPending.value = false
    return
  }
  const now = Date.now()
  if (now - progressivePrefetchAt < PROGRESSIVE_PREFETCH_THROTTLE_MS) return
  progressivePrefetchAt = now
  const container = muya.container
  const blocks = muya.contentState && Array.isArray(muya.contentState.blocks)
    ? muya.contentState.blocks
    : null
  if (!container || !blocks || !blocks.length) return
  const root = container.firstElementChild // #ag-editor-id
  if (!root || !root.children.length) return
  // Uniform-height estimate over the mounted region (one layout read):
  // the target block index sits ~3 viewports past the viewport bottom.
  const averageBlockHeight = Math.max(1, root.offsetHeight / root.children.length)
  const viewportBottom = container.scrollTop + container.clientHeight
  const aheadPx = PROGRESSIVE_PREFETCH_VIEWPORTS * container.clientHeight
  const targetIdx = Math.min(
    blocks.length - 1,
    Math.floor((viewportBottom + aheadPx) / averageBlockHeight)
  )
  if (targetIdx < info.mountedThrough) return // already mounted past the target
  const target = blocks[targetIdx]
  if (target && target.key && typeof muya.mountToBlockKey === 'function') {
    muya.mountToBlockKey(target.key)
    refreshProgressiveTailPending()
  }
}

// Named marker handlers (muya's unsubscribe matches on the function
// identity, so the unmount path needs the same references).
const handleBlockMountServed = ({ served } = {}) => {
  if (!props.mirror) {
    preferencesStore.RECORD_EXPERIMENTAL_MOUNT_SERVED(served)
  }
  refreshProgressiveTailPending()
}

const handleProgressiveMarker = () => {
  refreshProgressiveTailPending()
}
// END_BLOCK_EXPERIMENTAL_PROGRESSIVE_ORCHESTRATION

// listen for `open-single-file` event, it will call this method only when open a new file.
const setMarkdownToEditor = ({ id, markdown: newMarkdown, cursor: newCursor }) => {
  if (id && id !== currentFile.value?.id) {
    console.warn(`[Editor][setMarkdownToEditor][BLOCK_STALE_FILE_LOADED_IGNORED id=${id}]`)
    return
  }
  if (editor.value) {
    if (
      id &&
      renderedTabId === id &&
      currentFile.value?.id === id &&
      typeof newMarkdown === 'string' &&
      newMarkdown === currentFile.value.markdown
    ) {
      if (newCursor) editor.value.setCursor(newCursor)
      // C-65: a fresh open whose content the store already holds still
      // adopts the file's stored table layouts (this early return used to
      // skip them, so reopened files lost their column widths).
      if (!props.mirror) applyStoredTableLayouts()
      return
    }
    editor.value.clearHistory()
    // C-LARGE-DOC-WAVE-A T-004: with the experimental toggle ON, a plain
    // open (no cursor to restore) mounts progressively; cursor-bearing
    // loads keep the legacy restore semantics exactly.
    if (
      shouldUseProgressiveMount() &&
      isPlainContentLoad(newMarkdown, newCursor, undefined, undefined)
    ) {
      mountDocumentProgressively(newMarkdown)
    } else if (newCursor) {
      editor.value.setMarkdown(newMarkdown, newCursor, true)
      refreshProgressiveTailPending()
    } else {
      editor.value.setMarkdown(newMarkdown)
      refreshProgressiveTailPending()
    }
    // C-29: the mirror already shows this document; skip the debounced re-render.
    writeRenderedIdentity(currentFile.value)
    richSerialization = editor.value.getMarkdown()
    followedMarkdown = newMarkdown
    // C-65: adopt the stored table layouts of the newly opened document.
    applyStoredTableLayouts()
    if (!isReadOnlySurface.value) {
      nextTick(() => editor.value?.focus())
    }
  }
}

// listen for markdown change form source mode or change tabs etc
const handleFileChange = ({
  id,
  markdown: newMarkdown,
  cursor: newCursor,
  renderCursor,
  history,
  scrollTop,
  muyaIndexCursor,
  contentReloaded = false,
  blocks = undefined
}) => {
  if (editor.value) {
    const activeFile = currentFile.value
    // START_BLOCK_RENDER_OWNER_MISMATCH
    // Selection changes before rendering. A late event from a closed/source
    // pane must not put its document into the now-selected neighbor.
    if (id && id !== activeFile?.id) {
      console.debug('[Editor][handleFileChange][BLOCK_RENDER_OWNER_MISMATCH]')
      return
    }
    if (typeof newMarkdown !== 'string' && renderedTabId !== activeFile?.id) return
    // END_BLOCK_RENDER_OWNER_MISMATCH
    // A delayed tab/render event must not overwrite newer unsaved Muya
    // content. Legitimate tab switches and disk reloads update the store
    // before emitting file-changed, so their Markdown already matches.
    if (
      id &&
      activeFile?.id === id &&
      activeFile.isSaved === false &&
      typeof activeFile.markdown === 'string' &&
      typeof newMarkdown === 'string' &&
      activeFile.markdown !== newMarkdown
    ) {
      console.debug(
        `[Editor][handleFileChange][BLOCK_STALE_CHANGE_IGNORED] tab=${id}`
      )
      return
    }
    const { container } = editor.value
    if (history) {
      editor.value.setHistory(history)
    }

    if (typeof newMarkdown === 'string') {
      const sameDocument = id && renderedTabId === id && activeFile?.id === id && newMarkdown === activeFile.markdown
      if (sameDocument && newCursor && renderCursor !== true && !history && !blocks && !muyaIndexCursor) {
        editor.value.setCursor(newCursor)
      } else if (
        // C-LARGE-DOC-WAVE-A T-004: plain content loads (fresh opens and
        // content replacements without cursor/blocks/muyaIndexCursor —
        // exactly the set T-003 counts with the served marker) mount
        // progressively when the experimental toggle is ON. Every restore
        // (cursor, blocks cache, muyaIndexCursor position) stays legacy,
        // and so does any load with a real undo history: a history stack
        // references block keys of a previous parse, which a fresh
        // progressive parse would invalidate.
        shouldUseProgressiveMount() &&
        isPlainContentLoad(newMarkdown, newCursor, blocks, muyaIndexCursor) &&
        (!history || !Array.isArray(history.stack) || history.stack.length === 0)
      ) {
        mountDocumentProgressively(newMarkdown)
      } else {
        if (history?.unified) editor.value.setMarkdown(newMarkdown, null, renderCursor, activeFile.splitSession?.rich, undefined, { renderOnly: true })
        else if (!contentReloaded && history?.stack?.length) editor.value.setMarkdown(newMarkdown, newCursor, renderCursor, muyaIndexCursor, blocks, { renderOnly: true })
        else editor.value.setMarkdown(newMarkdown, newCursor, renderCursor, muyaIndexCursor, blocks)
        // A legacy content load cancels any pending progressive tail
        // (T-003 setMarkdown wiring) — drop the indication right away.
        refreshProgressiveTailPending()
      }
      writeRenderedIdentity(activeFile)
      followedMarkdown = newMarkdown
      richSerialization = editor.value.getMarkdown()
      ensureUnified()
      if (unified()) nextTick(() => {
        if (!props.splitActive) splitSession().focused = sourceCode.value ? 'source' : 'rich'
        if (sourceFocused()) routeSource('focus')
        else editor.value?.container?.focus({ preventScroll: true })
      })
      // FIX-002: phase-3 mark — first paint after the Muya render of a
      // sidebar-clicked file. UPDATE_CURRENT_FILE routes the render
      // through this handler (the parallel file-loaded event then skips
      // as a duplicate), so the paint stamp belongs here; the arrival
      // stamp is set by bootstrap-ipc.js.
      if (typeof window !== 'undefined' && typeof window.__openFileArrivalAt === 'number') {
        const arrivalAt = window.__openFileArrivalAt
        window.__openFileArrivalAt = undefined
        requestAnimationFrame(() => {
          // eslint-disable-next-line no-console
          console.log(
            `[editor][open-file][BLOCK_OPEN_FIRST_PAINT since_arrival_ms=${Math.round(performance.now() - arrivalAt)}]`
          )
        })
      }
    } else if (newCursor) {
      editor.value.setCursor(newCursor)
    }

    // C-65: tab switches and reloads adopt the now-active file's stored
    // table layouts (a no-op when the muya session already carries them).
    if (!props.mirror) applyStoredTableLayouts()

    if (typeof scrollTop === 'number') {
      // A disk content reload renders a NEW document: the pre-edit scrollTop
      // must be clamped into the new scrollable range. Same-document restores
      // (boot, tab switch back) keep the padding-preserving scrollToCords.
      // (C-LARGE-DOC-WAVE-A T-004: reload/restore loads always carry cursor
      // state, so they are legacy and never tail-pending here; the rare
      // scroll-only position restore that DID route progressively composes
      // with scrollToCords by design — its temporary bottom padding plus
      // ResizeObserver self-retire as the progressive tail lands, the exact
      // growing-content case that mechanism was built for. The frozen-region
      // guarantee keeps everything above the viewport untouched, so the
      // restored reading position cannot shift while the tail mounts; the
      // editor also disables native scroll anchoring
      // (.editor-component overflow-anchor:none), so nothing fights.)
      if (contentReloaded) {
        scrollToCordsAfterReload(scrollTop, id || activeFile?.id)
      } else {
        scrollToCords(scrollTop)
      }
    } else {
      container.style.visibility = 'visible'
      container.style.pointerEvents = 'auto'
      // Tabs with no saved scroll position (new/agent-opened documents) must
      // not inherit the previously active tab's scrollTop: a shorter document
      // would then sit scrolled out of view and read as blank until the user
      // scrolls and the browser clamps scrollTop back into range.
      container.scrollTop = 0
      // C-LARGE-DOC-WAVE-A T-004: the animated cursor scroll is an explicit
      // scrollTop writer — never run it while a progressive tail is pending
      // (the viewport is already at the document top; the animation would
      // chase a target computed against a still-growing layout).
      if (!progressiveTailPending.value) scrollToCursor(0)
    }
    lastSurfaceFraction = scrollFraction(container)
  }
}

// START_CONTRACT: hydrateMountedDocument
//   PURPOSE: Render the selected tab when its open event arrived before the editor component subscribed to the event bus during parallel boot.
//   INPUTS: { none - reads the active editor tab }
//   OUTPUTS: { void - Muya surface is synchronized with the active tab }
//   SIDE_EFFECTS: Calls Muya history/markdown/cursor APIs and reveals the editor container.
//   LINKS: docs/verification-plan.xml V-M-011 scenario-17; docs/knowledge-graph.xml M-011.fn-hydrateMountedDocument
// END_CONTRACT: hydrateMountedDocument
// START_BLOCK_BOOT_DOCUMENT_HYDRATION
const hydrateMountedDocument = () => {
  const file = currentFile.value
  if (
    !editor.value ||
    typeof editor.value.setMarkdown !== 'function' ||
    !file ||
    typeof file.markdown !== 'string'
  ) return

  handleFileChange({
    id: file.id,
    markdown: file.markdown,
    cursor: file.cursor,
    renderCursor: true,
    history: file.history,
    scrollTop: file.scrollTop,
    muyaIndexCursor: file.muyaIndexCursor,
    blocks: file.blocks
  })
  console.debug(
    `[Editor][hydrateMountedDocument][BLOCK_BOOT_DOCUMENT_HYDRATED] tab=${file.id || '<untitled>'}`
  )
}
// END_BLOCK_BOOT_DOCUMENT_HYDRATION

// START_CONTRACT: reconcileActiveDocument
//   PURPOSE: Restore the selected document if its activation event did not render this Muya instance.
//   INPUTS: { none - reads currentFile and the last successfully rendered tab identity }
//   OUTPUTS: { void }
//   SIDE_EFFECTS: Restores active tab history/content/cursor/scroll through handleFileChange; logs a content-free recovery marker.
//   LINKS: .grace/graph/runtime.xml M-011.fn-reconcileActiveDocument; C-TAB-CLOSE-OWNERSHIP.
// END_CONTRACT: reconcileActiveDocument
// START_BLOCK_ACTIVE_DOCUMENT_RECONCILED
const reconcileActiveDocument = () => {
  const file = currentFile.value
  if (!editor.value || !file?.id || file.id === renderedTabId || typeof file.markdown !== 'string') return
  handleFileChange({ ...file, renderCursor: true })
  console.debug('[Editor][reconcileActiveDocument][BLOCK_ACTIVE_DOCUMENT_RECONCILED]')
}

// Ordinary bus delivery is synchronous. Check after Vue has applied the tab
// selection and mode props, so successful delivery needs no second render.
watch(() => currentFile.value?.id, reconcileActiveDocument, { flush: 'post' })
// END_BLOCK_ACTIVE_DOCUMENT_RECONCILED

const handleInsertParagraph = (location) => {
  if (routeSource('insertParagraph', location)) return
  editor.value && editor.value.insertParagraph(location)
}

// START_BLOCK_EXT_TEXT_OPS

/**
 * C-SEC-EDIT-TARGETING: the authoritative targeting gate for ext
 * mutation events. The event must name the exact document instance this
 * Muya buffer rendered — the tab id plus that instance's generation
 * (documentToken, minted once per document lifetime: it changes on
 * replace/reload/close/new and never on keystrokes, so ordinary typing
 * between /ext/context and /ext/apply never invalidates a matched apply).
 * Mismatched, stale, null or absent bindings (documentId === undefined on
 * unbound events, e.g. /ext/text-insert or the text_ops.rs commands) never
 * match — fail-closed.
 */
const extBindingMatchesRendered = ({ documentId, documentGeneration }) =>
  !!renderedTabId && !!renderedDocumentOwner &&
  renderedTabId === documentId &&
  renderedDocumentOwner.documentToken === documentGeneration

/**
 * C-EXT-EDIT-PROOF: answer the backend's verdict channel for one ext
 * mutation. The ack travels renderer-to-backend like the context response
 * (the mt::ext::text_op_ack listener lives in start_live_server). An event
 * without a requestId behaves exactly as before — no ack. Reasons are
 * stable content-free classes: "targeting_gate_refused" for any
 * pre-mutation refusal and "apply_failed" for a Muya failure — never raw
 * error text. The emitting extension's identity rides along as
 * extension_id (absent on request-less events), so the backend namespaces
 * its verdict inbox per extension and parallel batches can never consume
 * another extension's ack.
 */
const emitTextOpAck = async ({ requestId, opIndex, extensionId }, applied, reason) => {
  if (requestId == null) return
  try {
    const { emit: tauriEmit } = await import('@tauri-apps/api/event')
    await tauriEmit('mt::ext::text_op_ack', {
      request_id: requestId,
      op_index: opIndex,
      extension_id: extensionId,
      applied,
      reason
    })
  } catch (err) {
    // eslint-disable-next-line no-console
    console.error('[Editor][BLOCK_EXT_TEXT_OP_ACK_FAILED]', err)
  }
}

/**
 * Handle extension text.insert: insert text at cursor position.
 * Emitted by textOps.js via bus when the backend receives
 * mt_ext_text_insert from an extension.
 *
 * Strategy: insert a new paragraph after the current cursor with the
 * provided markdown content. Muya's insertParagraph('after', text, true)
 * inserts a block after the currently focused block.
 */
const handleExtTextInsert = ({ text, requestId, opIndex, extensionId, documentId, documentGeneration }) => {
  if (!extBindingMatchesRendered({ documentId, documentGeneration })) {
    // eslint-disable-next-line no-console
    console.warn('[Editor][BLOCK_EXT_TARGETING_MISMATCH op=insert]')
    emitTextOpAck({ requestId, opIndex, extensionId }, false, 'targeting_gate_refused')
    return
  }
  if (routeSource('insert', text, { requestId, opIndex, extensionId, emit: emitTextOpAck })) return
  if (!editor.value || typeof text !== 'string') return
  try {
    editor.value.insertParagraph('after', text, true)
    // C-EXT-EDIT-PROOF: the applied ack follows the Muya call, never precedes it.
    emitTextOpAck({ requestId, opIndex, extensionId }, true, '')
    // eslint-disable-next-line no-console
    console.log(`[Editor][BLOCK_EXT_TEXT_INSERT_OK len=${text.length}]`)
  } catch (err) {
    // eslint-disable-next-line no-console
    console.error('[Editor][BLOCK_EXT_TEXT_INSERT_FAILED]', err)
    emitTextOpAck({ requestId, opIndex, extensionId }, false, 'apply_failed')
  }
}

/**
 * Handle extension text.transform: replace current selection with new text.
 * Emitted by textOps.js via bus when the backend receives
 * mt_ext_text_transform from an extension.
 *
 * Strategy: get the current selection, use Muya's replace mechanism to
 * substitute the selected text. If nothing is selected, insert at cursor.
 */
const handleExtTextTransform = ({ text, requestId, opIndex, extensionId, documentId, documentGeneration }) => {
  // C-SEC-EDIT-TARGETING: gate BEFORE the selection/replace branch and
  // before the whole-document setMarkdown fallback below — that fallback
  // is the dangerous path for a mis-targeted apply.
  if (!extBindingMatchesRendered({ documentId, documentGeneration })) {
    // eslint-disable-next-line no-console
    console.warn('[Editor][BLOCK_EXT_TARGETING_MISMATCH op=transform]')
    emitTextOpAck({ requestId, opIndex, extensionId }, false, 'targeting_gate_refused')
    return
  }
  if (typeof text === 'string' && routeSource('transform', text, { requestId, opIndex, extensionId, emit: emitTextOpAck })) return
  if (!editor.value || typeof text !== 'string') return
  try {
    const selection = editor.value.getSelection()
    if (selection && selection.selectedText) {
      const searchMatches = editor.value.replace(
        { value: text, opt: { isSingle: true } }
      )
      if (searchMatches === undefined) {
        editor.value.insertParagraph('after', text, true)
      }
    } else {
      // No selection — replace entire document (Edit Agent sends full markdown).
      editor.value.setMarkdown(text)
    }
    // C-EXT-EDIT-PROOF: the applied ack follows the Muya call, never precedes it.
    emitTextOpAck({ requestId, opIndex, extensionId }, true, '')
    // eslint-disable-next-line no-console
    console.log(`[Editor][BLOCK_EXT_TEXT_TRANSFORM_OK len=${text.length} hadSelection=${!!(selection && selection.selectedText)}]`)
  } catch (err) {
    // eslint-disable-next-line no-console
    console.error('[Editor][BLOCK_EXT_TEXT_TRANSFORM_FAILED]', err)
    emitTextOpAck({ requestId, opIndex, extensionId }, false, 'apply_failed')
  }
}

/**
 * Handle undo request from an extension.
 * E1a: triggered by TokMo EditAgent "Марк, отмена" command.
 */
const handleExtUndo = ({ extensionId, requestId, opIndex, documentId, documentGeneration }) => {
  if (!extBindingMatchesRendered({ documentId, documentGeneration })) {
    // eslint-disable-next-line no-console
    console.warn('[Editor][BLOCK_EXT_TARGETING_MISMATCH op=undo]')
    emitTextOpAck({ requestId, opIndex, extensionId }, false, 'targeting_gate_refused')
    return
  }
  if (!editor.value) return
  try {
    handleUndo()
    // C-EXT-EDIT-PROOF: the applied ack follows the Muya call, never precedes it.
    emitTextOpAck({ requestId, opIndex, extensionId }, true, '')
    // eslint-disable-next-line no-console
    console.log(`[Editor][BLOCK_EXT_UNDO_OK ext=${extensionId}]`)
  } catch (err) {
    // eslint-disable-next-line no-console
    console.error('[Editor][BLOCK_EXT_UNDO_FAILED]', err)
    emitTextOpAck({ requestId, opIndex, extensionId }, false, 'apply_failed')
  }
}

let docLintTimer = null
let tocActiveTimer = null
const scheduleDocumentDiagnostics = (id, markdown) => {
  const lintSnapshot = { id, markdown, pathname: currentFile.value.pathname }
  if (docLintTimer) clearTimeout(docLintTimer)
  if (tocActiveTimer) clearTimeout(tocActiveTimer)
  tocActiveTimer = setTimeout(emitActiveHeading, 200)
  docLintTimer = setTimeout(() => {
    bus.emit('doc-markdown-changed', lintSnapshot)
    runLinkCheck(lintSnapshot)
  }, 500)
}

// START_BLOCK_TOC_ACTIVE_HEADING
// Find the last heading whose top is at/above the viewport's upper
// quarter and publish its slug for the TOC highlight (C-19). The band is
// measured from the scroll container's top edge, and scrollToHeader lands
// a jumped heading inside it (HEADING_JUMP_OFFSET_Y) — so the section a
// click jumps to is the one highlighted after the jump.
const emitActiveHeading = () => {
  const container = editor.value?.container
  if (!container) return
  const headingEls = container.querySelectorAll('[data-head]')
  if (headingEls.length === 0) return
  const threshold = container.getBoundingClientRect().top + TOC_ACTIVE_BAND_Y
  let active = null
  for (const el of headingEls) {
    if (el.getBoundingClientRect().top <= threshold) active = el
    else break
  }
  // Scrollspy edge: at the very bottom of the document the last section's
  // heading may never cross the threshold (short trailing content) —
  // pin the last heading instead so the highlight reaches the final
  // section.
  if (!active) {
    // Above the first heading (front matter / preamble): no highlight —
    // NOT the last heading.
    bus.emit('toc-active-heading', null)
    return
  }
  if (container.scrollTop + container.clientHeight >= container.scrollHeight - 2) {
    active = headingEls[headingEls.length - 1]
  }
  bus.emit('toc-active-heading', active.id)
}
// END_BLOCK_TOC_ACTIVE_HEADING

// START_BLOCK_DEADLINK_EMIT
// C-21: validate the snapshot's link destinations off the same debounce
// as the lint emit; a newer snapshot always wins.
let linkCheckSeq = 0
const runLinkCheck = async ({ markdown, pathname }) => {
  const seq = ++linkCheckSeq
  const statFn = pathname
    ? async (p) => {
        try {
          const s = await window.fileUtils.stat(p)
          return !!(s.isFile ?? s.is_file)
        } catch {
          return false
        }
      }
    : null
  const fileDir = pathname ? window.path.dirname(pathname) : ''
  const issues = await checkMarkdownLinks(markdown, { statFn, fileDir })
  if (seq !== linkCheckSeq) return
  bus.emit('doc-deadlinks', { issues })
}
// END_BLOCK_DEADLINK_EMIT

// START_CONTRACT: handleFormatDocument
//   PURPOSE: Canonicalize the active document (C-17 Format document) — trailing whitespace, blank-line structure, setext→ATX, heading-cascade demotion.
//   INPUTS: { none - reads the active Muya document }
//   OUTPUTS: { void }
//   SIDE_EFFECTS: Replaces the document via setMarkdown when the formatter produced changes; one muya undo step restores the original (the cursor-setter history push).
//   LINKS: .grace/verification/runtime.xml V-M-011 scenario-30; .grace/graph/runtime.xml M-011 Interface fn-handleFormatDocument
// END_CONTRACT: handleFormatDocument
// START_BLOCK_FORMAT_DOCUMENT_COMMAND
const handleFormatDocument = () => {
  if (routeSource('formatDocument')) return
  flushSplit()
  if (!editor.value) return
  const markdown = editor.value.getMarkdown()
  const formatted = formatMarkdown(markdown)
  if (formatted === null) {
    // Already canonical — no history churn, no re-render.
    console.debug('[Editor][handleFormatDocument][BLOCK_FORMAT_DOCUMENT_NOOP]')
    return
  }
  // setMarkdown lands a fresh history entry (cursor-setter push), so a
  // single undo restores the pre-format document.
  editor.value.setMarkdown(formatted, null, false)
  console.debug('[Editor][handleFormatDocument][BLOCK_FORMAT_DOCUMENT_APPLIED]')
}
// END_BLOCK_FORMAT_DOCUMENT_COMMAND

/**
 * Handle context request from the backend.
 * E1a: the TokMo EditAgent asked for the current editor state via
 * POST /ext/context. Gather Muya state and emit the response back
 * to the backend so it can forward to TokMo.
 */
const handleExtContextRequest = async ({ requestId }) => {
  if (!editor.value || !requestId) return
  try {
    flushSplit()
    const markdown = unified() ? currentFile.value.markdown : editor.value.getMarkdown?.() || ''
    const selectionData = editor.value.getSelection?.() || {}
    const filePath = currentFile.value?.pathname || null

    // C-SEC-EDIT-TARGETING: name the document instance this response was
    // read from — the rendered tab id plus that instance's generation
    // (documentToken). Absent identity is represented explicitly as
    // nulls and can never match an apply (fail-closed).
    const documentId = renderedTabId && renderedDocumentOwner && renderedTabId === currentFile.value?.id
      ? renderedTabId
      : null
    const documentGeneration = documentId ? renderedDocumentOwner.documentToken : null

    const cursor = sourceFocused() ? splitSession().source?.head : selectionData.cursorCoords
      ? { line: selectionData.cursorCoords.y || 0, ch: 0 }
      : null

    const sourceSelection = sourceFocused() ? focusedCopyData() : null
    const selection = sourceSelection?.selected ? { text: sourceSelection.selected, start: splitSession().source.anchor, end: splitSession().source.head } : selectionData.selectedText
      ? { text: selectionData.selectedText, start: null, end: null }
      : null

    const { emit: tauriEmit } = await import('@tauri-apps/api/event')
    await tauriEmit('mt::ext::context_response', {
      request_id: requestId,
      context: {
        markdown,
        cursor,
        selection,
        file_path: filePath,
        document_id: documentId,
        document_generation: documentGeneration
      }
    })

    // eslint-disable-next-line no-console
    console.log(`[Editor][BLOCK_EXT_CONTEXT_RESPONSE_OK request_id=${requestId} md_len=${markdown.length}]`)
  } catch (err) {
    // eslint-disable-next-line no-console
    console.error('[Editor][BLOCK_EXT_CONTEXT_RESPONSE_FAILED]', err)
  }
}

// END_BLOCK_EXT_TEXT_OPS

const blurEditor = () => {
  editor.value.blur(false, true)
}

const focusEditor = () => {
  if (routeSource('focus')) return
  if (isMirrorSurface.value) return
  flushSplit()
  editor.value.focus()
}

const handleScreenShot = () => {
  if (sourceFocused()) { bus.emit('split:source-command', { command: 'focus' }); document.execCommand('paste'); return }
  if (editor.value) {
    document.execCommand('paste')
  }
}

const handleResetPaddingBottom = () => {
  const { container } = editor.value
  const editorId = container.firstElementChild
  const newScollableHeightWithoutPadding =
    container.scrollHeight -
    container.clientHeight -
    parseFloat(editorId.style.paddingBottom)

  if (newScollableHeightWithoutPadding > currentFile.value.scrollTop) {
    // The padding lives on #ag-editor-id (set by scrollToCords), not on the
    // scroll container — clearing the container's own style (the upstream
    // Mark Text bug) left the phantom padding in place forever, inflating
    // every later scrollHeight measurement.
    editorId.style.paddingBottom = ''
    resizeObserverForEditor.unobserve(editorId) // unobserve #ag-editor-id since we have removed the padding
  }
}
const resizeObserverForEditor = new ResizeObserver(handleResetPaddingBottom)

// START_CONTRACT: diffGuarded
//   PURPOSE: M-031 — while the diff view replaces the editing surface, bus commands that would mutate the hidden Muya document are dropped.
//   INPUTS: { handler: Function - a document-mutating bus handler }
//   OUTPUTS: { Function - the same handler, no-op while currentFile.diffMode is on }
//   SIDE_EFFECTS: console.warn with BLOCK_DIFF_EDIT_BLOCKED when a command is dropped
//   LINKS: index.vue split-view v-show; diffView.vue
// END_CONTRACT: diffGuarded
// START_BLOCK_DIFF_EDIT_GUARD
const isDiffMode = computed(() => !!currentFile.value?.diffMode)
const guardDiff = (name, handler) => (...args) => {
  if (isDiffMode.value || isReadOnlySurface.value) {
    console.warn(`[Editor][diffGuarded][BLOCK_DIFF_EDIT_BLOCKED] ${name} ignored while the diff view is open`)
    return
  }
  return handler(...args)
}
// C-EXT-EDIT-PROOF: the three ext mutation handlers answer their verdict
// channel even when the guard drops them — a refused event must still
// answer, never silently hang its batch to timeout. The nack carries the
// same stable content-free class as a gate refusal.
const guardDiffAnsweringExt = (name, handler) => (...args) => {
  if (isDiffMode.value || isReadOnlySurface.value) {
    console.warn(`[Editor][diffGuarded][BLOCK_DIFF_EDIT_BLOCKED] ${name} ignored while the diff view is open`)
    emitTextOpAck(args[0] || {}, false, 'targeting_gate_refused')
    return
  }
  return handler(...args)
}
const extAnsweringHandlers = new Set(['handleExtTextInsert', 'handleExtTextTransform', 'handleExtUndo'])
const diffGuarded = Object.fromEntries(
  Object.entries({
    handleUndo, handleRedo, handleEditParagraph, handleInlineFormat, handReplace, insertImage,
    handleUploadedImage, handleCopyPaste, handleParagraph, handleInsertParagraph, handleScreenShot,
    replaceMisspelling, handleExtTextInsert, handleExtTextTransform, handleExtUndo, handleFormatDocument
  }).map(([name, handler]) => [name, extAnsweringHandlers.has(name) ? guardDiffAnsweringExt(name, handler) : guardDiff(name, handler)])
)

// END_BLOCK_DIFF_EDIT_GUARD

onMounted(() => {
  printer = new Printer()
  const ele = editorRef.value

  // C-PREFS-TRUTH (frontend F-004): the open/tab funnel ran at setup with a
  // null surface, so a pinned theme recorded its id without landing its
  // scoped variables. Land it now that the surface element is live (the
  // scoped application is idempotent — stale vars are removed before re-set).
  if (hostSurfaceThemeId) applyDocumentTheme(hostSurfaceThemeId)

  // use muya UI plugins
  Muya.use(TablePicker)
  Muya.use(QuickInsert)
  Muya.use(CodePicker)
  Muya.use(EmojiPicker)
  Muya.use(ImagePathPicker)
  Muya.use(LinkPathPicker)
  Muya.use(ImageSelector, {
    // step-8c: process.env.UNSPLASH_ACCESS_KEY → import.meta.env.VITE_UNSPLASH_ACCESS_KEY.
    // Vite requires VITE_-prefixed names to expose env vars to client code at
    // build time. CI / packagers should set VITE_UNSPLASH_ACCESS_KEY before
    // running `npm run build`; absence yields undefined here, which the
    // ImageSelector plugin already tolerates (Unsplash search disabled).
    unsplashAccessKey: import.meta.env.VITE_UNSPLASH_ACCESS_KEY,
    photoCreatorClick
  })
  Muya.use(Transformer)
  Muya.use(ImageToolbar)
  Muya.use(FormatPicker)
  Muya.use(FrontMenu)
  Muya.use(LinkTools)
  Muya.use(FootnoteTool)
  Muya.use(TableBarTools)
  Muya.use(BlockViewer)

  const options = {
    focusMode: focus.value,
    markdown: props.markdown,
    preferLooseListItem: preferLooseListItem.value,
    autoPairBracket: autoPairBracket.value,
    autoPairMarkdownSyntax: autoPairMarkdownSyntax.value,
    trimUnnecessaryCodeBlockEmptyLines: trimUnnecessaryCodeBlockEmptyLines.value,
    autoPairQuote: autoPairQuote.value,
    bulletListMarker: bulletListMarker.value,
    orderListDelimiter: orderListDelimiter.value,
    tabSize: tabSize.value,
    fontSize: fontSize.value,
    lineHeight: lineHeight.value,
    codeBlockLineNumbers: codeBlockLineNumbers.value,
    listIndentation: listIndentation.value,
    frontmatterType: frontmatterType.value,
    frontmatterProperties: frontmatterProperties.value,
    superSubScript: superSubScript.value,
    footnote: footnote.value,
    math: mathEnabled.value,
    disableHtml: !isHtmlEnabled.value,
    isGitlabCompatibilityEnabled: isGitlabCompatibilityEnabled.value,
    hideQuickInsertHint: hideQuickInsertHint.value,
    hideLinkPopup: hideLinkPopup.value,
    autoCheck: autoCheck.value,
    sequenceTheme: sequenceTheme.value,
    spellcheckEnabled: spellcheckerEnabled.value,
    imageAction,
    imagePathPicker,
    clipboardFilePath: guessClipboardFilePath,
    imagePathAutoComplete,
    filePathAutoComplete,
    // C-39 T-002: the read-only Split View mirror pane gets no column
    // resize handles (props.mirror is fixed per instance); every other
    // surface — including reading/locked tabs — keeps them, because
    // resizing is view-only and never dirties the document.
    disableTableColumnResize: isMirrorSurface.value,
    // C-PAGE-WIDTH-TABLES T-007: the Tables-tab preferences reach muya
    // under the option names its table model consumes — the tri-state
    // default mode ('auto' | 'fit' | 'full'; the fake-fit boolean default
    // is retired) and the «Remember column sizes» gate over the
    // tableLayouts persistence bridge.
    tableFullWidthDefault: tableFullWidthDefault.value,
    rememberTableColumnSizes: rememberTableColumnSizes.value,
    t // 添加翻译函数
  }

  if (/dark/i.test(theme.value)) {
    Object.assign(options, {
      mermaidTheme: 'dark',
      vegaTheme: 'dark'
    })
  } else {
    Object.assign(options, {
      mermaidTheme: 'default',
      vegaTheme: 'latimes'
    })
  }

  editor.value = new Muya(ele, options)
  const linkSourceMuya = editor.value
  linkSourceMuya.on('link-activate', ({ linkInfo, epoch }) => jumpClick(linkInfo, epoch, linkSourceMuya))

  // Muya replaces the Vue ref node, so apply preview/editable state to the
  // actual replacement surface after construction. Normal editing also gets
  // an initial focused selection, making the caret visible on first paint.
  syncPreviewSurface(isReadOnlySurface.value, !isReadOnlySurface.value)

  const { container } = editor.value

  // C-SPLIT-SCROLL-SYNC: pair this surface with the source pane scroller
  // and re-anchor on pane-width changes (split toggle, divider drag).
  splitScrollSync.attach('rich', container)
  container.addEventListener('focusin', handleRichFocus)
  container.addEventListener('mousedown', handleRichFocus, true)
  container.addEventListener('compositionstart', handleRichCompositionStart)
  container.addEventListener('compositionend', handleRichCompositionEnd)
  bus.on('split:execute-command', handleSplitCommand)
  bus.on('split:insert-asset', handleSplitAsset)
  bus.on('split:source-edit', handleSourceEdit)
  bus.on('split:focus', focusSplit)
  bus.on('split:flush', flushSplit)
  bus.on('split:before-tab-change', handleSplitBeforeTab)
  bus.on('split:contextmenu', handleEditorContextMenu)
  observeAnchorWidth()

  // Listen for language changes and update Muya's translation function
  bus.on('language-changed', () => {
    if (editor.value) {
      editor.value.setOptions({ t })
    }
  })

  // Create spell check wrapper and enable spell checking if preferred.
  spellchecker = new SpellChecker(spellcheckerEnabled.value, spellcheckerLanguage.value)

  // Register command palette entry for switching spellchecker language.
  switchLanguageCommand = new SpellcheckerLanguageCommand(spellchecker)
  setTimeout(() => bus.emit('cmd::register-command', switchLanguageCommand), 100)

  if (typewriter.value) {
    scrollToCursor()
  }

  // listen for bus events.
  bus.on('file-loaded', setMarkdownToEditor)
  bus.on('invalidate-image-cache', handleInvalidateImageCache)
  bus.on('undo', diffGuarded.handleUndo)
  bus.on('redo', diffGuarded.handleRedo)
  bus.on('selectAll', handleSelectAll)
  bus.on('export', handleExport)
  bus.on('paragraph', diffGuarded.handleEditParagraph)
  bus.on('format', diffGuarded.handleInlineFormat)
  bus.on('searchValue', handleSearch)
  bus.on('replaceValue', diffGuarded.handReplace)
  bus.on('find-action', handleFindAction)
  bus.on('insert-image', diffGuarded.insertImage)
  offDropImage = window.electron?.ipcRenderer?.on?.('mt::drop-image', handleDropImage) || null
  bus.on('image-uploaded', diffGuarded.handleUploadedImage)
  bus.on('file-changed', handleFileChange)
  bus.on('editor-blur', blurEditor)
  bus.on('editor-focus', focusEditor)
  bus.on('copyAsRich', handleCopyPaste)
  bus.on('copyAsHtml', handleCopyPaste)
  bus.on('pasteAsPlainText', diffGuarded.handleCopyPaste)
  bus.on('copyAsHtmlRich', handleCopyAsHtml)
  bus.on('copyAsPlainText', handleCopyAsPlainText)
  bus.on('copyAsStructuredText', handleCopyAsStructuredText)
  bus.on('copyAsMarkdown', handleCopyAsMarkdown)
  bus.on('duplicate', diffGuarded.handleParagraph)
  bus.on('createParagraph', diffGuarded.handleParagraph)
  bus.on('deleteParagraph', diffGuarded.handleParagraph)
  bus.on('insertParagraph', diffGuarded.handleInsertParagraph)
  bus.on('scroll-to-header', scrollToHeader)
  bus.on('screenshot-captured', diffGuarded.handleScreenShot)
  bus.on('switch-spellchecker-language', switchSpellcheckLanguage)
  bus.on('open-command-spellchecker-switch-language', openSpellcheckerLanguageCommand)
  bus.on('replace-misspelling', diffGuarded.replaceMisspelling)
  bus.on('ext-text-insert', diffGuarded.handleExtTextInsert)
  bus.on('ext-text-transform', diffGuarded.handleExtTextTransform)
  bus.on('ext-undo', diffGuarded.handleExtUndo)
  bus.on('ext-context-request', handleExtContextRequest)
  bus.on('formatDocument', diffGuarded.handleFormatDocument)

  // START_BLOCK_EXPERIMENTAL_MARKER_SUBSCRIPTIONS
  // C-LARGE-DOC-WAVE-A T-003/T-004: the content-free open-path markers.
  // BLOCK_MOUNT_SERVED feeds the per-session progressive-vs-legacy counter
  // (R-4) — subscribed BEFORE the boot hydration so boot opens count too.
  // The mirror pane never counts: its setMarkdown re-renders are views of
  // an already-open document, not opens. All three markers refresh the
  // tail-pending indication (a fallback records served=legacy and clears
  // it; completion records BLOCK_TAIL_MOUNT_DONE and clears it).
  editor.value.on(BLOCK_MOUNT_SERVED, handleBlockMountServed)
  editor.value.on(BLOCK_SYNC_REGION_DONE, handleProgressiveMarker)
  editor.value.on(BLOCK_TAIL_MOUNT_DONE, handleProgressiveMarker)
  // END_BLOCK_EXPERIMENTAL_MARKER_SUBSCRIPTIONS

  // The pending-open drain runs in parallel with Vue mount. If an agent or
  // Finder event selected a tab before this component subscribed, replay the
  // active tab once so the first paint cannot be an empty white surface.
  hydrateMountedDocument()

  editor.value.on('change', (changes) => {
    // C-SPLIT-DUAL-EDIT: store-driven renders are inert (muya normalizes
    // markdown and an echo would rewrite the source pane); own edits flow.
    if (isMirrorSurface.value || isRenderingFromStore) return
    // A selected tab may not have reached the Muya buffer yet. Never attach
    // the previous surface's text/blocks/history to that new document.
    const id = renderedTabId
    if (id && id === currentFile.value?.id) {
      const isUnified = unified()
      const replay = isUnified && changes.historyRestore === true
      const serialized = replay ? editor.value.getMarkdown() : changes.markdown
      if (!replay) {
        // The first rich serialization can normalize table padding, list
        // indentation and EOLs. Project only actual model deltas onto the
        // owned source, just as snapshot capture and Split View already do.
        // A render echo therefore keeps the exact disk text/checkpoint.
        changes.markdown = preserveSourceSyntax(currentFile.value.markdown, richSerialization ?? serialized, serialized)
        if (changes.markdown !== serialized) changes.wordCount = editor.value.getWordCount(changes.markdown)
      }
      richSerialization = serialized
      if (isUnified) {
        const history = editor.value.contentState.history
        if (!replay) {
          splitSession().rich = changes.muyaIndexCursor
          history.commitDocument(changes.markdown, splitSession(), true)
        }
        changes.history = editor.value.getHistory()
      }
      if (unified() && changes.markdown === currentFile.value.markdown && !changes.historyRestore) {
        // Muya may dispatch a caret-only change after mouse/keyboard
        // navigation. Update metadata without a dirty revision/autosave.
        currentFile.value.history = changes.history
        if (changes.cursor) currentFile.value.cursor = changes.cursor
        if (changes.muyaIndexCursor) currentFile.value.muyaIndexCursor = changes.muyaIndexCursor
        return
      }
      editorStore.LISTEN_FOR_CONTENT_CHANGE(
        Object.assign(changes, { id, blocks: unified() ? undefined : editor.value.contentState.getBlocks() })
      )
      // The owned document now reflects the model edit. Skip a render echo.
      if (typeof changes.markdown === 'string' && !richComposition.isArmed()) followedMarkdown = changes.markdown
      // C-17: feed the problems panel (debounced — typing must not lint
      // on every keystroke). Snapshot {id, markdown} at event time so the
      // timer can never emit another tab's document.
      scheduleDocumentDiagnostics(id, changes.markdown)
    }
  })

  editor.value.on('scroll', (scrollEvent) => {
    // C-SPLIT-SCROLL-SYNC: stash the reading fraction for the no-caret
    // re-anchor fallback (captured from real scrolls only, so it always
    // reflects the pre-transition layout; the mirror never contributes).
    if (!isMirrorSurface.value) {
      const anchorSurface = editor.value?.container
      if (anchorSurface) lastSurfaceFraction = scrollFraction(anchorSurface)
    }
    // C-29: the source pane owns the tab's scroll offset while muya mirrors it.
    if (isMirrorSurface.value || !renderedTabId || renderedTabId !== currentFile.value?.id) return
    editorStore.updateScrollPosition(renderedTabId, scrollEvent.scrollTop)
    // C-FILE-POSITION-MEMORY: scrolling arms the debounced position flush.
    schedulePositionFlush()
    // C-19: track the heading the viewport is in (debounced — scroll
    // events fire at frame rate) and tell the TOC to highlight it.
    if (tocActiveTimer) clearTimeout(tocActiveTimer)
    tocActiveTimer = setTimeout(emitActiveHeading, 200)
    // C-LARGE-DOC-WAVE-A T-004 (R-2): scroll-driven prefetch — while a
    // progressive tail is pending, keep mounted content ~3 viewports
    // ahead of the reading position (no-op on the legacy path).
    handleProgressiveScrollPrefetch()
  })

  editor.value.on('heading-copy-link', ({ key }) => {
    editorStore.copyGithubSlug(key)
  })

  editor.value.on('format-click', ({ event, formatType, data }) => {
    const ctrlOrMeta = (isOsx && event.metaKey) || (!isOsx && event.ctrlKey)
    if (formatType === 'link' && ctrlOrMeta) {
      if (linkSourceMuya.container?.contains(event.target)) {
        jumpClick(data, linkSourceMuya.linkInteraction?.epoch, linkSourceMuya)
      }
    }
  })

  editor.value.on('selectionChange', (changes) => {
    if (isMirrorSurface.value) return
    const { y } = changes.cursorCoords
    if (typewriter.value) {
      const startPosition = container.scrollTop
      const toPosition = startPosition + y - STANDAR_Y

      // Prevent micro shakes and unnecessary scrolling.
      if (Math.abs(startPosition - toPosition) > 2) {
        animatedScrollTo(container, toPosition, 100)
      }
    }

    // Used to fix #628: auto scroll cursor to visible if the cursor is too low.
    if (container.clientHeight - y < 100) {
      // editableHeight is the lowest cursor position(till to top) that editor allowed.
      const editableHeight = container.clientHeight - 100
      animatedScrollTo(container, container.scrollTop + (y - editableHeight), 0)
    }

    selectionChange.value = changes
    editorStore.SELECTION_CHANGE(changes)
    // START_BLOCK_POSITION_SELECTION_WRITE
    // C-FILE-POSITION-MEMORY (spec A, D-1): pure keyboard navigation must
    // write the caret into the owning tab exactly like clicks and edits do
    // (muya's change event only fires for the latter two). Bypasses
    // LISTEN_FOR_CONTENT_CHANGE on purpose — the revision guard must not
    // move on navigation (corner C-2). Arms the debounced disk flush.
    if (renderedTabId && renderedTabId === currentFile.value?.id) {
      editorStore.updateCursorPosition(renderedTabId, editor.value.getCursor())
      schedulePositionFlush()
    }
    // END_BLOCK_POSITION_SELECTION_WRITE
  })

  editor.value.on('selectionFormats', (formats) => {
    if (isMirrorSurface.value) return
    editorStore.SELECTION_FORMATS(formats)
  })

  // C-10: Muya re-dispatches the DOM contextmenu event; subscribing here
  // lets us preventDefault (suppressing WKWebView's default menu) and show
  // the app's native context menu instead.
  editor.value.on('contextmenu', handleEditorContextMenu)
  // C-56: the fullscreen block viewer toolbar dispatches picture exports
  // with the LIVE source element (never its zoomed clone) — the shared
  // transport builds the standalone SVG at natural size.
  editor.value.on('muya-diagram-export', handleDiagramExportAction)
  // C-56 T-006: the image toolbar's Copy image button hands the muya image
  // info (raw Markdown src) to the embedded-image copy transport.
  editor.value.on('muya-image-copy', handleImageCopyAction)
  // C-65 T-001: muya fires this only after a real table layout action
  // (drag end with movement, double-click reset, Full width toggle).
  editor.value.on('muya-table-layouts', handleTableLayoutsChange)

  setWrapCodeBlocks(wrapCodeBlocks.value)
  setEditorWidth(editorLineWidth.value)

  // C-PAGE-WIDTH-TABLES: the setup-time funnel ran before this Muya
  // instance existed (and before the legacy writer seeded the variable) —
  // re-run it once the surface is live so a pinned theme's diagram
  // classification and a document-tier width land on the real surface.
  void applyHostPageState()
})

onBeforeUnmount(() => {
  unregisterSaveSurface()
  if (followSyncTimer) clearTimeout(followSyncTimer)
  followSyncTimer = null
  bus.off('split:execute-command', handleSplitCommand)
  bus.off('split:insert-asset', handleSplitAsset)
  bus.off('split:source-edit', handleSourceEdit)
  bus.off('split:focus', focusSplit)
  bus.off('split:flush', flushSplit)
  bus.off('split:before-tab-change', handleSplitBeforeTab)
  bus.off('split:contextmenu', handleEditorContextMenu)
  editor.value?.container?.removeEventListener('focusin', handleRichFocus)
  editor.value?.container?.removeEventListener('mousedown', handleRichFocus, true)
  editor.value?.container?.removeEventListener('compositionstart', handleRichCompositionStart)
  editor.value?.container?.removeEventListener('compositionend', handleRichCompositionEnd)
  // C-SPLIT-SCROLL-SYNC: leave the scroll pair cleanly.
  splitScrollSync.detach('rich')
  if (anchorWidthObserver) {
    anchorWidthObserver.disconnect()
    anchorWidthObserver = null
  }
  bus.off('mt::collect-position', handleCollectPosition)
  bus.off('mt::cli-goto-line', handleCliGotoLine)
  bus.off('file-loaded', setMarkdownToEditor)
  bus.off('invalidate-image-cache', handleInvalidateImageCache)
  bus.off('undo', diffGuarded.handleUndo)
  bus.off('redo', diffGuarded.handleRedo)
  bus.off('selectAll', handleSelectAll)
  bus.off('export', handleExport)
  bus.off('paragraph', diffGuarded.handleEditParagraph)
  bus.off('format', diffGuarded.handleInlineFormat)
  bus.off('searchValue', handleSearch)
  bus.off('replaceValue', diffGuarded.handReplace)
  bus.off('find-action', handleFindAction)
  bus.off('insert-image', diffGuarded.insertImage)
  if (typeof offDropImage === 'function') offDropImage()
  offDropImage = null
  bus.off('image-uploaded', diffGuarded.handleUploadedImage)
  bus.off('file-changed', handleFileChange)
  bus.off('editor-blur', blurEditor)
  bus.off('editor-focus', focusEditor)
  bus.off('copyAsRich', handleCopyPaste)
  bus.off('copyAsHtml', handleCopyPaste)
  bus.off('pasteAsPlainText', diffGuarded.handleCopyPaste)
  bus.off('copyAsHtmlRich', handleCopyAsHtml)
  bus.off('copyAsPlainText', handleCopyAsPlainText)
  bus.off('copyAsStructuredText', handleCopyAsStructuredText)
  bus.off('copyAsMarkdown', handleCopyAsMarkdown)
  bus.off('duplicate', diffGuarded.handleParagraph)
  bus.off('createParagraph', diffGuarded.handleParagraph)
  bus.off('deleteParagraph', diffGuarded.handleParagraph)
  bus.off('insertParagraph', diffGuarded.handleInsertParagraph)
  bus.off('scroll-to-header', scrollToHeader)
  bus.off('mt::cli-goto-line', handleCliGotoLine)
  bus.off('screenshot-captured', diffGuarded.handleScreenShot)
  bus.off('switch-spellchecker-language', switchSpellcheckLanguage)
  bus.off('open-command-spellchecker-switch-language', openSpellcheckerLanguageCommand)
  bus.off('replace-misspelling', diffGuarded.replaceMisspelling)
  bus.off('ext-text-insert', diffGuarded.handleExtTextInsert)
  bus.off('ext-text-transform', diffGuarded.handleExtTextTransform)
  bus.off('ext-undo', diffGuarded.handleExtUndo)
  bus.off('ext-context-request', handleExtContextRequest)
  bus.off('formatDocument', diffGuarded.handleFormatDocument)
  if (docLintTimer) clearTimeout(docLintTimer)
  if (tocActiveTimer) clearTimeout(tocActiveTimer)
  // C-FILE-POSITION-MEMORY: the pending debounced flush dies with the
  // component — close/quit flushes own the final write.
  if (positionFlushTimer) clearTimeout(positionFlushTimer)

  // C-PAGE-WIDTH-TABLES: the host stops owning the page state when the
  // editor column unmounts (the last document closed — app.vue v-if): the
  // pending freshen dies, the inline pipeline value is removed so the
  // legacy global writer owns the variable for the welcome screen, and a
  // pinned surface theme is restored to the global theme.
  bus.off('mt::document-page-state-changed', handleDocumentPageStateChanged)
  if (hostWidthFreshenTimer) clearTimeout(hostWidthFreshenTimer)
  window.removeEventListener('resize', onHostWindowResize)
  if (!isMirrorSurface.value) {
    if (hostSurfaceThemeId) restoreGlobalSurfaceTheme()
    clearAppliedEditorWidth()
  }

  editor.value.off('change')

  editor.value.off('scroll')
  // C-LARGE-DOC-WAVE-A T-004: drop the open-path marker subscriptions
  // before muya is destroyed (real handler references — muya's
  // unsubscribe matches on function identity).
  editor.value.off(BLOCK_MOUNT_SERVED, handleBlockMountServed)
  editor.value.off(BLOCK_SYNC_REGION_DONE, handleProgressiveMarker)
  editor.value.off(BLOCK_TAIL_MOUNT_DONE, handleProgressiveMarker)
  // C-56: drop the viewer export dispatch before muya is destroyed.
  editor.value.off('muya-diagram-export', handleDiagramExportAction)
  // C-56 T-006: drop the image-copy dispatch before muya is destroyed.
  editor.value.off('muya-image-copy', handleImageCopyAction)
  // C-65: drop the table-layouts dispatch before muya is destroyed.
  editor.value.off('muya-table-layouts', handleTableLayoutsChange)

  resizeObserverForEditor.disconnect()

  if (editor.value) {
    editor.value.destroy()
    editor.value = null
  }
})
</script>

<style>
/* ... existing style ... */
.editor-wrapper {
  height: 100%;
  position: relative;
  flex: 1;
  color: var(--editorColor);
  & .ag-dialog-table {
    & .el-button {
      font-size: 13px;
      width: 70px;
    }
  }
}

.editor-wrapper.source {
  position: absolute;
  z-index: -1;
  top: 0;
  left: 0;
  overflow: hidden;
}

.editor-component {
  height: 100%;
  overflow: auto;
  box-sizing: border-box;
  cursor: default;
  overflow-anchor: none !important;
  background: var(--editorBgColor);
  color: var(--editorColor);
  /* The text column must be a WebKit selection root, otherwise fully
   * selected blocks paint their selection gaps across the whole window
   * instead of stopping at the column edge. A flex item is a selection
   * root without clipping (wide tables still overflow visibly). */
  display: flex;
  flex-direction: column;
}

.editor-component > #ag-editor-id {
  width: 100%;
  flex-shrink: 0;
}

/* START_BLOCK_TAIL_PENDING_INDICATION */
/* C-LARGE-DOC-WAVE-A T-004 (R-2): reserved-space indication while a
 * progressive tail is pending — the document never appears to end early.
 * The class lives on the Vue-owned .editor-wrapper (muya replaces the
 * inner editor node, so reactive bindings must stay on the wrapper); the
 * strip itself is a last flex item of the scroll container: ~2 viewports
 * of reserved layout space with a dimmed, neutral gradient marking the
 * still-mounting region. Removed on BLOCK_TAIL_MOUNT_DONE / fallback /
 * any legacy replacement (refreshProgressiveTailPending). */
.editor-wrapper.ag-tail-pending .editor-component::after {
  content: '';
  display: block;
  flex-shrink: 0;
  width: 100%;
  height: 200vh;
  pointer-events: none;
  /* Neutral grey ramp (light/dark parity; no theme hooks needed). */
  background: linear-gradient(
    to bottom,
    rgba(127, 127, 127, 0) 0%,
    rgba(127, 127, 127, 0.04) 35%,
    rgba(127, 127, 127, 0.09) 100%
  );
}
/* END_BLOCK_TAIL_PENDING_INDICATION */

/* M-022 mt-preview-mode: read-only visual treatment.
 * - caret-color:transparent hides the blinking cursor that contenteditable
 *   would otherwise show on focus.
 * - pointer-events:auto preserved so the mousedown handler still fires.
 * - Editing surface keeps contenteditable=false (set via the template
 *   attribute) so muya's typed-input pipeline can't mutate the document
 *   while in preview.
 */
.is-preview .editor-component {
  caret-color: transparent;
  pointer-events: auto;
}

.typewriter .editor-component {
  padding-top: calc(50vh - 136px);
  padding-bottom: calc(50vh - 54px);
}
</style>
