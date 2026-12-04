# Native editor windows for Mark 2.9.2

The release keeps AC-14. An installed Mark must be able to open two editor windows in one running application, demonstrate shared tab visibility and pins, and preserve the other window's draft when one window closes. [Approved specification](spec.xml)

The owner approved the specification. The executable plan and evidence ledger are ready for review. [GRACE plan](plan.xml) · [Verification ledger](verification.md)

## Current behavior

| Area | Current behavior and consequence |
| --- | --- |
| Creation | The native configuration declares `main`. A separate builder creates `settings`. The CLI parses `--new-window`, and the running app currently forwards its files to `main`. |
| Menus and events | View visibility has focused-editor routing. Other editor actions still use broader dispatch. With the pinned Tauri version, a window handle's `emit` still broadcasts unless an explicit target is selected. |
| Session | Each renderer writes the same legacy session keys. Attaching a second editor to that writer can replace the first editor's saved session. |
| Close and Quit | Current native close authority and exit routing are built around `main`. The renderer's Quit check covers only its own tabs. |
| Workspace and file access | Watchers can be removed by path regardless of the other window; search cancellation uses a shared request ID; open deduplication primarily lives in a renderer. These operations need native owner checks. |

[Native window config](../../../../src-tauri/tauri.conf.json) · [Native routing](../../../../src-tauri/src/main.rs) · [Close authority](../../../../src-tauri/src/m001_save_close.rs) · [Session writer](../../../../src/renderer/src/store/editor.js)

## Proposed product behavior

- **File → New Window** opens a separate Welcome window. **New Tab** stays local to the editor that invoked it. Both windows use the approved Mark interface. Finder and ordinary CLI opens use the last active live editor when the request has no explicit destination.
- A file already open in either editor retains one editable owner. Opening it again focuses that owner. Distinct files with the same name remain independent. Explicit `--new-window` opens a fresh editor for a bare request or for unowned files in the batch.
- The committed visibility setting and file pins are shared. The tab list, draft, focus, active tab, scroll, Recently Closed list and workspace view belong to the editor that owns them.
- Closing one window affects only that window. Quitting walks all dirty windows and preserves them if any disposition is cancelled or fails. Both editors can restore their saved-document sessions. Recovery from a forced process termination follows the existing product policy.
- Two editors are the acceptance minimum. Additional windows use the same routing rules. A launcher file takes precedence over automatic restore on a cold start. The explicit Last session action restores the saved windows and preserves any live owners.
- Temporary path access belongs to its receiving editor. The existing bookmark rules determine which saved paths it can reopen after independent validation. A valid external open can recover from a disappearing destination once and wins over a Quit that has not yet committed.

The proposed UI defaults are Welcome for New Window and the existing shortcut assignments. Cross-window tab movement remains outside the package. The specification proposes saving and restoring each editor's saved-document session through one transaction, with a compatible primary projection for older Mark versions. These are design choices for review.

## Design choices

| Approach | Consequence |
| --- | --- |
| One app with native window ownership | Recommended. Both windows use the same preferences, pins, permission state and Quit operation. Requires explicit per-window routing and lifecycle. |
| Separate app processes or a QA-only window | The second surface would exercise a different ownership model from the normal installed app. It leaves the feature's close, menu and preference contract unproven. |
| Native second editor with primary-only session restore | Smaller storage change. Saved workspace and tabs from the second editor would disappear from ordinary session restore. |

## Implementation outline for GRACE planning

| Step | Scope and invariant | Evidence to require |
| --- | --- | --- |
| 1. Freeze the baseline | Fix the integrated sidebar and tabs tree. Locate the active owner contracts and the existing AR and V anchors. Record that the CLI accepts `--new-window` while the installed editor remains a single window. | Baseline `current`, selected baseline assertions after approval, and failed-before controls for independent routing, session writes and Quit. |
| 2. Register native editors | Add a bounded native lifecycle for editor windows with separate lifetime and session IDs and explicit permissions. Reuse platform-specific title bar, menus, minimum dimensions and startup behavior. Keep the finished route behind an internal registration boundary until close and persistence are wired. | Native registration and event-target tests, unknown or stale caller refusal, parallel create, failed bootstrap, ACL and settings exclusion. |
| 3. Bind open and command ownership | Route File, View, launch input and queued opens to one editor. Enforce one editable owner for the authorized canonical file identity. Reserve Save As and rename targets before disk operations. Keep the current authorized path-validation rules. | Focused-menu and external-open tests, mixed batches, duplicate signals, competing opens and Save As, delayed or stale acknowledgements, Windows and Linux accelerators where applicable. |
| 4. Scope workspace operations | Give each editor a lease on its root and file listeners. Scope tree delivery and search requests by the caller's lifetime. Reference counts release the underlying watcher after the last owner leaves. | Same-root and different-root fixtures, collision and foreign cancellation checks, revoke and close races. |
| 5. Coordinate sessions and close | Add independent session records to the existing native atomic storage boundary. Migrate the old format, project the primary session for older builds, and consume restore once per editor. Use a per-window close transaction and an app-wide Quit transaction. Defer discards/teardown until the app-level commit. | Session migration and concurrent writes, exact-byte Close matrix, mixed Quit dispositions, failed save or final persistence, acknowledgement timeout, stale callback and existing legacy compatibility tests. |
| 6. Enable the user entry points | Expose New Window through the native File menu and established command route. Keep the completed lifecycle reachable from standard installer builds. Reconcile localized command names, focus and Settings behavior. | Native menu and focused-window checks, visible New Window action, input and geometry proofs, same identity on signed or unsigned QA artifact according to the lane. |
| 7. Accept one candidate | Run full relevant CI, Chromium and WebKit, native macOS and Windows on the installed candidate, and the supported Linux smoke. Test independent unsaved buffers in real editor windows. Record exact artifact digests and verify the acceptance ledger and changed-code coverage. | AC-MW-01 through AC-MW-08, editor-tabs AC-10 and AC-14, AC-15 coverage policy, recorded receipts and artifacts cleaned up. |

Steps 3, 4 and 5 can share the registry contract from step 2. The executable GRACE plan should declare only real dependencies and explicit shared write scope. Exposing New Window depends on the safe close and session paths.

## Verification and execution gates

- Use the existing `grace lint --path . --assertions current` preflight. After specification approval, write `plan.xml` with exact baseline, target and final assertions, canonical paths, command budgets and the actual task dependency graph. The package uses selected target evidence while the implementation is in progress.
- Extend existing `characterization-save-close.spec.ts`, `session-close-commit.spec.ts`, `session-restore.spec.ts`, `editor-tab-strip.spec.ts`, native Rust harnesses and IPC type and parity checks where the production contract allows. Measure scope from the exact integration baseline. Keep browser-shim results separate from installed native release evidence in the test ledger.
- The installed macOS and Windows cases record the artifact hash, two native editor IDs, separate starting and edited bytes, action window, exact post-action bytes and the untouched second draft. The Linux smoke verifies supported native menu, keyboard and pin/visibility routes.
- After three independent clean product, user and architecture reviews on the same approved content, use the selected final assertions before applying and archiving. Confirm release readiness through the release-train owner workflow.
