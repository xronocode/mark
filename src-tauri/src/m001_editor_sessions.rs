// FILE: src-tauri/src/m001_editor_sessions.rs
// START_MODULE_CONTRACT
//   PURPOSE: Persist owned editor session metadata in the atomic preference store.
//   SCOPE: Stable session IDs, revision-checked writes, legacy projection and hydration.
//          Store paths and format choices only. Live buffers and draft text stay in editors.
//   DEPENDS: m001_editor_windows, m005_prefs, m014_encoding, serde, tauri.
//   LINKS: M-001, M-005, V-M-001, V-M-005; C-EDITOR-MULTIWINDOW T-004.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   SESSION_KEY - Private versioned session envelope key.
//   EditorSessionSnapshot - Paths and saved format choices from one editor.
//   EditorSessions - Serializes revision admission through the durable preference update.
//   EditorSessions::profile_seed - Read the persisted primary ID and focus base during boot.
//   EditorSessions::read_preferences - Read session projections only in the addressed editor.
//   is_session_preference - Check keys reserved for owned native sessions.
//   EditorSessions::commit - Validate an editor revision and atomically merge its record.
//   mt_commit_editor_session - Persist a snapshot from its native calling editor.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   LAST_CHANGE: C-EDITOR-MULTIWINDOW T-004, atomic owned session records and legacy projection.
// END_CHANGE_SUMMARY

use crate::m001_editor_windows::{EditorTarget, EditorWindows};
use crate::m005_prefs::{PrefsEntry, PrefsState};
use crate::m014_encoding::{validate_document_format, DocumentFormat};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

pub(crate) const SESSION_KEY: &str = "editorSessionsV1";
const TABS: &str = "lastSessionTabs";
const ACTIVE: &str = "lastSessionActive";
const FOLDERS: &str = "lastSessionFolders";
const FORMATS: &str = "lastSessionFormats";
const SESSION_VERSION: u32 = 1;

const LEGACY_KEYS: [&str; 4] = [TABS, ACTIVE, FOLDERS, FORMATS];

pub(crate) fn is_session_preference(key: &str) -> bool {
    key == SESSION_KEY || LEGACY_KEYS.contains(&key)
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

#[derive(Debug, Deserialize, Serialize)]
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
        let id = format!("{primary:032x}");
        Ok(Self {
            version: SESSION_VERSION,
            primary: id.clone(),
            records: vec![SessionRecord {
                id,
                focus_order: 0,
                snapshot: EditorSessionSnapshot::from_legacy(data),
            }],
        })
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
}

impl EditorSessions {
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
        if revision == 0 || committed.get(editor).is_some_and(|previous| *previous >= revision) {
            return Err("MT_EDITOR_SESSION_STALE".into());
        }
        prefs.update_many(|data| match Self::plan_commit(data, windows, editor, snapshot) {
            Ok(entries) => (entries, Ok(())),
            Err(error) => (Vec::new(), Err(error)),
        }).map_err(|error| error.to_string())??;
        committed.insert(editor.clone(), revision);
        Ok(())
    }

    fn plan_commit(
        data: &Map<String, Value>,
        windows: &EditorWindows,
        editor: &EditorTarget,
        snapshot: EditorSessionSnapshot,
    ) -> Result<Vec<PrefsEntry>, &'static str> {
        let (id, focus_order) = windows.session_identity(editor).ok_or("MT_EDITOR_UNAVAILABLE")?;
        let primary = windows.target("main")
            .and_then(|target| windows.session_identity(&target))
            .map(|(id, _)| id)
            .unwrap_or(id);
        let mut profile = SessionProfile::hydrate(data, primary)?;
        let id = format!("{id:032x}");
        let mut entries = if profile.primary == id { snapshot.legacy_projection() } else { Vec::new() };
        profile.merge(SessionRecord { id, focus_order, snapshot });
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
    revision: u64,
    snapshot: EditorSessionSnapshot,
) -> Result<(), String> {
    let editor = windows.ready_target(window.label()).ok_or("MT_EDITOR_UNAVAILABLE")?;
    sessions.commit(&prefs, &windows, &editor, revision, snapshot)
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
    fn unknown_session_version_uses_legacy_read_without_replacing_the_unknown_envelope() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = PrefsState::from_path(dir.path().join("prefs.json"));
        let document = path(dir.path(), "legacy.md");
        prefs.set_many(snapshot(&document).legacy_projection()).unwrap();
        let unknown = json!({ "version": 99, "primary": "1", "records": [] });
        prefs.set(SESSION_KEY.into(), unknown.clone()).unwrap();
        let windows = EditorWindows::default();
        let editor = windows.register_primary().unwrap();
        assert_eq!(EditorSessions::read_preferences(&prefs, &windows, "main", vec![TABS.into()])[TABS], json!([document]));
        assert_eq!(EditorSessions::default().commit(&prefs, &windows, &editor, 1, snapshot(&document)).unwrap_err(), "MT_EDITOR_SESSION_INVALID");
        assert_eq!(prefs.get(SESSION_KEY), Some(unknown));
    }
}
