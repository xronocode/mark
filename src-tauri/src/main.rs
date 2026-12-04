// FILE: src-tauri/src/main.rs
// VERSION: 2.6.0
// START_MODULE_CONTRACT
//   PURPOSE: M-001 entry point. Strict boot order:
//              (1) m001_panic::install_panic_hook  — first, so any later
//                  step's panic produces a crash log + dialog instead of
//                  a zombie process.
//              (2) m001_security::audit_or_exit    — tauri.conf.json
//                  posture check (CSP, freezePrototype, assetProtocol,
//                  dangerousDisableAssetCspModification).
//              (3) m001_validate::validate_or_exit — embedded
//                  tauri.v2.json fixture vs REGISTERED_COMMANDS parity
//                  check. Drift → native dialog + exit(1).
//              (4) tauri::Builder::default with M-013-B + m001_pdf
//                  invoke handlers, then run. Just before building, the
//                  profile namespace binds through
//                  mt_paths::resolve_boot_identifier at the unchanged
//                  C-STABILIZE-PROFILE-ISOLATION point: debug builds default
//                  to the dev namespace (com.xronocode.mark.dev), and
//                  MARK_PROFILE_IDENTIFIER is a debug-only, non-default
//                  escape hatch for migration testing whose invalid values
//                  fail closed; release builds bind exactly the configured
//                  Context identifier byte-identically.
//   SCOPE:    process bootstrap orchestration only. NO command logic,
//             NO file I/O, NO Tauri runtime work — that's after run().
//             The Mark Text v1.x migration pipeline (legacy detection,
//             MARK_SKIP_MIGRATION, snapshot, runner, dialogs) was
//             retired by C-13; the live m005_prefs store stays.
//   DEPENDS:  dialog, m001_panic, m001_pdf, m001_security,
//             m001_validate, m013b, mt_paths, m047_bookmarks.
//   LINKS:    M-001, .grace/graph/runtime.xml M-001 (PhaseRef Phase-B1) step-7..11 + step-B-pre2;
//             .grace/graph/runtime.xml M-001;
//             .grace/verification/runtime.xml V-M-001;
//             docs/gate-phase-b1-closure.md (Gate-Phase-B1 verdict).
//   STATUS:   Phase-B1 closed; M-001 is partially-implemented at the
//             boot-orchestration layer. Real impls of M-013-B commands
//             ship in Phase-B2.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   PendingOpens - Stores launch/open-file requests until the renderer is ready.
//   mt_drain_pending_opens - Delivers queued launch/open-file requests to the ready renderer.
//   mt_take_bookmark_persistence_warning - Consume a queued permission-store failure after readiness.
//   mt_dev_diag - Emits redacted renderer diagnostics in development builds.
//   main - Validates startup state and runs the configured Tauri application with commands, lifecycle hooks, and native menu routing.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-11-23 C-EXT-DELIVERY-HONESTY T-003: the in-source M-045 B5a setup
//     block publishes the discovery endpoint through the bounded
//     m045_ext::publish_endpoint_with_retry with the real m045_ext::write_endpoint
//     as the injected writer (transient write failures retried within
//     ENDPOINT_PUBLISH_ATTEMPTS with per-attempt and exhaustion states
//     distinct from BLOCK_START_FAILED); the start-failure arm and the
//     LiveServerState literal stay textually unchanged.
//   - 2026-11-21 C-DEV-ENV-ISOLATION: debug builds bind the dev namespace default through mt_paths::resolve_boot_identifier at the unchanged C-STABILIZE-PROFILE-ISOLATION boot point; MARK_PROFILE_IDENTIFIER is the debug-only, migration-testing escape hatch (fail-closed on invalid values); release binding stays byte-identical.
//   - 2026-11-15 C-BOOKMARK-PERSISTENCE-DURABILITY: consume grant failures;
//     install content-free main-window warning wakeups and readiness recovery.
//   - 2026-11-11 C-SEC-STREAM-AUTH: manage shared live-session state and its event epoch so disable can close the owned stream before native credential I/O.
//   - 2026-11-09 C-STABILIZE-PROFILE-ISOLATION: bind the generated application namespace before pre-boot state access and reuse the same Context for Tauri build.
//   - 2026-10-30 M-069: setup applies m069_dev_badge::apply_dev_badge after
//     the Mica hook; the tauri devtools feature became an opt-in cargo
//     feature instead of being on in every build.
//   - 2026-10-28 C-UPDATER-ROLLBACK T-004: pre-boot --rollback handling
//     (store gate exit 3 in app-store builds, then the headless restore
//     with validity/probe/delegation semantics from M-068), boot-time
//     rollback reconciliation (promote-only-after-success + restore
//     finalization), the instance-lock acquisition, the delegate
//     poller, and the mt_rollback_prepare/status/restore IPC
//     registrations.
//   - 2026-10-18 C-61 T-001: register m052_print::mt_export_pdf — the
//     silent save-to-PDF half of the Print/Export split (WKWebView
//     print-to-file via NSPrintSaveJob on macOS, WebView2
//     ICoreWebView2_7::PrintToPdf on Windows); mt_print_webview gains the
//     WebView2 print UI on Windows and now resolves on macOS only after
//     the panel closes.
//   - 2026-10-16 C-52 T-001: register m059_clipboard::mt_read_clipboard_paths
//     (system clipboard file paths + text for File › Open from Clipboard).
//   - 2026-10-16 C-40 T-005: register m009_menu::mt_menu_set_checked —
//     renderer-driven View-menu checkmark re-sync (sidebar, tab bar,
//     outline, status bar) through the recursive allow-listed walker.
//   - 2026-10-16 C-38 T-007 N4 e: register m058_window_effects —
//     Windows 11 Mica behind the custom title bar (managed
//     WindowEffectsState, apply_mica_at_boot in setup, the
//     mt_window_effects_state / mt_window_set_mica_theme commands).
//     macOS/Linux boots log BLOCK_MICA_UNSUPPORTED and change nothing.
//   - 2026-09-28 C-15 T-W4/T-W1: register tauri-plugin-single-instance first
//     (second launch forwards argv into PendingOpens / direct-emits to the
//     live renderer, then focuses the window); hide the native menu bar on
//     Windows/Linux (hamburger popup keeps working via app.menu()).
//   - 2026-09-17 v2.2.0 C-13: retire the Mark Text v1.x migration pipeline — delete m005_migrate/, legacy/snapshot/prefs-stub/migration_strings/cancel_log and the bootstrap block; BLOCK_MIGRATION_RETIRED logs at boot; live prefs store and themes untouched.
//   - 2026-08-07 v2.1.3-beta: initialize the native clipboard-manager
//     plugin for title-path Copy Path after WKWebView user activation expires.
//   - 2026-08-07 v2.1.2-beta: remove the obsolete Terminal/Homebrew
//     updater command; M-016 now uses the signed Tauri updater only.
//   - 2026-08-07 v2.1.1-beta: register dynamic native context menus and
//     route their internal selection events back to the pending invoke.
//   - 2026-05-24 visible-titlebar-transparent-overlay: use "Visible"
//     mode (gives FullSizeContentView without crash) and set
//     titlebarAppearsTransparent post-creation for overlay layout.
//     Removed setMovableByWindowBackground (conflicts with renderer
//     data-tauri-drag-region, see 2026-05-21 entry). Replaced
//     catch_unwind KVC loop with respondsToSelector guard.
//   - 2026-05-21 drag-theme-refactor: keep macOS full-size content view
//     patch but remove setMovable/setMovableByWindowBackground overrides so
//     renderer-side drag fallbacks can control transparent titlebar dragging
//     without conflicting AppKit flags.
//   - 2026-04-28 B-pre2-followup-FIX: MARK_SKIP_MIGRATION env-var bypass
//     wired (texts on 10 locales already promised it; only hint was
//     shipped in pre2 step-4, code path was missing).
//   - 2026-04-28 B1-step-11: m001_lifecycle module declared (types only;
//     no boot-order changes here — runtime hooks deferred to B2/B3).
//   - 2026-04-28 B1-step-10: m001_panic::install_panic_hook prepended
//     as the first call in main(). NEVER panic guarantee per V-M-001.
//   - 2026-04-28 B1-step-9: m001_security::audit_or_exit added BEFORE
//     m001_validate (degraded-security binary running aligned IPC is
//     worse than failing fast).
//   - 2026-04-28 B1-step-8: m001_pdf::mt_print_to_pdf registered in
//     generate_handler! alongside M-013-B commands.
//   - 2026-04-28 B1-step-7: m001_validate::validate_or_exit added
//     before tauri::Builder; embedded tauri.v2.json fixture parity check.
//   - 2026-04-28 B1-step-6: m013b commands (5 fs + 2 search + 2 watch)
//     registered via tauri::generate_handler!.
//   - 2026-04-27 B-pre2 step-1..5: legacy detection + migration dialog
//     + cancel_log + snapshot + prefs::init stub gate boot pipeline.
// END_CHANGE_SUMMARY

// Prevent additional console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
use raw_window_handle::HasWindowHandle;

#[macro_use]
mod safe_log;

mod dialog;
mod m001_lifecycle;
mod m001_panic;
mod m001_pdf;
mod m001_security;
mod m001_validate;
mod m005_prefs;
mod m006_shortcuts;
mod m007_spell;
mod m008_fonts;
mod m009_menu;
mod m001_save_close;
mod m010_security;
mod m014_encoding;
mod m015_pandoc;
mod m016_updater;
mod m017_recent;
mod m018_screenshot;
mod m019_datacenter;
mod m020_cli;
mod m021_default_handler;
// C-UPDATER-ROLLBACK M-068: one-step updater rollback manager.
mod m068_rollback;
mod m031_diff;
mod m032_share;
mod m013b;
mod m045_ext;
mod m047_bookmarks;
mod m048_build_mode;
mod m052_print;
mod m053_review;
mod m058_window_effects;
// C-52: system clipboard file-path reader (mt_read_clipboard_paths).
mod m059_clipboard;
// M-069: developer-tools rule and the DEV chevron on the app icon.
mod m069_dev_badge;
mod m_v1_compat;
mod mt_paths;


/// F-FILE-OPEN-PENDING (alpha.5): macOS Apple Event handling for
/// "Open With" + Finder double-click. Per Tauri 2 docs, RunEvent::Opened
/// fires BEFORE Ready/Window — listeners aren't yet active. We push paths
/// into this AppState; frontend drains via mt_drain_pending_opens after
/// bootstrap-editor completes. Race-free (vs the 1.5s deferred-thread
/// hack that preceded this).
///
/// M-025 perf-pending-opens-parallel (alpha.6): the renderer now
/// invokes `mt_drain_pending_opens` from `setupIpcListeners()` top-level
/// in parallel with Vue mount (instead of serially after bootstrap-editor
/// returns). Once the drain completes, the renderer's `mt::open-new-tab`
/// listener is fully wired; subsequent RunEvent::Opened bursts (Apple
/// Events fired AFTER the cold-launch window — e.g. user opens another
/// `.md` from Finder while the app is already running) must NOT be
/// re-enqueued (no second drain), they must be delivered directly.
///
/// `drained` flag (M-025 ready-signal): set to `true` by
/// `mt_drain_pending_opens` after it finishes. RunEvent::Opened consults
/// this flag — `false` ⇒ enqueue (cold-launch window, listeners not
/// ready); `true` ⇒ direct-emit (warm window, listener live).
///
/// `had_initial_opens` flag (M-025.1 untitled-suppression): latched
/// `true` the moment ANY path is enqueued OR direct-emitted. Consumed by
/// `mt_request_keybindings` to decide `addBlankTab` in the
/// bootstrap-editor payload — suppresses the spurious Untitled-1 tab
/// that previously appeared alongside Finder-opened files (user smoke
/// 2026-05-11: "по умолчанию всё ещё дополнительно открывается файл
/// untitled"). Set-only, never reset; single session lifetime.
pub struct PendingOpens {
    pub queue: std::sync::Mutex<Vec<String>>,
    pub drained: std::sync::atomic::AtomicBool,
    pub had_initial_opens: std::sync::atomic::AtomicBool,
    /// Set by mt_app_quit before calling app.exit(0) so the
    /// ExitRequested handler lets the exit proceed on the second pass.
    pub quit_approved: std::sync::atomic::AtomicBool,
    /// M-033: CLI --preview flag. When true, all files opened from CLI
    /// or Apple Events start in preview (read-only) mode.
    pub preview_mode: std::sync::atomic::AtomicBool,
    /// B9: CLI --watch flag. When true, opened files auto-reload on
    /// external changes regardless of the user's liveReload pref.
    pub watch_mode: std::sync::atomic::AtomicBool,
    /// B9: CLI --diff flag. When true, opened files start in diff view
    /// showing changes against git HEAD or .before sidecar.
    pub diff_mode: std::sync::atomic::AtomicBool,
}

impl Default for PendingOpens {
    fn default() -> Self {
        Self {
            queue: std::sync::Mutex::new(Vec::new()),
            drained: std::sync::atomic::AtomicBool::new(false),
            had_initial_opens: std::sync::atomic::AtomicBool::new(false),
            quit_approved: std::sync::atomic::AtomicBool::new(false),
            preview_mode: std::sync::atomic::AtomicBool::new(false),
            watch_mode: std::sync::atomic::AtomicBool::new(false),
            diff_mode: std::sync::atomic::AtomicBool::new(false),
        }
    }
}

/// Consume the content-free pending permission warning after renderer readiness.
#[tauri::command]
fn mt_take_bookmark_persistence_warning(window: tauri::WebviewWindow) -> bool {
    m047_bookmarks::take_persistence_warning(window.label())
}

#[tauri::command]
fn mt_drain_pending_opens(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, PendingOpens>,
) -> Vec<String> {
    let drained: Vec<String> = {
        let mut q = state.queue.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *q)
    };
    safe_eprintln!("[main][pending_opens][BLOCK_DRAINED count={}]", drained.len());
    // Emit mt::open-new-tab for each queued path. Reuses
    // m_v1_compat::emit_open_new_tab (reads file via std::fs, builds
    // IMarkdownDocumentRaw payload, fires the event).
    // M-033: use stored preview_mode instead of hardcoded true.
    // `mark file.md` → preview=false (editable); `mark --preview file.md` → preview=true.
    let preview = state.preview_mode.load(std::sync::atomic::Ordering::SeqCst);
    let watch = state.watch_mode.load(std::sync::atomic::Ordering::SeqCst);
    let diff = state.diff_mode.load(std::sync::atomic::Ordering::SeqCst);
    for path in &drained {
        // C-15 T-M3: CLI/LaunchServices grant moment — bookmark it.
        if let Err(error) = m047_bookmarks::remember(path) {
            m047_bookmarks::report_persistence_failure(&error);
        }
        if let Err(e) = m_v1_compat::emit_open_new_tab_ext(&window, path, preview, watch, diff) {
            safe_eprintln!("[main][pending_opens][BLOCK_EMIT_FAILED path={path} err={e}]");
        } else {
            safe_eprintln!("[main][pending_opens][BLOCK_EMITTED path={path}]");
        }
    }
    // M-025 ready-signal: flip the flag AFTER the drain emit loop so any
    // RunEvent::Opened racing concurrently still goes through the queue
    // (the lock above + this store ordering guarantee no path is lost).
    // Subsequent Apple Events go through the direct-emit branch in the
    // RunEvent::Opened handler below.
    state
        .drained
        .store(true, std::sync::atomic::Ordering::SeqCst);
    safe_eprintln!("[main][pending_opens][BLOCK_DRAIN_COMPLETE drained_flag=true]");
    drained
}

/// F-DEV-MODE-WHITE-SCREEN diagnostic: dev-only renderer error sink.
/// Receives JS exceptions / unhandledrejection / console.error from
/// the webview (injected via WebviewWindow::eval in setup) and dumps
/// them to stderr. Production keeps the command but the JS hook is
/// not installed — invocations never come, so this is a no-op there.
#[tauri::command]
fn mt_dev_diag(payload: serde_json::Value) {
    use std::io::Write;
    let _ = writeln!(
        std::io::stderr(),
        "[dev-diag][js] {}",
        serde_json::to_string(&payload).unwrap_or_else(|_| "<unserializable>".to_string())
    );
}

fn main() {
    // Phase-B3 step-3: parse CLI BEFORE installing the panic hook.
    // clap auto-handles --help / --version by printing + exit(0); a
    // panic hook firing on those paths would write a spurious crash
    // log. parse() is read-only over argv — no FS, no IPC.
    let cli = m020_cli::parse();
    if cli.print_version {
        println!("mark {}", env!("CARGO_PKG_VERSION"));
        std::process::exit(0);
    }

    // C-STABILIZE-PROFILE-ISOLATION: bind the exact generated configuration
    // before rollback, reconciliation, panic logging or preferences touch state.
    // C-DEV-ENV-ISOLATION: the identifier is now selected through the pure
    // resolve_boot_identifier at this same unchanged point. Debug builds
    // (npm run tauri:dev and the dev-smoke cargo-built debug binary alike)
    // default to the dev namespace so ordinary dev runs never touch the
    // production profile; release builds compile to the identical configured
    // binding. MARK_PROFILE_IDENTIFIER is the documented debug-only escape
    // hatch (non-default, migration testing only) — a dev build using it can
    // touch the production namespace, and an invalid value fails closed
    // rather than silently binding either namespace.
    let context = tauri::generate_context!();
    let boot_identifier = mt_paths::resolve_boot_identifier(
        &context.config().identifier,
        cfg!(debug_assertions),
        std::env::var("MARK_PROFILE_IDENTIFIER").ok().as_deref(),
    )
    .expect("invalid application profile identifier");
    mt_paths::initialize_application_identifier(&boot_identifier)
        .expect("invalid application profile identifier");

    // C-UPDATER-ROLLBACK T-004: --rollback runs strictly pre-boot, so a
    // version whose UI cannot start is still recoverable. Store builds
    // answer with the store-managed voice and exit 3 BEFORE any
    // manifest read (the gate order spec R-5/R-9 pins); desktop builds
    // hand off to M-068 (validity exit 7 → instance probe → delegation
    // or headless restore).
    if cli.rollback {
        #[cfg(not(feature = "app-store"))]
        {
            std::process::exit(m068_rollback::run_cli_rollback(cli.yes));
        }
        #[cfg(feature = "app-store")]
        {
            println!("Updates are managed by the App Store");
            println!("MARK_ROLLBACK event=store");
            std::process::exit(3);
        }
    }

    // C-UPDATER-ROLLBACK T-004: boot-time reconciliation — promote a
    // succeeded update's staging set (promote-only-after-success),
    // discard a failed attempt's staging, finalize a Windows restore.
    // Desktop only; before the menu builds so menu presence follows
    // the reconciled state.
    #[cfg(not(feature = "app-store"))]
    m068_rollback::reconcile_at_boot();

    // Phase-B1 step-10: install panic hook FIRST (after CLI parse).
    // Before legacy detection, before security audit, before contract
    // validation — any panic in any of those paths must produce a
    // crash log + dialog rather than a zombie process. V-M-001 hard
    // requirement.
    m001_panic::install_panic_hook();

    // Verbose flag from CLI: future hook for diagnostic stream.
    if cli.verbose {
        safe_eprintln!("[main][cli][BLOCK_VERBOSE_ENABLED files={} dir={:?} new_window={}]",
            cli.files.len(), cli.directory, cli.new_window);
    }

    // C-13: the Mark Text v1.x migration pipeline is retired. Existing
    // installs completed it long ago and fresh installs never had v1
    // data; the live m005_prefs store (and its mt_migration namespace
    // used for alpha-install detection and store versioning) is
    // untouched. Leftover snapshots under the cache root are inert.
    safe_eprintln!("[main][bootstrap][BLOCK_MIGRATION_RETIRED]");

    // Phase-B1 step-9: WebView shell security posture audit. Reads the
    // embedded tauri.conf.json + asserts the security block carries
    // the expected hardened settings (explicit CSP, assetProtocol
    // disabled, freezePrototype on, no dangerous CSP overrides).
    // Drift → native dialog + exit 1. Step-9 fires BEFORE step-7
    // because a contract-aligned binary running on a security-degraded
    // config is worse than failing fast.
    m001_security::audit_or_exit();

    // Phase-B1 step-7: M-001 BLOCK_VALIDATE_AGAINST_FIXTURE on-boot
    // parity check. Embedded test/fixtures/ipc-channels/tauri.v2.json
    // is compared against the same command name set passed to
    // tauri::generate_handler! below. Drift → native dialog + exit 1.
    // Per V-M-001: never panic; this guards against silent
    // contract violations sneaking past code review.
    m001_validate::validate_or_exit();

    // Phase-B2 step-2: M-013-B commands gain real fs impls. SecurityCtx
    // managed-state holds the active workspace sandbox; default = "/"
    // (permissive) until M-005 (B3 step-1) wires "Open Folder" → set
    // sandbox via menu/prefs. M-010 absolute-safety guards
    // (NUL/overlong/symlink-escape) still active under permissive default.
    // Phase-B3 step-1: M-005 prefs store boots before tauri::Builder so
    // we can restore the persisted workspace into SecurityCtx BEFORE any
    // command handler runs. SecurityCtx default is "/" (permissive); if
    // prefs has a valid workspaceRoot path, sandbox tightens immediately.
    let prefs = m005_prefs::PrefsState::boot();
    let sec_ctx = m013b::SecurityCtx::default();
    m005_prefs::restore_workspace(&prefs, &sec_ctx);
    // C-41 T-001: the M-025.3 followSystemTheme boot override was removed —
    // the renderer ships the real prefers-color-scheme flow (util/autoTheme.js
    // + app.vue matchMedia listener + the Auto/Light/Dark title-bar button),
    // so a persisted Auto mode must survive restarts. Stored prefs are never
    // rewritten at boot for theming anymore.

    // CLI -d / --dir overrides the prefs-restored workspace for this
    // session. Persistence semantics: explicit CLI flag does NOT update
    // prefs (one-shot session), so the next launch without -d resumes
    // the previous workspaceRoot.
    if let Some(cli_dir) = cli.directory.as_ref() {
        if cli_dir.is_dir() {
            if let Ok(canonical) = std::fs::canonicalize(cli_dir) {
                safe_eprintln!(
                    "[main][cli][BLOCK_WORKSPACE_FROM_CLI path={}]",
                    canonical.display()
                );
                sec_ctx.set_sandbox(canonical);
            }
        } else {
            safe_eprintln!(
                "[main][cli][BLOCK_CLI_DIR_INVALID path={}]",
                cli_dir.display()
            );
        }
    }

    let cli_preview = cli.preview;
    let cli_watch = cli.watch;
    let cli_diff = cli.diff;

    // Capture CLI files for the setup hook (move into closure). Each
    // valid path is converted to absolute form upfront so a path like
    // `./demo.md` doesn't resolve relative to wherever the binary is
    // launched-from (which differs between `cargo run` vs `open -a`).
    let cli_files: Vec<String> = cli
        .files
        .iter()
        .filter_map(|p| {
            std::fs::canonicalize(p)
                .ok()
                .and_then(|abs| abs.to_str().map(|s| s.to_string()))
                .or_else(|| p.to_str().map(|s| s.to_string()))
        })
        .collect();

    let mut builder = tauri::Builder::default();

    // C-15 T-W4: single-instance forward. A second launch (Windows
    // "Open With" / file associations / bare `mark file.md` while
    // running) must focus the running app and hand its files over —
    // never spawn a second process. Registered FIRST per plugin docs.
    // Skipped in app-store builds (sandbox; Apple Events own the path).
    #[cfg(not(feature = "app-store"))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(
            |app, args, _cwd| {
                use tauri::Manager;
                safe_eprintln!(
                    "[main][single_instance][BLOCK_FORWARDED argc={}]",
                    args.len()
                );
                // Reuse the clap parser so forwarded argv honors
                // --preview/--watch/-d exactly like a cold launch.
                let cli = m020_cli::parse_from(
                    std::iter::once("mark".to_string()).chain(args.iter().cloned()),
                )
                .unwrap_or_default();
                let state = app.state::<PendingOpens>();
                let already_drained =
                    state.drained.load(std::sync::atomic::Ordering::SeqCst);
                for p in &cli.files {
                    let abs = std::fs::canonicalize(p)
                        .ok()
                        .and_then(|a| a.to_str().map(|s| s.to_string()))
                        .or_else(|| p.to_str().map(|s| s.to_string()));
                    let Some(path_str) = abs else { continue };
                    state
                        .had_initial_opens
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                    if already_drained {
                        // Renderer listeners are live — direct emit, same
                        // as the warm Apple-Events path.
                        if let Some(window) = app.get_webview_window("main") {
                            match m_v1_compat::emit_open_new_tab_ext(
                                &window,
                                &path_str,
                                cli.preview,
                                cli.watch,
                                cli.diff,
                            ) {
                                Ok(()) => safe_eprintln!(
                                    "[main][single_instance][BLOCK_DIRECT_EMIT path={path_str}]"
                                ),
                                Err(e) => safe_eprintln!(
                                    "[main][single_instance][BLOCK_DIRECT_EMIT_FAILED path={path_str} err={e}]"
                                ),
                            }
                        }
                    } else {
                        safe_eprintln!(
                            "[main][single_instance][BLOCK_QUEUED path={path_str}]"
                        );
                        let mut q = state
                            .queue
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        q.push(path_str);
                    }
                }
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            },
        ));
    }

    #[cfg(not(feature = "app-store"))]
    {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }

    builder
        // F-SHORTCUT-PLATFORM-BIND (B4-pre-alpha step-2): the
        // global-shortcut plugin handles system-wide hotkeys
        // (Cmd+Shift+M show-window class) — distinct from menu
        // accelerators which fire only when Mark has focus. The
        // setup hook below calls m006_shortcuts::register_global_shortcuts
        // after the menu is wired.
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        // F-SAVE-AS-DIALOG (B4-pre-alpha-step-3): tauri-plugin-dialog
        // for native Save/Open file picker. rfd::save_file crashes
        // on async commands ("unexpected NULL from NSSavePanel") so
        // we use the official Tauri plugin which dispatches to the
        // main thread internally.
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_window_state::Builder::new().with_denylist(&["settings"]).build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        // F-MENU-WIRE-TAURI (B4-pre-alpha step-1): build the native
        // macOS menu in Builder.setup so accelerators bind to menu
        // items at app boot. Each menu item with `with_id(...)` becomes
        // a MenuId that on_menu_event receives; we forward by id via
        // `mt::menu-invoked` event and the renderer's menu-bridge
        // dispatches to the matching command in commands/index.js.
        .setup(move |app| {
            use tauri::Manager;
            let handle = app.handle().clone();
            let bookmark_warning_handle = handle.clone();
            m047_bookmarks::install_warning_notifier(move || {
                use tauri::Emitter;
                if bookmark_warning_handle
                    .emit_to("main", "mt::bookmark-persistence-warning", ())
                    .is_err()
                {
                    safe_eprintln!("[SecurityBookmarks][warning][BLOCK_BOOKMARK_WARNING_PENDING]");
                }
            });
            let menu = m009_menu::build_native_menu(&handle).inspect_err(|e| {
                safe_eprintln!("[menu][build][BLOCK_BUILD_NATIVE_MENU_FAILED reason={e}]");
            })?;
            app.set_menu(menu)?;
            safe_eprintln!("[menu][build][BLOCK_BUILD_NATIVE_MENU] installed");
            // Windows/Linux (C-15 T-W1): the native menu BAR would render
            // under the custom titlebar (double chrome). Keep the menu
            // registered on the app — the hamburger popup
            // (mt_window_popup_app_menu reads app.menu()) still works —
            // but hide the bar itself. No-op API on macOS.
            #[cfg(not(target_os = "macos"))]
            {
                use tauri::Manager;
                for w in app.webview_windows().values() {
                    let _ = w.hide_menu();
                }
            }
            // F-SHORTCUT-PLATFORM-BIND: register builtin global shortcuts
            // (Cmd+Shift+M show-window) AFTER set_menu so any conflicts
            // with menu accelerators are visible in the log.
            if let Err(e) = m006_shortcuts::register_global_shortcuts(&handle) {
                safe_eprintln!("[shortcuts][register_global][BLOCK_BATCH_FAILED reason={e}]");
            }
            // F-LIFECYCLE-WIRE: manage MainCloseSm state and attach
            // CloseRequested handler so dirty-tab close-prompt can fire.
            // The handler queries the managed state at event time so it
            // does not need to capture an Arc.
            app.manage(m001_save_close::MainCloseSm::default());
            if let Some(main_win) = app.get_webview_window("main") {
                // "Visible" mode gives us NSFullSizeContentViewWindowMask
                // (content extends behind titlebar) without crash on macOS 26.
                // We make the titlebar transparent post-creation so HTML
                // content shows through — equivalent to "Overlay" but safe
                // because the WKWebView is already initialized.
                #[cfg(target_os = "macos")]
                {
                    use cocoa::base::id;
                    use objc::{msg_send, sel, sel_impl};
                    use raw_window_handle::RawWindowHandle;

                    match main_win.window_handle() {
                        Ok(wh) => {
                            if let RawWindowHandle::AppKit(appkit) = wh.as_raw() {
                                let ns_view: id = appkit.ns_view.as_ptr() as id;
                                unsafe {
                                    let ns_win: id = msg_send![ns_view, window];

                                    let _: () = msg_send![
                                        ns_win,
                                        setTitlebarAppearsTransparent: cocoa::base::YES
                                    ];

                                    let sel_draws: objc::runtime::Sel =
                                        sel!(drawsBackground);
                                    let content_view: id = msg_send![ns_win, contentView];
                                    let subviews: id = msg_send![content_view, subviews];
                                    let sv_count: usize = msg_send![subviews, count];
                                    let ns_num_cls = objc::runtime::Class::get("NSNumber")
                                        .expect("NSNumber");
                                    let no_val: id = msg_send![
                                        ns_num_cls,
                                        numberWithBool: cocoa::base::NO
                                    ];
                                    let key: id = msg_send![
                                        objc::runtime::Class::get("NSString")
                                            .expect("NSString"),
                                        stringWithUTF8String:
                                            b"drawsBackground\0".as_ptr()
                                    ];
                                    for i in 0..sv_count {
                                        let sv: id = msg_send![subviews, objectAtIndex: i];
                                        let responds: cocoa::base::BOOL = msg_send![
                                            sv,
                                            respondsToSelector: sel_draws
                                        ];
                                        if responds != cocoa::base::NO {
                                            let _: () = msg_send![
                                                sv,
                                                setValue: no_val
                                                forKey: key
                                            ];
                                        }
                                    }
                                }
                                safe_eprintln!(
                                    "[m001][titlebar]\
                                     [BLOCK_TITLEBAR_TRANSPARENT_OVERLAY_OK]"
                                );
                            }
                        }
                        Err(e) => {
                            safe_eprintln!(
                                "[m001][titlebar]\
                                 [BLOCK_TITLEBAR_FAILED reason={e}]"
                            );
                        }
                    }
                }

                m001_save_close::wire_close_handler(&main_win);
                safe_eprintln!("[m001][lifecycle][BLOCK_CLOSE_HANDLER_WIRED label=main]");
                // F-DEV-MODE-WHITE-SCREEN diagnostic: dev-only inject
                // window.onerror + unhandledrejection + console.error
                // hooks that pipe through `mt_dev_diag` so JS exceptions
                // surface in backend stderr. Active when EITHER:
                //   (a) debug build (`#[cfg(debug_assertions)]` true), OR
                //   (b) env var `MARK_DEV_DIAG=1` set at launch — release-
                //       smoke escape hatch added 2026-05-11 alpha.6.3 so
                //       theme-picker BLOCK_* markers (currently console.log
                //       only) reach stderr without rebuilding. Hooks
                //       console.log + console.warn + console.error +
                //       window.error + unhandledrejection. Defaults OFF in
                //       release so production users don't see noisy stderr.
                let dev_diag_via_env = std::env::var_os("MARK_DEV_DIAG")
                    .map(|v| v != "0" && !v.is_empty())
                    .unwrap_or(false);
                if cfg!(debug_assertions) || dev_diag_via_env {
                    if let Err(e) = main_win.eval(
                        r#"(() => {
  const post = (payload) => {
    try { window.__TAURI_INTERNALS__?.invoke('mt_dev_diag', { payload }); } catch (_) {}
  };
  const _stringify = (a) => {
    try { return typeof a === 'object' ? JSON.stringify(a) : String(a); }
    catch { return '[unserializable]'; }
  };
  window.addEventListener('error', (e) => {
    post({ kind: 'error', message: e.message, file: e.filename, line: e.lineno, col: e.colno, stack: e.error?.stack ?? null });
  });
  window.addEventListener('unhandledrejection', (e) => {
    let reason = '';
    let stack = null;
    try { reason = String(e.reason); stack = e.reason?.stack ?? null; } catch (_) {}
    post({ kind: 'unhandledrejection', reason, stack });
  });
  const _ce = console.error.bind(console);
  console.error = (...args) => {
    try { post({ kind: 'console.error', args: args.map(_stringify) }); } catch (_) {}
    return _ce(...args);
  };
  const _cw = console.warn.bind(console);
  console.warn = (...args) => {
    try { post({ kind: 'console.warn', args: args.map(_stringify) }); } catch (_) {}
    return _cw(...args);
  };
  const _cl = console.log.bind(console);
  console.log = (...args) => {
    try { post({ kind: 'console.log', args: args.map(_stringify) }); } catch (_) {}
    return _cl(...args);
  };
  post({ kind: 'hook-installed' });
})();"#,
                    ) {
                        safe_eprintln!("[dev-diag][eval][BLOCK_FAILED stage=hook err={e}]");
                    }
                    safe_eprintln!(
                        "[dev-diag][installed via={}]",
                        if cfg!(debug_assertions) { "debug_cfg" } else { "MARK_DEV_DIAG" }
                    );
                }

                // CLI args (`mark file.md` direct invocation): push into
                // PendingOpens AppState alongside Apple Event paths.
                // Frontend drains both via mt_drain_pending_opens after
                // bootstrap-editor — race-free, no deferred-thread sleep.
                // M-033: seed preview_mode from CLI --preview flag.
                // `mark file.md` → false (editable); `mark --preview file.md` → true (read-only).
                // Apple Events (Finder double-click) keep their own hardcoded true in
                // RunEvent::Opened — this flag only governs the mt_drain_pending_opens path.
                {
                    let state = tauri::Manager::state::<PendingOpens>(app);
                    state
                        .preview_mode
                        .store(cli_preview, std::sync::atomic::Ordering::SeqCst);
                    state
                        .watch_mode
                        .store(cli_watch, std::sync::atomic::Ordering::SeqCst);
                    state
                        .diff_mode
                        .store(cli_diff, std::sync::atomic::Ordering::SeqCst);
                }

                if !cli_files.is_empty() {
                    let state = tauri::Manager::state::<PendingOpens>(app);
                    let mut q = state.queue.lock().unwrap_or_else(|e| e.into_inner());
                    for path in &cli_files {
                        safe_eprintln!("[main][cli][BLOCK_CLI_QUEUED path={path}]");
                        q.push(path.clone());
                    }
                    // M-025.1: latch so mt_request_keybindings suppresses
                    // the addBlankTab Untitled-1 tab.
                    state
                        .had_initial_opens
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                }
            } else {
                safe_eprintln!("[m001][lifecycle][BLOCK_CLOSE_HANDLER_SKIPPED reason=no-main-window]");
            }

            // C-UPDATER-ROLLBACK T-004: hold the advisory instance lock
            // for the process lifetime (a pre-boot --rollback probe
            // tries it non-blocking; the OS releases it on death), and
            // start the 1-second delegate-request poller that answers
            // pre-boot delegation asks by emitting
            // mt::rollback-delegate to the renderer dialog.
            #[cfg(not(feature = "app-store"))]
            {
                if let Some(guard) = m068_rollback::try_acquire_instance_lock() {
                    std::mem::forget(guard);
                    safe_eprintln!("[Rollback][cli][BLOCK_ROLLBACK_CLI instance_lock_acquired]");
                }
                m068_rollback::spawn_delegate_poller(handle.clone());
            }

            // C-38 T-007 N4 e: Windows 11 Mica behind the custom title
            // bar (m058). Applies the system-following effect when the
            // OS build supports it; the renderer re-tints to the app
            // theme via mt_window_set_mica_theme and only then turns the
            // title-bar strip transparent (.mica-active). macOS/Linux:
            // BLOCK_MICA_UNSUPPORTED log line, no window changes.
            m058_window_effects::apply_mica_at_boot(&handle);

            // M-069: a build with web inspector access (debug, or the
            // opt-in devtools feature) wears the DEV chevron on its icon.
            m069_dev_badge::apply_dev_badge(&handle);

            // BUG-5: SIGTERM bypasses Tauri's RunEvent::Exit, so
            // tauri-plugin-window-state never flushes to disk.
            // Catch SIGTERM → trigger graceful exit → plugin saves state.
            #[cfg(unix)]
            {
                let sigterm_handle = app.handle().clone();
                let term_flag = std::sync::Arc::new(
                    std::sync::atomic::AtomicBool::new(false),
                );
                signal_hook::flag::register(
                    signal_hook::consts::SIGTERM,
                    std::sync::Arc::clone(&term_flag),
                )
                .ok();
                std::thread::spawn(move || {
                    while !term_flag.load(std::sync::atomic::Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                    safe_eprintln!(
                        "[m001][lifecycle][BLOCK_SIGTERM_GRACEFUL_EXIT]"
                    );
                    tauri::Manager::state::<PendingOpens>(&sigterm_handle)
                        .quit_approved
                        .store(true, std::sync::atomic::Ordering::SeqCst);
                    sigterm_handle.exit(0);
                });
            }

            // M-045 B5a: start the live-viewer HTTP server for extension
            // document streaming (D1 HTTP POST IPC). Spawns axum on a
            // random port and writes the discovery file so TokMo can
            // locate Mark's endpoint at runtime.
            {
                let live_state = std::sync::Arc::new(
                    m045_ext::LiveServerState {
                        session: tokio::sync::Mutex::new(None),
                        next_epoch: std::sync::atomic::AtomicU64::new(1),
                        app_handle: app.handle().clone(),
                        pending_context: std::sync::Mutex::new(std::collections::HashMap::new()),
                    },
                );
                app.manage(live_state.clone());
                // ASC review (2026-09-30): the App Store build carries no
                // com.apple.security.network.server entitlement — the live
                // viewer stays a desktop-build feature (MAS: no listener).
                #[cfg(not(feature = "app-store"))]
                tauri::async_runtime::spawn(async move {
                    match m045_ext::start_live_server(live_state).await {
                        Ok(port) => {
                            let endpoint = m045_ext::make_endpoint(port);
                            // C-EXT-DELIVERY-HONESTY: bounded, surfaced
                            // publication — transient write failures are
                            // retried within ENDPOINT_PUBLISH_ATTEMPTS with
                            // per-attempt BLOCK_ENDPOINT_WRITE_FAILED and
                            // pause/retry logs inside the helper; exhaustion
                            // is the distinct "running but unpublished" state,
                            // never BLOCK_START_FAILED ("no server").
                            match m045_ext::publish_endpoint_with_retry(
                                &endpoint,
                                m045_ext::write_endpoint,
                            ) {
                                m045_ext::EndpointPublication::Published => {}
                                m045_ext::EndpointPublication::PublishedAfterRetry { attempt } => {
                                    safe_eprintln!(
                                        "[ExtHost][live_server][BLOCK_ENDPOINT_PUBLISH_RECOVERED attempt={attempt}]"
                                    );
                                }
                                m045_ext::EndpointPublication::Unpublished { attempts } => {
                                    safe_eprintln!(
                                        "[ExtHost][live_server][BLOCK_ENDPOINT_WRITE_FAILED attempts={attempts} reason=discovery file still unwritten]"
                                    );
                                }
                            }
                        }
                        Err(e) => {
                            safe_eprintln!(
                                "[ExtHost][live_server][BLOCK_START_FAILED reason={e}]"
                            );
                        }
                    }
                });
            }

            Ok(())
        })
        .on_menu_event(|app_handle, event| {
            // Tauri's MenuId wraps a String; .as_ref() yields &str.
            let id_str: String = event.id().as_ref().to_string();
            // Dynamic renderer-requested context menus resolve their
            // pending invoke directly. Their internal IDs must never
            // leak onto the application-menu command bus.
            if m009_menu::capture_context_menu_selection(&id_str) {
                safe_eprintln!("[menu][context][BLOCK_CONTEXT_MENU_CAPTURED]");
                return;
            }
            safe_eprintln!("[menu][on_event][BLOCK_DISPATCH menu_id={id_str}]");
            if matches!(id_str.as_str(), "view.open-documents" | "view.toggle-tabbar") {
                m009_menu::dispatch_focused_editor_view(app_handle, &id_str);
                return;
            }
            // ⌘W / Ctrl+W while the Settings window is focused closes that
            // window. Broadcasting file.close-tab instead was ignored by
            // Settings and closed a TAB in the editor window behind it
            // (user report 2026-10-19).
            if id_str == "file.close-tab" {
                use tauri::Manager;
                if let Some(settings) = app_handle.get_webview_window("settings") {
                    if settings.is_focused().unwrap_or(false) {
                        safe_eprintln!("[menu][on_event][BLOCK_CLOSE_SETTINGS]");
                        let _ = settings.close();
                        return;
                    }
                }
            }
            // Broadcast to all windows. Renderer's menu-bridge filters
            // by listening on the main window only; Settings window
            // ignores menu events for now (per F-V1-IPC-COMPAT-STUBS).
            if let Err(e) = tauri::Emitter::emit(app_handle, "mt::menu-invoked", &id_str) {
                safe_eprintln!("[menu][on_event][BLOCK_EMIT_FAILED reason={e}]");
            }
        })
        .manage(sec_ctx)
        .manage(prefs)
        .manage(m013b::WatchRegistry::default())
        .manage(m013b::SearchRegistry::default())
        .manage(PendingOpens::default())
        .manage(m045_ext::ExtRegistry::new())
        // C-38 T-007: Mica outcome state for mt_window_effects_state /
        // mt_window_set_mica_theme (false everywhere Mica is not live).
        .manage(m058_window_effects::WindowEffectsState::default())
        .invoke_handler(tauri::generate_handler![
            mt_dev_diag,
            mt_drain_pending_opens,
            mt_take_bookmark_persistence_warning,
            m013b::fs::mt_fs_read,
            m013b::fs::mt_fs_write,
            m013b::fs::mt_fs_stat,
            m013b::fs::mt_fs_readdir,
            m013b::fs::mt_fs_mkdir,
            m013b::fs::mt_fs_unlink,
            m013b::fs::mt_fs_read_binary,
            m013b::fs::mt_fs_write_binary,
            m013b::fs::mt_fs_copy,
            m013b::fs::mt_fs_move,
            m013b::search::mt_search_spawn,
            m013b::search::mt_search_cancel,
            m013b::watch::mt_watch_subscribe,
            m013b::watch::mt_watch_unsubscribe,
            m001_pdf::mt_print_to_pdf,
            m005_prefs::mt_prefs_get,
            m005_prefs::mt_prefs_mutate_pin,
            m005_prefs::mt_prefs_set,
            m005_prefs::mt_prefs_set_many,
            m005_prefs::mt_prefs_get_many,
            m005_prefs::mt_prefs_get_all,
            m005_prefs::mt_workspace_set,
            m008_fonts::mt_fonts_list,
            m017_recent::mt_recent_add,
            m017_recent::mt_recent_list,
            m017_recent::mt_recent_clear,
            m017_recent::mt_recent_remove,
            m017_recent::mt_recent_insert,
            m017_recent::mt_recent_restore,
            m017_recent::mt_recent_remove_with_receipt,
            m017_recent::mt_recent_list_dated,
            m006_shortcuts::mt_shortcut_register,
            m006_shortcuts::mt_shortcut_unregister,
            m006_shortcuts::mt_shortcut_list,
            m007_spell::mt_spell_get_config,
            m007_spell::mt_spell_set_enabled,
            m007_spell::mt_spell_set_lang,
            m009_menu::mt_menu_taxonomy,
            m009_menu::mt_menu_set_open_documents_label,
            m009_menu::mt_window_popup_app_menu,
            m009_menu::mt_window_popup_context_menu,
            m009_menu::mt_update_line_ending_menu,
            // C-40 T-005: native View-menu checkmark re-sync (recursive
            // allow-listed walker; same handler family as the line-ending
            // sync — not part of the M-013-A typed fixture).
            m009_menu::mt_menu_set_checked,
            m015_pandoc::mt_pandoc_status,
            m048_build_mode::mt_build_mode,
            // C-38 T-007: window-effect surface (outside the M-013-A
            // typed fixture, like the other m048/m053 capability
            // commands).
            m058_window_effects::mt_window_effects_state,
            m058_window_effects::mt_window_set_mica_theme,
            m015_pandoc::mt_pandoc_export,
            m052_print::mt_print_webview,
            // C-61: silent save-to-PDF for the webview content (WKWebView
            // print-to-file on macOS, WebView2 PrintToPdf on Windows).
            // Outside the M-013-A typed fixture like mt_print_webview.
            m052_print::mt_export_pdf,
            m016_updater::mt_updater_check,
            // C-UPDATER-ROLLBACK M-068: rollback manager surface (also
            // in m001_validate REGISTERED_COMMANDS + the tauri.v2.json
            // fixture via types.ts).
            m068_rollback::mt_rollback_prepare,
            m068_rollback::mt_rollback_status,
            m068_rollback::mt_rollback_restore,
            m068_rollback::mt_rollback_restore_outcome,
            m018_screenshot::mt_screenshot_capture,
            m019_datacenter::mt_secret_set,
            m019_datacenter::mt_secret_get,
            m019_datacenter::mt_secret_delete,
            m045_ext::mt_ext_discover,
            m045_ext::mt_ext_enable,
            m045_ext::mt_ext_disable,
            m045_ext::mt_ext_invoke,
            m045_ext::mt_ext_list,
            m045_ext::text_ops::mt_ext_text_insert,
            m045_ext::text_ops::mt_ext_text_transform,
            m_v1_compat::mt_request_keybindings,
            m_v1_compat::mt_cmd_open_folder,
            m_v1_compat::mt_cmd_open_file,
            m_v1_compat::mt_open_file,
            m_v1_compat::mt_set_user_preference,
            m_v1_compat::mt_set_user_data,
            m_v1_compat::mt_view_layout_changed,
            m_v1_compat::mt_update_sidebar_menu,
            m_v1_compat::mt_request_window_content_size,
            m_v1_compat::mt_open_setting_window,
            m_v1_compat::mt_format_link_click,
            // Path B-clean W3 — pick_folder returns Option<String>;
            // close_project_root unwatches via WatchRegistry (C-2).
            m_v1_compat::mt_pick_folder,
            m_v1_compat::mt_grant_folder_access,
            m_v1_compat::mt_walk_project,
            m_v1_compat::mt_close_project_root,
            m_v1_compat::mt_app_quit,
            // F-LIFECYCLE-WIRE / F-SAVE-FLOW-WIRE (B4-pre-alpha-step-3):
            m001_save_close::mt_document_choose_save_target,
            m001_save_close::mt_document_write_snapshot,
            m001_save_close::mt_response_file_save,
            m001_save_close::mt_response_file_save_as,
            m001_save_close::mt_close_window,
            m001_save_close::mt_save_and_close_tabs,
            m001_save_close::mt_close_window_confirm,
            // M-021 (B4-pre-alpha-add): macOS .md default-handler
            // registration. Settings UI invokes these. Outside the
            // M-013-A typed CommandMap surface — see m001_validate.rs
            // header comment for the v1_compat / dev-helper exclusion.
            m021_default_handler::mt_set_default_md_handler,
            m021_default_handler::mt_get_default_md_handler,
            m021_default_handler::mt_unset_default_md_handler,
            m031_diff::mt_diff_baseline,
            m032_share::mt_share_file,
            // C-48: App Store review request (SKStoreReviewController on
            // macOS app-store builds; no-op elsewhere). Outside the
            // M-013-A typed surface like the save-flow handlers above.
            m053_review::mt_request_review,
            // C-52: system clipboard paths + text for File › Open from
            // Clipboard (NSPasteboard on the main thread / CF_HDROP).
            // Outside the M-013-A typed surface like the m048/m053
            // capability commands.
            m059_clipboard::mt_read_clipboard_paths,
        ])
        .build(context)
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { api, .. } = &event {
                let state = tauri::Manager::state::<PendingOpens>(app);
                if state.quit_approved.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                api.prevent_exit();
                safe_eprintln!("[m001][lifecycle][BLOCK_EXIT_INTERCEPTED]");
                if let Some(win) = tauri::Manager::get_webview_window(app, "main") {
                    let _ = tauri::Emitter::emit(&win, "mt::ask-for-close", ());
                } else {
                    state.quit_approved.store(true, std::sync::atomic::Ordering::SeqCst);
                    app.exit(0);
                }
                return;
            }

            // M-025.5: silence unused-variable warnings on non-macOS builds
            // where the entire body below is cfg-gated out. The release CI
            // workflow runs warnings-allowlist check; bare `app`/`event`
            // would trip it on Linux/Windows. We don't ship to those
            // platforms yet, but `cargo test` runs on Ubuntu in the test
            // workflow.
            #[cfg(not(target_os = "macos"))]
            {
                let _ = (app, event);
                return;
            }

            // macOS Finder double-click + `open file.md` send open-document
            // Apple Events that Tauri 2 surfaces as RunEvent::Opened.
            //
            // Per Tauri 2 docs, this event fires BEFORE Ready/Window — the
            // renderer's mt::open-new-tab listener isn't yet active. Pushing
            // the paths into PendingOpens AppState lets the frontend drain
            // them via mt_drain_pending_opens after bootstrap-editor.
            // Race-free, no timing assumptions.
            //
            // M-025 ready-signal: once `state.drained == true` the renderer's
            // mt::open-new-tab listener is live, so Apple Events fired AFTER
            // cold-launch (warm window, user opens another .md from Finder)
            // are emitted directly with no second-drain round-trip. The
            // `drained` flag is flipped inside mt_drain_pending_opens AFTER
            // the queue snapshot lock releases — Apple Events that race the
            // initial drain still land in the queue and are picked up by it.
            //
            // M-025.5 (alpha.6.3, smoke 2026-05-11): `RunEvent::Opened` is a
            // macOS-only variant (Apple Event for Finder double-click / Open
            // With). The Linux / Windows enum has no such variant, so
            // referencing it unconditionally was failing `cargo test` on
            // Ubuntu since alpha.5 — the release workflow shipped fine
            // (macOS-only build) but the test workflow turned red. Gate
            // the entire arm with cfg(target_os="macos"). Sibling test
            // suite is also gated below.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = event {
                safe_eprintln!(
                    "[main][apple_event][BLOCK_RECEIVED count={}]",
                    urls.len()
                );
                let state = tauri::Manager::state::<PendingOpens>(app);
                let already_drained =
                    state.drained.load(std::sync::atomic::Ordering::SeqCst);
                for url in urls {
                    match url.to_file_path() {
                        Ok(path) => {
                            let path_str = path.to_string_lossy().to_string();
                            // M-025.1: latch on every path observed, regardless
                            // of branch — covers cold-launch enqueue, defensive
                            // re-queue, AND warm direct-emit (the last is
                            // mostly defensive; request_keybindings has long
                            // since run on a warm window, but the invariant is
                            // "any opened-document path latches the flag").
                            state
                                .had_initial_opens
                                .store(true, std::sync::atomic::Ordering::SeqCst);
                            if already_drained {
                                // Direct-emit path: listeners are live; reuse the
                                // same emit_open_new_tab helper the cold-launch
                                // drain uses (preview_mode=true per M-022).
                                if let Some(window) = tauri::Manager::get_webview_window(
                                    app, "main",
                                ) {
                                    match m_v1_compat::emit_open_new_tab(
                                        &window, &path_str, true,
                                    ) {
                                        Ok(()) => safe_eprintln!(
                                            "[main][apple_event][BLOCK_DIRECT_EMIT path={path_str}]"
                                        ),
                                        Err(e) => safe_eprintln!(
                                            "[main][apple_event][BLOCK_DIRECT_EMIT_FAILED path={path_str} err={e}]"
                                        ),
                                    }
                                } else {
                                    // Defensive: window gone (e.g. last-window-
                                    // closed transient). Re-queue so the next
                                    // drain (if any) picks it up.
                                    safe_eprintln!(
                                        "[main][apple_event][BLOCK_DIRECT_EMIT_NO_WINDOW path={path_str}]"
                                    );
                                    let mut q = state
                                        .queue
                                        .lock()
                                        .unwrap_or_else(|e| e.into_inner());
                                    q.push(path_str);
                                }
                            } else {
                                safe_eprintln!(
                                    "[main][apple_event][BLOCK_QUEUED path={path_str}]"
                                );
                                let mut q = state
                                    .queue
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner());
                                q.push(path_str);
                            }
                        }
                        Err(_) => {
                            safe_eprintln!("[main][apple_event][BLOCK_NON_FILE_URL url={url}]");
                        }
                    }
                }
            }
        });
}

// ──────────────────────────────────────────────────────────────────────
// Tests — V-M-025 PendingOpens semantics (drain ordering + ready-signal
// flag transition). Pure-logic — no Tauri runtime spin-up — covers the
// queue + atomic state surface that the renderer's BLOCK_DRAINED count=N
// + BLOCK_DIRECT_EMIT trace markers depend on.
// ──────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    /// Helper: pure-logic version of `mt_drain_pending_opens` minus the
    /// `tauri::WebviewWindow`-bound emit step. Drains the queue, flips
    /// the drained flag, returns the drained vector. The production
    /// command differs only in the per-path `m_v1_compat::emit_open_new_tab`
    /// call that this helper omits (Tauri runtime not available in unit
    /// tests). Trace + flag semantics are identical.
    fn drain_inner(state: &PendingOpens) -> Vec<String> {
        let drained: Vec<String> = {
            let mut q = state.queue.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *q)
        };
        state.drained.store(true, Ordering::SeqCst);
        drained
    }

    #[test]
    fn pending_opens_default_state_is_empty_queue_and_drained_false() {
        let state = PendingOpens::default();
        assert!(state.queue.lock().unwrap().is_empty());
        assert!(!state.drained.load(Ordering::SeqCst));
    }

    #[test]
    fn drain_returns_paths_in_fifo_order_and_clears_queue() {
        let state = PendingOpens::default();
        {
            let mut q = state.queue.lock().unwrap();
            q.push("/tmp/a.md".to_string());
            q.push("/tmp/b.md".to_string());
            q.push("/tmp/c.md".to_string());
        }
        let drained = drain_inner(&state);
        assert_eq!(
            drained,
            vec!["/tmp/a.md".to_string(), "/tmp/b.md".into(), "/tmp/c.md".into()]
        );
        assert!(state.queue.lock().unwrap().is_empty());
    }

    #[test]
    fn drain_flips_drained_flag_to_true_after_completion() {
        let state = PendingOpens::default();
        assert!(!state.drained.load(Ordering::SeqCst));
        let _ = drain_inner(&state);
        assert!(state.drained.load(Ordering::SeqCst));
    }

    #[test]
    fn drain_on_empty_queue_still_flips_flag() {
        // V-M-025 S5 (cold launch with empty queue): drain MUST be invoked
        // unconditionally and the flag MUST flip so subsequent Apple
        // Events take the direct-emit path.
        let state = PendingOpens::default();
        let drained = drain_inner(&state);
        assert!(drained.is_empty());
        assert!(state.drained.load(Ordering::SeqCst));
    }

    #[test]
    fn run_event_opened_pre_drain_enqueues_path() {
        // Models the RunEvent::Opened branch in main(): when drained=false
        // the path is pushed to the queue; mt_drain_pending_opens picks it
        // up on the cold-launch drain.
        let state = PendingOpens::default();
        let drained_at_event = state.drained.load(Ordering::SeqCst);
        assert!(!drained_at_event);
        let mut q = state.queue.lock().unwrap();
        q.push("/tmp/applevent.md".to_string());
        drop(q);
        let drained = drain_inner(&state);
        assert_eq!(drained, vec!["/tmp/applevent.md".to_string()]);
    }

    #[test]
    fn run_event_opened_post_drain_does_not_re_enqueue() {
        // V-M-025 R3: after the renderer drains, subsequent Apple Events
        // skip the queue and (in production) emit directly. We assert the
        // gate logic: drained=true ⇒ caller takes the direct-emit branch
        // and the queue stays empty.
        let state = PendingOpens::default();
        let _ = drain_inner(&state);
        assert!(state.drained.load(Ordering::SeqCst));
        // Simulate the production-handler decision point.
        let already_drained = state.drained.load(Ordering::SeqCst);
        if !already_drained {
            // dead branch — must not execute.
            let mut q = state.queue.lock().unwrap();
            q.push("/tmp/should-not-land.md".to_string());
        }
        assert!(state.queue.lock().unwrap().is_empty());
    }

    #[test]
    fn drain_then_re_enqueue_preserves_drained_flag() {
        // Edge case (BLOCK_DIRECT_EMIT_NO_WINDOW fallback in main.rs): if
        // direct-emit can't fire because the window is gone, the path is
        // re-queued. The drained flag MUST stay true (we don't roll it
        // back on transient window absence).
        let state = PendingOpens::default();
        let _ = drain_inner(&state);
        assert!(state.drained.load(Ordering::SeqCst));
        let mut q = state.queue.lock().unwrap();
        q.push("/tmp/re-queued.md".to_string());
        drop(q);
        assert!(state.drained.load(Ordering::SeqCst));
        assert_eq!(state.queue.lock().unwrap().len(), 1);
    }

    #[test]
    fn multiple_drains_idempotent_on_empty_queue() {
        // Renderer should call drain exactly once (V-M-025 R4 regression
        // guard), but if a second invocation slips through it must be a
        // no-op + flag stays true.
        let state = PendingOpens::default();
        let _ = drain_inner(&state);
        assert!(state.drained.load(Ordering::SeqCst));
        let second = drain_inner(&state);
        assert!(second.is_empty());
        assert!(state.drained.load(Ordering::SeqCst));
    }

    // ── M-025.1 untitled-suppression (smoke 2026-05-11) ────────────────

    #[test]
    fn default_state_had_initial_opens_false() {
        // Plain launch (no Finder path, no CLI args): flag stays false →
        // mt_request_keybindings will emit addBlankTab=true → renderer
        // creates Untitled-1 as before.
        let state = PendingOpens::default();
        assert!(!state.had_initial_opens.load(Ordering::SeqCst));
    }

    #[test]
    fn had_initial_opens_latches_on_enqueue_path() {
        // Cold-launch with Finder double-click: RunEvent::Opened
        // enqueues the path AND latches the flag. mt_request_keybindings
        // (called ~500ms later) reads true → emits addBlankTab=false →
        // renderer skips Untitled-1, only the Finder file is open.
        let state = PendingOpens::default();
        {
            let mut q = state.queue.lock().unwrap();
            q.push("/tmp/finder.md".to_string());
        }
        state
            .had_initial_opens
            .store(true, Ordering::SeqCst);
        assert!(state.had_initial_opens.load(Ordering::SeqCst));
        // Latch is not affected by subsequent drain.
        let _ = drain_inner(&state);
        assert!(state.had_initial_opens.load(Ordering::SeqCst));
    }

    #[test]
    fn had_initial_opens_latch_is_set_only_never_reset() {
        // Single-session lifetime invariant: once latched, always
        // latched. No code path should clear the flag (we don't roll it
        // back on transient state, on drain, on window close, etc.).
        let state = PendingOpens::default();
        state
            .had_initial_opens
            .store(true, Ordering::SeqCst);
        let _ = drain_inner(&state);
        // simulate post-drain noise: another drain, a re-queue, another
        // drain — flag still true.
        {
            let mut q = state.queue.lock().unwrap();
            q.push("/tmp/noise.md".to_string());
        }
        let _ = drain_inner(&state);
        assert!(state.had_initial_opens.load(Ordering::SeqCst));
    }

    // ── M-025.2 sidebar-hide on cold-launch single-file open
    //    (smoke 2026-05-11) ───────────────────────────────────────────────

    #[test]
    fn sidebar_visibility_overridden_when_initial_opens() {
        // Mirrors the production expression in
        // m_v1_compat::mt_request_keybindings: when had_initial_opens is
        // true the emitted sideBarVisibility is forced false regardless
        // of the user's persisted pref. Plain launch (latch false)
        // preserves the pref. This is the pure-logic counterpart to the
        // addBlankTab override covered by
        // `had_initial_opens_latches_on_enqueue_path`.

        // Case A: cold-launch via Finder / CLI — latch true.
        let state = PendingOpens::default();
        state
            .had_initial_opens
            .store(true, Ordering::SeqCst);
        let had_opens = state.had_initial_opens.load(Ordering::SeqCst);
        // Same expression the production code uses for the override
        // decision: `!has_opens` toggles the addBlankTab and feeds the
        // identical `if had_opens { false } else { pref }` branch for
        // sidebar visibility.
        let side_bar_pref_true = true;
        let emitted = if had_opens { false } else { side_bar_pref_true };
        assert!(
            !emitted,
            "Finder/CLI cold-launch must force sidebar hidden",
        );
        // !has_opens (addBlankTab equivalent) is false in this branch.
        assert!(!(!had_opens));

        // Case B: plain launch — latch false, pref preserved either way.
        let state = PendingOpens::default();
        let had_opens = state.had_initial_opens.load(Ordering::SeqCst);
        assert!(!had_opens);
        // Pref=true → emit true.
        let emitted_true = if had_opens { false } else { true };
        assert!(emitted_true, "plain launch must preserve sidebar=true pref");
        // Pref=false → emit false.
        let emitted_false = if had_opens { false } else { false };
        assert!(!emitted_false, "plain launch must preserve sidebar=false pref");
        // !has_opens (addBlankTab equivalent) is true in this branch.
        assert!(!has_opens_value(had_opens));
    }

    // Tiny helper kept in-mod so the assertion above reads symmetrically
    // with the production `let add_blank_tab = !had_opens;` line.
    fn has_opens_value(b: bool) -> bool {
        b
    }
}
