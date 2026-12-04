// MODULE_CONTRACT
//   PURPOSE: SecurityCtx holds native path grants owned by each editor lifetime,
//            and the legacy sandbox used by compatibility routes.
//            Until M-005 (B3 step-1) wires "Open Folder" → set sandbox,
//            the default is "/" which permits any absolute path
//            (M-010 still catches NUL/overlong/symlink-escape — those
//            are absolute-safety, not sandbox-relative).
//   SCOPE:   Owner-specific grant selection, canonical path admission and
//            access leases held through filesystem operations.
//   DEPENDS: stdlib + std::sync::Mutex for interior mutability behind
//            Tauri's State<'_, T> requirement.
//   LINKS:   .grace/graph/runtime.xml M-013 (PhaseRef Phase-B2) step-2;
//            .grace/graph/runtime.xml M-013-B state holder;
//            M-010 mt-security check_path consumer;
//            M-005 mt-prefs (B3 step-1) sets the sandbox via menu/prefs.
//   STATUS:  Phase-B2 step-2 stub-shipped with permissive default.
//
// CHANGE_SUMMARY:
//   - 2026-04-28 B2-step-2: initial container.

use crate::m001_editor_windows::EditorTarget;
use crate::m010_security;
use crate::m013b::error::{IpcError, MT_FS_PATH_DENIED};
use crate::m047_bookmarks::BookmarkAccess;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GrantKind {
    File,
    Tree,
}

struct PathGrant {
    path: PathBuf,
    kind: GrantKind,
    _bookmark: Option<BookmarkAccess>,
}

pub(crate) struct GrantedPath {
    pub(crate) path: PathBuf,
    grant: Arc<PathGrant>,
}

impl GrantedPath {
    pub(crate) fn fence(&self) -> &Path {
        &self.grant.path
    }
}

/// Active workspace sandbox. Wrapped in Mutex because Tauri's State<'_, T>
/// requires Send+Sync; PathBuf alone is Send+Sync but mutating it from
/// multiple commands requires interior mutability.
pub struct SecurityCtx {
    sandbox: Mutex<PathBuf>,
    editors: Mutex<HashMap<EditorTarget, Vec<Arc<PathGrant>>>>,
}

impl Default for SecurityCtx {
    /// Permissive default: "/" lets every absolute path pass M-010's
    /// sandbox-prefix check. NUL/overlong/symlink-escape still
    /// enforced — those are absolute-safety guards, not workspace-
    /// relative. M-005 (B3 step-1) tightens this when "Open Folder"
    /// resolves a real workspace root.
    fn default() -> Self {
        Self {
            sandbox: Mutex::new(PathBuf::from("/")),
            editors: Mutex::new(HashMap::new()),
        }
    }
}

impl SecurityCtx {
    pub(crate) fn register_editor(&self, owner: &EditorTarget) {
        self.editors
            .lock()
            .expect("Editor grants poisoned")
            .entry(owner.clone())
            .or_default();
    }

    pub(crate) fn remove_editor(&self, owner: &EditorTarget) {
        let retired = self
            .editors
            .lock()
            .expect("Editor grants poisoned")
            .remove(owner);
        drop(retired);
    }

    /// Called by trusted native grant sources, with the picked path and
    /// any successfully restored bookmark access for that selection.
    pub(crate) fn grant(
        &self,
        owner: &EditorTarget,
        selected: &Path,
        kind: GrantKind,
        bookmark: Option<BookmarkAccess>,
    ) -> Result<PathBuf, IpcError> {
        if !selected.is_absolute() {
            return Err(denied("fs grant"));
        }
        let path = m010_security::check_path(Path::new("/"), selected)
            .map_err(|error| IpcError::from_security_path("fs grant", error))?;
        let grant = Arc::new(PathGrant {
            path: path.clone(),
            kind,
            _bookmark: bookmark,
        });
        let mut editors = self.editors.lock().expect("Editor grants poisoned");
        let grants = editors.get_mut(owner).ok_or_else(|| denied("fs grant"))?;
        if let Some(existing) = grants
            .iter_mut()
            .find(|existing| existing.path == path && existing.kind == kind)
        {
            // Preserve native access if the duplicate carries no new lease.
            if grant._bookmark.is_some() && existing._bookmark.is_none() {
                *existing = grant;
            }
        } else {
            grants.push(grant);
        }
        Ok(path)
    }

    pub(crate) fn authorize(
        &self,
        owner: &EditorTarget,
        requested: &Path,
        command: &str,
    ) -> Result<GrantedPath, IpcError> {
        if !requested.is_absolute() {
            return Err(denied(command));
        }
        let path = m010_security::check_path(Path::new("/"), requested)
            .map_err(|error| IpcError::from_security_path(command, error))?;
        let editors = self.editors.lock().expect("Editor grants poisoned");
        let grant = editors
            .get(owner)
            .and_then(|grants| {
                grants
                    .iter()
                    .filter(|entry| match entry.kind {
                        GrantKind::File => path == entry.path,
                        GrantKind::Tree => path.starts_with(&entry.path),
                    })
                    .max_by_key(|entry| entry.path.as_os_str().len())
            })
            .cloned()
            .ok_or_else(|| denied(command))?;
        Ok(GrantedPath { path, grant })
    }

    /// Read the current sandbox. Returns a clone (PathBuf is cheap; we
    /// avoid lifetime issues across the State boundary).
    pub fn sandbox(&self) -> PathBuf {
        self.sandbox
            .lock()
            .expect("SecurityCtx mutex poisoned")
            .clone()
    }

    /// Update the sandbox. Called by M-005 when "Open Folder" resolves
    /// a new workspace root (Phase-B3 step-1). #[allow(dead_code)]
    /// because production wiring lands in B3 — tests use it today.
    #[allow(dead_code)]
    pub fn set_sandbox(&self, new_root: PathBuf) {
        let mut guard = self.sandbox.lock().expect("SecurityCtx mutex poisoned");
        safe_eprintln!(
            "[m013b][state][BLOCK_SANDBOX_UPDATED old={} new={}]",
            guard.display(),
            new_root.display()
        );
        *guard = new_root;
    }
}

fn denied(command: &str) -> IpcError {
    IpcError {
        code: MT_FS_PATH_DENIED.into(),
        message: "The editor has no access grant for this path".into(),
        command: command.into(),
        planned_phase: String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_sandbox_is_root() {
        let ctx = SecurityCtx::default();
        assert_eq!(ctx.sandbox(), PathBuf::from("/"));
    }

    #[test]
    fn set_sandbox_updates() {
        let ctx = SecurityCtx::default();
        ctx.set_sandbox(PathBuf::from("/Users/<fixture>/work"));
        assert_eq!(ctx.sandbox(), PathBuf::from("/Users/<fixture>/work"));
    }

    #[test]
    fn sandbox_clone_independent_of_internal_mutex() {
        let ctx = SecurityCtx::default();
        let snap1 = ctx.sandbox();
        ctx.set_sandbox(PathBuf::from("/tmp"));
        let snap2 = ctx.sandbox();
        assert_eq!(snap1, PathBuf::from("/")); // first snapshot unchanged
        assert_eq!(snap2, PathBuf::from("/tmp"));
    }
}
