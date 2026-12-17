# Reading position compare-and-set verification

The change uses the existing rollback-capable preference transaction as a compare-and-set for the reading position key. A reading position save, rename or prune commits only against the preferences value it used. After a conflict, the renderer retries from the latest committed value.

The plan's must-pass commands cover the renderer position store and memory suites, the bootstrap IPC test, and `npm run typecheck:ipc`. The native transaction is checked by the `reading_position_compare` Rust test. The browser fixture runs `npm run build` and then `tests/e2e/position-memory.spec.ts` on Chromium. Verification anchors are V-M-005 and V-M-011.

The acceptance criteria require that stale values are rejected without a write or broadcast, that absent-value semantics are preserved, and that the committed value survives a failed save. A paused-cleanup two-editor race must not overwrite the other editor's position. The default entry and normal save and rename behavior must stay unchanged when no conflict occurs. The browser fixture must return success only after the expected position snapshot is written, with one committed position after the event burst.

The candidate's full regression passed these commands on the frozen 2.9.2 candidate; the release-train acceptance journal records the per-condition evidence.

## Rerun on the 2.9.2 main head

The `reading_position_compare` Rust tests pass (2 tests). The renderer suites pass (51 tests), `npm run typecheck:ipc` passes, and `tests/e2e/position-memory.spec.ts` passes six of six on Chromium against a fresh production build.
