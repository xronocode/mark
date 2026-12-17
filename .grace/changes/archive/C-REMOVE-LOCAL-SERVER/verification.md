# Remove the local server: inventory and verification plan

Line numbers refer to the base commit the specification was written against
and are frozen by plan task T-001 before implementation.

## What the server is, and what depends only on it

| Layer | Fact | Where |
|-------|------|-------|
| Listener | axum on `127.0.0.1:0`, started at every download-edition launch; the store build compiles the spawn out | `src-tauri/src/main.rs:1126-1181` (`cfg(not(feature = "app-store"))` at the spawn), `live_server.rs:2711-2780` |
| Routes | `/ext/pair`, `/ext/text-insert`, `/ext/context`, `/ext/apply`, `/stream/open`, `/stream/patch`, `/stream/close`, `/stream/heartbeat`, debug-only `/debug/auth` | `live_server.rs:2715-2725` |
| Descriptor | `live-endpoint.json` in the durable data root; written at start, never cleaned on exit (`cleanup_endpoint` has no caller), so it goes stale after every quit | `live_endpoint.rs:71-100, 228` |
| Extension host | Mark as a client of extension processes on loopback (`discovery.rs`, `invoke.rs`), with pairing secrets, grants and revoke-pending markers in the OS credential store: `ext:{id}:shared_secret`, `ext:{id}:approved_grant`, `ext:{id}:revoke_pending` | `auth.rs:71, 208, 290` |
| Host reachability | The renderer calls only `mt_ext_list`, `mt_ext_discover`, `mt_ext_enable` and `mt_ext_disable` (Extensions gallery). `mt_ext_invoke` has no renderer caller. `mt_ext_text_insert` and `mt_ext_text_transform` always return `ext_text_op_refused`. Enable mints the credential that only the removed routes consume | `extensionGallery/index.vue:213, 253, 294`; `text_ops.rs:88-129` |

Conclusion used by the spec: everything in `m045_ext` is either the server or
exists to authorize its clients, so the whole module goes (OQ-1).

## Inventory: delete

Backend (all under `src-tauri/src/m045_ext/`, 10 450 lines in total): `live_server.rs` (2 795), `live_endpoint.rs` (461), `live_bridge.rs` (260), `auth.rs` (477), `discovery.rs` (348), `invoke.rs` (468), `manifest.rs` (206), `registry.rs` (280), `text_ops.rs` (129), `mod.rs` (409), `tests.rs` (4 617, 140 tests).

Backend edits outside the module:
- `src-tauri/src/main.rs:168` module declaration; `:660-666` seven command registrations; `:1126-1181` setup block (including the `LiveServerState` literal and endpoint publication); `:1206` `.manage(m045_ext::ExtRegistry::new())`; header notes at `:57-61`.
- `src-tauri/Cargo.toml:61` `axum`; recheck `url` (`:52`), `rand` (`:59`) and tokio features; `keyring` (`:41`) stays for `mt_secret_*` in `m019_datacenter.rs`.
- `src-tauri/Entitlements.plist:15-17` `com.apple.security.network.server` and its comment; `network.client` at `:12-14` stays (OQ-2).
- `src-tauri/src/m001_validate.rs` and `test/fixtures/ipc-channels/tauri.v2.json:85-140` (seven `mt::ext::*` channels).

Renderer:
- `src/renderer/src/components/liveViewer/index.vue` (131 lines), mounted at `pages/app.vue:20, 181`.
- `src/renderer/src/components/extensionGallery/index.vue` (635) and `textOps.js` (236); `bootstrap-ipc.js:73, 474` (`initTextOpsListener`).
- `src/renderer/src/prefComponents/tabs/advanced/sheets/extensionsSheet.vue`; `advanced/index.vue:67-69, 100, 163, 210`.
- `src/renderer/src/store/editor.js:1898-1959` live-document ownership actions and the `liveDocument` binding (13 references in `src` and `tests`).
- `src/renderer/src/components/editorWithTabs/editor.vue`: ack, text-op and context relays (`:179-203` notes, `:3608-3700`, `:3874`).
- `src/renderer/src/ipc/contract/types.ts:151-157, 444-470`.
- Locale keys: `static/locales/*.json` top-level `extensions` object (`en.json:1961`) and `preferences.advanced.customise.extensions` (`en.json:528`) in all ten locales; the markdown `preferences.markdown.extensions` section is a different feature and stays.

Tests deleted or reduced: `tests/e2e/live-stream-ownership.spec.ts` (280), `tests/renderer/store/live-stream-ownership.test.js` (154), `tests/renderer/components/liveViewer.test.js` and `liveViewer/index.test.js` (126, 520), `extensionGallery.test.js`, `extensionGallery/index.test.js`, `extensionGallery/textOps.test.js`, `textOps.test.js` (126, 484, 519, 181); entries in `tests/renderer/components/editor-coverage.test.js:111-112, 3404-3413, 3609`, `tests/renderer/pages/app.test.js:23`, `app-deep.test.js:39`, `tests/renderer/bootstrap-ipc.test.ts:178`, `src/renderer/__tests__/bootstrap-ipc.test.js:173`, `tests/renderer/i18n/locale-keys.test.js:82-83, 158-170`, `tests/renderer/util/extension-theme-tokens.test.js:5, 41`, and the e2e shim comment at `tests/e2e/fixtures/tauri-shim.ts:326`.

Documents and metadata: `PRIVACY.md:8`; `tools/release/asc-metadata.md:60`; `docs/release-notes-en-drafts.md:107-109`; Guide pages (`static/guide/*.md`) mention neither the server nor extensions. `CHANGELOG.md` history stays; the release owner writes the 2.9.3 entry.

GRACE: `M-045` and `V-M-045` in `.grace/graph/index.xml:116`, `features.xml:1747-2388`, `flows.xml:2831-2883`, `runtime.xml:29`, `.grace/verification/index.xml:122`, `features.xml:1989-2446`, `.grace/context/deployment.xml:4966-5097`. Frozen: `docs/knowledge-graph.xml`, `docs/development-plan.xml`, `docs/verification-plan.xml`.

## Inventory: keep (looks related, is not)

- `m016_updater.rs` and `m068_rollback.rs` loopback listeners and `reqwest` calls are test fixtures and the update client.
- `playwright*.config.ts`, `tools/check-quicklook.mjs` and the quicklook tests use loopback only to run tests.
- `m001_lifecycle.rs::check_stale` is event-generation logic, unrelated to the descriptor file.
- Live reload of local files (`tests/e2e/live-reload-scroll.spec.ts`, `store/live-reload*`) is a file watcher feature.
- The Agent CLI (own socket or pipe, own descriptor) is out of scope and must not import from the removed module.

## User-visible consequences

1. Live preview from agents and tools disappears until a CLI replacement exists (owner decision).
2. Paired clients stop working permanently; no re-pair path.
3. Preferences, Advanced, Customise loses the Extensions row.
4. The LIVE indicator and streamed tabs disappear.

## Migration note

First launch after upgrade, once, best effort: remove a stale `live-endpoint.json` from the durable data root; remove the three credential records for every manifest still present in the former discovery directories (`~/.config/mark/extensions` for the canonical release identity, and `<data root>/extensions` on macOS and Windows and for alternate profiles; see `discovery.rs:92-108`); do not delete extension files. Records for manifests that are no longer on disk cannot be listed through the credential API and remain inert (OQ-3). Logs carry counts only.

## Verification entries to add

- V-SRC-GATE: `tests/tools/no-local-server.test.mjs` pins no axum, no serving TCP bind in non-test sources, no `network.server`, policy text without a listener claim.
- V-MIGRATE: Rust tests with an injected credential backend (seed, run, rerun, backend failure, profile isolation, no secret in logs).
- V-IPC-PARITY: startup validation and `typecheck:ipc` pass with the seven commands gone.
- V-RUNTIME: listening-socket probe on a built app, fresh and upgraded profile, negative probes of `/ext/pair`, `/stream/open`, `/debug/auth` on a stale port (connection refused), run in the isolated QA VM.
- The Agent CLI suite still passes on top of this change.

## Dependencies and ordering

- Land after the Agent CLI change; both touch `main.rs`, `m001_validate.rs`, `test/fixtures/ipc-channels/tauri.v2.json` and `PRIVACY.md`. This change owns the removal of the live-server text; the CLI change adds its own sentence.
- After both are on main, drop the M-045 entry from the C-AGENT-CLI AffectedAreas and the M-045 wording in its Relationship note.
