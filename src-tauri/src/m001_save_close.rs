// FILE: src-tauri/src/m001_save_close.rs
// START_MODULE_CONTRACT
//   PURPOSE: M-001 correlated save-only bridge and guarded native window lifecycle.
//   SCOPE: AppKit system Quit enters the native editor approval transaction.
//          Native destination selection is separate from writing; complete snapshot
//          requests echo lifetime/revision/source ownership and reject a destination
//          owned by another live document before sandboxed disk writes. Renderer
//          coordination alone authorizes logical close; legacy batch close rejects.
//          Deprecated one-shot saves remain save-only compatibility endpoints.
//   DEPENDS: m001_lifecycle, m001_editor_windows, m001_editor_sessions,
//            m005_prefs, m_v1_compat, m013b::fs, m013b::error,
//            m013b::state::SecurityCtx, m014_encoding, m010_security,
//            m047_bookmarks and the native dialog plugin.
//   LINKS: .grace/graph/runtime.xml M-001; V-M-001;
//          C-SAVE-CLOSE-DATA-SAFETY T-002/T-003;
//          .grace/changes/active/C-SEC-SAVE-HANDLE.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   MainCloseSm - Managed native close-state machine.
//   SavedTabState - Deprecated save-only result shape.
//   mt_response_file_save - Deprecated one-shot save compatibility command.
//   mt_response_file_save_as - Deprecated picker-plus-save compatibility command.
//   save_to_path_inner - Sandboxed save-only primitive and legacy result formatter.
//   SaveTargetRequest - Native picker request with request/lifetime identity.
//   SaveTargetReply - Selected path correlated to its picker request.
//   OwnedDocumentPath - Another live lifetime and its protected destination.
//   DocumentWriteRequest - Immutable text/format/revision/source/destination write request.
//   DocumentWriteReply - Acknowledged write identity, format and resulting filename.
//   mt_document_choose_save_target - Select a native path without capturing document text.
//   write_document_snapshot_inner - Validate ownership collisions and write exact snapshot text and format.
//   document_write_token - map a failed document write to a stable renderer token.
//   mt_document_write_snapshot - Validate native editor access and reserve the target through disk write.
//   mt_close_window - Destroy the caller window after renderer close approval.
//   save_and_close_inner - Test-only historical batch behavior; no runtime authority.
//   mt_save_and_close_tabs - Reject the unsafe legacy batch-close route.
//   mt_close_window_confirm - Retain the legacy confirmation sink.
//   advance_close_state_machine - Advance native lifecycle after a confirmed close.
//   wire_close_handler - Intercept native close requests for renderer approval.
//   request_window_close - Deliver a correlated close request to the owning editor.
//   mt_cancel_window_close - Release a cancelled or blocked close request.
//   AppQuit - Coordinate one app Quit across the exact live editor set.
//   AppQuit::is_active - Report preparation or finalization before starting another close.
//   AppQuit::editor_destroyed - Abort reversible Quit when a participating editor disappears.
//   AppQuit::defer_external_open - Cancel reversible Quit and retain accepted external input for later delivery.
//   install_macos_quit_handler - Route system-level AppKit Quit through the existing transaction.
//   run_application_quit - Reserve Quit immediately and return its asynchronous approval and commit work.
//   mt_respond_editor_quit - Accept the private request from one current participant.
//   AppQuit::defer_window_launch - Retain an explicit CLI window batch while cancelling Quit; refuse it after the commit.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - C-FS-SAVE-FAILURE-GUIDANCE T-001: classified write failures reach the renderer as distinct tokens; unclassified
//     failures keep MT_DOCUMENT_WRITE_FAILED.
//   - C-FS-SAVE-FAILURE-GUIDANCE T-001: classified write failures reach the renderer as distinct tokens; unclassified
//     failures keep MT_DOCUMENT_WRITE_FAILED.
//   - C-EDITOR-MULTIWINDOW-REBASED review round 3 (B5): a CLI window request after the irreversible Quit commit
//     returns MT_APP_QUITTING instead of a success that opens nothing.
//   - C-EDITOR-MULTIWINDOW-REBASED review round 3: AppKit termination answers NSTerminateLater and the settled Quit
//     transaction replies, so restart, shut down and log out continue after the save prompt; refused document
//     writes are logged and incompatible destinations keep their own code.
//   - C-EDITOR-MULTIWINDOW T-003: save a newly chosen pathname only through an exclusive file open.
//   - C-EDITOR-MULTIWINDOW T-005: show a native notice when startup prevents Close or Quit.
//   - C-EDITOR-MULTIWINDOW T-004/T-005: carry only native-authorized paths into the final session.
//   - C-EDITOR-MULTIWINDOW T-005: return focus to the owner of an active Close when Quit is blocked.
//   - C-EDITOR-MULTIWINDOW T-005: intercept AppKit Quit before any editor can be destroyed.
//   - C-EDITOR-MULTIWINDOW T-003: parent Save As to the requesting editor and bind the chosen path to its request.
//   - 2026-11-21 C-SEC-SAVE-HANDLE: save and snapshot routes proven to refuse
//     planted race-window mutations through the hardened M-002 writer
//     (save_race_leaf_planted_refused, snapshot_race_leaf_planted_refused);
//     the write funnels and the early ownership fence stay pinned unchanged.
//   - 2026-11-11 C-METADATA-SAVE-SAFETY: required format echo and complete
//     pre-write encoding validation before the shared sandboxed byte writer.
//   - 2026-11-10 C-SAVE-CLOSE-DATA-SAFETY: correlated snapshot writes,
//     separate picker, canonical owned-path collision fence and rejected legacy close.
//   - 2026-05-08 B4-pre-alpha-step-3: initial save/close bridge.
// END_CHANGE_SUMMARY

use crate::m001_editor_windows::{EditorTarget, EditorWindows, QuitAdmissionBlock, WindowCloseAction};
use crate::m001_lifecycle::{CloseState, CloseStateMachine};
use crate::m013b::state::{GrantKind, SecurityCtx};
use std::path::Path;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State, WebviewWindow};

/// Process-global Mutex around the main window's CloseStateMachine.
/// Wrapped so Tauri's `manage()` accepts it as a managed-state type.
/// Multiple windows would need a registry indexed by label; alpha is
/// single-window so a single SM suffices.
pub struct MainCloseSm(pub Mutex<CloseStateMachine>);

impl Default for MainCloseSm {
    fn default() -> Self {
        Self(Mutex::new(CloseStateMachine::default()))
    }
}

// ─────────────────────────────────────────────────────────────────────
// START_BLOCK save_commands
// PURPOSE:    Bridge v1.2.3 mt::response-file-save IPC pattern to the
//             Tauri-side M-002 fs_write. Renderer calls this for both
//             ordinary Save and the Save-and-close branch (separate
//             command below). Errors come back as mt::tab-save-failure
//             events; success as mt::tab-saved.
// ─────────────────────────────────────────────────────────────────────

/// Outcome of a successful save. Returned from invoke so the renderer
/// can update the tab state directly without listening for separate
/// `mt::tab-saved` / `mt::set-pathname` events. Path B-clean W2a
/// canonical save flow.
#[derive(serde::Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SavedTabState {
    pub id: String,
    pub pathname: String,
    pub filename: String,
    pub is_saved: bool,
}

/// Path B-clean W2a: canonical save command. Returns
/// `Some(SavedTabState)` on successful write, `None` on user-cancel
/// of the save-as picker. Errors propagate as `Err(String)`.
///
/// SEMANTICS:
///   - if `pathname` is `Some(p)` and non-empty: write to p
///   - if `pathname` is `None` or empty string: open save dialog,
///     seeded with `filename` + `default_path`. On chosen path,
///     write + return new pathname. On cancel, return None.
///
/// Replaces the old positional-args version that emitted
/// `mt::tab-saved` + `mt::set-pathname` events. Listeners for those
/// events are kept ALIVE for batch-save flows (mt_save_and_close_tabs)
/// but no longer required for single-tab save.
#[tauri::command]
pub async fn mt_response_file_save(
    id: String,
    filename: String,
    pathname: Option<String>,
    markdown: String,
    #[allow(non_snake_case)] defaultPath: Option<String>,
    window: WebviewWindow,
    sec: State<'_, SecurityCtx>,
    editors: State<'_, EditorWindows>,
) -> Result<Option<SavedTabState>, String> {
    let editor = editors.ready_target(window.label()).ok_or("MT_EDITOR_UNAVAILABLE")?;
    let default_path = defaultPath.unwrap_or_default();
    let pathname = pathname.unwrap_or_default();

    let (target_path, was_picked) = if pathname.is_empty() {
        match pick_save_path(window.app_handle(), &window, &filename, &default_path).await {
            Some(p) => (p, true),
            None => {
                safe_eprintln!("[m001][save_close][BLOCK_SAVE_AS_CANCELLED id={id}]");
                return Ok(None);
            }
        }
    } else {
        (pathname, false)
    };

    save_to_owned_path(&editors, &sec, &editor, &id, &target_path, &markdown, was_picked)
}

/// Path B-clean W2a: forces a new save-as picker regardless of
/// existing pathname. Same return shape as mt_response_file_save.
#[tauri::command]
pub async fn mt_response_file_save_as(
    id: String,
    filename: String,
    markdown: String,
    #[allow(non_snake_case)] defaultPath: Option<String>,
    window: WebviewWindow,
    sec: State<'_, SecurityCtx>,
    editors: State<'_, EditorWindows>,
) -> Result<Option<SavedTabState>, String> {
    let editor = editors.ready_target(window.label()).ok_or("MT_EDITOR_UNAVAILABLE")?;
    let default_path = defaultPath.unwrap_or_default();
    let target_path = match pick_save_path(window.app_handle(), &window, &filename, &default_path).await {
        Some(p) => p,
        None => {
            safe_eprintln!("[m001][save_close][BLOCK_SAVE_AS_CANCELLED id={id}]");
            return Ok(None);
        }
    };

    save_to_owned_path(&editors, &sec, &editor, &id, &target_path, &markdown, true)
}

async fn pick_save_path(
    app: &AppHandle,
    parent: &WebviewWindow,
    default_filename: &str,
    default_dir: &str,
) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let fname = if default_filename.is_empty() {
        "Untitled.md".to_string()
    } else {
        default_filename.to_string()
    };
    // Plugin's save_file() is callback-based + main-thread-safe; bridge
    // to async via a oneshot. rfd::save_file panics with "unexpected
    // NULL from NSSavePanel" when called from non-main thread (which
    // is where Tauri async commands run) — this plugin handles the
    // dispatch internally.
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<tauri_plugin_dialog::FilePath>>();
    let mut builder = app
        .dialog()
        .file()
        .set_title("Save File")
        .set_file_name(fname);
    builder = builder
        .add_filter(
            "Markdown",
            &["md", "markdown", "mdown", "mkd", "mkdn", "mdtxt"],
        )
        .add_filter("Text", &["txt", "text"])
        .add_filter("All Files", &["*"]);
    if !default_dir.is_empty() {
        builder = builder.set_directory(default_dir);
    }
    builder = builder.set_parent(parent);
    builder.save_file(move |result| {
        let _ = tx.send(result);
    });
    let chosen = rx.await.ok().flatten()?;
    // FilePath has Display; convert to String. file_path() returns the
    // PathBuf when on a real filesystem (vs a content URI on Android).
    let path_str = chosen.into_path().ok()?.to_string_lossy().to_string();
    safe_eprintln!("[m001][save_close][BLOCK_SAVE_AS_PICKED path={path_str}]");
    Some(path_str)
}

/// Path B-clean W2a: returns SavedTabState directly (folds tab-saved
/// + set-pathname events into the invoke return). Single-window
/// save flow no longer needs to listen for those events. Multi-tab
/// batch save (mt_save_and_close_tabs) still emits them so the
/// renderer can update tabs as each completes.
fn save_to_owned_path(
    editors: &EditorWindows,
    security: &SecurityCtx,
    editor: &EditorTarget,
    id: &str,
    target_path: &str,
    markdown: &str,
    was_picked: bool,
) -> Result<Option<SavedTabState>, String> {
    let bookmark = crate::m047_bookmarks::ensure_access(target_path);
    let target = resolve_snapshot_path(bookmark.as_str())?;
    let create_new = was_picked && !target.try_exists().unwrap_or(false);
    let access = security.authorize(editor, &target, "mt::response-file-save");
    let legacy_fence;
    let fence = match access.as_ref() {
        Ok(access) => access.fence(),
        Err(_) if was_picked => &target,
        Err(_) if editor.label() == "main" => {
            legacy_fence = security.sandbox();
            &legacy_fence
        }
        Err(error) => return Err(error.code.clone()),
    };
    let source = (!was_picked).then_some(target.as_path());
    let _reservation = editors.reserve_save_target(editor, source, &target)?;
    let canonical = target.to_str().ok_or("MT_DOCUMENT_INVALID_PATH")?;
    let mut saved = save_to_path_with_mode(fence, id, canonical, markdown, was_picked, create_new)?;
    if let Some(result) = &mut saved {
        result.pathname = target_path.into();
        result.filename = Path::new(target_path).file_name().and_then(|name| name.to_str()).unwrap_or("").into();
        if was_picked && access.is_err() {
            let _ = security.grant(editor, &target, GrantKind::File, None);
        }
    }
    Ok(saved)
}

/// Pure-logic save: writes via fs_write_inner, formats SavedTabState on
/// success, and produces the same error text the renderer expects.
/// Extracted so unit tests can exercise the save flow without an
/// AppHandle / Tauri runtime.
#[cfg(test)]
pub(crate) fn save_to_path_inner(
    sandbox: &Path,
    id: &str,
    target_path: &str,
    markdown: &str,
    was_picked: bool,
) -> Result<Option<SavedTabState>, String> {
    save_to_path_with_mode(sandbox, id, target_path, markdown, was_picked, false)
}

fn save_to_path_with_mode(
    sandbox: &Path,
    id: &str,
    target_path: &str,
    markdown: &str,
    was_picked: bool,
    create_new: bool,
) -> Result<Option<SavedTabState>, String> {
    // The only mutation of this snapshot is M-002's atomic publication.
    match crate::m013b::fs::write_document_bytes(target_path, markdown.as_bytes(), sandbox, create_new) {
        Ok(()) => {
            safe_eprintln!("[m001][save_close][BLOCK_FILE_SAVED id={id} path={target_path} was_picked={was_picked}]");
            let filename = std::path::Path::new(target_path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            Ok(Some(SavedTabState {
                id: id.to_string(),
                pathname: target_path.to_string(),
                filename,
                is_saved: true,
            }))
        }
        Err(e) => {
            let msg = format!("{e:?}");
            safe_eprintln!(
                "[m001][save_close][BLOCK_FILE_SAVE_FAILED id={id} path={target_path} reason={msg}]"
            );
            Err(msg)
        }
    }
}

// START_BLOCK_CORRELATED_DOCUMENT_SAVE
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveTargetRequest {
    pub request_id: String,
    pub document_token: String,
    pub filename: String,
    pub default_path: Option<String>,
}
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveTargetReply {
    pub request_id: String,
    pub document_token: String,
    pub pathname: String,
}
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnedDocumentPath {
    pub document_token: String,
    pub pathname: String,
}
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentWriteRequest {
    pub request_id: String,
    pub document_token: String,
    pub id: String,
    pub revision: u64,
    pub source_path: String,
    pub target_path: String,
    pub markdown: String,
    pub format: crate::m014_encoding::DocumentFormat,
    pub owned_paths: Vec<OwnedDocumentPath>,
    #[serde(default)]
    pub native_open_ticket: Option<String>,
}
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentWriteReply {
    pub request_id: String,
    pub document_token: String,
    pub id: String,
    pub revision: u64,
    pub source_path: String,
    pub pathname: String,
    pub filename: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open_ticket: Option<String>,
    pub format: crate::m014_encoding::DocumentFormat,
}

#[tauri::command]
pub async fn mt_document_choose_save_target(
    request: SaveTargetRequest,
    window: WebviewWindow,
    editors: State<'_, EditorWindows>,
) -> Result<Option<SaveTargetReply>, String> {
    if request.request_id.is_empty() || request.document_token.is_empty() {
        return Err("MT_DOCUMENT_INVALID_OWNER".into());
    }
    let editor = editors.ready_target(window.label()).ok_or("MT_EDITOR_UNAVAILABLE")?;
    if !editors.begin_save_picker(&editor, &request.document_token, &request.request_id) {
        return Err("MT_EDITOR_UNAVAILABLE".into());
    }
    let chosen = pick_save_path(
        window.app_handle(), &window, &request.filename,
        request.default_path.as_deref().unwrap_or(""),
    ).await;
    let canonical = chosen.as_deref().map(resolve_snapshot_path).transpose();
    let recorded = editors.settle_save_picker(
        &editor, &request.document_token, &request.request_id,
        canonical.as_ref().ok().and_then(|path| path.clone()),
    );
    if !recorded {
        return Err("MT_DOCUMENT_INVALID_OWNER".into());
    }
    canonical?;
    Ok(chosen.map(|pathname| SaveTargetReply {
        request_id: request.request_id,
        document_token: request.document_token,
        pathname,
    }))
}

fn resolve_snapshot_path(path: &str) -> Result<std::path::PathBuf, String> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err("MT_DOCUMENT_INVALID_PATH".into());
    }
    crate::m010_security::check_path(Path::new("/"), path)
        .map_err(|_| "MT_DOCUMENT_PATH_DENIED".into())
}

fn canonical_document_target(path: &str) -> Result<std::path::PathBuf, String> {
    let path = std::path::Path::new(path);
    if !path.is_absolute() {
        return Err("MT_DOCUMENT_INVALID_PATH".into());
    }
    if path.exists() {
        return std::fs::canonicalize(path).map_err(|_| "MT_DOCUMENT_PATH_UNAVAILABLE".into());
    }
    let parent = path.parent().ok_or("MT_DOCUMENT_INVALID_PATH")?;
    let name = path.file_name().ok_or("MT_DOCUMENT_INVALID_PATH")?;
    std::fs::canonicalize(parent)
        .map(|p| p.join(name))
        .map_err(|_| "MT_DOCUMENT_PATH_UNAVAILABLE".into())
}

pub(crate) fn write_document_snapshot_inner(
    sandbox: &std::path::Path,
    request: DocumentWriteRequest,
) -> Result<DocumentWriteReply, String> {
    write_document_snapshot_at(sandbox, request, None, false)
}

fn write_document_snapshot_at(
    sandbox: &Path,
    request: DocumentWriteRequest,
    authorized_path: Option<&Path>,
    create_new: bool,
) -> Result<DocumentWriteReply, String> {
    if request.request_id.is_empty() || request.document_token.is_empty() || request.id.is_empty() {
        return Err("MT_DOCUMENT_INVALID_OWNER".into());
    }
    // Reuse the canonical sandbox guard before resolving any owned destination.
    let resolved_target = crate::m047_bookmarks::ensure_access(&request.target_path);
    let target = crate::m010_security::check_path(
        sandbox, authorized_path.unwrap_or_else(|| Path::new(resolved_target.as_str())),
    )
        .map_err(|_| "MT_DOCUMENT_PATH_DENIED")?;
    for owner in &request.owned_paths {
        if owner.document_token == request.document_token || owner.pathname.is_empty() {
            continue;
        }
        let owned = canonical_document_target(&owner.pathname)?;
        #[cfg(target_os = "windows")]
        let same = owned
            .to_string_lossy()
            .eq_ignore_ascii_case(&target.to_string_lossy());
        #[cfg(not(target_os = "windows"))]
        let same = owned == target;
        if same {
            safe_eprintln!("[m001][save_close][BLOCK_DOCUMENT_DESTINATION_OWNED]");
            return Err("MT_DOCUMENT_DESTINATION_OWNED".into());
        }
    }
    let bytes = crate::m014_encoding::encode_document(&request.markdown, &request.format)?;
    // C-SEC-SAVE-HANDLE: the snapshot route reaches disk only through the
    // hardened M-002 writer (fence-before-open re-fence); the early ownership
    // fence above (check_path for the owned-destination comparison) stays
    // exactly as it is and never opens a file.
    let write_path = match authorized_path {
        Some(path) => path.to_str().ok_or("MT_DOCUMENT_INVALID_PATH")?,
        None => &request.target_path,
    };
    crate::m013b::fs::write_document_bytes(write_path, &bytes, sandbox, create_new)
        .map_err(|error| {
            safe_eprintln!(
                "[m001][save_close][BLOCK_DOCUMENT_WRITE_REFUSED code={} reason={}]",
                error.code, error.message
            );
            document_write_token(&error, crate::m013b::error::app_sandboxed())
        })?;
    safe_eprintln!(
        "[m001][save_close][BLOCK_DOCUMENT_SNAPSHOT_WRITTEN revision={}]",
        request.revision
    );
    Ok(DocumentWriteReply {
        request_id: request.request_id,
        format: request.format,
        document_token: request.document_token,
        id: request.id,
        revision: request.revision,
        source_path: request.source_path,
        filename: std::path::Path::new(&request.target_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string(),
        pathname: request.target_path,
        open_ticket: None,
    })
}

fn write_owned_document_snapshot(
    editors: &EditorWindows,
    security: &SecurityCtx,
    editor: &EditorTarget,
    request: DocumentWriteRequest,
) -> Result<DocumentWriteReply, String> {
    let target = resolve_snapshot_path(&request.target_path)?;
    let picked_create_new = editors.consume_save_target(
        editor, &request.document_token, &request.request_id, &target,
    );
    let source = (!request.source_path.is_empty())
        .then(|| resolve_snapshot_path(&request.source_path))
        .transpose()?;
    let current_document = source.as_deref() == Some(&target);
    if picked_create_new.is_none() && !current_document {
        return Err("MT_DOCUMENT_PATH_DENIED".into());
    }

    let access = security.authorize(editor, &target, "mt::document::write_snapshot");
    let legacy_fence;
    let fence = match access.as_ref() {
        Ok(access) => access.fence(),
        Err(_) if picked_create_new.is_some() => &target,
        Err(_) if editor.label() == "main" => {
            legacy_fence = security.sandbox();
            &legacy_fence
        }
        Err(error) => return Err(error.code.clone()),
    };
    let reservation = editors.reserve_save_target(editor, source.as_deref(), &target).map_err(|code| {
        if code == "MT_DOCUMENT_PATH_OWNED" { "MT_DOCUMENT_DESTINATION_OWNED" } else { code }
    })?;
    let previous = editors.save_source_claim(
        editor, source.as_deref(), request.native_open_ticket.as_deref(),
    )?;
    let mut reply = write_document_snapshot_at(fence, request, Some(&target), picked_create_new.unwrap_or(false))?;
    reply.open_ticket = reservation.prepare_saved_document(editor, &target, previous)?
        .map(|ticket| ticket.wire());
    if picked_create_new.is_some() && access.is_err() {
        let _ = security.grant(editor, &target, GrantKind::File, None);
    }
    Ok(reply)
}

#[tauri::command]
pub async fn mt_document_write_snapshot(
    request: DocumentWriteRequest,
    security: State<'_, SecurityCtx>,
    editors: State<'_, EditorWindows>,
    window: WebviewWindow,
) -> Result<DocumentWriteReply, String> {
    let editor = editors.ready_target(window.label()).ok_or("MT_EDITOR_UNAVAILABLE")?;
    write_owned_document_snapshot(&editors, &security, &editor, request)
}
// END_BLOCK_CORRELATED_DOCUMENT_SAVE

// START_CONTRACT: document_write_token
//   PURPOSE: Map a failed document write to the stable token the renderer turns into a notice.
//   INPUTS: the native write error and whether the process runs in an App Sandbox container.
//   OUTPUTS: a MT_DOCUMENT_* token; MT_DOCUMENT_WRITE_FAILED for every unclassified failure.
// END_CONTRACT: document_write_token
fn document_write_token(error: &crate::m013b::error::IpcError, sandboxed: bool) -> &'static str {
    use crate::m013b::error as codes;
    if error.message.contains(codes::HARD_LINK_REFUSAL) {
        return "MT_DOCUMENT_DESTINATION_HARD_LINKED";
    }
    match error.code.as_str() {
        crate::m013b::fs::MT_FS_DESTINATION_EXISTS => "MT_DOCUMENT_DESTINATION_OWNED",
        crate::m013b::fs::MT_FS_INCOMPATIBLE_DESTINATION => "MT_DOCUMENT_DESTINATION_INCOMPATIBLE",
        codes::MT_FS_WRITE_DURABILITY_UNCERTAIN => "MT_DOCUMENT_WRITE_DURABILITY_UNCERTAIN",
        codes::MT_FS_DISK_FULL => "MT_DOCUMENT_WRITE_DISK_FULL",
        codes::MT_FS_READ_ONLY => "MT_DOCUMENT_WRITE_READ_ONLY",
        codes::MT_FS_LOCKED => "MT_DOCUMENT_WRITE_LOCKED",
        codes::MT_FS_IS_DIRECTORY => "MT_DOCUMENT_WRITE_TARGET_IS_FOLDER",
        codes::MT_FS_PERM_DENIED if sandboxed => "MT_DOCUMENT_WRITE_SANDBOX_DENIED",
        codes::MT_FS_PERM_DENIED => "MT_DOCUMENT_WRITE_DENIED",
        _ => "MT_DOCUMENT_WRITE_FAILED",
    }
}

// END_BLOCK save_commands

// ─────────────────────────────────────────────────────────────────────
// START_BLOCK close_commands
// PURPOSE:    Three close-flow IPC sinks the renderer's
//             LISTEN_FOR_CLOSE handler may send, depending on dialog
//             outcome. State machine transitions are advanced for
//             V-M-001 trace evidence.
// ─────────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn mt_close_window(
    window: WebviewWindow,
    request: String,
    editors: State<'_, EditorWindows>,
    sm_state: State<'_, MainCloseSm>,
) -> Result<(), String> {
    let target = editors.ready_target(window.label()).ok_or("MT_EDITOR_UNAVAILABLE")?;
    editors.freeze_window_close(&target, &request)?;
    let result = (|| {
        let sessions = window.state::<crate::m001_editor_sessions::EditorSessions>();
        let prefs = window.state::<crate::m005_prefs::PrefsState>();
        sessions.remove_closed_editor(&prefs, &editors, &target)?;
        if window.label() == "main" {
            advance_to_destroy(&sm_state);
        }
        safe_eprintln!("[m001][save_close][BLOCK_DESTROY_WINDOW label={}]", window.label());
        crate::m001_editor_windows::destroy_editor_window(&window).map_err(|error| error.to_string())
    })();
    if result.is_err() {
        editors.unfreeze_editor(&target);
    }
    result
}

#[tauri::command]
pub(crate) fn mt_cancel_window_close(
    window: WebviewWindow,
    request: String,
    editors: State<'_, EditorWindows>,
) -> bool {
    editors.ready_target(window.label()).is_some_and(|target| editors.cancel_window_close(&target, &request))
}

#[derive(Default)]
pub(crate) struct AppQuit {
    active: Mutex<Option<QuitAttempt>>,
}

type QuitResponse = Option<crate::m001_editor_sessions::EditorSessionSnapshot>;

struct QuitAttempt {
    token: String,
    cancelled: tokio::sync::watch::Sender<bool>,
    expected: Option<(EditorTarget, tokio::sync::oneshot::Sender<QuitResponse>)>,
    deferred: Vec<crate::DeferredLaunch>,
    approved: Vec<EditorTarget>,
    sealed: bool,
}

impl AppQuit {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<QuitAttempt>> {
        self.active.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub(crate) fn is_active(&self) -> bool {
        self.lock().is_some()
    }

    fn begin(&self) -> Option<(String, tokio::sync::watch::Receiver<bool>)> {
        let mut active = self.lock();
        if active.is_some() {
            return None;
        }
        let (cancelled, receiver) = tokio::sync::watch::channel(false);
        let token = format!("{:032x}", rand::random::<u128>());
        *active = Some(QuitAttempt {
            token: token.clone(), cancelled, expected: None, deferred: Vec::new(), approved: Vec::new(), sealed: false,
        });
        Some((token, receiver))
    }

    fn expect_editor(&self, token: &str, editor: EditorTarget) -> Option<tokio::sync::oneshot::Receiver<QuitResponse>> {
        let mut active = self.lock();
        let attempt = active.as_mut().filter(|attempt| {
            attempt.token == token && !*attempt.cancelled.borrow() && attempt.expected.is_none()
        })?;
        let (sender, receiver) = tokio::sync::oneshot::channel();
        attempt.expected = Some((editor, sender));
        Some(receiver)
    }

    fn respond(&self, windows: &EditorWindows, editor: &EditorTarget, token: &str, snapshot: QuitResponse) -> bool {
        let mut active = self.lock();
        let Some(attempt) = active.as_mut().filter(|attempt| {
            attempt.token == token && !*attempt.cancelled.borrow()
                && attempt.expected.as_ref().is_some_and(|(expected, _)| expected == editor)
        }) else {
            return false;
        };
        let (_, response) = attempt.expected.take().expect("matched Quit participant");
        if snapshot.is_some() {
            if !windows.freeze_quit_editor(editor) {
                let _ = response.send(None);
                return false;
            }
            attempt.approved.push(editor.clone());
        }
        response.send(snapshot).is_ok()
    }

    pub(crate) fn defer_external_open(&self, request: crate::LaunchOpen) -> Option<crate::LaunchOpen> {
        let mut active = self.lock();
        let Some(attempt) = active.as_mut() else { return Some(request); };
        if !attempt.sealed {
            attempt.deferred.push(crate::DeferredLaunch::File(request));
            attempt.cancelled.send_replace(true);
        }
        None
    }

    pub(crate) fn defer_window_launch(
        &self,
        files: Vec<crate::LaunchOpen>,
    ) -> Result<Option<Vec<crate::LaunchOpen>>, &'static str> {
        let mut active = self.lock();
        let Some(attempt) = active.as_mut() else { return Ok(Some(files)); };
        // After the irreversible commit nothing can open; report it instead of a silent success.
        if attempt.sealed {
            return Err("MT_APP_QUITTING");
        }
        attempt.deferred.push(crate::DeferredLaunch::NewWindow(files));
        attempt.cancelled.send_replace(true);
        Ok(None)
    }

    fn commit(&self, token: &str, persist: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        let mut active = self.lock();
        let attempt = active.as_mut().filter(|attempt| {
            attempt.token == token && !*attempt.cancelled.borrow()
        }).ok_or("MT_EDITOR_QUIT_CANCELLED")?;
        persist()?;
        attempt.sealed = true;
        Ok(())
    }

    pub(crate) fn editor_destroyed(&self) {
        if let Some(attempt) = self.lock().as_ref().filter(|attempt| !attempt.sealed) {
            attempt.cancelled.send_replace(true);
        }
    }

    fn abort(
        &self,
        windows: &EditorWindows,
        token: &str,
        notify: impl FnOnce(),
    ) -> Vec<crate::DeferredLaunch> {
        let mut active = self.lock();
        let Some(attempt) = active.as_ref().filter(|attempt| attempt.token == token && !attempt.sealed) else {
            return Vec::new();
        };
        for editor in &attempt.approved {
            windows.unfreeze_editor(editor);
        }
        notify();
        active.take().expect("matched Quit attempt").deferred
    }
}

#[cfg(target_os = "macos")]
static MACOS_QUIT_HANDLE: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();

/// AppKit waits for a reply after `applicationShouldTerminate:` answered
/// NSTerminateLater (restart, shut down, log out and the app menu Quit).
#[cfg(target_os = "macos")]
static MACOS_TERMINATE_LATER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

// START_CONTRACT: take_terminate_reply
//   PURPOSE: Consume a pending AppKit termination and return the reply it expects.
//   OUTPUTS: Some(approved) once per pending termination; None for in-app Quit.
// END_CONTRACT: take_terminate_reply
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn take_terminate_reply(pending: &std::sync::atomic::AtomicBool, approved: bool) -> Option<bool> {
    pending.swap(false, std::sync::atomic::Ordering::SeqCst).then_some(approved)
}

#[cfg(target_os = "macos")]
fn reply_to_terminate(app: &AppHandle, approved: bool) {
    safe_eprintln!("[m001][lifecycle][BLOCK_OS_QUIT_REPLIED approved={approved}]");
    let replied = app.run_on_main_thread(move || {
        use objc::runtime::{Object, NO, YES};
        use objc::{class, msg_send, sel, sel_impl};
        // SAFETY: AppKit is messaged on the main thread while it waits for this reply.
        unsafe {
            let application: *mut Object = msg_send![class!(NSApplication), sharedApplication];
            let _: () = msg_send![application, replyToApplicationShouldTerminate: if approved { YES } else { NO }];
        }
    });
    if replied.is_err() && approved {
        app.exit(0);
    }
}

/// Tao 0.37.2 only implements applicationWillTerminate:. AppKit system Quit
/// must enter the transaction before the delegate lets AppKit tear down windows;
/// the delegate defers its answer until the transaction settles.
#[cfg(target_os = "macos")]
pub(crate) fn install_macos_quit_handler(app: &AppHandle) -> Result<(), &'static str> {
    use objc::declare::MethodImplementation;
    use objc::runtime::{class_addMethod, class_getInstanceMethod, object_getClass, Object, Sel, NO};
    use objc::{class, msg_send, sel, sel_impl};

    let selector = sel!(applicationShouldTerminate:);
    // Builder.setup runs on the AppKit main thread after Tao installed its delegate.
    let delegate_class = unsafe {
        let application: *mut Object = msg_send![class!(NSApplication), sharedApplication];
        let delegate: *mut Object = msg_send![application, delegate];
        if delegate.is_null() {
            return Err("AppKit has no application delegate");
        }
        object_getClass(delegate)
    };
    // A newer runtime can provide its own Tauri exit-request integration.
    if unsafe { !class_getInstanceMethod(delegate_class, selector).is_null() } {
        return Ok(());
    }
    MACOS_QUIT_HANDLE.set(app.clone()).map_err(|_| "AppKit Quit handler already initialized")?;
    let callback = macos_should_terminate as extern "C" fn(&Object, Sel, *mut Object) -> usize;
    // NSApplicationTerminateReply is an NSUInteger. The hidden arguments
    // are self and _cmd, followed by the NSApplication sender.
    let installed = unsafe {
        class_addMethod(delegate_class.cast_mut(), selector, callback.imp(), c"Q@:@".as_ptr())
    };
    if installed == NO {
        return Err("Could not register the AppKit Quit handler");
    }
    Ok(())
}

#[cfg(target_os = "macos")]
extern "C" fn macos_should_terminate(
    _delegate: &objc::runtime::Object,
    _selector: objc::runtime::Sel,
    _application: *mut objc::runtime::Object,
) -> usize {
    const TERMINATE_CANCEL: usize = 0;
    const TERMINATE_NOW: usize = 1;
    const TERMINATE_LATER: usize = 2;

    let Some(app) = MACOS_QUIT_HANDLE.get() else { return TERMINATE_CANCEL; };
    if app.state::<crate::PendingOpens>().quit_approved.load(std::sync::atomic::Ordering::SeqCst) {
        return TERMINATE_NOW;
    }
    // The started (or already running) Quit transaction answers AppKit when it
    // settles, so a system restart continues after the save prompt instead of
    // being interrupted while Mark asks.
    MACOS_TERMINATE_LATER.store(true, std::sync::atomic::Ordering::SeqCst);
    let quit = run_application_quit(app.clone());
    safe_eprintln!("[m001][lifecycle][BLOCK_OS_QUIT_INTERCEPTED]");
    tauri::async_runtime::spawn(async move {
        if let Err(error) = quit.await {
            safe_eprintln!("[m001][lifecycle][BLOCK_QUIT_FAILED reason={error}]");
        }
    });
    TERMINATE_LATER
}

pub(crate) fn run_application_quit(app: AppHandle) -> impl std::future::Future<Output = Result<bool, String>> {
    // Native callbacks must publish the attempt before returning to the event loop.
    let attempt = app.state::<AppQuit>().begin().map(|(token, cancelled)| {
        let booting_primary = app.state::<EditorWindows>().booting_primary_for_quit();
        (token, cancelled, booting_primary)
    });
    async move {
        let Some((token, cancelled, booting_primary)) = attempt else { return Ok(false); };
        finish_application_quit(app, token, cancelled, booting_primary).await
    }
}

async fn finish_application_quit(
    app: AppHandle,
    token: String,
    mut cancelled: tokio::sync::watch::Receiver<bool>,
    booting_primary: Option<EditorTarget>,
) -> Result<bool, String> {
    let quit = app.state::<AppQuit>();
    let windows = app.state::<EditorWindows>();
    let sessions = app.state::<crate::m001_editor_sessions::EditorSessions>();
    let prefs = app.state::<crate::m005_prefs::PrefsState>();
    let mut participants = None;
    let mut starting_editor = None;
    let result = async {
        if let Some(target) = booting_primary {
            let ready = tokio::select! {
                biased;
                _ = cancelled.wait_for(|value| *value) => return Ok(false),
                ready = windows.await_ready(&target) => ready,
            };
            if !ready {
                starting_editor = Some(target);
                return Err("MT_EDITOR_QUIT_BUSY".into());
            }
        }
        let admitted = match windows.quit_participants() {
            Ok(editors) => editors,
            Err(QuitAdmissionBlock::ClosePrompt(editor)) => {
                crate::m_v1_compat::focus_opened_editor(&app, &editor);
                safe_eprintln!("[m001][lifecycle][BLOCK_QUIT_FOCUS_ACTIVE_CLOSE]");
                return Err("MT_EDITOR_QUIT_BUSY".into());
            }
            Err(QuitAdmissionBlock::EditorStarting(editor)) => {
                starting_editor = Some(editor);
                return Err("MT_EDITOR_QUIT_BUSY".into());
            }
            Err(QuitAdmissionBlock::Busy) => return Err("MT_EDITOR_QUIT_BUSY".into()),
        };
        let editors = participants.insert(admitted).as_slice();
        let security = app.state::<SecurityCtx>();
        let mut snapshots = Vec::with_capacity(editors.len());
        for editor in editors {
            let response = quit.expect_editor(&token, editor.clone()).ok_or("MT_EDITOR_QUIT_CANCELLED")?;
            crate::m_v1_compat::focus_opened_editor(&app, editor);
            let shown = editor.emit_private(&app, "mt::prepare-app-quit", serde_json::json!({ "request": token }))
                .map_err(|error| error.to_string())?;
            if !shown {
                return Err("MT_EDITOR_QUIT_STALE".into());
            }
            let snapshot = tokio::select! {
                _ = cancelled.wait_for(|value| *value) => return Ok(false),
                received = tokio::time::timeout(std::time::Duration::from_secs(120), response) => {
                    received.map_err(|_| "MT_EDITOR_QUIT_TIMEOUT")?
                        .map_err(|_| "MT_EDITOR_QUIT_STALE")?
                }
            };
            let Some(snapshot) = snapshot else { return Ok(false); };
            snapshots.push(snapshot.retain_native_paths(&security, &windows, editor)?);
        }
        quit.commit(&token, || sessions.commit_app_quit(&prefs, &windows, editors, snapshots))?;
        Ok::<bool, String>(true)
    }.await;

    let result = match result {
        Err(error) if error == "MT_EDITOR_QUIT_CANCELLED" => Ok(false),
        result => result,
    };
    let approved = result.as_ref().is_ok_and(|approved| *approved);
    #[cfg(target_os = "macos")]
    let system_reply = take_terminate_reply(&MACOS_TERMINATE_LATER, approved);
    #[cfg(not(target_os = "macos"))]
    let system_reply: Option<bool> = None;
    if approved {
        app.state::<crate::PendingOpens>().quit_approved.store(true, std::sync::atomic::Ordering::SeqCst);
        #[cfg(target_os = "macos")]
        if system_reply.is_some() {
            reply_to_terminate(&app, true);
            return result;
        }
        let _ = system_reply;
        app.exit(0);
    } else {
        #[cfg(target_os = "macos")]
        if system_reply.is_some() {
            reply_to_terminate(&app, false);
        }
        let deferred = quit.abort(&windows, &token, || {
            for editor in participants.iter().flatten() {
                let _ = editor.emit_private(&app, "mt::cancel-app-quit", serde_json::json!({ "request": token }));
            }
        });
        crate::deliver_deferred_launches(&app, deferred);
        if let Some(editor) = starting_editor {
            show_editor_startup_notice(&app, &editor, false);
        }
    }
    result
}

#[tauri::command]
pub(crate) fn mt_respond_editor_quit(
    window: WebviewWindow,
    request: String,
    snapshot: QuitResponse,
    windows: State<'_, EditorWindows>,
    quit: State<'_, AppQuit>,
) -> bool {
    windows.ready_target(window.label())
        .is_some_and(|editor| quit.respond(&windows, &editor, &request, snapshot))
}

/// Renderer's CLOSE_UNSAVED_TAB / LISTEN_FOR_CLOSE save branch sends a
/// single ARRAY argument — the unsaved-files list. The shim wraps
/// arrays as `{ args: [...] }` so the param is named `args` here, and
/// each element is a tab descriptor object.
///
/// SEMANTICS: saves each named tab, emits mt::tab-saved per success
/// and mt::tab-save-failure per failure. After all writes succeed,
/// emits mt::force-close-tabs-by-id with the list of successfully-
/// saved IDs so the renderer's LISTEN_FOR_SAVE_CLOSE handler closes
/// those tabs. **Does NOT destroy the window** — the per-tab close
/// path (CLOSE_UNSAVED_TAB) must not close the whole window. The
/// window-close path (LISTEN_FOR_CLOSE save branch) sends a separate
/// `mt::close-window` IPC after awaiting this one.
///
/// On ANY save failure, returns Err(...) so the renderer-side await
/// rejects, the dirty tabs stay dirty, and the window-close path can
/// abort closing without firing mt::close-window.
/// Pure-logic core of mt_save_and_close_tabs. Returns
/// `Ok((saved_ids, success_events))` where success_events is a list of
/// `(channel, id)` the caller emits, or `Err((aggregated_msg, failure_events))`
/// on partial/total failure. Extracted so unit tests can exercise both
/// outcomes without an AppHandle. Untitled entries (empty pathname) are
/// silently skipped — caller is expected to have warned the user.
#[cfg(test)]
pub(crate) fn save_and_close_inner(
    sandbox: &std::path::Path,
    args: Vec<serde_json::Value>,
) -> Result<Vec<String>, (String, Vec<(String, String)>, Vec<String>)> {
    let mut saved_ids: Vec<String> = Vec::new();
    let mut error_messages: Vec<String> = Vec::new();
    let mut failure_pairs: Vec<(String, String)> = Vec::new();
    for entry in args {
        let id = entry
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let path = entry
            .get("pathname")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let markdown = entry
            .get("markdown")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if path.is_empty() {
            continue;
        }
        match crate::m013b::fs::fs_write_inner(&path, &markdown, sandbox) {
            Ok(()) => {
                safe_eprintln!(
                    "[m001][save_close][BLOCK_FILE_SAVED id={id} path={path} batch=save_and_close]"
                );
                saved_ids.push(id);
            }
            Err(e) => {
                let msg = format!("{e:?}");
                safe_eprintln!(
                    "[m001][save_close][BLOCK_FILE_SAVE_FAILED id={id} path={path} batch=save_and_close reason={msg}]"
                );
                failure_pairs.push((id, msg.clone()));
                error_messages.push(msg);
            }
        }
    }
    if !error_messages.is_empty() {
        safe_eprintln!(
            "[m001][save_close][BLOCK_BATCH_PARTIAL_FAILURE saved={} failed={}]",
            saved_ids.len(),
            error_messages.len()
        );
        return Err((
            format!(
                "{} tab(s) failed to save: {}",
                error_messages.len(),
                error_messages.join("; ")
            ),
            failure_pairs,
            saved_ids,
        ));
    }
    if !saved_ids.is_empty() {
        safe_eprintln!(
            "[m001][save_close][BLOCK_FORCE_CLOSE_TABS count={}]",
            saved_ids.len()
        );
    }
    Ok(saved_ids)
}

#[tauri::command]
pub async fn mt_save_and_close_tabs(
    args: Vec<serde_json::Value>,
    _app: AppHandle,
    _sec: State<'_, SecurityCtx>,
) -> Result<(), String> {
    let _ = args;
    Err("MT_DOCUMENT_LEGACY_CLOSE_REJECTED".into())
}

#[tauri::command]
pub async fn mt_close_window_confirm(_args: Vec<serde_json::Value>) -> Result<(), String> {
    // v1.2.3 routed this IPC to a native main-process dialog. In Tauri
    // port the renderer's LISTEN_FOR_CLOSE shows the dialog locally
    // (ElMessageBox), so this command is just an acknowledgement sink
    // for compatibility with renderer code that still issues the send.
    safe_eprintln!("[m001][save_close][BLOCK_CLOSE_CONFIRM_RECEIVED renderer_handles_dialog]");
    Ok(())
}

// END_BLOCK close_commands

/// Pure-logic state-machine driver. Walks the SM through the cleanup
/// edges (CloseRequested → ForceClose → WatchersCleaned → WindowDestroyed)
/// regardless of the entry state, synthesizing the path when invoked from
/// a renderer-initiated close. Idempotent on terminal states.
pub(crate) fn advance_close_state_machine(sm: &mut CloseStateMachine) {
    if sm.state() == CloseState::Idle {
        let _ = sm.transition(CloseState::CloseRequested);
    }
    if sm.state() == CloseState::CloseRequested
        || sm.state() == CloseState::PromptOpen
        || sm.state() == CloseState::SaveFailed
    {
        let _ = sm.transition(CloseState::ForceClose);
    }
    if sm.state() == CloseState::ForceClose {
        let _ = sm.transition(CloseState::WatchersCleaned);
    }
    if sm.state() == CloseState::WatchersCleaned {
        let _ = sm.transition(CloseState::WindowDestroyed);
    }
}

fn advance_to_destroy(sm_state: &State<'_, MainCloseSm>) {
    if let Ok(mut sm) = sm_state.0.lock() {
        advance_close_state_machine(&mut sm);
    }
}

// ─────────────────────────────────────────────────────────────────────
// START_BLOCK wire_close_handler
// PURPOSE:    Register the WindowEvent::CloseRequested handler on the
//             editor window. Prevents default close (Tauri would just
//             destroy without ceremony) and emits mt::ask-for-close
//             so the renderer can show its dialog and decide.
// CONTRACT:   Called once from main.rs setup, AFTER app.manage()
//             registered MainCloseSm. The handler closure captures
//             AppHandle (cheap clone) and queries managed state at
//             event time.
// ─────────────────────────────────────────────────────────────────────

pub fn wire_close_handler(window: &WebviewWindow) {
    let window = window.clone();
    let target = window.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            request_window_close(&target);
        }
    });
}

pub(crate) fn request_window_close(window: &WebviewWindow) {
    let app = window.app_handle();
    if app.state::<AppQuit>().is_active() {
        return;
    }
    let editors = app.state::<EditorWindows>();
    let Some(editor) = editors.target(window.label()) else { return; };
    match editors.request_window_close(&editor) {
        Some(WindowCloseAction::Prompt(request)) => deliver_window_close(app, &editor, &request),
        Some(WindowCloseAction::WaitForStartup) => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let editors = app.state::<EditorWindows>();
                editors.await_ready(&editor).await;
                match editors.finish_startup_close(&editor) {
                    Some(WindowCloseAction::Prompt(request)) => deliver_window_close(&app, &editor, &request),
                    Some(WindowCloseAction::StartupTimedOut) => show_editor_startup_notice(&app, &editor, true),
                    _ => {}
                }
            });
        }
        _ => {}
    }
}

fn deliver_window_close(app: &AppHandle, editor: &EditorTarget, request: &str) {
    safe_eprintln!("[m001][lifecycle][BLOCK_CLOSE_REQUESTED]");
    match editor.emit_private(app, "mt::ask-for-close", serde_json::json!({ "request": request })) {
        Ok(true) => {}
        _ => {
            app.state::<EditorWindows>().settle_window_close(editor, request);
            safe_eprintln!("[m001][lifecycle][BLOCK_EMIT_FAILED reason=unavailable-editor]");
        }
    }
}
// END_BLOCK wire_close_handler

fn startup_notice_text(language: Option<&str>) -> &'static str {
    match language {
        Some("de") => "Ein Editorfenster wird noch gestartet. Versuchen Sie es erneut, sobald es bereit ist.",
        Some("es") => "Una ventana del editor aún se está iniciando. Vuelve a intentarlo cuando esté lista.",
        Some("fr") => "Une fenêtre de l’éditeur est encore en cours de démarrage. Réessayez lorsqu’elle sera prête.",
        Some("ja") => "エディターのウインドウを起動中です。準備ができてからもう一度お試しください。",
        Some("ko") => "편집기 창이 아직 시작 중입니다. 준비가 되면 다시 시도하세요.",
        Some("pt") => "Uma janela do editor ainda está a iniciar. Tente novamente quando estiver pronta.",
        Some("ru") => "Окно редактора ещё запускается. Повторите действие, когда окно будет готово.",
        Some("zh-CN") => "有一个编辑器窗口仍在启动。请在窗口就绪后重试。",
        Some("zh-TW") => "有一個編輯器視窗仍在啟動。請在視窗就緒後重試。",
        _ => "An editor window is still starting. Try again when it is ready.",
    }
}

fn show_editor_startup_notice(app: &AppHandle, editor: &EditorTarget, deferred_close: bool) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

    let handle = app.clone();
    let app = app.clone();
    let editor = editor.clone();
    let _ = handle.run_on_main_thread(move || {
        let windows = app.state::<EditorWindows>();
        let affected = app.get_webview_window(editor.label());
        if !windows.begin_startup_notice(&editor) {
            if deferred_close && windows.ready_target(editor.label()).as_ref() == Some(&editor) {
                if let Some(WindowCloseAction::Prompt(request)) = windows.request_window_close(&editor) {
                    deliver_window_close(&app, &editor, &request);
                }
            }
            return;
        }
        let parent = affected.filter(|window| {
            window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
        }).or_else(|| {
            let target = windows.attention_target()?;
            let window = app.get_webview_window(target.label())?;
            (windows.ready_target(target.label()).as_ref() == Some(&target)).then_some(window)
        });
        let language = app.state::<crate::m005_prefs::PrefsState>().get("language");
        let text = startup_notice_text(language.as_ref().and_then(serde_json::Value::as_str));
        let mut dialog = app.dialog().message(text).title("Mark").kind(MessageDialogKind::Warning);
        if let Some(parent) = parent.as_ref() {
            dialog = dialog.parent(parent);
        }
        safe_eprintln!("[m001][lifecycle][BLOCK_STARTUP_CLOSE_NOTICE]");
        let app = app.clone();
        dialog.show(move |_| app.state::<EditorWindows>().finish_startup_notice(&editor));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::TempDir;

    #[test]
    fn write_failure_tokens_map_each_class_and_keep_the_generic_token() {
        use crate::m013b::error::{self as codes, IpcError};
        let coded = |code: &str, message: &str| IpcError {
            code: code.into(),
            message: message.into(),
            command: "w".into(),
            planned_phase: String::new(),
        };
        let token = |code: &str, sandboxed| document_write_token(&coded(code, "x"), sandboxed);
        assert_eq!(token(codes::MT_FS_DISK_FULL, false), "MT_DOCUMENT_WRITE_DISK_FULL");
        assert_eq!(token(codes::MT_FS_READ_ONLY, false), "MT_DOCUMENT_WRITE_READ_ONLY");
        assert_eq!(token(codes::MT_FS_LOCKED, false), "MT_DOCUMENT_WRITE_LOCKED");
        assert_eq!(token(codes::MT_FS_IS_DIRECTORY, false), "MT_DOCUMENT_WRITE_TARGET_IS_FOLDER");
        assert_eq!(token(codes::MT_FS_PERM_DENIED, false), "MT_DOCUMENT_WRITE_DENIED");
        assert_eq!(token(codes::MT_FS_PERM_DENIED, true), "MT_DOCUMENT_WRITE_SANDBOX_DENIED");
        assert_eq!(token(crate::m013b::fs::MT_FS_INCOMPATIBLE_DESTINATION, false), "MT_DOCUMENT_DESTINATION_INCOMPATIBLE");
        assert_eq!(token(codes::MT_FS_WRITE_DURABILITY_UNCERTAIN, false), "MT_DOCUMENT_WRITE_DURABILITY_UNCERTAIN");
        assert_eq!(token(codes::MT_FS_IO, false), "MT_DOCUMENT_WRITE_FAILED");
        assert_eq!(token(codes::MT_FS_NOT_FOUND, true), "MT_DOCUMENT_WRITE_FAILED");
        let linked = coded(crate::m013b::fs::MT_FS_INCOMPATIBLE_DESTINATION, codes::HARD_LINK_REFUSAL);
        assert_eq!(document_write_token(&linked, false), "MT_DOCUMENT_DESTINATION_HARD_LINKED");
    }

    fn snapshot_request(path: &std::path::Path) -> DocumentWriteRequest {
        DocumentWriteRequest {
            request_id: "request-1".into(),
            document_token: "lifetime-1".into(),
            id: "tab-1".into(),
            revision: 7,
            source_path: String::new(),
            target_path: path.to_string_lossy().to_string(),
            markdown: "fresh\n".into(),
            format: crate::m014_encoding::DocumentFormat { encoding: "utf8".into(), is_bom: false, line_ending: "lf".into(), final_newline: 3 },
            owned_paths: vec![],
            native_open_ticket: None,
        }
    }
    #[test]
    fn app_quit_abort_does_not_unlock_an_individual_close() {
        let windows = EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        windows.mark_ready(&primary);
        assert!(windows.freeze_quit_editor(&primary));
        let quit = AppQuit::default();
        let (token, _) = quit.begin().unwrap();
        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::Busy));
        quit.abort(&windows, &token, || {});
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("draft.md");
        assert!(matches!(windows.reserve_open(&primary, path.clone()), Err("MT_EDITOR_QUIT_FROZEN")));
        windows.unfreeze_editor(&primary);
        assert!(windows.reserve_open(&primary, path).is_ok());
    }

    #[test]
    fn app_quit_cancellation_releases_an_earlier_approval_without_committing() {
        let windows = EditorWindows::default();
        let first = windows.register_primary().unwrap();
        let second = windows.reserve_editor(None).unwrap();
        windows.mark_ready(&first);
        windows.mark_ready(&second);
        let participants = windows.quit_participants().unwrap();
        let quit = AppQuit::default();
        let (token, cancelled) = quit.begin().unwrap();
        assert!(quit.begin().is_none());
        let mut first_response = quit.expect_editor(&token, first.clone()).unwrap();
        assert!(!quit.respond(&windows, &second, &token, Some(Default::default())));
        assert!(!quit.respond(&windows, &first, "stale-token", Some(Default::default())));
        assert!(quit.respond(&windows, &first, &token, Some(Default::default())));
        assert!(first_response.try_recv().unwrap().is_some());
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("pending.md");
        assert!(matches!(windows.reserve_open(&first, path.clone()), Err("MT_EDITOR_QUIT_FROZEN")));
        assert!(windows.begin_window_close(&first).is_none());

        let mut response = quit.expect_editor(&token, second.clone()).unwrap();
        assert!(quit.respond(&windows, &second, &token, None));
        assert!(response.try_recv().unwrap().is_none());
        assert!(windows.commit_quit(&participants, |_| panic!("incomplete Quit must never persist")).is_err());

        let deferred = crate::LaunchOpen {
            path: path.to_string_lossy().into_owned(), preview: true, watch: false, diff: false, retried: false,
        };
        assert!(quit.defer_external_open(deferred.clone()).is_none());
        assert!(*cancelled.borrow());
        assert!(quit.commit(&token, || panic!("cancelled Quit must never persist")).is_err());
        assert_eq!(quit.abort(&windows, &token, || {}), [crate::DeferredLaunch::File(deferred)]);
        assert!(windows.reserve_open(&first, path).is_ok());
        assert!(quit.begin().is_some());
    }

    #[test]
    fn quit_defers_explicit_window_and_file_launches_in_order_until_rollback() {
        let windows = EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        let quit = AppQuit::default();
        let folder = TempDir::new().unwrap();
        let launch = |name: &str| crate::LaunchOpen {
            path: folder.path().join(name).to_string_lossy().into_owned(),
            preview: false, watch: false, diff: false, retried: false,
        };
        let files = vec![launch("first.md"), launch("second.md")];
        let ordinary = launch("ordinary.md");
        assert_eq!(quit.defer_window_launch(files.clone()), Ok(Some(files.clone())));
        assert_eq!(quit.defer_external_open(ordinary.clone()), Some(ordinary.clone()));

        let (token, cancelled) = quit.begin().unwrap();
        assert!(quit.expect_editor("stale-token", primary.clone()).is_none());
        let _response = quit.expect_editor(&token, primary.clone()).unwrap();
        assert!(quit.expect_editor(&token, primary.clone()).is_none());
        assert_eq!(quit.defer_window_launch(files.clone()), Ok(None));
        assert!(quit.defer_external_open(ordinary.clone()).is_none());
        assert!(*cancelled.borrow());
        assert!(!quit.respond(&windows, &primary, &token, Some(Default::default())));
        assert!(quit.expect_editor(&token, primary).is_none());
        assert!(quit.abort(&windows, "stale-token", || panic!("stale rollback")).is_empty());
        assert!(quit.is_active());
        assert_eq!(quit.abort(&windows, &token, || {}), [
            crate::DeferredLaunch::NewWindow(files),
            crate::DeferredLaunch::File(ordinary),
        ]);
        assert!(!quit.is_active());
    }

    #[test]
    fn quit_refuses_approval_from_a_destroyed_editor_and_keeps_the_peer_available() {
        let windows = EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        let peer = windows.reserve_editor(None).unwrap();
        let quit = AppQuit::default();
        let (token, cancelled) = quit.begin().unwrap();
        let mut response = quit.expect_editor(&token, primary.clone()).unwrap();
        windows.remove(&primary);

        assert!(!quit.respond(&windows, &primary, &token, Some(Default::default())));
        assert!(response.try_recv().unwrap().is_none());
        assert!(windows.session_writer_identity(&peer).is_some());
        quit.editor_destroyed();
        assert!(*cancelled.borrow());
        assert_eq!(
            quit.commit(&token, || panic!("destroyed participant must never persist")).unwrap_err(),
            "MT_EDITOR_QUIT_CANCELLED"
        );
        assert!(quit.abort(&windows, &token, || {}).is_empty());
        assert!(windows.session_writer_identity(&peer).is_some());
    }

    #[test]
    fn quit_seals_only_after_persistence_and_has_no_late_launches_to_replay() {
        let quit = AppQuit::default();
        let windows = EditorWindows::default();
        let (token, cancelled) = quit.begin().unwrap();
        assert_eq!(quit.commit(&token, || Err("profile promotion failed".into())).unwrap_err(),
            "profile promotion failed");
        assert!(!*cancelled.borrow());
        assert!(quit.is_active());
        assert!(quit.abort(&windows, &token, || {}).is_empty());
        assert!(!quit.is_active());

        let (token, cancelled) = quit.begin().unwrap();
        let folder = TempDir::new().unwrap();
        let file = crate::LaunchOpen {
            path: folder.path().join("after-quit.md").to_string_lossy().into_owned(),
            preview: false, watch: false, diff: false, retried: false,
        };
        quit.commit(&token, || Ok(())).unwrap();
        assert!(quit.defer_external_open(file.clone()).is_none());
        assert_eq!(quit.defer_window_launch(vec![file]), Err("MT_APP_QUITTING"));
        quit.editor_destroyed();
        assert!(!*cancelled.borrow());
        assert!(quit.abort(&windows, &token, || panic!("sealed Quit cannot roll back")).is_empty());
        assert!(quit.is_active());
    }

    #[test]
    fn quit_rollback_releases_an_approval_that_the_coordinator_can_no_longer_receive() {
        let windows = EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        windows.mark_ready(&primary);
        let quit = AppQuit::default();
        let (token, _) = quit.begin().unwrap();
        let response = quit.expect_editor(&token, primary.clone()).unwrap();
        drop(response);

        assert!(!quit.respond(&windows, &primary, &token, Some(Default::default())));
        assert_eq!(
            quit.commit("stale-token", || panic!("stale Quit must never persist")).unwrap_err(),
            "MT_EDITOR_QUIT_CANCELLED"
        );
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("after-rollback.md");
        assert_eq!(windows.reserve_open(&primary, path.clone()).unwrap_err(), "MT_EDITOR_QUIT_FROZEN");
        assert!(quit.abort(&windows, &token, || {}).is_empty());
        assert!(windows.reserve_open(&primary, path).is_ok());
        assert!(quit.expect_editor(&token, primary.clone()).is_none());
        assert!(!quit.respond(&windows, &primary, &token, None));
    }

    #[test]
    fn only_primary_saves_an_existing_document_without_an_explicit_grant() {
        let editors = EditorWindows::default();
        let primary = editors.register_primary().unwrap();
        let secondary = editors.reserve_editor(None).unwrap();
        let security = SecurityCtx::default();
        security.register_editor(&primary);
        security.register_editor(&secondary);
        let dir = TempDir::new().unwrap();
        let sandbox = dir.path().canonicalize().unwrap();
        let primary_path = sandbox.join("primary.md");
        let secondary_path = sandbox.join("secondary.md");
        security.set_sandbox(sandbox);
        std::fs::write(&primary_path, "primary before").unwrap();
        std::fs::write(&secondary_path, "secondary before").unwrap();
        let primary_pathname = primary_path.to_str().unwrap();
        let secondary_pathname = secondary_path.to_str().unwrap();

        assert!(security.authorize(&primary, &primary_path, "test-save").is_err());
        let mut primary_request = snapshot_request(&primary_path);
        primary_request.source_path = primary_pathname.into();
        let reply = write_owned_document_snapshot(&editors, &security, &primary, primary_request).unwrap();
        assert_eq!(reply.pathname, primary_pathname);
        assert_eq!(std::fs::read_to_string(&primary_path).unwrap(), "fresh\n");
        let ticket = reply.open_ticket.unwrap();
        assert_eq!(
            save_to_owned_path(
                &editors, &security, &primary, "primary", primary_pathname, "too early", false
            ).unwrap_err(),
            "MT_DOCUMENT_PATH_OWNED"
        );
        assert_eq!(std::fs::read_to_string(&primary_path).unwrap(), "fresh\n");
        assert!(editors.commit_adoption(&primary, &ticket));
        let reply = save_to_owned_path(
            &editors, &security, &primary, "primary", primary_pathname, "legacy saved", false
        ).unwrap().unwrap();
        assert_eq!(reply.pathname, primary_pathname);
        assert_eq!(std::fs::read_to_string(primary_path).unwrap(), "legacy saved");

        let mut secondary_request = snapshot_request(&secondary_path);
        secondary_request.source_path = secondary_pathname.into();
        let denied = security.authorize(&secondary, &secondary_path, "test-save").err().unwrap().code;
        assert_eq!(
            write_owned_document_snapshot(&editors, &security, &secondary, secondary_request).unwrap_err(),
            denied
        );
        assert_eq!(
            save_to_owned_path(
                &editors, &security, &secondary, "secondary", secondary_pathname, "rejected", false
            ).unwrap_err(),
            denied
        );
        assert_eq!(std::fs::read_to_string(secondary_path).unwrap(), "secondary before");
    }

    #[test]
    fn legacy_save_routes_respect_native_ownership_under_a_shared_grant() {
        use crate::m001_editor_windows::OpenAdmission;

        let editors = EditorWindows::default();
        let a = editors.reserve_editor(None).unwrap();
        let b = editors.reserve_editor(None).unwrap();
        let security = SecurityCtx::default();
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("shared.md");
        std::fs::write(&path, "keep").unwrap();
        for editor in [&a, &b] {
            security.register_editor(editor);
            security.grant(editor, dir.path(), GrantKind::Tree, None).unwrap();
        }
        let canonical = resolve_snapshot_path(path.to_str().unwrap()).unwrap();
        let OpenAdmission::Deliver(ticket) = editors.reserve_open(&a, canonical).unwrap() else {
            panic!("expected a native document ticket");
        };
        assert!(editors.begin_adoption(&a, &ticket.wire()));
        assert!(editors.commit_adoption(&a, &ticket.wire()));

        let requested = path.to_str().unwrap();
        for was_picked in [false, true] {
            assert_eq!(
                save_to_owned_path(&editors, &security, &b, "foreign", requested, "blocked", was_picked).unwrap_err(),
                "MT_DOCUMENT_PATH_OWNED"
            );
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep");
        let saved = save_to_owned_path(&editors, &security, &a, "owner", requested, "edited", false)
            .unwrap().unwrap();
        assert_eq!(saved.pathname, requested);
        assert_eq!(std::fs::read_to_string(path).unwrap(), "edited");
    }

    #[test]
    fn legacy_picker_grants_only_the_chosen_file_to_its_editor() {
        let editors = EditorWindows::default();
        let owner = editors.reserve_editor(None).unwrap();
        let peer = editors.reserve_editor(None).unwrap();
        let security = SecurityCtx::default();
        security.register_editor(&owner);
        security.register_editor(&peer);
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("picked.md");
        let sibling = dir.path().join("sibling.md");
        std::fs::write(&path, "before").unwrap();
        std::fs::write(&sibling, "sibling").unwrap();
        let requested = path.to_str().unwrap();

        assert!(save_to_owned_path(&editors, &security, &owner, "owner", requested, "denied", false).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "before");
        let saved = save_to_owned_path(&editors, &security, &owner, "owner", requested, "picked", true)
            .unwrap().unwrap();
        assert_eq!(saved.filename, "picked.md");
        assert!(security.authorize(&owner, &path, "test-save").is_ok());
        assert!(security.authorize(&owner, &sibling, "test-save").is_err());
        assert!(security.authorize(&peer, &path, "test-save").is_err());
        assert!(save_to_owned_path(&editors, &security, &peer, "peer", requested, "denied", false).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "picked");
        assert_eq!(std::fs::read_to_string(&sibling).unwrap(), "sibling");
    }

    #[test]
    fn native_save_picker_rejects_foreign_stale_cancelled_and_replayed_requests() {
        let editors = EditorWindows::default();
        let a = editors.reserve_editor(None).unwrap();
        let b = editors.reserve_editor(None).unwrap();
        let security = SecurityCtx::default();
        security.register_editor(&a);
        security.register_editor(&b);
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("picked.md");
        let request = snapshot_request(&path);
        let target = resolve_snapshot_path(&request.target_path).unwrap();
        let document = &request.document_token;
        let id = &request.request_id;

        assert!(editors.begin_save_picker(&a, document, "stale"));
        assert!(editors.begin_save_picker(&a, document, "cancelled"));
        assert!(!editors.settle_save_picker(&a, document, "stale", Some(target.clone())));
        assert!(editors.settle_save_picker(&a, document, "cancelled", None));
        assert!(!editors.settle_save_picker(&a, document, "cancelled", Some(target.clone())));
        assert!(!path.exists());

        assert!(editors.begin_save_picker(&a, document, id));
        assert!(editors.settle_save_picker(&a, document, id, Some(target)));
        assert_eq!(
            write_owned_document_snapshot(&editors, &security, &b, snapshot_request(&path)).unwrap_err(),
            "MT_DOCUMENT_PATH_DENIED"
        );
        let other_path = dir.path().join("different.md");
        assert_eq!(
            write_owned_document_snapshot(&editors, &security, &a, snapshot_request(&other_path)).unwrap_err(),
            "MT_DOCUMENT_PATH_DENIED"
        );
        assert!(!other_path.exists());
        let reply = write_owned_document_snapshot(&editors, &security, &a, request).unwrap();
        assert_eq!(reply.pathname, path.to_str().unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "fresh\n");
        assert_eq!(
            write_owned_document_snapshot(&editors, &security, &a, snapshot_request(&path)).unwrap_err(),
            "MT_DOCUMENT_PATH_DENIED"
        );

        assert!(editors.begin_save_picker(&a, "new-tab", "replaced-window"));
        editors.remove(&a);
        assert!(!editors.settle_save_picker(&a, "new-tab", "replaced-window", None));
    }

    #[test]
    fn native_save_as_only_creates_a_destination_that_was_absent_at_selection() {
        let editors = EditorWindows::default();
        let editor = editors.register_primary().unwrap();
        let security = SecurityCtx::default();
        security.register_editor(&editor);
        let root = TempDir::new().unwrap();
        let destination = root.path().canonicalize().unwrap().join("new.md");
        let request = snapshot_request(&destination);
        assert!(editors.begin_save_picker(&editor, &request.document_token, &request.request_id));
        assert!(editors.settle_save_picker(
            &editor, &request.document_token, &request.request_id, Some(destination.clone()),
        ));

        std::fs::write(&destination, b"another writer").unwrap();
        assert_eq!(
            write_owned_document_snapshot(&editors, &security, &editor, request).unwrap_err(),
            "MT_DOCUMENT_DESTINATION_OWNED"
        );
        assert_eq!(std::fs::read(&destination).unwrap(), b"another writer");
        assert!(editors.document_ticket(&editor, &destination).is_none());
        assert!(security.authorize(&editor, &destination, "save").is_err());

        let mut confirmed = snapshot_request(&destination);
        confirmed.request_id = "explicit-replacement".into();
        assert!(editors.begin_save_picker(&editor, &confirmed.document_token, &confirmed.request_id));
        assert!(editors.settle_save_picker(
            &editor, &confirmed.document_token, &confirmed.request_id, Some(destination.clone()),
        ));
        let saved = write_owned_document_snapshot(&editors, &security, &editor, confirmed).unwrap();
        assert!(saved.open_ticket.is_some());
        assert_eq!(std::fs::read(&destination).unwrap(), b"fresh\n");
    }

    #[test]
    fn native_snapshot_refuses_to_overwrite_another_editors_document() {
        use crate::m001_editor_windows::OpenAdmission;

        let editors = EditorWindows::default();
        let a = editors.reserve_editor(None).unwrap();
        let b = editors.reserve_editor(None).unwrap();
        let security = SecurityCtx::default();
        security.register_editor(&a);
        security.register_editor(&b);
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("open.md");
        std::fs::write(&path, "keep").unwrap();
        let path = resolve_snapshot_path(path.to_str().unwrap()).unwrap();
        let OpenAdmission::Deliver(ticket) = editors.reserve_open(&a, path.clone()).unwrap() else {
            panic!("expected a native open ticket");
        };
        assert!(editors.begin_adoption(&a, &ticket.wire()));
        assert!(editors.commit_adoption(&a, &ticket.wire()));

        // A confirmed picker choice authorizes the path, but neither that
        // choice nor an empty renderer collision list overrides ownership.
        for editor in [&a, &b] {
            let request = snapshot_request(&path);
            assert!(editors.begin_save_picker(editor, &request.document_token, &request.request_id));
            assert!(editors.settle_save_picker(
                editor, &request.document_token, &request.request_id, Some(path.clone())
            ));
            assert_eq!(
                write_owned_document_snapshot(&editors, &security, editor, request).unwrap_err(),
                "MT_DOCUMENT_DESTINATION_OWNED"
            );
        }
        assert_eq!(std::fs::read_to_string(path).unwrap(), "keep");
    }

    #[test]
    fn native_save_as_conflict_preserves_the_source_and_requires_a_fresh_choice() {
        use crate::m001_editor_windows::OpenAdmission;

        let editors = EditorWindows::default();
        let owner = editors.register_primary().unwrap();
        let peer = editors.reserve_editor(None).unwrap();
        let security = SecurityCtx::default();
        security.register_editor(&owner);
        security.register_editor(&peer);
        let dir = TempDir::new().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let source = root.join("source.md");
        let destination = root.join("new.md");
        std::fs::write(&source, b"unchanged source").unwrap();
        let OpenAdmission::Deliver(original) = editors.reserve_open(&owner, source.clone()).unwrap() else {
            panic!("expected an open reservation for the source");
        };
        assert!(editors.begin_adoption(&owner, &original.wire()));
        assert!(editors.commit_adoption(&owner, &original.wire()));

        let request = |id: &str| {
            let mut request = snapshot_request(&destination);
            request.request_id = id.into();
            request.source_path = source.to_str().unwrap().into();
            request.native_open_ticket = Some(original.wire());
            request
        };
        let choose = |request: &DocumentWriteRequest| {
            assert!(editors.begin_save_picker(&owner, &request.document_token, &request.request_id));
            assert!(editors.settle_save_picker(
                &owner, &request.document_token, &request.request_id, Some(destination.clone())
            ));
        };

        let peer_reservation = editors.reserve_mutation(&peer, &[&destination]).unwrap();
        let attempt = request("initial");
        choose(&attempt);
        assert_eq!(
            write_owned_document_snapshot(&editors, &security, &owner, attempt).unwrap_err(),
            "MT_DOCUMENT_PATH_BUSY"
        );
        assert_eq!(editors.adopted_owner(&source), Some(owner.clone()));
        assert!(editors.document_ticket(&owner, &destination).is_none());
        assert!(security.authorize(&owner, &destination, "save").is_err());
        assert!(!destination.exists());

        drop(peer_reservation);
        assert_eq!(
            write_owned_document_snapshot(&editors, &security, &owner, request("initial")).unwrap_err(),
            "MT_DOCUMENT_PATH_DENIED"
        );
        assert!(!destination.exists());

        let retry = request("fresh-choice");
        choose(&retry);
        let saved = write_owned_document_snapshot(&editors, &security, &owner, retry).unwrap();
        assert_eq!(editors.adopted_owner(&source), Some(owner.clone()));
        assert!(editors.adopted_owner(&destination).is_none());
        assert!(editors.commit_adoption(&owner, &saved.open_ticket.unwrap()));
        assert_eq!(editors.adopted_owner(&destination), Some(owner));
        assert!(editors.adopted_owner(&source).is_none());
        assert_eq!(std::fs::read(source).unwrap(), b"unchanged source");
        assert_eq!(std::fs::read(destination).unwrap(), b"fresh\n");
    }

    #[test]
    fn a_relative_snapshot_source_leaves_the_existing_target_intact() {
        let editors = EditorWindows::default();
        let owner = editors.register_primary().unwrap();
        let security = SecurityCtx::default();
        security.register_editor(&owner);
        let dir = TempDir::new().unwrap();
        let target = dir.path().canonicalize().unwrap().join("existing.md");
        std::fs::write(&target, b"before").unwrap();

        let mut request = snapshot_request(&target);
        request.source_path = "another.md".into();
        assert!(editors.begin_save_picker(&owner, &request.document_token, &request.request_id));
        assert!(editors.settle_save_picker(
            &owner, &request.document_token, &request.request_id, Some(target.clone())
        ));
        assert_eq!(
            write_owned_document_snapshot(&editors, &security, &owner, request).unwrap_err(),
            "MT_DOCUMENT_INVALID_PATH"
        );
        assert_eq!(std::fs::read(&target).unwrap(), b"before");
        assert!(editors.document_ticket(&owner, &target).is_none());
        assert!(security.authorize(&owner, &target, "save").is_err());
    }

    #[test]
    fn native_save_as_changes_document_owner_only_after_acknowledgement() {
        use crate::m001_editor_windows::OpenAdmission;

        let editors = EditorWindows::default();
        let a = editors.reserve_editor(None).unwrap();
        let b = editors.reserve_editor(None).unwrap();
        let security = SecurityCtx::default();
        security.register_editor(&a);
        let dir = TempDir::new().unwrap();
        let source = dir.path().join("source.md");
        std::fs::write(&source, "original").unwrap();
        let source = resolve_snapshot_path(source.to_str().unwrap()).unwrap();
        let destination = dir.path().join("saved-as.md");
        let destination = resolve_snapshot_path(destination.to_str().unwrap()).unwrap();
        let OpenAdmission::Deliver(old) = editors.reserve_open(&a, source.clone()).unwrap() else {
            panic!("expected source ticket");
        };
        assert!(editors.begin_adoption(&a, &old.wire()));
        assert!(editors.commit_adoption(&a, &old.wire()));

        let write = |id: &str| {
            let mut request = snapshot_request(&destination);
            request.request_id = id.into();
            request.source_path = source.to_string_lossy().into_owned();
            request.native_open_ticket = Some(old.wire());
            assert!(editors.begin_save_picker(&a, &request.document_token, id));
            assert!(editors.settle_save_picker(&a, &request.document_token, id, Some(destination.clone())));
            write_owned_document_snapshot(&editors, &security, &a, request)
                .unwrap().open_ticket.unwrap()
        };

        let declined = write("first");
        assert_eq!(editors.reserve_open(&b, source.clone()), Ok(OpenAdmission::Focus(a.clone())));
        assert_eq!(editors.reserve_open(&b, destination.clone()), Ok(OpenAdmission::Pending(a.clone())));
        assert!(!editors.commit_adoption(&b, &declined));
        assert!(editors.decline_adoption(&a, &declined));
        assert_eq!(editors.reserve_open(&b, source.clone()), Ok(OpenAdmission::Focus(a.clone())));

        let accepted = write("second");
        assert!(editors.commit_adoption(&a, &accepted));
        assert_eq!(editors.reserve_open(&b, destination.clone()), Ok(OpenAdmission::Focus(a.clone())));
        assert!(matches!(editors.reserve_open(&b, source.clone()), Ok(OpenAdmission::Deliver(_))));
        assert!(!editors.release_document(&a, &old.wire()));
        assert!(editors.release_document(&a, &accepted));
        assert_eq!(std::fs::read_to_string(source).unwrap(), "original");
        assert_eq!(std::fs::read_to_string(destination).unwrap(), "fresh\n");
    }

    #[test]
    fn correlated_snapshot_writes_exact_bytes_and_echoes_ownership() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("fresh.md");
        let reply = write_document_snapshot_inner(dir.path(), snapshot_request(&target)).unwrap();
        assert_eq!(std::fs::read_to_string(target).unwrap(), "fresh\n");
        assert_eq!(
            (
                reply.request_id.as_str(),
                reply.document_token.as_str(),
                reply.id.as_str(),
                reply.revision
            ),
            ("request-1", "lifetime-1", "tab-1", 7)
        );
        assert_eq!(reply.source_path, "");
    }
    #[test]
    fn correlated_snapshot_rejects_owned_target_before_overwriting() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("owned.md");
        std::fs::write(&target, "keep").unwrap();
        let mut request = snapshot_request(&target);
        request.owned_paths.push(OwnedDocumentPath {
            document_token: "another".into(),
            pathname: target.to_string_lossy().into_owned(),
        });
        assert_eq!(
            write_document_snapshot_inner(dir.path(), request).unwrap_err(),
            "MT_DOCUMENT_DESTINATION_OWNED"
        );
        assert_eq!(std::fs::read_to_string(target).unwrap(), "keep");
    }
    #[test]
    fn correlated_snapshot_rejects_an_owned_new_destination_and_sandbox_escape() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("new.md");
        let mut request = snapshot_request(&target);
        request.owned_paths.push(OwnedDocumentPath {
            document_token: "another".into(),
            pathname: target.to_string_lossy().into_owned(),
        });
        assert!(write_document_snapshot_inner(dir.path(), request).is_err());
        assert!(!target.exists());
        let outside = TempDir::new().unwrap();
        assert!(write_document_snapshot_inner(
            dir.path(),
            snapshot_request(&outside.path().join("no.md"))
        )
        .is_err());
    }
    #[cfg(unix)]
    #[test]
    fn correlated_snapshot_rejects_alias_of_live_owned_path() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("owned.md");
        let alias = dir.path().join("alias.md");
        std::fs::write(&target, "keep").unwrap();
        std::os::unix::fs::symlink(&target, &alias).unwrap();
        let mut request = snapshot_request(&alias);
        request.owned_paths.push(OwnedDocumentPath {
            document_token: "another".into(),
            pathname: target.to_string_lossy().into_owned(),
        });
        assert_eq!(
            write_document_snapshot_inner(dir.path(), request).unwrap_err(),
            "MT_DOCUMENT_DESTINATION_OWNED"
        );
        assert_eq!(std::fs::read_to_string(target).unwrap(), "keep");
    }

    #[test]
    fn main_close_sm_default_is_idle() {
        let sm = MainCloseSm::default();
        assert_eq!(sm.0.lock().unwrap().state(), CloseState::Idle);
    }

    #[test]
    fn save_to_path_inner_writes_and_returns_state() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("note.md");
        let result = save_to_path_inner(
            dir.path(),
            "tab-1",
            target.to_str().unwrap(),
            "# hello",
            true,
        )
        .unwrap()
        .unwrap();
        assert_eq!(result.id, "tab-1");
        assert_eq!(result.pathname, target.to_str().unwrap());
        assert_eq!(result.filename, "note.md");
        assert!(result.is_saved);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "# hello");
    }

    #[test]
    fn save_to_path_inner_propagates_write_errors_as_string() {
        // Write outside sandbox to force m010 PATH_DENIED.
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let target = outside.path().join("nope.md");
        let err = save_to_path_inner(dir.path(), "tab-1", target.to_str().unwrap(), "x", false)
            .unwrap_err();
        assert!(err.contains("MT_FS_PATH_DENIED"), "got {err}");
    }

    #[test]
    fn save_to_path_inner_handles_filename_extraction_for_root_path() {
        // Edge: path with no file_name (e.g. "/") — filename falls back to "".
        let dir = TempDir::new().unwrap();
        // Try writing to something with empty filename — fs::create on "/"
        // will fail but we use a path that DOES write but extracts "" as
        // filename: writing to a normal nested path proves the happy
        // file_name extraction; writing to "" path exercises the fallback.
        // Use a file ending in / which extract returns None for.
        let res = save_to_path_inner(
            dir.path(),
            "tab-empty",
            dir.path().to_str().unwrap(), // a directory path → file_name returns the dirname
            "x",
            false,
        );
        // Writing to an existing dir fails (File::create on dir).
        assert!(res.is_err());
    }

    #[test]
    fn save_and_close_inner_all_succeed_returns_saved_ids() {
        let dir = TempDir::new().unwrap();
        let p1 = dir.path().join("a.md");
        let p2 = dir.path().join("b.md");
        let args = vec![
            json!({"id": "1", "pathname": p1.to_str().unwrap(), "markdown": "hello"}),
            json!({"id": "2", "pathname": p2.to_str().unwrap(), "markdown": "world"}),
        ];
        let saved = save_and_close_inner(dir.path(), args).unwrap();
        assert_eq!(saved, vec!["1".to_string(), "2".to_string()]);
        assert_eq!(std::fs::read_to_string(&p1).unwrap(), "hello");
        assert_eq!(std::fs::read_to_string(&p2).unwrap(), "world");
    }

    #[test]
    fn save_and_close_inner_skips_untitled_entries() {
        let dir = TempDir::new().unwrap();
        let p = dir.path().join("real.md");
        let args = vec![
            // Untitled — empty pathname; should be silently skipped.
            json!({"id": "untitled-1", "pathname": "", "markdown": "lost"}),
            json!({"id": "real-1", "pathname": p.to_str().unwrap(), "markdown": "kept"}),
            // Missing pathname key → defaults to "" → skipped.
            json!({"id": "untitled-2", "markdown": "lost-too"}),
        ];
        let saved = save_and_close_inner(dir.path(), args).unwrap();
        assert_eq!(saved, vec!["real-1".to_string()]);
    }

    #[test]
    fn save_and_close_inner_partial_failure_reports_aggregated_error() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let p_ok = dir.path().join("ok.md");
        let p_bad = outside.path().join("blocked.md"); // outside sandbox
        let args = vec![
            json!({"id": "good", "pathname": p_ok.to_str().unwrap(), "markdown": "yay"}),
            json!({"id": "bad", "pathname": p_bad.to_str().unwrap(), "markdown": "boom"}),
        ];
        let (msg, failures, saved) = save_and_close_inner(dir.path(), args).unwrap_err();
        assert!(msg.contains("1 tab(s) failed"), "got {msg}");
        assert_eq!(saved, vec!["good".to_string()]);
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].0, "bad");
        assert!(failures[0].1.contains("MT_FS_PATH_DENIED"));
        // The good file did get written (we save first, fail second).
        assert!(p_ok.exists());
    }

    #[test]
    fn save_and_close_inner_empty_args_is_ok_with_no_ids() {
        let dir = TempDir::new().unwrap();
        let saved = save_and_close_inner(dir.path(), vec![]).unwrap();
        assert!(saved.is_empty());
    }

    #[test]
    fn saved_tab_state_serializes_with_camel_case() {
        let s = SavedTabState {
            id: "tab-1".to_string(),
            pathname: "/tmp/note.md".to_string(),
            filename: "note.md".to_string(),
            is_saved: true,
        };
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("\"isSaved\":true"), "got {json}");
        assert!(json.contains("\"pathname\":\"/tmp/note.md\""));
        assert!(json.contains("\"filename\":\"note.md\""));
    }

    #[test]
    fn advance_close_state_machine_from_idle_walks_full_path() {
        let mut sm = CloseStateMachine::default();
        assert_eq!(sm.state(), CloseState::Idle);
        advance_close_state_machine(&mut sm);
        assert!(
            sm.is_terminal(),
            "expected terminal state, got {:?}",
            sm.state()
        );
    }

    #[test]
    fn advance_close_state_machine_from_prompt_open_walks_to_destroy() {
        let mut sm = CloseStateMachine::default();
        sm.transition(CloseState::CloseRequested).unwrap();
        sm.transition(CloseState::PromptOpen).unwrap();
        advance_close_state_machine(&mut sm);
        assert!(sm.is_terminal());
    }

    #[test]
    fn advance_close_state_machine_from_save_failed_recovers_to_destroy() {
        // SaveFailed branch — renderer reported a save error, then user
        // chose "Close anyway" so we still walk to destroy.
        let mut sm = CloseStateMachine::default();
        sm.transition(CloseState::CloseRequested).unwrap();
        sm.transition(CloseState::PromptOpen).unwrap();
        sm.transition(CloseState::SaveFailed).unwrap();
        advance_close_state_machine(&mut sm);
        assert!(sm.is_terminal());
    }

    #[test]
    fn advance_close_state_machine_idempotent_on_terminal() {
        let mut sm = CloseStateMachine::default();
        advance_close_state_machine(&mut sm);
        let final_state = sm.state();
        // Calling again must not panic and must leave the machine alone.
        advance_close_state_machine(&mut sm);
        assert_eq!(sm.state(), final_state);
    }

    #[test]
    fn save_and_close_inner_all_failures_returns_empty_saved_list() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let p1 = outside.path().join("blocked-1.md");
        let p2 = outside.path().join("blocked-2.md");
        let args = vec![
            json!({"id": "a", "pathname": p1.to_str().unwrap(), "markdown": "x"}),
            json!({"id": "b", "pathname": p2.to_str().unwrap(), "markdown": "y"}),
        ];
        let (msg, failures, saved) = save_and_close_inner(dir.path(), args).unwrap_err();
        assert!(msg.contains("2 tab(s) failed"));
        assert!(saved.is_empty());
        assert_eq!(failures.len(), 2);
    }

    #[test]
    fn advance_to_destroy_from_idle_synthesizes_full_path() {
        // Simulate the renderer-initiated path where CloseRequested
        // never fired (user clicked X in their own dialog UI, etc).
        let sm = MainCloseSm::default();
        // We can't construct a State<'_, T> in unit tests trivially —
        // exercise the inner state machine directly using the same
        // sequence advance_to_destroy uses.
        {
            let mut machine = sm.0.lock().unwrap();
            assert_eq!(machine.state(), CloseState::Idle);
            machine.transition(CloseState::CloseRequested).unwrap();
            machine.transition(CloseState::ForceClose).unwrap();
            machine.transition(CloseState::WatchersCleaned).unwrap();
            machine.transition(CloseState::WindowDestroyed).unwrap();
            assert!(machine.is_terminal());
        }
    }

    #[test]
    fn save_failed_path_resets_machine_for_retry() {
        // After mt_save_and_close_tabs reports failure, the renderer's
        // ElMessageBox should re-fire mt::ask-for-close. The SM must be
        // reset so the next CloseRequested transition is valid.
        let sm = MainCloseSm::default();
        {
            let mut machine = sm.0.lock().unwrap();
            machine.transition(CloseState::CloseRequested).unwrap();
            machine.transition(CloseState::PromptOpen).unwrap();
            // Simulate save failure: reset (what the command does).
            *machine = CloseStateMachine::default();
            assert_eq!(machine.state(), CloseState::Idle);
            // Now the next CloseRequested is a valid transition again.
            machine.transition(CloseState::CloseRequested).unwrap();
            assert_eq!(machine.state(), CloseState::CloseRequested);
        }
    }

    #[test]
    fn correlated_format_is_required_and_echoed_after_exact_byte_write() {
        assert!(serde_json::from_value::<DocumentWriteRequest>(json!({
            "requestId":"r", "documentToken":"d", "id":"t", "revision":0,
            "sourcePath":"", "targetPath":"/fixture.md", "markdown":"A", "ownedPaths":[]
        })).is_err());
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("utf16.md");
        let mut request = snapshot_request(&path);
        request.markdown = "A😀\n\n".into();
        request.format = crate::m014_encoding::DocumentFormat { encoding:"utf16le".into(), is_bom:true, line_ending:"crlf".into(), final_newline:1 };
        let expected = request.format.clone();
        let reply = write_document_snapshot_inner(dir.path(), request).unwrap();
        assert_eq!(reply.format, expected);
        assert_eq!(std::fs::read(path).unwrap(), vec![0xff,0xfe,0x41,0,0x3d,0xd8,0,0xde,0x0d,0,0x0a,0]);
    }
    #[test]
    fn correlated_encoding_failures_preserve_sentinel_and_create_no_parent() {
        for (encoding, is_bom, line_ending, final_newline, error) in [
            ("cp1251",false,"lf",3,"MT_ENC_UNREPRESENTABLE"),
            ("ascii",false,"lf",3,"MT_ENC_UNREPRESENTABLE"),
            ("utf32be",false,"lf",3,"MT_ENC_UNSUPPORTED"),
            ("utf32le",false,"lf",3,"MT_ENC_UNSUPPORTED"),
            ("gb2312",false,"lf",3,"MT_ENC_UNSUPPORTED"),
            ("big5hkscs",false,"lf",3,"MT_ENC_UNSUPPORTED"),
            ("unknown",false,"lf",3,"MT_ENC_UNKNOWN"),
            ("cp1251",true,"lf",3,"MT_ENC_INVALID_POLICY"),
            ("utf8",false,"lf",2,"MT_ENC_INVALID_POLICY"),
            ("utf8",false,"wrong",3,"MT_ENC_INVALID_POLICY"),
            ("utf8",false,"mixed",3,"MT_ENC_MIXED_EOL")
        ] {
            let dir = TempDir::new().unwrap();
            let sentinel = dir.path().join("existing.md");
            let original = b"\x00\xfforiginal-sentinel";
            std::fs::write(&sentinel,original).unwrap();
            let new = dir.path().join("not-created").join("new.md");
            for target in [&sentinel,&new] {
                let mut request = snapshot_request(target);
                request.markdown = "A😀".into();
                request.format = crate::m014_encoding::DocumentFormat { encoding:encoding.into(), is_bom, line_ending:line_ending.into(), final_newline };
                assert_eq!(write_document_snapshot_inner(dir.path(),request).unwrap_err(),error);
                assert_eq!(std::fs::read(&sentinel).unwrap(),original);
                assert!(!new.parent().unwrap().exists());
            }
        }
    }

    #[test]
    fn snapshot_save_as_keeps_source_ownership_on_directory_sync_failure_and_retries() {
        use crate::m001_editor_windows::OpenAdmission;
        let editors = EditorWindows::default();
        let owner = editors.register_primary().unwrap();
        let security = SecurityCtx::default();
        security.register_editor(&owner);
        let directory = TempDir::new().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let source = root.join("source.md");
        let target = root.join("target.md");
        std::fs::write(&source, b"previous").unwrap();
        let OpenAdmission::Deliver(original) = editors.reserve_open(&owner, source.clone()).unwrap() else {
            panic!("expected an open ticket for the original document");
        };
        assert!(editors.begin_adoption(&owner, &original.wire()));
        assert!(editors.commit_adoption(&owner, &original.wire()));

        let choose = |attempt: &str| {
            let mut request = snapshot_request(&target);
            request.request_id = attempt.into();
            request.source_path = source.to_str().unwrap().into();
            request.native_open_ticket = Some(original.wire());
            assert!(editors.begin_save_picker(&owner, &request.document_token, &request.request_id));
            assert!(editors.settle_save_picker(
                &owner, &request.document_token, &request.request_id, Some(target.clone())
            ));
            request
        };
        let first = choose("before-directory-sync");
        crate::m013b::fs::fail_next_directory_sync();
        assert_eq!(
            write_owned_document_snapshot(&editors, &security, &owner, first).unwrap_err(),
            "MT_DOCUMENT_WRITE_DURABILITY_UNCERTAIN"
        );
        assert_eq!(std::fs::read(&target).unwrap(), b"fresh\n");
        assert_eq!(std::fs::read(&source).unwrap(), b"previous");
        assert_eq!(editors.adopted_owner(&source), Some(owner.clone()));
        assert!(editors.document_ticket(&owner, &target).is_none());
        assert!(security.authorize(&owner, &target, "save").is_err());

        let mut retry = choose("explicit-normal-retry");
        retry.markdown = "edited before retry\n".into();
        let reply = write_owned_document_snapshot(&editors, &security, &owner, retry).unwrap();
        assert!(editors.commit_adoption(&owner, &reply.open_ticket.unwrap()));
        assert_eq!(editors.adopted_owner(&target), Some(owner));
        assert!(editors.adopted_owner(&source).is_none());
        assert_eq!(std::fs::read(&target).unwrap(), b"edited before retry\n");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 2);
    }

    // ── C-SEC-SAVE-HANDLE route-level race refusals ──
    //
    // Both routes reach disk only through the hardened M-002 writer, so a
    // leaf symlink planted inside the writer's race window (via the same
    // pub(crate) set_race_window_hook the writer tests use) must surface as
    // a refusal at THIS layer: save errors carry MT_FS_PATH_DENIED in their
    // Debug-formatted message, snapshot errors collapse to the
    // MT_DOCUMENT_WRITE_FAILED sentinel. The outside target's bytes stay
    // untouched and the early ownership fence of write_document_snapshot_inner
    // is untouched (it runs before the writer and never opens a file).

    #[cfg(unix)]
    #[test]
    fn save_race_leaf_planted_refused() {
        use std::sync::Arc;
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let outside_target = outside.path().join("captive.md");
        std::fs::write(&outside_target, b"original").unwrap();
        let target = dir.path().join("note.md");
        // Key = the exact validated path the writer's first fence computes.
        let key = crate::m010_security::check_path(dir.path(), std::path::Path::new(&target))
            .unwrap();
        let planted_leaf = target.clone();
        let planted_target = outside_target.clone();
        let previous = crate::m013b::fs::set_race_window_hook(
            key.clone(),
            Some(Arc::new(move || {
                std::os::unix::fs::symlink(&planted_target, &planted_leaf).unwrap();
            })),
        );
        assert!(previous.is_none(), "no other registration may hold this key");
        let result = save_to_path_inner(
            dir.path(),
            "tab-race",
            target.to_str().unwrap(),
            "stolen",
            false,
        );
        let previous = crate::m013b::fs::set_race_window_hook(key, None);
        assert!(previous.is_some(), "registration must be restorable");
        let err = result.unwrap_err();
        assert!(err.contains("MT_FS_PATH_DENIED"), "got {err}");
        // The outside target's bytes are byte-for-byte unchanged.
        assert_eq!(std::fs::read(&outside_target).unwrap(), b"original");
        // Nothing was written through the planted link.
        assert!(std::fs::symlink_metadata(&target).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&target).unwrap(), b"original");
    }

    #[cfg(unix)]
    #[test]
    fn snapshot_race_leaf_planted_refused() {
        use std::sync::Arc;
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let outside_target = outside.path().join("captive.md");
        std::fs::write(&outside_target, b"original").unwrap();
        let target = dir.path().join("note.md");
        let request = snapshot_request(&target);
        // Key = the exact validated path the writer's first fence computes
        // for the same target_path string the request carries.
        let key = crate::m010_security::check_path(dir.path(), std::path::Path::new(&target))
            .unwrap();
        let planted_leaf = target.clone();
        let planted_target = outside_target.clone();
        let previous = crate::m013b::fs::set_race_window_hook(
            key.clone(),
            Some(Arc::new(move || {
                std::os::unix::fs::symlink(&planted_target, &planted_leaf).unwrap();
            })),
        );
        assert!(previous.is_none(), "no other registration may hold this key");
        let result = write_document_snapshot_inner(dir.path(), request);
        let previous = crate::m013b::fs::set_race_window_hook(key, None);
        assert!(previous.is_some(), "registration must be restorable");
        assert_eq!(result.unwrap_err(), "MT_DOCUMENT_WRITE_FAILED");
        // The outside target's bytes are byte-for-byte unchanged; the early
        // ownership-fence path above the writer stayed on its original code.
        assert_eq!(std::fs::read(&outside_target).unwrap(), b"original");
        assert!(std::fs::symlink_metadata(&target).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&target).unwrap(), b"original");
    }
}

#[cfg(test)]
mod terminate_reply_tests {
    use super::take_terminate_reply;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn os_quit_reply_answers_a_pending_termination_once() {
        let pending = AtomicBool::new(true);
        assert_eq!(take_terminate_reply(&pending, true), Some(true));
        assert!(!pending.load(Ordering::SeqCst));
        assert_eq!(take_terminate_reply(&pending, true), None);
        pending.store(true, Ordering::SeqCst);
        assert_eq!(take_terminate_reply(&pending, false), Some(false));
        assert_eq!(take_terminate_reply(&AtomicBool::new(false), false), None);
    }
}
