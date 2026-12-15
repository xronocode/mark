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
//   - C-LOCAL-IMAGE-ACCESS: read-only image admission in the folder of a document opened as a single file.
//   - C-EDITOR-MULTIWINDOW T-004: distinguish native tree grants when saving editor sessions.
//   - 2026-04-28 B2-step-2: initial container.

use crate::m001_editor_windows::EditorTarget;
use crate::m010_security;
use crate::m013b::error::{IpcError, MT_FS_PATH_DENIED};
use crate::m047_bookmarks::BookmarkAccess;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum GrantKind {
    File,
    Tree,
}

struct PathGrant {
    path: PathBuf,
    kind: GrantKind,
    _bookmark: Option<Arc<BookmarkAccess>>,
}

pub(crate) struct GrantedPath {
    pub(crate) path: PathBuf,
    grant: Arc<PathGrant>,
}

impl GrantedPath {
    pub(crate) fn fence(&self) -> &Path {
        &self.grant.path
    }

    pub(crate) fn permits_tree_restore(&self) -> bool {
        self.grant.kind == GrantKind::Tree
    }
}

pub(crate) struct WorkspaceAccess {
    pub(crate) path: PathBuf,
    grants: Vec<Arc<PathGrant>>,
    _legacy_bookmark: Option<BookmarkAccess>,
}

impl WorkspaceAccess {
    pub(crate) fn permits_event(&self, path: &Path) -> bool {
        path.starts_with(&self.path)
            && (self.grants.is_empty()
                || self.grants.iter().any(|grant| match grant.kind {
                    GrantKind::File => grant.path == path,
                    GrantKind::Tree => path.starts_with(&grant.path),
                }))
    }
}

#[derive(Default)]
struct EditorAccess {
    grants: Vec<Arc<PathGrant>>,
    walks: HashMap<PathBuf, Arc<AtomicBool>>,
}

/// Active workspace sandbox. Wrapped in Mutex because Tauri's State<'_, T>
/// requires Send+Sync; PathBuf alone is Send+Sync but mutating it from
/// multiple commands requires interior mutability.
pub struct SecurityCtx {
    sandbox: Mutex<PathBuf>,
    editors: Mutex<HashMap<EditorTarget, EditorAccess>>,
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
        if let Some(editor) = retired {
            for active in editor.walks.values() {
                active.store(false, Ordering::Release);
            }
        }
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
        self.store_grant(owner, path, kind, bookmark.map(Arc::new))
    }

    pub(crate) fn retain_open_file(
        &self,
        owner: &EditorTarget,
        canonical: PathBuf,
        existing: Option<&GrantedPath>,
        reopened: Option<BookmarkAccess>,
    ) -> Result<(), IpcError> {
        let lease = existing
            .and_then(|scope| scope.grant._bookmark.clone())
            .or_else(|| reopened.filter(BookmarkAccess::is_scoped).map(Arc::new));
        self.store_grant(owner, canonical, GrantKind::File, lease)
            .map(drop)
    }

    fn store_grant(
        &self,
        owner: &EditorTarget,
        path: PathBuf,
        kind: GrantKind,
        bookmark: Option<Arc<BookmarkAccess>>,
    ) -> Result<PathBuf, IpcError> {
        let grant = Arc::new(PathGrant {
            path: path.clone(),
            kind,
            _bookmark: bookmark,
        });
        let mut editors = self.editors.lock().expect("Editor grants poisoned");
        let grants = &mut editors
            .get_mut(owner)
            .ok_or_else(|| denied("fs grant"))?
            .grants;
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
            .and_then(|editor| {
                editor
                    .grants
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

    /// Read-only image access beside a document opened as a single file:
    /// an image in the document's folder or a subfolder is admitted with
    /// that folder as its fence. A document at the filesystem root admits
    /// nothing; callers still verify the image bytes.
    pub(crate) fn authorize_document_image(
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
        if crate::m013b::fs::document_image_extension(&path).is_none() {
            return Err(denied(command));
        }
        let editors = self.editors.lock().expect("Editor grants poisoned");
        let folder = editors
            .get(owner)
            .and_then(|editor| {
                editor
                    .grants
                    .iter()
                    .filter(|entry| entry.kind == GrantKind::File)
                    .filter_map(|entry| entry.path.parent())
                    .filter(|folder| folder.parent().is_some() && path.starts_with(folder))
                    .max_by_key(|folder| folder.as_os_str().len())
                    .map(Path::to_path_buf)
            })
            .ok_or_else(|| denied(command))?;
        Ok(GrantedPath {
            path,
            grant: Arc::new(PathGrant {
                path: folder,
                kind: GrantKind::Tree,
                _bookmark: None,
            }),
        })
    }

    pub(crate) fn workspace_access(
        &self,
        owner: &EditorTarget,
        requested: &str,
        allow_file_parent: bool,
        command: &str,
    ) -> Result<WorkspaceAccess, IpcError> {
        let requested_path = Path::new(requested);
        if !requested_path.is_absolute() && owner.label() != "main" {
            return Err(denied(command));
        }

        if requested_path.is_absolute() {
            match m010_security::check_path(Path::new("/"), requested_path) {
                Ok(path) => {
                    let editors = self.editors.lock().expect("Editor grants poisoned");
                    let editor = editors.get(owner).ok_or_else(|| denied(command))?;
                    let grants: Vec<_> = editor
                        .grants
                        .iter()
                        .filter(|grant| match grant.kind {
                            GrantKind::Tree => path.starts_with(&grant.path),
                            GrantKind::File => {
                                allow_file_parent && grant.path.parent() == Some(path.as_path())
                            }
                        })
                        .cloned()
                        .collect();
                    if !grants.is_empty() {
                        return Ok(WorkspaceAccess {
                            path,
                            grants,
                            _legacy_bookmark: None,
                        });
                    }
                }
                Err(error) if owner.label() != "main" => {
                    return Err(IpcError::from_security_path(command, error));
                }
                Err(_) => {}
            }
        }

        // Primary compatibility remains until all native open and restore
        // routes have migrated to explicit grants.
        if owner.label() != "main" {
            return Err(denied(command));
        }
        let bookmark = crate::m047_bookmarks::ensure_access(requested);
        let path = m010_security::check_path(&self.sandbox(), requested_path)
            .map_err(|error| IpcError::from_security_path(command, error))?;
        Ok(WorkspaceAccess {
            path,
            grants: Vec::new(),
            _legacy_bookmark: Some(bookmark),
        })
    }

    pub(crate) fn begin_walk(&self, owner: &EditorTarget, root: &Path) -> Option<Arc<AtomicBool>> {
        let mut editors = self.editors.lock().expect("Editor grants poisoned");
        let editor = editors.get_mut(owner)?;
        let active = Arc::new(AtomicBool::new(true));
        if let Some(previous) = editor.walks.insert(root.to_owned(), active.clone()) {
            previous.store(false, Ordering::Release);
        }
        Some(active)
    }

    pub(crate) fn finish_walk(&self, owner: &EditorTarget, root: &Path, lease: &Arc<AtomicBool>) {
        let mut editors = self.editors.lock().expect("Editor grants poisoned");
        if let Some(editor) = editors.get_mut(owner) {
            if editor
                .walks
                .get(root)
                .is_some_and(|current| Arc::ptr_eq(current, lease))
            {
                editor.walks.remove(root);
            }
        }
    }

    pub(crate) fn stop_walk(&self, owner: &EditorTarget, requested: &Path) {
        let root = m010_security::check_path(Path::new("/"), requested)
            .unwrap_or_else(|_| requested.to_owned());
        let mut editors = self.editors.lock().expect("Editor grants poisoned");
        if let Some(editor) = editors.get_mut(owner) {
            if let Some(active) = editor.walks.remove(&root) {
                active.store(false, Ordering::Release);
            }
        }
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
