// START_MODULE_CONTRACT
//   PURPOSE: M-005 mt-prefs. Persistent key/value store + workspace-set
//            command that flips SecurityCtx sandbox. The legacy v1.x
//            import once deferred here shipped as the m005_migrate
//            module and was retired by C-13; the mt_migration namespace
//            below stays live for alpha-install detection and store
//            versioning.
//   SCOPE:   single JSON store at mt_paths::cache_root()/preferences.json.
//            Atomic write (temp+rename) so disk-full mid-write doesn't
//            corrupt the existing file. mt_prefs_set_many applies a whole
//            key/value batch (the renderer session profile) as one
//            transaction: one mutex acquisition, one save, one broadcast.
//            C-PREFS-WRITE-TRUTH: a failed save rolls the captured
//            pre-call values back under the SAME mutex acquisition (set
//            AND set_many; an absent-before key is removed, never a
//            Value::Null) so a rejected write cannot survive in memory
//            (BLOCK_PREFS_WRITE_ROLLED_BACK).
//            C-SESSION-DURABILITY: mt_prefs_get_many is the read-batch
//            mirror — one mutex acquisition, absent keys as null,
//            strictly read-only (no save, no generation change, no
//            broadcast; a read never fans out).
//            Corrupt file → quarantine to a preferences.json.corrupt
//            sibling (BLOCK_PREFS_QUARANTINED / BLOCK_PREFS_QUARANTINE_FAILED)
//            then empty defaults + stable MT_PREFS_CORRUPT marker.
//   DEPENDS: serde_json (Map<String, Value>), m013b::SecurityCtx
//            (sandbox setter), mt_paths (cache_root resolution).
//   LINKS:   docs/development-plan.xml Phase-B3 step-1;
//            docs/verification-plan.xml V-M-005;
//            .grace/changes/archive/C-13 (migration retirement).
//   STATUS:  Phase-B3 step-1 lite shipped.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   KEY_WORKSPACE_ROOT - Preference key for the active workspace root.
//   KEY_MIGRATION_NS - Preference namespace for the migration marker.
//   MIGRATION_SCHEMA_VERSION_ALPHA - Schema identifier for alpha installs.
//   KEY_APP_VERSION_CHANNEL - Version channel persisted during migration.
//   PrefsEntry - One entry in the atomic preferences batch.
//   FilePositionCompare - Expected committed snapshot for a conditional position write.
//   PrefsStore - JSON-backed preferences and atomic persistence.
//   PrefsStore::load_from - Read the store at its profile path.
//   PrefsStore::save - Persist the backing map.
//   PrefsStore::get - Borrow a preference from the map.
//   PrefsStore::set - Set a preference in the map.
//   PrefsStore::all - Borrow the whole preference map.
//   PrefsState - Committed preferences behind a store mutex.
//   PrefsState::boot - Load the profile and initialize legacy migration state.
//   PrefsState::from_path - Load a profile fixture for tests.
//   PrefsState::get - Clone one preference value.
//   PrefsState::startup_tab_bar_visibility - Read the canonical visibility choice without writing preferences.
//   PrefsState::startup_file_position - Clone one position from the committed store.
//   PrefsState::compare_file_positions - Commit only against the same position store snapshot.
//   PrefsState::contains_pinned_path - Check exact durable membership of a pinned path.
//   PrefsState::set - Persist one preference transaction.
//   PrefsState::set_many - Persist a batch in one atomic transaction.
//   PrefsState::update - Transform one key under the persistence lock in tests.
//   PrefsState::update_many - Transform related keys under the persistence lock.
//   PrefsState::update_many_with_rename - Inject the last write step in a batch update test.
//   PrefsState::get_many - Read a consistent subset of preference values.
//   PrefsState::update_with_rename - Inject the last write step in a single-key update test.
//   PrefsState::public_snapshot - Capture public preferences without private session data.
//   PrefsState::versioned_public_snapshot - Order the capture of public preferences.
//   PrefsState::all - Clone the full committed preference map in tests.
//   PrefsState::replace_from_snapshot - Restore a profile while holding the store lock.
//   replace_prefs_from_snapshot - Restore a profile without a running preference state.
//   PinPosition - Requested placement for a path-keyed pin intent.
//   PinIntent - Supported mutations of the committed pin list.
//   mt_prefs_mutate_pin - Apply a pin intent using the editor's native document ownership.
//   mt_prefs_get - Read one allowed preference.
//   mt_prefs_set - Persist one allowed preference.
//   mt_prefs_set_many - Persist an allowed preference batch.
//   mt_prefs_get_many - Read an allowed preference batch.
//   mt_prefs_get_all - Read the public preference snapshot.
//   workspace_set_inner - Apply the authorized workspace preference.
//   mt_workspace_set - Change the workspace for the calling editor.
//   restore_workspace - Restore the persisted workspace at startup.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - C-EDITOR-TAB-STRIP-DEFAULT: share the read-only startup visibility choice with the native View menu and editor bootstrap.
//   - C-READING-POSITION-CAS: compare under the rollback-capable preference lock before replacing positions.
//   - C-COLD-OPEN-POSITION-SNAPSHOT: read one committed position without IO or revision changes.
//   - C-SIDEBAR-FILES-RECENTS: verify the browser pin fixture against adopted ownership and persisted intent outcomes.
//   - C-EDITOR-MULTIWINDOW: number public preference reads and notifications in capture order.
//   - C-EDITOR-MULTIWINDOW T-004: serve a private one-shot recovery notice to the ready primary editor.
//   - 2026-12-03 C-SIDEBAR-FILES-RECENTS T-020: atomic grouped read/modify/save and path-keyed pin intent with post-commit invalidation.
//   - 2026-04-29 B3-step-1: lite store + workspace-set + corrupt-fallback.
//   - 2026-10-15 C-41 T-001: remove the M-025.3
//     override_unimplemented_follow_system_theme boot override — the
//     renderer now implements followSystemTheme (util/autoTheme.js), so a
//     persisted Auto must survive restarts; replaced by the
//     follow_system_theme_true_survives_reload test pin.
//   - 2026-10-28 C-UPDATER-ROLLBACK T-003: add the snapshot-restore
//     helpers the rollback manager uses — PrefsState::
//     replace_from_snapshot (store-mutex quiescence anchor for the GUI
//     restore path) and the free replace_prefs_from_snapshot (headless
//     CLI path); both write through the same atomic save machinery.
//   - 2026-11-21 C-SESSION-WRITE-ATOMICITY T-001: add the batch
//     transaction — the PrefsEntry { key, value } wire shape and
//     PrefsState::set_many (one mutex acquisition, every insert, exactly
//     one atomic save) behind the new mt_prefs_set_many command with ONE
//     mt::user-preference broadcast per batch; PrefsStore::save()
//     delegates to save_with_rename (the m068 injected-rename seam) so
//     tests can fail the final rename without touching production.
//   - 2026-11-21 C-SESSION-WRITE-ATOMICITY T-002: quarantine-on-load —
//     every corrupt branch moves the unreadable preferences.json aside to
//     the stable preferences.json.corrupt sibling before the
//     empty-defaults fallback (BLOCK_PREFS_QUARANTINED on success,
//     BLOCK_PREFS_QUARANTINE_FAILED otherwise), preserving the evidence
//     bytes instead of letting the next save silently overwrite them.
//   - 2026-11-23 C-SESSION-DURABILITY T-002: add the read batch —
//     PrefsState::get_many (one mutex acquisition, every absent key as
//     Value::Null, strictly read-only: no insert, no save, no generation
//     change, no broadcast) behind the new mt_prefs_get_many command
//     with the [Prefs][get_many][BLOCK_INVOKED] marker, registered in
//     main.rs beside mt_prefs_set_many; the read/write asymmetry is
//     deliberate (a read never fans out). Pinned by
//     get_many_returns_requested_keys_without_persisting (raw-bytes
//     byte-identity + no .tmp sibling).
//   - 2026-11-23 C-RECENTS-SERIALIZE T-002: add the encompassing
//     single-key read-modify-write — PrefsState::update mirrors the
//     set_many discipline verbatim (the store mutex is taken exactly
//     once, the transform closure receives the key's current value read
//     under the guard and produces the next value under the same
//     acquisition, at most one atomic save while the lock is still
//     held) with a None outcome signalling «unchanged» so nothing at
//     all persists (no save, no tmp, no rename, no generation change,
//     no broadcast); the #[cfg(test)] update_with_rename twin injects
//     the final rename exactly as set_many_with_rename does. The module
//     stays generic — no caller key literal lands here; get/set/
//     set_many/get_many/replace_from_snapshot and every mt_prefs_*
//     command keep their exact bodies. Pinned by
//     update_persists_the_transformed_value_with_exactly_one_save and
//     update_skips_the_save_when_the_transform_signals_unchanged.
//   - 2026-11-23 C-PREFS-WRITE-TRUTH: memory-side write rollback —
//     PrefsState::set and set_many capture each key's pre-call value
//     BEFORE the insert (a duplicate batch key at its FIRST batch
//     occurrence) and, when the atomic save fails, restore the captured
//     map under the SAME mutex acquisition (an absent-before key is
//     REMOVED, never re-inserted as Value::Null; the failure path works
//     on the already-held guard directly — no re-locking call, the Mutex
//     is non-reentrant) with the loud
//     [Prefs][rollback][BLOCK_PREFS_WRITE_ROLLED_BACK key=/batch=
//     err_kind=] marker (the key or batch size and the std::io::ErrorKind
//     class only, never a file path) and the original Err propagated
//     unchanged; the #[cfg(test)] set_with_rename seam (the single-key
//     mirror of set_many_with_rename) and the pins
//     failed_set_does_not_survive_the_next_successful_set,
//     set_many_failure_rolls_every_batch_key_back_out_of_memory and
//     set_many_duplicate_batch_key_rolls_back_to_the_precall_value prove
//     a rejected write survives neither the next successful write nor a
//     fresh from_path re-read; the save machinery, get/get_many/all,
//     from_path, the quarantine path, the migration marker and the
//     command bodies are untouched, no new command.
// END_CHANGE_SUMMARY

use crate::m013b::SecurityCtx;
use crate::mt_paths;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{atomic::{AtomicU64, Ordering}, Mutex};
use tauri::{Emitter, Manager, State};

const PREFS_FILENAME: &str = "preferences.json";
/// Special pref key that mirrors SecurityCtx.sandbox(). Renderer reads
/// this to know which folder is currently open.
pub const KEY_WORKSPACE_ROOT: &str = "workspaceRoot";

/// Phase-B3a step-7: alpha-channel migration markers. mark@alpha sets
/// app_version="alpha" so stable v2 (when it ships) can detect alpha
/// users + rerun missing migration sub-steps via mt_migration.
/// schema_version. Stable v2 ships with schema_version > the alpha's,
/// so any pref store created during alpha gets re-checked on first
/// stable launch.
pub const KEY_MIGRATION_NS: &str = "mt_migration";
/// Current migration schema version. Bumped when a new migration step
/// ships so older alpha installs re-run the missing pieces.
pub const MIGRATION_SCHEMA_VERSION_ALPHA: u32 = 1;
/// App-version channel marker: "alpha" / "stable" / "rc-N".
/// Renderer / updater inspect this to decide UX (show "alpha banner"
/// in title bar, refuse downgrade in F-UPDATER-WIRE-PLUGIN, etc.).
/// allow(dead_code) — current alpha-ship code uses the literal "alpha"
/// inline; this const is the contract surface for B4 stable/RC channels.
#[allow(dead_code)]
pub const KEY_APP_VERSION_CHANNEL: &str = "app_version";

/// C-SESSION-WRITE-ATOMICITY: one key/value pair of the mt_prefs_set_many
/// wire payload — the batched session profile (lastSessionTabs,
/// lastSessionActive, lastSessionFolders, lastSessionFormats).
#[derive(Deserialize)]
pub struct PrefsEntry {
    pub key: String,
    pub value: Value,
}

/// Loose-typed prefs store. Schema validation is the renderer's job
/// — backend persists arbitrary JSON value-typed keys. Atomic writes
/// guarantee no half-written file even on disk-full.
pub struct PrefsStore {
    path: PathBuf,
    data: Map<String, Value>,
}

impl PrefsStore {
    /// Resolve the prefs path from mt_paths. Returns None if cache_root
    /// is unavailable (very rare — env::HOME unset).
    fn default_path() -> Option<PathBuf> {
        mt_paths::cache_root().map(|root| root.join(PREFS_FILENAME))
    }

    /// Load from disk. Missing file → empty store (first launch, no
    /// quarantine). Corrupt JSON → quarantine the unreadable file to the
    /// stable preferences.json.corrupt sibling first (C-SESSION-WRITE-
    /// ATOMICITY), then empty store + BLOCK_PREFS_CORRUPT marker (matches
    /// V-M-005 scenario-3: "Corrupt prefs file falls back to defaults
    /// and logs a loud marker").
    pub fn load_from(path: PathBuf) -> Self {
        let data = match fs::read_to_string(&path) {
            Ok(content) => match serde_json::from_str::<Value>(&content) {
                Ok(Value::Object(map)) => map,
                Ok(other) => {
                    safe_eprintln!(
                        "[Prefs][load][BLOCK_PREFS_CORRUPT reason=non-object kind={}]",
                        match other {
                            Value::Null => "null",
                            Value::Bool(_) => "bool",
                            Value::Number(_) => "number",
                            Value::String(_) => "string",
                            Value::Array(_) => "array",
                            Value::Object(_) => unreachable!(),
                        }
                    );
                    Self::quarantine_and_defaults(&path)
                }
                Err(e) => {
                    safe_eprintln!("[Prefs][load][BLOCK_PREFS_CORRUPT reason=parse_failed err={e}]");
                    Self::quarantine_and_defaults(&path)
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                safe_eprintln!("[Prefs][load][BLOCK_FIRST_LAUNCH]");
                Map::new()
            }
            Err(e) => {
                safe_eprintln!("[Prefs][load][BLOCK_PREFS_CORRUPT reason=io err={e}]");
                Self::quarantine_and_defaults(&path)
            }
        };
        Self { path, data }
    }

    /// C-SESSION-WRITE-ATOMICITY T-002: move the unreadable store aside to
    /// the stable preferences.json.corrupt sibling — same directory, name
    /// derived from the file name only (never from store data) — so the
    /// corrupt bytes survive for diagnosis instead of being silently
    /// overwritten by the next save (m068 move-aside precedent). Quarantine
    /// failure is logged and never blocks boot; every path falls back to
    /// the empty defaults. Markers name the sibling by file name only.
    fn quarantine_and_defaults(path: &Path) -> Map<String, Value> {
        match path.file_name() {
            Some(name) => {
                let quarantine = path.with_file_name(format!("{}.corrupt", name.to_string_lossy()));
                match fs::rename(path, &quarantine) {
                    Ok(()) => safe_eprintln!(
                        "[Prefs][load][BLOCK_PREFS_QUARANTINED quarantine={}.corrupt]",
                        name.to_string_lossy()
                    ),
                    Err(e) => safe_eprintln!(
                        "[Prefs][load][BLOCK_PREFS_QUARANTINE_FAILED quarantine={}.corrupt err={e}]",
                        name.to_string_lossy()
                    ),
                }
            }
            None => {
                safe_eprintln!(
                    "[Prefs][load][BLOCK_PREFS_QUARANTINE_FAILED reason=no-file-name]"
                );
            }
        }
        Map::new()
    }

    /// C-SESSION-WRITE-ATOMICITY T-001: the rename step is injected (the
    /// m068 promote_staging_over_live seam) so tests can fail the final
    /// promote without touching the production path; save() delegates
    /// with the real fs::rename.
    fn save_with_rename(
        &self,
        rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
    ) -> Result<(), std::io::Error> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let serialized = serde_json::to_vec_pretty(&Value::Object(self.data.clone()))
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&serialized)?;
        f.sync_all()?;
        drop(f);
        rename(&tmp, &self.path)?;
        safe_eprintln!(
            "[Prefs][save][BLOCK_PERSISTED bytes={} keys={}]",
            serialized.len(),
            self.data.len()
        );
        Ok(())
    }

    /// Atomic write: write to .tmp sibling, fsync, rename over the
    /// canonical name. ENOSPC mid-write → original file untouched,
    /// .tmp orphaned (cleaned up on next save attempt by overwrite).
    pub fn save(&self) -> Result<(), std::io::Error> {
        self.save_with_rename(&|from, to| fs::rename(from, to))
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.data.get(key)
    }

    pub fn set(&mut self, key: String, value: Value) {
        self.data.insert(key, value);
    }

    pub fn all(&self) -> &Map<String, Value> {
        &self.data
    }
}

/// Tauri managed-state wrapper around PrefsStore + Mutex for interior
/// mutability across commands.
pub struct PrefsState {
    inner: Mutex<PrefsStore>,
    next_snapshot_revision: AtomicU64,
}

impl PrefsState {
    pub fn boot() -> Self {
        let path = PrefsStore::default_path().unwrap_or_else(|| PathBuf::from("preferences.json"));
        let store = PrefsStore::load_from(path);
        let state = Self {
            inner: Mutex::new(store),
            next_snapshot_revision: AtomicU64::new(1),
        };
        // Phase-B3a step-7: stamp the alpha channel marker on first
        // launch (or refresh it if an older alpha bumped the schema).
        // Stable v2 detects alpha installs via mt_migration.app_version
        // and reruns missing sub-steps based on schema_version.
        state.ensure_migration_marker();
        state
    }

    /// Initialize or upgrade the mt_migration namespace. Idempotent —
    /// running twice on the same store is a no-op when the schema
    /// version already matches.
    fn ensure_migration_marker(&self) {
        let existing = self.get(KEY_MIGRATION_NS);
        let needs_init = match &existing {
            Some(serde_json::Value::Object(map)) => {
                let v = map
                    .get("schema_version")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0);
                v < MIGRATION_SCHEMA_VERSION_ALPHA as u64
            }
            _ => true,
        };
        if needs_init {
            let mut map = match existing {
                Some(serde_json::Value::Object(m)) => m,
                _ => serde_json::Map::new(),
            };
            map.insert(
                "app_version".to_string(),
                serde_json::Value::String("alpha".to_string()),
            );
            map.insert(
                "schema_version".to_string(),
                serde_json::Value::Number(MIGRATION_SCHEMA_VERSION_ALPHA.into()),
            );
            map.insert(
                "marker_written_at".to_string(),
                serde_json::Value::Number(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0)
                        .into(),
                ),
            );
            let _ = self.set(KEY_MIGRATION_NS.to_string(), serde_json::Value::Object(map));
            safe_eprintln!(
                "[Prefs][migrate][BLOCK_MARKER_STAMPED app_version=alpha schema_version={MIGRATION_SCHEMA_VERSION_ALPHA}]"
            );
        }
    }

    /// For tests — load from an explicit path.
    #[cfg(test)]
    pub fn from_path(path: PathBuf) -> Self {
        Self {
            inner: Mutex::new(PrefsStore::load_from(path)),
            next_snapshot_revision: AtomicU64::new(1),
        }
    }

    pub fn get(&self, key: &str) -> Option<Value> {
        self.inner
            .lock()
            .expect("PrefsState mutex poisoned")
            .get(key)
            .cloned()
    }

    /// Resolve the canonical startup choice without reading aliases or writing defaults.
    pub(crate) fn startup_tab_bar_visibility(&self) -> bool {
        self.get("tabBarVisibility").and_then(|value| value.as_bool()).unwrap_or(true)
    }

    /// Snapshot a single authorized pathname's position without persistence.
    pub(crate) fn startup_file_position(&self, pathname: &str) -> Value {
        self.inner
            .lock()
            .expect("PrefsState mutex poisoned")
            .get(KEY_FILE_POSITIONS)
            .and_then(|store| store.get("files"))
            .and_then(|files| files.get(pathname))
            .cloned()
            .unwrap_or(Value::Null)
    }

    pub(crate) fn compare_file_positions(&self, expected: Value, value: Value) -> std::io::Result<bool> {
        self.update_many(|data| file_position_update(data, expected, value))
    }

    pub(crate) fn contains_pinned_path(&self, path: &str) -> bool {
        self.inner.lock().expect("PrefsState mutex poisoned")
            .get(KEY_PINNED_FILES)
            .and_then(Value::as_array)
            .is_some_and(|paths| paths.iter().any(|entry| entry.as_str() == Some(path)))
    }

    /// C-PREFS-WRITE-TRUTH: transactional on the memory side — the
    /// pre-call value is captured BEFORE the insert and, when the atomic
    /// save fails, restored under the SAME mutex acquisition (the Mutex
    /// is non-reentrant: the failure path touches the already-held
    /// guard directly and never re-locks a PrefsState call). An
    /// absent-before key is REMOVED from the map on rollback — never
    /// re-inserted as Value::Null — so a rejected write leaves the map
    /// exactly as it found it and cannot ride the next successful write
    /// to disk. The original Err propagates unchanged (the command
    /// bodies keep returning Err before any broadcast).
    pub fn set(&self, key: String, value: Value) -> Result<(), std::io::Error> {
        let mut guard = self.inner.lock().expect("PrefsState mutex poisoned");
        let mut previous = std::collections::BTreeMap::new();
        previous.insert(key.clone(), guard.data.get(&key).cloned());
        guard.set(key.clone(), value);
        if let Err(e) = guard.save() {
            Self::rollback_captured_values(&mut guard, previous, format!("key={key}"), &e);
            return Err(e);
        }
        Ok(())
    }

    /// C-PREFS-WRITE-TRUTH: the one shared failure path for the memory
    /// rollback — restore every captured pre-call value on the
    /// ALREADY-HELD guard through the module-visible guard.data field
    /// (the replace_from_snapshot :395 access shape; the Mutex is
    /// non-reentrant, so NO re-locking PrefsState call — no
    /// self.get/self.set/self.all/self.save — happens anywhere here) and
    /// log the loud rollback marker naming the key or the batch size and
    /// the std::io::ErrorKind class only, never a file path (the raw
    /// error text stays with the propagated Err).
    fn rollback_captured_values(
        guard: &mut PrefsStore,
        previous: std::collections::BTreeMap<String, Option<Value>>,
        marker: String,
        err: &std::io::Error,
    ) {
        for (key, value) in previous {
            match value {
                Some(value) => {
                    guard.data.insert(key, value);
                }
                None => {
                    guard.data.remove(&key);
                }
            }
        }
        safe_eprintln!(
            "[Prefs][rollback][BLOCK_PREFS_WRITE_ROLLED_BACK {marker} err_kind={}]",
            err.kind()
        );
    }

    /// C-SESSION-WRITE-ATOMICITY: apply a whole preference batch (the
    /// renderer session profile) as ONE transaction — the store mutex is
    /// taken exactly once, every entry is inserted under that lock, and
    /// save() runs exactly once (no intermediate flush, no per-key
    /// transaction, no lock release between inserts), so the whole
    /// profile lands as one temp+sync_all+rename generation.
    ///
    /// C-PREFS-WRITE-TRUTH: the batch is transactional on the memory
    /// side too — every key's pre-call value is captured at its FIRST
    /// batch occurrence (so a duplicate batch key captures the true
    /// pre-call value, never an intermediate insert of the same batch),
    /// and on a save Err the whole captured map restores atomically
    /// under the same guard (all-or-nothing: every fresh key removed,
    /// every overwritten key restored) before the original Err
    /// propagates. The get_many reader can never observe a rejected
    /// intermediate state: the rollback completes before the guard
    /// drops.
    pub fn set_many(&self, entries: Vec<PrefsEntry>) -> Result<(), std::io::Error> {
        let mut guard = self.inner.lock().expect("PrefsState mutex poisoned");
        let batch_size = entries.len();
        let previous = Self::capture_pre_call_values(&mut guard, entries.iter());
        for entry in entries {
            guard.set(entry.key, entry.value);
        }
        if let Err(e) = guard.save() {
            Self::rollback_captured_values(
                &mut guard,
                previous,
                format!("batch={batch_size}"),
                &e,
            );
            return Err(e);
        }
        Ok(())
    }

    /// C-PREFS-WRITE-TRUTH (review minor 3): capture each key's pre-call
    /// value at its FIRST batch occurrence — a duplicate batch key's
    /// capture is never overwritten by an intermediate insert of the
    /// same batch, so the rollback always restores the true pre-call
    /// value. Plain std BTreeMap: serde_json::Map's mutation surface is
    /// bound to Map&lt;String, Value&gt; and the rollback only needs
    /// deterministic (key, Option&lt;Value&gt;) pairs.
    fn capture_pre_call_values<'a>(
        guard: &mut PrefsStore,
        entries: impl Iterator<Item = &'a PrefsEntry>,
    ) -> std::collections::BTreeMap<String, Option<Value>> {
        let mut previous: std::collections::BTreeMap<String, Option<Value>> =
            std::collections::BTreeMap::new();
        for entry in entries {
            if !previous.contains_key(&entry.key) {
                previous.insert(entry.key.clone(), guard.data.get(&entry.key).cloned());
            }
        }
        previous
    }

    /// C-RECENTS-SERIALIZE T-002: the encompassing single-key
    /// read-modify-write — the set_many discipline mirrored for one key.
    /// The store mutex is taken exactly ONCE; the transform receives the
    /// key's current value read under the guard and produces the next
    /// value under the same acquisition (the transform must never call
    /// back into this Mutex — the mutex is non-reentrant and parking
    /// inside the closure would deadlock rather than pass, a design
    /// guard); save() runs at most once while the lock is still held
    /// (no release between read and write). A None outcome signals
    /// «unchanged» and persists NOTHING — no save, no tmp file, no
    /// rename, no generation change, no broadcast.
    #[cfg(test)]
    pub fn update(&self, key: &str, transform: impl FnOnce(Option<Value>) -> Option<Value>) -> Result<(), std::io::Error> {
        let mut guard = self.inner.lock().expect("PrefsState mutex poisoned");
        let current = guard.get(key).cloned();
        if let Some(next) = transform(current) {
            guard.set(key.to_string(), next);
            return guard.save();
        }
        Ok(())
    }

    /// Hold the preference lock across a logical edit of related keys.
    /// The result becomes observable only once the entire edit is saved.
    pub(crate) fn update_many<T>(
        &self,
        edit: impl FnOnce(&Map<String, Value>) -> (Vec<PrefsEntry>, T),
    ) -> std::io::Result<T> {
        self.update_many_with_save(edit, PrefsStore::save)
    }

    fn update_many_with_save<T>(
        &self,
        edit: impl FnOnce(&Map<String, Value>) -> (Vec<PrefsEntry>, T),
        save: impl FnOnce(&PrefsStore) -> std::io::Result<()>,
    ) -> std::io::Result<T> {
        let mut guard = self.inner.lock().expect("PrefsState mutex poisoned");
        let (entries, result) = edit(&guard.data);
        if entries.is_empty() {
            return Ok(result);
        }
        let batch_size = entries.len();
        let previous = Self::capture_pre_call_values(&mut guard, entries.iter());
        for entry in entries {
            guard.set(entry.key, entry.value);
        }
        if let Err(error) = save(&guard) {
            Self::rollback_captured_values(&mut guard, previous, format!("batch={batch_size}"), &error);
            return Err(error);
        }
        Ok(result)
    }

    #[cfg(test)]
    pub(crate) fn update_many_with_rename<T>(
        &self,
        edit: impl FnOnce(&Map<String, Value>) -> (Vec<PrefsEntry>, T),
        rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
    ) -> std::io::Result<T> {
        self.update_many_with_save(edit, |store| store.save_with_rename(rename))
    }

    /// C-SESSION-DURABILITY: the read-batch mirror of set_many — ONE
    /// mutex acquisition answering every requested key (absent keys as
    /// Value::Null, preserving the mt_prefs_get null-for-absent facade
    /// semantics). Strictly read-only by design: no insert, no save, no
    /// generation change and NO broadcast — the read/write asymmetry is
    /// deliberate (a read never fans out), so the on-disk generation is
    /// untouched by a restore read.
    pub fn get_many(&self, keys: Vec<String>) -> Map<String, Value> {
        let guard = self.inner.lock().expect("PrefsState mutex poisoned");
        keys.into_iter()
            .map(|key| {
                let value = guard.get(&key).cloned().unwrap_or(Value::Null);
                (key, value)
            })
            .collect()
    }

    /// C-SESSION-WRITE-ATOMICITY: test-only mirror of set_many with the
    /// final rename injected (the m068 promote_staging_over_live seam) so
    /// pins can fail the promote without touching the production path.
    /// C-PREFS-WRITE-TRUTH: the mirror carries the SAME memory-rollback
    /// transaction shape as set_many (capture-before-insert at the first
    /// batch occurrence, all-or-nothing restore under the same lock), so
    /// pins failing the promote prove the production contract.
    #[cfg(test)]
    fn set_many_with_rename(
        &self,
        entries: Vec<PrefsEntry>,
        rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
    ) -> Result<(), std::io::Error> {
        let mut guard = self.inner.lock().expect("PrefsState mutex poisoned");
        let batch_size = entries.len();
        let previous = Self::capture_pre_call_values(&mut guard, entries.iter());
        for entry in entries {
            guard.set(entry.key, entry.value);
        }
        if let Err(e) = guard.save_with_rename(rename) {
            Self::rollback_captured_values(
                &mut guard,
                previous,
                format!("batch={batch_size}"),
                &e,
            );
            return Err(e);
        }
        Ok(())
    }

    /// C-PREFS-WRITE-TRUTH T-001: the single-key mirror of
    /// set_many_with_rename — one mutex acquisition, one insert, and the
    /// final rename injected (the same m068 promote_staging_over_live
    /// seam) so pins can fail a SINGLE-key write's promote without
    /// touching the production path. The mirror carries the SAME
    /// memory-rollback transaction shape as set (capture-before-insert,
    /// absent-before key removed on rollback), so pins failing the
    /// promote prove the production contract.
    #[cfg(test)]
    fn set_with_rename(
        &self,
        key: String,
        value: Value,
        rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
    ) -> Result<(), std::io::Error> {
        let mut guard = self.inner.lock().expect("PrefsState mutex poisoned");
        let mut previous = std::collections::BTreeMap::new();
        previous.insert(key.clone(), guard.data.get(&key).cloned());
        guard.set(key.clone(), value);
        if let Err(e) = guard.save_with_rename(rename) {
            Self::rollback_captured_values(&mut guard, previous, format!("key={key}"), &e);
            return Err(e);
        }
        Ok(())
    }

    /// C-RECENTS-SERIALIZE T-002: test-only mirror of update with the
    /// final rename injected — the identical one-acquisition shape as
    /// set_many_with_rename (the m068 promote_staging_over_live seam),
    /// so pins can fail or count the promote without touching the
    /// production path.
    #[cfg(test)]
    pub(crate) fn update_with_rename(&self, key: &str, transform: impl FnOnce(Option<Value>) -> Option<Value>, rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>) -> Result<(), std::io::Error> {
        let mut guard = self.inner.lock().expect("PrefsState mutex poisoned");
        let current = guard.get(key).cloned();
        if let Some(next) = transform(current) {
            guard.set(key.to_string(), next);
            return guard.save_with_rename(rename);
        }
        Ok(())
    }

    fn public_preferences(data: &Map<String, Value>) -> Map<String, Value> {
        data.iter().filter(|(key, _)| !crate::m001_editor_sessions::is_session_preference(key))
            .map(|(key, value)| (key.clone(), value.clone())).collect()
    }

    pub(crate) fn public_snapshot(&self) -> Map<String, Value> {
        let guard = self.inner.lock().expect("PrefsState mutex poisoned");
        Self::public_preferences(guard.all())
    }

    pub(crate) fn versioned_public_snapshot(&self) -> Value {
        let guard = self.inner.lock().expect("PrefsState mutex poisoned");
        // Number snapshots under the same lock that protects the profile.
        let revision = self.next_snapshot_revision.fetch_add(1, Ordering::Relaxed);
        serde_json::json!({
            "preferencesRevision": revision,
            "preferences": Self::public_preferences(guard.all()),
        })
    }

    #[cfg(test)]
    pub fn all(&self) -> Map<String, Value> {
        self.inner
            .lock()
            .expect("PrefsState mutex poisoned")
            .all()
            .clone()
    }

    /// C-UPDATER-ROLLBACK: replace the live store's contents with a
    /// snapshot's map plus one extra key/value (the skip write), all
    /// under the store mutex — the quiescence anchor for the GUI
    /// restore path (in-flight mt_prefs_set calls serialize behind this
    /// lock; the renderer additionally awaits its outstanding prefs
    /// promises before invoking the restore command).
    pub fn replace_from_snapshot(
        &self,
        snapshot: &Path,
        extra_key: &str,
        extra_value: &str,
    ) -> Result<(), String> {
        let snap = PrefsStore::load_from(snapshot.to_path_buf());
        let mut guard = self.inner.lock().expect("PrefsState mutex poisoned");
        guard.data = snap.data.clone();
        guard.set(
            extra_key.to_string(),
            Value::String(extra_value.to_string()),
        );
        guard.save().map_err(|e| e.to_string())
    }
}

/// C-UPDATER-ROLLBACK: headless variant of the snapshot restore — no
/// live store exists (the pre-boot CLI path runs before Tauri), so the
/// canonical file is rewritten directly through the same atomic save.
pub fn replace_prefs_from_snapshot(
    snapshot: &Path,
    extra_key: &str,
    extra_value: &str,
) -> Result<(), String> {
    let target = PrefsStore::default_path().ok_or_else(|| "prefs path unavailable".to_string())?;
    let snap = PrefsStore::load_from(snapshot.to_path_buf());
    let mut store = PrefsStore {
        path: target,
        data: snap.data.clone(),
    };
    store.set(
        extra_key.to_string(),
        Value::String(extra_value.to_string()),
    );
    store.save().map_err(|e| e.to_string())
}

// ─── Tauri commands ─────────────────────────────────────────────────

// START_BLOCK_PIN_INTENT
// The committed list backs explicit pinned opens. Addition requires an
// adopted document, while removal and ordering remain app-wide actions.
const KEY_PINNED_FILES: &str = "pinnedFiles";
const KEY_FILE_POSITIONS: &str = "filePositions";

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PinPosition {
    Before,
    After,
}

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PinIntent {
    Set { path: String, pinned: bool },
    Move { path: String, destination: String, position: PinPosition },
}

fn pin_edit(
    intent: PinIntent,
) -> impl FnOnce(&Map<String, Value>) -> (Vec<PrefsEntry>, bool) {
    move |data| {
        let mut seen = std::collections::HashSet::new();
        let mut paths: Vec<String> = data.get(KEY_PINNED_FILES)
            .and_then(Value::as_array)
            .into_iter().flatten()
            .filter_map(Value::as_str)
            .filter(|path| !path.is_empty() && !path.contains('\0') && seen.insert(*path))
            .map(str::to_owned)
            .collect();
        let previous = paths.clone();
        match intent {
            PinIntent::Set { path, pinned } => {
                if pinned {
                    if path.is_empty() || path.contains('\0') || paths.contains(&path) {
                        return (Vec::new(), false);
                    }
                    paths.push(path);
                } else {
                    paths.retain(|entry| entry != &path);
                }
            }
            PinIntent::Move { path, destination, position } => {
                if path == destination || !paths.contains(&destination) {
                    return (Vec::new(), false);
                }
                let Some(source) = paths.iter().position(|entry| entry == &path) else {
                    return (Vec::new(), false);
                };
                let item = paths.remove(source);
                let target = paths.iter().position(|entry| entry == &destination)
                    .expect("validated pin destination");
                paths.insert(target + usize::from(matches!(position, PinPosition::After)), item);
            }
        }
        if paths == previous {
            return (Vec::new(), false);
        }
        (vec![PrefsEntry { key: KEY_PINNED_FILES.to_string(), value: serde_json::json!(paths) }], true)
    }
}

fn owns_saved_markdown_pin(
    windows: &crate::m001_editor_windows::EditorWindows,
    editor: &crate::m001_editor_windows::EditorTarget,
    path: &Path,
) -> bool {
    // The registry keys adopted documents by their canonical absolute path.
    path.is_absolute()
        && path.file_name().and_then(|name| name.to_str()).is_some_and(crate::m_v1_compat::is_markdown)
        && windows.adopted_owner(path).as_ref() == Some(editor)
}

/// Apply one idempotent pin operation to the latest persisted order.
#[tauri::command]
pub async fn mt_prefs_mutate_pin(
    intent: PinIntent,
    app: tauri::AppHandle,
    prefs: State<'_, PrefsState>,
    window: tauri::WebviewWindow,
    windows: State<'_, crate::m001_editor_windows::EditorWindows>,
) -> Result<bool, String> {
    if let PinIntent::Set { path, pinned: true } = &intent {
        let editor = windows.ready_target(window.label()).ok_or("MT_EDITOR_UNAVAILABLE")?;
        if !owns_saved_markdown_pin(&windows, &editor, Path::new(path)) {
            return Err("MT_DOCUMENT_PATH_DENIED".into());
        }
    }
    let changed = prefs.update_many(pin_edit(intent)).map_err(|error| error.to_string())?;
    if changed {
        if let Err(error) = app.emit("mt::pins::changed", ()) {
            safe_eprintln!("[Prefs][pins][BLOCK_EMIT_FAILED err={error}]");
        }
    }
    Ok(changed)
}
// END_BLOCK_PIN_INTENT

/// Read a single pref by key.
#[tauri::command]
pub async fn mt_prefs_get(
    key: String,
    prefs: State<'_, PrefsState>,
    windows: State<'_, crate::m001_editor_windows::EditorWindows>,
    sessions: State<'_, crate::m001_editor_sessions::EditorSessions>,
    window: tauri::WebviewWindow,
) -> Result<Value, String> {
    if key == crate::m001_editor_sessions::SESSION_RECOVERY_NOTICE_KEY {
        return Ok(Value::Bool(
            windows.ready_target(window.label()).is_some() && sessions.take_boot_recovery_notice(window.label()),
        ));
    }
    let mut map = crate::m001_editor_sessions::EditorSessions::read_preferences(
        &prefs, &windows, window.label(), vec![key.clone()],
    );
    Ok(map.remove(&key).unwrap_or(Value::Null))
}

#[derive(Deserialize)]
pub struct FilePositionCompare {
    expected: Value,
}

fn file_position_update(data: &Map<String, Value>, expected: Value, value: Value) -> (Vec<PrefsEntry>, bool) {
    let committed = data.get(KEY_FILE_POSITIONS).unwrap_or(&Value::Null);
    if committed != &expected {
        return (Vec::new(), false);
    }
    (vec![PrefsEntry { key: KEY_FILE_POSITIONS.into(), value }], true)
}

/// Write a single pref. Persists synchronously to disk (atomic via
/// .tmp + rename) AND broadcasts the new full snapshot to every
/// open window via `mt::user-preference` so cross-window state stays
/// in sync (e.g. theme picked in Settings reflects in editor).
///
/// Path B-clean W1: this is the canonical pref-set surface — replaces
/// the legacy `mt_set_user_preference` in m_v1_compat.rs which is
/// retired during W4 disassembly.
#[tauri::command]
pub async fn mt_prefs_set(
    key: String,
    value: Value,
    position_compare: Option<FilePositionCompare>,
    app: tauri::AppHandle,
    prefs: State<'_, PrefsState>,
) -> Result<Option<bool>, String> {
    if crate::m001_editor_sessions::is_session_preference(&key) {
        return Err("MT_EDITOR_SESSION_OWNERSHIP_REQUIRED".into());
    }
    if key == KEY_PINNED_FILES {
        return Err("MT_PREFS_PIN_INTENT_REQUIRED".into());
    }
    let accepted = if let Some(compare) = position_compare {
        if key != KEY_FILE_POSITIONS {
            return Err("MT_PREFS_POSITION_COMPARE_KEY".into());
        }
        if !prefs.compare_file_positions(compare.expected, value).map_err(|e| e.to_string())? {
            return Ok(Some(false));
        }
        Some(true)
    } else {
        prefs.set(key.clone(), value).map_err(|e| e.to_string())?;
        None
    };
    let snapshot = prefs.versioned_public_snapshot();
    // Broadcast to all webviews so cross-window listeners (registered
    // once at boot in src/renderer/src/bootstrap-ipc.js) update their
    // store state. Smart-review 2026-05-11 caught the swallowed Result
    // (F-THEME-DIAG: makes a silently-failed emit indistinguishable
    // from "broadcast worked but renderer ignored it" during smoke).
    if let Err(e) = app.emit("mt::user-preference", &snapshot) {
        safe_eprintln!("[Prefs][broadcast][BLOCK_EMIT_FAILED key={key} err={e}]");
    }
    safe_eprintln!(
        "[Prefs][broadcast][BLOCK_FANOUT count={} key={key}]",
        app.webview_windows().len()
    );
    Ok(accepted)
}

/// C-SESSION-WRITE-ATOMICITY: write a whole preference batch (the
/// renderer session profile) as ONE transaction — one mutex acquisition,
/// one atomic save, one broadcast — so the on-disk profile is always one
/// complete generation, never a torn mix of two. mt_prefs_get,
/// mt_prefs_set and mt_prefs_get_all keep their exact semantics;
/// mt_prefs_set stays the canonical single-key surface.
#[tauri::command]
pub async fn mt_prefs_set_many(
    entries: Vec<PrefsEntry>,
    app: tauri::AppHandle,
    prefs: State<'_, PrefsState>,
) -> Result<(), String> {
    if entries.iter().any(|entry| crate::m001_editor_sessions::is_session_preference(&entry.key)) {
        return Err("MT_EDITOR_SESSION_OWNERSHIP_REQUIRED".into());
    }
    if entries.iter().any(|entry| entry.key == KEY_PINNED_FILES) {
        return Err("MT_PREFS_PIN_INTENT_REQUIRED".into());
    }
    prefs.set_many(entries).map_err(|e| e.to_string())?;
    let snapshot = prefs.versioned_public_snapshot();
    // Same broadcast semantics as mt_prefs_set, once per batch (not once
    // per key): the full snapshot on mt::user-preference to every
    // webview so cross-window listeners stay in sync.
    if let Err(e) = app.emit("mt::user-preference", &snapshot) {
        safe_eprintln!("[Prefs][broadcast][BLOCK_EMIT_FAILED key=set_many err={e}]");
    }
    safe_eprintln!(
        "[Prefs][broadcast][BLOCK_FANOUT count={} key=set_many]",
        app.webview_windows().len()
    );
    Ok(())
}

/// C-SESSION-DURABILITY: read a whole preference batch (the renderer
/// session profile) as ONE request — one mutex acquisition, absent keys
/// as null, strictly read-only (no save, no generation change, no
/// broadcast). The read-batch mirror of mt_prefs_set_many so the
/// restore payload travels in one round-trip; mt_prefs_get stays the
/// canonical single-key surface.
#[tauri::command]
pub async fn mt_prefs_get_many(
    keys: Vec<String>,
    prefs: State<'_, PrefsState>,
    windows: State<'_, crate::m001_editor_windows::EditorWindows>,
    window: tauri::WebviewWindow,
) -> Result<Value, String> {
    let map = crate::m001_editor_sessions::EditorSessions::read_preferences(
        &prefs, &windows, window.label(), keys,
    );
    safe_eprintln!(
        "[Prefs][get_many][BLOCK_INVOKED keys={}]",
        map.len()
    );
    Ok(Value::Object(map))
}

/// Snapshot all prefs as an object. Useful for renderer bootstrap.
#[tauri::command]
pub async fn mt_prefs_get_all(prefs: State<'_, PrefsState>, include_revision: Option<bool>) -> Result<Value, String> {
    if include_revision == Some(true) {
        let snapshot = prefs.versioned_public_snapshot();
        let count = snapshot["preferences"].as_object().map_or(0, Map::len);
        safe_eprintln!("[Prefs][get_all][BLOCK_INVOKED keys={count}]");
        return Ok(snapshot);
    }
    let all = prefs.public_snapshot();
    safe_eprintln!("[Prefs][get_all][BLOCK_INVOKED keys={}]", all.len());
    Ok(Value::Object(all))
}

/// Pure-logic workspace setter. Validates the path, canonicalizes,
/// updates SecurityCtx + persists to prefs. Extracted so unit tests can
/// drive the whole flow without an AppHandle / Tauri State wrapper.
pub(crate) fn workspace_set_inner(
    path: &str,
    sec: &SecurityCtx,
    prefs: &PrefsState,
) -> Result<(), String> {
    let p = PathBuf::from(path);
    if !p.exists() {
        return Err(format!("workspace path does not exist: {path}"));
    }
    if !p.is_dir() {
        return Err(format!("workspace path is not a directory: {path}"));
    }
    let canonical = fs::canonicalize(&p).map_err(|e| e.to_string())?;
    safe_eprintln!(
        "[Prefs][workspace][BLOCK_WORKSPACE_SET path={}]",
        canonical.display()
    );
    sec.set_sandbox(canonical.clone());
    prefs
        .set(
            KEY_WORKSPACE_ROOT.to_string(),
            Value::String(canonical.display().to_string()),
        )
        .map_err(|e| e.to_string())
}

/// Open a workspace folder. Validates the path, updates SecurityCtx
/// sandbox, persists to prefs[KEY_WORKSPACE_ROOT]. The renderer's
/// "Open Folder" menu calls this.
#[tauri::command]
pub async fn mt_workspace_set(
    path: String,
    sec: State<'_, SecurityCtx>,
    prefs: State<'_, PrefsState>,
) -> Result<(), String> {
    workspace_set_inner(&path, sec.inner(), prefs.inner())
}

/// Restore the workspace from prefs at boot. Called from main.rs after
/// PrefsState construction. If KEY_WORKSPACE_ROOT exists and the folder
/// still exists, sets SecurityCtx; otherwise no-op.
pub fn restore_workspace(prefs: &PrefsState, sec: &SecurityCtx) {
    if let Some(Value::String(p)) = prefs.get(KEY_WORKSPACE_ROOT) {
        let path = Path::new(&p);
        if path.is_dir() {
            sec.set_sandbox(path.to_path_buf());
            safe_eprintln!("[Prefs][workspace][BLOCK_WORKSPACE_RESTORED path={p}]");
        } else {
            safe_eprintln!("[Prefs][workspace][BLOCK_WORKSPACE_VANISHED path={p}]");
        }
    } else {
        safe_eprintln!("[Prefs][workspace][BLOCK_WORKSPACE_UNSET]");
    }
}

// C-41 T-001: the M-025.3 `override_unimplemented_follow_system_theme`
// boot override was REMOVED. It force-flipped any persisted
// followSystemTheme=true back to false on every launch because the
// renderer had no prefers-color-scheme wiring; C-41 T-001 ships that
// wiring (util/autoTheme.js + app.vue matchMedia listener + the
// Auto/Light/Dark title-bar button), so Auto now works AND survives
// restarts. No migration rewrites stored prefs: users who explicitly
// chose a theme keep followSystemTheme=false exactly as stored.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_position_compare_persists_one_current_value_and_refuses_a_stale_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        let prefs = PrefsState::from_path(path.clone());
        let initial = serde_json::json!({"version": 1, "files": {}});
        let latest = serde_json::json!({"version": 1, "files": {"/peer.md": {"scrollTop": 22}}});
        assert!(prefs.compare_file_positions(Value::Null, initial.clone()).unwrap());
        assert!(prefs.compare_file_positions(initial.clone(), latest.clone()).unwrap());

        let committed_bytes = fs::read(&path).unwrap();
        assert!(!prefs.compare_file_positions(initial.clone(), initial).unwrap());
        assert_eq!(fs::read(&path).unwrap(), committed_bytes);
        assert_eq!(prefs.get(KEY_FILE_POSITIONS), Some(latest.clone()));
        assert_eq!(PrefsState::from_path(path).get(KEY_FILE_POSITIONS), Some(latest));
    }

    #[test]
    fn reading_position_compare_write_failure_rolls_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        let prefs = PrefsState::from_path(path.clone());
        let latest = serde_json::json!({"version": 1, "files": {"/peer.md": {"scrollTop": 22}}});
        assert!(prefs.compare_file_positions(Value::Null, latest.clone()).unwrap());
        let committed_bytes = fs::read(&path).unwrap();

        let failed = prefs.update_many_with_rename(
            |data| file_position_update(data, latest.clone(), Value::Null),
            &|_, _| Err(std::io::Error::other("test promotion failure")),
        );

        assert!(failed.is_err());
        assert_eq!(prefs.get(KEY_FILE_POSITIONS), Some(latest));
        assert_eq!(fs::read(path).unwrap(), committed_bytes);
    }

    #[test]
    fn cold_open_position_reads_only_the_exact_committed_record() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        let prefs = PrefsState::from_path(path.clone());
        assert_eq!(prefs.startup_file_position("/docs/main.md"), Value::Null);

        let record = serde_json::json!({
            "scrollTop": 120,
            "muyaIndexCursor": {"anchor": {"line": 8, "ch": 4}, "focus": {"line": 8, "ch": 4}},
            "savedAt": 100
        });
        prefs.set("filePositions".into(), serde_json::json!({
            "version": 1,
            "files": {
                "/docs/main.md": record.clone(),
                "/other/main.md": {"scrollTop": 299}
            }
        })).unwrap();
        let bytes_before = fs::read(&path).unwrap();
        let revision_before = prefs.next_snapshot_revision.load(Ordering::Relaxed);

        assert_eq!(prefs.startup_file_position("/docs/main.md"), record);
        assert_eq!(prefs.startup_file_position("/docs/missing.md"), Value::Null);
        assert_eq!(fs::read(&path).unwrap(), bytes_before);
        assert_eq!(prefs.next_snapshot_revision.load(Ordering::Relaxed), revision_before);
    }

    #[test]
    fn public_preference_snapshots_order_reads_and_broadcasts_without_session_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("prefs.json");
        let prefs = PrefsState::from_path(path.clone());
        prefs.set("fontSize".into(), serde_json::json!(14)).unwrap();
        let stale = prefs.versioned_public_snapshot();
        prefs.set_many(vec![
            PrefsEntry { key: "fontSize".into(), value: serde_json::json!(18) },
            PrefsEntry { key: crate::m001_editor_sessions::SESSION_KEY.into(), value: serde_json::json!({}) },
        ]).unwrap();
        let latest = prefs.versioned_public_snapshot();
        let hydration = prefs.versioned_public_snapshot();
        assert_eq!(stale["preferences"]["fontSize"], 14);
        assert_eq!(latest["preferences"]["fontSize"], 18);
        assert_eq!(hydration["preferences"], latest["preferences"]);
        assert_eq!(stale["preferencesRevision"], 1);
        assert_eq!(latest["preferencesRevision"], 2);
        assert_eq!(hydration["preferencesRevision"], 3);
        assert!(latest["preferences"].get(crate::m001_editor_sessions::SESSION_KEY).is_none());
        assert!(prefs.public_snapshot().get("preferencesRevision").is_none());
        assert!(PrefsState::from_path(path).get("preferencesRevision").is_none());
    }
    use serde_json::json;
    use tempfile::TempDir;

    #[test]
    fn startup_tab_bar_visibility_uses_only_the_canonical_boolean_without_writing() {
        for (profile, expected) in [
            (json!({"tabBarVisibility": false, "showTabBar": true}), false),
            (json!({"tabBarVisibility": true, "tabBarVisible": false}), true),
            (json!({"tabBarVisibility": null, "showTabBar": false}), true),
            (json!({"tabBarVisibility": "false", "showTabBar": false}), true),
            (json!({"tabBarVisible": false}), true),
        ] {
            let dir = TempDir::new().unwrap();
            let path = dir.path().join("preferences.json");
            let bytes = serde_json::to_vec(&profile).unwrap();
            std::fs::write(&path, &bytes).unwrap();
            let prefs = PrefsState::from_path(path.clone());

            assert_eq!(prefs.startup_tab_bar_visibility(), expected, "{profile}");
            assert_eq!(std::fs::read(path).unwrap(), bytes);
        }
    }

    #[test]
    fn pin_intent_matches_browser_contract_fixture() {
        use crate::m001_editor_windows::{EditorWindows, OpenAdmission};

        let fixtures: Value = serde_json::from_str(include_str!("../../tests/e2e/fixtures/native-ipc-parity.json")).unwrap();
        for case in fixtures["pins"].as_array().unwrap() {
            let name = case["name"].as_str().unwrap();
            let dir = TempDir::new().unwrap();
            let root = dir.path().canonicalize().unwrap();
            let path_for = |name: &str| {
                // Keep the wire spelling on Windows, where Path::join normalizes
                // dot segments when the canonical root has a verbatim prefix.
                let separator = std::path::MAIN_SEPARATOR_STR;
                let mut spelling = root.as_os_str().to_owned();
                spelling.push(separator);
                spelling.push(name.replace('/', separator));
                spelling.into_string().unwrap()
            };
            let as_paths = |names: &Value| names.as_array().unwrap().iter()
                .map(|name| path_for(name.as_str().unwrap())).collect::<Vec<_>>();
            let prefs = PrefsState::from_path(root.join("preferences.json"));
            prefs.set(KEY_PINNED_FILES.into(), json!(as_paths(&case["before"]))).unwrap();

            let windows = EditorWindows::default();
            let main = windows.register_primary().unwrap();
            let peer = windows.reserve_editor(None).unwrap();
            windows.mark_ready(&main);
            windows.mark_ready(&peer);
            if let Some(claimed) = case["claimed"].as_str() {
                let path = root.join(claimed);
                std::fs::write(&path, "fixture").unwrap();
                let owner = if case["owner"] == "main" { &main } else { &peer };
                let OpenAdmission::Deliver(ticket) = windows.reserve_open(owner, path).unwrap() else {
                    panic!("{name}: expected a claim");
                };
                if case["adopted"] == true {
                    assert!(windows.begin_adoption(owner, &ticket.wire()));
                    assert!(windows.commit_adoption(owner, &ticket.wire()));
                }
            }

            let mut args = case["intent"].clone();
            for key in ["path", "destination"] {
                if let Some(name) = args[key].as_str() {
                    let spelling = path_for(name);
                    if name.split('/').any(|component| component == "..") {
                        assert!(
                            Path::new(&spelling).components().any(
                                |component| component == std::path::Component::ParentDir
                            ),
                            "{name}: fixture must retain its parent-directory component"
                        );
                    }
                    args[key] = json!(spelling);
                }
            }
            let intent: PinIntent = serde_json::from_value(args).unwrap();
            let result = match &intent {
                PinIntent::Set { path, pinned: true }
                    if !owns_saved_markdown_pin(&windows, &main, Path::new(path)) => json!("MT_DOCUMENT_PATH_DENIED"),
                _ => json!(prefs.update_many(pin_edit(intent)).unwrap()),
            };
            assert_eq!(result, case["result"], "{name}");
            assert_eq!(prefs.get(KEY_PINNED_FILES), Some(json!(as_paths(&case["after"]))), "{name}");
        }
    }

    #[test]
    fn pin_intent_requires_the_live_adopted_saved_markdown_owner() {
        use crate::m001_editor_windows::{EditorWindows, OpenAdmission};
        let windows = EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        let peer = windows.reserve_editor(None).unwrap();
        assert!(windows.mark_ready(&primary));
        assert!(windows.mark_ready(&peer));
        let directory = TempDir::new().unwrap();
        let file = directory.path().canonicalize().unwrap().join("notes.md");
        std::fs::write(&file, "# notes").unwrap();

        assert!(!owns_saved_markdown_pin(&windows, &primary, &file));
        let OpenAdmission::Deliver(ticket) = windows.reserve_open(&primary, file.clone()).unwrap() else {
            panic!("expected a new document reservation");
        };
        assert!(!owns_saved_markdown_pin(&windows, &primary, &file));
        assert!(windows.begin_adoption(&primary, &ticket.wire()));
        assert!(windows.commit_adoption(&primary, &ticket.wire()));
        assert!(owns_saved_markdown_pin(&windows, &primary, &file));
        assert!(!owns_saved_markdown_pin(&windows, &peer, &file));
        assert!(!owns_saved_markdown_pin(&windows, &primary, Path::new("notes.md")));
        windows.remove(&primary);
        assert!(!owns_saved_markdown_pin(&windows, &primary, &file));
    }

    #[test]
    fn pin_intent_reopen_uses_exact_persisted_membership() {
        let dir = TempDir::new().unwrap();
        let profile = dir.path().join("preferences.json");
        let prefs = PrefsState::from_path(profile.clone());
        let path = "/example/Left/Twin.md";
        assert!(!prefs.contains_pinned_path(path));
        prefs.update_many(pin_edit(PinIntent::Set { path: path.into(), pinned: true })).unwrap();
        let restored = PrefsState::from_path(profile);
        assert!(restored.contains_pinned_path(path));
        assert!(!restored.contains_pinned_path("/example/Right/Twin.md"));
        restored.update_many(pin_edit(PinIntent::Set { path: path.into(), pinned: false })).unwrap();
        assert!(!restored.contains_pinned_path(path));
    }

    #[test]
    fn pin_intent_is_idempotent_and_reorders_against_committed_paths() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("preferences.json");
        let prefs = PrefsState::from_path(file.clone());
        for path in ["/a.md", "/b.md", "/c.md"] {
            assert!(prefs.update_many(pin_edit(PinIntent::Set { path: path.into(), pinned: true })).unwrap());
        }
        assert!(!prefs.update_many(pin_edit(PinIntent::Set { path: "/a.md".into(), pinned: true })).unwrap());
        std::thread::scope(|scope| {
            let add = scope.spawn(|| prefs.update_many(pin_edit(PinIntent::Set {
                path: "/concurrent.md".into(), pinned: true,
            })));
            let reorder = scope.spawn(|| prefs.update_many(pin_edit(PinIntent::Move {
                path: "/a.md".into(), destination: "/c.md".into(), position: PinPosition::After,
            })));
            assert!(add.join().unwrap().unwrap());
            assert!(reorder.join().unwrap().unwrap());
        });
        assert!(prefs.update_many(pin_edit(PinIntent::Set { path: "/c.md".into(), pinned: false })).unwrap());
        assert!(!prefs.update_many(pin_edit(PinIntent::Move {
            path: "/b.md".into(), destination: "/c.md".into(), position: PinPosition::Before
        })).unwrap());
        assert_eq!(PrefsState::from_path(file).get(KEY_PINNED_FILES),
            Some(json!(["/b.md", "/a.md", "/concurrent.md"])));
    }

    #[test]
    fn pin_intent_preserves_legacy_bytes_on_no_op_and_canonicalizes_on_move() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("preferences.json");
        let prefs = PrefsState::from_path(file.clone());
        prefs.set(KEY_PINNED_FILES.into(), json!([
            "/a.md", "", "/b.md", "/a.md", "bad\0.md", 42, "/c.md",
        ])).unwrap();
        let legacy = std::fs::read(&file).unwrap();

        for intent in [
            PinIntent::Set { path: "".into(), pinned: true },
            PinIntent::Set { path: "bad\0.md".into(), pinned: true },
            PinIntent::Set { path: "/missing.md".into(), pinned: false },
            PinIntent::Move {
                path: "/a.md".into(), destination: "/a.md".into(), position: PinPosition::After,
            },
            PinIntent::Move {
                path: "/missing.md".into(), destination: "/b.md".into(), position: PinPosition::Before,
            },
            PinIntent::Move {
                path: "/a.md".into(), destination: "/b.md".into(), position: PinPosition::Before,
            },
        ] {
            assert!(!prefs.update_many(pin_edit(intent)).unwrap());
        }
        assert_eq!(std::fs::read(&file).unwrap(), legacy);

        assert!(prefs.update_many(pin_edit(PinIntent::Move {
            path: "/c.md".into(), destination: "/a.md".into(), position: PinPosition::Before,
        })).unwrap());
        assert_eq!(PrefsState::from_path(file).get(KEY_PINNED_FILES),
            Some(json!(["/c.md", "/a.md", "/b.md"])));
    }

    #[test]
    fn pin_failed_write_keeps_the_committed_order_for_the_next_writer() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("preferences.json");
        let prefs = PrefsState::from_path(file.clone());
        prefs.set(KEY_PINNED_FILES.into(), json!(["/a.md", "/b.md"])).unwrap();
        let fail_rename = |_: &Path, _: &Path| Err(std::io::Error::other("injected pin write failure"));
        assert!(prefs.update_many_with_rename(pin_edit(PinIntent::Move {
            path: "/a.md".into(), destination: "/b.md".into(), position: PinPosition::After
        }), &fail_rename).is_err());
        assert!(prefs.update_many(pin_edit(PinIntent::Set { path: "/new.md".into(), pinned: true })).unwrap());
        assert_eq!(PrefsState::from_path(file).get(KEY_PINNED_FILES),
            Some(json!(["/a.md", "/b.md", "/new.md"])));
    }

    #[test]
    fn first_launch_returns_empty_store() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path);
        assert!(state.all().is_empty());
        assert!(state.get("anything").is_none());
    }

    #[test]
    fn set_get_roundtrip() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path);
        state
            .set("theme".to_string(), Value::String("dark".to_string()))
            .unwrap();
        state.set("fontSize".to_string(), json!(14)).unwrap();
        state
            .set(
                "spellchecker".to_string(),
                json!({ "enabled": true, "lang": "en_US" }),
            )
            .unwrap();
        assert_eq!(
            state.get("theme"),
            Some(Value::String("dark".to_string()))
        );
        assert_eq!(state.get("fontSize"), Some(json!(14)));
        assert_eq!(
            state.get("spellchecker"),
            Some(json!({ "enabled": true, "lang": "en_US" }))
        );
    }

    #[test]
    fn persistence_across_reloads() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state1 = PrefsState::from_path(path.clone());
        state1
            .set("k".to_string(), Value::String("v".to_string()))
            .unwrap();
        // New PrefsState reads the same file.
        let state2 = PrefsState::from_path(path);
        assert_eq!(state2.get("k"), Some(Value::String("v".to_string())));
    }

    #[test]
    fn corrupt_json_falls_back_to_empty() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let garbage = "{ this is not valid JSON";
        std::fs::write(&path, garbage).unwrap();
        let corrupt_sibling = dir.path().join("preferences.json.corrupt");
        let state = PrefsState::from_path(path.clone());
        // C-SESSION-WRITE-ATOMICITY T-002: corrupt → empty defaults AND
        // the original bytes are quarantined aside to the .corrupt
        // sibling; a subsequent set works (overwrites the canonical path
        // with a valid store).
        assert!(state.all().is_empty());
        assert_eq!(
            std::fs::read_to_string(&corrupt_sibling).unwrap(),
            garbage,
            "the corrupt bytes are preserved at the quarantine sibling"
        );
        state
            .set("recovery".to_string(), Value::Bool(true))
            .unwrap();
        // File now contains valid JSON.
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("recovery"));
    }

    #[test]
    fn non_object_root_is_corrupt() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        std::fs::write(&path, "[1, 2, 3]").unwrap();
        let state = PrefsState::from_path(path.clone());
        assert!(state.all().is_empty());
        // C-SESSION-WRITE-ATOMICITY T-002: the non-object-root bytes are
        // quarantined aside too, intact at the .corrupt sibling.
        let sibling = dir.path().join("preferences.json.corrupt");
        assert_eq!(std::fs::read_to_string(&sibling).unwrap(), "[1, 2, 3]");
        assert!(!path.exists(), "the unreadable file was renamed away");
    }

    #[test]
    fn set_many_writes_session_profile_in_one_transaction() {
        // C-SESSION-WRITE-ATOMICITY T-001: the whole session profile lands
        // as ONE temp+sync_all+rename transaction — exactly one rename
        // invocation for the whole batch, a complete new generation on
        // disk, and every key readable by a fresh store.
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path.clone());
        // Previous generation: a non-session key plus distinct
        // lastSession* values.
        state
            .set("theme".to_string(), Value::String("dark".to_string()))
            .unwrap();
        state
            .set("lastSessionTabs".to_string(), json!(["/old/a.md"]))
            .unwrap();
        let previous_bytes = std::fs::read(&path).unwrap();

        let renames = std::cell::RefCell::new(0usize);
        let entries = vec![
            PrefsEntry {
                key: "lastSessionTabs".to_string(),
                value: json!(["/new/a.md", "/new/b.md"]),
            },
            PrefsEntry {
                key: "lastSessionActive".to_string(),
                value: json!("/new/b.md"),
            },
            PrefsEntry {
                key: "lastSessionFolders".to_string(),
                value: json!(["/new"]),
            },
            PrefsEntry {
                key: "lastSessionFormats".to_string(),
                value: json!([{
                    "pathname": "/new/a.md",
                    "format": {
                        "encoding": "utf8",
                        "isBom": false,
                        "lineEnding": "lf",
                        "finalNewline": 3
                    },
                    "dirty": false
                }]),
            },
        ];
        state
            .set_many_with_rename(entries, &|from, to| {
                *renames.borrow_mut() += 1;
                fs::rename(from, to)
            })
            .unwrap();
        assert_eq!(
            *renames.borrow(),
            1,
            "exactly ONE rename for the whole batch"
        );

        // The on-disk file holds the complete new generation.
        let bytes = std::fs::read(&path).unwrap();
        assert_ne!(bytes, previous_bytes, "the on-disk generation advanced");
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("lastSessionTabs"));
        assert!(content.contains("lastSessionActive"));
        assert!(content.contains("lastSessionFolders"));
        assert!(content.contains("lastSessionFormats"));
        assert!(content.contains("/new/b.md"));
        assert!(!content.contains("/old/a.md"), "previous values replaced");

        // A fresh PrefsState reads every key back.
        let fresh = PrefsState::from_path(path);
        assert_eq!(
            fresh.get("lastSessionTabs"),
            Some(json!(["/new/a.md", "/new/b.md"]))
        );
        assert_eq!(fresh.get("lastSessionActive"), Some(json!("/new/b.md")));
        assert_eq!(fresh.get("lastSessionFolders"), Some(json!(["/new"])));
        assert!(fresh.get("lastSessionFormats").is_some());
        assert_eq!(
            fresh.get("theme"),
            Some(Value::String("dark".to_string()))
        );
    }

    #[test]
    fn set_many_failure_keeps_previous_generation_and_never_promotes_tmp() {
        // C-SESSION-WRITE-ATOMICITY T-001: a failed final rename returns
        // the error and leaves the live file at exactly the previous
        // generation — no partial or mixed content, and the .tmp sibling
        // never became the live file.
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let tmp = dir.path().join("preferences.json.tmp");
        let state = PrefsState::from_path(path.clone());
        state
            .set("theme".to_string(), Value::String("dark".to_string()))
            .unwrap();
        state
            .set("lastSessionTabs".to_string(), json!(["/old/a.md"]))
            .unwrap();
        let previous_bytes = std::fs::read(&path).unwrap();

        let entries = vec![PrefsEntry {
            key: "lastSessionTabs".to_string(),
            value: json!(["/new/a.md"]),
        }];
        let err = state
            .set_many_with_rename(entries, &|_from, _to| {
                Err(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    "injected rename failure",
                ))
            })
            .unwrap_err();
        assert!(
            err.to_string().contains("injected rename failure"),
            "the error reaches the caller: {err}"
        );

        // The live file still holds exactly the previous generation.
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes, previous_bytes, "previous generation survives");
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("/old/a.md"));
        assert!(
            !content.contains("/new/a.md"),
            "no partial or mixed content"
        );
        // The .tmp sibling (if still present mid-transaction) never
        // became the live file — proven by the byte equality above.
        assert!(!tmp.is_dir());
    }

    #[test]
    fn update_persists_the_transformed_value_with_exactly_one_save() {
        // C-RECENTS-SERIALIZE T-002: the encompassing single-key update —
        // the transform receives the key's current value read under the
        // guard, exactly ONE atomic save runs for one update (the
        // counting rename seam), and a fresh store reads the transformed
        // value back.
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path.clone());
        state
            .set("theme".to_string(), Value::String("dark".to_string()))
            .unwrap();

        let renames = std::cell::RefCell::new(0usize);
        let seen_current = std::cell::RefCell::new(None);
        state
            .update_with_rename(
                "theme",
                &|current: Option<Value>| {
                    *seen_current.borrow_mut() = current.clone();
                    Some(Value::String("light".to_string()))
                },
                &|from, to| {
                    *renames.borrow_mut() += 1;
                    fs::rename(from, to)
                },
            )
            .unwrap();

        assert_eq!(
            seen_current.borrow().as_ref().unwrap(),
            &Value::String("dark".to_string()),
            "the closure receives the key's current value read under the guard"
        );
        assert_eq!(
            *renames.borrow(),
            1,
            "exactly ONE rename for one encompassing update"
        );
        let fresh = PrefsState::from_path(path);
        assert_eq!(
            fresh.get("theme"),
            Some(Value::String("light".to_string()))
        );
    }

    #[test]
    fn failed_set_does_not_survive_the_next_successful_set() {
        // C-PREFS-WRITE-TRUTH T-001: the scout contract — a failed
        // single-key write leaves NOTHING behind. The Err reaches the
        // caller; the key (absent before the call) is removed from
        // memory immediately after (never left in place, never a
        // Value::Null); the next successful set persists only accepted
        // values, so a fresh PrefsState re-read (the restart leg) holds
        // key2 and no key1.
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path.clone());
        // Previous generation: a non-batch key through the ordinary set.
        state
            .set("theme".to_string(), Value::String("dark".to_string()))
            .unwrap();

        let err = state
            .set_with_rename(
                "key1".to_string(),
                Value::String("rejected".to_string()),
                &|_from, _to| {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::Other,
                        "injected rename failure",
                    ))
                },
            )
            .unwrap_err();
        assert!(
            err.to_string().contains("injected rename failure"),
            "the error reaches the caller: {err}"
        );
        assert_eq!(
            state.get("key1"),
            None,
            "the absent-before key is REMOVED from memory on rollback, never left and never Null"
        );

        // The next successful write carries only the accepted value.
        state
            .set("key2".to_string(), Value::String("accepted".to_string()))
            .unwrap();
        let fresh = PrefsState::from_path(path);
        assert_eq!(
            fresh.get("key2"),
            Some(Value::String("accepted".to_string()))
        );
        assert!(
            fresh.get("key1").is_none(),
            "a failed set(key1) is NOT carried to disk by the next successful set(key2)"
        );
    }

    #[test]
    fn update_skips_the_save_when_the_transform_signals_unchanged() {
        // C-RECENTS-SERIALIZE T-002: a None transform outcome persists
        // NOTHING — zero renames, the raw store-file bytes are
        // byte-identical after the call, and no .tmp sibling exists (no
        // tmp file, no rename, no generation change).
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path.clone());
        state
            .set("theme".to_string(), Value::String("dark".to_string()))
            .unwrap();
        let previous_bytes = std::fs::read(&path).unwrap();
        let tmp = dir.path().join("preferences.json.tmp");

        let renames = std::cell::RefCell::new(0usize);
        let seen_current = std::cell::RefCell::new(None);
        state
            .update_with_rename(
                "theme",
                &|current: Option<Value>| {
                    *seen_current.borrow_mut() = current.clone();
                    None
                },
                &|from, to| {
                    *renames.borrow_mut() += 1;
                    fs::rename(from, to)
                },
            )
            .unwrap();

        assert_eq!(
            seen_current.borrow().as_ref().unwrap(),
            &Value::String("dark".to_string()),
            "the closure received the key's current value under the guard"
        );
        assert_eq!(
            *renames.borrow(),
            0,
            "an unchanged transform performs zero saves"
        );
        assert_eq!(
            std::fs::read(&path).unwrap(),
            previous_bytes,
            "the raw store file is byte-identical after the skipped save"
        );
        assert!(!tmp.exists(), "an unchanged transform leaves no .tmp sibling");
    }

    #[test]
    fn set_many_failure_rolls_every_batch_key_back_out_of_memory() {
        // C-PREFS-WRITE-TRUTH T-001: the batch twin — a failed set_many
        // rolls EVERY batch key back: fresh keys are absent from memory,
        // the overwritten key holds its exact pre-call value, the raw
        // store bytes stay at the previous generation, and a fresh
        // re-read carries none of the batch's new values.
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path.clone());
        state
            .set("theme".to_string(), Value::String("dark".to_string()))
            .unwrap();
        state
            .set("lastSessionTabs".to_string(), json!(["/old/a.md"]))
            .unwrap();
        let previous_bytes = std::fs::read(&path).unwrap();

        let entries = vec![
            PrefsEntry {
                key: "brandNewKey".to_string(),
                value: json!("fresh"),
            },
            PrefsEntry {
                key: "anotherFreshKey".to_string(),
                value: json!(42),
            },
            PrefsEntry {
                key: "lastSessionTabs".to_string(),
                value: json!(["/new/a.md"]),
            },
        ];
        let err = state
            .set_many_with_rename(entries, &|_from, _to| {
                Err(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    "injected rename failure",
                ))
            })
            .unwrap_err();
        assert!(
            err.to_string().contains("injected rename failure"),
            "the error reaches the caller: {err}"
        );

        assert_eq!(
            state.get("brandNewKey"),
            None,
            "fresh batch key absent from memory"
        );
        assert_eq!(
            state.get("anotherFreshKey"),
            None,
            "second fresh batch key absent from memory"
        );
        assert_eq!(
            state.get("lastSessionTabs"),
            Some(json!(["/old/a.md"])),
            "the overwritten key holds its exact pre-call value"
        );

        // Disk side: the previous generation survives untouched.
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes, previous_bytes, "previous generation survives");

        // Restart leg: a fresh re-read carries none of the batch values.
        let fresh = PrefsState::from_path(path);
        assert!(fresh.get("brandNewKey").is_none());
        assert!(fresh.get("anotherFreshKey").is_none());
        assert_eq!(fresh.get("lastSessionTabs"), Some(json!(["/old/a.md"])));
    }

    #[test]
    fn set_many_duplicate_batch_key_rolls_back_to_the_precall_value() {
        // C-PREFS-WRITE-TRUTH T-001 (review minor 3): a duplicate batch
        // key captures at its FIRST occurrence, so the rollback restores
        // the true pre-call value — never an intermediate insert of the
        // same batch.
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path);
        state
            .set("dup".to_string(), Value::String("before".to_string()))
            .unwrap();

        let entries = vec![
            PrefsEntry {
                key: "dup".to_string(),
                value: Value::String("mid".to_string()),
            },
            PrefsEntry {
                key: "dup".to_string(),
                value: Value::String("after".to_string()),
            },
        ];
        let err = state
            .set_many_with_rename(entries, &|_from, _to| {
                Err(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    "injected rename failure",
                ))
            })
            .unwrap_err();
        assert!(
            err.to_string().contains("injected rename failure"),
            "the error reaches the caller: {err}"
        );
        assert_eq!(
            state.get("dup"),
            Some(Value::String("before".to_string())),
            "the rollback restores the first-occurrence (pre-call) value, not an intermediate batch insert"
        );
    }

    #[test]
    fn get_many_returns_requested_keys_without_persisting() {
        // C-SESSION-DURABILITY T-001: the read batch returns EXACTLY the
        // requested keys — every absent key mapped to Value::Null (the
        // mt_prefs_get null-for-absent semantics) — and is strictly
        // read-only: no store-file write, no .tmp sibling, no generation
        // change. The injected-rename seam does not apply here (a
        // read-only command has no save to inject); the byte-identity of
        // the raw store file before/after is the no-persist proof (the
        // raw-bytes discipline of the set_many pins above).
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path.clone());
        // Previous generation: a non-session key plus a distinct
        // lastSessionTabs value.
        state
            .set("theme".to_string(), Value::String("dark".to_string()))
            .unwrap();
        state
            .set("lastSessionTabs".to_string(), json!(["/old/a.md"]))
            .unwrap();
        let previous_bytes = std::fs::read(&path).unwrap();
        let tmp = dir.path().join("preferences.json.tmp");

        let keys = vec![
            "lastSessionTabs".to_string(),
            "theme".to_string(),
            "lastSessionActive".to_string(),
            "neverUsedKey".to_string(),
        ];
        let result = state.get_many(keys);

        assert_eq!(result.len(), 4, "exactly the requested keys, no more");
        assert_eq!(
            result.get("lastSessionTabs"),
            Some(&json!(["/old/a.md"])),
            "a present key answers its stored value"
        );
        assert_eq!(
            result.get("theme"),
            Some(&Value::String("dark".to_string())),
            "a present non-session key answers its stored value"
        );
        assert_eq!(
            result.get("lastSessionActive"),
            Some(&Value::Null),
            "an absent-but-session key maps to null"
        );
        assert_eq!(
            result.get("neverUsedKey"),
            Some(&Value::Null),
            "a never-used key maps to null"
        );

        // Strictly read-only: the raw bytes are byte-identical and no
        // .tmp sibling exists — no store-file write happened at all.
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(
            bytes, previous_bytes,
            "a read never writes the store file"
        );
        assert!(
            !tmp.exists(),
            "a read leaves no .tmp sibling behind"
        );
    }

    #[test]
    fn corrupt_store_file_is_quarantined_aside_not_overwritten() {
        // C-SESSION-WRITE-ATOMICITY T-002: the corrupt store's bytes move
        // to the stable preferences.json.corrupt sibling and survive a
        // subsequent save untouched; a missing store file (first launch)
        // quarantines nothing.
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let garbage = "{ this is not valid JSON";
        std::fs::write(&path, garbage).unwrap();
        let sibling = dir.path().join("preferences.json.corrupt");

        let state = PrefsState::from_path(path.clone());

        // Corrupt → empty defaults AND the evidence moved aside intact.
        assert!(state.all().is_empty());
        assert!(!path.exists(), "the corrupt file was renamed away");
        assert_eq!(std::fs::read_to_string(&sibling).unwrap(), garbage);

        // A missing store file produces no .corrupt sibling — first
        // launch is not a quarantine.
        let dir2 = TempDir::new().unwrap();
        let path2 = dir2.path().join("preferences.json");
        let fresh = PrefsState::from_path(path2);
        assert!(fresh.all().is_empty());
        assert!(
            !dir2.path().join("preferences.json.corrupt").exists(),
            "first launch performs no quarantine"
        );

        // A subsequent save writes a fresh store at the canonical path;
        // the quarantined evidence bytes stay untouched.
        state
            .set("recovery".to_string(), Value::Bool(true))
            .unwrap();
        let canonical = std::fs::read_to_string(&path).unwrap();
        assert!(canonical.contains("recovery"));
        assert_eq!(
            std::fs::read_to_string(&sibling).unwrap(),
            garbage,
            "the quarantined evidence is never rewritten"
        );
    }

    #[test]
    fn save_is_atomic() {
        // Write a value, verify the .tmp sibling is gone after save.
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let tmp = dir.path().join("preferences.json.tmp");
        let state = PrefsState::from_path(path.clone());
        state
            .set("k".to_string(), Value::String("v".to_string()))
            .unwrap();
        assert!(path.exists(), "final file must exist");
        assert!(!tmp.exists(), ".tmp must be renamed away");
    }

    #[test]
    fn follow_system_theme_true_survives_reload() {
        // C-41 T-001: the M-025.3 boot override that force-flipped a
        // persisted followSystemTheme=true back to false is gone — Auto
        // mode must survive a restart now that the renderer implements
        // the prefers-color-scheme flow. Pin the store-level persistence
        // (no boot-time rewrite of this key anywhere).
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path.clone());
        state
            .set("followSystemTheme".to_string(), Value::Bool(true))
            .unwrap();
        drop(state);
        let reloaded = PrefsState::from_path(path);
        assert_eq!(
            reloaded.get("followSystemTheme").and_then(|v| v.as_bool()),
            Some(true)
        );
    }

    #[test]
    fn restore_workspace_sets_sandbox_when_path_valid() {
        let dir = TempDir::new().unwrap();
        let prefs_path = dir.path().join("preferences.json");
        let workspace = dir.path().to_path_buf();
        let prefs = PrefsState::from_path(prefs_path);
        prefs
            .set(
                KEY_WORKSPACE_ROOT.to_string(),
                Value::String(workspace.display().to_string()),
            )
            .unwrap();
        let sec = SecurityCtx::default();
        restore_workspace(&prefs, &sec);
        assert_eq!(sec.sandbox(), workspace);
    }

    #[test]
    fn restore_workspace_skips_when_path_vanished() {
        let dir = TempDir::new().unwrap();
        let prefs_path = dir.path().join("preferences.json");
        let prefs = PrefsState::from_path(prefs_path);
        prefs
            .set(
                KEY_WORKSPACE_ROOT.to_string(),
                Value::String("/nonexistent-1234567890".to_string()),
            )
            .unwrap();
        let sec = SecurityCtx::default();
        let original = sec.sandbox();
        restore_workspace(&prefs, &sec);
        // Sandbox unchanged when target doesn't exist.
        assert_eq!(sec.sandbox(), original);
    }

    #[test]
    fn migration_marker_stamped_on_fresh_boot() {
        // PrefsState::boot() default_path is system cache — for tests
        // we replicate the boot logic over a tempdir path.
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path);
        state.ensure_migration_marker();
        let v = state.get(KEY_MIGRATION_NS).unwrap();
        assert_eq!(v["app_version"], json!("alpha"));
        assert_eq!(v["schema_version"], json!(MIGRATION_SCHEMA_VERSION_ALPHA));
        assert!(v["marker_written_at"].is_number());
    }

    #[test]
    fn migration_marker_idempotent_on_same_schema() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path);
        state.ensure_migration_marker();
        let first = state.get(KEY_MIGRATION_NS).unwrap();
        let first_ts = first["marker_written_at"].as_u64().unwrap();
        // Sleep briefly so a second stamp would have a different ts.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        state.ensure_migration_marker();
        let second = state.get(KEY_MIGRATION_NS).unwrap();
        let second_ts = second["marker_written_at"].as_u64().unwrap();
        assert_eq!(first_ts, second_ts, "idempotent: ts should NOT change");
    }

    #[test]
    fn migration_marker_upgrades_on_bumped_schema() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path);
        // Plant an old-schema marker.
        let mut map = serde_json::Map::new();
        map.insert("app_version".to_string(), json!("alpha"));
        map.insert("schema_version".to_string(), json!(0u32));
        map.insert("marker_written_at".to_string(), json!(1u64));
        state.set(KEY_MIGRATION_NS.to_string(), Value::Object(map)).unwrap();
        // Boot logic re-runs.
        state.ensure_migration_marker();
        let v = state.get(KEY_MIGRATION_NS).unwrap();
        assert_eq!(v["schema_version"], json!(MIGRATION_SCHEMA_VERSION_ALPHA));
        assert_ne!(v["marker_written_at"], json!(1u64));
    }

    #[test]
    fn restore_workspace_unset_is_noop() {
        let dir = TempDir::new().unwrap();
        let prefs_path = dir.path().join("preferences.json");
        let prefs = PrefsState::from_path(prefs_path);
        let sec = SecurityCtx::default();
        let original = sec.sandbox();
        restore_workspace(&prefs, &sec);
        assert_eq!(sec.sandbox(), original);
    }

    #[test]
    fn workspace_set_inner_happy_path_canonicalizes_and_persists() {
        let dir = TempDir::new().unwrap();
        let prefs_path = dir.path().join("preferences.json");
        let prefs = PrefsState::from_path(prefs_path);
        let sec = SecurityCtx::default();
        let workspace = dir.path().to_path_buf();
        workspace_set_inner(workspace.to_str().unwrap(), &sec, &prefs).unwrap();
        let canonical = fs::canonicalize(&workspace).unwrap();
        assert_eq!(sec.sandbox(), canonical);
        // Pref was persisted as the canonical display string.
        let stored = prefs.get(KEY_WORKSPACE_ROOT).unwrap();
        assert_eq!(stored, Value::String(canonical.display().to_string()));
    }

    #[test]
    fn workspace_set_inner_rejects_nonexistent_path() {
        let dir = TempDir::new().unwrap();
        let prefs = PrefsState::from_path(dir.path().join("p.json"));
        let sec = SecurityCtx::default();
        let original = sec.sandbox();
        let err =
            workspace_set_inner("/nonexistent-12345-workspace", &sec, &prefs).unwrap_err();
        assert!(err.contains("does not exist"), "got {err}");
        // Sandbox unchanged on rejection.
        assert_eq!(sec.sandbox(), original);
        assert!(prefs.get(KEY_WORKSPACE_ROOT).is_none());
    }

    #[test]
    fn workspace_set_inner_rejects_path_that_is_a_file() {
        let dir = TempDir::new().unwrap();
        let prefs = PrefsState::from_path(dir.path().join("p.json"));
        let sec = SecurityCtx::default();
        let file = dir.path().join("a-file.txt");
        std::fs::write(&file, "x").unwrap();
        let err = workspace_set_inner(file.to_str().unwrap(), &sec, &prefs).unwrap_err();
        assert!(err.contains("is not a directory"), "got {err}");
    }

    #[test]
    fn prefs_store_save_roundtrip_writes_pretty_json() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let mut store = PrefsStore::load_from(path.clone());
        store.set("theme".to_string(), Value::String("dark".to_string()));
        store.save().unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        // Pretty-printed: contains a newline.
        assert!(raw.contains('\n'));
        assert!(raw.contains("\"theme\""));
        assert!(raw.contains("\"dark\""));
    }

    #[test]
    fn prefs_store_all_returns_full_map() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let mut store = PrefsStore::load_from(path);
        store.set("a".to_string(), json!(1));
        store.set("b".to_string(), json!(2));
        let all = store.all();
        assert_eq!(all.len(), 2);
        assert_eq!(all.get("a"), Some(&json!(1)));
        assert_eq!(all.get("b"), Some(&json!(2)));
    }

    #[test]
    fn prefs_state_get_returns_none_for_missing_key() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let state = PrefsState::from_path(path);
        assert!(state.get("ghost").is_none());
    }
}
