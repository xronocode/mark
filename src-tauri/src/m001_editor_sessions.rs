// FILE: src-tauri/src/m001_editor_sessions.rs
// START_MODULE_CONTRACT
//   PURPOSE: Persist owned editor session metadata in the atomic preference store.
//   SCOPE: Stable session IDs, revision-checked writes, legacy projection and hydration.
//          Store paths and format choices only. Live buffers and draft text stay in editors.
//   DEPENDS: m001_editor_windows, m005_prefs, m010_security, m013b,
//            m014_encoding, m047_bookmarks, serde, serde_json, tauri.
//   LINKS: M-001, M-005, V-M-001, V-M-005; C-EDITOR-MULTIWINDOW T-004.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   SESSION_KEY - Private versioned session envelope key.
//   EditorSessionSnapshot - Paths and saved format choices from one editor.
//   EditorSessionSnapshot::retain_native_paths - Keep restorable paths backed by the native lifetime.
//   EditorSessions - Serializes revision admission through the durable preference update.
//   EditorSessions::profile_seed - Read the persisted primary ID and focus base during boot.
//   EditorSessions::read_preferences - Read session projections only in the addressed editor.
//   is_session_preference - Check keys reserved for owned native sessions.
//   EditorSessions::commit - Validate an editor revision and atomically merge its record.
//   mt_commit_editor_session - Persist a snapshot from its native calling editor.
//   EditorSessions::freeze_boot_profile - Capture the launch generation before any autosave.
//   EditorSessions::take_boot_recovery_notice - Deliver one startup warning to the primary editor.
//   SessionRestoreResult - Count opened documents, folders and skipped entries.
//   mt_editor_restore_offer - Describe the frozen offer for the primary Welcome screen.
//   mt_restore_editor_profile - Restore saved editor identities with one final focus.
//   mt_confirm_editor_restore_folders - Confirm folder adoption from a correlated destination editor.
//   EditorSessions::commit_app_quit - Persist one complete set of validated native Quit participants.
//   EditorSessions::remove_closed_editor - Retire a separately closed editor and remove its saved record.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - C-EDITOR-MULTIWINDOW: verify browser fixture parity for local sessions and the primary legacy projection.
//   - C-EDITOR-MULTIWINDOW T-004: persist restorable paths only with native editor authority.
//   - C-EDITOR-MULTIWINDOW T-004: report an unreadable boot profile to the primary editor.
//   LAST_CHANGE: C-EDITOR-MULTIWINDOW T-004, repair an unreadable envelope with its private backup in the same transaction.
// END_CHANGE_SUMMARY

use crate::m001_editor_windows::{EditorTarget, EditorWindows};
use crate::m005_prefs::{PrefsEntry, PrefsState};
use crate::m013b::SecurityCtx;
use crate::m014_encoding::{validate_document_format, DocumentFormat};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use tauri::Manager;
use crate::m_v1_compat::{restore_saved_document, select_restored_document, focus_opened_editor, OpenedDocument};

pub(crate) const SESSION_KEY: &str = "editorSessionsV1";
const SESSION_RECOVERY_KEY: &str = "editorSessionsRecovery";
pub(crate) const SESSION_RECOVERY_NOTICE_KEY: &str = "editorSessionRecoveryPending";
const TABS: &str = "lastSessionTabs";
const ACTIVE: &str = "lastSessionActive";
const FOLDERS: &str = "lastSessionFolders";
const FORMATS: &str = "lastSessionFormats";
const SESSION_VERSION: u32 = 1;

const LEGACY_KEYS: [&str; 4] = [TABS, ACTIVE, FOLDERS, FORMATS];

pub(crate) fn is_session_preference(key: &str) -> bool {
    matches!(key, SESSION_KEY | SESSION_RECOVERY_KEY | SESSION_RECOVERY_NOTICE_KEY) || LEGACY_KEYS.contains(&key)
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionFormat {
    pathname: String,
    format: DocumentFormat,
    dirty: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct EditorSessionSnapshot {
    tabs: Vec<String>,
    active: Option<String>,
    folders: Vec<String>,
    formats: Vec<SessionFormat>,
}

impl EditorSessionSnapshot {
    fn paths_are_valid(paths: &[String]) -> bool {
        let mut seen = HashSet::new();
        paths.iter().all(|path| {
            Path::new(path).is_absolute() && !path.contains('\0') && seen.insert(path)
        })
    }

    fn validate(&self) -> Result<(), &'static str> {
        if !Self::paths_are_valid(&self.tabs)
            || !Self::paths_are_valid(&self.folders)
            || self.active.as_ref().is_some_and(|active| !self.tabs.contains(active))
        {
            return Err("MT_EDITOR_SESSION_INVALID");
        }
        let mut formatted = HashSet::new();
        if self.formats.iter().any(|entry| {
            !self.tabs.contains(&entry.pathname)
                || !formatted.insert(&entry.pathname)
                || validate_document_format(&entry.format).is_err()
        }) {
            return Err("MT_EDITOR_SESSION_INVALID");
        }
        Ok(())
    }

    pub(crate) fn retain_native_paths(
        mut self,
        security: &SecurityCtx,
        windows: &EditorWindows,
        editor: &EditorTarget,
    ) -> Result<Self, &'static str> {
        self.validate()?;
        let command = "editor session";
        self.tabs.retain(|pathname| {
            let path = Path::new(pathname);
            security.authorize(editor, path, command).is_ok()
                || crate::m010_security::check_path(Path::new("/"), path).is_ok_and(|canonical| {
                    windows.adopted_owner(&canonical).as_ref() == Some(editor)
                })
        });
        if self.active.as_ref().is_some_and(|active| !self.tabs.contains(active)) {
            self.active = None;
        }
        self.formats.retain(|entry| self.tabs.contains(&entry.pathname));
        let mut seen = HashSet::new();
        self.folders = self.folders.into_iter().filter_map(|folder| {
            let grant = security.authorize(editor, Path::new(&folder), command).ok()?;
            if !grant.permits_tree_restore() || !grant.path.is_dir() {
                return None;
            }
            let path = grant.path.into_os_string().into_string().ok()?;
            seen.insert(path.clone()).then_some(path)
        }).collect();
        Ok(self)
    }

    fn from_legacy(data: &Map<String, Value>) -> Self {
        let paths = |key: &str| {
            let mut seen = HashSet::new();
            data.get(key).and_then(Value::as_array).into_iter().flatten()
                .filter_map(Value::as_str)
                .filter(|path| Path::new(path).is_absolute() && !path.contains('\0') && seen.insert(*path))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let tabs = paths(TABS);
        let active = data.get(ACTIVE).and_then(Value::as_str)
            .filter(|active| tabs.iter().any(|path| path == active)).map(str::to_owned);
        let mut seen_formats = HashSet::new();
        let formats = data.get(FORMATS).and_then(Value::as_array).into_iter().flatten()
            .filter_map(|value| serde_json::from_value::<SessionFormat>(value.clone()).ok())
            .filter(|entry| {
                tabs.contains(&entry.pathname) && validate_document_format(&entry.format).is_ok()
                    && seen_formats.insert(entry.pathname.clone())
            })
            .collect();
        Self { tabs, active, folders: paths(FOLDERS), formats }
    }

    fn legacy_projection(&self) -> Vec<PrefsEntry> {
        [(TABS, json!(self.tabs)), (ACTIVE, json!(self.active)),
            (FOLDERS, json!(self.folders)), (FORMATS, json!(self.formats))]
            .into_iter().map(|(key, value)| PrefsEntry { key: key.into(), value }).collect()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionRecord {
    id: String,
    focus_order: u64,
    snapshot: EditorSessionSnapshot,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionProfile {
    version: u32,
    primary: String,
    records: Vec<SessionRecord>,
}

impl SessionProfile {
    fn decode(value: &Value) -> Result<Self, &'static str> {
        let profile: Self = serde_json::from_value(value.clone()).map_err(|_| "MT_EDITOR_SESSION_INVALID")?;
        let mut ids = HashSet::new();
        if profile.version != SESSION_VERSION
            || u128::from_str_radix(&profile.primary, 16).is_err()
            || profile.records.iter().any(|record| {
                u128::from_str_radix(&record.id, 16).is_err()
                    || !ids.insert(&record.id)
                    || record.snapshot.validate().is_err()
            })
        {
            return Err("MT_EDITOR_SESSION_INVALID");
        }
        Ok(profile)
    }

    fn hydrate(data: &Map<String, Value>, primary: u128) -> Result<Self, &'static str> {
        if let Some(value) = data.get(SESSION_KEY) {
            return Self::decode(value);
        }
        Ok(Self::from_legacy(data, primary))
    }

    fn from_legacy(data: &Map<String, Value>, primary: u128) -> Self {
        let id = format!("{primary:032x}");
        Self {
            version: SESSION_VERSION,
            primary: id.clone(),
            records: vec![SessionRecord {
                id,
                focus_order: 0,
                snapshot: EditorSessionSnapshot::from_legacy(data),
            }],
        }
    }

    fn for_write(data: &Map<String, Value>, primary: u128) -> (Self, Option<PrefsEntry>) {
        let Some(value) = data.get(SESSION_KEY) else {
            return (Self::from_legacy(data, primary), None);
        };
        if let Ok(profile) = Self::decode(value) {
            return (profile, None);
        }
        let backup = PrefsEntry { key: SESSION_RECOVERY_KEY.into(), value: value.clone() };
        let mut profile = Self::from_legacy(data, primary);
        if value.get("version").and_then(Value::as_u64) != Some(u64::from(SESSION_VERSION)) {
            return (profile, Some(backup));
        }

        let previous_primary = value.get("primary").and_then(Value::as_str)
            .and_then(|id| u128::from_str_radix(id, 16).ok());
        let mut seen = HashSet::new();
        let mut recovered = Vec::new();
        for raw in value.get("records").and_then(Value::as_array).into_iter().flatten() {
            let Ok(mut record) = serde_json::from_value::<SessionRecord>(raw.clone()) else { continue; };
            let Ok(id) = u128::from_str_radix(&record.id, 16) else { continue; };
            if record.snapshot.validate().is_ok() && seen.insert(id) {
                record.id = format!("{id:032x}");
                recovered.push((id, record));
            }
        }
        if !seen.contains(&primary) {
            if let Some((_, previous)) = recovered.iter_mut().find(|(id, _)| Some(*id) == previous_primary) {
                previous.id = profile.primary.clone();
            } else {
                recovered.extend(profile.records.drain(..).map(|record| (primary, record)));
            }
        }
        profile.records = recovered.into_iter().map(|(_, record)| record).collect();
        profile.records.sort_by_key(|record| std::cmp::Reverse(record.focus_order));
        (profile, Some(backup))
    }

    fn merge(&mut self, record: SessionRecord) {
        if let Some(current) = self.records.iter_mut().find(|current| current.id == record.id) {
            let focus_order = current.focus_order.max(record.focus_order);
            *current = SessionRecord { focus_order, ..record };
        } else {
            self.records.push(record);
        }
        self.records.sort_by(|a, b| b.focus_order.cmp(&a.focus_order));
    }
}

#[derive(Default)]
pub(crate) struct EditorSessions {
    committed: Mutex<HashMap<EditorTarget, u64>>,
    boot: OnceLock<SessionProfile>,
    boot_needs_recovery: AtomicBool,
    restore: AtomicU8,
    workspace_receipts: Mutex<HashMap<EditorTarget, WorkspaceReceipt>>,
    closed_records: Mutex<HashSet<u128>>,
}

const RESTORE_AVAILABLE: u8 = 0;
const RESTORE_RUNNING: u8 = 1;
const RESTORE_APPLIED: u8 = 2;

struct RestoreAttempt<'a> {
    state: &'a AtomicU8,
    applied: bool,
}

impl Drop for RestoreAttempt<'_> {
    fn drop(&mut self) {
        self.state.store(
            if self.applied { RESTORE_APPLIED } else { RESTORE_AVAILABLE }, Ordering::Release,
        );
    }
}

struct WorkspaceReceipt {
    token: String,
    count: usize,
    confirm: tokio::sync::oneshot::Sender<usize>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SessionRestoreResult {
    tabs: usize,
    folders: usize,
    skipped: usize,
}

struct RecordRestore {
    target: EditorTarget,
    selected: Option<OpenedDocument>,
    local_selection: bool,
    tabs: usize,
    folders: usize,
    skipped: usize,
}

impl RecordRestore {
    fn focus_target(&self) -> &EditorTarget {
        self.selected.as_ref().map(|document| &document.owner).unwrap_or(&self.target)
    }
}

impl EditorSessions {
    pub(crate) fn freeze_boot_profile(&self, prefs: &PrefsState, primary: u128) {
        self.boot.get_or_init(|| {
            let mut data = prefs.get_many(LEGACY_KEYS.map(str::to_owned).into_iter()
                .chain(std::iter::once(SESSION_KEY.into())).collect());
            let entry = data.get(SESSION_KEY).filter(|value| !value.is_null());
            let unreadable = entry.is_some_and(|value| SessionProfile::decode(value).is_err());
            if entry.is_none() || unreadable {
                data.remove(SESSION_KEY);
            }
            self.boot_needs_recovery.store(unreadable, Ordering::Release);
            let mut profile = SessionProfile::hydrate(&data, primary).expect("validated session profile");
            profile.records.sort_by(|a, b| b.focus_order.cmp(&a.focus_order));
            profile
        });
    }

    pub(crate) fn take_boot_recovery_notice(&self, label: &str) -> bool {
        label == "main" && self.boot_needs_recovery.swap(false, Ordering::AcqRel)
    }

    fn restore_offer(&self) -> Vec<String> {
        if self.restore.load(Ordering::Acquire) == RESTORE_APPLIED {
            return Vec::new();
        }
        self.boot.get().into_iter().flat_map(|profile| &profile.records)
            .filter(|record| !self.record_was_closed(record))
            .flat_map(|record| &record.snapshot.tabs)
            .filter_map(|path| Path::new(path).file_name().and_then(|name| name.to_str()))
            .map(str::to_owned).collect()
    }

    fn begin_restore(&self) -> Option<RestoreAttempt<'_>> {
        let _commits = self.committed.lock().unwrap_or_else(|error| error.into_inner());
        self.restore.compare_exchange(
            RESTORE_AVAILABLE, RESTORE_RUNNING, Ordering::AcqRel, Ordering::Acquire,
        ).ok()?;
        Some(RestoreAttempt { state: &self.restore, applied: false })
    }

    async fn restore_folders(&self, app: &tauri::AppHandle, target: &EditorTarget, folders: Vec<String>) -> usize {
        let security = app.state::<crate::m013b::SecurityCtx>();
        let folders: Vec<_> = folders.into_iter().filter_map(|folder| {
            let (path, access) = resolve_saved_path(&folder, true)?;
            security.grant(
                target, &path, crate::m013b::state::GrantKind::Tree,
                access.is_scoped().then_some(access),
            ).ok()?.into_os_string().into_string().ok()
        }).collect();
        if folders.is_empty() {
            return 0;
        }
        let token = format!("{:032x}", rand::random::<u128>());
        let (confirm, response) = tokio::sync::oneshot::channel();
        self.workspace_receipts.lock().unwrap_or_else(|error| error.into_inner()).insert(
            target.clone(), WorkspaceReceipt { token: token.clone(), count: folders.len(), confirm },
        );
        let sent = target.emit_private(
            app, "mt::restore-editor-folders", json!({ "token": token, "folders": folders }),
        ).unwrap_or(false);
        let count = if sent {
            tokio::time::timeout(std::time::Duration::from_secs(5), response).await
                .ok().and_then(Result::ok).unwrap_or(0)
        } else {
            0
        };
        self.workspace_receipts.lock().unwrap_or_else(|error| error.into_inner()).remove(target);
        count
    }

    fn confirm_folders(&self, target: &EditorTarget, token: &str, count: usize) -> bool {
        let mut pending = self.workspace_receipts.lock().unwrap_or_else(|error| error.into_inner());
        if !pending.get(target).is_some_and(|receipt| receipt.token == token && count <= receipt.count) {
            return false;
        }
        pending.remove(target).is_some_and(|receipt| receipt.confirm.send(count).is_ok())
    }

    async fn restore_record(
        &self,
        app: &tauri::AppHandle,
        issuer: &EditorTarget,
        record: &SessionRecord,
    ) -> Option<RecordRestore> {
        let id = u128::from_str_radix(&record.id, 16).ok()?;
        let snapshot = &record.snapshot;
        let windows = app.state::<EditorWindows>();
        let files: Vec<_> = snapshot.tabs.iter()
            .filter_map(|file| Some((file, resolve_saved_path(file, false)?.0))).collect();
        let folders: Vec<_> = snapshot.folders.iter()
            .filter(|folder| resolve_saved_path(folder, true).is_some()).cloned().collect();
        if files.is_empty() && folders.is_empty() {
            return None;
        }
        let mut created = false;
        let mut has_home = true;
        let target = if let Some(existing) = windows.target_for_session(id) {
            existing
        } else if folders.is_empty() && files.iter().all(|(_, path)| windows.adopted_owner(path).is_some()) {
            // Existing owners resolve an entirely open record without opening an empty editor.
            has_home = false;
            issuer.clone()
        } else {
            let Ok(editor) = crate::m001_editor_windows::create_editor_window(app.clone(), Some(id), false).await else {
                return None;
            };
            created = true;
            editor
        };

        let mut tabs = 0;
        let mut restored_folders = 0;
        let mut selected = None;
        let mut local_fallback = None;
        let mut saved_active_opened = false;
        if windows.await_ready(&target).await {
            restored_folders = self.restore_folders(app, &target, folders).await;
            for (file, _) in files {
                let format = snapshot.formats.iter().find(|format| &format.pathname == file)
                    .map(|record| json!({ "format": record.format, "dirty": record.dirty }));
                if let Some(document) = restore_saved_document(app, &target, file, format).await {
                    tabs += 1;
                    let is_active = snapshot.active.as_ref() == Some(file);
                    if is_active || !saved_active_opened {
                        saved_active_opened = is_active;
                        let previous = selected.replace(document);
                        if let Some(previous) = previous.filter(|previous| previous.owner == target) {
                            local_fallback = Some(previous);
                        }
                    } else if document.owner == target {
                        local_fallback = Some(document);
                    }
                }
            }
        }
        if tabs + restored_folders == 0 {
            if created {
                if let Some(window) = app.get_webview_window(target.label()) {
                    let _ = crate::m001_editor_windows::destroy_editor_window(&window);
                }
            }
            return None;
        }
        if created {
            if let Some(window) = app.get_webview_window(target.label()) {
                let _ = window.show();
            }
        }
        let local_selection = has_home && selected.as_ref().is_some_and(|document| {
            document.owner == target && select_restored_document(app, document)
        });
        if has_home && !local_selection {
            // A saved active document can already belong to another editor.
            // Keep it eligible for final focus while showing a local tab here.
            if let Some(document) = &local_fallback {
                select_restored_document(app, document);
            }
        }
        Some(RecordRestore {
            target, selected, local_selection, tabs, folders: restored_folders,
            skipped: snapshot.tabs.len() + snapshot.folders.len() - tabs - restored_folders,
        })
    }

    pub(crate) fn profile_seed(prefs: &PrefsState) -> (Option<u128>, u64) {
        let Some(profile) = prefs.get(SESSION_KEY).and_then(|value| SessionProfile::decode(&value).ok()) else {
            return (None, 0);
        };
        let primary = u128::from_str_radix(&profile.primary, 16).ok();
        let focus = profile.records.iter().map(|record| record.focus_order).max().unwrap_or(0);
        (primary, focus)
    }

    pub(crate) fn read_preferences(
        prefs: &PrefsState,
        windows: &EditorWindows,
        label: &str,
        keys: Vec<String>,
    ) -> Map<String, Value> {
        if !keys.iter().any(|key| is_session_preference(key)) {
            return prefs.get_many(keys);
        }
        let mut stored = prefs.get_many(
            keys.iter().cloned().chain(LEGACY_KEYS.map(str::to_owned))
                .chain(std::iter::once(SESSION_KEY.into())).collect(),
        );
        let projection = windows.target(label).and_then(|editor| windows.session_identity(&editor))
            .and_then(|(id, _)| {
                match stored.remove(SESSION_KEY).filter(|value| !value.is_null())
                    .map(|value| SessionProfile::decode(&value))
                {
                    Some(Ok(profile)) => {
                        let id = format!("{id:032x}");
                        profile.records.into_iter().find(|record| record.id == id)
                            .map(|record| record.snapshot)
                    }
                    None | Some(Err(_)) if label == "main" => {
                        Some(EditorSessionSnapshot::from_legacy(&stored))
                    }
                    _ => None,
                }
            }).map(|snapshot| snapshot.legacy_projection()).unwrap_or_default();
        keys.into_iter().map(|key| {
            let value = if is_session_preference(&key) {
                projection.iter().find(|entry| entry.key == key).map(|entry| entry.value.clone())
            } else {
                stored.remove(&key)
            }.unwrap_or(Value::Null);
            (key, value)
        }).collect()
    }

    pub(crate) fn commit(
        &self,
        prefs: &PrefsState,
        windows: &EditorWindows,
        editor: &EditorTarget,
        revision: u64,
        snapshot: EditorSessionSnapshot,
    ) -> Result<(), String> {
        snapshot.validate()?;
        let mut committed = self.committed.lock().unwrap_or_else(|error| error.into_inner());
        if self.restore.load(Ordering::Acquire) == RESTORE_RUNNING {
            return Err("MT_EDITOR_SESSION_RESTORING".into());
        }
        if revision == 0 || committed.get(editor).is_some_and(|previous| *previous >= revision) {
            return Err("MT_EDITOR_SESSION_STALE".into());
        }
        let recovered = prefs.update_many(|data| match Self::plan_commit(data, windows, editor, snapshot) {
            Ok(entries) => {
                let recovered = entries.iter().any(|entry| entry.key == SESSION_RECOVERY_KEY);
                (entries, Ok(recovered))
            }
            Err(error) => (Vec::new(), Err(error)),
        }).map_err(|error| error.to_string())??;
        if recovered {
            safe_eprintln!("[EditorSessions][write][BLOCK_SESSION_ENVELOPE_RECOVERED]");
        }
        committed.insert(editor.clone(), revision);
        Ok(())
    }

    pub(crate) fn commit_app_quit(
        &self,
        prefs: &PrefsState,
        windows: &EditorWindows,
        participants: &[EditorTarget],
        snapshots: Vec<EditorSessionSnapshot>,
    ) -> Result<(), String> {
        if participants.len() != snapshots.len() || snapshots.iter().any(|snapshot| snapshot.validate().is_err()) {
            return Err("MT_EDITOR_SESSION_INVALID".into());
        }
        let _commits = self.committed.lock().unwrap_or_else(|error| error.into_inner());
        if self.restore.load(Ordering::Acquire) == RESTORE_RUNNING {
            return Err("MT_EDITOR_SESSION_RESTORING".into());
        }
        windows.commit_quit(participants, |identities| {
            if snapshots.is_empty() {
                return Ok(());
            }
            let fallback_primary = participants.iter().position(|target| target.label() == "main")
                .map_or(identities[0].0, |index| identities[index].0);
            let recovered = prefs.update_many(|data| {
                let (previous, backup) = SessionProfile::for_write(data, fallback_primary);
                let recovered = backup.is_some();
                let records: Vec<_> = identities.into_iter().zip(snapshots)
                    .map(|((id, focus_order), snapshot)| SessionRecord {
                        id: format!("{id:032x}"), focus_order, snapshot,
                    }).collect();
                let live_primary = participants.iter().position(|target| target.label() == "main")
                    .map(|index| records[index].id.clone());
                let primary = live_primary.unwrap_or(previous.primary);
                let mut profile = SessionProfile { version: SESSION_VERSION, primary, records };
                profile.records.sort_by(|a, b| b.focus_order.cmp(&a.focus_order));
                (Self::write_profile(profile, backup), recovered)
            }).map_err(|error| error.to_string())?;
            if recovered {
                safe_eprintln!("[EditorSessions][quit][BLOCK_SESSION_ENVELOPE_RECOVERED]");
            }
            Ok(())
        })
    }

    pub(crate) fn remove_closed_editor(
        &self,
        prefs: &PrefsState,
        windows: &EditorWindows,
        target: &EditorTarget,
    ) -> Result<(), String> {
        let mut commits = self.committed.lock().unwrap_or_else(|error| error.into_inner());
        let (id, _) = windows.session_identity(target).ok_or("MT_EDITOR_UNAVAILABLE")?;
        let primary = Self::native_primary_or(windows, id);
        let recovered = prefs.update_many(|data| {
            let (mut profile, backup) = SessionProfile::for_write(data, primary);
            let recovered = backup.is_some();
            let id = format!("{id:032x}");
            profile.records.retain(|record| record.id != id);
            (Self::write_profile(profile, backup), recovered)
        }).map_err(|error| error.to_string())?;
        if recovered {
            safe_eprintln!("[EditorSessions][close][BLOCK_SESSION_ENVELOPE_RECOVERED]");
        }
        commits.insert(target.clone(), u64::MAX);
        self.closed_records.lock().unwrap_or_else(|error| error.into_inner()).insert(id);
        Ok(())
    }

    fn write_profile(mut profile: SessionProfile, backup: Option<PrefsEntry>) -> Vec<PrefsEntry> {
        if !profile.records.iter().any(|record| record.id == profile.primary) {
            if let Some(record) = profile.records.first() {
                profile.primary = record.id.clone();
            }
        }
        let mut entries = profile.records.iter().find(|record| record.id == profile.primary)
            .map(|record| record.snapshot.legacy_projection())
            .unwrap_or_else(|| EditorSessionSnapshot::default().legacy_projection());
        entries.push(PrefsEntry { key: SESSION_KEY.into(), value: json!(profile) });
        entries.extend(backup);
        entries
    }

    fn record_was_closed(&self, record: &SessionRecord) -> bool {
        u128::from_str_radix(&record.id, 16).is_ok_and(|id| {
            self.closed_records.lock().unwrap_or_else(|error| error.into_inner()).contains(&id)
        })
    }

    fn native_primary_or(windows: &EditorWindows, fallback: u128) -> u128 {
        windows.target("main")
            .and_then(|target| windows.session_identity(&target))
            .map_or(fallback, |(id, _)| id)
    }

    fn plan_commit(
        data: &Map<String, Value>,
        windows: &EditorWindows,
        editor: &EditorTarget,
        snapshot: EditorSessionSnapshot,
    ) -> Result<Vec<PrefsEntry>, &'static str> {
        let (id, focus_order) = windows.session_writer_identity(editor).ok_or("MT_EDITOR_UNAVAILABLE")?;
        let (mut profile, backup) = SessionProfile::for_write(data, Self::native_primary_or(windows, id));
        let id = format!("{id:032x}");
        let mut entries = if profile.primary == id { snapshot.legacy_projection() } else { Vec::new() };
        profile.merge(SessionRecord { id, focus_order, snapshot });
        if backup.is_some() {
            return Ok(Self::write_profile(profile, backup));
        }
        entries.push(PrefsEntry { key: SESSION_KEY.into(), value: json!(profile) });
        Ok(entries)
    }
}

#[tauri::command]
pub(crate) async fn mt_commit_editor_session(
    window: tauri::WebviewWindow,
    prefs: tauri::State<'_, PrefsState>,
    windows: tauri::State<'_, EditorWindows>,
    sessions: tauri::State<'_, EditorSessions>,
    security: tauri::State<'_, SecurityCtx>,
    revision: u64,
    snapshot: EditorSessionSnapshot,
) -> Result<(), String> {
    let editor = windows.ready_target(window.label()).ok_or("MT_EDITOR_UNAVAILABLE")?;
    let snapshot = snapshot.retain_native_paths(&security, &windows, &editor)?;
    sessions.commit(&prefs, &windows, &editor, revision, snapshot)
}

fn resolve_saved_path(path: &str, folder: bool) -> Option<(PathBuf, crate::m047_bookmarks::BookmarkAccess)> {
    let access = crate::m047_bookmarks::ensure_access(path);
    let resolved = crate::m010_security::check_path(Path::new("/"), Path::new(access.as_str())).ok()?;
    let metadata = std::fs::metadata(&resolved).ok()?;
    (if folder { metadata.is_dir() } else { metadata.is_file() }).then_some((resolved, access))
}

#[tauri::command]
pub(crate) fn mt_editor_restore_offer(
    window: tauri::WebviewWindow,
    sessions: tauri::State<'_, EditorSessions>,
) -> Vec<String> {
    if window.label() == "main" { sessions.restore_offer() } else { Vec::new() }
}

#[tauri::command]
pub(crate) async fn mt_restore_editor_profile(
    window: tauri::WebviewWindow,
    sessions: tauri::State<'_, EditorSessions>,
    windows: tauri::State<'_, EditorWindows>,
) -> Result<SessionRestoreResult, String> {
    let mut result = SessionRestoreResult::default();
    if window.label() != "main" {
        return Ok(result);
    }
    let issuer = windows.target(window.label()).ok_or("MT_EDITOR_UNAVAILABLE")?;
    if !windows.await_ready(&issuer).await {
        return Err("MT_EDITOR_UNAVAILABLE".into());
    }
    let Some(mut attempt) = sessions.begin_restore() else { return Ok(result); };
    let app = window.app_handle();
    let mut winners = Vec::new();
    for record in sessions.boot.get().into_iter().flat_map(|profile| &profile.records) {
        if sessions.record_was_closed(record) {
            continue;
        }
        if windows.ready_target(issuer.label()).as_ref() != Some(&issuer) {
            break;
        }
        if let Some(restored) = sessions.restore_record(app, &issuer, record).await {
            result.tabs += restored.tabs;
            result.folders += restored.folders;
            result.skipped += restored.skipped;
            winners.push(restored);
        } else {
            result.skipped += record.snapshot.tabs.len() + record.snapshot.folders.len();
        }
    }

    for restored in &winners {
        let target = restored.focus_target();
        if windows.ready_target(target.label()).as_ref() != Some(target) {
            continue;
        }
        if let Some(document) = &restored.selected {
            if !restored.local_selection && !select_restored_document(app, document) {
                continue;
            }
        }
        focus_opened_editor(app, target);
        break;
    }
    attempt.applied = result.tabs + result.folders > 0;
    Ok(result)
}

#[tauri::command]
pub(crate) fn mt_confirm_editor_restore_folders(
    window: tauri::WebviewWindow,
    sessions: tauri::State<'_, EditorSessions>,
    windows: tauri::State<'_, EditorWindows>,
    token: String,
    count: usize,
) -> bool {
    windows.ready_target(window.label())
        .is_some_and(|editor| sessions.confirm_folders(&editor, &token, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(dir: &Path, name: &str) -> String {
        dir.join(name).to_string_lossy().into_owned()
    }

    fn snapshot(document: &str) -> EditorSessionSnapshot {
        EditorSessionSnapshot {
            tabs: vec![document.into()],
            active: Some(document.into()),
            ..Default::default()
        }
    }

    #[test]
    fn session_writes_match_browser_contract_fixture() {
        let fixtures: Value = serde_json::from_str(include_str!("../../tests/e2e/fixtures/native-ipc-parity.json")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let prefs = PrefsState::from_path(dir.path().join("prefs.json"));
        let windows = EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        let secondary = windows.reserve_editor(None).unwrap();
        let sessions = EditorSessions::default();
        let mut primary_tabs = None;
        for case in fixtures["sessions"].as_array().unwrap() {
            let editor = if case["label"] == "main" { &primary } else { &secondary };
            let path = dir.path().join(Path::new(case["path"].as_str().unwrap()).file_name().unwrap());
            let path = path.to_str().unwrap();
            let revision = case["revision"].as_u64().unwrap();
            sessions.commit(&prefs, &windows, editor, revision, snapshot(path)).unwrap();
            if case["legacyProjection"] == true {
                primary_tabs = Some(json!([path]));
            }
            assert_eq!(prefs.get(TABS), primary_tabs);
            let record = SessionProfile::decode(&prefs.get(SESSION_KEY).unwrap()).unwrap();
            let id = format!("{:032x}", windows.session_identity(editor).unwrap().0);
            let own = record.records.iter().find(|record| record.id == id).unwrap();
            assert_eq!(own.snapshot.tabs, [path]);
            assert_eq!(sessions.commit(&prefs, &windows, editor, revision, snapshot(path)).unwrap_err(),
                "MT_EDITOR_SESSION_STALE");
        }
    }

    #[test]
    fn session_persistence_retains_only_the_writers_native_paths_after_relaunch() {
        use crate::m001_editor_windows::OpenAdmission;
        use crate::m013b::state::GrantKind;

        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("prefs.json");
        let workspace = dir.path().join("workspace");
        let other_workspace = dir.path().join("other-workspace");
        let document = workspace.join("local.md");
        let moved_document = dir.path().join("renamed.md");
        let other_document = other_workspace.join("other.md");
        for folder in [&workspace, &other_workspace] {
            std::fs::create_dir(folder).unwrap();
        }
        for file in [&document, &moved_document, &other_document] {
            std::fs::write(file, b"fixture").unwrap();
        }

        let windows = EditorWindows::default();
        let editor = windows.register_primary().unwrap();
        let other = windows.reserve_editor(None).unwrap();
        let security = SecurityCtx::default();
        for owner in [&editor, &other] {
            security.register_editor(owner);
        }
        let workspace = security.grant(&editor, &workspace, GrantKind::Tree, None).unwrap();
        security.grant(&other, &other_workspace, GrantKind::Tree, None).unwrap();
        let moved_key = crate::m010_security::check_path(Path::new("/"), &moved_document).unwrap();
        let OpenAdmission::Deliver(ticket) = windows.reserve_open(&editor, moved_key).unwrap() else {
            panic!("expected native ownership for the renamed document");
        };
        assert!(windows.begin_adoption(&editor, &ticket.wire()));
        assert!(windows.commit_adoption(&editor, &ticket.wire()));

        let display_path = |file: &Path| file.to_str().unwrap().to_owned();
        let submitted = EditorSessionSnapshot {
            tabs: [&document, &moved_document, &other_document].map(|file| display_path(file)).to_vec(),
            active: Some(display_path(&other_document)),
            folders: [&workspace, &other_workspace].map(|folder| display_path(folder)).to_vec(),
            formats: vec![SessionFormat {
                pathname: display_path(&other_document),
                format: DocumentFormat {
                    encoding: "utf8".into(), is_bom: false, line_ending: "lf".into(), final_newline: 1,
                },
                dirty: false,
            }],
        };
        let prefs = PrefsState::from_path(profile.clone());
        let sessions = EditorSessions::default();
        let primary = windows.session_identity(&editor).unwrap().0;
        let verify_relaunch = || {
            let relaunched = EditorSessions::default();
            relaunched.freeze_boot_profile(&PrefsState::from_path(profile.clone()), primary);
            assert_eq!(relaunched.restore_offer(), ["local.md", "renamed.md"]);
            let saved = &relaunched.boot.get().unwrap().records.iter()
                .find(|record| record.id == format!("{primary:032x}")).unwrap().snapshot;
            assert_eq!(saved.folders, [display_path(&workspace)]);
            assert!(saved.active.is_none());
            assert!(saved.formats.is_empty());
        };
        let retained = submitted.clone().retain_native_paths(&security, &windows, &editor).unwrap();
        sessions.commit(&prefs, &windows, &editor, 1, retained).unwrap();
        verify_relaunch();

        windows.mark_ready(&editor);
        windows.mark_ready(&other);
        assert!(windows.freeze_quit_editor(&editor));
        assert!(windows.freeze_quit_editor(&other));
        let retained = submitted.retain_native_paths(&security, &windows, &editor).unwrap();
        sessions.commit_app_quit(
            &prefs, &windows, &[editor, other], vec![retained, EditorSessionSnapshot::default()],
        ).unwrap();
        verify_relaunch();
    }

    #[test]
    fn separately_closed_editor_does_not_reappear_and_late_autosave_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = PrefsState::from_path(dir.path().join("prefs.json"));
        let windows = EditorWindows::default();
        let a = windows.register_primary().unwrap();
        let b = windows.reserve_editor(None).unwrap();
        let a_path = path(dir.path(), "retired.md");
        let b_path = path(dir.path(), "remaining.md");
        let sessions = EditorSessions::default();
        sessions.commit(&prefs, &windows, &a, 1, snapshot(&a_path)).unwrap();
        sessions.commit(&prefs, &windows, &b, 1, snapshot(&b_path)).unwrap();
        sessions.freeze_boot_profile(&prefs, windows.session_identity(&a).unwrap().0);
        sessions.remove_closed_editor(&prefs, &windows, &a).unwrap();

        assert_eq!(sessions.restore_offer(), ["remaining.md"]);
        assert_eq!(sessions.commit(&prefs, &windows, &a, 2, snapshot(&a_path)).unwrap_err(), "MT_EDITOR_SESSION_STALE");
        let profile = SessionProfile::decode(&prefs.get(SESSION_KEY).unwrap()).unwrap();
        assert_eq!(profile.records.len(), 1);
        assert_eq!(profile.records[0].snapshot.tabs, [b_path.clone()]);
        assert_eq!(prefs.get(TABS), Some(json!([b_path])));
    }

    #[test]
    fn closing_the_last_editor_clears_legacy_session_without_consuming_unrelated_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prefs.json");
        let prefs = PrefsState::from_path(file.clone());
        let windows = EditorWindows::default();
        let editor = windows.register_primary().unwrap();
        let document = path(dir.path(), "closed.md");
        let sessions = EditorSessions::default();
        prefs.set("autoSave".into(), json!(false)).unwrap();
        let prior_bytes = std::fs::read(&file).unwrap();

        assert_eq!(
            sessions.commit(&prefs, &windows, &editor, 0, snapshot(&document)).unwrap_err(),
            "MT_EDITOR_SESSION_STALE"
        );
        assert_eq!(std::fs::read(&file).unwrap(), prior_bytes);
        sessions.commit(&prefs, &windows, &editor, 1, snapshot(&document)).unwrap();
        let before = EditorSessions::read_preferences(
            &prefs, &windows, editor.label(), vec![TABS.into(), "autoSave".into()],
        );
        assert_eq!(before[TABS], json!([document]));
        assert_eq!(before["autoSave"], json!(false));

        sessions.remove_closed_editor(&prefs, &windows, &editor).unwrap();
        let reopened = PrefsState::from_path(file);
        let profile = SessionProfile::decode(&reopened.get(SESSION_KEY).unwrap()).unwrap();
        assert!(profile.records.is_empty());
        assert_eq!(reopened.get(TABS), Some(json!([])));
        assert_eq!(reopened.get("autoSave"), Some(json!(false)));
    }

    #[test]
    fn global_quit_recovers_an_unknown_envelope_and_persists_both_frozen_editors() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = PrefsState::from_path(dir.path().join("prefs.json"));
        let windows = EditorWindows::default();
        let a = windows.register_primary().unwrap();
        let b = windows.reserve_editor(None).unwrap();
        windows.mark_ready(&a);
        windows.mark_ready(&b);
        let participants = [a.clone(), b.clone()];
        let before = path(dir.path(), "before.md");
        let a_file = path(dir.path(), "primary.md");
        let b_file = path(dir.path(), "secondary.md");
        let sessions = EditorSessions::default();
        prefs.set_many(snapshot(&before).legacy_projection()).unwrap();
        let unknown = json!({ "version": 99, "primary": "1", "records": [] });
        prefs.set(SESSION_KEY.into(), unknown.clone()).unwrap();
        assert_eq!(prefs.get(TABS), Some(json!([before])));
        assert!(windows.freeze_quit_editor(&a));
        assert!(windows.freeze_quit_editor(&b));
        sessions.commit_app_quit(&prefs, &windows, &participants, vec![snapshot(&a_file), snapshot(&b_file)]).unwrap();
        assert_eq!(prefs.get(SESSION_RECOVERY_KEY), Some(unknown));
        let profile = SessionProfile::decode(&prefs.get(SESSION_KEY).unwrap()).unwrap();
        assert_eq!(profile.records.len(), 2);
        assert_eq!(profile.records[0].snapshot.tabs, [a_file.clone()]);
        assert_eq!(profile.records[1].snapshot.tabs, [b_file]);
        assert_eq!(prefs.get(TABS), Some(json!([a_file])));
    }

    #[test]
    fn quitting_without_open_editors_preserves_the_previous_session_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prefs.json");
        let prefs = PrefsState::from_path(file.clone());
        let windows = EditorWindows::default();
        let editor = windows.register_primary().unwrap();
        let sessions = EditorSessions::default();
        let saved = path(dir.path(), "saved.md");
        sessions.commit(&prefs, &windows, &editor, 1, snapshot(&saved)).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        windows.remove(&editor);

        let participants = windows.quit_participants().unwrap();
        assert!(participants.is_empty());
        sessions.commit_app_quit(&prefs, &windows, &participants, Vec::new()).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        assert_eq!(prefs.get(TABS), Some(json!([saved])));
    }

    #[test]
    fn quitting_with_only_a_secondary_editor_projects_its_saved_session() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = PrefsState::from_path(dir.path().join("prefs.json"));
        let windows = EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        let secondary = windows.reserve_editor(None).unwrap();
        windows.mark_ready(&secondary);
        let secondary_id = format!("{:032x}", windows.session_identity(&secondary).unwrap().0);
        let legacy = path(dir.path(), "legacy.md");
        let current = path(dir.path(), "secondary.md");
        prefs.set_many(snapshot(&legacy).legacy_projection()).unwrap();
        windows.remove(&primary);

        let sessions = EditorSessions::default();
        assert_eq!(
            sessions.commit_app_quit(&prefs, &windows, &[secondary.clone()], Vec::new()).unwrap_err(),
            "MT_EDITOR_SESSION_INVALID"
        );
        assert!(prefs.get(SESSION_KEY).is_none());
        assert_eq!(prefs.get(TABS), Some(json!([legacy])));

        assert!(windows.freeze_quit_editor(&secondary));
        sessions.commit_app_quit(&prefs, &windows, &[secondary], vec![snapshot(&current)]).unwrap();
        let profile = SessionProfile::decode(&prefs.get(SESSION_KEY).unwrap()).unwrap();
        assert_eq!(profile.primary, secondary_id);
        assert_eq!(profile.records.len(), 1);
        assert_eq!(profile.records[0].snapshot.active, Some(current.clone()));
        assert_eq!(prefs.get(TABS), Some(json!([current])));
    }

    #[test]
    fn final_quit_write_failure_keeps_the_previous_generation_and_allows_retry() {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("profile");
        let backup = dir.path().join("preserved");
        std::fs::create_dir(&profile).unwrap();
        let file = profile.join("prefs.json");
        let prefs = PrefsState::from_path(file.clone());
        let windows = EditorWindows::default();
        let editor = windows.register_primary().unwrap();
        windows.mark_ready(&editor);
        let sessions = EditorSessions::default();
        let before = path(dir.path(), "before.md");
        let after = path(dir.path(), "after.md");
        sessions.commit(&prefs, &windows, &editor, 1, snapshot(&before)).unwrap();

        let bytes = std::fs::read(&file).unwrap();
        std::fs::rename(&profile, &backup).unwrap();
        std::fs::write(&profile, "parent is temporarily not a directory").unwrap();
        assert!(windows.freeze_quit_editor(&editor));
        assert!(sessions.commit_app_quit(
            &prefs, &windows, &[editor.clone()], vec![snapshot(&after)],
        ).is_err());
        assert_eq!(prefs.get(TABS), Some(json!([before])));
        assert_eq!(std::fs::read(backup.join("prefs.json")).unwrap(), bytes);

        windows.unfreeze_quit();
        std::fs::remove_file(&profile).unwrap();
        std::fs::rename(&backup, &profile).unwrap();
        assert!(windows.freeze_quit_editor(&editor));
        sessions.commit_app_quit(&prefs, &windows, &[editor], vec![snapshot(&after)]).unwrap();
        assert_eq!(PrefsState::from_path(file).get(TABS), Some(json!([after])));
    }

    #[test]
    fn freezes_ranked_restore_offer_and_applies_it_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prefs.json");
        let a_file = path(dir.path(), "primary.md");
        let b_file = path(dir.path(), "secondary.md");
        let later_file = path(dir.path(), "later.md");
        let prefs = PrefsState::from_path(file);
        let windows = EditorWindows::default();
        let a = windows.register_primary().unwrap();
        let b = windows.reserve_editor(None).unwrap();
        let sessions = EditorSessions::default();
        windows.record_focus(&a);
        sessions.commit(&prefs, &windows, &a, 1, snapshot(&a_file)).unwrap();
        windows.record_focus(&b);
        sessions.commit(&prefs, &windows, &b, 1, snapshot(&b_file)).unwrap();
        sessions.freeze_boot_profile(&prefs, windows.session_identity(&a).unwrap().0);

        sessions.commit(&prefs, &windows, &a, 2, snapshot(&later_file)).unwrap();
        assert_eq!(sessions.restore_offer(), ["secondary.md", "primary.md"]);
        let attempt = sessions.begin_restore().unwrap();
        assert!(sessions.begin_restore().is_none());
        assert_eq!(
            sessions.commit(&prefs, &windows, &a, 3, snapshot(&later_file)).unwrap_err(),
            "MT_EDITOR_SESSION_RESTORING"
        );
        drop(attempt);
        let mut attempt = sessions.begin_restore().unwrap();
        attempt.applied = true;
        drop(attempt);
        assert!(sessions.restore_offer().is_empty());
        assert!(sessions.begin_restore().is_none());
    }

    #[test]
    fn workspace_restore_acknowledgement_only_matches_the_destination_and_request() {
        let windows = EditorWindows::default();
        let a = windows.register_primary().unwrap();
        let b = windows.reserve_editor(None).unwrap();
        let sessions = EditorSessions::default();
        let (confirm, mut response) = tokio::sync::oneshot::channel();
        sessions.workspace_receipts.lock().unwrap().insert(a.clone(), WorkspaceReceipt {
            token: "selected-workspace".into(),
            count: 2,
            confirm,
        });
        assert!(!sessions.confirm_folders(&b, "selected-workspace", 1));
        assert!(!sessions.confirm_folders(&a, "stale", 1));
        assert!(!sessions.confirm_folders(&a, "selected-workspace", 3));
        assert!(sessions.confirm_folders(&a, "selected-workspace", 2));
        assert_eq!(response.try_recv().unwrap(), 2);
        assert!(!sessions.confirm_folders(&a, "selected-workspace", 2));
    }

    #[test]
    fn hydrates_legacy_without_rewriting_until_the_first_commit() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prefs.json");
        let document = path(dir.path(), "legacy.md");
        let prefs = PrefsState::from_path(file.clone());
        prefs.set(TABS.into(), json!([document, "relative.md", document])).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let windows = EditorWindows::default();
        let editor = windows.register_primary().unwrap();

        let legacy = EditorSessions::read_preferences(&prefs, &windows, "main", vec![TABS.into()]);
        assert_eq!(legacy[TABS], json!([document]));
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        assert_eq!(EditorSessions::profile_seed(&prefs), (None, 0));

        let sessions = EditorSessions::default();
        sessions.commit(&prefs, &windows, &editor, 1, snapshot(&document)).unwrap();
        let reopened = PrefsState::from_path(file);
        assert_eq!(reopened.get(TABS), Some(json!([document])));
        assert_eq!(EditorSessions::profile_seed(&reopened).0, windows.session_identity(&editor).map(|(id, _)| id));
    }

    #[test]
    fn invalid_native_snapshots_preserve_the_previous_revision_and_can_be_retried() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prefs.json");
        let prefs = PrefsState::from_path(file.clone());
        let windows = EditorWindows::default();
        let editor = windows.register_primary().unwrap();
        let sessions = EditorSessions::default();
        let before = path(dir.path(), "before.md");
        let after = path(dir.path(), "after.md");
        let unrelated = path(dir.path(), "unrelated.md");
        let format = SessionFormat {
            pathname: after.clone(),
            format: DocumentFormat {
                encoding: "utf8".into(),
                is_bom: false,
                line_ending: "lf".into(),
                final_newline: 1,
            },
            dirty: false,
        };
        sessions.commit(&prefs, &windows, &editor, 1, snapshot(&before)).unwrap();
        let old_bytes = std::fs::read(&file).unwrap();

        let cases = [
            ("relative tab", EditorSessionSnapshot { tabs: vec!["relative.md".into()], ..Default::default() }),
            ("NUL in folder", EditorSessionSnapshot { folders: vec![format!("{unrelated}\0")], ..snapshot(&after) }),
            ("duplicate tab", EditorSessionSnapshot { tabs: vec![after.clone(), after.clone()], ..snapshot(&after) }),
            ("active path outside tabs", EditorSessionSnapshot { active: Some(unrelated.clone()), ..snapshot(&after) }),
            ("format path outside tabs", EditorSessionSnapshot {
                formats: vec![SessionFormat { pathname: unrelated, ..format.clone() }], ..snapshot(&after)
            }),
            ("duplicate format", EditorSessionSnapshot {
                formats: vec![format.clone(), format.clone()], ..snapshot(&after)
            }),
            ("unsupported line ending", EditorSessionSnapshot {
                formats: vec![SessionFormat {
                    format: DocumentFormat { line_ending: "cr".into(), ..format.format.clone() },
                    ..format.clone()
                }],
                ..snapshot(&after)
            }),
        ];
        for (case, invalid) in cases {
            assert_eq!(
                sessions.commit(&prefs, &windows, &editor, 2, invalid).unwrap_err(),
                "MT_EDITOR_SESSION_INVALID", "{case}"
            );
            assert_eq!(std::fs::read(&file).unwrap(), old_bytes, "{case}");
        }

        sessions.commit(&prefs, &windows, &editor, 2, EditorSessionSnapshot {
            formats: vec![format], ..snapshot(&after)
        }).unwrap();
        let reopened = PrefsState::from_path(file);
        assert_eq!(reopened.get(TABS), Some(json!([after])));
        assert_eq!(reopened.get(FORMATS).unwrap().as_array().unwrap().len(), 1);
    }

    #[test]
    fn legacy_restore_keeps_only_distinct_valid_formats_from_open_tabs() {
        let dir = tempfile::tempdir().unwrap();
        let owned = path(dir.path(), "owned.md");
        let unrelated = path(dir.path(), "unrelated.md");
        let format = json!({ "encoding": "utf8", "isBom": false, "lineEnding": "lf", "finalNewline": 1 });
        let valid = json!({ "pathname": owned, "format": format, "dirty": true });
        let legacy = json!({
            "lastSessionTabs": [owned, format!("{unrelated}\0"), owned, 7, "relative.md"],
            "lastSessionActive": unrelated,
            "lastSessionFolders": [],
            "lastSessionFormats": [
                { "pathname": unrelated, "format": format, "dirty": false },
                { "pathname": owned, "format": { "encoding": "missing", "isBom": false, "lineEnding": "lf", "finalNewline": 1 }, "dirty": false },
                { "pathname": owned },
                valid,
                { "pathname": owned, "format": format, "dirty": false }
            ]
        });

        let restored = EditorSessionSnapshot::from_legacy(legacy.as_object().unwrap());
        assert_eq!(restored.tabs, [owned]);
        assert_eq!(restored.active, None);
        assert_eq!(json!(restored.formats), json!([valid]));
        assert!(restored.validate().is_ok());
    }

    #[test]
    fn workspace_restore_refuses_a_late_ack_after_the_receiver_is_gone() {
        let editor = EditorWindows::default().register_primary().unwrap();
        let sessions = EditorSessions::default();
        let (confirm, response) = tokio::sync::oneshot::channel();
        sessions.workspace_receipts.lock().unwrap().insert(editor.clone(), WorkspaceReceipt {
            token: "expired-workspace".into(),
            count: 1,
            confirm,
        });
        drop(response);

        assert!(!sessions.confirm_folders(&editor, "expired-workspace", 1));
        assert!(!sessions.workspace_receipts.lock().unwrap().contains_key(&editor));
    }

    #[test]
    fn preserves_peer_records_and_refuses_stale_revisions_and_lifetimes() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prefs.json");
        let a_doc = path(dir.path(), "primary.md");
        let b_doc = path(dir.path(), "second.md");
        let next = path(dir.path(), "updated.md");
        let prefs = PrefsState::from_path(file.clone());
        let windows = EditorWindows::default();
        let a = windows.register_primary().unwrap();
        let b = windows.reserve_editor(None).unwrap();
        let id = windows.session_identity(&b).unwrap().0;
        let sessions = EditorSessions::default();

        windows.record_focus(&a);
        sessions.commit(&prefs, &windows, &a, 1, snapshot(&a_doc)).unwrap();
        windows.record_focus(&b);
        sessions.commit(&prefs, &windows, &b, 1, snapshot(&b_doc)).unwrap();
        sessions.commit(&prefs, &windows, &a, 3, snapshot(&next)).unwrap();
        assert_eq!(sessions.commit(&prefs, &windows, &a, 2, snapshot(&a_doc)).unwrap_err(), "MT_EDITOR_SESSION_STALE");

        let reopened = PrefsState::from_path(file);
        let profile = SessionProfile::decode(&reopened.get(SESSION_KEY).unwrap()).unwrap();
        assert_eq!(profile.records.len(), 2);
        assert_eq!(profile.records[0].snapshot.tabs, [b_doc.clone()]);
        assert_eq!(reopened.get(TABS), Some(json!([next])));
        assert!(!reopened.public_snapshot().contains_key(SESSION_KEY));
        let own = EditorSessions::read_preferences(&reopened, &windows, b.label(), vec![TABS.into(), SESSION_KEY.into()]);
        assert_eq!(own[TABS], json!([b_doc]));
        assert!(own[SESSION_KEY].is_null());
        let settings = EditorSessions::read_preferences(&reopened, &windows, "settings", vec![TABS.into()]);
        assert!(settings[TABS].is_null());

        windows.remove(&b);
        let restored = windows.reserve_editor(Some(id)).unwrap();
        assert_eq!(sessions.commit(&prefs, &windows, &b, 4, snapshot(&a_doc)).unwrap_err(), "MT_EDITOR_UNAVAILABLE");
        sessions.commit(&prefs, &windows, &restored, 1, snapshot(&b_doc)).unwrap();
    }

    #[test]
    fn failed_promotion_preserves_the_envelope_and_legacy_projection() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prefs.json");
        let before = path(dir.path(), "before.md");
        let after = path(dir.path(), "after.md");
        let prefs = PrefsState::from_path(file.clone());
        let windows = EditorWindows::default();
        let a = windows.register_primary().unwrap();
        let sessions = EditorSessions::default();
        sessions.commit(&prefs, &windows, &a, 1, snapshot(&before)).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let old = prefs.get(SESSION_KEY);
        let result = prefs.update_many_with_rename(
            |data| (EditorSessions::plan_commit(data, &windows, &a, snapshot(&after)).unwrap(), ()),
            &|_, _| Err(std::io::Error::other("injected promotion failure")),
        );
        assert!(result.is_err());
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        assert_eq!(prefs.get(SESSION_KEY), old);
        assert_eq!(prefs.get(TABS), Some(json!([before])));
        sessions.commit(&prefs, &windows, &a, 2, snapshot(&after)).unwrap();
        assert_eq!(PrefsState::from_path(file).get(TABS), Some(json!([after])));
    }

    #[test]
    fn only_the_primary_editor_can_take_one_notice_for_a_damaged_boot_envelope() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = PrefsState::from_path(dir.path().join("prefs.json"));
        let healthy = EditorSessions::default();
        healthy.freeze_boot_profile(&prefs, 1);
        assert!(!healthy.take_boot_recovery_notice("main"));

        prefs.set(SESSION_KEY.into(), json!({"version":99})).unwrap();
        let damaged = EditorSessions::default();
        damaged.freeze_boot_profile(&prefs, 1);
        assert!(!damaged.take_boot_recovery_notice("settings"));
        assert!(!damaged.take_boot_recovery_notice("editor-1"));
        assert!(damaged.take_boot_recovery_notice("main"));
        assert!(!damaged.take_boot_recovery_notice("main"));
        damaged.freeze_boot_profile(&prefs, 1);
        assert!(!damaged.take_boot_recovery_notice("main"));
        assert!(is_session_preference(SESSION_RECOVERY_NOTICE_KEY));
    }

    #[test]
    fn unknown_session_version_uses_legacy_read_and_is_archived_on_the_first_valid_write() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = PrefsState::from_path(dir.path().join("prefs.json"));
        let document = path(dir.path(), "legacy.md");
        prefs.set_many(snapshot(&document).legacy_projection()).unwrap();
        let unknown = json!({ "version": 99, "primary": "1", "records": [] });
        prefs.set(SESSION_KEY.into(), unknown.clone()).unwrap();
        let windows = EditorWindows::default();
        let editor = windows.register_primary().unwrap();
        assert_eq!(EditorSessions::read_preferences(&prefs, &windows, "main", vec![TABS.into()])[TABS], json!([document]));
        assert_eq!(prefs.get(SESSION_KEY), Some(unknown.clone()));
        let sessions = EditorSessions::default();
        sessions.commit(&prefs, &windows, &editor, 1, snapshot(&document)).unwrap();
        assert_eq!(prefs.get(SESSION_RECOVERY_KEY), Some(unknown));
        assert!(SessionProfile::decode(&prefs.get(SESSION_KEY).unwrap()).is_ok());
        assert!(!prefs.public_snapshot().contains_key(SESSION_RECOVERY_KEY));
        assert!(is_session_preference(SESSION_RECOVERY_KEY));
        for label in ["main", "settings"] {
            let private = EditorSessions::read_preferences(
                &prefs, &windows, label, vec![SESSION_RECOVERY_KEY.into()],
            );
            assert!(private[SESSION_RECOVERY_KEY].is_null());
        }
    }

    #[test]
    fn malformed_envelopes_preserve_the_legacy_view_and_recover_on_close() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prefs.json");
        let prefs = PrefsState::from_path(file.clone());
        let document = path(dir.path(), "legacy.md");
        let windows = EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        let secondary = windows.reserve_editor(None).unwrap();
        let sessions = EditorSessions::default();
        let record = json!({ "id": "10", "focusOrder": 1, "snapshot": snapshot(&document) });
        let cases = [
            json!({ "version": SESSION_VERSION }),
            json!({ "version": SESSION_VERSION, "primary": "invalid", "records": [] }),
            json!({ "version": SESSION_VERSION, "primary": "10", "records": [
                { "id": "invalid", "focusOrder": 1, "snapshot": snapshot(&document) }
            ] }),
            json!({ "version": SESSION_VERSION, "primary": "10", "records": [record, record] }),
            json!({ "version": SESSION_VERSION, "primary": "10", "records": [
                { "id": "10", "focusOrder": 1, "snapshot": snapshot("relative.md") }
            ] }),
        ];

        for invalid in cases {
            prefs.set_many(snapshot(&document).legacy_projection()).unwrap();
            prefs.set(SESSION_KEY.into(), invalid.clone()).unwrap();
            let bytes = std::fs::read(&file).unwrap();
            assert_eq!(EditorSessions::profile_seed(&prefs), (None, 0));
            for (editor, expected) in [
                (&primary, json!([document])),
                (&secondary, Value::Null),
            ] {
                let projection = EditorSessions::read_preferences(
                    &prefs, &windows, editor.label(), vec![TABS.into(), SESSION_KEY.into()],
                );
                assert_eq!(projection[TABS], expected);
                assert!(projection[SESSION_KEY].is_null());
            }
            assert_eq!(prefs.get(SESSION_KEY), Some(invalid.clone()));
            assert_eq!(std::fs::read(&file).unwrap(), bytes);
            sessions.remove_closed_editor(&prefs, &windows, &primary).unwrap();
            assert!(SessionProfile::decode(&prefs.get(SESSION_KEY).unwrap()).is_ok());
            assert_eq!(prefs.get(SESSION_RECOVERY_KEY), Some(invalid));
        }
    }

    #[test]
    fn session_repair_on_close_preserves_readable_peer_records_and_can_retry_a_failed_save() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prefs.json");
        let prefs = PrefsState::from_path(file.clone());
        let windows = EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        let peer = windows.reserve_editor(None).unwrap();
        let primary_id = format!("{:032x}", windows.session_identity(&primary).unwrap().0);
        let peer_id = format!("{:032x}", windows.session_identity(&peer).unwrap().0);
        let primary_file = path(dir.path(), "primary.md");
        let peer_file = path(dir.path(), "peer.md");
        let damaged = json!({ "version": SESSION_VERSION, "primary": primary_id, "records": [
            { "id": primary_id, "focusOrder": 2, "snapshot": snapshot(&primary_file) },
            { "id": "invalid", "focusOrder": 1, "snapshot": {} },
            { "id": peer_id, "focusOrder": 1, "snapshot": snapshot(&peer_file) },
        ]});
        prefs.set(SESSION_KEY.into(), damaged.clone()).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let write = prefs.update_many_with_rename(
            |data| (EditorSessions::plan_commit(data, &windows, &primary, snapshot(&primary_file)).unwrap(), ()),
            &|_, _| Err(std::io::Error::other("injected repair promotion failure")),
        );
        assert!(write.is_err());
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        assert_eq!(prefs.get(SESSION_KEY), Some(damaged.clone()));
        assert!(prefs.get(SESSION_RECOVERY_KEY).is_none());

        EditorSessions::default().remove_closed_editor(&prefs, &windows, &primary).unwrap();
        let reopened = PrefsState::from_path(file);
        let repaired = SessionProfile::decode(&reopened.get(SESSION_KEY).unwrap()).unwrap();
        assert_eq!(repaired.primary, peer_id);
        assert_eq!(repaired.records.len(), 1);
        assert_eq!(repaired.records[0].snapshot.tabs, [peer_file]);
        assert_eq!(reopened.get(SESSION_RECOVERY_KEY), Some(damaged));
    }

    #[test]
    fn a_running_restore_preserves_the_profile_during_autosave_and_quit() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prefs.json");
        let prefs = PrefsState::from_path(file.clone());
        let windows = EditorWindows::default();
        let editor = windows.register_primary().unwrap();
        let sessions = EditorSessions::default();
        let before = path(dir.path(), "before.md");
        let after = path(dir.path(), "after.md");
        sessions.commit(&prefs, &windows, &editor, 1, snapshot(&before)).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let attempt = sessions.begin_restore().unwrap();
        let participants = [editor.clone()];

        assert_eq!(
            sessions.commit(&prefs, &windows, &editor, 2, snapshot(&after)).unwrap_err(),
            "MT_EDITOR_SESSION_RESTORING"
        );
        assert_eq!(
            sessions.commit_app_quit(&prefs, &windows, &participants, vec![snapshot("relative.md")]).unwrap_err(),
            "MT_EDITOR_SESSION_INVALID"
        );
        assert_eq!(
            sessions.commit_app_quit(&prefs, &windows, &participants, vec![snapshot(&after)]).unwrap_err(),
            "MT_EDITOR_SESSION_RESTORING"
        );
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        drop(attempt);

        sessions.commit(&prefs, &windows, &editor, 2, snapshot(&after)).unwrap();
        assert_eq!(PrefsState::from_path(file).get(TABS), Some(json!([after])));
    }
}
