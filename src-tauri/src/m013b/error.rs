// MODULE_CONTRACT
//   PURPOSE: Structured error envelope for M-013-B stubs. Every Phase-B1
//            stub command returns this shape on Err so the M-013-A
//            renderer-side mapInvokeError() can route MT_NOT_IMPLEMENTED
//            distinctly from real validation/timeout/unknown-command errors.
//   SCOPE:   error type only — no command logic.
//   DEPENDS: serde (Serialize) so Tauri can JSON-serialize Err to renderer.
//   LINKS:   M-013-B runtime façade; V-M-013-B verification.
//   STATUS:  Phase-B1 stub. Real impls (B2/B3) will define their own
//            error variants and may shadow this with richer types.
//
// CHANGE_SUMMARY:
//   - 2026-04-28 B1-step-6: initial stub. IpcError + MT_NOT_IMPLEMENTED.
//   - 2026-04-28 B2-step-2: added MT_FS_PATH_DENIED, MT_FS_NOT_FOUND,
//     MT_FS_PERM_DENIED, MT_FS_NOT_REGULAR, MT_FS_IO codes + factory
//     constructors for M-002 fs commands. Renderer M-013-A mapInvokeError
//     branches on `code` to surface different UX (toast vs path dialog).
//   - C-FS-SAVE-FAILURE-GUIDANCE T-001: from_write_io classifies document write failures (disk full,
//     read-only, locked, folder at the target); from_io is unchanged.

use crate::m010_security::SecurityError;
use serde::Serialize;

/// Stable error code returned by every M-013-B stub command.
/// Renderer matches on this string in M-013-A's mapInvokeError().
/// allow(dead_code) — B1 stubs replaced by B2 real impls; B3 will reuse
/// for M-005/006/007/008/009 stubs (mt-prefs, mt-shortcuts, mt-spell,
/// mt-fonts, mt-menu).
#[allow(dead_code)]
pub const MT_NOT_IMPLEMENTED: &str = "MT_NOT_IMPLEMENTED";

/// M-002 / M-003 / M-004 error codes. Stable strings: telemetry +
/// renderer match on these literals.
pub const MT_FS_PATH_DENIED: &str = "MT_FS_PATH_DENIED";
pub const MT_FS_NOT_FOUND: &str = "MT_FS_NOT_FOUND";
pub const MT_FS_PERM_DENIED: &str = "MT_FS_PERM_DENIED";
pub const MT_FS_NOT_REGULAR: &str = "MT_FS_NOT_REGULAR";
pub const MT_FS_IO: &str = "MT_FS_IO";
pub const MT_FS_WRITE_DURABILITY_UNCERTAIN: &str = "MT_FS_WRITE_DURABILITY_UNCERTAIN";
// C-FS-SAVE-FAILURE-GUIDANCE: classes of a failed document write. Only the
// writer constructor `from_write_io` produces them; `from_io` is unchanged.
pub const MT_FS_DISK_FULL: &str = "MT_FS_DISK_FULL";
pub const MT_FS_READ_ONLY: &str = "MT_FS_READ_ONLY";
pub const MT_FS_LOCKED: &str = "MT_FS_LOCKED";
pub const MT_FS_IS_DIRECTORY: &str = "MT_FS_IS_DIRECTORY";

/// Message of the refusal to replace a file that has other hard links. The
/// document save boundary recognizes it to show a dedicated notice.
pub const HARD_LINK_REFUSAL: &str = "Atomic saving cannot preserve the existing hard links";

/// The process runs in an App Sandbox container (Mac App Store build).
pub fn app_sandboxed() -> bool {
    std::env::var_os("APP_SANDBOX_CONTAINER_ID").is_some()
}

// START_CONTRACT: classify_write_failure
//   PURPOSE: Name the class of a failed document write from its error kind and raw OS code.
//   INPUTS: error kind, raw OS code when present, and whether the code is a Windows system error.
//   OUTPUTS: one of the classified MT_FS_* codes, or None when the failure is not classified.
// END_CONTRACT: classify_write_failure
pub(crate) fn classify_write_failure(
    kind: std::io::ErrorKind,
    raw: Option<i32>,
    windows: bool,
) -> Option<&'static str> {
    use std::io::ErrorKind;
    match kind {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => return Some(MT_FS_DISK_FULL),
        ErrorKind::ReadOnlyFilesystem => return Some(MT_FS_READ_ONLY),
        ErrorKind::IsADirectory => return Some(MT_FS_IS_DIRECTORY),
        _ => {}
    }
    let raw = raw?;
    if windows {
        return match raw {
            // ERROR_HANDLE_DISK_FULL, ERROR_DISK_FULL
            39 | 112 => Some(MT_FS_DISK_FULL),
            // ERROR_WRITE_PROTECT
            19 => Some(MT_FS_READ_ONLY),
            // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION, ERROR_USER_MAPPED_FILE
            32 | 33 | 1224 => Some(MT_FS_LOCKED),
            _ => None,
        };
    }
    // Linux and macOS errno values: ENOSPC, EDQUOT, EROFS, EISDIR.
    let (enospc, edquot, erofs, eisdir) = if cfg!(target_os = "linux") {
        (28, 122, 30, 21)
    } else {
        (28, 69, 30, 21)
    };
    match raw {
        code if code == enospc || code == edquot => Some(MT_FS_DISK_FULL),
        code if code == erofs => Some(MT_FS_READ_ONLY),
        code if code == eisdir => Some(MT_FS_IS_DIRECTORY),
        _ => None,
    }
}

/// Structured error envelope. Tauri serializes this to JSON for the
/// renderer; M-013-A's invoke.ts maps it to an IpcError with the
/// preserved code field.
#[derive(Serialize, Debug, Clone, PartialEq, Eq)]
pub struct IpcError {
    /// Stable code. Currently only MT_NOT_IMPLEMENTED until B2 ships
    /// real impls; B2 may add MT_FS_PATH_DENIED, MT_SEARCH_CANCELLED,
    /// etc.
    pub code: String,
    /// Human-readable message — never the only signal; renderer should
    /// match on `code`, not `message`.
    pub message: String,
    /// Channel name being invoked (e.g. "mt::fs::read"). Lets the
    /// renderer know which command was rejected even if the call
    /// site lost the context.
    pub command: String,
    /// Phase identifier when the real impl is expected to land
    /// (e.g. "B2-step-2" for M-002 fs commands).
    pub planned_phase: String,
}

impl IpcError {
    /// Construct a not-implemented error for a stub command.
    /// `command` is the M-013-A-side channel name (with `mt::` prefix);
    /// `planned_phase` is the dev-plan phase reference (e.g. "B2-step-2").
    /// allow(dead_code) — see MT_NOT_IMPLEMENTED const above.
    #[allow(dead_code)]
    pub fn not_implemented(command: &str, planned_phase: &str) -> Self {
        Self {
            code: MT_NOT_IMPLEMENTED.to_string(),
            message: format!(
                "command '{command}' has no Phase-B1 implementation; will be wired in Phase-{planned_phase}"
            ),
            command: command.to_string(),
            planned_phase: planned_phase.to_string(),
        }
    }

    /// M-010 path-validation rejection. Maps every SecurityError variant
    /// to MT_FS_PATH_DENIED with the underlying reason embedded in the
    /// message — preserves diagnostic info without exposing internal
    /// variants to the renderer.
    pub fn from_security_path(command: &str, sec_err: SecurityError) -> Self {
        Self {
            code: MT_FS_PATH_DENIED.to_string(),
            message: format!("{sec_err}"),
            command: command.to_string(),
            planned_phase: String::new(),
        }
    }

    /// std::io::Error → typed IpcError. Maps NotFound / PermissionDenied
    /// to dedicated codes; everything else → generic MT_FS_IO. Caller
    /// supplies command name for trace correlation.
    pub fn from_io(command: &str, io_err: std::io::Error) -> Self {
        use std::io::ErrorKind;
        let code = match io_err.kind() {
            ErrorKind::NotFound => MT_FS_NOT_FOUND,
            ErrorKind::PermissionDenied => MT_FS_PERM_DENIED,
            _ => MT_FS_IO,
        };
        Self {
            code: code.to_string(),
            message: io_err.to_string(),
            command: command.to_string(),
            planned_phase: String::new(),
        }
    }

    /// Document write failure → typed IpcError. Classified failures (disk full,
    /// read-only location, locked file, folder at the target) get their own code;
    /// every other error is exactly what `from_io` returns.
    pub fn from_write_io(command: &str, io_err: std::io::Error) -> Self {
        match classify_write_failure(io_err.kind(), io_err.raw_os_error(), cfg!(windows)) {
            Some(code) => Self {
                code: code.to_string(),
                message: io_err.to_string(),
                command: command.to_string(),
                planned_phase: String::new(),
            },
            None => Self::from_io(command, io_err),
        }
    }

    /// The complete replacement is visible, but its directory metadata could not be synced.
    pub fn uncertain_write_durability(command: &str, source: std::io::Error) -> Self {
        Self {
            code: MT_FS_WRITE_DURABILITY_UNCERTAIN.into(),
            message: format!("The new file is complete, but saving could not confirm durability: {source}"),
            command: command.into(),
            planned_phase: String::new(),
        }
    }

    /// A folder occupies the document path.
    pub fn target_is_directory(command: &str, path: &std::path::Path) -> Self {
        Self {
            code: MT_FS_IS_DIRECTORY.to_string(),
            message: format!("{} is a folder", path.display()),
            command: command.to_string(),
            planned_phase: String::new(),
        }
    }

    /// Non-regular file (FIFO, socket, device, directory when expected
    /// regular). V-M-002 ec stable code.
    pub fn not_regular_file(command: &str, path: &std::path::Path) -> Self {
        Self {
            code: MT_FS_NOT_REGULAR.to_string(),
            message: format!("{} is not a regular file", path.display()),
            command: command.to_string(),
            planned_phase: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Error, ErrorKind};

    #[test]
    fn write_failure_classes_cover_unix_and_windows_codes() {
        let unix = |raw| classify_write_failure(ErrorKind::Other, Some(raw), false);
        assert_eq!(unix(28), Some(MT_FS_DISK_FULL));
        assert_eq!(unix(30), Some(MT_FS_READ_ONLY));
        assert_eq!(unix(21), Some(MT_FS_IS_DIRECTORY));
        assert_eq!(unix(13), None);
        let windows = |raw| classify_write_failure(ErrorKind::Other, Some(raw), true);
        assert_eq!(windows(112), Some(MT_FS_DISK_FULL));
        assert_eq!(windows(39), Some(MT_FS_DISK_FULL));
        assert_eq!(windows(19), Some(MT_FS_READ_ONLY));
        assert_eq!(windows(32), Some(MT_FS_LOCKED));
        assert_eq!(windows(33), Some(MT_FS_LOCKED));
        assert_eq!(windows(5), None);
        assert_eq!(classify_write_failure(ErrorKind::StorageFull, None, false), Some(MT_FS_DISK_FULL));
        assert_eq!(classify_write_failure(ErrorKind::QuotaExceeded, None, true), Some(MT_FS_DISK_FULL));
        assert_eq!(classify_write_failure(ErrorKind::ReadOnlyFilesystem, None, false), Some(MT_FS_READ_ONLY));
        assert_eq!(classify_write_failure(ErrorKind::IsADirectory, None, false), Some(MT_FS_IS_DIRECTORY));
        assert_eq!(classify_write_failure(ErrorKind::Other, None, false), None);
    }

    #[test]
    fn write_failure_keeps_unclassified_errors_on_the_existing_codes() {
        let denied = IpcError::from_write_io("w", Error::from(ErrorKind::PermissionDenied));
        assert_eq!(denied.code, MT_FS_PERM_DENIED);
        let missing = IpcError::from_write_io("w", Error::from(ErrorKind::NotFound));
        assert_eq!(missing.code, MT_FS_NOT_FOUND);
        let other = IpcError::from_write_io("w", Error::other("boom"));
        assert_eq!(other, IpcError::from_io("w", Error::other("boom")));
        assert_eq!(IpcError::from_write_io("w", Error::from(ErrorKind::StorageFull)).code, MT_FS_DISK_FULL);
        #[cfg(unix)]
        assert_eq!(
            IpcError::from_write_io("w", Error::from_raw_os_error(rustix::io::Errno::ROFS.raw_os_error())).code,
            MT_FS_READ_ONLY
        );
    }

    #[test]
    fn not_implemented_carries_stable_fields() {
        let e = IpcError::not_implemented("mt::fs::read", "B2-step-2");
        assert_eq!(e.code, "MT_NOT_IMPLEMENTED");
        assert_eq!(e.command, "mt::fs::read");
        assert_eq!(e.planned_phase, "B2-step-2");
        assert!(e.message.contains("mt::fs::read"));
        assert!(e.message.contains("B2-step-2"));
    }

    #[test]
    fn serializes_to_canonical_json_shape() {
        let e = IpcError::not_implemented("mt::search::spawn", "B2-step-4");
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(json["code"], "MT_NOT_IMPLEMENTED");
        assert_eq!(json["command"], "mt::search::spawn");
        assert_eq!(json["planned_phase"], "B2-step-4");
        assert!(json["message"].is_string());
    }

    #[test]
    fn equality_is_value_based() {
        let a = IpcError::not_implemented("mt::fs::read", "B2-step-2");
        let b = IpcError::not_implemented("mt::fs::read", "B2-step-2");
        assert_eq!(a, b);
    }
}
