# Recent file opens in any editor window verification

The change lets a Recent row open a file in every editor window. The renderer sends source `recent` from the sidebar Recent pane and the Welcome recent files. The native open accepts that source only for an exact path in the committed Recent list. A verified Recent open, like a verified Pinned open, may then reacquire its saved capability in a window whose label is not `main`. A refused Recent or Pinned open shows the file-open notice, with a new access message in all ten locales.

The first task adds `contains_recent_path` and the source verification in `mt_open_file`. Rust tests cover source parsing for both payload shapes, a verified Recent path from an `editor-*` label, refusal of other, pinned-only, near-spelling and empty paths, the unchanged Pinned check and the unchanged plain-open fallback rules. The capability decision is tested as a pure function; the full command path needs a running Tauri app and was not exercised. Verification anchors are V-M-017 and V-M-033.

The second task routes Recent and Pinned row opens through `util/listedDocumentOpen`. The vitest suites for the helper, the Recent page, the sidebar panes, the editor store notice and the locale keys check the payload, the access notice, the generic notice and the absence of a duplicate notice for read and decode codes. The `sidebar-tree-redesign` e2e spec asserts the `recent` payload and the visible refusal notice in chromium and `webkit-tree`; the `welcome` spec asserts the payload in chromium. The verification anchor is V-M-011.

## Run on the branch head

- Rust: `listed_open` (1), `recent` (33), `pinned` (5), `capability` (10) and `m_v1_compat` (50) filters pass.
- Vitest: the five targeted files pass (205 tests, 3 todo); after the final test edits `fileSections` passes 86 and the helper 14. The full suite with coverage ran 7438 tests: 7432 passed and 3 timed out under machine load (`mas-pkg-smoke`, `chrome-icon-swap`, `export-docx-shapes`, all outside this change); the three files pass in isolation (20 tests). No coverage threshold was reported below its limit.
- Playwright: `sidebar-tree-redesign` and `welcome` pass in chromium (36); `sidebar-tree-redesign` passes in `webkit-tree` (27).
- `grace lint --change C-RECENT-OPEN-ANY-WINDOW --assertions target --runCommands` and `--assertions final --runCommands`: 5/5 commands passed, 0 errors.
