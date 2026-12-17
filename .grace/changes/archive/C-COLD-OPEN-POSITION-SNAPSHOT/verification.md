# Cold open position snapshot verification

The change prepares one authoritatively committed reading-position entry during the primary launch drain. The renderer applies that position before the selected tab exists, so the tab is built from it before the normal adoption ticket is committed. Existing store cleanup runs after the commit.

The first task reads an exact-path position entry from the committed preferences without disk I/O, writing or migration. The payload extension is limited to the primary launch drain, and ordinary native open calls keep their existing format. The `cold_open_position` Rust test checks the exact saved and absent entries without exposing other profile records.

The second task defines a reducer path that applies the snapshot while the normal preference read stays pending. Manual reopen still waits for its serialized restore. The bootstrap listener ordering (native begin, tab commit, native commit, then position pruning, including refusal and legacy delivery) is covered by the vitest suites for `bootstrap-ipc`, `editor-position-memory` and `file-position-store`. Verification anchors are V-M-005, V-M-011 and V-M-025.

The candidate's full regression passed these commands on the frozen 2.9.2 candidate; the release-train acceptance journal records the per-condition evidence.

## Rerun on the 2.9.2 main head

The `cold_open_position` Rust test passes. The `bootstrap-ipc`, `editor-position-memory` and `file-position-store` suites pass (51 tests). The production build passes.
