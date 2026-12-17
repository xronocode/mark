# Editor tab strip execution

T-010 is verified. The checkpoints below record the T-020 through T-040 integrations. Full change acceptance and coverage remain open.

| Evidence | Result |
| --- | --- |
| Visibility and order unit tests | 37 passed |
| New policy modules, V8 per-file minimum | 100% statements, branches, functions and lines in each of the two files |
| Policy and existing renderer regressions together | 276 passed across 23 test files |
| GRACE current integrity | Zero errors. The earlier seven warnings remain and three additional warnings identify overlapping approved scopes. Execution is sequential. |
| Full selected target and runtime scenario ledger | Pending. The full target includes native and browser commands for subsequent tasks. The preliminary assertion check reported six commands requiring execution opt-in. |

The coverage reported here is limited to the two T-010 policy files. Scenario acceptance, changed-code coverage for shared sources, native platform evidence and final GRACE validation remain pending.

## T-020 startup and open routes

The renderer uses the active startup configuration and the native bootstrap defaults the strip on when the canonical key is absent or invalid. Welcome has no editor strip. Saved, untitled, live and guide opens or workspace folder additions do not force it on. The legacy bootstrap dispatch sends only the sidebar state.

The editor boot suite first failed three new regression cases against the previous implementation. The revised targeted renderer suite passed 166 tests across eight files. The renderer build and IPC typecheck passed. Chromium passed 17 tests for compact windows and recently closed documents, including first and second document opens under default and explicitly hidden visibility. The native bootstrap edit has not passed an installed-shell run yet.

## T-020 and T-030 integration checkpoint

The editor uses the canonical visibility preference for View and the searchable Settings row. The renderer commits writes before changing visibility, serializes intents per window, re-reads authoritative state on shared preference notifications, and guards late startup and invalidated preference replies. The native View dispatch selects the focused editor. The strip shows a named New Tab button. A saved Markdown file can be pinned from its Document info disclosure or directly from the empty Pinned pane. Browser tests cover both entry points, focus transfer, stale document metadata, correct hidden-strip copy, and the existing recovery and overflow paths.

The Chromium and WebKit run passed 39 cases. Three additional legacy Settings keyboard cases failed in an exploratory WebKit run and reproduced on the unchanged integration baseline. The established Chromium cases remain in scope. The tab-strip WebKit project covers the editor tab-strip, Open documents and Recently Closed scenarios.

The verified pure policies retain 100 percent coverage. Pin grouping, canonical same-group drag, displayed-order close and recovery integration, and final change-wide coverage are still open. The native Rust check compiles the candidate. Installed macOS, Windows and Linux shell acceptance is pending.

The checkpoint source tree, excluding this evidence note, is `f204e5071ea2b76d11f045b9a2505d85ba308aac`. The full Vitest run passed 7,083 tests across 467 files with one existing skip and three existing TODOs. Rust passed 767 tests with one ignored on the second full run. The first Rust run exposed an updater test that rejects the macOS `/tmp` symlink in the executable path. Re-running under the real target path resolved it without a source or test change. The pinned Node binary required its isolated runtime directory layout for the native fixture cases. Renderer build, IPC typecheck and current GRACE integrity passed.

## T-040 grouping and recovery checkpoint

Source tree excluding this evidence note is `09b735ef1687e929adf1d1af0fd1a79a38e0d367`. Editor tabs, Open documents and Next/Previous use the same pinned-first projection. Close all captures displayed indices before removal. The new recovery cases include unchanged pins and pin membership updated while the editor is on Welcome. The pointer case checks reorder in both groups, cancellation across groups, and preservation of the active document. Existing drag-to-Pinned behavior is exercised through the original browser suite.

The two-browser targeted run passed eight scenarios. An extended pointer scenario passed in both engines after adding ordinary-group movement. A targeted unit run passed 127 tests, and the current boundary suite passed 34 after fixing Dragula's self-reference at release. IPC typecheck and current GRACE lint passed. The broad Vitest run started before the last drag fix and stopped after tool failures and editor test timeouts. Its three tool failures passed in isolation. Installed-shell evidence and change-wide line and branch coverage remain pending.

Of the editor tests that timed out in the broad run, the cursor case passed in isolation. The table-dialog case still exceeded the same five-second limit in isolation. It also timed out with the same limit on the unchanged integration baseline. No test timeout was changed.

## Drag destination regression follow-up

Source tree excluding this evidence note is `3e41fb63359a9c77d425cc94a3ae7735df4bb3b4`. Renaming a captured destination inside its existing pin group originally allowed an open drag to continue. The new regression failed before the fix. The gesture now checks live tab identity, pathname and pin membership, cancels on drift, and tears down the validation watcher on completion. Both browser engines confirm cancellation when the destination is renamed during a real pointer drag.

The full Vitest run passed 7,085 tests in 467 files, with one existing skip and three existing TODOs. Chromium and WebKit passed all 87 selected browser scenarios. GRACE current integrity passed with zero errors and ten existing warnings. No timing thresholds were changed. The full application acceptance and change-wide coverage remain open.

## 2.9.2 candidate preparation

The owner designated this change for 2.9.2 after 2.9.1 shipped. The local integration worktree is on the published v2.9.1 target and then-current main `e7b0597cf0ecbad09ac1791847d0bbd176b18280`. First applied the existing sidebar prerequisite, then the tab-strip change. Both patches applied without conflicts or product-code drift. The 2.9.1 release manifests and version declarations were inherited from main.

| Boundary | Git tree |
| --- | --- |
| Sidebar prerequisite on release base | `4d0208b0fc6f5dd96585ed914b9e3e46bb458aab` |
| Both layers on release base before this checkpoint note | `62c2b2ce1039048548d13930c5b095bd4f18f534` |

On the resulting source tree, Vitest passed 7,086 tests with three existing TODOs. Rust passed 767 tests with one ignored. Chromium and WebKit passed 87 browser scenarios. Both policy modules retained 100% statements, branches, functions and lines. IPC typecheck, renderer build and GRACE current and baseline assertions passed.

The isolated debug macOS bundle passed a smoke check in the real application. Observed Welcome without a strip, the first saved file with the strip, hide from View, pin from Document info while hidden, preservation of the hide choice and saved pin across an application restart, opening a second file while hidden, and the Settings switch restoring the strip in the editor. The pinned alpha tab preceded the ordinary beta tab, and the New Tab button opened an untitled buffer. Closed the QA app normally and removed its test executables and bundle. Retained receipts and snapshots separately.

The sidebar prerequisite still requires integration. Full changed-code coverage and installed Windows and Linux acceptance remain open, as does the complete native acceptance matrix. This record tracks a local candidate. Release train admission and publication have separate gates.

## Independent sidebar candidate and tab acceptance checks

Prepared the sidebar prerequisite as local commit `e565426c` on `e7b0597c` and moved the tab branch onto it without changing the staged source tree. The repository safety scan rejected the raw menu icon masks. The Rust menu now includes those masks as a reviewable text array, with all 4,864 alpha values preserved in the same order. The standalone sidebar source tree is `9d9ddd56a0eb6dec3a2408008e2f2837aadeb437`. The commit safety review passed. The focused renderer suite passed 254 tests, the Chromium and WebKit suite passed 42 scenarios after building the renderer, and the four target assertion commands passed. The combined native menu suite passed 32 tests after the asset change.

Added renderer regressions for focusing the new Pinned row, invalidating a press when the active file changes, and preserving Document info on a failed pin write. Routed the existing Welcome, first-document visibility and New Tab scenarios through the dedicated `editor-tab-strip.spec.ts` named in the approved plan. The combined product and test tree before this note is `3092fa3c08616378cece672086b652d573e4a089`.

The six planned target commands passed individually, including 41 Chromium and WebKit scenarios in the final source. The dedicated Chromium coverage run passed 48 scenarios and attributed V8 execution through the renderer's source maps. The policy modules remained at 100%. On the changed renderer lines mapped by the unit coverage report, the unit and browser runs together hit 299 of 313 lines. The unit reports hit 235 of 292 mapped branch arms. The browser line attribution is available separately from the branch counts. The broad coverage run was stopped after repeated timeouts. All 38 document-operation tests passed in a subsequent focused run. The full non-instrumented Vitest rerun passed 7,091 tests in 467 files with three existing TODOs.

The instrumented macOS Rust harness passed 767 tests with one ignored. It recorded 22 unexecuted counted region entries on changed lines in the native menu, startup and compatibility code. The Windows polygon built the renderer under pinned Node 22.22.2 and passed `cargo check --locked --bin mark` from a hash-verified source archive matching the post-mask product code. Its interactive desktop was disconnected, so installed-window acceptance remains open on Windows, along with the Linux shell pass and the rest of the native matrix.
