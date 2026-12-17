# Security hygiene: verification notes

## Where each item lives

- sec F-004: `src/muya/lib/parser/render/pelePipeline.js:237-250` (`insertSvg` assigns `target.innerHTML = svg`); callers at `:275, :303, :323, :428`. The sanitizer wrapper is `src/muya/lib/utils/dompurify.js`. A flowchart rendered by the bundled pele 1.10.0 contains no foreignObject, style or script; other diagram types are characterized by T-001.
- api F-007: `tools/stats-gateway/worker.mjs:116-119` (`PLATFORM_TABLE`), `:131-137` (`derivePkgUrl`), `:234-244` (`handlePkg`, counting and dashboard push). `/pkg` lives in the stats gateway Worker under `tools/stats-gateway`, not in a site Worker. `OS_TABLE` (`:104`) is a Set and is safe.
- sec F-001 (P5): `src-tauri/src/m015_pandoc.rs` (202 lines; `mt_pandoc_status`, `mt_pandoc_export`), registered at `main.rs:156, 636, 643`; wrapper `src/renderer/src/ipc/runtime/integrations.ts:55-62`, export at `ipc/runtime/index.ts:83`, contract `ipc/contract/types.ts:140-141, 394-398`; the only status consumer is the `window.commandExists` shim at `_shims/install-window-globals.js:562-577`, and no source file calls `commandExists`. Export is native (DOCX, RTF, PDF via the print panel), so nothing needs pandoc.

## Items satisfied by the server removal (not repeated here)

sec F-006 (pair rate limit), sec F-009 and auth F-010 (`/debug/auth`), api F-009 (uniform `/stream/*` refusal), and the P9 policy mismatch are all closed by C-REMOVE-LOCAL-SERVER; api F-006 is closed by the same removal. api F-005 (rollback confirmation) and sec F-008 are separate and not in this change.

## Negative evidence required

- Hostile SVG fixtures fail before the repair and pass after.
- Inherited-key `/pkg` requests fail before the repair (redirect plus data point) and return 404 with no data point after.
- `git grep` for the pandoc names returns nothing in `src`, `src-tauri/src`, `test` and `tests`.
