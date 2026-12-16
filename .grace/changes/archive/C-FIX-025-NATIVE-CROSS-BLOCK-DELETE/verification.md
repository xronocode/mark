# Native cross-block deletion verification

The change shipped through PR #403 and is part of the Mark 2.9.2 release.

- `tests/renderer/muya/native-cross-block-delete.test.js` passes seven of seven cases (destroyed selection, caret parked in a table cell, forward delete, usable-caret control, selection ending in a table cell, stale render range for Backspace and Cut).
- `tests/e2e/cross-block-delete.spec.ts` passes eight of eight on the Chromium and `webkit-cross-block-delete` projects against a fresh production build.
- The `webkit-cross-block-delete` project is part of the WebKit CI group, and the hosted `test` workflow on the 2.9.2 main head is green.
- Verification anchors: V-M-012 (`scenario-fix-025-native-cross-block-delete`); the delivery record is `FIX-025` in `docs/acceptance/registry.json`.
