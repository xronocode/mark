// START_MODULE_CONTRACT
//   PURPOSE: Tauri-side shims for v1.2.3 IPC channels that the renderer
//            (ported as-is per variant-(a)) calls. Mostly stubs returning
//            sensible defaults; mt_close_project_root is a real
//            implementation since C-2 (WatchRegistry unwatch).
//   SCOPE:   thin compatibility shims, validated document-local link routing to the invoking window,
//            strict metadata-aware bounded opens and validated restored format options,
//            best-effort Settings restoration, plus the C-2 close-project unwatch.
//            Every remaining stub has a corresponding F-* followup
//            pointing at the proper module that should own it long-term.
//   DEPENDS: tauri (WebviewWindow for window-state queries, State),
//            m013b::WatchRegistry (mt_close_project_root unwatch),
//            m010_security (document-local path and executable guards),
//            m047_bookmarks (grants and queued persistence-failure warnings).
//   LINKS:   .grace/changes/archive/C-SEC-AUDIT-FIXES T-006;
//            .grace/graph/features.xml M-033;
//            docs/development-plan.xml F-V1-IPC-COMPAT-STUBS;
//            .grace/changes/archive/C-2 (close_project_root);
//            install-window-globals.js electron.ipcRenderer.invoke
//            translates 'mt::xxx-yyy' → 'mt_xxx_yyy' before dispatch.
//   STATUS:  shipped 2026-04-29 with F-MAIN-ENTRY-DISABLED runtime close.
//
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   mt_request_keybindings - Emit renderer bootstrap preferences after its ready signal.
//   mt_pick_folder - Pick a folder and retain sandbox access.
//   mt_grant_folder_access - Grant explicit access to a document assets folder.
//   mt_walk_project - Walk and emit project entries for sidebar loading.
//   mt_app_quit - Dispatch the guarded application quit route.
//   mt_close_project_root - Unregister every watcher for a closed project root.
//   mt_cmd_open_folder - Pick a folder through the native File command.
//   is_markdown - Classify supported Markdown filenames.
//   mt_open_file - Open a file from the renderer compatibility payload.
//   OpenSource - Pinned, Recent or plain row source claimed by an open request.
//   requested_open_source - Parse the claimed row source from the open options.
//   verify_listed_open - Accept a claimed Pinned or Recent source only for an exact committed list member.
//   may_reacquire_capability - Decide whether an unauthorized open may reacquire its saved capability.
//   mt_reopen_closed_files - Reopen files in order and select the final owner after native adoption.
//   mt_cmd_open_file - Pick and open a file through the native File command.
//   build_open_new_tab_payload - Read a file into the legacy document payload.
//   emit_open_new_tab - Emit a default-mode document-open event.
//   emit_external_open - Deliver a Finder or CLI open to its registered editor.
//   merge_user_preference_inner - Persist compatibility preference updates.
//   mt_set_user_preference - Apply renderer preference changes through the shared store.
//   mt_set_user_data - Persist compatibility user-data keys.
//   extract_view_state - Parse a renderer layout-state payload.
//   persist_view_state_inner - Write parsed layout preference keys.
//   mt_view_layout_changed - Persist a renderer layout update.
//   mt_update_sidebar_menu - Synchronize the allowlisted sidebar menu check.
//   mt_request_window_content_size - Retain the no-op legacy size request sink.
//   mt_open_setting_window - Open or restore the existing native settings shell.
//   classify_link_refusal - Explain a refused link as missing or refused, with an in-folder reveal path.
//   resolve_link_click_target - Validate a clicked link and report a missing Markdown target as not found.
//   mt_format_link_click - Route validated documents to invoking-window tabs and other targets to their existing opener.
//   parse_restored_open_format - allowlisted validated pending format options.
//   emit_open_new_tab_with_options - shared strict open with visible refusal.
//   parse_open_file_args - Normalize supported compatibility file-open argument shapes.
//   OpenedDocument - Address and ownership ticket for a delivered document.
//   restore_saved_document - Open a native validated session entry and await its actual owner.
//   open_external_batch_entry - Await a CLI batch entry without changing selection.
//   select_restored_document - Select an acknowledged document in its actual owning editor.
//   focus_opened_editor - Raise the addressed live editor.
//   emit_cli_open - Open a path for mark cli without selecting the tab or raising the window.
//   mt_cmd_new_editor_window - Create an independent Welcome editor window.
// END_MODULE_MAP
//
// CHANGE_SUMMARY:
//   - 2026-12-20 C-LINK-REFUSAL-NOTICE T-003: a link to a missing Markdown document returns the "missing" refusal instead of opening a tab that then fails.
//   - 2026-12-16 C-AGENT-CLI T-050: emit_cli_open opens a path through the existing route without selecting the tab or raising the window.
//   - C-RECENT-OPEN-ANY-WINDOW: a Recent row open verified against the committed Recent list reacquires its saved capability in any editor window, like a verified Pinned open.
//   - C-SIDEBAR-FILES-RECENTS: view-layout channel persists only allowlisted layout keys (protects pinnedFiles).
//   - C-EDITOR-TAB-STRIP-DEFAULT: bootstrap uses the same stored visibility choice as the native View menu.
//   - C-COLD-OPEN-POSITION-SNAPSHOT: attach one authorized position during primary startup.
//   - C-EDITOR-MULTIWINDOW: send a numbered preference snapshot to legacy listeners.
//   - C-EDITOR-MULTIWINDOW T-003: track delivered tickets and notify their owner on expiry.
//   - 2026-11-15 C-SETTINGS-WINDOW-RESTORE: unminimize and show existing
//     Settings before focus; preserve identity, section routing and best-effort activation.//   - 2026-11-15 C-BOOKMARK-PERSISTENCE-DURABILITY: folder grants preserve
//     current access while queuing explicit bookmark persistence failures.
//   - 2026-11-11 C-METADATA-SAVE-SAFETY: bounded strict byte decode, actual source
//     format, validated restored choices and visible refusal across shared opens.
//   - 2026-11-10 C-MD-LINK-TABS: validated document links use the invoking window tab pipeline; OS openers retain only web/non-document destinations, without failure fallback.
//   - 2026-11-10 C-STABILIZE-LINK-ALIASES: rebase absolute document-directory aliases before the unchanged canonical fence; preserve requested/resolved executable guards.
//   - 2026-11-09 C-SEC-AUDIT-FIXES T-006: all local link forms join the
//     canonical document directory and pass path/extension guards before the
//     opener; web links retain their existing route. No global fence injection.
//   - 2026-10-30 M-069: mt_open_setting_window badges the settings
//     window icon through m069_dev_badge::apply_window_badge (no-op
//     without developer tools; macOS uses the Dock icon).
//   - 2026-10-16 C-52 T-001: mt_pick_folder takes an optional
//     `default_path` and pre-points the Open Folder panel there (R-5 App
//     Store routing: a clipboard path grants no sandbox access, the panel
//     does); is_markdown is pub(crate) for m059_clipboard's classifier.
//   - 2026-10-16 C-40 T-005: mt_update_sidebar_menu actually works now —
//     tauri 2's Menu::get is top-level-only, so the old lookup never
//     found view.toggle-sidebar in the View submenu; the shim reuses
//     m009_menu::set_app_menu_check (the recursive allow-listed walker
//     behind mt_menu_set_checked) and stays best-effort.
//   - 2026-10-15 C-38 T-003: mt_open_setting_window builds the fixed
//     640×620 shell (min=max, non-resizable — the body scrolls inside)
//     titled "Settings"; the renderer retitles it per active tab.
//   - 2026-10-13 C-24: mt_grant_folder_access — folder picker opened at the
//     document folder; the grant is bookmarked (M-047) so images can be
//     written into assets/ from the App Store sandbox.
//   - 2026-09-28 C-15 T-W2/T-W1: mt_format_link_click routes through
//     the opener plugin (cross-platform, was macOS `open` shellout);
//     mt_open_setting_window hides the menu bar on Windows/Linux.
//   - 2026-09-16 C-2: mt_close_project_root is now a real unwatch —
//     drops every WatchRegistry subscription for the pathname (raw +
//     canonical index keys) instead of being a marker-only stub; closed
//     the F-WATCH-WIRE-PROJECT TODO.
//   - 2026-04-29 F-MAIN-ENTRY-DISABLED runtime: mt_window_state stub.
//   - 2026-04-29 F-EDITOR-BOOTSTRAP-EVENT: mt_request_keybindings doubles
//     as the renderer-ready signal — emits mt::bootstrap-editor with
//     migrated prefs config so editor.js:593 listener fires.
//   - 2026-04-29 F-V1-FILE-OPS: mt_cmd_open_folder + mt_cmd_open_file +
//     mt_ask_for_open_project_in_sidebar use rfd file pickers and emit
//     mt::open-directory / mt::open-file events so File→Open and the
//     sidebar's Open Folder button work.
//   - 2026-04-30 F-V1-IPC-COMPAT-STUBS: 7 prefs/i18n/layout channels
//     wired through PrefsState; 2 no-op channels stubbed; 1 deferred
//     to F-SETTINGS-WINDOW-WIRE (open-setting-window).
//   - 2026-05-09 audit-M-3: drop 5 orphan compat commands superseded
//     by Path B-clean canonical modules (mt_window_state — direct
//     Tauri Window API in titleBar; mt_ask_for_user_preference +
//     mt_ask_for_user_data — m005_prefs::mt_prefs_get_all in W1;
//     mt_get_current_language — event-driven mt::current-language;
//     mt_ask_for_open_project_in_sidebar — deferred F-OPEN-PROJECT-
//     SIDEBAR, no live caller). Drops unused WindowState struct +
//     its serializer test alongside.

use serde_json::{json, Value};
use tauri::{Emitter, Manager};

use crate::m005_prefs::PrefsState;
use crate::PendingOpens;

/// Maps to v1 'mt::request-keybindings' send from editor.js:588 — the
/// renderer fires this ~500 ms after registering the
/// `mt::bootstrap-editor` listener (line 593). v1.2.3 main process
/// answered with the keybinding map; in our port, we use it as the
/// renderer-ready signal to push the bootstrap-editor event back, which
/// flips mainStore.SET_INITIALIZED() and unblocks the editor surface.
/// Without this hook, the editor remains in editor-placeholder mode
/// forever (F-EDITOR-BOOTSTRAP-EVENT).
///
/// Config fields read from the migrated PrefsStore (set by F-PREFS-MIGRATE-V1).
/// The tab strip defaults on for profiles without a valid canonical choice.
///
/// M-025.1 untitled-suppression (smoke 2026-05-11): `addBlankTab` is now
/// driven by the requesting editor’s `PendingOpens` queue. If any path was enqueued
/// or direct-emitted (Finder double-click, CLI args, drag-onto-Dock),
/// addBlankTab=false so the renderer does NOT create a spurious
/// Untitled-1 alongside the opened file. Plain launches (no pending
/// opens) keep addBlankTab=true and get the empty workspace.
///
/// M-025.2 sidebar-hide on cold-launch single-file open (smoke
/// 2026-05-11): when `had_initial_opens` is true, also force
/// `sideBarVisibility=false` in the emitted config. Rationale: a Finder
/// double-click / CLI `mark a.md` opens a SINGLE file with no folder
/// context, so the sidebar tree is useless and visually noisy.
/// Complements V-M-022 (preview-mode on Finder open) to create a clean
/// "focus reader" mode. User's persisted `sideBarVisibility` pref stays
/// untouched on disk — toolbar toggle re-shows the sidebar, and a plain
/// launch (no pending opens) restores the saved pref as before.
#[tauri::command]
pub async fn mt_request_keybindings(
    app: tauri::AppHandle,
    window: tauri::Window,
    prefs: tauri::State<'_, PrefsState>,
    pending: tauri::State<'_, PendingOpens>,
) -> Result<(), String> {
    let side_bar_visibility_pref = prefs
        .get("sideBarVisibility")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let tab_bar_visibility = prefs.startup_tab_bar_visibility();
    let source_code_mode_enabled = prefs
        .get("sourceCodeModeEnabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let line_ending = prefs
        .get("endOfLine")
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| "default".to_string());

    let editor = app.state::<crate::m001_editor_windows::EditorWindows>()
        .target(window.label()).ok_or("MT_EDITOR_UNAVAILABLE")?;
    let had_opens = pending.had_initial_opens(&editor);
    let add_blank_tab = !had_opens && !pending.explicit_new_editor;
    // M-025.2: same `!had_opens` expression — when the app was cold-
    // launched via Finder / CLI with a path, hide the sidebar; otherwise
    // honor the user's persisted pref.
    let side_bar_visibility = if had_opens { false } else { side_bar_visibility_pref };

    let config = json!({
        "addBlankTab": add_blank_tab,
        "nativeSessionRole": if editor.label() == "main" { "primary" } else { "secondary" },
        "markdownList": [],
        "lineEnding": line_ending,
        "sideBarVisibility": side_bar_visibility,
        "tabBarVisibility": tab_bar_visibility,
        "sourceCodeModeEnabled": source_code_mode_enabled,
    });

    safe_eprintln!(
        "[v1_compat][bootstrap_editor][BLOCK_EMIT add_blank_tab={add_blank_tab} had_initial_opens={had_opens} side_bar={side_bar_visibility} side_bar_pref={side_bar_visibility_pref} side_bar_overridden={had_opens} tab_bar={tab_bar_visibility} source_code={source_code_mode_enabled} line_ending={line_ending}]"
    );

    match editor.emit_to_registered(&app, "mt::bootstrap-editor", &config) {
        Ok(true) => Ok(()),
        Ok(false) => Err("MT_EDITOR_UNAVAILABLE".to_string()),
        Err(error) => {
            safe_eprintln!("[v1_compat][bootstrap_editor][BLOCK_EMIT_FAILED err={error}]");
            Err(error.to_string())
        }
    }
}

/// Path B-clean W3: opens the OS folder picker and RETURNS the chosen
/// path directly. Renderer awaits the invoke result, calls
/// project.ADD_PROJECT(path) to create the tree root, then invokes
/// mt_walk_project to stream directory contents. Walk is separate so
/// the root exists before any events arrive.
///
/// User cancel of the dialog returns `Ok(None)` — renderer treats as
/// no-op.
///
/// C-52 R-5: `default_path` (optional) pre-points the panel at a folder
/// — the App Store build routes a clipboard-resolved folder here because
/// a pasted path grants no sandbox access (one click «Open» confirms).
///
/// C-MULTI-SOURCE-WORKSPACE fix wave: SYNCHRONOUS rfd on the main
/// thread. The previous callback + oneshot over tauri-plugin-dialog
/// drove rfd's async sheet-modal future from a spawned block_on thread;
/// when that future never completed (observed with cloud-storage
/// folders 2026-10-22) the thread leaked AND the app stayed wedged —
/// later renderer invokes (walk, session autosave) silently never
/// dispatched, leaving a root at «Загрузка...» forever. rfd's sync API
/// runs NSApp.runModal to completion and always ends the session, so it
/// cannot leak. It panics off the main thread (see m001_save_close
/// note), hence run_on_main_thread + a channel back to the async
/// command.
fn grant_picked_path(
    app: &tauri::AppHandle,
    owner: &crate::m001_editor_windows::EditorTarget,
    path: &std::path::Path,
    kind: crate::m013b::state::GrantKind,
) -> Result<(), String> {
    let security = app.state::<crate::m013b::SecurityCtx>();
    security.grant(owner, path, kind, None).map_err(|error| error.message)?;
    let requested = path.to_string_lossy();
    if let Err(error) = crate::m047_bookmarks::remember(&requested) {
        crate::m047_bookmarks::report_persistence_failure(&error);
    } else {
        let access = crate::m047_bookmarks::ensure_access(&requested);
        if access.is_scoped() && std::path::Path::new(access.as_str()) == path {
            security.grant(owner, path, kind, Some(access)).map_err(|error| error.message)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn mt_pick_folder(
    app: tauri::AppHandle,
    default_path: Option<String>,
    window: tauri::WebviewWindow,
) -> Result<Option<String>, String> {
    let owner = app.state::<crate::m001_editor_windows::EditorWindows>()
        .target(window.label()).ok_or("The editor window is unavailable")?;
    safe_eprintln!("[m_fs_ops][open_folder][BLOCK_PICK_SYNC_MAIN begin]");
    let (tx, rx) = std::sync::mpsc::sync_channel::<Option<std::path::PathBuf>>(1);
    let dir = default_path.clone();
    app.run_on_main_thread(move || {
        let mut dialog = rfd::FileDialog::new().set_title("Open Folder");
        if let Some(d) = dir.as_deref() {
            if !d.is_empty() {
                dialog = dialog.set_directory(d);
            }
        }
        let _ = tx.send(dialog.pick_folder());
    })
    .map_err(|e| format!("run_on_main_thread: {e}"))?;
    let chosen = tokio::task::spawn_blocking(move || rx.recv().map_err(|e| e.to_string()))
        .await
        .map_err(|e| format!("join: {e}"))??;
    let path = match chosen {
        Some(p) => {
            grant_picked_path(&app, &owner, &p, crate::m013b::state::GrantKind::Tree)?;
            p.to_string_lossy().into_owned()
        }
        None => {
            safe_eprintln!("[m_fs_ops][open_folder][BLOCK_USER_CANCELLED]");
            return Ok(None);
        }
    };
    safe_eprintln!("[m_fs_ops][open_folder][BLOCK_PICKED path={path}]");

    Ok(Some(path))
}

/// C-24: ask the user to grant a folder (opened at `dir`) so images can be
/// written into `<dir>/assets/` from the App Store sandbox. On a pick the
/// grant is bookmarked (M-047) and the chosen path returned; cancel → None.
///
/// C-MULTI-SOURCE-WORKSPACE fix wave: sync rfd on the main thread for the
/// same leak reason as mt_pick_folder (the async sheet-modal future could
/// wedge the app when it never completed).
#[tauri::command]
pub async fn mt_grant_folder_access(
    app: tauri::AppHandle,
    dir: String,
    window: tauri::WebviewWindow,
) -> Result<Option<String>, String> {
    let owner = app.state::<crate::m001_editor_windows::EditorWindows>()
        .target(window.label()).ok_or("The editor window is unavailable")?;
    let (tx, rx) = std::sync::mpsc::sync_channel::<Option<std::path::PathBuf>>(1);
    let start = dir.clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(
            rfd::FileDialog::new()
                .set_title("Allow Mark to save images in this folder")
                .set_directory(&start)
                .pick_folder(),
        );
    })
    .map_err(|e| format!("run_on_main_thread: {e}"))?;
    let chosen = tokio::task::spawn_blocking(move || rx.recv().map_err(|e| e.to_string()))
        .await
        .map_err(|e| format!("join: {e}"))??;
    match chosen {
        Some(p) => {
            grant_picked_path(&app, &owner, &p, crate::m013b::state::GrantKind::Tree)?;
            let s = p.to_string_lossy().into_owned();
            safe_eprintln!("[m_fs_ops][grant_folder][BLOCK_GRANTED path={s}]");
            Ok(Some(s))
        }
        None => {
            safe_eprintln!("[m_fs_ops][grant_folder][BLOCK_USER_CANCELLED]");
            Ok(None)
        }
    }
}

/// Walk a project root and stream `mt::update-object-tree` events.
/// Frontend calls this AFTER ADD_PROJECT creates the tree root, so
/// events always find an owning root in _processTreeEvent.
#[tauri::command]
pub fn mt_walk_project(
    path: String,
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    sec: tauri::State<'_, crate::m013b::SecurityCtx>,
) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    let owner = app.state::<crate::m001_editor_windows::EditorWindows>()
        .target(window.label()).ok_or("The editor window is unavailable")?;
    let access = sec.workspace_access(&owner, &path, false, "mt::walk-project")
        .map_err(|error| error.message)?;
    let lease = sec.begin_walk(&owner, &access.path).ok_or("The editor window is unavailable")?;
    safe_eprintln!("[m_fs_ops][walk_project][BLOCK_WALK_STARTED path={path}]");
    std::thread::spawn(move || {
        let is_current = || lease.load(Ordering::Acquire);
        let emit = |payload| {
            if is_current() {
                if let Err(error) = owner.emit_private(&app, "mt::update-object-tree", payload) {
                    safe_eprintln!("[m_fs_ops][walk_project][BLOCK_EMIT_FAILED err={error}]");
                }
            }
        };
        if let Err(error) = walk_and_emit_inner(&access.path, is_current, emit) {
            safe_eprintln!("[m_fs_ops][walk_project][BLOCK_WALK_FAILED path={path} err={error}]");
        }
        app.state::<crate::m013b::SecurityCtx>().finish_walk(&owner, &access.path, &lease);
    });
    Ok(())
}


/// Path B-clean W4: file.quit menu command target. Renderer's
/// `commands/index.js` "file.quit" entry now invokes this. Pre-W4
/// `mt::app-try-quit` was a dead-end send (no backend listener) so
/// File→Quit / Cmd+Q via menu was a no-op visually. Lifecycle hooks
/// in `m001_save_close::wire_close_handler` still run because Tauri
/// fires `WindowEvent::CloseRequested` for every window before
/// `app.exit()` returns.
#[tauri::command]
pub async fn mt_app_quit(app: tauri::AppHandle) -> Result<bool, String> {
    crate::m001_save_close::run_application_quit(app).await
}

/// Unwatch the requesting editor's subscriptions for a closed root.
#[tauri::command]
pub async fn mt_close_project_root(
    pathname: String,
    registry: tauri::State<'_, crate::m013b::WatchRegistry>,
    editors: tauri::State<'_, crate::m001_editor_windows::EditorWindows>,
    sec: tauri::State<'_, crate::m013b::SecurityCtx>,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    let owner = editors.target(window.label()).ok_or("The editor window is unavailable")?;
    safe_eprintln!("[m_fs_ops][close_project_root][BLOCK_RECEIVED path={pathname}]");
    let path = std::path::Path::new(&pathname);
    sec.stop_walk(&owner, path);
    let removed = registry.remove_by_path(&owner, path);
    safe_eprintln!(
        "[m_fs_ops][close_project_root][BLOCK_UNREGISTERED path={pathname} watchers={removed}]"
    );
    Ok(())
}

#[tauri::command]
pub async fn mt_cmd_new_editor_window(app: tauri::AppHandle) -> Result<(), String> {
    if app.state::<crate::m001_save_close::AppQuit>().is_active() {
        return Err("MT_EDITOR_QUIT_BUSY".into());
    }
    let target = crate::m001_editor_windows::create_editor_window(app.clone(), None, true).await?;
    if let Some(window) = app.get_webview_window(target.label()) {
        let _ = window.set_focus();
    }
    Ok(())
}

/// Legacy v1 channels — kept as thin shims around mt_pick_folder for
/// the duration of W3 in case any old code path still expects the
/// emit-event-then-listen pattern. Will be removed in W6 (delete shim).
/// They simply forward to the new command without emitting.
#[tauri::command]
pub async fn mt_cmd_open_folder(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Option<String>, String> {
    mt_pick_folder(app, None, window).await
}

const MARKDOWN_EXTS: &[&str] = &[
    "md", "markdown", "mmd", "mkd", "mkdn", "mdown", "mdtxt", "mdtext", "mdx", "text", "txt",
];

// C-52: pub(crate) so m059_clipboard's path classification shares the one
// extension list instead of duplicating it.
pub(crate) fn is_markdown(name: &str) -> bool {
    let lower = name.to_lowercase();
    MARKDOWN_EXTS.iter().any(|ext| lower.ends_with(&format!(".{ext}")))
}

/// Recursively walk a directory. For each file emit
/// `mt::update-object-tree` with `{type:"add", change:{pathname, name,
/// isFile:true, isDirectory:false, isMarkdown}}`; for each subdirectory
/// emit `{type:"addDir", change:{pathname, name}}`. Skips hidden
/// entries (names starting with ".") so .git / .DS_Store don't pollute
/// the sidebar tree.
const SKIP_DIRS: &[&str] = &[
    "node_modules", "target", "dist", "build", ".output", "__pycache__",
    "vendor", "Pods", ".next", ".nuxt", "out",
];

fn should_skip_dir(name: &str) -> bool {
    name.starts_with('.') || SKIP_DIRS.contains(&name)
}

fn walk_and_emit_inner(
    root: &std::path::Path,
    is_current: impl Fn() -> bool,
    mut emit: impl FnMut(serde_json::Value),
) -> std::io::Result<()> {
    let mut stack: Vec<std::path::PathBuf> = vec![root.to_path_buf()];
    while let Some(current) = stack.pop() {
        if !is_current() {
            return Ok(());
        }

        let entries = match std::fs::read_dir(&current) {
            Ok(it) => it,
            Err(e) => {
                safe_eprintln!(
                    "[v1_compat][walk][BLOCK_READ_DIR_FAILED dir={} err={e}]",
                    current.display()
                );
                continue;
            }
        };
        for entry in entries.flatten() {
            if !is_current() {
                return Ok(());
            }

            let name_os = entry.file_name();
            let name = match name_os.to_str() {
                Some(s) => s.to_string(),
                None => continue, // non-UTF-8 names skipped
            };
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let pathname = path.to_string_lossy().to_string();
            let ft = match entry.file_type() {
                Ok(ft) => ft,
                Err(_) => continue,
            };
            if ft.is_dir() {
                if should_skip_dir(&name) {
                    continue;
                }
                emit(json!({
                    "type": "addDir",
                    "change": {
                        "pathname": pathname,
                        "name": name,
                    }
                }));
                stack.push(path);
            } else if ft.is_file() {
                emit(json!({
                    "type": "add",
                    "change": {
                        "pathname": pathname,
                        "name": name,
                        "isFile": true,
                        "isDirectory": false,
                        "isMarkdown": is_markdown(&name),
                    }
                }));
            }
        }
    }
    safe_eprintln!(
        "[m_fs_ops][walk][BLOCK_WALK_COMPLETE root={}]",
        root.display()
    );
    Ok(())
}

/// Maps to v1 'mt::open-file' send from sidebar treeFile.vue:69 +
/// searchResultItem.vue:150 (single-click / double-click on a file in
/// the sidebar). Reads the file content via std::fs and emits
/// mt::open-new-tab back to the renderer with a IMarkdownDocumentRaw
/// payload — same shape the drag-drop bridge in install-window-globals.js
/// produces. Editor's LISTEN_FOR_NEW_TAB picks it up.
#[tauri::command]
pub async fn mt_open_file(
    window: tauri::Window,
    args: serde_json::Value,
) -> Result<(), String> {
    // Renderer sends positional args via the shim's invoke wrapper:
    //   ipcRenderer.send('mt::open-file', pathname, options)
    //   → invoke('mt_open_file', { args: [pathname, options] })
    // For single-arg sends the shim still wraps as { pathname }, so
    // accept either shape.
    let pathname = parse_open_file_args(&args);
    let pathname = match pathname {
        Some(p) if !p.is_empty() => p,
        _ => {
            safe_eprintln!("[v1_compat][open_file_send][BLOCK_NO_PATH args={args}]");
            return Ok(());
        }
    };

    let app = window.app_handle();
    let listed = verify_listed_open(
        requested_open_source(&args),
        &pathname,
        app.state::<crate::m005_prefs::PrefsState>().inner(),
    )?;
    let restored = parse_restored_open_format(&args)?;
    emit_open_new_tab_with_options(app, window.label(), &pathname, OpenOptions {
        restored,
        listed,
        ..Default::default()
    }).map(drop)
}

// START_BLOCK_LISTED_OPEN_SOURCE
/// Row source a renderer open request claims. Only the Pinned and Recent
/// lists are recognised; any other or absent source is a plain open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpenSource {
    Plain,
    Pinned,
    Recent,
}

fn requested_open_source(args: &Value) -> OpenSource {
    match open_file_options(args).and_then(|options| options.get("source")).and_then(Value::as_str) {
        Some("pinned") => OpenSource::Pinned,
        Some("recent") => OpenSource::Recent,
        _ => OpenSource::Plain,
    }
}

/// Check a claimed list source against the committed list it names.
/// Returns whether the open is a verified listed open; a claimed source
/// whose list does not contain the exact path is refused.
fn verify_listed_open(source: OpenSource, pathname: &str, prefs: &crate::m005_prefs::PrefsState) -> Result<bool, String> {
    let member = match source {
        OpenSource::Plain => return Ok(false),
        OpenSource::Pinned => prefs.contains_pinned_path(pathname),
        OpenSource::Recent => crate::m017_recent::contains_recent_path(prefs, pathname),
    };
    if member { Ok(true) } else { Err("MT_DOCUMENT_PATH_DENIED".into()) }
}

/// Whether an open outside the editor's authorized roots may reacquire
/// its own saved capability: trusted native owners, verified Pinned or
/// Recent rows in any editor, and the primary editor's legacy routes.
fn may_reacquire_capability(trusted_owner: bool, listed: bool, label: &str) -> bool {
    trusted_owner || listed || label == "main"
}
// END_BLOCK_LISTED_OPEN_SOURCE

fn open_file_options(args: &Value) -> Option<&Value> {
    match args {
        Value::Array(values) => values.get(1),
        Value::Object(object) => object.get("options").or_else(|| object.get("args").and_then(Value::as_array).and_then(|values| values.get(1))),
        _ => None,
    }
}

/// Relay only validated format choices, never arbitrary session text or saved proof.
fn parse_restored_open_format(args: &Value) -> Result<Option<Value>, String> {
    let Some(value) = open_file_options(args).and_then(|options| options.get("restoredFormat")) else { return Ok(None); };
    let format: crate::m014_encoding::DocumentFormat = serde_json::from_value(value.get("format").cloned().ok_or("MT_ENC_INVALID_POLICY")?)
        .map_err(|_| "MT_ENC_INVALID_POLICY")?;
    crate::m014_encoding::validate_document_format(&format)?;
    let dirty = value.get("dirty").and_then(Value::as_bool).ok_or("MT_ENC_INVALID_POLICY")?;
    Ok(Some(json!({"format":format,"dirty":dirty})))
}

/// Maps to v1 'mt::cmd-open-file'. Shows a native file picker (markdown
/// extensions); reads the chosen file and emits mt::open-new-tab so the
/// editor store creates a tab with content. Reuses the same emit shape
/// as mt_open_file (sidebar click) and the drag-drop bridge.
#[tauri::command]
pub async fn mt_cmd_open_file(window: tauri::Window) -> Result<(), String> {
    let app = window.app_handle();
    let owner = app.state::<crate::m001_editor_windows::EditorWindows>()
        .ready_target(window.label()).ok_or("MT_EDITOR_UNAVAILABLE")?;
    let chosen = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .set_title("Open Markdown File")
        .add_filter(
            "Markdown",
            &["md", "markdown", "mmd", "mkd", "mkdn", "mdown", "mdtxt", "mdtext", "mdx", "text", "txt"],
        )
        .pick_file()
        .await;
    let Some(handle) = chosen else {
        safe_eprintln!("[v1_compat][open_file][BLOCK_USER_CANCELLED]");
        focus_opened_editor(app, &owner);
        return Ok(());
    };
    let path = handle.path().to_str().ok_or("MT_DOCUMENT_INVALID_PATH")?;
    safe_eprintln!("[v1_compat][open_file][BLOCK_PICKED path={path}]");
    emit_open_new_tab_with_options(app, owner.label(), path, OpenOptions {
        picker: Some(&owner), ..Default::default()
    }).map(drop)
}

/// Build the IMarkdownDocumentRaw JSON payload for a given file path.
/// Pure-logic helper — reads the file from disk then assembles the
/// JSON the renderer expects. Returns Err when the read fails so the
/// caller can decide whether to swallow or propagate.
///
/// `preview_mode` (M-022): when `true`, the payload carries
/// `previewMode: true` so the renderer creates the tab in preview
/// (read-only) view rather than the default editing view. Used by the
/// CLI / Finder open-document path (Phase-B4-pre-alpha-add) so a user
/// double-clicking an `.md` in Finder lands on a preview rather than
/// the editor surface.
pub(crate) fn build_open_new_tab_payload(
    pathname: &str,
    preview_mode: bool,
) -> Result<Value, String> {
    use std::io::Read;
    let initial_metadata = std::fs::metadata(pathname).map_err(|_| "MT_OPEN_READ_FAILED")?;
    if !initial_metadata.is_file() { return Err("MT_OPEN_NOT_REGULAR".into()); }
    let file = std::fs::File::open(pathname).map_err(|_| "MT_OPEN_READ_FAILED")?;
    let metadata = file.metadata().map_err(|_| "MT_OPEN_READ_FAILED")?;
    if !metadata.is_file() { return Err("MT_OPEN_NOT_REGULAR".into()); }
    let limit = crate::m013b::fs::MAX_READ_BYTES;
    if metadata.len() > limit { return Err("MT_OPEN_TOO_LARGE".into()); }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).map_err(|_| "MT_OPEN_READ_FAILED")?;
    if bytes.len() as u64 > limit { return Err("MT_OPEN_TOO_LARGE".into()); }
    let decoded = crate::m014_encoding::decode_document(&bytes)?;
    let filename = std::path::Path::new(pathname)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(pathname)
        .to_string();
    Ok(json!({
        "markdown": decoded.text,
        "filename": filename,
        "pathname": pathname,
        "encoding": { "encoding": decoded.format.encoding, "isBom": decoded.format.is_bom },
        "lineEnding": decoded.format.line_ending,
        "adjustLineEndingOnSave": false,
        "trimTrailingNewline": 3,
        "cursor": null,
        "isMixedLineEndings": decoded.format.line_ending == "mixed",
        "previewMode": preview_mode,
    }))
}

/// Deliver an already authorized native open to a registered editor.
pub(crate) fn emit_open_new_tab(
    app: &tauri::AppHandle,
    label: &str,
    pathname: &str,
    preview_mode: bool,
) -> Result<(), String> {
    emit_open_new_tab_with_options(app, label, pathname, OpenOptions {
        preview: preview_mode,
        ..Default::default()
    }).map(drop)
}

pub(crate) fn emit_external_open(
    app: &tauri::AppHandle,
    editor: &crate::m001_editor_windows::EditorTarget,
    request: &crate::LaunchOpen,
    include_startup_position: bool,
) -> Result<(), String> {
    emit_open_new_tab_with_options(app, editor.label(), &request.path, OpenOptions {
        preview: request.preview,
        watch: request.watch,
        diff: request.diff,
        external: Some((editor, request)),
        include_startup_position,
        ..Default::default()
    }).map(drop)
}

/// `mark cli open`: the same document route as a launch, but the new tab is not
/// selected and the window is not raised; the CLI selects the tab through the
/// renderer and focuses the window only when asked.
pub(crate) fn emit_cli_open(
    app: &tauri::AppHandle,
    editor: &crate::m001_editor_windows::EditorTarget,
    request: &crate::LaunchOpen,
) -> Result<(), String> {
    emit_open_new_tab_with_options(app, editor.label(), &request.path, OpenOptions {
        preview: request.preview,
        external: Some((editor, request)),
        defer_selection: true,
        ..Default::default()
    }).map(drop)
}

#[derive(Default)]
struct OpenOptions<'a> {
    include_startup_position: bool,
    preview: bool,
    watch: bool,
    diff: bool,
    restored: Option<Value>,
    external: Option<(&'a crate::m001_editor_windows::EditorTarget, &'a crate::LaunchOpen)>,
    picker: Option<&'a crate::m001_editor_windows::EditorTarget>,
    restore_owner: Option<&'a crate::m001_editor_windows::EditorTarget>,
    defer_selection: bool,
    /// A verified Pinned or Recent row open (see verify_listed_open).
    listed: bool,
}

pub(crate) struct OpenedDocument {
    pub(crate) owner: crate::m001_editor_windows::EditorTarget,
    path: std::path::PathBuf,
    ticket: crate::m001_editor_windows::OpenTicket,
}

fn emit_open_new_tab_with_options(
    app: &tauri::AppHandle,
    label: &str,
    pathname: &str,
    options: OpenOptions<'_>,
) -> Result<OpenedDocument, String> {
    let OpenOptions { preview: preview_mode, watch: watch_mode, diff: diff_mode, restored, external, picker, restore_owner, defer_selection, listed, include_startup_position } = options;
    use crate::m001_editor_windows::{EditorWindows, OpenAdmission, OPEN_ADOPTION_TIMEOUT};
    use std::path::Path;

    let editors = app.state::<EditorWindows>();
    let editor = editors.ready_target(label).ok_or("MT_EDITOR_UNAVAILABLE")?;
    let trusted_owner = external.map(|(owner, _)| owner).or(picker).or(restore_owner);
    if trusted_owner.is_some_and(|expected| expected != &editor) {
        return Err("MT_EDITOR_UNAVAILABLE".into());
    }
    let security = app.state::<crate::m013b::SecurityCtx>();
    let requested = Path::new(pathname);
    if !requested.is_absolute() {
        return Err("MT_DOCUMENT_INVALID_PATH".into());
    }
    let access = security.authorize(&editor, requested, "mt::open-file");
    let mut legacy = None;
    let canonical = match access.as_ref() {
        Ok(access) => access.path.clone(),
        Err(_) if may_reacquire_capability(trusted_owner.is_some(), listed, label) => {
            // Explicit saved opens reacquire their own capability. The
            // primary editor's legacy routes (such as clipboard opens)
            // retain compatibility.
            let bookmark = crate::m047_bookmarks::ensure_access(pathname);
            let path = crate::m010_security::check_path(Path::new("/"), Path::new(bookmark.as_str()))
                .map_err(|_| "MT_DOCUMENT_PATH_DENIED")?;
            legacy = Some(bookmark);
            path
        }
        Err(error) => return Err(error.code.clone()),
    };
    let path = canonical.to_str().ok_or("MT_DOCUMENT_INVALID_PATH")?;
    let retry = external.filter(|_| !defer_selection).map(|(_, request)| request.clone());
    let admission = match retry {
        Some(request) => editors.reserve_document_open(&editor, canonical.clone(), Some(request)),
        None => editors.reserve_open(&editor, canonical.clone()),
    }?;
    let ticket = match admission {
        OpenAdmission::Deliver(ticket) => ticket,
        OpenAdmission::Pending(owner) => {
            let ticket = editors.document_ticket(&owner, &canonical).ok_or("MT_EDITOR_UNAVAILABLE")?;
            return Ok(OpenedDocument { owner, path: canonical, ticket });
        }
        OpenAdmission::Focus(existing) => {
            let ticket = editors.document_ticket(&existing, &canonical).ok_or("MT_EDITOR_UNAVAILABLE")?;
            if defer_selection {
                return Ok(OpenedDocument { owner: existing, path: canonical, ticket });
            }
            let sent = existing.emit_private(app, "mt::activate-owned-document", json!({ "pathname": path, "openTicket": ticket.wire() }))
                .map_err(|error| error.to_string())?;
            if !sent {
                return Err("MT_EDITOR_UNAVAILABLE".into());
            }
            if external.is_some() || existing != editor {
                focus_opened_editor(app, &existing);
            }
            return Ok(OpenedDocument { owner: existing, path: canonical, ticket });
        }
    };

    let result = (|| {
        let mut document = build_open_new_tab_payload(path, preview_mode)?;
        if external.is_some() || picker.is_some() {
            match crate::m047_bookmarks::remember(pathname) {
                Ok(()) => {
                    let reopened = crate::m047_bookmarks::ensure_access(pathname);
                    if reopened.is_scoped()
                        && crate::m010_security::check_path(Path::new("/"), Path::new(reopened.as_str()))
                            .is_ok_and(|resolved| resolved == canonical)
                    {
                        legacy = Some(reopened);
                    }
                }
                Err(error) => crate::m047_bookmarks::report_persistence_failure(&error),
            }
        }
        security.retain_open_file(&editor, canonical.clone(), access.as_ref().ok(), legacy)
            .map_err(|error| error.code)?;
        if let Some(choice) = restored {
            document["options"] = json!({ "restoredFormat": choice });
        }
        document["watchMode"] = json!(watch_mode);
        document["diffMode"] = json!(diff_mode);
        if include_startup_position {
            document["startupFilePosition"] = app.state::<PrefsState>().startup_file_position(path);
        }
        document["openTicket"] = json!(ticket.wire());
        if defer_selection {
            document["selected"] = json!(false);
        }
        let sent = editor.emit_private(app, "mt::open-new-tab", &document)
            .map_err(|error| error.to_string())?;
        if !sent {
            return Err("MT_EDITOR_UNAVAILABLE".into());
        }
        Ok(())
    })();
    if let Err(code) = result {
        let cancelled = editors.cancel_delivery(&editor, ticket);
        if !cancelled && external.is_some() && code == "MT_EDITOR_UNAVAILABLE" {
            // Destruction already owns recovery for this external request.
            return Ok(OpenedDocument { owner: editor, path: canonical, ticket });
        }
        let _ = editor.emit_private(app, "mt::open-file-failed", json!({ "code": code }));
        return Err(code);
    }
    {
        let app = app.clone();
        let editor = editor.clone();
        let path = canonical.clone();
        tauri::async_runtime::spawn(async move {
            let editors = app.state::<EditorWindows>();
            if editors.open_delivery_expired(&editor, &path, ticket, OPEN_ADOPTION_TIMEOUT).await {
                safe_eprintln!("[v1_compat][open_new_tab][BLOCK_OPEN_ADOPTION_TIMEOUT]");
                let _ = editor.emit_private(&app, "mt::open-file-failed", json!({
                    "code": "MT_OPEN_ADOPTION_TIMEOUT",
                    "openTicket": ticket.wire(),
                    "notify": !defer_selection,
                }));
            }
        });
    }
    if external.is_some() && !defer_selection {
        focus_opened_editor(app, &editor);
    }
    safe_eprintln!(
        "[v1_compat][open_new_tab][BLOCK_OPENED path={pathname} preview={preview_mode}]"
    );
    Ok(OpenedDocument { owner: editor, path: canonical, ticket })
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedFile {
    pathname: String,
    restored_format: Option<Value>,
    was_active: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReopenedFiles {
    reopened: Vec<bool>,
    selected_index: Option<usize>,
}

#[tauri::command]
pub async fn mt_reopen_closed_files(
    window: tauri::WebviewWindow,
    entries: Vec<ClosedFile>,
) -> Result<ReopenedFiles, String> {
    use crate::m001_editor_windows::EditorWindows;

    let app = window.app_handle();
    let editors = app.state::<EditorWindows>();
    let requester = editors.ready_target(window.label()).ok_or("MT_EDITOR_UNAVAILABLE")?;
    if entries.len() > 25 {
        return Err("MT_DOCUMENT_REOPEN_LIMIT".into());
    }
    let mut reopened = vec![false; entries.len()];
    let mut successes = Vec::new();
    for (index, entry) in entries.into_iter().enumerate() {
        if editors.ready_target(requester.label()).as_ref() != Some(&requester) {
            break;
        }
        let restored = match entry.restored_format {
            Some(value) => match parse_restored_open_format(&json!([entry.pathname, { "restoredFormat": value }])) {
                Ok(value) => value,
                Err(_) => continue,
            },
            None => None,
        };
        let Ok(opened) = emit_open_new_tab_with_options(app, requester.label(), &entry.pathname, OpenOptions {
            restored, defer_selection: true, ..Default::default()
        }) else {
            continue;
        };
        if editors.await_document_adoption(&opened.owner, &opened.path, opened.ticket).await {
            reopened[index] = true;
            successes.push((index, entry.was_active, opened));
        }
    }

    let mut selected_index = None;
    let candidates = successes.iter().rev().filter(|(_, was_active, _)| *was_active)
        .chain(successes.iter().rev().filter(|(_, was_active, _)| !*was_active));
    for (index, _, selected) in candidates {
        if editors.ready_target(requester.label()).as_ref() != Some(&requester) {
            break;
        }
        if !editors.await_document_adoption(&selected.owner, &selected.path, selected.ticket).await {
            continue;
        }
        match selected.owner.emit_private(
            app, "mt::activate-owned-document", json!({ "pathname": selected.path, "openTicket": selected.ticket.wire() }),
        ) {
            Ok(true) => {
                focus_opened_editor(app, &selected.owner);
                selected_index = Some(*index);
                break;
            }
            Ok(false) => {}
            Err(error) => safe_eprintln!("[v1_compat][reopen][BLOCK_SELECTION_FAILED err={error}]"),
        }
    }
    Ok(ReopenedFiles { reopened, selected_index })
}

pub(crate) async fn restore_saved_document(
    app: &tauri::AppHandle,
    target: &crate::m001_editor_windows::EditorTarget,
    path: &str,
    restored: Option<Value>,
) -> Option<OpenedDocument> {
    use crate::m001_editor_windows::EditorWindows;

    let opened = emit_open_new_tab_with_options(app, target.label(), path, OpenOptions {
        restored, restore_owner: Some(target), defer_selection: true, ..Default::default()
    }).ok()?;
    app.state::<EditorWindows>().await_document_adoption(&opened.owner, &opened.path, opened.ticket)
        .await.then_some(opened)
}

pub(crate) async fn open_external_batch_entry(
    app: &tauri::AppHandle,
    target: &crate::m001_editor_windows::EditorTarget,
    request: &crate::LaunchOpen,
) -> Option<OpenedDocument> {
    use crate::m001_editor_windows::EditorWindows;

    let opened = emit_open_new_tab_with_options(app, target.label(), &request.path, OpenOptions {
        preview: request.preview,
        watch: request.watch,
        diff: request.diff,
        external: Some((target, request)),
        defer_selection: true,
        ..Default::default()
    }).ok()?;
    app.state::<EditorWindows>().await_document_adoption(&opened.owner, &opened.path, opened.ticket)
        .await.then_some(opened)
}

pub(crate) fn select_restored_document(app: &tauri::AppHandle, document: &OpenedDocument) -> bool {
    use crate::m001_editor_windows::EditorWindows;

    let registry = app.state::<EditorWindows>();
    if registry.document_ticket(&document.owner, &document.path) != Some(document.ticket) {
        return false;
    }
    document.owner.emit_private(
        app, "mt::activate-owned-document",
        json!({ "pathname": document.path, "openTicket": document.ticket.wire() }),
    ).unwrap_or(false)
}

pub(crate) fn focus_opened_editor(app: &tauri::AppHandle, editor: &crate::m001_editor_windows::EditorTarget) {
    let editors = app.state::<crate::m001_editor_windows::EditorWindows>();
    if editors.ready_target(editor.label()).as_ref() != Some(editor) {
        return;
    }
    if let Some(window) = app.get_webview_window(editor.label()) {
        let _ = window.show();
        if window.is_minimized().unwrap_or(false) {
            let _ = window.unminimize();
        }
        if !window.is_focused().unwrap_or(false) {
            let _ = window.set_focus();
        }
    }
}

// ──────────────────────────────────────────────────────────────────────
// F-V1-IPC-COMPAT-STUBS — prefs / i18n / layout / sidebar IPC channels
// ──────────────────────────────────────────────────────────────────────

/// Pure-logic merge: takes the renderer's args payload, unwraps it,
/// writes each key/value pair into prefs (skipping the migration
/// namespace), and returns the count of successfully written keys.
/// Returns None if the payload is not a JSON object (caller logs and
/// no-ops).
pub(crate) fn merge_user_preference_inner(prefs: &PrefsState, args: &Value) -> Option<u32> {
    let payload = unwrap_first_arg(args).unwrap_or_else(|| args.clone());
    let map = match payload {
        Value::Object(m) => m,
        other => {
            safe_eprintln!("[v1_compat][prefs_set][BLOCK_NOT_OBJECT got={other:?}]");
            return None;
        }
    };
    let mut written = 0u32;
    for (k, v) in map {
        if k == crate::m005_prefs::KEY_MIGRATION_NS || crate::m001_editor_sessions::is_session_preference(&k) {
            continue;
        }
        if let Err(e) = prefs.set(k.clone(), v) {
            safe_eprintln!("[v1_compat][prefs_set][BLOCK_WRITE_FAILED key={k} err={e}]");
            continue;
        }
        written += 1;
    }
    safe_eprintln!("[v1_compat][prefs_set][BLOCK_WRITTEN keys={written}]");
    Some(written)
}

/// Maps to v1 'mt::set-user-preference' AND 'mt::set-user-data' sends.
/// Renderer dispatches `{key: value}` (single entry) or full sub-object
/// per call — for example, theme switcher sends `{ theme: 'ayu-mirage' }`.
/// We merge into PrefsStore and broadcast `mt::user-preference` to ALL
/// windows so the editor view picks up changes made in the Settings
/// window (theme switch, font changes, etc.).
#[tauri::command]
pub async fn mt_set_user_preference(
    app: tauri::AppHandle,
    prefs: tauri::State<'_, PrefsState>,
    args: Value,
) -> Result<(), String> {
    if merge_user_preference_inner(prefs.inner(), &args).is_none() {
        return Ok(());
    }
    // Broadcast to ALL webviews (main + settings), so a theme switch
    // in the Settings window propagates back to the editor view.
    // app.emit is documented as broadcasting; we additionally iterate
    // webview_windows() and emit to each individually for diagnostic
    // visibility (BLOCK_BROADCAST_HIT per window).
    let snapshot = prefs.versioned_public_snapshot();
    // Smart-review 2026-05-11 (F-THEME-DIAG): surface broadcast emit
    // failures so a silent emit fault doesn't masquerade as a renderer
    // listener bug. The per-window loop below also logs each emit, but
    // app.emit failing wholesale is a distinct symptom worth its own
    // marker.
    if let Err(e) = app.emit("mt::user-preference", &snapshot) {
        safe_eprintln!("[v1_compat][prefs_set][BLOCK_EMIT_FAILED err={e}]");
    }
    let windows = app.webview_windows();
    safe_eprintln!(
        "[v1_compat][prefs_set][BLOCK_BROADCAST_FANOUT count={}]",
        windows.len()
    );
    for (label, win) in windows.iter() {
        match win.emit("mt::user-preference", &snapshot) {
            Ok(_) => safe_eprintln!("[v1_compat][prefs_set][BLOCK_BROADCAST_HIT window={label}]"),
            Err(e) => safe_eprintln!(
                "[v1_compat][prefs_set][BLOCK_BROADCAST_FAILED window={label} err={e}]"
            ),
        }
    }
    Ok(())
}

/// Alias of mt_set_user_preference for the dataCenter-side send.
#[tauri::command]
pub async fn mt_set_user_data(
    app: tauri::AppHandle,
    prefs: tauri::State<'_, PrefsState>,
    args: Value,
) -> Result<(), String> {
    mt_set_user_preference(app, prefs, args).await
}

/// Extract the view-state object from the renderer's positional 2-arg
/// payload `[windowId, viewState]`. Accepts both the bare-array shape
/// and the shim-wrapped `{args: [...]}` shape. Returns None if no
/// recognizable shape is found.
pub(crate) fn extract_view_state(args: &Value) -> Option<serde_json::Map<String, Value>> {
    let view_state = match args {
        Value::Array(arr) if arr.len() >= 2 => arr.get(1).cloned(),
        Value::Object(map) if map.contains_key("args") => {
            if let Some(Value::Array(arr)) = map.get("args") {
                arr.get(1).cloned()
            } else {
                None
            }
        }
        _ => None,
    };
    match view_state {
        Some(Value::Object(m)) => Some(m),
        _ => None,
    }
}

/// View-layout keys the renderer sends on `mt::view-layout-changed`:
/// layout.js (`showSideBar` via TOGGLE_LAYOUT_ENTRY and
/// DISPATCH_LAYOUT_MENU_ITEMS) and preferences.js (`sourceCode`,
/// `typewriter`, `focus` via LISTEN_TOGGLE_VIEW). Any other key, including
/// protected ones such as `pinnedFiles`, is refused on this channel.
const VIEW_STATE_KEYS: &[&str] = &["showSideBar", "sourceCode", "typewriter", "focus"];

/// Persist the allowlisted keys of a view-state map into prefs. Returns the
/// count of writes.
pub(crate) fn persist_view_state_inner(
    prefs: &PrefsState,
    map: serde_json::Map<String, Value>,
) -> u32 {
    let mut written = 0u32;
    for (k, v) in map {
        if !VIEW_STATE_KEYS.contains(&k.as_str()) {
            safe_eprintln!("[v1_compat][layout][BLOCK_KEY_REJECTED key={k}]");
            continue;
        }
        if let Err(e) = prefs.set(k.clone(), v) {
            safe_eprintln!("[v1_compat][layout][BLOCK_WRITE_FAILED key={k} err={e}]");
            continue;
        }
        written += 1;
    }
    safe_eprintln!("[v1_compat][layout][BLOCK_PERSISTED keys={written}]");
    written
}

/// Maps to v1 'mt::view-layout-changed'. Renderer dispatches layout
/// state — we persist into PrefsStore so subsequent sessions restore
/// the user's sidebar/tabbar/right-column choices. v1 also synced the
/// native menu's checkmarks; that re-sync waits on F-MENU-WIRE-TAURI.
#[tauri::command]
pub async fn mt_view_layout_changed(
    prefs: tauri::State<'_, PrefsState>,
    args: Value,
) -> Result<(), String> {
    // Renderer call: ipcRenderer.send('mt::view-layout-changed', windowId, viewState)
    // Shim wraps positional 2-arg as args=[windowId, viewState].
    match extract_view_state(&args) {
        Some(map) => {
            persist_view_state_inner(prefs.inner(), map);
        }
        None => {
            safe_eprintln!("[v1_compat][layout][BLOCK_NO_VIEW_STATE]");
        }
    }
    Ok(())
}

/// Maps to v1 'mt::update-sidebar-menu'. Syncs the native menu's
/// "Toggle Sidebar" checkmark to match the renderer's sidebar state.
/// C-40 T-005: tauri 2's Menu::get only matches TOP-LEVEL items, so the
/// previous `menu.get("view.toggle-sidebar")` lookup never found the
/// item inside the View submenu (store/layout.js carried it as a known
/// stub). The shim now routes through m009_menu::set_app_menu_check —
/// the same recursive, allow-listed walker behind mt_menu_set_checked.
/// Best-effort like the v1 original: a missing menu or a failed sync
/// never rejects the IPC surface.
#[tauri::command]
pub async fn mt_update_sidebar_menu(
    app: tauri::AppHandle,
    args: Value,
) -> Result<(), String> {
    let visible = args
        .get("showSideBar")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    if let Err(e) = crate::m009_menu::set_app_menu_check(&app, "view.toggle-sidebar", visible) {
        safe_eprintln!("[v1_compat][sidebar_menu][BLOCK_MENU_CHECK_SYNC_FAILED err={e}]");
    }
    Ok(())
}

/// Maps to v1 'mt::request-window-content-size'. v1 main process
/// resized the OS window to match the requested inner content width
/// (Mode → Source ↔ WYSIWYG transitions). Tauri's tao window API can
/// do this; deferring as a no-op for alpha because user can resize
/// manually and the auto-resize can fight macOS Stage Manager.
/// Closes when F-WINDOW-AUTO-RESIZE wires tauri::Window::set_inner_size.
#[tauri::command]
pub async fn mt_request_window_content_size(args: Value) -> Result<(), String> {
    safe_eprintln!("[v1_compat][layout][BLOCK_REQUEST_WINDOW_CONTENT_SIZE_NOOP args={args}]");
    Ok(())
}

/// Maps to v1 'mt::open-setting-window'. Spawns a second WebviewWindow
/// with label="settings" loading index.html?type=settings — renderer's
/// router (router/index.js) redirects '/' to '/preference' when
/// `type !== 'editor'`. If a settings window already exists, restores
/// and focuses the existing one instead of opening a duplicate.
/// C-38 T-003: the window is the fixed 640×620 shell from the approved
/// mockup (content scrolls inside the body; the title follows the
/// active tab, set from the renderer via set_title).
#[tauri::command]
pub async fn mt_open_setting_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window("settings") {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        safe_eprintln!("[v1_compat][settings][BLOCK_FOCUS_EXISTING]");
        return Ok(());
    }
    // _win prefix: only read inside the debug-assertions block below;
    // in release builds the cfg-gated arm is stripped and `win` would
    // otherwise warn `unused_variable`. Underscore keeps the binding
    // accessible while opting out of the lint per Rust convention.
    let _win = tauri::WebviewWindowBuilder::new(
        &app,
        "settings",
        tauri::WebviewUrl::App("index.html?type=settings&wid=1&debug=0".into()),
    )
    .title("Settings")
    .inner_size(640.0, 620.0)
    .min_inner_size(640.0, 620.0)
    .max_inner_size(640.0, 620.0)
    .resizable(false)
    .build()
    .map_err(|e| {
        safe_eprintln!("[v1_compat][settings][BLOCK_BUILD_FAILED err={e}]");
        e.to_string()
    })?;
    // C-15 T-W1: on Windows/Linux the app menu attaches a menu bar to
    // every new window; the settings window uses native chrome, so hide
    // the redundant bar. No-op on macOS.
    #[cfg(not(target_os = "macos"))]
    let _ = _win.hide_menu();
    // M-069: the settings window carries the DEV chevron too.
    crate::m069_dev_badge::apply_window_badge(&_win);
    // C-51 T-008 (live smoke): the native title bar painted in the macOS
    // appearance/window colour, not the app theme (light bar over a dark
    // Settings page). Same treatment as the main window: a transparent
    // title bar over full-size content, so the themed toolbar of the page
    // is the title-bar surface (the page reserves the 28 px strip).
    // AppKit only on the main thread: this command runs on a tokio worker,
    // and an NSWindow call from there throws an Objective-C exception that
    // aborts the process (live smoke crash, Smoke4).
    #[cfg(target_os = "macos")]
    {
        let w = _win.clone();
        let _ = _win.run_on_main_thread(move || settings_transparent_titlebar(&w));
    }
    #[cfg(debug_assertions)]
    {
        let _ = _win.eval(
            r#"(() => {
  const post = (payload) => {
    try { window.__TAURI_INTERNALS__?.invoke('mt_dev_diag', { payload }); } catch (_) {}
  };
  const _stringify = (a) => {
    try { return typeof a === 'object' ? JSON.stringify(a) : String(a); }
    catch { return '[unserializable]'; }
  };
  window.addEventListener('error', (e) => {
    post({ kind: 'settings-error', message: e.message, file: e.filename, line: e.lineno, col: e.colno, stack: e.error?.stack ?? null });
  });
  window.addEventListener('unhandledrejection', (e) => {
    let reason = '';
    let stack = null;
    try { reason = String(e.reason); stack = e.reason?.stack ?? null; } catch (_) {}
    post({ kind: 'settings-unhandledrejection', reason, stack });
  });
  const _ce = console.error.bind(console);
  console.error = (...args) => {
    try { post({ kind: 'settings-console.error', args: args.map(_stringify) }); } catch (_) {}
    return _ce(...args);
  };
  const _cw = console.warn.bind(console);
  console.warn = (...args) => {
    try { post({ kind: 'settings-console.warn', args: args.map(_stringify) }); } catch (_) {}
    return _cw(...args);
  };
  const _cl = console.log.bind(console);
  console.log = (...args) => {
    try { post({ kind: 'settings-console.log', args: args.map(_stringify) }); } catch (_) {}
    return _cl(...args);
  };
  post({ kind: 'settings-hook-installed' });
})();"#,
        );
        if std::env::var("MARK_SETTINGS_DEVTOOLS").as_deref() == Ok("1") {
            _win.open_devtools();
            safe_eprintln!("[v1_compat][settings][BLOCK_OPENED label=settings devtools=on]");
        } else {
            safe_eprintln!("[v1_compat][settings][BLOCK_OPENED label=settings devtools=off diag=on]");
        }
    }
    #[cfg(not(debug_assertions))]
    safe_eprintln!("[v1_compat][settings][BLOCK_OPENED label=settings devtools=off]");
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
enum LinkClickTarget {
    Web(String),
    Markdown(String),
    Local(String),
}

// Kept separate from the OS opener so validation has a no-side-effect test seam.
fn validate_link_click_target(href: &str, dirname: &str) -> Result<LinkClickTarget, String> {
    if href.starts_with("http://") || href.starts_with("https://") {
        return Ok(LinkClickTarget::Web(href.to_string()));
    }
    let denied = |error: String| {
        safe_eprintln!("[v1_compat][link][BLOCK_LINK_TARGET_DENIED]");
        format!("BLOCK_LINK_TARGET_DENIED: {error}")
    };
    // The document's own directory is the fence, including for documents
    // opened outside the currently selected workspace. Bare names join it too.
    let sandbox = std::fs::canonicalize(dirname).map_err(|e| denied(e.to_string()))?;
    let requested = sandbox.join(href);
    // An absolute href can use the document's supplied directory alias
    // (for example macOS /var rather than canonical /private/var). Rebase
    // only that exact prefix; the ordinary lexical and canonical fences
    // still reject traversal and outward links. Keep the clicked name below.
    let fence_request = if std::path::Path::new(href).is_absolute() {
        std::path::Path::new(href).strip_prefix(std::path::Path::new(dirname))
            .map(|relative| sandbox.join(relative))
            .unwrap_or_else(|_| requested.clone())
    } else {
        requested.clone()
    };
    let validated = crate::m010_security::check_path(&sandbox, &fence_request)
        .map_err(|e| denied(e.to_string()))?;
    // Check both the clicked name and the resolved target: an innocuous alias
    // must not hide an executable bundle, nor may a dangerous name bypass policy.
    crate::m010_security::check_shell_open_extension(&requested)
        .map_err(|e| denied(e.to_string()))?;
    crate::m010_security::check_shell_open_extension(&validated)
        .map_err(|e| denied(e.to_string()))?;
    let target = validated.to_str().ok_or_else(|| denied("non-UTF-8 link target".to_string()))?;
    Ok(if is_markdown(target) {
        LinkClickTarget::Markdown(target.to_string())
    } else {
        crate::m010_security::check_markdown_external_target(&requested)
            .map_err(|e| denied(e.to_string()))?;
        crate::m010_security::check_markdown_external_target(&validated)
            .map_err(|e| denied(e.to_string()))?;
        LinkClickTarget::Local(target.to_string())
    })
}

// START_BLOCK_LINK_REFUSAL_NOTICE
// C-LINK-REFUSAL-NOTICE: explains a refusal without changing it. Only the
// error reply is richer; validate_link_click_target still decides policy.
#[derive(Debug, PartialEq, Eq)]
struct LinkRefusal {
    missing: bool,
    reveal: Option<String>,
}

fn classify_link_refusal(href: &str, dirname: &str) -> LinkRefusal {
    let Ok(sandbox) = std::fs::canonicalize(dirname) else {
        return LinkRefusal { missing: false, reveal: None };
    };
    let path = std::path::Path::new(href);
    let requested = if path.is_absolute() {
        path.strip_prefix(dirname).map(|rel| sandbox.join(rel)).unwrap_or_else(|_| path.to_path_buf())
    } else {
        sandbox.join(href)
    };
    // A dangling symlink still exists as a name; only a vanished name is missing.
    if std::fs::symlink_metadata(&requested).is_err() {
        return LinkRefusal { missing: true, reveal: None };
    }
    // Reveal launches nothing, but stays inside the document folder so the
    // notice cannot probe outside paths.
    let reveal = std::fs::canonicalize(&requested).ok()
        .filter(|resolved| resolved.starts_with(&sandbox))
        .and_then(|resolved| resolved.to_str().map(str::to_string));
    LinkRefusal { missing: false, reveal }
}

fn link_refusal_reply(refusal: &LinkRefusal) -> String {
    format!("LINK_REFUSAL:{}", serde_json::json!({
        "kind": if refusal.missing { "missing" } else { "refused" },
        "reveal": refusal.reveal,
    }))
}

fn link_refusal_error(href: &str, dirname: &str) -> String {
    link_refusal_reply(&classify_link_refusal(href, dirname))
}

// C-LINK-REFUSAL-NOTICE T-003: a Markdown target passes the fence by its
// lexical path even when nothing is there, which used to open an empty tab
// that then failed with the generic open error. A missing document now gets
// the same "not found" reply as any other missing link target. Policy for an
// existing target is unchanged.
fn resolve_link_click_target(href: &str, dirname: &str) -> Result<LinkClickTarget, String> {
    let target = validate_link_click_target(href, dirname)
        .map_err(|_| link_refusal_error(href, dirname))?;
    if let LinkClickTarget::Markdown(path) = &target {
        if std::fs::metadata(path).is_err() {
            safe_eprintln!("[v1_compat][link][BLOCK_LINK_DOCUMENT_MISSING]");
            return Err(link_refusal_reply(&LinkRefusal { missing: true, reveal: None }));
        }
    }
    Ok(target)
}
// END_BLOCK_LINK_REFUSAL_NOTICE

// START_BLOCK_LINK_DESTINATION_DISPATCH
// Production and tests share this dispatch: errors never try another sink.
fn dispatch_link_click_with(
    target: LinkClickTarget,
    document: impl FnOnce(&str) -> Result<(), String>,
    web: impl FnOnce(&str) -> Result<(), String>,
    local: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    match target {
        LinkClickTarget::Markdown(path) => document(&path),
        LinkClickTarget::Web(url) => web(&url),
        LinkClickTarget::Local(path) => local(&path),
    }
}

/// Route a clicked link after document-local validation.
/// Only the invoking window may receive a document-open event.
#[tauri::command]
pub async fn mt_format_link_click(
    window: tauri::Window,
    data: Value,
    dirname: Value,
) -> Result<(), String> {
    let href = data.get("href").and_then(|v| v.as_str()).unwrap_or_default();
    if href.is_empty() {
        return Ok(());
    }
    let dirname = dirname.as_str().unwrap_or(".");
    let target = resolve_link_click_target(href, dirname)?;
    use tauri_plugin_opener::OpenerExt;
    dispatch_link_click_with(
        target,
        |path| {
            safe_eprintln!("[v1_compat][link][BLOCK_LINK_DOCUMENT_TAB]");
            emit_open_new_tab(window.app_handle(), window.label(), path, false)
        },
        |url| window.app_handle().opener().open_url(url, None::<&str>)
            .map_err(|e| format!("Failed to open URL: {e}")),
        |path| window.app_handle().opener().open_path(path, None::<&str>)
            .map_err(|e| format!("Failed to open path: {e}")),
    )
}
// END_BLOCK_LINK_DESTINATION_DISPATCH

// ──────────────────────────────────────────────────────────────────────
// Helpers
// ──────────────────────────────────────────────────────────────────────

/// Parse the renderer payload for mt_open_file across all the shapes
/// the IPC shim might produce: bare positional array `[pathname, opts]`,
/// single-key wrap `{pathname}` or `{path}`, or double-wrap `{args:[...]}`,
/// or a bare string. Returns None when no string-shaped pathname is found.
pub(crate) fn parse_open_file_args(args: &Value) -> Option<String> {
    match args {
        // Tauri unwraps positional invoke args into a JSON array when
        // the renderer passes multiple positional values
        // (ipcRenderer.send('mt::open-file', pathname, options) ⇒ args=[path, {}]).
        Value::Array(arr) => arr
            .first()
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()),
        Value::Object(map) => {
            if let Some(s) = map.get("pathname").and_then(|v| v.as_str()) {
                Some(s.to_string())
            } else if let Some(s) = map.get("path").and_then(|v| v.as_str()) {
                Some(s.to_string())
            } else if let Some(Value::Array(inner)) = map.get("args") {
                inner
                    .first()
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            } else {
                None
            }
        }
        Value::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// Tauri's invoke wrapper unwraps single-arg sends to the bare value
/// while wrapping multi-arg sends as `{args: [...]}`. For prefs setters
/// the renderer always sends ONE positional `{key: value}` object, but
/// we accept both shapes defensively.
fn unwrap_first_arg(args: &Value) -> Option<Value> {
    match args {
        Value::Object(map) if map.contains_key("args") => {
            if let Some(Value::Array(arr)) = map.get("args") {
                arr.first().cloned()
            } else {
                None
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    #[test]
    fn link_click_document_has_internal_destination() {
        let dir = TempDir::new().unwrap();
        for name in ["note.md", "UPPER.MARKDOWN", "draft.txt", "notes.mdx"] {
            std::fs::write(dir.path().join(name), b"# Document\n").unwrap();
            let target = validate_link_click_target(name, dir.path().to_str().unwrap()).unwrap();
            assert!(format!("{target:?}").starts_with("Markdown("), "document sent outside: {target:?}");
        }
    }

    #[test]
    fn link_click_dispatches_only_the_selected_destination() {
        use std::cell::RefCell;
        let root = TempDir::new().unwrap();
        std::fs::create_dir(root.path().join("sub")).unwrap();
        for (name, expected) in [("note.md", "document"), ("UPPER.MARKDOWN", "document"),
            ("sub/deep.txt", "document"), ("image.png", "local"), ("paper.pdf", "local")] {
            std::fs::write(root.path().join(name), b"# Target\n").unwrap();
            let calls = RefCell::new(Vec::new());
            let target = validate_link_click_target(name, root.path().to_str().unwrap()).unwrap();
            dispatch_link_click_with(target,
                |p| { let payload = build_open_new_tab_payload(p, false)?; assert_eq!(payload["markdown"], "# Target\n"); calls.borrow_mut().push("document"); Ok(()) },
                |_| { calls.borrow_mut().push("web"); Ok(()) },
                |_| { calls.borrow_mut().push("local"); Ok(()) },
            ).unwrap();
            assert_eq!(*calls.borrow(), vec![expected]);
        }
        let calls = RefCell::new(Vec::new());
        let target = validate_link_click_target("https://example.invalid/path", "/missing").unwrap();
        dispatch_link_click_with(target,
            |_| { calls.borrow_mut().push("document"); Ok(()) },
            |_| { calls.borrow_mut().push("web"); Ok(()) },
            |_| { calls.borrow_mut().push("local"); Ok(()) },
        ).unwrap();
        assert_eq!(*calls.borrow(), vec!["web"]);
    }

    #[test]
    fn link_click_unreadable_document_never_falls_back_or_emits_empty_payload() {
        use std::cell::Cell;
        let dir = TempDir::new().unwrap();
        let name = dir.path().join("invalid.md");
        std::fs::write(&name, [0xff, 0xfe, 0xfd]).unwrap();
        let emitted = Cell::new(false);
        let result = dispatch_link_click_with(
            validate_link_click_target("invalid.md", dir.path().to_str().unwrap()).unwrap(),
            |p| { let _ = build_open_new_tab_payload(p, false)?; emitted.set(true); Ok(()) },
            |_| panic!("document error fell back to browser"),
            |_| panic!("document error fell back to OS"),
        );
        assert!(result.is_err());
        assert!(!emitted.get());
    }

    #[test]
    fn link_click_refuses_windows_launchers_and_unknown_attachments_without_dispatch() {
        use std::cell::Cell;
        let dir = TempDir::new().unwrap();
        for name in ["run.exe", "run.COM", "run.bat", "run.CmD", "setup.msi", "patch.msp",
            "screen.scr", "launch.pif", "panel.cpl", "page.hta", "run.ps1", "run.vbs",
            "run.vbe", "run.js", "run.jse", "run.wsf", "run.wsh", "config.reg",
            "setup.inf", "launch.appref-ms", "unknown.bin", "no-extension", "run.exe.",
            "run.exe ", "image.png:run.exe", "folder.pdf"] {
            if name == "folder.pdf" { std::fs::create_dir(dir.path().join(name)).unwrap(); }
            else if !cfg!(windows) || !name.contains(':') {
                std::fs::write(dir.path().join(name), b"inert fixture").unwrap();
            }
            let called = Cell::new(false);
            let result = validate_link_click_target(name, dir.path().to_str().unwrap()).and_then(|target|
                dispatch_link_click_with(target,
                    |_| { called.set(true); Ok(()) }, |_| { called.set(true); Ok(()) },
                    |_| { called.set(true); Ok(()) }));
            assert!(result.is_err(), "unsafe target admitted: {name}");
            assert!(!called.get(), "denied target dispatched: {name}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn link_click_refuses_windows_executable_aliases() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("run.exe"), b"inert fixture").unwrap();
        std::fs::write(dir.path().join("safe.png"), b"inert fixture").unwrap();
        std::os::unix::fs::symlink("run.exe", dir.path().join("alias.png")).unwrap();
        std::os::unix::fs::symlink("safe.png", dir.path().join("alias.cmd")).unwrap();
        for name in ["alias.png", "alias.cmd"] {
            assert!(validate_link_click_target(name, dir.path().to_str().unwrap()).is_err());
        }
    }

    #[test]
    fn link_click_refuses_bare_command() {
        let dir = TempDir::new().unwrap();
        for href in ["run.cmd.command", "Unsafe.app", "run.SCPT"] {
            let error = validate_link_click_target(href, dir.path().to_str().unwrap()).unwrap_err();
            assert!(error.contains("BLOCK_LINK_TARGET_DENIED"), "{error}");
            assert!(error.contains("shell-open extension"), "{error}");
        }
    }

    #[test]
    fn link_click_refuses_prefixed_command() {
        let dir = TempDir::new().unwrap();
        for href in ["./run.cmd.command", "./Unsafe.app"] {
            let error = validate_link_click_target(href, dir.path().to_str().unwrap()).unwrap_err();
            assert!(error.contains("BLOCK_LINK_TARGET_DENIED"), "{error}");
            assert!(error.contains("shell-open extension"), "{error}");
        }
    }

    #[test]
    fn link_click_opens_document_sibling() {
        let fenced_workspace = TempDir::new().unwrap();
        let document_dir = TempDir::new().unwrap();
        assert!(!document_dir.path().starts_with(fenced_workspace.path()));
        for name in ["sibling.md", "image.png"] {
            let sibling = document_dir.path().join(name);
            std::fs::write(&sibling, b"fixture").unwrap();
            for href in [name.to_string(), format!("./{name}"), sibling.to_string_lossy().into_owned()] {
                assert_eq!(
                    validate_link_click_target(&href, document_dir.path().to_str().unwrap()).unwrap(),
                    if is_markdown(name) {
                        LinkClickTarget::Markdown(sibling.canonicalize().unwrap().to_string_lossy().into_owned())
                    } else {
                        LinkClickTarget::Local(sibling.canonicalize().unwrap().to_string_lossy().into_owned())
                    }
                );
            }
        }
    }

    #[test]
    fn link_click_refuses_escape_from_document_dir() {
        let dir = TempDir::new().unwrap();
        let document_dir = dir.path().join("docs");
        std::fs::create_dir(&document_dir).unwrap();
        std::fs::write(dir.path().join("outside.md"), b"fixture").unwrap();
        for href in ["../outside.md".to_string(), dir.path().join("outside.md").to_string_lossy().into_owned()] {
            let error = validate_link_click_target(&href, document_dir.to_str().unwrap()).unwrap_err();
            assert!(error.contains("BLOCK_LINK_TARGET_DENIED"), "{error}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn link_click_refuses_symlink_to_executable() {
        let dir = TempDir::new().unwrap();
        let executable = dir.path().join("Unsafe.app");
        std::fs::create_dir(&executable).unwrap();
        std::os::unix::fs::symlink(&executable, dir.path().join("safe.md")).unwrap();
        let error = validate_link_click_target("safe.md", dir.path().to_str().unwrap()).unwrap_err();
        assert!(error.contains("BLOCK_LINK_TARGET_DENIED"), "{error}");
        assert!(error.contains("shell-open extension"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn link_click_canonical_document_directory() {
        let root = TempDir::new().unwrap();
        let actual = root.path().join("actual");
        std::fs::create_dir(&actual).unwrap();
        std::fs::write(actual.join("note.md"), b"fixture").unwrap();
        let alias = root.path().join("alias");
        std::os::unix::fs::symlink(&actual, &alias).unwrap();
        assert_eq!(validate_link_click_target("note.md", alias.to_str().unwrap()).unwrap(), LinkClickTarget::Markdown(actual.join("note.md").canonicalize().unwrap().to_string_lossy().into_owned()));
    }

    #[test]
    fn link_click_http_unchanged() {
        for href in ["http://example.invalid/a", "https://example.invalid/a?q=x#fragment"] {
            assert_eq!(validate_link_click_target(href, "/missing/document-directory").unwrap(), LinkClickTarget::Web(href.to_string()));
        }
    }

    #[cfg(unix)]
    #[test]
    fn link_click_absolute_directory_alias_preserves_fence() {
        let root = TempDir::new().unwrap();
        let actual = root.path().join("document");
        std::fs::create_dir(&actual).unwrap();
        let sibling = actual.join("note.md");
        std::fs::write(&sibling, b"fixture").unwrap();
        let alias = root.path().join("document-alias");
        std::os::unix::fs::symlink(&actual, &alias).unwrap();
        let expected = LinkClickTarget::Markdown(sibling.canonicalize().unwrap().to_string_lossy().into_owned());
        for href in [alias.join("note.md"), sibling.canonicalize().unwrap()] {
            assert_eq!(validate_link_click_target(href.to_str().unwrap(), alias.to_str().unwrap()).unwrap(), expected);
        }
        let outside = root.path().join("outside.md");
        std::fs::write(&outside, b"outside").unwrap();
        std::os::unix::fs::symlink(&outside, actual.join("escape.md")).unwrap();
        std::os::unix::fs::symlink(&sibling, actual.join("unsafe.command")).unwrap();
        for href in [alias.join("../outside.md"), alias.join("escape.md"), alias.join("unsafe.command")] {
            assert!(validate_link_click_target(href.to_str().unwrap(), alias.to_str().unwrap()).unwrap_err().contains("BLOCK_LINK_TARGET_DENIED"));
        }
    }

    fn fresh_prefs() -> (TempDir, PrefsState) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let prefs = PrefsState::from_path(path);
        (dir, prefs)
    }

    #[test]
    fn link_refusal_classifies_missing_refused_and_fences_reveal() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path().to_str().unwrap();
        std::fs::write(dir.path().join("page.html"), "x").unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        let canonical = std::fs::canonicalize(dir.path()).unwrap();
        assert!(validate_link_click_target("page.html", root).is_err(), "policy unchanged");
        let refused = classify_link_refusal("page.html", root);
        assert_eq!(refused, LinkRefusal { missing: false, reveal: Some(canonical.join("page.html").to_str().unwrap().to_string()) });
        assert_eq!(classify_link_refusal("sub", root).reveal.as_deref(), canonical.join("sub").to_str());
        assert!(classify_link_refusal("gone.html", root).missing);
        assert!(classify_link_refusal("gone.html", root).reveal.is_none());
        let outside = tempfile::TempDir::new().unwrap();
        std::fs::write(outside.path().join("o.html"), "x").unwrap();
        let abs = outside.path().join("o.html");
        let escaped = classify_link_refusal(abs.to_str().unwrap(), root);
        assert!(!escaped.missing && escaped.reveal.is_none());
        let up = classify_link_refusal(&format!("../{}/o.html", outside.path().file_name().unwrap().to_str().unwrap()), root);
        assert!(up.reveal.is_none());
        assert!(link_refusal_error("gone.html", root).starts_with("LINK_REFUSAL:{"));
        assert!(link_refusal_error("gone.html", root).contains("\"missing\""));
        assert!(link_refusal_error("x", "/no/such/dir").contains("\"refused\""));
    }

    #[test]
    fn link_refusal_missing_markdown_opens_no_tab() {
        let dir = tempfile::TempDir::new().unwrap();
        let root = dir.path().to_str().unwrap();
        std::fs::write(dir.path().join("here.md"), "# here").unwrap();
        let canonical = std::fs::canonicalize(dir.path()).unwrap();
        // An existing document still routes to a tab.
        assert_eq!(
            resolve_link_click_target("here.md", root).unwrap(),
            LinkClickTarget::Markdown(canonical.join("here.md").to_str().unwrap().to_string())
        );
        // A missing document, in the folder or below it, is "not found" and opens nothing.
        for href in ["gone.md", "sub/gone.markdown", "./Gone.MD"] {
            let error = resolve_link_click_target(href, root).unwrap_err();
            assert!(error.starts_with("LINK_REFUSAL:{"), "{href}: {error}");
            assert!(error.contains("\"missing\""), "{href}: {error}");
            assert!(error.contains("\"reveal\":null"), "{href}: {error}");
        }
        // Missing non-Markdown targets keep their existing reply.
        assert!(resolve_link_click_target("gone.html", root).unwrap_err().contains("\"missing\""));
        // Web links are untouched.
        assert_eq!(
            resolve_link_click_target("https://example.invalid/a.md", root).unwrap(),
            LinkClickTarget::Web("https://example.invalid/a.md".to_string())
        );
    }

    #[test]
    fn is_markdown_recognizes_common_extensions() {
        assert!(is_markdown("note.md"));
        assert!(is_markdown("MIXED.MD"));
        assert!(is_markdown("doc.markdown"));
        assert!(is_markdown("legacy.mdtxt"));
        assert!(is_markdown("readme.txt"));
        assert!(!is_markdown("image.png"));
        assert!(!is_markdown("README"));
        assert!(!is_markdown("script.sh"));
    }

    #[test]
    fn unwrap_first_arg_returns_none_for_bare_value() {
        let v = json!({ "pathname": "/x" });
        assert!(unwrap_first_arg(&v).is_none());
    }

    #[test]
    fn unwrap_first_arg_returns_first_array_element_for_wrapped() {
        let v = json!({ "args": [{ "k": 1 }, "second"] });
        let unwrapped = unwrap_first_arg(&v).unwrap();
        assert_eq!(unwrapped, json!({ "k": 1 }));
    }

    #[test]
    fn unwrap_first_arg_returns_none_when_args_is_not_array() {
        let v = json!({ "args": "not-an-array" });
        assert!(unwrap_first_arg(&v).is_none());
    }

    #[test]
    fn parse_open_file_args_handles_array_shape() {
        let v = json!(["/tmp/note.md", { "options": true }]);
        assert_eq!(parse_open_file_args(&v).as_deref(), Some("/tmp/note.md"));
    }

    #[test]
    fn parse_open_file_args_handles_pathname_object() {
        let v = json!({ "pathname": "/a/b.md" });
        assert_eq!(parse_open_file_args(&v).as_deref(), Some("/a/b.md"));
    }

    #[test]
    fn parse_open_file_args_handles_path_object() {
        let v = json!({ "path": "/c/d.md" });
        assert_eq!(parse_open_file_args(&v).as_deref(), Some("/c/d.md"));
    }

    #[test]
    fn parse_open_file_args_handles_double_wrap() {
        let v = json!({ "args": ["/e/f.md"] });
        assert_eq!(parse_open_file_args(&v).as_deref(), Some("/e/f.md"));
    }

    #[test]
    fn parse_open_file_args_handles_bare_string() {
        let v = json!("/g/h.md");
        assert_eq!(parse_open_file_args(&v).as_deref(), Some("/g/h.md"));
    }

    #[test]
    fn parse_open_file_args_returns_none_for_unknown_shape() {
        assert!(parse_open_file_args(&json!(null)).is_none());
        assert!(parse_open_file_args(&json!(42)).is_none());
        assert!(parse_open_file_args(&json!({})).is_none());
    }

    #[test]
    fn merge_user_preference_inner_writes_keys_skipping_migration_ns() {
        let (_dir, prefs) = fresh_prefs();
        let payload = json!({
            "theme": "dark",
            "fontSize": 14,
            crate::m005_prefs::KEY_MIGRATION_NS: { "schema_version": 99 },
        });
        let written = merge_user_preference_inner(&prefs, &payload).unwrap();
        // Only 2 of the 3 keys persisted — KEY_MIGRATION_NS is filtered.
        assert_eq!(written, 2);
        assert_eq!(prefs.get("theme").unwrap(), json!("dark"));
        assert_eq!(prefs.get("fontSize").unwrap(), json!(14));
        // Migration namespace stays untouched (None when no marker stamped).
        // Specifically: the planted bogus value did NOT get persisted.
        assert!(prefs
            .get(crate::m005_prefs::KEY_MIGRATION_NS)
            .map(|v| v != json!({ "schema_version": 99 }))
            .unwrap_or(true));
    }

    #[test]
    fn legacy_preference_merge_preserves_native_session_records_and_projection() {
        let (_dir, prefs) = fresh_prefs();
        let session_key = crate::m001_editor_sessions::SESSION_KEY;
        let committed = [
            (session_key, json!({ "version":1, "primary":"10", "records":[] })),
            ("lastSessionTabs", json!(["/fixture/saved.md"])),
            ("lastSessionActive", json!("/fixture/saved.md")),
            ("lastSessionFolders", json!(["/fixture"])),
            ("lastSessionFormats", json!([])),
        ];
        let mut payload = serde_json::Map::new();
        for (key, value) in &committed {
            prefs.set((*key).into(), value.clone()).unwrap();
            payload.insert((*key).into(), json!({ "replacement": true }));
        }
        payload.insert("fontSize".into(), json!(15));
        assert_eq!(merge_user_preference_inner(&prefs, &Value::Object(payload)), Some(1));
        for (key, expected) in committed {
            assert_eq!(prefs.get(key), Some(expected), "{key}");
        }
        assert_eq!(prefs.get("fontSize"), Some(json!(15)));
    }

    #[test]
    fn merge_user_preference_inner_unwraps_args_envelope() {
        let (_dir, prefs) = fresh_prefs();
        let payload = json!({ "args": [{ "k": "v" }] });
        let written = merge_user_preference_inner(&prefs, &payload).unwrap();
        assert_eq!(written, 1);
        assert_eq!(prefs.get("k").unwrap(), json!("v"));
    }

    #[test]
    fn merge_user_preference_inner_returns_none_for_non_object() {
        let (_dir, prefs) = fresh_prefs();
        assert!(merge_user_preference_inner(&prefs, &json!("not-an-object")).is_none());
        assert!(merge_user_preference_inner(&prefs, &json!([1, 2, 3])).is_none());
    }

    #[test]
    fn extract_view_state_handles_positional_array() {
        let v = json!([42, { "sidebarVisible": true, "tabBarVisible": false }]);
        let map = extract_view_state(&v).unwrap();
        assert_eq!(map.get("sidebarVisible"), Some(&json!(true)));
        assert_eq!(map.get("tabBarVisible"), Some(&json!(false)));
    }

    #[test]
    fn extract_view_state_handles_args_envelope() {
        let v = json!({ "args": [42, { "k": 1 }] });
        let map = extract_view_state(&v).unwrap();
        assert_eq!(map.get("k"), Some(&json!(1)));
    }

    #[test]
    fn extract_view_state_returns_none_when_view_state_missing() {
        assert!(extract_view_state(&json!([42])).is_none()); // arr len < 2
        assert!(extract_view_state(&json!({ "args": [42] })).is_none());
        assert!(extract_view_state(&json!("nope")).is_none());
        assert!(extract_view_state(&json!([42, "not-an-object"])).is_none());
    }

    #[test]
    fn persist_view_state_inner_writes_all_keys() {
        let (_dir, prefs) = fresh_prefs();
        let mut map = serde_json::Map::new();
        map.insert("showSideBar".to_string(), json!(true));
        map.insert("sourceCode".to_string(), json!(false));
        let written = persist_view_state_inner(&prefs, map);
        assert_eq!(written, 2);
        assert_eq!(prefs.get("showSideBar").unwrap(), json!(true));
        assert_eq!(prefs.get("sourceCode").unwrap(), json!(false));
    }

    fn listed_prefs(dir: &TempDir) -> crate::m005_prefs::PrefsState {
        let prefs = crate::m005_prefs::PrefsState::from_path(dir.path().join("preferences.json"));
        prefs.set("recentDocuments".into(), json!(["/docs/recent.md"])).unwrap();
        prefs.set("pinnedFiles".into(), json!(["/docs/pinned.md"])).unwrap();
        prefs
    }

    #[test]
    fn listed_open_source_is_parsed_from_both_payload_shapes() {
        for (source, expected) in [("recent", OpenSource::Recent), ("pinned", OpenSource::Pinned), ("history", OpenSource::Plain)] {
            assert_eq!(requested_open_source(&json!(["/docs/a.md", {"source": source}])), expected);
            assert_eq!(requested_open_source(&json!({"args": ["/docs/a.md", {"source": source}]})), expected);
        }
        assert_eq!(requested_open_source(&json!(["/docs/a.md", {}])), OpenSource::Plain);
        assert_eq!(requested_open_source(&json!({"pathname": "/docs/a.md"})), OpenSource::Plain);
    }

    #[test]
    fn verified_recent_open_reacquires_capability_in_a_non_primary_editor() {
        let dir = TempDir::new().unwrap();
        let prefs = listed_prefs(&dir);
        let listed = verify_listed_open(OpenSource::Recent, "/docs/recent.md", &prefs).unwrap();
        assert!(listed);
        assert!(may_reacquire_capability(false, listed, "editor-0a1b2c"));
        assert!(may_reacquire_capability(false, listed, "main"));
    }

    #[test]
    fn recent_source_outside_the_recent_list_is_denied() {
        let dir = TempDir::new().unwrap();
        let prefs = listed_prefs(&dir);
        for path in ["/docs/other.md", "/docs/pinned.md", "/docs/recent.md/", ""] {
            assert_eq!(verify_listed_open(OpenSource::Recent, path, &prefs).unwrap_err(), "MT_DOCUMENT_PATH_DENIED");
        }
        prefs.set("recentDocuments".into(), json!([])).unwrap();
        assert_eq!(verify_listed_open(OpenSource::Recent, "/docs/recent.md", &prefs).unwrap_err(), "MT_DOCUMENT_PATH_DENIED");
    }

    #[test]
    fn pinned_and_plain_opens_keep_their_capability_rules() {
        let dir = TempDir::new().unwrap();
        let prefs = listed_prefs(&dir);
        assert!(verify_listed_open(OpenSource::Pinned, "/docs/pinned.md", &prefs).unwrap());
        assert!(may_reacquire_capability(false, true, "editor-0a1b2c"));
        assert_eq!(verify_listed_open(OpenSource::Pinned, "/docs/recent.md", &prefs).unwrap_err(), "MT_DOCUMENT_PATH_DENIED");
        // A plain open is never verified: only trusted owners and the primary
        // editor keep the reacquire fallback.
        assert!(!verify_listed_open(OpenSource::Plain, "/docs/recent.md", &prefs).unwrap());
        assert!(!may_reacquire_capability(false, false, "editor-0a1b2c"));
        assert!(may_reacquire_capability(true, false, "editor-0a1b2c"));
        assert!(may_reacquire_capability(false, false, "main"));
    }

    #[test]
    fn persist_view_state_inner_rejects_pinned_files_and_unknown_keys() {
        let (_dir, prefs) = fresh_prefs();
        prefs.set("pinnedFiles".into(), json!(["/keep.md"])).unwrap();
        let mut map = serde_json::Map::new();
        map.insert("pinnedFiles".to_string(), json!(["/evil.md"]));
        map.insert("unknownKey".to_string(), json!(1));
        map.insert("focus".to_string(), json!(true));
        let written = persist_view_state_inner(&prefs, map);
        assert_eq!(written, 1);
        assert_eq!(prefs.get("pinnedFiles").unwrap(), json!(["/keep.md"]));
        assert!(prefs.get("unknownKey").is_none());
        assert_eq!(prefs.get("focus").unwrap(), json!(true));
    }

    #[test]
    fn walk_and_emit_inner_emits_files_and_dirs_skipping_dotfiles() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("a.md"), "x").unwrap();
        std::fs::write(dir.path().join(".hidden.md"), "y").unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::fs::write(dir.path().join("sub").join("nested.md"), "z").unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git").join("HEAD"), "ref").unwrap();

        let mut events: Vec<Value> = Vec::new();
        walk_and_emit_inner(dir.path(), || true, |payload| events.push(payload)).unwrap();

        let kinds: Vec<&str> = events
            .iter()
            .map(|e| e.get("type").and_then(|v| v.as_str()).unwrap_or(""))
            .collect();
        assert!(kinds.contains(&"add"));
        assert!(kinds.contains(&"addDir"));

        // No dotfile or .git entries.
        for e in &events {
            let name = e
                .pointer("/change/name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            assert!(
                !name.starts_with('.'),
                "dotfile '{name}' must be skipped, got event {e}"
            );
        }

        // a.md emitted as a markdown file.
        let a_md_event = events
            .iter()
            .find(|e| e.pointer("/change/name").and_then(|v| v.as_str()) == Some("a.md"))
            .expect("a.md event missing");
        assert_eq!(a_md_event.pointer("/change/isMarkdown"), Some(&json!(true)));
        assert_eq!(a_md_event.pointer("/change/isFile"), Some(&json!(true)));

        // Nested file picked up via stack walk (recursion).
        assert!(events
            .iter()
            .any(|e| e.pointer("/change/name").and_then(|v| v.as_str()) == Some("nested.md")));
    }

    #[test]
    fn retiring_a_project_walk_stops_before_the_next_sidebar_entry() {
        use std::cell::Cell;

        let dir = TempDir::new().unwrap();
        for name in ["first.md", "next.md", "last.md"] {
            std::fs::write(dir.path().join(name), "fixture").unwrap();
        }

        let active = Cell::new(false);
        walk_and_emit_inner(dir.path(), || active.get(), |_| {
            panic!("a retired walk must not publish sidebar entries");
        }).unwrap();

        active.set(true);
        let mut first_run = Vec::new();
        walk_and_emit_inner(dir.path(), || active.get(), |event| {
            first_run.push(event);
            active.set(false);
        }).unwrap();
        assert_eq!(first_run.len(), 1);

        let mut replacement = Vec::new();
        walk_and_emit_inner(dir.path(), || true, |event| replacement.push(event)).unwrap();
        assert_eq!(replacement.len(), 3);
        assert!(replacement.contains(&first_run[0]));
    }

    #[tokio::test]
    async fn mt_close_project_root_unwatches_nothing_when_registry_empty() {
        // C-2: the command is a real unwatch now. With no watchers
        // registered it must stay Ok + remove nothing (idempotent core).
        let owner = crate::m001_editor_windows::EditorWindows::default().register_primary().unwrap();
        let watches = crate::m013b::WatchRegistry::default();
        assert_eq!(watches.remove_by_path(&owner, std::path::Path::new("/some/path")), 0);
        assert_eq!(watches.remove_by_path(&owner, std::path::Path::new("")), 0);
    }

    #[tokio::test]
    async fn mt_close_window_confirm_is_a_no_op_sink() {
        // Phase-B4 step-3 uses this purely as a v1-IPC-compat sink; the
        // dialog runs renderer-side. Returns Ok unconditionally.
        crate::m001_save_close::mt_close_window_confirm(vec![])
            .await
            .unwrap();
        crate::m001_save_close::mt_close_window_confirm(vec![serde_json::json!({"k":"v"})])
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn mt_request_window_content_size_is_a_no_op_stub() {
        mt_request_window_content_size(serde_json::json!([800, 600])).await.unwrap();
    }

    #[test]
    fn build_open_new_tab_payload_constructs_imarkdowndocumentraw() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("note.md");
        std::fs::write(&target, "# Heading\n\ncontent").unwrap();
        let payload = build_open_new_tab_payload(target.to_str().unwrap(), false).unwrap();
        assert_eq!(payload["markdown"], json!("# Heading\n\ncontent"));
        assert_eq!(payload["filename"], json!("note.md"));
        assert_eq!(payload["pathname"], json!(target.to_str().unwrap()));
        assert_eq!(payload["encoding"]["encoding"], json!("utf8"));
        assert_eq!(payload["encoding"]["isBom"], json!(false));
        assert_eq!(payload["lineEnding"], json!("lf"));
        assert_eq!(payload["isMixedLineEndings"], json!(false));
        assert_eq!(payload["previewMode"], json!(false));
    }

    #[test]
    fn build_open_new_tab_payload_carries_preview_mode_true() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("note.md");
        std::fs::write(&target, "x").unwrap();
        let payload = build_open_new_tab_payload(target.to_str().unwrap(), true).unwrap();
        assert_eq!(payload["previewMode"], json!(true));
    }

    #[test]
    fn build_open_new_tab_payload_propagates_read_errors() {
        let err = build_open_new_tab_payload("/nonexistent-1234567890.md", false).unwrap_err();
        assert!(!err.is_empty());
    }

    #[test]
    fn build_open_new_tab_payload_falls_back_to_pathname_when_no_filename() {
        // Edge: a path with no file_name (e.g. "/") would normally
        // fall back to the pathname itself for the filename field.
        // We can't construct such a path that ALSO reads successfully
        // — so this test just verifies the unwrap_or path doesn't panic
        // on a normal nested case.
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("nested").join("a.md");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, "x").unwrap();
        let payload = build_open_new_tab_payload(target.to_str().unwrap(), false).unwrap();
        assert_eq!(payload["filename"], json!("a.md"));
    }

    #[test]
    fn walk_and_emit_inner_ignores_unreadable_subdirs() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join("ok.md"), "x").unwrap();
        // Removing the dir between read_dir invocations is the realistic
        // failure mode; here we just verify the happy path (perm-denied
        // subdir is platform-specific to test cleanly). Empty assertion
        // confirms no panic on basic walk.
        let mut count = 0;
        walk_and_emit_inner(dir.path(), || true, |_| count += 1).unwrap();
        assert!(count >= 1);
    }
    #[test]
    fn restored_open_options_are_validated_and_copy_only_policy_intent() {
        let choice = json!({"format":{"encoding":"utf16le","isBom":true,"lineEnding":"crlf","finalNewline":3},"dirty":true,"markdown":"do not relay"});
        for args in [json!(["/a.md",{"restoredFormat":choice}]), json!({"pathname":"/a.md","options":{"restoredFormat":choice}}), json!({"args":["/a.md",{"restoredFormat":choice}]})] {
            let parsed = parse_restored_open_format(&args).unwrap().unwrap();
            assert_eq!(parsed["format"]["encoding"],"utf16le"); assert_eq!(parsed["dirty"],true);
            assert!(parsed.get("markdown").is_none());
        }
        assert_eq!(parse_restored_open_format(&json!(["/a.md",{}])).unwrap(),None);
        for invalid in [json!({}),json!({"format":choice["format"],"dirty":1}),json!({"format":{"encoding":"utf32be","isBom":false,"lineEnding":"lf","finalNewline":3},"dirty":false})] {
            assert!(parse_restored_open_format(&json!(["/a.md",{"restoredFormat":invalid}])).is_err());
        }
    }

    #[test]
    fn open_payload_uses_detected_bom_and_eol_instead_of_fixed_utf8_lf() {
        let dir = TempDir::new().unwrap();
        for (name,bytes,encoding,eol,mixed,text) in [
            ("utf8.md",vec![0xef,0xbb,0xbf,0x41,0x0d,0x0a],"utf8","crlf",false,"A\r\n"),
            ("le.md",vec![0xff,0xfe,0x41,0,0x0a,0],"utf16le","lf",false,"A\n"),
            ("be.md",vec![0xfe,0xff,0,0x41,0,0x0a],"utf16be","lf",false,"A\n"),
            ("mixed.md",b"A\r\nB\n".to_vec(),"utf8","mixed",true,"A\r\nB\n")
        ] {
            let path=dir.path().join(name);std::fs::write(&path,&bytes).unwrap();
            let payload=build_open_new_tab_payload(path.to_str().unwrap(),false).unwrap();
            assert_eq!(payload["encoding"]["encoding"],json!(encoding));
            assert_eq!(payload["encoding"]["isBom"],json!(name!="mixed.md"));
            assert_eq!(payload["lineEnding"],json!(eol));assert_eq!(payload["isMixedLineEndings"],json!(mixed));
            assert_eq!(payload["markdown"],json!(text));assert_eq!(payload["trimTrailingNewline"],json!(3));
            assert_eq!(std::fs::read(&path).unwrap(),bytes);
        }
    }
    #[test]
    fn open_payload_detects_legacy_non_utf_fixture() {
        let dir=TempDir::new().unwrap();let path=dir.path().join("cp1251.md");
        let bytes: &[u8]=&[0x23, 0x20, 0xcf, 0xf0, 0xee, 0xe2, 0xe5, 0xf0, 0xea, 0xe0, 0x20, 0xea, 0xee, 0xe4, 0xe8, 0xf0, 0xee, 0xe2, 0xea, 0xe8, 0xa, 0xa, 0xdd, 0xf2, 0xee, 0x20, 0xee, 0xe1, 0xfb, 0xf7, 0xed, 0xfb, 0xe9, 0x20, 0xf0, 0xf3, 0xf1, 0xf1, 0xea, 0xe8, 0xe9, 0x20, 0xf2, 0xe5, 0xea, 0xf1, 0xf2, 0x20, 0xe4, 0xeb, 0xff, 0x20, 0xef, 0xf0, 0xee, 0xe2, 0xe5, 0xf0, 0xea, 0xe8, 0x20, 0xee, 0xf2, 0xea, 0xf0, 0xfb, 0xf2, 0xe8, 0xff, 0x20, 0xe8, 0x20, 0xef, 0xee, 0xe2, 0xf2, 0xee, 0xf0, 0xed, 0xee, 0xe3, 0xee, 0x20, 0xf1, 0xee, 0xf5, 0xf0, 0xe0, 0xed, 0xe5, 0xed, 0xe8, 0xff, 0x20, 0xe4, 0xee, 0xea, 0xf3, 0xec, 0xe5, 0xed, 0xf2, 0xe0, 0x2e, 0x20, 0xcf, 0xee, 0xf1, 0xeb, 0xe5, 0xe4, 0xed, 0xe8, 0xe5, 0x20, 0xe8, 0xe7, 0xec, 0xe5, 0xed, 0xe5, 0xed, 0xe8, 0xff, 0x20, 0xe4, 0xee, 0xeb, 0xe6, 0xed, 0xfb, 0x20, 0xee, 0xf1, 0xf2, 0xe0, 0xf2, 0xfc, 0xf1, 0xff, 0x20, 0xed, 0xe0, 0x20, 0xe4, 0xe8, 0xf1, 0xea, 0xe5, 0x20, 0xe2, 0x20, 0xe2, 0xfb, 0xe1, 0xf0, 0xe0, 0xed, 0xed, 0xee, 0xe9, 0x20, 0xea, 0xee, 0xe4, 0xe8, 0xf0, 0xee, 0xe2, 0xea, 0xe5, 0x2e, 0xa, 0xa, 0xd1, 0xee, 0xf5, 0xf0, 0xe0, 0xed, 0xed, 0xee, 0xf1, 0xf2, 0xfc, 0x20, 0xf2, 0xe5, 0xea, 0xf1, 0xf2, 0xe0, 0x20, 0xe2, 0xe0, 0xe6, 0xed, 0xe5, 0xe5, 0x20, 0xeb, 0xfe, 0xe1, 0xee, 0xe3, 0xee, 0x20, 0xe8, 0xed, 0xe4, 0xe8, 0xea, 0xe0, 0xf2, 0xee, 0xf0, 0xe0, 0x20, 0xf1, 0xee, 0xf1, 0xf2, 0xee, 0xff, 0xed, 0xe8, 0xff, 0x2e, 0xa];std::fs::write(&path,bytes).unwrap();
        let payload=build_open_new_tab_payload(path.to_str().unwrap(),false).unwrap();
        assert_eq!(payload["encoding"]["encoding"],json!("cp1251"));
        assert_eq!(payload["encoding"]["isBom"],json!(false));assert_eq!(payload["markdown"],json!("# \u{041f}\u{0440}\u{043e}\u{0432}\u{0435}\u{0440}\u{043a}\u{0430} \u{043a}\u{043e}\u{0434}\u{0438}\u{0440}\u{043e}\u{0432}\u{043a}\u{0438}\n\n\u{042d}\u{0442}\u{043e} \u{043e}\u{0431}\u{044b}\u{0447}\u{043d}\u{044b}\u{0439} \u{0440}\u{0443}\u{0441}\u{0441}\u{043a}\u{0438}\u{0439} \u{0442}\u{0435}\u{043a}\u{0441}\u{0442} \u{0434}\u{043b}\u{044f} \u{043f}\u{0440}\u{043e}\u{0432}\u{0435}\u{0440}\u{043a}\u{0438} \u{043e}\u{0442}\u{043a}\u{0440}\u{044b}\u{0442}\u{0438}\u{044f} \u{0438} \u{043f}\u{043e}\u{0432}\u{0442}\u{043e}\u{0440}\u{043d}\u{043e}\u{0433}\u{043e} \u{0441}\u{043e}\u{0445}\u{0440}\u{0430}\u{043d}\u{0435}\u{043d}\u{0438}\u{044f} \u{0434}\u{043e}\u{043a}\u{0443}\u{043c}\u{0435}\u{043d}\u{0442}\u{0430}. \u{041f}\u{043e}\u{0441}\u{043b}\u{0435}\u{0434}\u{043d}\u{0438}\u{0435} \u{0438}\u{0437}\u{043c}\u{0435}\u{043d}\u{0435}\u{043d}\u{0438}\u{044f} \u{0434}\u{043e}\u{043b}\u{0436}\u{043d}\u{044b} \u{043e}\u{0441}\u{0442}\u{0430}\u{0442}\u{044c}\u{0441}\u{044f} \u{043d}\u{0430} \u{0434}\u{0438}\u{0441}\u{043a}\u{0435} \u{0432} \u{0432}\u{044b}\u{0431}\u{0440}\u{0430}\u{043d}\u{043d}\u{043e}\u{0439} \u{043a}\u{043e}\u{0434}\u{0438}\u{0440}\u{043e}\u{0432}\u{043a}\u{0435}.\n\n\u{0421}\u{043e}\u{0445}\u{0440}\u{0430}\u{043d}\u{043d}\u{043e}\u{0441}\u{0442}\u{044c} \u{0442}\u{0435}\u{043a}\u{0441}\u{0442}\u{0430} \u{0432}\u{0430}\u{0436}\u{043d}\u{0435}\u{0435} \u{043b}\u{044e}\u{0431}\u{043e}\u{0433}\u{043e} \u{0438}\u{043d}\u{0434}\u{0438}\u{043a}\u{0430}\u{0442}\u{043e}\u{0440}\u{0430} \u{0441}\u{043e}\u{0441}\u{0442}\u{043e}\u{044f}\u{043d}\u{0438}\u{044f}.\n"));
    }
    #[test]
    fn open_payload_refuses_lossy_unsupported_nonregular_and_oversize_sources() {
        let dir=TempDir::new().unwrap();
        for bytes in [vec![0xef,0xbb,0xbf,0xff],vec![0xff,0xfe,0,0,0x41,0,0,0]] {
            let path=dir.path().join("refused.md");std::fs::write(&path,&bytes).unwrap();
            assert!(build_open_new_tab_payload(path.to_str().unwrap(),false).is_err());
            assert_eq!(std::fs::read(path).unwrap(),bytes);
        }
        assert!(build_open_new_tab_payload(dir.path().to_str().unwrap(),false).is_err());
        let path=dir.path().join("oversize.md");let file=std::fs::File::create(&path).unwrap();
        file.set_len(crate::m013b::fs::MAX_READ_BYTES+1).unwrap();drop(file);
        assert!(build_open_new_tab_payload(path.to_str().unwrap(),false).is_err());
    }

}

// START_BLOCK_SETTINGS_TITLEBAR
/// C-51 T-008: transparent title bar + NSFullSizeContentViewWindowMask on
/// the Settings window (macOS only). MUST run on the main thread. Log anchor
/// [v1_compat][settings][BLOCK_SETTINGS_TITLEBAR].
#[cfg(target_os = "macos")]
fn settings_transparent_titlebar(win: &tauri::WebviewWindow) {
    use cocoa::base::id;
    use objc::{msg_send, sel, sel_impl};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    const FULL_SIZE_CONTENT_VIEW: u64 = 1 << 15;
    let Ok(wh) = win.window_handle() else {
        safe_eprintln!("[v1_compat][settings][BLOCK_SETTINGS_TITLEBAR] no window handle");
        return;
    };
    if let RawWindowHandle::AppKit(appkit) = wh.as_raw() {
        unsafe {
            let ns_view: id = appkit.ns_view.as_ptr() as id;
            let ns_win: id = msg_send![ns_view, window];
            let mask: u64 = msg_send![ns_win, styleMask];
            let _: () = msg_send![ns_win, setStyleMask: mask | FULL_SIZE_CONTENT_VIEW];
            let _: () = msg_send![ns_win, setTitlebarAppearsTransparent: cocoa::base::YES];
        }
        safe_eprintln!("[v1_compat][settings][BLOCK_SETTINGS_TITLEBAR] transparent");
    }
}
// END_BLOCK_SETTINGS_TITLEBAR

