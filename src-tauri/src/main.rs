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
//                  tauri.v2.json fixture vs registered contract commands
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
//   - C-EDITOR-MULTIWINDOW: use one IPC declaration for the runtime dispatcher and typed contract validation.
//   - C-EDITOR-MULTIWINDOW: deliver bookmark warnings to a live editor and authorize the drain by readiness.
//   - C-EDITOR-MULTIWINDOW T-005: register the AppKit Quit guard during macOS setup.
//   - C-EDITOR-MULTIWINDOW T-003: bind the cold launch drain to readiness and retain each request’s own open options.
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
//     WindowEffectsState, apply_editor_mica in native editor setup, the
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

#[macro_use]
mod safe_log;

mod dialog;
mod m001_editor_windows;
mod m001_editor_sessions;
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
mod m001_cli_channel;
mod m020_cli;
mod m020_cli_client;
mod m020_cli_endpoint;
mod m020_cli_proto;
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
/// into this AppState until the primary editor registers its listeners.
/// The initial-open latch suppresses the blank tab and automatic restore.
#[derive(Default)]
pub struct PendingOpens {
    queues: std::sync::Mutex<LaunchQueues>,
    pub quit_approved: std::sync::atomic::AtomicBool,
    pub(crate) explicit_new_editor: bool,
    setup_complete: std::sync::atomic::AtomicBool,
    creating_for_external_open: std::sync::atomic::AtomicBool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LaunchOpen {
    pub(crate) path: String,
    pub(crate) preview: bool,
    pub(crate) watch: bool,
    pub(crate) diff: bool,
    retried: bool,
}

#[derive(Debug, PartialEq)]
pub(crate) enum DeferredLaunch {
    File(LaunchOpen),
    NewWindow(Vec<LaunchOpen>),
}

#[derive(Default, PartialEq)]
enum LaunchPhase {
    #[default]
    Waiting,
    Delivering,
    Ready,
}

#[derive(Default)]
struct LaunchQueue {
    phase: LaunchPhase,
    requests: Vec<LaunchOpen>,
    initial_open: bool,
}

#[derive(Default)]
struct LaunchQueues {
    unassigned: Vec<LaunchOpen>,
    editors: std::collections::HashMap<m001_editor_windows::EditorTarget, LaunchQueue>,
}

impl PendingOpens {
    fn lock(&self) -> std::sync::MutexGuard<'_, LaunchQueues> {
        self.queues.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Return a request for direct delivery only after this editor drains.
    fn submit(
        &self,
        request: LaunchOpen,
        target: Option<&m001_editor_windows::EditorTarget>,
    ) -> Option<LaunchOpen> {
        let mut queues = self.lock();
        let Some(target) = target else {
            queues.unassigned.push(request);
            return None;
        };
        let queue = queues.editors.entry(target.clone()).or_default();
        if queue.phase == LaunchPhase::Ready {
            return Some(request);
        }
        queue.initial_open = true;
        queue.requests.push(request);
        None
    }

    pub(crate) fn had_initial_opens(&self, target: &m001_editor_windows::EditorTarget) -> bool {
        let queues = self.lock();
        queues.editors.get(target).is_some_and(|queue| queue.initial_open)
            || (target.label() == "main" && !queues.unassigned.is_empty())
    }

    fn begin_drain(&self, target: &m001_editor_windows::EditorTarget, adopt_unassigned: bool) -> bool {
        let mut queues = self.lock();
        let queue = queues.editors.entry(target.clone()).or_default();
        if queue.phase != LaunchPhase::Waiting {
            return false;
        }
        queue.phase = LaunchPhase::Delivering;
        if adopt_unassigned && !queues.unassigned.is_empty() {
            let mut initial = std::mem::take(&mut queues.unassigned);
            let queue = queues.editors.get_mut(target).expect("draining queue");
            initial.append(&mut queue.requests);
            queue.initial_open = true;
            queue.requests = initial;
        }
        true
    }

    fn next_batch(&self, target: &m001_editor_windows::EditorTarget) -> Vec<LaunchOpen> {
        let mut queues = self.lock();
        let Some(queue) = queues.editors.get_mut(target) else {
            return Vec::new();
        };
        if queue.requests.is_empty() {
            queue.phase = LaunchPhase::Ready;
        }
        std::mem::take(&mut queue.requests)
    }

    pub(crate) fn remove_target(&self, target: &m001_editor_windows::EditorTarget) -> Vec<LaunchOpen> {
        self.lock().editors.remove(target).map(|queue| queue.requests).unwrap_or_default()
    }
}

/// Consume the content-free pending permission warning after renderer readiness.
#[tauri::command]
fn mt_take_bookmark_persistence_warning(
    window: tauri::WebviewWindow,
    editors: tauri::State<'_, m001_editor_windows::EditorWindows>,
) -> bool {
    m047_bookmarks::take_persistence_warning(editors.ready_target(window.label()).is_some())
}

#[tauri::command]
fn mt_drain_pending_opens(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, PendingOpens>,
    editors: tauri::State<'_, m001_editor_windows::EditorWindows>,
) -> Vec<String> {
    use tauri::Manager;
    let Some(target) = editors.target(window.label()) else {
        return Vec::new();
    };
    let adopt_unassigned = target.label() == "main" || editors.target("main").is_none();
    if !editors.mark_ready(&target) || !state.begin_drain(&target, adopt_unassigned) {
        return Vec::new();
    }
    let mut drained = Vec::new();
    loop {
        let batch = state.next_batch(&target);
        if batch.is_empty() {
            break;
        }
        for request in batch {
            deliver_launch_open(window.app_handle(), &target, &request, "pending_opens");
            drained.push(request.path);
        }
    }
    safe_eprintln!("[main][pending_opens][BLOCK_DRAINED count={}]", drained.len());
    safe_eprintln!("[main][pending_opens][BLOCK_DRAIN_COMPLETE drained_flag=true]");
    drained
}

fn deliver_launch_open(
    app: &tauri::AppHandle,
    editor: &m001_editor_windows::EditorTarget,
    request: &LaunchOpen,
    origin: &str,
) {
    let path = &request.path;
    let (success, failure) = if origin == "pending_opens" {
        ("BLOCK_EMITTED", "BLOCK_EMIT_FAILED")
    } else {
        ("BLOCK_DIRECT_EMIT", "BLOCK_DIRECT_EMIT_FAILED")
    };
    // The original editor's initial drain can restore the committed position
    // without making its adoption ticket wait for a renderer preference read.
    let include_startup_position = origin == "pending_opens" && editor.label() == "main";
    match m_v1_compat::emit_external_open(app, editor, request, include_startup_position) {
        Ok(()) => safe_eprintln!("[main][{origin}][{success} path={path}]"),
        Err(error) => {
            safe_eprintln!("[main][{origin}][{failure} path={path} err={error}]");
            if error == "MT_EDITOR_UNAVAILABLE" {
                use tauri::Manager;
                let windows = app.state::<m001_editor_windows::EditorWindows>();
                let stale = windows.ready_target(editor.label()).as_ref() != Some(editor);
                let excluded = stale.then(|| editor.clone());
                retry_launch_opens(app.clone(), vec![request.clone()], excluded);
            }
        }
    }
}

fn cli_open_path(path: &std::path::Path, cwd: Option<&std::path::Path>) -> Option<String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        let cwd = cwd.filter(|cwd| cwd.is_absolute())?;
        cwd.join(path)
    };
    std::fs::canonicalize(&absolute).unwrap_or(absolute).into_os_string().into_string().ok()
}

fn submit_external_open(
    app: &tauri::AppHandle,
    request: LaunchOpen,
    origin: &str,
    excluded: Option<&m001_editor_windows::EditorTarget>,
) {
    use tauri::Manager;
    let quit = app.state::<m001_save_close::AppQuit>();
    let request = if quit.is_active() {
        let access = m047_bookmarks::ensure_access(&request.path);
        if m_v1_compat::build_open_new_tab_payload(access.as_str(), request.preview).is_err() {
            safe_eprintln!("[main][{origin}][BLOCK_EXTERNAL_OPEN_REFUSED_DURING_QUIT]");
            return;
        }
        let Some(request) = quit.defer_external_open(request) else { return; };
        request
    } else {
        request
    };
    let windows = app.state::<m001_editor_windows::EditorWindows>();
    let target = windows.launch_target(excluded);
    let path = request.path.clone();
    let pending = app.state::<PendingOpens>();
    let direct = pending.submit(request, target.as_ref());
    if let Some(editor) = target.as_ref() {
        if windows.target(editor.label()).as_ref() != Some(editor) {
            let mut retry = pending.remove_target(editor);
            retry.extend(direct);
            retry_launch_opens(app.clone(), retry, target);
            return;
        }
    }
    match (direct, target) {
        (Some(request), Some(target)) => deliver_launch_open(app, &target, &request, origin),
        (_, None) => create_editor_for_external_open(app),
        _ => safe_eprintln!("[main][{origin}][BLOCK_QUEUED path={path}]"),
    }
}

fn create_editor_for_external_open(app: &tauri::AppHandle) {
    use std::sync::atomic::Ordering;
    use tauri::Manager;

    let pending = app.state::<PendingOpens>();
    if !pending.setup_complete.load(Ordering::Acquire)
        || pending.creating_for_external_open.swap(true, Ordering::AcqRel)
    {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let windows = app.state::<m001_editor_windows::EditorWindows>();
        if windows.launch_target(None).is_none() {
            if let Err(error) = m_v1_compat::mt_cmd_new_editor_window(app.clone()).await {
                safe_eprintln!("[main][external_open][BLOCK_CREATE_EDITOR_FAILED reason={error}]");
            }
        }
        app.state::<PendingOpens>().creating_for_external_open.store(false, Ordering::Release);
    });
}

pub(crate) fn deliver_deferred_launches(app: &tauri::AppHandle, requests: Vec<DeferredLaunch>) {
    for request in requests {
        match request {
            DeferredLaunch::File(request) => submit_external_open(app, request, "quit_cancelled", None),
            DeferredLaunch::NewWindow(files) => spawn_cli_window(app.clone(), files),
        }
    }
}

fn resolve_launch_path(request: &LaunchOpen) -> Option<std::path::PathBuf> {
    let access = m047_bookmarks::ensure_access(&request.path);
    let path = m010_security::check_path(std::path::Path::new("/"), std::path::Path::new(access.as_str())).ok()?;
    let meta = std::fs::metadata(&path).ok()?;
    (meta.is_file() && meta.len() <= m013b::fs::MAX_READ_BYTES).then_some(path)
}

async fn open_cli_window(app: tauri::AppHandle, files: Vec<LaunchOpen>) -> Result<(), String> {
    use tauri::Manager;
    let quit = app.state::<m001_save_close::AppQuit>();
    let paths: Vec<_> = files.iter().map(resolve_launch_path).collect();
    if !files.is_empty() && paths.iter().all(Option::is_none) {
        return Err("MT_DOCUMENT_PATH_DENIED".into());
    }
    if quit.is_active() && !files.is_empty() && !files.iter().any(|request| {
        let access = m047_bookmarks::ensure_access(&request.path);
        m_v1_compat::build_open_new_tab_payload(access.as_str(), request.preview).is_ok()
    }) {
        return Err("MT_DOCUMENT_PATH_DENIED".into());
    }
    let Some(files) = quit.defer_window_launch(files)? else { return Ok(()); };
    if files.is_empty() {
        return m_v1_compat::mt_cmd_new_editor_window(app.clone()).await;
    }
    let editors = app.state::<m001_editor_windows::EditorWindows>();
    let needs_window = paths.iter().flatten().any(|path| editors.adopted_owner(path).is_none());
    let mut created = None;
    let mut failure = paths.iter().any(Option::is_none).then(|| "MT_OPEN_READ_FAILED".into());
    if needs_window {
        match m001_editor_windows::create_editor_window(app.clone(), None, false).await {
            Ok(editor) if editors.await_ready(&editor).await => created = Some(editor),
            Ok(editor) => {
                if let Some(window) = app.get_webview_window(editor.label()) {
                    let _ = m001_editor_windows::destroy_editor_window(&window);
                }
                failure = Some("MT_EDITOR_UNAVAILABLE".into());
            }
            Err(error) => failure = Some(error),
        }
    }

    let mut opened_documents = Vec::new();
    for (file, path) in files.iter().zip(paths) {
        let Some(path) = path else { continue; };
        let target = editors.adopted_owner(&path).or_else(|| created.clone());
        let Some(target) = target else { continue; };
        if let Some(opened) = m_v1_compat::open_external_batch_entry(&app, &target, file).await {
            opened_documents.push(opened);
        } else if failure.is_none() {
            failure = Some("MT_OPEN_READ_FAILED".into());
        }
    }

    let selected = opened_documents.iter().rev()
        .find(|document| m_v1_compat::select_restored_document(&app, document));
    if let Some(created) = created {
        if let Some(window) = app.get_webview_window(created.label()) {
            let has_local_selection = selected.is_some_and(|document| document.owner == created)
                || opened_documents.iter().rev().any(|document| {
                    document.owner == created && m_v1_compat::select_restored_document(&app, document)
                });
            if has_local_selection {
                let _ = window.show();
            } else {
                let _ = m001_editor_windows::destroy_editor_window(&window);
            }
        }
    }
    if let Some(selected) = selected {
        m_v1_compat::focus_opened_editor(&app, &selected.owner);
    }
    failure.map_or(Ok(()), Err)
}

fn spawn_cli_window(app: tauri::AppHandle, files: Vec<LaunchOpen>) {
    tauri::async_runtime::spawn(async move {
        use tauri::Manager;
        if let Err(error) = open_cli_window(app.clone(), files).await {
            safe_eprintln!("[main][cli][BLOCK_NEW_WINDOW_OPEN_FAILED reason={error}]");
            let windows = app.state::<m001_editor_windows::EditorWindows>();
            if let Some(target) = windows.attention_target() {
                let _ = target.emit_private(&app, "mt::open-file-failed", serde_json::json!({ "code": error }));
            }
        }
    });
}

pub(crate) fn retry_launch_opens(
    app: tauri::AppHandle,
    mut requests: Vec<LaunchOpen>,
    excluded: Option<m001_editor_windows::EditorTarget>,
) {
    requests.retain(|request| !request.retried);
    if requests.is_empty() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        for mut request in requests {
            request.retried = true;
            submit_external_open(&app, request, "external_retry", excluded.as_ref());
        }
    });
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

// Both the Tauri dispatcher and the validator consume this declaration.
// native_only commands are the established native and compatibility surface.
macro_rules! ipc_registry {
    ($($scope:ident $handler:path,)*) => {{
        let contract_names = [$(ipc_registry!(@name $scope $handler)),*]
            .into_iter().flatten().collect();
        (tauri::generate_handler![$($handler),*], contract_names)
    }};
    (@name contract $handler:path) => {
        stringify!($handler).rsplit("::").next().map(str::trim)
    };
    (@name native_only $handler:path) => {
        None::<&'static str>
    };
}

fn native_ipc_registry() -> (
    impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static,
    Vec<&'static str>,
) {
    ipc_registry![
        native_only mt_dev_diag,
        native_only mt_drain_pending_opens,
        native_only mt_take_bookmark_persistence_warning,
        contract m013b::fs::mt_fs_read,
        contract m013b::fs::mt_fs_write,
        contract m013b::fs::mt_fs_stat,
        contract m013b::fs::mt_fs_readdir,
        contract m013b::fs::mt_fs_mkdir,
        contract m013b::fs::mt_fs_unlink,
        contract m013b::fs::mt_fs_trash_item,
        contract m013b::fs::mt_fs_read_binary,
        contract m013b::fs::mt_fs_write_binary,
        contract m013b::fs::mt_fs_copy,
        contract m013b::fs::mt_fs_move,
        contract m013b::search::mt_search_spawn,
        contract m013b::search::mt_search_cancel,
        contract m013b::watch::mt_watch_subscribe,
        contract m013b::watch::mt_watch_unsubscribe,
        contract m001_pdf::mt_print_to_pdf,
        contract m005_prefs::mt_prefs_get,
        contract m005_prefs::mt_prefs_mutate_pin,
        contract m005_prefs::mt_prefs_set,
        native_only m005_prefs::mt_prefs_set_many,
        native_only m005_prefs::mt_prefs_get_many,
        contract m005_prefs::mt_prefs_get_all,
        contract m005_prefs::mt_workspace_set,
        contract m008_fonts::mt_fonts_list,
        contract m017_recent::mt_recent_add,
        contract m017_recent::mt_recent_list,
        contract m017_recent::mt_recent_clear,
        contract m017_recent::mt_recent_remove,
        contract m017_recent::mt_recent_insert,
        contract m017_recent::mt_recent_restore,
        contract m017_recent::mt_recent_remove_with_receipt,
        contract m017_recent::mt_recent_list_dated,
        contract m006_shortcuts::mt_shortcut_register,
        contract m006_shortcuts::mt_shortcut_unregister,
        contract m006_shortcuts::mt_shortcut_list,
        contract m007_spell::mt_spell_get_config,
        contract m007_spell::mt_spell_set_enabled,
        contract m007_spell::mt_spell_set_lang,
        contract m009_menu::mt_menu_taxonomy,
        contract m009_menu::mt_menu_set_open_documents_label,
        contract m009_menu::mt_menu_set_new_window_label,
        native_only m009_menu::mt_window_popup_app_menu,
        native_only m009_menu::mt_window_popup_context_menu,
        native_only m009_menu::mt_update_line_ending_menu,
        // C-40 T-005: native View-menu checkmark re-sync (recursive
        // allow-listed walker; same handler family as the line-ending
        // sync — not part of the M-013-A typed fixture).
        native_only m009_menu::mt_menu_set_checked,
        contract m015_pandoc::mt_pandoc_status,
        native_only m048_build_mode::mt_build_mode,
        // C-38 T-007: window-effect surface (outside the M-013-A
        // typed fixture, like the other m048/m053 capability
        // commands).
        native_only m058_window_effects::mt_window_effects_state,
        native_only m058_window_effects::mt_window_set_mica_theme,
        contract m015_pandoc::mt_pandoc_export,
        native_only m052_print::mt_print_webview,
        // C-61: silent save-to-PDF for the webview content (WKWebView
        // print-to-file on macOS, WebView2 PrintToPdf on Windows).
        // Outside the M-013-A typed fixture like mt_print_webview.
        native_only m052_print::mt_export_pdf,
        contract m016_updater::mt_updater_check,
        // C-UPDATER-ROLLBACK M-068: rollback manager surface (also
        // in the typed command fixture via types.ts).
        contract m068_rollback::mt_rollback_prepare,
        contract m068_rollback::mt_rollback_status,
        contract m068_rollback::mt_rollback_restore,
        contract m068_rollback::mt_rollback_restore_outcome,
        contract m018_screenshot::mt_screenshot_capture,
        contract m019_datacenter::mt_secret_set,
        contract m019_datacenter::mt_secret_get,
        contract m019_datacenter::mt_secret_delete,
        contract m045_ext::mt_ext_discover,
        contract m045_ext::mt_ext_enable,
        contract m045_ext::mt_ext_disable,
        contract m045_ext::mt_ext_invoke,
        contract m045_ext::mt_ext_list,
        contract m045_ext::text_ops::mt_ext_text_insert,
        contract m045_ext::text_ops::mt_ext_text_transform,
        native_only m_v1_compat::mt_request_keybindings,
        native_only m_v1_compat::mt_cmd_open_folder,
        contract m_v1_compat::mt_cmd_new_editor_window,
        native_only m_v1_compat::mt_cmd_open_file,
        native_only m_v1_compat::mt_open_file,
        contract m_v1_compat::mt_reopen_closed_files,
        native_only m_v1_compat::mt_set_user_preference,
        native_only m_v1_compat::mt_set_user_data,
        native_only m_v1_compat::mt_view_layout_changed,
        native_only m_v1_compat::mt_update_sidebar_menu,
        native_only m_v1_compat::mt_request_window_content_size,
        native_only m_v1_compat::mt_open_setting_window,
        native_only m_v1_compat::mt_format_link_click,
        // Path B-clean W3 — pick_folder returns Option<String>;
        // close_project_root unwatches via WatchRegistry (C-2).
        native_only m_v1_compat::mt_pick_folder,
        native_only m_v1_compat::mt_grant_folder_access,
        native_only m_v1_compat::mt_walk_project,
        native_only m_v1_compat::mt_close_project_root,
        native_only m_v1_compat::mt_app_quit,
        // F-LIFECYCLE-WIRE / F-SAVE-FLOW-WIRE (B4-pre-alpha-step-3):
        contract m001_save_close::mt_document_choose_save_target,
        contract m001_editor_windows::mt_document_transition,
        contract m001_editor_sessions::mt_commit_editor_session,
        contract m001_editor_sessions::mt_editor_restore_offer,
        contract m001_editor_sessions::mt_restore_editor_profile,
        contract m001_editor_sessions::mt_confirm_editor_restore_folders,
        contract m001_save_close::mt_document_write_snapshot,
        native_only m001_save_close::mt_response_file_save,
        native_only m001_save_close::mt_response_file_save_as,
        native_only m001_save_close::mt_close_window,
        contract m001_save_close::mt_cancel_window_close,
        contract m001_cli_channel::mt_cli_reply,
        contract m001_save_close::mt_respond_editor_quit,
        native_only m001_save_close::mt_save_and_close_tabs,
        native_only m001_save_close::mt_close_window_confirm,
        // M-021 (B4-pre-alpha-add): macOS .md default-handler
        // registration. Settings UI invokes these. Outside the
        // M-013-A typed CommandMap surface — see m001_validate.rs
        // header comment for the v1_compat / dev-helper exclusion.
        native_only m021_default_handler::mt_set_default_md_handler,
        native_only m021_default_handler::mt_get_default_md_handler,
        native_only m021_default_handler::mt_unset_default_md_handler,
        native_only m031_diff::mt_diff_baseline,
        native_only m032_share::mt_share_file,
        // C-48: App Store review request (SKStoreReviewController on
        // macOS app-store builds; no-op elsewhere). Outside the
        // M-013-A typed surface like the save-flow handlers above.
        native_only m053_review::mt_request_review,
        // C-52: system clipboard paths + text for File › Open from
        // Clipboard (NSPasteboard on the main thread / CF_HDROP).
        // Outside the M-013-A typed surface like the m048/m053
        // capability commands.
        native_only m059_clipboard::mt_read_clipboard_paths,
    ]
}

fn main() {
    // Phase-B3 step-3: parse CLI BEFORE installing the panic hook.
    // clap auto-handles --help / --version by printing + exit(0); a
    // panic hook firing on those paths would write a spurious crash
    // log. parse() is read-only over argv — no FS, no IPC.
    // C-AGENT-CLI T-010: `mark cli ...` has its own grammar and runs on the
    // pre-boot path (no builder, window, migration or reconciliation). The
    // legacy parser never sees it.
    let argv: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let cli_invocation = m020_cli::is_cli_invocation(&argv);
    let cli = if cli_invocation { m020_cli::CliArgs::default() } else { m020_cli::parse() };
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

    // C-AGENT-CLI T-010: the profile is selected; run the cli client and exit
    // before rollback, reconciliation, the panic hook or any boot work.
    if cli_invocation {
        std::process::exit(m020_cli_client::run(argv, mt_paths::data_root()));
    }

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
    // the runtime IPC declaration. Drift → native dialog + exit 1.
    // Per V-M-001: never panic; this guards against silent
    // contract violations sneaking past code review.
    let (invoke_handler, contract_names) = native_ipc_registry();
    m001_validate::validate_or_exit(&contract_names);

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
    let (primary_session, focus_base) = m001_editor_sessions::EditorSessions::profile_seed(&prefs);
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
    let explicit_new_editor = cli.new_window;

    // Capture CLI files for the setup hook (move into closure). Each
    // valid path is converted to absolute form upfront so a path like
    // `./demo.md` doesn't resolve relative to wherever the binary is
    // launched-from (which differs between `cargo run` vs `open -a`).
    let cwd = std::env::current_dir().ok();
    let cli_files: Vec<String> = cli.files.iter()
        .filter_map(|path| cli_open_path(path, cwd.as_deref()))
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
            |app, args, cwd| {
                safe_eprintln!(
                    "[main][single_instance][BLOCK_FORWARDED argc={}]",
                    args.len()
                );
                // The single-instance plugin forwards argv with its executable name.
                let cli = m020_cli::parse_from(args).unwrap_or_default();

                let files: Vec<_> = cli.files.iter()
                    .filter_map(|path| cli_open_path(path, Some(std::path::Path::new(&cwd))))
                    .map(|path| LaunchOpen {
                        path, preview: cli.preview, watch: cli.watch, diff: cli.diff, retried: false,
                    }).collect();
                if cli.new_window {
                    if cli.files.is_empty() || !files.is_empty() {
                        spawn_cli_window(app.clone(), files);
                    }
                } else if cli.files.is_empty() {
                    m001_editor_windows::focus_editor_for_attention(app);
                } else {
                    for request in files {
                        submit_external_open(app, request, "single_instance", None);
                    }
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
            #[cfg(target_os = "macos")]
            m001_save_close::install_macos_quit_handler(&handle).map_err(std::io::Error::other)?;
            if let Some(main) = app.get_webview_window("main") {
                let editors = app.state::<m001_editor_windows::EditorWindows>();
                editors.seed_focus_order(focus_base);
                let target = editors
                    .register_primary_session(primary_session)
                    .ok_or_else(|| std::io::Error::other("duplicate primary editor registration"))?;
                let (primary_id, _) = editors.session_identity(&target).expect("registered primary");
                app.state::<m001_editor_sessions::EditorSessions>().freeze_boot_profile(
                    &app.state::<m005_prefs::PrefsState>(), primary_id,
                );
                m001_editor_windows::track_window(&main, target);
            }
            let bookmark_warning_handle = handle.clone();
            m047_bookmarks::install_warning_notifier(move || {
                let editors = bookmark_warning_handle.state::<m001_editor_windows::EditorWindows>();
                let delivered = editors.attention_target().is_some_and(|editor| {
                    matches!(
                        editor.emit_private(
                            &bookmark_warning_handle,
                            "mt::bookmark-persistence-warning",
                            (),
                        ),
                        Ok(true)
                    )
                });
                if !delivered {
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
                m001_editor_windows::apply_editor_chrome(&main_win);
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

                let pending = tauri::Manager::state::<PendingOpens>(app);
                let editors = tauri::Manager::state::<m001_editor_windows::EditorWindows>(app);
                let target = editors.target(main_win.label());
                for path in &cli_files {
                    safe_eprintln!("[main][cli][BLOCK_CLI_QUEUED path={path}]");
                    pending.submit(LaunchOpen {
                        path: path.clone(), preview: cli_preview, watch: cli_watch, diff: cli_diff, retried: false,
                    }, target.as_ref());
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

            // M-069: a build with web inspector access (debug, or the
            // opt-in devtools feature) wears the DEV chevron on its icon.
            m069_dev_badge::apply_dev_badge(&handle);

            // C-AGENT-CLI T-020: the owner-only `mark cli` channel. Compiled out
            // of the store edition: no socket is opened there.
            #[cfg(not(feature = "app-store"))]
            m001_cli_channel::start(&handle);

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

            app.state::<PendingOpens>().setup_complete.store(true, std::sync::atomic::Ordering::Release);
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
            m009_menu::dispatch_application_menu(app_handle, &id_str, None);
        })
        .manage(sec_ctx)
        .manage(prefs)
        .manage(m013b::WatchRegistry::default())
        .manage(m013b::SearchRegistry::default())
        .manage(PendingOpens { explicit_new_editor, ..Default::default() })
        .manage(m001_editor_windows::EditorWindows::default())
        .manage(m001_cli_channel::CliBridge::default())
        .manage(m001_editor_sessions::EditorSessions::default())
        .manage(m001_save_close::AppQuit::default())
        .manage(m045_ext::ExtRegistry::new())
        // C-38 T-007: Mica outcome state for mt_window_effects_state /
        // mt_window_set_mica_theme (false everywhere Mica is not live).
        .manage(m058_window_effects::WindowEffectsState::default())
        .invoke_handler(invoke_handler)
        .build(context)
        .expect("error while building tauri application")
        .run(|app, event| {
            #[cfg(not(feature = "app-store"))]
            if matches!(event, tauri::RunEvent::Exit) {
                m001_cli_channel::shutdown();
            }
            if let tauri::RunEvent::ExitRequested { api, code: _code, .. } = &event {
                let state = tauri::Manager::state::<PendingOpens>(app);
                if state.quit_approved.load(std::sync::atomic::Ordering::SeqCst) {
                    return;
                }
                #[cfg(target_os = "macos")]
                if _code.is_none()
                    && tauri::Manager::state::<m001_editor_windows::EditorWindows>(app).launch_target(None).is_none()
                {
                    api.prevent_exit();
                    return;
                }
                api.prevent_exit();
                safe_eprintln!("[m001][lifecycle][BLOCK_EXIT_INTERCEPTED]");
                let quit = m001_save_close::run_application_quit(app.clone());
                tauri::async_runtime::spawn(async move {
                    if let Err(error) = quit.await {
                        safe_eprintln!("[m001][lifecycle][BLOCK_QUIT_FAILED reason={error}]");
                    }
                });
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

            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                use tauri::Manager;
                let windows = app.state::<m001_editor_windows::EditorWindows>();
                if windows.launch_target(None).is_some() {
                    m001_editor_windows::focus_editor_for_attention(app);
                } else {
                    m009_menu::dispatch_application_menu(app, "file.new-window", None);
                }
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
            // Finder submits through the same readiness transition as
            // the CLI. Its preview choice belongs to the individual request.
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
                for url in urls {
                    match url.to_file_path() {
                        Ok(path) => {
                            let path_str = path.to_string_lossy().into_owned();
                            let request = LaunchOpen {
                                path: path_str.clone(), preview: true, watch: false, diff: false, retried: false,
                            };
                            submit_external_open(app, request, "apple_event", None);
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

    fn request(path: &str) -> LaunchOpen {
        LaunchOpen { path: path.into(), preview: false, watch: false, diff: false, retried: false }
    }

    #[test]
    fn forwarded_relative_paths_use_the_launchers_directory() {
        use std::path::Path;

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("notes.md");
        std::fs::write(&file, "content").unwrap();
        assert_eq!(
            cli_open_path(Path::new("notes.md"), Some(dir.path())).as_deref(),
            file.canonicalize().unwrap().to_str()
        );
        assert!(cli_open_path(Path::new("notes.md"), None).is_none());
    }

    #[test]
    fn pending_opens_deliver_arrivals_during_drain_without_losing_their_options() {
        let windows = m001_editor_windows::EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        let state = PendingOpens::default();
        assert!(!state.had_initial_opens(&primary));
        assert!(state.submit(request("/tmp/cli.md"), Some(&primary)).is_none());
        assert!(state.submit(request("/tmp/next.md"), Some(&primary)).is_none());
        assert!(state.begin_drain(&primary, true));
        assert_eq!(state.next_batch(&primary), [request("/tmp/cli.md"), request("/tmp/next.md")]);

        let arrival = LaunchOpen { preview: true, ..request("/tmp/finder.md") };
        assert!(state.submit(LaunchOpen { preview: true, ..request("/tmp/finder.md") }, Some(&primary)).is_none());
        assert!(!state.begin_drain(&primary, true));
        assert_eq!(state.next_batch(&primary), [arrival]);
        assert!(state.next_batch(&primary).is_empty());

        assert_eq!(state.submit(request("/tmp/warm.md"), Some(&primary)), Some(request("/tmp/warm.md")));
        assert!(!state.begin_drain(&primary, true));
        assert!(state.had_initial_opens(&primary));
    }

    #[test]
    fn destroyed_editor_recovers_only_unadopted_external_requests() {
        use m001_editor_windows::OpenAdmission;

        let windows = m001_editor_windows::EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        let second = windows.reserve_editor(None).unwrap();
        let state = PendingOpens::default();
        let folder = tempfile::tempdir().unwrap();
        let pending_path = folder.path().join("pending.md");
        let adopted_path = folder.path().join("adopted.md");
        let issued = request(pending_path.to_str().unwrap());
        let adopted = request(adopted_path.to_str().unwrap());
        let queued = request(folder.path().join("queued.md").to_str().unwrap());

        assert_eq!(windows.launch_target(None), Some(primary.clone()));
        assert_eq!(windows.launch_target(Some(&primary)), Some(second.clone()));
        assert!(state.begin_drain(&primary, true));
        assert!(state.submit(queued.clone(), Some(&primary)).is_none());
        assert!(matches!(
            windows.reserve_document_open(&primary, pending_path, Some(issued.clone())),
            Ok(OpenAdmission::Deliver(_))
        ));
        let OpenAdmission::Deliver(ticket) = windows
            .reserve_document_open(&primary, adopted_path, Some(adopted)).unwrap()
        else {
            panic!("expected an external open ticket");
        };
        assert!(windows.begin_adoption(&primary, &ticket.wire()));
        assert!(windows.commit_adoption(&primary, &ticket.wire()));

        let issued_again = windows.remove(&primary);
        let queued_again = state.remove_target(&primary);
        assert_eq!(issued_again, [issued.clone()]);
        assert_eq!(queued_again, [queued.clone()]);
        assert!(state.next_batch(&primary).is_empty());
        assert!(state.remove_target(&primary).is_empty());
        assert!(state.remove_target(&second).is_empty());
        assert_eq!(windows.launch_target(None), Some(second.clone()));

        for next in issued_again.into_iter().chain(queued_again) {
            assert!(state.submit(next, Some(&second)).is_none());
        }
        assert!(state.begin_drain(&second, true));
        assert_eq!(state.next_batch(&second), [issued, queued]);
        assert!(state.next_batch(&second).is_empty());
    }

    #[test]
    fn pending_launch_paths_are_isolated_by_editor_and_primary_adopts_cold_input() {
        let windows = m001_editor_windows::EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        let second = windows.reserve_editor(None).unwrap();
        let state = PendingOpens::default();
        assert!(state.submit(request("/tmp/cold.md"), None).is_none());
        assert!(state.had_initial_opens(&primary));
        assert!(!state.had_initial_opens(&second));
        assert!(state.submit(request("/tmp/second.md"), Some(&second)).is_none());
        assert!(state.begin_drain(&second, false));
        assert_eq!(state.next_batch(&second), [request("/tmp/second.md")]);
        assert!(state.next_batch(&second).is_empty());
        assert!(state.begin_drain(&primary, true));
        assert_eq!(state.next_batch(&primary), [request("/tmp/cold.md")]);
        assert!(state.next_batch(&primary).is_empty());
        assert!(state.had_initial_opens(&primary));
        assert!(state.had_initial_opens(&second));
    }
}
