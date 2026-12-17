# T-010 sidebar pane shell

The implementation worktree was fast-forwarded to main at `d60875d53b555ea44043674e86712e279bfe4237`. The approved plan remains active for the remaining tasks.

The same Chromium probe measured a 28 CSS px peak excursion on the legacy base and 0 CSS px after introducing the pane shell. On the candidate, Chromium and WebKit both kept `notes.md` under the fixed pointer over 33 sampled frames per run. This measurement covers opening a document with one expanded root. It does not replace the full per-action geometry matrix.

The final scoped run passed 42 cases across Chromium and WebKit, including the sidebar suite and the existing visibility, empty-state and multi-root suites. It covers the 600 × 400 keyboard route and restoration of the same live tree, expanded folder and 96 CSS px scroll offset after switching panes and reopening the sidebar. Screenshots at 600 × 400 and 1440 × 900 were inspected in Paper and Ink where applicable. The GRACE target gate passed all four declared commands using Node 22.22.2, with zero lint errors. Current lint also reported zero errors.

The full Node 22.22.2 run passed 7,008 tests and isolated 33 environment failures in the native runner helper suite. Its macOS fixture expects a sibling lib directory, which the npm-distributed Node binary lacks. The unchanged suite passed all 71 tests when rerun with the same Node binary in an isolated bin/lib layout. No product or test source was changed to address the toolchain layout.

The legacy Opened files surface remains below the roots pending T-040. The dedicated Open documents surface, transactional pin and history operations, Recent grouping and visibility, and editor-tab drops are subsequent tasks.

Icon review against the 24 November final interactive mock found two mismatches. The final implementation uses its exact history path and both paths of the filled pin, including the original transform and stroke. The existing Files icon already matched. The chrome icon registry and sidebar unit run passed 17 tests. Chromium and WebKit both passed the updated compact tab test asserting the mock geometry in the rendered UI.
