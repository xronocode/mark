// FILE: src-tauri/src/m013b/fs.rs
// START_MODULE_CONTRACT
//   PURPOSE: M-002/M-013-B sandboxed native filesystem operations.
//   SCOPE: Guard paths, regular-file/size reads, text/byte writes and file operations.
//          Byte callers validate encoding before mutation. Unix publication is
//          directory-relative and stages complete bytes before the namespace commit.
//          The shared writer fences resolution after parent creation. An authorized existing
//          symbolic link resolves to its canonical file; a change in resolution is refused.
//          Staging and publication retain an authorized directory handle and check the
//          path again just before switching the destination to the completed file.
//          race_window_hook is a test-only seam between parent creation and the second fence.
//   DEPENDS: m010_security, m013b error/state, m013b::fs::atomic_write,
//            m014_encoding, bookmarks, std::fs, windows-sys (tests).
//   LINKS: M-002, M-013-B; V-M-002; C-METADATA-SAVE-SAFETY T-001;
//          .grace/changes/active/C-SEC-SAVE-HANDLE.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   MAX_READ_BYTES - regular-file read size ceiling.
//   fs_read_inner - sandboxed text read.
//   mt_fs_read - native text read command.
//   fs_write_inner - UTF-8 compatibility facade.
//   fail_next_directory_sync - Test-only failure for the next directory sync on this thread.
//   fs_write_bytes_inner - sandboxed byte writer after caller prevalidation.
//   MT_FS_DESTINATION_EXISTS - a destination appeared after explicit creation was authorized.
//   MT_FS_INCOMPATIBLE_DESTINATION - an existing destination cannot be replaced with its metadata intact.
//   write_document_bytes - preserve an exclusive-create request through the validated writer.
//   mt_fs_write - native UTF-8 write command.
//   set_race_window_hook - Test-only (cfg(test)) race-injection seam setter;
//     registers a path-keyed action fired between directory mutation and the
//     writer re-fence; returns the previous registration for restore.
//   FsStat - filesystem metadata value.
//   fs_stat_inner - validated metadata lookup.
//   mt_fs_stat - native metadata command.
//   fs_readdir_inner - validated directory listing.
//   mt_fs_readdir - native directory command.
//   fs_mkdir_inner - validated directory creation.
//   mt_fs_mkdir - native directory creation command.
//   fs_unlink_inner - validated file removal.
//   mt_fs_unlink - native file removal command.
//   mt_fs_trash_item - report ownership conflicts before returning the desktop Trash availability result.
//   fs_read_binary_inner - regular-file bounded byte read.
//   mt_fs_read_binary - native binary read command; falls back to an image beside a single-file document.
//   document_image_extension - lowercase image extension Mark displays, if any.
//   has_image_signature - leading-bytes check for one image kind.
//   fs_write_binary_inner - binary compatibility facade retaining its error command.
//   mt_fs_write_binary - native binary write command.
//   fs_copy_inner - validated filesystem copy.
//   mt_fs_copy - native copy command.
//   fs_move_inner - validated filesystem move.
//   mt_fs_move - native move command.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - C-LOCAL-IMAGE-ACCESS: read_binary admits a verified image in the folder of a single-file document.
//   - C-FS-ATOMIC-DOCUMENT-WRITE: stage document bytes and publish atomically in the held destination directory.
//   - C-EDITOR-MULTIWINDOW T-003: use exclusive filesystem creation for newly chosen document paths.
//   - C-EDITOR-MULTIWINDOW T-003: direct writes and deletion reserve the authorized destination.
//     Native move reserves both paths and transfers the open document claim on success.
//   - 2026-11-21 C-SEC-SAVE-HANDLE: fence-before-open invariant in the shared
//     validated writer — a second full check_path re-fence after
//     create_dir_all, denial of any canonical-resolution change introduced
//     inside the window (BLOCK_REVALIDATION_CHANGED, MT_FS_PATH_DENIED via
//     SymlinkEscapesSandbox), fs::File::create(&revalidated) as the only
//     opening syscall; cfg(test) race_window_hook seam plus leaf-outward /
//     ancestor-outward / leaf-inward race-shape regressions. Residual
//     single-pathwalk window between the re-fence and the open stated in the
//     contract, not hidden.
//   - 2026-11-11 C-METADATA-SAVE-SAFETY: common validated byte writer,
//     retaining UTF-8/binary facade commands, sandbox guards and fsync semantics.
//   - 2026-11-09 C-SEC-AUDIT-FIXES: guarded outward/dangling/inward write paths.
// END_CHANGE_SUMMARY

use crate::m010_security;
use crate::m010_security::SecurityError;
use crate::m013b::error::IpcError;
use crate::m013b::state::{GrantedPath, SecurityCtx};
use crate::m001_editor_windows::{EditorTarget, EditorWindows, PathMutation};
use crate::m014_encoding;
use std::fs;
#[cfg(test)]
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use tauri::{Manager, State, WebviewWindow};

mod atomic_write;
#[cfg(test)]
pub(crate) use atomic_write::fail_next_directory_sync;

/// 10 MB read ceiling. V-M-002 scenario-2 says 10 MB reads should
/// succeed without OOM; we set the upper bound at the same level so
/// pathological inputs (multi-GB files attached to issues) don't
/// silently OOM the editor process. Configurable in B3 prefs.
pub const MAX_READ_BYTES: u64 = 10 * 1024 * 1024;

enum FileAccess {
    Owned(GrantedPath),
    Legacy {
        path: String,
        fence: PathBuf,
        _bookmark: crate::m047_bookmarks::BookmarkAccess,
    },
}

impl FileAccess {
    fn path(&self, command: &str) -> Result<&str, IpcError> {
        match self {
            Self::Owned(access) => access.path.to_str().ok_or_else(|| {
                fs_caller_error(command, "The resolved path is not UTF-8")
            }),
            Self::Legacy { path, .. } => Ok(path),
        }
    }

    fn canonical(&self, command: &str) -> Result<PathBuf, IpcError> {
        m010_security::check_path(self.fence(), Path::new(self.path(command)?))
            .map_err(|error| IpcError::from_security_path(command, error))
    }

    fn fence(&self) -> &Path {
        match self {
            Self::Owned(access) => access.fence(),
            Self::Legacy { fence, .. } => fence,
        }
    }
}

fn fs_incompatible_error(command: &str, message: &str) -> IpcError {
    IpcError {
        code: MT_FS_INCOMPATIBLE_DESTINATION.into(),
        ..fs_caller_error(command, message)
    }
}

fn fs_caller_error(command: &str, message: &str) -> IpcError {
    IpcError {
        code: crate::m013b::error::MT_FS_PATH_DENIED.into(),
        message: message.into(),
        command: command.into(),
        planned_phase: String::new(),
    }
}

fn resolve_fs_path(
    context: &SecurityCtx,
    owner: &EditorTarget,
    requested: &str,
    command: &str,
    reopen_bookmark: bool,
) -> Result<FileAccess, IpcError> {
    match context.authorize(owner, Path::new(requested), command) {
        Ok(access) => Ok(FileAccess::Owned(access)),
        // The primary editor still has compatibility open routes. They
        // remain in use until native open admission supplies their grants.
        Err(_) if owner.label() == "main" => {
            let bookmark = crate::m047_bookmarks::ensure_access(requested);
            let path = if reopen_bookmark { bookmark.as_str() } else { requested };
            Ok(FileAccess::Legacy {
                path: path.to_owned(),
                fence: context.sandbox(),
                _bookmark: bookmark,
            })
        }
        Err(error) => Err(error),
    }
}

fn fs_owner(window: &WebviewWindow, command: &str) -> Result<EditorTarget, IpcError> {
    window.state::<EditorWindows>().target(window.label())
        .ok_or_else(|| fs_caller_error(command, "The editor window is unavailable"))
}

fn reserve_file_mutation<'a>(
    editors: &'a EditorWindows,
    owner: &EditorTarget,
    access: &FileAccess,
    command: &str,
) -> Result<PathMutation<'a>, IpcError> {
    let canonical = access.canonical(command)?;
    editors
        .reserve_mutation(owner, &[&canonical])
        .map_err(|code| mutation_error(command, code))
}

fn mutation_error(command: &str, code: &str) -> IpcError {
    IpcError {
        code: code.into(),
        message: code.into(),
        command: command.into(),
        planned_phase: String::new(),
    }
}

/// Inner pure-logic read: same body as `mt_fs_read` but takes a sandbox
/// directly instead of a Tauri `State`. Lets the unit tests exercise the
/// full code path without booting an app.
pub(crate) fn fs_read_inner(path: &str, sandbox: &Path) -> Result<String, IpcError> {
    let cmd = "mt::fs::read";
    let requested = Path::new(path);

    safe_eprintln!("[FsCmd][read][BLOCK_VALIDATE_PATH path={}]", redact(path));
    let validated = m010_security::check_path(sandbox, requested)
        .map_err(|e| IpcError::from_security_path(cmd, e))?;

    // Refuse non-regular inodes (FIFO, socket, dir, device).
    let meta = fs::metadata(&validated).map_err(|e| IpcError::from_io(cmd, e))?;
    if !meta.is_file() {
        safe_eprintln!("[FsCmd][read][BLOCK_NOT_REGULAR path={}]", redact(path));
        return Err(IpcError::not_regular_file(cmd, &validated));
    }
    if meta.len() > MAX_READ_BYTES {
        safe_eprintln!("[FsCmd][read][BLOCK_OVERSIZE bytes={}]", meta.len());
        return Err(IpcError {
            code: "MT_FS_TOO_LARGE".to_string(),
            message: format!(
                "file is {} bytes, exceeds MAX_READ_BYTES ({})",
                meta.len(),
                MAX_READ_BYTES
            ),
            command: cmd.to_string(),
            planned_phase: String::new(),
        });
    }

    // Read bytes, then dispatch through M-014 encoding detect+decode.
    // Plain ASCII / UTF-8 takes the fast path (no chardet call); legacy
    // CP-1251 / Shift_JIS / etc. files decode via encoding_rs with a
    // chardet best-guess label. Bytes-replaced flag and detected label
    // logged for diagnostic; renderer caller gets the String only —
    // metadata travels via mt_fs_stat for now (extension F-FS-DETECT-
    // META-INLINE could attach label to the read result later).
    let bytes = fs::read(&validated).map_err(|e| IpcError::from_io(cmd, e))?;
    let decoded = m014_encoding::detect_and_decode(&bytes);
    safe_eprintln!(
        "[FsCmd][read][BLOCK_READ_FROM_DISK path={} bytes={} chars={} label={} replaced={}]",
        redact(path),
        bytes.len(),
        decoded.text.len(),
        decoded.label,
        decoded.bytes_replaced
    );
    Ok(decoded.text)
}

/// Read a UTF-8 file from disk. v1 equivalent: fileUtils.readFile(path, 'utf8').
#[tauri::command]
pub async fn mt_fs_read(
    path: String,
    sec: State<'_, SecurityCtx>,
    window: WebviewWindow,
) -> Result<String, IpcError> {
    let command = "mt::fs::read";
    let owner = fs_owner(&window, command)?;
    let access = resolve_fs_path(&sec, &owner, &path, command, true)?;
    fs_read_inner(access.path(command)?, access.fence())
}

/// Inner pure-logic write — see `fs_read_inner` for rationale.
pub(crate) fn fs_write_inner(path: &str, content: &str, sandbox: &Path) -> Result<(), IpcError> {
    fs_write_bytes_inner(path, content.as_bytes(), sandbox)
}

/// Validated byte writer. Encoding errors must be resolved before this boundary.
pub(crate) const MT_FS_DESTINATION_EXISTS: &str = "MT_FS_DESTINATION_EXISTS";
pub(crate) const MT_FS_INCOMPATIBLE_DESTINATION: &str = "MT_FS_INCOMPATIBLE_DESTINATION";

pub(crate) fn fs_write_bytes_inner(path: &str, bytes: &[u8], sandbox: &Path) -> Result<(), IpcError> {
    write_document_bytes(path, bytes, sandbox, false)
}

pub(crate) fn write_document_bytes(
    path: &str, bytes: &[u8], sandbox: &Path, create_new: bool,
) -> Result<(), IpcError> {
    write_validated_bytes(path, bytes, sandbox, "mt::fs::write", create_new)?;
    safe_eprintln!("[FsCmd][write][BLOCK_WRITE_TO_DISK path={} bytes={} fsync=true]", redact(path), bytes.len());
    Ok(())
}

fn write_validated_bytes(
    path: &str, bytes: &[u8], sandbox: &Path, cmd: &str, create_new: bool,
) -> Result<(), IpcError> {
    safe_eprintln!("[FsCmd][write][BLOCK_VALIDATE_PATH path={}]", redact(path));
    // (1) C-SEC-SAVE-HANDLE first fence — unchanged M-010 boundary check.
    let validated = m010_security::check_path(sandbox, Path::new(path))
        .map_err(|e| IpcError::from_security_path(cmd, e))?;
    let created_parents = atomic_write::missing_parents(&validated)
        .map_err(|e| IpcError::from_io(cmd, e))?;
    // (2) directory mutation — unchanged, still BEFORE the last fence.
    if let Some(parent) = validated.parent() {
        fs::create_dir_all(parent).map_err(|e| IpcError::from_io(cmd, e))?;
    }
    // (3) C-SEC-SAVE-HANDLE test-only seam: deterministic injection point
    //     between directory mutation and the re-fence; inline no-op outside
    //     test builds (spec C-SEC-SAVE-HANDLE Assumption 3).
    race_window_hook(&validated);
    // (4) C-SEC-SAVE-HANDLE re-fence after all
    //     directory mutation, on the same request string (full check_path:
    //     lexical, NUL/overlong and canonical steps all run again).
    let revalidated = m010_security::check_path(sandbox, Path::new(path))
        .map_err(|e| IpcError::from_security_path(cmd, e))?;
    // (5) deny any canonical-resolution change introduced inside the window.
    //     Deny-only-NEW-links: pre-existing inward/outward resolutions are
    //     identical at both fences and keep their behavior; a link planted
    //     in the window changes the re-fence result and is denied whether
    //     it resolves inside or outside.
    if revalidated != validated {
        safe_eprintln!("[FsCmd][write][BLOCK_REVALIDATION_CHANGED path={}]", redact(path));
        return Err(IpcError::from_security_path(cmd, SecurityError::SymlinkEscapesSandbox {
            resolved: revalidated.display().to_string(),
            sandbox: validated.display().to_string(),
        }));
    }
    atomic_write::write(
        &revalidated,
        bytes,
        cmd,
        create_new,
        &created_parents,
        || {
            let current = m010_security::check_path(sandbox, Path::new(path))
                .map_err(|e| IpcError::from_security_path(cmd, e))?;
            if current != revalidated {
                return Err(fs_caller_error(cmd, "The resolved document path changed during save"));
            }
            Ok(())
        },
    )
}

#[cfg(test)]
fn open_validated_write_target(path: &Path, command: &str, create_new: bool) -> Result<fs::File, IpcError> {
    let result = if create_new { fs::File::create_new(path) } else { fs::File::create(path) };
    result.map_err(|error| {
        let exists = create_new && error.kind() == std::io::ErrorKind::AlreadyExists;
        let mut error = IpcError::from_io(command, error);
        if exists {
            error.code = MT_FS_DESTINATION_EXISTS.into();
        }
        error
    })
}

// ── C-SEC-SAVE-HANDLE: fence-before-open race-window seam ──
//
// Declared test-only contract surface. Outside test builds the hook is an
// inline no-op; inside `cargo test` it dispatches to at most one action
// registered for the EXACT validated path, so a test can inject
// deterministic filesystem mutation into the window between directory
// mutation (2) and the re-fence (4). Registrations are keyed by the exact
// validated path (parallel tests on distinct TempDirs cannot cross-fire)
// and `set_race_window_hook` returns the previous registration so tests
// restore the empty state afterwards.

#[cfg(not(test))]
#[inline]
fn race_window_hook(_validated: &Path) {}

#[cfg(test)]
type RaceWindowAction = std::sync::Arc<dyn Fn() + Send + Sync>;

#[cfg(test)]
static RACE_WINDOW_ACTIONS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<PathBuf, RaceWindowAction>>,
> = std::sync::OnceLock::new();

#[cfg(test)]
fn race_window_registry(
) -> &'static std::sync::Mutex<std::collections::HashMap<PathBuf, RaceWindowAction>> {
    RACE_WINDOW_ACTIONS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

#[cfg(test)]
fn race_window_hook(validated: &Path) {
    // Clone the action out before calling it: the registry lock must not be
    // held across injected filesystem mutation.
    let action = race_window_registry().lock().unwrap().get(validated).cloned();
    if let Some(action) = action {
        action();
    }
}

/// Test-only seam setter (cfg(test)). Registers (`Some`) or clears (`None`)
/// the action fired by `race_window_hook` for the exact validated path
/// `key`. Returns the previous registration so tests restore the empty
/// state afterwards.
#[cfg(test)]
pub(crate) fn set_race_window_hook(key: PathBuf, action: Option<RaceWindowAction>) -> Option<RaceWindowAction> {
    let mut registry = race_window_registry().lock().unwrap();
    match action {
        Some(action) => registry.insert(key, action),
        None => registry.remove(&key),
    }
}

/// Write a UTF-8 string to a file. Creates parent dirs if missing
/// (mirrors v1.2.3 fs-extra outputFile semantics). NOT atomic at the
/// rename level — atomic write is a B2-step-2a follow-up.
#[tauri::command]
pub async fn mt_fs_write(
    path: String,
    content: String,
    sec: State<'_, SecurityCtx>,
    window: WebviewWindow,
) -> Result<(), IpcError> {
    let command = "mt::fs::write";
    let owner = fs_owner(&window, command)?;
    let access = resolve_fs_path(&sec, &owner, &path, command, false)?;
    let editors = window.state::<EditorWindows>();
    let _reservation = reserve_file_mutation(&editors, &owner, &access, command)?;
    fs_write_inner(access.path(command)?, &content, access.fence())
}

/// Plain JSON-cloneable file stats. Preserves the v1.2.3 contextBridge
/// structured-clone-safe shape (preload step-8z follow-up).
#[derive(serde::Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct FsStat {
    pub size: u64,
    pub mode: u32,
    pub mtime_ms: f64,
    pub is_file: bool,
    pub is_directory: bool,
    pub is_symbolic_link: bool,
}

/// Inner pure-logic stat — see `fs_read_inner` for rationale.
pub(crate) fn fs_stat_inner(path: &str, sandbox: &Path) -> Result<FsStat, IpcError> {
    let cmd = "mt::fs::stat";
    let requested = Path::new(path);

    let validated = m010_security::check_path(sandbox, requested)
        .map_err(|e| IpcError::from_security_path(cmd, e))?;

    let meta = fs::symlink_metadata(&validated).map_err(|e| IpcError::from_io(cmd, e))?;
    let mtime_ms = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0);
    let mode = {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            meta.permissions().mode()
        }
        #[cfg(not(unix))]
        {
            0
        }
    };
    Ok(FsStat {
        size: meta.len(),
        mode,
        mtime_ms,
        is_file: meta.is_file(),
        is_directory: meta.is_dir(),
        is_symbolic_link: meta.file_type().is_symlink(),
    })
}

/// Stat a path. Uses symlink_metadata so symlinks themselves are
/// reported (is_symbolic_link), not their targets.
#[tauri::command]
pub async fn mt_fs_stat(
    path: String,
    sec: State<'_, SecurityCtx>,
    window: WebviewWindow,
) -> Result<FsStat, IpcError> {
    let command = "mt::fs::stat";
    let owner = fs_owner(&window, command)?;
    let access = resolve_fs_path(&sec, &owner, &path, command, false)?;
    fs_stat_inner(access.path(command)?, access.fence())
}

/// Inner pure-logic readdir — see `fs_read_inner` for rationale.
pub(crate) fn fs_readdir_inner(path: &str, sandbox: &Path) -> Result<Vec<String>, IpcError> {
    let cmd = "mt::fs::readdir";
    let requested = Path::new(path);

    let validated = m010_security::check_path(sandbox, requested)
        .map_err(|e| IpcError::from_security_path(cmd, e))?;

    let mut names = Vec::new();
    for entry in fs::read_dir(&validated).map_err(|e| IpcError::from_io(cmd, e))? {
        let e = entry.map_err(|e| IpcError::from_io(cmd, e))?;
        if let Some(name) = e.file_name().to_str() {
            names.push(name.to_string());
        }
    }
    names.sort();
    Ok(names)
}

/// List directory entry names (NOT full paths — matches v1's
/// fs.readdir(path) → string[]).
#[tauri::command]
pub async fn mt_fs_readdir(
    path: String,
    sec: State<'_, SecurityCtx>,
    window: WebviewWindow,
) -> Result<Vec<String>, IpcError> {
    let command = "mt::fs::readdir";
    let owner = fs_owner(&window, command)?;
    let access = resolve_fs_path(&sec, &owner, &path, command, true)?;
    fs_readdir_inner(access.path(command)?, access.fence())
}

pub(crate) fn fs_mkdir_inner(path: &str, sandbox: &Path) -> Result<(), IpcError> {
    let cmd = "mt::fs::mkdir";
    let requested = Path::new(path);

    safe_eprintln!("[FsCmd][mkdir][BLOCK_VALIDATE_PATH path={}]", redact(path));
    let validated = m010_security::check_path(sandbox, requested)
        .map_err(|e| IpcError::from_security_path(cmd, e))?;

    fs::create_dir_all(&validated).map_err(|e| IpcError::from_io(cmd, e))?;

    safe_eprintln!("[FsCmd][mkdir][BLOCK_MKDIR_DONE path={}]", redact(path));
    Ok(())
}

#[tauri::command]
pub async fn mt_fs_mkdir(
    path: String,
    sec: State<'_, SecurityCtx>,
    window: WebviewWindow,
) -> Result<(), IpcError> {
    let command = "mt::fs::mkdir";
    let owner = fs_owner(&window, command)?;
    let access = resolve_fs_path(&sec, &owner, &path, command, false)?;
    let editors = window.state::<EditorWindows>();
    let _reservation = reserve_file_mutation(&editors, &owner, &access, command)?;
    fs_mkdir_inner(access.path(command)?, access.fence())
}

/// Inner pure-logic unlink — see `fs_read_inner` for rationale.
pub(crate) fn fs_unlink_inner(path: &str, sandbox: &Path) -> Result<(), IpcError> {
    let cmd = "mt::fs::unlink";
    let requested = Path::new(path);

    let validated = m010_security::check_path(sandbox, requested)
        .map_err(|e| IpcError::from_security_path(cmd, e))?;

    let meta = fs::symlink_metadata(&validated).map_err(|e| IpcError::from_io(cmd, e))?;
    if meta.is_dir() {
        return Err(IpcError::not_regular_file(cmd, &validated));
    }
    fs::remove_file(&validated).map_err(|e| IpcError::from_io(cmd, e))?;
    safe_eprintln!(
        "[FsCmd][unlink][BLOCK_UNLINK_DONE path={}]",
        redact(path)
    );
    Ok(())
}

/// Delete a file. Refuses directories (use a separate command if/when
/// directory deletion is exposed in v2.x).
#[tauri::command]
pub async fn mt_fs_unlink(
    path: String,
    sec: State<'_, SecurityCtx>,
    window: WebviewWindow,
) -> Result<(), IpcError> {
    let command = "mt::fs::unlink";
    let owner = fs_owner(&window, command)?;
    let access = resolve_fs_path(&sec, &owner, &path, command, false)?;
    let editors = window.state::<EditorWindows>();
    let _reservation = reserve_file_mutation(&editors, &owner, &access, command)?;
    fs_unlink_inner(access.path(command)?, access.fence())
}

fn check_desktop_trash(
    editors: &EditorWindows,
    owner: &EditorTarget,
    access: &FileAccess,
) -> Result<(), IpcError> {
    let command = "mt::fs-trash-item";
    let _reservation = reserve_file_mutation(editors, owner, access, command)?;
    Err(IpcError {
        code: "MT_FS_TRASH_UNSUPPORTED".into(),
        message: "Moving files to the desktop Trash is unavailable.".into(),
        command: command.into(),
        planned_phase: String::new(),
    })
}

/// Inspect ownership even on builds without a desktop Trash implementation.
#[tauri::command]
pub async fn mt_fs_trash_item(
    path: String,
    sec: State<'_, SecurityCtx>,
    window: WebviewWindow,
) -> Result<(), IpcError> {
    let command = "mt::fs-trash-item";
    let owner = fs_owner(&window, command)?;
    let access = resolve_fs_path(&sec, &owner, &path, command, false)?;
    check_desktop_trash(&window.state::<EditorWindows>(), &owner, &access)
}

// ── Binary I/O + copy/move (B10 image pipeline) ──

/// Inner binary read — raw bytes, no encoding detection.
pub(crate) fn fs_read_binary_inner(path: &str, sandbox: &Path) -> Result<Vec<u8>, IpcError> {
    let cmd = "mt::fs::read_binary";
    let requested = Path::new(path);

    let validated = m010_security::check_path(sandbox, requested)
        .map_err(|e| IpcError::from_security_path(cmd, e))?;

    let meta = fs::metadata(&validated).map_err(|e| IpcError::from_io(cmd, e))?;
    if !meta.is_file() {
        return Err(IpcError::not_regular_file(cmd, &validated));
    }
    if meta.len() > MAX_READ_BYTES {
        return Err(IpcError {
            code: "MT_FS_TOO_LARGE".to_string(),
            message: format!(
                "file is {} bytes, exceeds MAX_READ_BYTES ({})",
                meta.len(),
                MAX_READ_BYTES
            ),
            command: cmd.to_string(),
            planned_phase: String::new(),
        });
    }

    let bytes = fs::read(&validated).map_err(|e| IpcError::from_io(cmd, e))?;
    safe_eprintln!(
        "[FsCmd][read_binary][BLOCK_READ_FROM_DISK path={} bytes={}]",
        redact(path),
        bytes.len()
    );
    Ok(bytes)
}

/// Read file as raw bytes (binary-safe; no encoding detection).
/// Tauri 2 auto-serializes Vec<u8> → Uint8Array on the JS side.
#[tauri::command]
pub async fn mt_fs_read_binary(
    path: String,
    sec: State<'_, SecurityCtx>,
    window: WebviewWindow,
) -> Result<Vec<u8>, IpcError> {
    let command = "mt::fs::read_binary";
    let owner = fs_owner(&window, command)?;
    resolve_fs_path(&sec, &owner, &path, command, false)
        .and_then(|access| fs_read_binary_inner(access.path(command)?, access.fence()))
        .or_else(|error| read_document_image(&sec, &owner, &path, command).ok_or(error))
}

// START_BLOCK_DOCUMENT_IMAGE_READ
/// Image extensions the renderer's image loader displays.
const DOCUMENT_IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "svg", "webp", "bmp", "ico", "tif", "tiff",
];

/// The lowercase image extension of `path`, if Mark displays that kind.
pub(crate) fn document_image_extension(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    DOCUMENT_IMAGE_EXTENSIONS
        .contains(&ext.as_str())
        .then_some(ext)
}

/// True when `bytes` start like an image of kind `ext`.
pub(crate) fn has_image_signature(bytes: &[u8], ext: &str) -> bool {
    match ext {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => bytes.starts_with(&[0xFF, 0xD8, 0xFF]),
        "gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "webp" => bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP",
        "bmp" => bytes.starts_with(b"BM"),
        "ico" => bytes.starts_with(&[0, 0, 1, 0]),
        "tif" | "tiff" => bytes.starts_with(b"II*\0") || bytes.starts_with(b"MM\0*"),
        "svg" => {
            let head = &bytes[..bytes.len().min(4096)];
            head.windows(4).any(|window| window == b"<svg")
        }
        _ => false,
    }
}

/// Read an image beside a document opened as a single file. None leaves
/// the caller's original refusal in place.
fn read_document_image(
    sec: &SecurityCtx,
    owner: &EditorTarget,
    path: &str,
    command: &str,
) -> Option<Vec<u8>> {
    let image = sec
        .authorize_document_image(owner, Path::new(path), command)
        .ok()?;
    let ext = document_image_extension(&image.path)?;
    let bytes = fs_read_binary_inner(image.path.to_str()?, image.fence()).ok()?;
    if !has_image_signature(&bytes, &ext) {
        safe_eprintln!(
            "[FsCmd][read_binary][BLOCK_DOCUMENT_IMAGE_SIGNATURE path={}]",
            redact(path)
        );
        return None;
    }
    safe_eprintln!(
        "[FsCmd][read_binary][BLOCK_DOCUMENT_IMAGE path={}]",
        redact(path)
    );
    Some(bytes)
}
// END_BLOCK_DOCUMENT_IMAGE_READ

/// Inner binary write — raw bytes, no UTF-8 assumption.
pub(crate) fn fs_write_binary_inner(
    path: &str,
    data: &[u8],
    sandbox: &Path,
) -> Result<(), IpcError> {
    write_validated_bytes(path, data, sandbox, "mt::fs::write_binary", false)?;
    safe_eprintln!(
        "[FsCmd][write_binary][BLOCK_WRITE_TO_DISK path={} bytes={} fsync=true]",
        redact(path),
        data.len()
    );
    Ok(())
}

/// Write raw bytes to a file (binary-safe). Creates parent dirs if missing.
#[tauri::command]
pub async fn mt_fs_write_binary(
    path: String,
    data: Vec<u8>,
    sec: State<'_, SecurityCtx>,
    window: WebviewWindow,
) -> Result<(), IpcError> {
    let command = "mt::fs::write_binary";
    let owner = fs_owner(&window, command)?;
    let access = resolve_fs_path(&sec, &owner, &path, command, false)?;
    let editors = window.state::<EditorWindows>();
    let _reservation = reserve_file_mutation(&editors, &owner, &access, command)?;
    fs_write_binary_inner(access.path(command)?, &data, access.fence())
}

/// Inner copy — validate both paths, std::fs::copy.
#[cfg(test)]
pub(crate) fn fs_copy_inner(src: &str, dest: &str, sandbox: &Path) -> Result<(), IpcError> {
    fs_copy_between(src, dest, sandbox, sandbox)
}

fn fs_copy_between(
    src: &str,
    dest: &str,
    source_fence: &Path,
    destination_fence: &Path,
) -> Result<(), IpcError> {
    let cmd = "mt::fs::copy";

    let val_src = m010_security::check_path(source_fence, Path::new(src))
        .map_err(|e| IpcError::from_security_path(cmd, e))?;
    let val_dest = m010_security::check_path(destination_fence, Path::new(dest))
        .map_err(|e| IpcError::from_security_path(cmd, e))?;

    let meta = fs::metadata(&val_src).map_err(|e| IpcError::from_io(cmd, e))?;
    if !meta.is_file() {
        return Err(IpcError::not_regular_file(cmd, &val_src));
    }

    if let Some(parent) = val_dest.parent() {
        fs::create_dir_all(parent).map_err(|e| IpcError::from_io(cmd, e))?;
    }
    fs::copy(&val_src, &val_dest).map_err(|e| IpcError::from_io(cmd, e))?;
    safe_eprintln!(
        "[FsCmd][copy][BLOCK_COPY_DONE src={} dest={}]",
        redact(src),
        redact(dest)
    );
    Ok(())
}

/// Copy a file. Creates parent dirs for dest if missing.
#[tauri::command]
pub async fn mt_fs_copy(
    src: String,
    dest: String,
    sec: State<'_, SecurityCtx>,
    window: WebviewWindow,
) -> Result<(), IpcError> {
    let command = "mt::fs::copy";
    let owner = fs_owner(&window, command)?;
    let source = resolve_fs_path(&sec, &owner, &src, command, false)?;
    let destination = resolve_fs_path(&sec, &owner, &dest, command, false)?;
    let editors = window.state::<EditorWindows>();
    let _reservation = reserve_file_mutation(&editors, &owner, &destination, command)?;
    fs_copy_between(
        source.path(command)?, destination.path(command)?,
        source.fence(), destination.fence(),
    )
}

/// Inner move — try rename first, fallback to copy+delete on cross-device.
#[cfg(test)]
pub(crate) fn fs_move_inner(src: &str, dest: &str, sandbox: &Path) -> Result<(), IpcError> {
    fs_move_between(src, dest, sandbox, sandbox)
}

#[cfg(test)]
fn fs_move_between(
    src: &str,
    dest: &str,
    source_fence: &Path,
    destination_fence: &Path,
) -> Result<(), IpcError> {
    let cmd = "mt::fs::move";

    let val_src = m010_security::check_path(source_fence, Path::new(src))
        .map_err(|e| IpcError::from_security_path(cmd, e))?;
    let val_dest = m010_security::check_path(destination_fence, Path::new(dest))
        .map_err(|e| IpcError::from_security_path(cmd, e))?;

    move_validated_file(&val_src, &val_dest)
}

fn move_validated_file(source: &Path, destination: &Path) -> Result<(), IpcError> {
    let cmd = "mt::fs::move";
    let meta = fs::metadata(source).map_err(|e| IpcError::from_io(cmd, e))?;
    if !meta.is_file() {
        return Err(IpcError::not_regular_file(cmd, source));
    }

    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|e| IpcError::from_io(cmd, e))?;
    }

    match fs::rename(source, destination) {
        Ok(()) => {}
        Err(e) if e.raw_os_error() == Some(18/* EXDEV */) => {
            fs::copy(source, destination).map_err(|e| IpcError::from_io(cmd, e))?;
            fs::remove_file(source).map_err(|e| IpcError::from_io(cmd, e))?;
        }
        Err(e) => return Err(IpcError::from_io(cmd, e)),
    }
    safe_eprintln!(
        "[FsCmd][move][BLOCK_MOVE_DONE src={} dest={}]",
        redact(&source.to_string_lossy()),
        redact(&destination.to_string_lossy())
    );
    Ok(())
}

fn move_owned_file(
    editors: &EditorWindows,
    owner: &EditorTarget,
    source: &FileAccess,
    destination: &FileAccess,
) -> Result<(), IpcError> {
    let command = "mt::fs::move";
    let source = source.canonical(command)?;
    let destination = destination.canonical(command)?;
    let reservation = editors
        .reserve_move(owner, &source, &destination)
        .map_err(|code| mutation_error(command, code))?;
    move_validated_file(&source, &destination)?;
    reservation.commit_move();
    Ok(())
}

/// Move (rename) a file. Falls back to copy+delete on cross-device.
/// Creates parent dirs for dest if missing.
#[tauri::command]
pub async fn mt_fs_move(
    src: String,
    dest: String,
    sec: State<'_, SecurityCtx>,
    window: WebviewWindow,
) -> Result<(), IpcError> {
    let command = "mt::fs::move";
    let owner = fs_owner(&window, command)?;
    let source = resolve_fs_path(&sec, &owner, &src, command, false)?;
    let destination = resolve_fs_path(&sec, &owner, &dest, command, false)?;
    move_owned_file(&window.state::<EditorWindows>(), &owner, &source, &destination)
}

/// Path redaction for trace logs. V-M-002 marker spec calls for
/// path_redacted — we surface basename only (no parent path leaks).
fn redact(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| format!("…/{n}"))
        .unwrap_or_else(|| "…".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_HEAD: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    fn single_file_editor(doc: &Path) -> (SecurityCtx, EditorTarget) {
        use crate::m013b::state::GrantKind;
        let windows = EditorWindows::default();
        let owner = windows.reserve_editor(None).unwrap();
        let sec = SecurityCtx::default();
        sec.register_editor(&owner);
        sec.grant(&owner, doc, GrantKind::File, None).unwrap();
        (sec, owner)
    }

    #[test]
    fn document_image_beside_a_single_file_is_read_with_its_folder_fence() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("step3");
        std::fs::create_dir_all(folder.join("evidence/shade")).unwrap();
        let doc = folder.join("candidate.md");
        std::fs::write(&doc, "# doc").unwrap();
        let image = folder.join("evidence/shade/phrase.png");
        std::fs::write(&image, PNG_HEAD).unwrap();
        let (sec, owner) = single_file_editor(&doc);

        // The file grant alone still refuses the image.
        assert!(sec.authorize(&owner, &image, "test").is_err());
        let bytes = read_document_image(&sec, &owner, image.to_str().unwrap(), "test").unwrap();
        assert_eq!(bytes, PNG_HEAD);
        let granted = sec
            .authorize_document_image(&owner, &image, "test")
            .unwrap();
        assert_eq!(granted.fence(), folder.canonicalize().unwrap());
    }

    #[test]
    fn document_image_refuses_other_kinds_places_and_owners() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("docs");
        std::fs::create_dir_all(&folder).unwrap();
        let doc = folder.join("note.md");
        std::fs::write(&doc, "# doc").unwrap();
        let (sec, owner) = single_file_editor(&doc);

        // Not an image extension.
        let text = folder.join("secret.txt");
        std::fs::write(&text, "token").unwrap();
        assert!(read_document_image(&sec, &owner, text.to_str().unwrap(), "test").is_none());
        // Image extension over non-image bytes.
        let fake = folder.join("fake.png");
        std::fs::write(&fake, "token").unwrap();
        assert!(read_document_image(&sec, &owner, fake.to_str().unwrap(), "test").is_none());
        // Above the document's folder.
        let outside = root.path().join("outside.png");
        std::fs::write(&outside, PNG_HEAD).unwrap();
        assert!(read_document_image(&sec, &owner, outside.to_str().unwrap(), "test").is_none());
        let climbing = folder.join("../outside.png");
        assert!(read_document_image(&sec, &owner, climbing.to_str().unwrap(), "test").is_none());
        // Another editor holds no grant for this document.
        let windows = EditorWindows::default();
        let other = windows.reserve_editor(None).unwrap();
        sec.register_editor(&other);
        let inside = folder.join("inside.png");
        std::fs::write(&inside, PNG_HEAD).unwrap();
        assert!(read_document_image(&sec, &owner, inside.to_str().unwrap(), "test").is_some());
        assert!(read_document_image(&sec, &other, inside.to_str().unwrap(), "test").is_none());
        // Relative paths are refused.
        assert!(sec
            .authorize_document_image(&owner, Path::new("inside.png"), "test")
            .is_err());
    }

    #[cfg(unix)]
    #[test]
    fn document_image_refuses_a_symlink_that_leaves_the_folder() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("docs");
        std::fs::create_dir_all(&folder).unwrap();
        let doc = folder.join("note.md");
        std::fs::write(&doc, "# doc").unwrap();
        let outside = root.path().join("private.png");
        std::fs::write(&outside, PNG_HEAD).unwrap();
        let link = folder.join("link.png");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let (sec, owner) = single_file_editor(&doc);

        assert!(read_document_image(&sec, &owner, link.to_str().unwrap(), "test").is_none());
    }

    #[test]
    fn image_signatures_match_their_extension() {
        assert!(has_image_signature(PNG_HEAD, "png"));
        assert!(!has_image_signature(PNG_HEAD, "jpg"));
        assert!(has_image_signature(&[0xFF, 0xD8, 0xFF, 0xE0], "jpeg"));
        assert!(has_image_signature(b"GIF89a....", "gif"));
        assert!(has_image_signature(b"RIFF\0\0\0\0WEBPVP8 ", "webp"));
        assert!(!has_image_signature(b"RIFF\0\0\0\0WAVE", "webp"));
        assert!(has_image_signature(
            b"<?xml version=\"1.0\"?>\n<svg xmlns=\"\"/>",
            "svg"
        ));
        assert!(!has_image_signature(b"<html></html>", "svg"));
        assert!(!has_image_signature(b"", "png"));
        assert_eq!(
            document_image_extension(Path::new("/a/B.PNG")).as_deref(),
            Some("png")
        );
        assert!(document_image_extension(Path::new("/a/b.md")).is_none());
    }

    #[test]
    fn exclusive_document_open_preserves_an_entry_published_after_both_paths_were_validated() {
        let dir = tempfile::tempdir().unwrap();
        for (name, alias) in [
            ("exact.md", "exact.md"),
            ("Case.md", "case.md"),
            ("État.md", "E\u{301}tat.md"),
        ] {
            let first = m010_security::check_path(dir.path(), &dir.path().join(name)).unwrap();
            let second = m010_security::check_path(dir.path(), &dir.path().join(alias)).unwrap();
            assert!(!first.exists() && !second.exists(), "{name}, {alias}");

            let mut first_file = open_validated_write_target(&first, "mt::fs::write", true).unwrap();
            first_file.write_all(b"winning bytes").unwrap();
            first_file.sync_all().unwrap();

            // The final open uses the same validated paths even though the other
            // writer has now published a name in this directory.
            if second.exists() {
                let error = open_validated_write_target(&second, "mt::fs::write", true).unwrap_err();
                assert_eq!(error.code, MT_FS_DESTINATION_EXISTS, "{name}, {alias}");
                assert_eq!(std::fs::read(&second).unwrap(), b"winning bytes");
            } else {
                let mut second_file = open_validated_write_target(&second, "mt::fs::write", true).unwrap();
                second_file.write_all(b"independent name").unwrap();
                assert_eq!(std::fs::read(&second).unwrap(), b"independent name");
            }
            assert_eq!(std::fs::read(&first).unwrap(), b"winning bytes");
        }
    }

    #[test]
    fn native_file_mutation_refuses_another_editors_document_inside_a_shared_grant() {
        use crate::m001_editor_windows::OpenAdmission;
        use crate::m013b::state::GrantKind;

        let editors = EditorWindows::default();
        let owner = editors.reserve_editor(None).unwrap();
        let caller = editors.reserve_editor(None).unwrap();
        editors.mark_ready(&owner);
        editors.mark_ready(&caller);
        let grants = SecurityCtx::default();
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("shared.md");
        fs::write(&path, "baseline").unwrap();
        for editor in [&owner, &caller] {
            grants.register_editor(editor);
            grants.grant(editor, root.path(), GrantKind::Tree, None).unwrap();
        }
        let command = "mt::fs::write";
        let path = path.to_str().unwrap();
        let access = resolve_fs_path(&grants, &caller, path, command, false).unwrap();
        let canonical = m010_security::check_path(
            access.fence(), Path::new(access.path(command).unwrap()),
        ).unwrap();
        let OpenAdmission::Deliver(ticket) = editors.reserve_open(&owner, canonical).unwrap() else {
            panic!("expected a native open ticket");
        };
        let ticket = ticket.wire();
        assert!(editors.begin_adoption(&owner, &ticket));
        assert!(editors.commit_adoption(&owner, &ticket));

        let result = reserve_file_mutation(&editors, &caller, &access, command);
        assert_eq!(result.err().unwrap().code, "MT_DOCUMENT_PATH_OWNED");
        assert_eq!(fs::read_to_string(path).unwrap(), "baseline");

        assert_eq!(
            check_desktop_trash(&editors, &caller, &access).unwrap_err().code,
            "MT_DOCUMENT_PATH_OWNED"
        );
        let parent = resolve_fs_path(
            &grants, &caller, root.path().to_str().unwrap(), command, false,
        ).unwrap();
        assert_eq!(
            check_desktop_trash(&editors, &caller, &parent).unwrap_err().code,
            "MT_DOCUMENT_PATH_OWNED"
        );
        let owner_access = resolve_fs_path(&grants, &owner, path, command, false).unwrap();
        assert_eq!(
            check_desktop_trash(&editors, &owner, &owner_access).unwrap_err().code,
            "MT_FS_TRASH_UNSUPPORTED"
        );
        let _owner_write = reserve_file_mutation(&editors, &owner, &owner_access, command).unwrap();
        fs_write_inner(owner_access.path(command).unwrap(), "edited", owner_access.fence()).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "edited");
    }

    #[test]
    fn native_move_refuses_owned_targets_and_transfers_claim_only_on_success() {
        use crate::m001_editor_windows::OpenAdmission;
        use crate::m013b::state::GrantKind;

        let editors = EditorWindows::default();
        let owner = editors.reserve_editor(None).unwrap();
        let other = editors.reserve_editor(None).unwrap();
        let grants = SecurityCtx::default();
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source.md");
        let own_target = root.path().join("already-open.md");
        let foreign_target = root.path().join("foreign.md");
        let directory = root.path().join("directory.md");
        let free_target = root.path().join("renamed.md");
        fs::write(&source, "original").unwrap();
        fs::write(&own_target, "own tab").unwrap();
        fs::write(&foreign_target, "foreign tab").unwrap();
        fs::create_dir(&directory).unwrap();
        for editor in [&owner, &other] {
            grants.register_editor(editor);
            grants.grant(editor, root.path(), GrantKind::Tree, None).unwrap();
        }
        let access = |editor: &EditorTarget, path: &Path| {
            resolve_fs_path(&grants, editor, path.to_str().unwrap(), "mt::fs::move", false).unwrap()
        };
        let adopt = |editor: &EditorTarget, path: &Path| {
            let path = access(editor, path).canonical("mt::fs::move").unwrap();
            let OpenAdmission::Deliver(ticket) = editors.reserve_open(editor, path).unwrap() else {
                panic!("expected a native open ticket");
            };
            let ticket = ticket.wire();
            assert!(editors.begin_adoption(editor, &ticket));
            assert!(editors.commit_adoption(editor, &ticket));
            ticket
        };
        let ticket = adopt(&owner, &source);
        adopt(&owner, &own_target);
        adopt(&other, &foreign_target);
        let owner_source = access(&owner, &source);
        let alias = root.path().join("directory.md").join("..").join("source.md");
        let alias_source = access(&other, &alias);
        let target = access(&owner, &free_target);
        let denied = move_owned_file(&editors, &other, &alias_source, &target).unwrap_err();
        assert_eq!(denied.code, "MT_DOCUMENT_PATH_OWNED");

        for path in [&own_target, &foreign_target] {
            let denied = move_owned_file(&editors, &owner, &owner_source, &access(&owner, path)).unwrap_err();
            assert_eq!(denied.code, "MT_DOCUMENT_PATH_OWNED");
        }
        let canonical_source = owner_source.canonical("mt::fs::move").unwrap();
        assert!(move_owned_file(&editors, &owner, &owner_source, &access(&owner, &directory)).is_err());
        assert_eq!(editors.reserve_open(&other, canonical_source.clone()), Ok(OpenAdmission::Focus(owner.clone())));
        assert_eq!(fs::read_to_string(&source).unwrap(), "original");

        let canonical_target = target.canonical("mt::fs::move").unwrap();
        move_owned_file(&editors, &owner, &owner_source, &target).unwrap();
        assert!(!source.exists());
        assert_eq!(fs::read_to_string(&free_target).unwrap(), "original");
        assert_eq!(fs::read_to_string(&own_target).unwrap(), "own tab");
        assert_eq!(fs::read_to_string(&foreign_target).unwrap(), "foreign tab");
        assert_eq!(editors.reserve_open(&other, canonical_target), Ok(OpenAdmission::Focus(owner.clone())));
        assert!(matches!(editors.reserve_open(&other, canonical_source), Ok(OpenAdmission::Deliver(_))));
        assert!(editors.release_document(&owner, &ticket));
    }

    #[test]
    fn native_file_routes_keep_another_editors_paths_outside_the_caller_fence() {
        use crate::m013b::state::GrantKind;

        let editors = EditorWindows::default();
        let caller = editors.reserve_editor(None).unwrap();
        let other = editors.reserve_editor(None).unwrap();
        let grants = SecurityCtx::default();
        grants.register_editor(&caller);
        grants.register_editor(&other);
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let foreign = dir.path().join("foreign");
        let output = dir.path().join("output");
        for directory in [&source, &foreign, &output] {
            fs::create_dir(directory).unwrap();
        }
        let original = source.join("source.md");
        let protected = foreign.join("private.md");
        let destination = output.join("moved.md");
        fs::write(&original, "initial").unwrap();
        fs::write(&protected, "other window").unwrap();
        grants.grant(&caller, &source, GrantKind::Tree, None).unwrap();
        grants.grant(&caller, &output, GrantKind::Tree, None).unwrap();
        grants.grant(&other, &foreign, GrantKind::Tree, None).unwrap();

        for command in ["mt::fs::read", "mt::fs::write", "mt::fs::readdir", "mt::fs::move"] {
            assert!(resolve_fs_path(&grants, &caller, protected.to_str().unwrap(), command, true).is_err());
        }
        let read = resolve_fs_path(&grants, &caller, original.to_str().unwrap(), "mt::fs::read", true).unwrap();
        assert_eq!(fs_read_inner(read.path("mt::fs::read").unwrap(), read.fence()).unwrap(), "initial");
        let write = resolve_fs_path(&grants, &caller, original.to_str().unwrap(), "mt::fs::write", false).unwrap();
        fs_write_inner(write.path("mt::fs::write").unwrap(), "edited", write.fence()).unwrap();
        let list = resolve_fs_path(&grants, &caller, source.to_str().unwrap(), "mt::fs::readdir", true).unwrap();
        assert_eq!(fs_readdir_inner(list.path("mt::fs::readdir").unwrap(), list.fence()).unwrap(), ["source.md"]);

        let source = resolve_fs_path(&grants, &caller, original.to_str().unwrap(), "mt::fs::move", false).unwrap();
        let target = resolve_fs_path(&grants, &caller, destination.to_str().unwrap(), "mt::fs::move", false).unwrap();
        fs_move_between(
            source.path("mt::fs::move").unwrap(), target.path("mt::fs::move").unwrap(),
            source.fence(), target.fence(),
        ).unwrap();
        assert!(!original.exists());
        assert_eq!(fs::read_to_string(destination).unwrap(), "edited");
        assert_eq!(fs::read_to_string(protected).unwrap(), "other window");
    }

    use crate::m013b::error::{MT_FS_NOT_FOUND, MT_FS_PATH_DENIED};
    use std::fs::write;
    use tempfile::TempDir;

    #[cfg(unix)]
    #[test]
    fn ancestor_inward_ok() {
        let dir = TempDir::new().unwrap();
        let inside = dir.path().join("inside");
        fs::create_dir(&inside).unwrap();
        let link = dir.path().join("inward");
        std::os::unix::fs::symlink(&inside, &link).unwrap();
        for base in [&link, &inside] {
            fs_write_inner(base.join("new/note.md").to_str().unwrap(), "text", dir.path()).unwrap();
            fs_write_binary_inner(base.join("new/image.png").to_str().unwrap(), &[0, 255], dir.path()).unwrap();
            fs_mkdir_inner(base.join("new/dir").to_str().unwrap(), dir.path()).unwrap();
        }
        assert_eq!(fs::read_to_string(inside.join("new/note.md")).unwrap(), "text");
        assert_eq!(fs::read(inside.join("new/image.png")).unwrap(), [0, 255]);
        assert!(inside.join("new/dir").is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn ancestor_existing_outside_regression() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let target = outside.path().join("existing.md");
        fs::write(&target, b"untouched").unwrap();
        let link = dir.path().join("existing.md");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let text_error = fs_write_inner(link.to_str().unwrap(), "overwrite", dir.path()).unwrap_err();
        let binary_error = fs_write_binary_inner(link.to_str().unwrap(), b"overwrite", dir.path()).unwrap_err();
        assert_eq!(text_error.code, MT_FS_PATH_DENIED);
        assert_eq!(binary_error.code, MT_FS_PATH_DENIED);
        assert_eq!(fs::read(&target).unwrap(), b"untouched");
    }

    #[cfg(unix)]
    #[test]
    fn ancestor_dangling_leaf_refused() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let target = outside.path().join("not-created.md");
        let link = dir.path().join("dangling.md");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(fs_write_inner(link.to_str().unwrap(), "text", dir.path()).unwrap_err().code, MT_FS_PATH_DENIED);
        assert!(!target.exists());
        assert_eq!(fs_write_binary_inner(link.to_str().unwrap(), b"binary", dir.path()).unwrap_err().code, MT_FS_PATH_DENIED);
        assert!(!target.exists());
        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    }

    fn ctx_for(sandbox: &Path) -> SecurityCtx {
        let c = SecurityCtx::default();
        c.set_sandbox(sandbox.to_path_buf());
        c
    }

    #[test]
    fn read_write_utf8_roundtrip() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("note.md");
        fs_write_inner(target.to_str().unwrap(), "# Hello\n\nutf8 пример 🚀", dir.path()).unwrap();
        let read = fs_read_inner(target.to_str().unwrap(), dir.path()).unwrap();
        assert_eq!(read, "# Hello\n\nutf8 пример 🚀");
    }

    #[test]
    fn read_outside_sandbox_rejected_by_m010() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let target = outside.path().join("secret.txt");
        write(&target, "secret").unwrap();
        let err = fs_read_inner(target.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED, "got {err:?}");
    }

    #[test]
    fn read_nonexistent_returns_not_found() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("ghost.md");
        let err = fs_read_inner(missing.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_NOT_FOUND);
    }

    #[test]
    fn read_directory_returns_not_regular() {
        let dir = TempDir::new().unwrap();
        let err = fs_read_inner(dir.path().to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, "MT_FS_NOT_REGULAR");
    }

    #[test]
    fn read_oversized_rejected() {
        let dir = TempDir::new().unwrap();
        let big = dir.path().join("big.bin");
        // 11 MB file — over MAX_READ_BYTES
        let mut f = fs::File::create(&big).unwrap();
        let chunk = vec![0u8; 1024 * 1024];
        for _ in 0..11 {
            f.write_all(&chunk).unwrap();
        }
        drop(f);
        let err = fs_read_inner(big.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, "MT_FS_TOO_LARGE");
        assert!(err.message.contains("MAX_READ_BYTES"));
    }

    #[test]
    fn nul_byte_path_rejected_via_m010() {
        let _ctx = ctx_for(Path::new("/tmp"));
        let err = fs_read_inner("/tmp/x\0.md", Path::new("/tmp")).unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED);
    }

    #[test]
    fn readdir_returns_sorted_names() {
        let dir = TempDir::new().unwrap();
        write(dir.path().join("c.md"), "").unwrap();
        write(dir.path().join("a.md"), "").unwrap();
        write(dir.path().join("b.md"), "").unwrap();
        let names = fs_readdir_inner(dir.path().to_str().unwrap(), dir.path()).unwrap();
        assert_eq!(names, vec!["a.md", "b.md", "c.md"]);
    }

    #[test]
    fn readdir_outside_sandbox_rejected() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let err = fs_readdir_inner(outside.path().to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED);
    }

    #[test]
    fn readdir_on_missing_dir_returns_not_found() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("ghost-dir");
        let err = fs_readdir_inner(missing.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_NOT_FOUND);
    }

    #[test]
    fn mkdir_creates_nested_dirs() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("a/b/c");
        fs_mkdir_inner(target.to_str().unwrap(), dir.path()).unwrap();
        assert!(target.is_dir());
    }

    #[test]
    fn mkdir_existing_dir_is_ok() {
        let dir = TempDir::new().unwrap();
        fs_mkdir_inner(dir.path().to_str().unwrap(), dir.path()).unwrap();
    }

    #[test]
    fn mkdir_rejects_sandbox_escape() {
        let dir = TempDir::new().unwrap();
        let escape = dir.path().join("../escape");
        let err = fs_mkdir_inner(escape.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED);
    }

    #[test]
    fn unlink_removes_file_inside_sandbox() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("trash.md");
        write(&target, "x").unwrap();
        fs_unlink_inner(target.to_str().unwrap(), dir.path()).unwrap();
        assert!(!target.exists());
    }

    #[test]
    fn unlink_directory_rejected_as_not_regular() {
        let dir = TempDir::new().unwrap();
        let sub = dir.path().join("subdir");
        fs::create_dir(&sub).unwrap();
        let err = fs_unlink_inner(sub.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, "MT_FS_NOT_REGULAR");
        assert!(sub.exists(), "directory must remain untouched");
    }

    #[test]
    fn unlink_outside_sandbox_rejected() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let target = outside.path().join("evict.txt");
        write(&target, "x").unwrap();
        let err = fs_unlink_inner(target.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED);
        assert!(target.exists(), "outside file must remain");
    }

    #[test]
    fn unlink_nonexistent_returns_not_found() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("nope.md");
        let err = fs_unlink_inner(missing.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_NOT_FOUND);
    }

    #[test]
    fn stat_reports_file_size_and_mtime() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("a.txt");
        write(&target, "hello world").unwrap();
        let s = fs_stat_inner(target.to_str().unwrap(), dir.path()).unwrap();
        assert_eq!(s.size, 11);
        assert!(s.is_file);
        assert!(!s.is_directory);
        assert!(!s.is_symbolic_link);
        assert!(s.mtime_ms > 0.0);
    }

    #[test]
    fn stat_reports_directory_flag() {
        let dir = TempDir::new().unwrap();
        let s = fs_stat_inner(dir.path().to_str().unwrap(), dir.path()).unwrap();
        assert!(!s.is_file);
        assert!(s.is_directory);
        assert!(!s.is_symbolic_link);
    }

    #[test]
    fn stat_outside_sandbox_rejected() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let target = outside.path().join("secret.bin");
        write(&target, "x").unwrap();
        let err = fs_stat_inner(target.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED);
    }

    #[test]
    fn stat_nonexistent_returns_not_found() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("ghost.bin");
        let err = fs_stat_inner(missing.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_NOT_FOUND);
    }

    #[test]
    fn write_creates_parent_dirs_when_missing() {
        let dir = TempDir::new().unwrap();
        let nested = dir.path().join("a/b/c/note.md");
        fs_write_inner(nested.to_str().unwrap(), "deep", dir.path()).unwrap();
        assert!(nested.exists());
        assert_eq!(std::fs::read_to_string(&nested).unwrap(), "deep");
    }

    #[test]
    fn write_outside_sandbox_rejected() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let target = outside.path().join("intruder.md");
        let err = fs_write_inner(target.to_str().unwrap(), "x", dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED);
        assert!(!target.exists());
    }

    #[cfg(unix)]
    #[test]
    fn atomic_document_write_keeps_the_open_previous_snapshot() {
        use std::io::Read;

        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("document.md");
        let previous = b"previous complete document\n";
        let replacement = b"replacement complete document\n";
        fs::write(&destination, previous).unwrap();
        let mut existing_reader = fs::File::open(&destination).unwrap();

        fs_write_bytes_inner(destination.to_str().unwrap(), replacement, directory.path()).unwrap();

        let mut existing_snapshot = Vec::new();
        existing_reader.read_to_end(&mut existing_snapshot).unwrap();
        assert_eq!(existing_snapshot, previous);
        assert_eq!(fs::read(destination).unwrap(), replacement);
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn atomic_document_write_preserves_a_busy_windows_file_and_allows_retry() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

        let root = TempDir::new().unwrap();
        let target = root.path().join("document.md");
        fs::write(&target, b"previous").unwrap();
        let reader = fs::OpenOptions::new().read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(&target).unwrap();
        let target_name = target.to_str().unwrap();
        assert!(fs_write_bytes_inner(target_name, b"replacement", root.path()).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"previous");
        drop(reader);
        fs_write_bytes_inner(target_name, b"replacement", root.path()).unwrap();
        assert_eq!(fs::read(target).unwrap(), b"replacement");
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }

    #[test]
    fn write_overwrites_existing_file() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("note.md");
        fs_write_inner(target.to_str().unwrap(), "v1", dir.path()).unwrap();
        fs_write_inner(target.to_str().unwrap(), "v2 longer", dir.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "v2 longer");
    }

    #[test]
    fn redact_returns_basename_only() {
        assert_eq!(redact("/Users/<fixture>/folder/note.md"), "…/note.md");
        assert_eq!(redact("note.md"), "…/note.md");
        assert_eq!(redact("/"), "…");
    }

    // ── Binary read/write tests ──

    #[test]
    fn read_binary_roundtrip_preserves_bytes() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("image.png");
        let png_header: Vec<u8> = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0xFF, 0x00, 0xFE];
        std::fs::write(&target, &png_header).unwrap();
        let read = fs_read_binary_inner(target.to_str().unwrap(), dir.path()).unwrap();
        assert_eq!(read, png_header, "binary bytes must survive roundtrip");
    }

    #[test]
    fn write_binary_roundtrip_preserves_bytes() {
        let dir = TempDir::new().unwrap();
        let target = dir.path().join("output.png");
        let data: Vec<u8> = vec![0x89, 0x50, 0x4E, 0x47, 0x00, 0xFF, 0xFE, 0xFD];
        fs_write_binary_inner(target.to_str().unwrap(), &data, dir.path()).unwrap();
        let read_back = std::fs::read(&target).unwrap();
        assert_eq!(read_back, data);
    }

    #[test]
    fn read_binary_outside_sandbox_rejected() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let target = outside.path().join("secret.bin");
        std::fs::write(&target, b"secret").unwrap();
        let err = fs_read_binary_inner(target.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED);
    }

    #[test]
    fn write_binary_creates_parent_dirs() {
        let dir = TempDir::new().unwrap();
        let nested = dir.path().join("a/b/img.png");
        fs_write_binary_inner(nested.to_str().unwrap(), &[1, 2, 3], dir.path()).unwrap();
        assert_eq!(std::fs::read(&nested).unwrap(), vec![1, 2, 3]);
    }

    // ── Copy tests ──

    #[test]
    fn copy_file_within_sandbox() {
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("a.txt");
        write(&src, "copy me").unwrap();
        let dest = dir.path().join("b.txt");
        fs_copy_inner(src.to_str().unwrap(), dest.to_str().unwrap(), dir.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "copy me");
        assert!(src.exists(), "source must remain after copy");
    }

    #[test]
    fn copy_creates_parent_dirs_for_dest() {
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("a.txt");
        write(&src, "x").unwrap();
        let dest = dir.path().join("sub/deep/b.txt");
        fs_copy_inner(src.to_str().unwrap(), dest.to_str().unwrap(), dir.path()).unwrap();
        assert!(dest.exists());
    }

    #[test]
    fn copy_outside_sandbox_rejected() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let src = dir.path().join("a.txt");
        write(&src, "x").unwrap();
        let dest = outside.path().join("stolen.txt");
        let err = fs_copy_inner(src.to_str().unwrap(), dest.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED);
    }

    // ── Move tests ──

    #[test]
    fn move_renames_file_within_sandbox() {
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("old.txt");
        write(&src, "move me").unwrap();
        let dest = dir.path().join("new.txt");
        fs_move_inner(src.to_str().unwrap(), dest.to_str().unwrap(), dir.path()).unwrap();
        assert!(!src.exists(), "source must be gone after move");
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "move me");
    }

    #[test]
    fn move_creates_parent_dirs_for_dest() {
        let dir = TempDir::new().unwrap();
        let src = dir.path().join("a.txt");
        write(&src, "x").unwrap();
        let dest = dir.path().join("sub/deep/b.txt");
        fs_move_inner(src.to_str().unwrap(), dest.to_str().unwrap(), dir.path()).unwrap();
        assert!(dest.exists());
        assert!(!src.exists());
    }

    #[test]
    fn move_outside_sandbox_rejected() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let src = dir.path().join("a.txt");
        write(&src, "x").unwrap();
        let dest = outside.path().join("stolen.txt");
        let err = fs_move_inner(src.to_str().unwrap(), dest.to_str().unwrap(), dir.path()).unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED);
        assert!(src.exists(), "source must remain after rejected move");
    }

    // ── C-SEC-SAVE-HANDLE race-shape regressions (cfg(test) race_window_hook) ──
    //
    // Each test registers a path-keyed action that fires inside the writer's
    // race window (after create_dir_all, before the re-fence) and restores
    // the empty registration afterwards. The key is the exact validated path
    // the writer's first fence computes for the same request string, so
    // parallel tests on distinct TempDirs cannot cross-fire. Pre-fix writer
    // bodies (single fence, no re-fence, no hook call) make all three fail:
    // the mutation is never injected or lands outside unchallenged.

    #[cfg(unix)]
    #[test]
    fn race_leaf_outward_planted_denied() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let outside_target = outside.path().join("captive.md");
        fs::write(&outside_target, b"original").unwrap();
        let leaf = dir.path().join("sub").join("note.md");
        let key = m010_security::check_path(dir.path(), &leaf).unwrap();
        let planted_leaf = leaf.clone();
        let planted_target = outside_target.clone();
        let previous = set_race_window_hook(
            key.clone(),
            Some(std::sync::Arc::new(move || {
                std::os::unix::fs::symlink(&planted_target, &planted_leaf).unwrap();
            })),
        );
        assert!(previous.is_none(), "no other registration may hold this key");
        let result = fs_write_inner(leaf.to_str().unwrap(), "stolen", dir.path());
        let previous = set_race_window_hook(key, None);
        assert!(previous.is_some(), "registration must be restorable");
        let err = result.unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED, "got {err:?}");
        // The outside target's bytes are byte-for-byte unchanged.
        assert_eq!(fs::read(&outside_target).unwrap(), b"original");
        // No regular file exists at the requested path; the planted link
        // remains but nothing was written through it.
        let meta = fs::symlink_metadata(&leaf).unwrap();
        assert!(meta.file_type().is_symlink(), "planted link must remain");
        assert!(!meta.is_file(), "no regular file at the requested path");
        assert_eq!(fs::read(&leaf).unwrap(), b"original", "nothing written through the link");
    }

    #[cfg(unix)]
    #[test]
    fn race_ancestor_swapped_outward_denied() {
        let dir = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let outside_dir = outside.path().join("vault");
        fs::create_dir(&outside_dir).unwrap();
        fs::write(&outside_dir.join("keep.txt"), b"keep").unwrap();
        let inside_dir = dir.path().join("inside");
        fs::create_dir(&inside_dir).unwrap();
        let target = inside_dir.join("note.md");
        let key = m010_security::check_path(dir.path(), &target).unwrap();
        let planted_dir = inside_dir.clone();
        let planted_target = outside_dir.clone();
        let previous = set_race_window_hook(
            key.clone(),
            Some(std::sync::Arc::new(move || {
                // Swap the existing inside directory component for an
                // outward symlink while the writer sits in its window.
                fs::remove_dir(&planted_dir).unwrap();
                std::os::unix::fs::symlink(&planted_target, &planted_dir).unwrap();
            })),
        );
        assert!(previous.is_none(), "no other registration may hold this key");
        let result = fs_write_inner(target.to_str().unwrap(), "stolen", dir.path());
        let previous = set_race_window_hook(key, None);
        assert!(previous.is_some(), "registration must be restorable");
        let err = result.unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED, "got {err:?}");
        // The outside directory's content is unchanged and nothing was
        // created at the joined outside path.
        assert_eq!(fs::read(outside_dir.join("keep.txt")).unwrap(), b"keep");
        assert!(
            !outside_dir.join("note.md").exists(),
            "no file at the joined outside path"
        );
        // No partial file at the requested path (only the swapped link).
        assert!(fs::symlink_metadata(&inside_dir).unwrap().file_type().is_symlink());
        assert!(!target.exists(), "no partial file at the requested path");
    }

    #[cfg(unix)]
    #[test]
    fn race_leaf_inward_planted_denied() {
        // Deny-only-NEW-links semantics: an INWARD link planted inside the
        // window is denied too (the re-fence canonical result differs from
        // the first fence's validated path), while the pre-existing inward
        // links of ancestor_inward_ok keep passing unchanged because both
        // fences resolve them identically.
        let dir = TempDir::new().unwrap();
        let inside_existing = dir.path().join("existing.md");
        fs::write(&inside_existing, b"keep-me").unwrap();
        let leaf = dir.path().join("note.md");
        let key = m010_security::check_path(dir.path(), &leaf).unwrap();
        let planted_leaf = leaf.clone();
        let planted_target = inside_existing.clone();
        let previous = set_race_window_hook(
            key.clone(),
            Some(std::sync::Arc::new(move || {
                std::os::unix::fs::symlink(&planted_target, &planted_leaf).unwrap();
            })),
        );
        assert!(previous.is_none(), "no other registration may hold this key");
        let result = fs_write_inner(leaf.to_str().unwrap(), "stolen", dir.path());
        let previous = set_race_window_hook(key, None);
        assert!(previous.is_some(), "registration must be restorable");
        let err = result.unwrap_err();
        assert_eq!(err.code, MT_FS_PATH_DENIED, "got {err:?}");
        // The inward target is untouched: no bytes were written through the
        // planted link and no partial file appeared at the requested path.
        assert_eq!(fs::read(&inside_existing).unwrap(), b"keep-me");
        assert!(fs::symlink_metadata(&leaf).unwrap().file_type().is_symlink());
        assert_eq!(fs::read(&leaf).unwrap(), b"keep-me", "nothing written through the link");
    }
}
