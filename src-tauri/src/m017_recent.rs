// FILE: src-tauri/src/m017_recent.rs
// VERSION: 1.3.0
// START_MODULE_CONTRACT
//   PURPOSE: M-017 mt-recent-docs. List of recently-opened files +
//            folders, persisted to prefs[KEY_RECENT_DOCS]. Renderer
//            "Open Recent" menu and the C-46 welcome screen read +
//            write via this module.
//   SCOPE:   add/list/clear; remove-by-path + insert-at (welcome
//            screen "Remove from list" + 5s Undo restoring exact
//            order); bounded list size; dedupe-by-path
//            (most-recent-first ordering). NO per-platform OS
//            integration (macOS NSDocumentController / Windows
//            JumpList) — those are F-RECENT-OS-INTEGRATION.
//   DEPENDS: m005_prefs (PrefsState); m047_bookmarks (grant moments and
//            queued persistence-failure warnings; current access is retained).
//   LINKS:   docs/development-plan.xml Phase-B3 step-8;
//            v1.2.3 src/main/menu/actions/recently-used-documents.js
//            for the upstream behavior (10-item cap, dedupe);
//            .grace/changes/archive/C-46 (welcome screen remove/undo).
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   KEY_RECENT_DOCS - prefs key holding the recent-docs array
//   MAX_RECENT_DOCS - list cap (10, matching v1.2.3)
//   recent_add_inner - pure-logic add (dedupe, promote to head, cap)
//   recent_remove_inner - pure-logic remove returning the old index
//   recent_insert_inner - pure-logic insert-at (Undo of remove)
//   contains_recent_path - exact membership in the listed Recent documents
//   mt_recent_add - command: add a path (also records a security bookmark)
//   mt_recent_list - command: snapshot the list, most-recent first
//   mt_recent_clear - command: clear the list
//   mt_recent_remove - command: remove a path, returns Some(old index)
//   mt_recent_insert - command: insert a path at an index
//   mt_recent_list_dated - command: snapshot the list with promotion dates
//   mt_recent_remove_with_receipt - command: remove a path and return a receipt for Undo
//   mt_recent_restore - command: restore a removed entry from its receipt
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - C-RECENT-OPEN-ANY-WINDOW: exact membership check over the same normalized list the Recent commands return, for verified Recent row opens.
//   - C-SIDEBAR-FILES-RECENTS: verify the browser Recent fixture against native receipt eligibility and promotion.
//   - 2026-12-03 C-SIDEBAR-FILES-RECENTS T-020: use a single atomic preferences edit for paths, UTC promotions and clear epoch. Add coherent dated snapshots and receipt-aware Undo.
//   - 2026-11-23 C-RECENTS-SERIALIZE T-002: recent_add_inner moves onto
//     the encompassing PrefsState::update — ONE store-mutex acquisition
//     spans the whole load→modify→save, so two overlapping adds can no
//     longer erase each other's insert — through the shared
//     skip/dedupe transform (recent_add_closure: dedupe-by-path,
//     promote-to-head, MAX_RECENT_DOCS = 10 cap, exact element-sequence
//     unchanged skip) with the console-only
//     [Recent][add][BLOCK_RECENT_UNCHANGED count=N] skip marker; an
//     unchanged add returns Ok with NO store write (no tmp, no rename,
//     no new generation). The #[cfg(test)] recent_add_inner_with_rename
//     variant delegates the persist to PrefsState::update_with_rename;
//     the #[cfg(test)] gap seam call site is retired with the
//     un-encompassed body (scaffolding stays inert — the concurrency
//     pin dispatches on Done). The [Recent][add][BLOCK_RECENT_UPDATED
//     count=] marker, the Ok/Err contract, every command signature and
//     the m047_bookmarks::remember grant moment (outside the lock,
//     ahead of the list write) are unchanged; mt_recent_clear keeps its
//     unconditional store write; recent_remove_inner/recent_insert_inner
//     keep byte-identical bodies. Pinned by
//     recent_concurrent_adds_from_two_threads_both_persist,
//     recent_unchanged_head_add_skips_the_persist,
//     recent_changed_add_still_persists_through_the_seam and
//     recent_add_performs_at_most_one_save_through_the_seam.
//   - 2026-11-15 C-BOOKMARK-PERSISTENCE-DURABILITY: consume bookmark failures
//     through the queued notice channel while preserving recent-add behavior.
//   LAST_CHANGE: 2026-10-15 C-46 review: header normalized to the
//     canonical START/END contract + MODULE_MAP form (grace lint); the
//     insert-dedupe test mixed &str and String in one vec! and did not
//     compile (cargo test recent was red).
//   - 2026-10-15 C-46: mt_recent_remove (+ mt_recent_insert for the
//     Undo toast) — remove returns the old index so the renderer can
//     restore the exact previous order.
//   - 2026-04-29 B3-step-8: initial impl.
// END_CHANGE_SUMMARY

use crate::m005_prefs::{PrefsEntry, PrefsState};
use serde_json::{Map, Value};
use tauri::{Emitter, State};

/// Prefs key holding the recent-docs array.
pub const KEY_RECENT_DOCS: &str = "recentDocuments";

/// Cap matching v1.2.3's 10-item limit. Configurable in F-RECENT-CAP-PREF.
pub const MAX_RECENT_DOCS: usize = 10;

const KEY_RECENT_DATES: &str = "recentDocumentPromotions";
const KEY_RECENT_EPOCH: &str = "recentDocumentsClearEpoch";

fn path_list(value: Option<&Value>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    value.and_then(Value::as_array).into_iter().flatten()
        .filter_map(Value::as_str)
        .filter(|path| !path.is_empty() && !path.contains('\0') && seen.insert(*path))
        .take(MAX_RECENT_DOCS)
        .map(str::to_owned)
        .collect()
}

fn load(prefs: &PrefsState) -> Vec<String> {
    path_list(prefs.get(KEY_RECENT_DOCS).as_ref())
}

/// Exact membership in the listed Recent documents. Uses the same
/// normalization (dedupe, cap, no empty or NUL entries) as the list the
/// renderer shows, so only a path the user can see in Recent qualifies.
pub(crate) fn contains_recent_path(prefs: &PrefsState, path: &str) -> bool {
    load(prefs).iter().any(|entry| entry == path)
}

#[cfg(test)]
fn store(prefs: &PrefsState, list: &[String]) -> Result<(), String> {
    prefs.set(KEY_RECENT_DOCS.to_string(), serde_json::json!(list)).map_err(|error| error.to_string())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentEntry {
    path: String,
    promoted_at: Option<i64>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentRemoval {
    path: String,
    index: usize,
    promoted_at: Option<i64>,
    epoch: u64,
}

struct RecentState {
    paths: Vec<String>,
    dates: std::collections::BTreeMap<String, i64>,
    epoch: u64,
}

fn valid_promotion(time: i64) -> bool {
    (0..=8_640_000_000_000_000).contains(&time)
}

impl RecentState {
    fn from_prefs(data: &Map<String, Value>) -> Self {
        let paths = path_list(data.get(KEY_RECENT_DOCS));
        let stored_dates = data.get(KEY_RECENT_DATES).and_then(Value::as_object);
        let dates = paths.iter().filter_map(|path| {
            let time = stored_dates?.get(path)?.as_i64()?;
            valid_promotion(time).then(|| (path.clone(), time))
        }).collect();
        let epoch = data.get(KEY_RECENT_EPOCH).and_then(Value::as_u64).unwrap_or(0);
        Self { paths, dates, epoch }
    }

    fn into_prefs(mut self) -> Vec<PrefsEntry> {
        self.paths.truncate(MAX_RECENT_DOCS);
        self.dates.retain(|path, _| self.paths.contains(path));
        vec![
            PrefsEntry { key: KEY_RECENT_DOCS.to_string(), value: serde_json::json!(self.paths) },
            PrefsEntry { key: KEY_RECENT_DATES.to_string(), value: serde_json::json!(self.dates) },
            PrefsEntry { key: KEY_RECENT_EPOCH.to_string(), value: serde_json::json!(self.epoch) },
        ]
    }
}

fn promote(path: &str, now_ms: Option<i64>) -> impl FnOnce(&Map<String, Value>) -> (Vec<PrefsEntry>, bool) + '_ {
    move |data| {
        let mut state = RecentState::from_prefs(data);
        if path.is_empty() || path.contains('\0') || state.paths.first().is_some_and(|head| head == path) {
            safe_eprintln!("[Recent][add][BLOCK_RECENT_UNCHANGED count={}]", state.paths.len());
            return (Vec::new(), false);
        }
        state.paths.retain(|entry| entry != path);
        state.paths.insert(0, path.to_owned());
        if let Some(now) = now_ms.filter(|time| valid_promotion(*time)) {
            state.dates.insert(path.to_owned(), now);
        }
        safe_eprintln!("[Recent][add][BLOCK_RECENT_UPDATED count={}]", state.paths.len().min(MAX_RECENT_DOCS));
        (state.into_prefs(), true)
    }
}

fn current_time_ms() -> Option<i64> {
    let elapsed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(elapsed.as_millis()).ok()
}

pub(crate) fn recent_add_inner(prefs: &PrefsState, path: &str) -> Result<bool, String> {
    prefs.update_many(promote(path, current_time_ms())).map_err(|error| error.to_string())
}

#[cfg(test)]
fn recent_add_inner_with_rename(
    prefs: &PrefsState,
    path: &str,
    rename: &dyn Fn(&std::path::Path, &std::path::Path) -> std::io::Result<()>,
) -> Result<bool, String> {
    prefs.update_many_with_rename(promote(path, current_time_ms()), rename).map_err(|error| error.to_string())
}

fn notify_history(app: &tauri::AppHandle) {
    if let Err(error) = app.emit("mt::recent::changed", ()) {
        safe_eprintln!("[Recent][broadcast][BLOCK_EMIT_FAILED err={error}]");
    }
}

#[tauri::command]
pub async fn mt_recent_add(path: String, app: tauri::AppHandle, prefs: State<'_, PrefsState>) -> Result<(), String> {
    if let Err(error) = crate::m047_bookmarks::remember(&path) {
        crate::m047_bookmarks::report_persistence_failure(&error);
    }
    if recent_add_inner(prefs.inner(), &path)? {
        notify_history(&app);
    }
    Ok(())
}

#[tauri::command]
pub async fn mt_recent_list(prefs: State<'_, PrefsState>) -> Result<Vec<String>, String> {
    Ok(load(prefs.inner()))
}

#[tauri::command]
pub async fn mt_recent_list_dated(prefs: State<'_, PrefsState>) -> Result<Vec<RecentEntry>, String> {
    let data = prefs.get_many(vec![KEY_RECENT_DOCS.to_string(), KEY_RECENT_DATES.to_string()]);
    let state = RecentState::from_prefs(&data);
    Ok(state.paths.into_iter().map(|path| RecentEntry {
        promoted_at: state.dates.get(&path).copied(),
        path,
    }).collect())
}

fn clear_history(prefs: &PrefsState) -> Result<(), String> {
    prefs.update_many(|data| {
        let mut state = RecentState::from_prefs(data);
        state.paths.clear();
        state.epoch = state.epoch.wrapping_add(1);
        (state.into_prefs(), ())
    }).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn mt_recent_clear(app: tauri::AppHandle, prefs: State<'_, PrefsState>) -> Result<(), String> {
    clear_history(prefs.inner())?;
    safe_eprintln!("[Recent][clear][BLOCK_RECENT_CLEARED]");
    notify_history(&app);
    Ok(())
}

// START_BLOCK_RECENT_REMOVE
fn remove_with_receipt(prefs: &PrefsState, path: &str) -> Result<Option<RecentRemoval>, String> {
    prefs.update_many(|data| {
        let mut state = RecentState::from_prefs(data);
        let Some(index) = state.paths.iter().position(|entry| entry == path) else {
            return (Vec::new(), None);
        };
        let path = state.paths.remove(index);
        let receipt = RecentRemoval {
            promoted_at: state.dates.remove(&path),
            epoch: state.epoch,
            path,
            index,
        };
        safe_eprintln!("[Recent][remove][BLOCK_RECENT_UPDATED removed_at={index} count={}]", state.paths.len());
        (state.into_prefs(), Some(receipt))
    }).map_err(|error| error.to_string())
}

#[cfg(test)]
fn recent_remove_inner(prefs: &PrefsState, path: &str) -> Result<Option<usize>, String> {
    Ok(remove_with_receipt(prefs, path)?.map(|receipt| receipt.index))
}

#[tauri::command]
pub async fn mt_recent_remove_with_receipt(path: String, app: tauri::AppHandle, prefs: State<'_, PrefsState>) -> Result<Option<RecentRemoval>, String> {
    let receipt = remove_with_receipt(prefs.inner(), &path)?;
    if receipt.is_some() {
        notify_history(&app);
    }
    Ok(receipt)
}

#[tauri::command]
pub async fn mt_recent_remove(path: String, app: tauri::AppHandle, prefs: State<'_, PrefsState>) -> Result<Option<usize>, String> {
    Ok(mt_recent_remove_with_receipt(path, app, prefs).await?.map(|receipt| receipt.index))
}
// END_BLOCK_RECENT_REMOVE

// START_BLOCK_RECENT_INSERT
fn insert_history(prefs: &PrefsState, path: &str, index: usize, receipt: Option<&RecentRemoval>) -> Result<bool, String> {
    prefs.update_many(|data| {
        let mut state = RecentState::from_prefs(data);
        if path.is_empty() || path.contains('\0') {
            return (Vec::new(), false);
        }
        if let Some(receipt) = receipt {
            if receipt.epoch != state.epoch || state.paths.iter().any(|entry| entry == path) {
                return (Vec::new(), false);
            }
            if let Some(time) = receipt.promoted_at.filter(|time| valid_promotion(*time)) {
                state.dates.insert(path.to_owned(), time);
            }
        }
        let previous = state.paths.clone();
        state.paths.retain(|entry| entry != path);
        let at = index.min(state.paths.len());
        state.paths.insert(at, path.to_owned());
        state.paths.truncate(MAX_RECENT_DOCS);
        if previous == state.paths {
            return (Vec::new(), false);
        }
        safe_eprintln!("[Recent][insert][BLOCK_RECENT_UPDATED at={at} count={}]", state.paths.len());
        (state.into_prefs(), true)
    }).map_err(|error| error.to_string())
}

#[cfg(test)]
fn recent_insert_inner(prefs: &PrefsState, path: &str, index: usize) -> Result<(), String> {
    insert_history(prefs, path, index, None).map(|_| ())
}

#[tauri::command]
pub async fn mt_recent_insert(path: String, index: usize, app: tauri::AppHandle, prefs: State<'_, PrefsState>) -> Result<(), String> {
    if insert_history(prefs.inner(), &path, index, None)? {
        notify_history(&app);
    }
    Ok(())
}

#[tauri::command]
pub async fn mt_recent_restore(receipt: RecentRemoval, app: tauri::AppHandle, prefs: State<'_, PrefsState>) -> Result<bool, String> {
    let changed = insert_history(prefs.inner(), &receipt.path, receipt.index, Some(&receipt))?;
    if changed {
        notify_history(&app);
    }
    Ok(changed)
}
// END_BLOCK_RECENT_INSERT

// ── C-RECENTS-SERIALIZE T-001/T-002: the #[cfg(test)] gap seam ─────
// Test-only parked-interleaving seam for
// recent_concurrent_adds_from_two_threads_both_persist: its SINGLE call
// site sat between the loaded read and the persist inside the pre-fix
// un-encompassed recent_add_inner, letting the pin hold thread A
// deterministically (Ready) and release it only after thread B
// completed a full add — no sleeps, no busy-waits, no timing. Armed
// exclusively by that pin through the static channel pair below; the
// armed-thread guard keeps the park pinned to the one spawned thread
// the pin designates so parallel in-process tests running their own
// adds are never intercepted. C-RECENTS-SERIALIZE T-002 retired the
// call site together with the un-encompassed body (an encompassing
// load→modify→save never leaves a gap to park in); this scaffolding
// stays behind INERT because the pin dispatches on Done once the seam
// is unreachable. allow(dead_code) — retired scaffolding, kept for the
// pin's Ready/Done dispatch contract and the honest red-record trail.
#[cfg(test)]
#[allow(dead_code)]
static GAP_SEAM_EVENTS: std::sync::Mutex<Option<std::sync::mpsc::Sender<&'static str>>> =
    std::sync::Mutex::new(None);
#[cfg(test)]
#[allow(dead_code)]
static GAP_SEAM_RELEASE: std::sync::Mutex<Option<std::sync::mpsc::Receiver<()>>> =
    std::sync::Mutex::new(None);
#[cfg(test)]
#[allow(dead_code)]
static GAP_SEAM_ARMED_THREAD: std::sync::OnceLock<std::thread::ThreadId> =
    std::sync::OnceLock::new();

/// Fire Ready and block until the pin releases the park. Only the
/// armed thread ever parks; unarmed callers return immediately.
/// Retired scaffolding (see above) — no production or test call site.
#[cfg(test)]
#[allow(dead_code)]
fn recent_test_gap_park() {
    let armed_for_me = GAP_SEAM_ARMED_THREAD
        .get()
        .map(|id| *id == std::thread::current().id())
        .unwrap_or(false);
    if !armed_for_me {
        return;
    }
    let release = {
        let mut slot = GAP_SEAM_RELEASE
            .lock()
            .expect("gap seam release slot poisoned");
        slot.take()
    };
    if let Some(tx) = GAP_SEAM_EVENTS
        .lock()
        .expect("gap seam events slot poisoned")
        .as_ref()
    {
        let _ = tx.send("ready");
    }
    if let Some(rx) = release {
        let _ = rx.recv();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn fresh_prefs() -> (TempDir, PrefsState) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let prefs = PrefsState::from_path(path);
        (dir, prefs)
    }

    #[test]
    fn recent_open_membership_matches_the_listed_paths_exactly() {
        let (_dir, prefs) = fresh_prefs();
        assert!(!contains_recent_path(&prefs, "/docs/a.md"));
        let mut stored: Vec<String> = (0..=MAX_RECENT_DOCS).map(|index| format!("/docs/{index}.md")).collect();
        stored.insert(1, String::new());
        store(&prefs, &stored).unwrap();
        assert!(contains_recent_path(&prefs, "/docs/0.md"));
        assert!(contains_recent_path(&prefs, &format!("/docs/{}.md", MAX_RECENT_DOCS - 1)));
        // Beyond the listed cap, empty entries and near spellings never qualify.
        assert!(!contains_recent_path(&prefs, &format!("/docs/{MAX_RECENT_DOCS}.md")));
        assert!(!contains_recent_path(&prefs, ""));
        assert!(!contains_recent_path(&prefs, "/docs/0.md/"));
        assert!(!contains_recent_path(&prefs, "/DOCS/0.md"));
        clear_history(&prefs).unwrap();
        assert!(!contains_recent_path(&prefs, "/docs/0.md"));
    }

    fn add_sync(prefs: &PrefsState, path: &str) {
        recent_add_inner(prefs, path).unwrap();
    }

    #[test]
    fn recent_restore_matches_browser_contract_fixture() {
        let fixtures: Value = serde_json::from_str(include_str!("../../tests/e2e/fixtures/native-ipc-parity.json")).unwrap();
        for case in fixtures["recentRestores"].as_array().unwrap() {
            let (_directory, prefs) = fresh_prefs();
            let name = case["name"].as_str().unwrap();
            prefs.set(KEY_RECENT_DOCS.into(), case["before"].clone()).unwrap();
            prefs.set(KEY_RECENT_EPOCH.into(), case["epoch"].clone()).unwrap();
            let receipt: RecentRemoval = serde_json::from_value(case["receipt"].clone()).unwrap();
            let result = insert_history(&prefs, &receipt.path, receipt.index, Some(&receipt)).unwrap();
            assert_eq!(result, case["result"].as_bool().unwrap(), "{name}");
            assert_eq!(serde_json::json!(load(&prefs)), case["after"], "{name}");
            if result {
                assert_eq!(RecentState::from_prefs(&prefs.all()).dates.get(&receipt.path).copied(),
                    receipt.promoted_at, "{name}");
            }
        }
    }

    #[test]
    fn history_receipt_preserves_promotion_and_clear_invalidates_it() {
        let (dir, prefs) = fresh_prefs();
        prefs.update_many(promote("/a.md", Some(1000))).unwrap();
        prefs.update_many(promote("/b.md", Some(2000))).unwrap();
        assert!(!prefs.update_many(promote("/b.md", Some(3000))).unwrap());
        let receipt = remove_with_receipt(&prefs, "/b.md").unwrap().unwrap();
        assert_eq!(receipt.promoted_at, Some(2000));
        assert!(insert_history(&prefs, &receipt.path, receipt.index, Some(&receipt)).unwrap());
        let committed = PrefsState::from_path(dir.path().join("preferences.json"));
        assert_eq!(RecentState::from_prefs(&committed.all()).dates["/b.md"], 2000);

        let second = remove_with_receipt(&prefs, "/b.md").unwrap().unwrap();
        clear_history(&prefs).unwrap();
        assert!(!insert_history(&prefs, &second.path, second.index, Some(&second)).unwrap());
        assert!(load(&prefs).is_empty());
    }

    #[test]
    fn history_undo_cannot_overwrite_a_newer_promotion() {
        let (_dir, prefs) = fresh_prefs();
        prefs.update_many(promote("/a.md", Some(1000))).unwrap();
        let receipt = remove_with_receipt(&prefs, "/a.md").unwrap().unwrap();
        prefs.update_many(promote("/a.md", Some(2000))).unwrap();
        assert!(!insert_history(&prefs, &receipt.path, receipt.index, Some(&receipt)).unwrap());
        assert_eq!(RecentState::from_prefs(&prefs.all()).dates["/a.md"], 2000);
    }

    #[test]
    fn legacy_history_reads_only_unique_valid_paths_and_dates() {
        let (dir, prefs) = fresh_prefs();
        let file = dir.path().join("preferences.json");
        prefs.set(KEY_RECENT_DOCS.into(), serde_json::json!([
            "/zero.md", "", "/invalid.md", "/zero.md", "bad\0.md",
            "/max.md", "/overflow.md", "/undated.md", false,
        ])).unwrap();
        prefs.set(KEY_RECENT_DATES.into(), serde_json::json!({
            "/zero.md": 0,
            "/invalid.md": -1,
            "/max.md": 8_640_000_000_000_000_i64,
            "/overflow.md": 8_640_000_000_000_001_i64,
            "/undated.md": "1700000000000",
            "/absent.md": 1000,
        })).unwrap();
        let legacy = std::fs::read(&file).unwrap();
        let state = RecentState::from_prefs(&PrefsState::from_path(file.clone()).all());
        assert_eq!(state.paths, [
            "/zero.md", "/invalid.md", "/max.md", "/overflow.md", "/undated.md",
        ]);
        assert_eq!(state.dates.into_iter().collect::<Vec<_>>(), [
            ("/max.md".to_owned(), 8_640_000_000_000_000_i64),
            ("/zero.md".to_owned(), 0),
        ]);
        assert_eq!(state.epoch, 0);
        assert_eq!(std::fs::read(file).unwrap(), legacy);
    }

    #[test]
    fn history_rejects_invalid_paths_without_rewriting_committed_state() {
        let (dir, prefs) = fresh_prefs();
        let file = dir.path().join("preferences.json");
        assert!(prefs.update_many(promote("/existing.md", Some(1000))).unwrap());
        let committed = std::fs::read(&file).unwrap();

        for invalid in ["", "bad\0.md"] {
            assert!(!prefs.update_many(promote(invalid, Some(2000))).unwrap());
            assert!(!insert_history(&prefs, invalid, 0, None).unwrap());
        }
        assert_eq!(std::fs::read(file).unwrap(), committed);
    }

    #[test]
    fn history_retains_a_legacy_row_when_promotion_or_undo_has_no_valid_date() {
        let (dir, prefs) = fresh_prefs();
        assert!(prefs.update_many(promote("/legacy.md", Some(-1))).unwrap());
        assert!(prefs.update_many(promote("/current.md", Some(1000))).unwrap());
        let mut receipt = remove_with_receipt(&prefs, "/legacy.md").unwrap().unwrap();
        assert_eq!(receipt.promoted_at, None);
        assert_eq!(receipt.index, 1);
        receipt.promoted_at = Some(8_640_000_000_000_001);
        assert!(insert_history(&prefs, &receipt.path, receipt.index, Some(&receipt)).unwrap());

        let committed = PrefsState::from_path(dir.path().join("preferences.json"));
        let state = RecentState::from_prefs(&committed.all());
        assert_eq!(state.paths, ["/current.md", "/legacy.md"]);
        assert_eq!(state.dates.into_iter().collect::<Vec<_>>(), [
            ("/current.md".to_owned(), 1000),
        ]);
    }

    #[test]
    fn empty_on_first_load() {
        let (_dir, prefs) = fresh_prefs();
        assert!(load(&prefs).is_empty());
    }

    #[test]
    fn add_inserts_at_head() {
        let (_dir, prefs) = fresh_prefs();
        add_sync(&prefs, "/a.md");
        add_sync(&prefs, "/b.md");
        let list = load(&prefs);
        assert_eq!(list, vec!["/b.md".to_string(), "/a.md".to_string()]);
    }

    #[test]
    fn add_dedupes_existing_path() {
        let (_dir, prefs) = fresh_prefs();
        add_sync(&prefs, "/a.md");
        add_sync(&prefs, "/b.md");
        add_sync(&prefs, "/a.md");
        let list = load(&prefs);
        assert_eq!(list, vec!["/a.md".to_string(), "/b.md".to_string()]);
    }

    #[test]
    fn cap_enforced_at_max() {
        let (_dir, prefs) = fresh_prefs();
        for i in 0..(MAX_RECENT_DOCS + 5) {
            add_sync(&prefs, &format!("/file-{i:03}.md"));
        }
        let list = load(&prefs);
        assert_eq!(list.len(), MAX_RECENT_DOCS);
        // Most recent first.
        assert_eq!(
            list[0],
            format!("/file-{:03}.md", MAX_RECENT_DOCS + 4)
        );
    }

    #[test]
    fn clear_drops_everything() {
        let (_dir, prefs) = fresh_prefs();
        add_sync(&prefs, "/a.md");
        store(&prefs, &[]).unwrap();
        assert!(load(&prefs).is_empty());
    }

    #[test]
    fn malformed_prefs_falls_back_to_empty() {
        let (_dir, prefs) = fresh_prefs();
        // Inject a non-array value at the recent key.
        prefs
            .set(KEY_RECENT_DOCS.to_string(), Value::String("not an array".to_string()))
            .unwrap();
        assert!(load(&prefs).is_empty());
    }

    #[test]
    fn array_with_non_string_items_filters_them_out() {
        let (_dir, prefs) = fresh_prefs();
        prefs
            .set(
                KEY_RECENT_DOCS.to_string(),
                Value::Array(vec![
                    Value::String("/keep.md".to_string()),
                    Value::Number(42.into()),
                    Value::Null,
                    Value::String("/also-keep.md".to_string()),
                ]),
            )
            .unwrap();
        let list = load(&prefs);
        assert_eq!(
            list,
            vec!["/keep.md".to_string(), "/also-keep.md".to_string()]
        );
    }

    #[test]
    fn persistence_across_reloads() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let prefs1 = PrefsState::from_path(path.clone());
        add_sync(&prefs1, "/a.md");
        add_sync(&prefs1, "/b.md");
        let prefs2 = PrefsState::from_path(path);
        let list = load(&prefs2);
        assert_eq!(list, vec!["/b.md".to_string(), "/a.md".to_string()]);
    }

    // Suppress unused-warning for PathBuf import (kept for symmetry
    // with other modules that take Path args; not strictly needed here
    // since we deal in String).
    #[allow(dead_code)]
    fn _suppress(_: PathBuf) {}

    #[test]
    fn recent_add_inner_dedupes_and_promotes_to_head() {
        let (_dir, prefs) = fresh_prefs();
        recent_add_inner(&prefs, "/x.md").unwrap();
        recent_add_inner(&prefs, "/y.md").unwrap();
        recent_add_inner(&prefs, "/x.md").unwrap();
        let list = load(&prefs);
        assert_eq!(list, vec!["/x.md".to_string(), "/y.md".to_string()]);
    }

    #[test]
    fn recent_add_inner_enforces_cap() {
        let (_dir, prefs) = fresh_prefs();
        for i in 0..(MAX_RECENT_DOCS + 3) {
            recent_add_inner(&prefs, &format!("/n-{i:03}.md")).unwrap();
        }
        let list = load(&prefs);
        assert_eq!(list.len(), MAX_RECENT_DOCS);
    }

    #[test]
    fn store_persists_then_load_returns_same_order() {
        let (_dir, prefs) = fresh_prefs();
        store(&prefs, &["/c.md".to_string(), "/b.md".to_string(), "/a.md".to_string()]).unwrap();
        let list = load(&prefs);
        assert_eq!(list, vec!["/c.md".to_string(), "/b.md".to_string(), "/a.md".to_string()]);
    }

    // ── C-46 remove / insert-at (welcome screen Remove + Undo) ──

    #[test]
    fn remove_missing_path_returns_none_and_keeps_list() {
        let (_dir, prefs) = fresh_prefs();
        add_sync(&prefs, "/a.md");
        let removed = recent_remove_inner(&prefs, "/not-there.md").unwrap();
        assert_eq!(removed, None);
        assert_eq!(load(&prefs), vec!["/a.md".to_string()]);
    }

    #[test]
    fn remove_returns_old_index_and_persists() {
        let (_dir, prefs) = fresh_prefs();
        for p in ["/a.md", "/b.md", "/c.md"] {
            add_sync(&prefs, p);
        }
        // list is now [c, b, a]; removing the tail item reports index 2.
        let removed = recent_remove_inner(&prefs, "/a.md").unwrap();
        assert_eq!(removed, Some(2));
        assert_eq!(load(&prefs), vec!["/c.md".to_string(), "/b.md".to_string()]);
    }

    #[test]
    fn remove_then_insert_restores_exact_order() {
        let (_dir, prefs) = fresh_prefs();
        for p in ["/a.md", "/b.md", "/c.md", "/d.md"] {
            add_sync(&prefs, p);
        }
        let original = load(&prefs);
        let removed = recent_remove_inner(&prefs, "/b.md").unwrap().unwrap();
        assert_eq!(load(&prefs), vec!["/d.md", "/c.md", "/a.md"]);
        recent_insert_inner(&prefs, "/b.md", removed).unwrap();
        assert_eq!(load(&prefs), original);
    }

    #[test]
    fn insert_clamps_oversized_index_to_end() {
        let (_dir, prefs) = fresh_prefs();
        add_sync(&prefs, "/a.md");
        recent_insert_inner(&prefs, "/b.md", 99).unwrap();
        assert_eq!(load(&prefs), vec!["/a.md".to_string(), "/b.md".to_string()]);
    }

    #[test]
    fn insert_dedupes_existing_path_before_splicing() {
        let (_dir, prefs) = fresh_prefs();
        for p in ["/a.md", "/b.md", "/c.md"] {
            add_sync(&prefs, p);
        }
        // Re-inserting an existing path must not duplicate it.
        recent_insert_inner(&prefs, "/c.md", 0).unwrap();
        let list = load(&prefs);
        assert_eq!(list, vec!["/c.md".to_string(), "/b.md".to_string(), "/a.md".to_string()]);
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn insert_enforces_cap() {
        let (_dir, prefs) = fresh_prefs();
        for i in 0..MAX_RECENT_DOCS {
            add_sync(&prefs, &format!("/f-{i:02}.md"));
        }
        recent_insert_inner(&prefs, "/extra.md", 0).unwrap();
        let list = load(&prefs);
        assert_eq!(list.len(), MAX_RECENT_DOCS);
        assert_eq!(list[0], "/extra.md".to_string());
    }

    #[test]
    fn remove_persists_across_reloads() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("preferences.json");
        let prefs1 = PrefsState::from_path(path.clone());
        add_sync(&prefs1, "/a.md");
        add_sync(&prefs1, "/b.md");
        let removed = recent_remove_inner(&prefs1, "/b.md").unwrap();
        assert_eq!(removed, Some(0));
        let prefs2 = PrefsState::from_path(path);
        assert_eq!(load(&prefs2), vec!["/a.md".to_string()]);
    }

    // ── C-RECENTS-SERIALIZE T-001: failing-first pins ──────────────

    #[test]
    fn recent_concurrent_adds_from_two_threads_both_persist() {
        // The deterministic RMW-race pin: thread A's add is held at the
        // gap seam parked between its loaded read and its persist
        // (Ready), thread B then completes a FULL add, and only then is
        // A released — the parked interleaving the un-encompassed
        // load→store window deterministically loses B's insert on
        // (A's stale-list store erases it). Dispatch on the FIRST seam
        // event: Ready is the pre-fix shape; Done means the seam call
        // site is retired (the post-fix shape — the same test body must
        // then be green by mutex serialization alone, recorded
        // honestly). No sleeps, no busy-waits, no timing; the pin never
        // blocks on Ready once the seam is unreachable.
        let dir = TempDir::new().unwrap();
        let prefs_path = dir.path().join("preferences.json");
        let prefs = std::sync::Arc::new(PrefsState::from_path(prefs_path.clone()));

        let (event_tx, event_rx) = std::sync::mpsc::channel::<&'static str>();
        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        *GAP_SEAM_EVENTS.lock().unwrap() = Some(event_tx.clone());
        *GAP_SEAM_RELEASE.lock().unwrap() = Some(release_rx);

        let thread_a = {
            let prefs = std::sync::Arc::clone(&prefs);
            let events = event_tx.clone();
            std::thread::spawn(move || {
                GAP_SEAM_ARMED_THREAD
                    .set(std::thread::current().id())
                    .expect("gap seam armed twice in one process");
                let result = recent_add_inner(&prefs, "/race-a.md");
                let _ = events.send("done");
                result
            })
        };

        match event_rx.recv().expect("gap seam event channel closed early") {
            "ready" => {
                // Pre-fix shape: A is parked between its read and its
                // persist. B runs a full add to completion, then A
                // resumes and stores its stale list.
                let thread_b = {
                    let prefs = std::sync::Arc::clone(&prefs);
                    std::thread::spawn(move || recent_add_inner(&prefs, "/race-b.md"))
                };
                thread_b
                    .join()
                    .expect("thread B panicked")
                    .expect("B's add failed");
                let _ = release_tx.send(());
                thread_a
                    .join()
                    .expect("thread A panicked")
                    .expect("A's add failed");
            }
            "done" => {
                // Post-fix shape: the encompassing update never reaches
                // the (retired) seam; A completed without parking and
                // B serializes behind it on the store mutex.
                let thread_b = {
                    let prefs = std::sync::Arc::clone(&prefs);
                    std::thread::spawn(move || recent_add_inner(&prefs, "/race-b.md"))
                };
                thread_b
                    .join()
                    .expect("thread B panicked")
                    .expect("B's add failed");
                thread_a
                    .join()
                    .expect("thread A panicked")
                    .expect("A's add failed");
            }
            other => panic!("unexpected gap-seam event: {other}"),
        }

        // A fresh store over the same file must hold BOTH paths;
        // survivor order is deliberately not asserted.
        let fresh = PrefsState::from_path(prefs_path);
        let list = load(&fresh);
        assert!(
            list.contains(&"/race-a.md".to_string())
                && list.contains(&"/race-b.md".to_string()),
            "both concurrent adds must persist, got {list:?}"
        );
    }

    // ── C-RECENTS-SERIALIZE T-001 step 2: the rename-seam pin trio ──
    // Authored against the planned T-002 surface
    // (#[cfg(test)] recent_add_inner_with_rename delegating the persist
    // to PrefsState::update_with_rename); red-by-absence until T-002
    // lands that surface — the compile failure is the recorded
    // failing-first evidence (the C-SESSION-DURABILITY get_many
    // precedent).

    #[test]
    fn recent_unchanged_head_add_skips_the_persist() {
        // The skip detector: adding the head path computes an identical
        // list, so the persist must NEVER run — proven by injecting a
        // FAILING rename into the persist seam, which any rewrite (tmp,
        // rename, new generation) would surface as Err.
        let (_dir, prefs) = fresh_prefs();
        add_sync(&prefs, "/a.md");
        add_sync(&prefs, "/b.md"); // list is [b, a]
        let fail_rename = |_from: &std::path::Path,
                           _to: &std::path::Path|
         -> std::io::Result<()> {
            Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                "injected rename failure",
            ))
        };
        let result = recent_add_inner_with_rename(&prefs, "/b.md", &fail_rename);
        assert!(
            result.is_ok(),
            "an unchanged add must skip the persist entirely, got {result:?}"
        );
        assert_eq!(
            load(&prefs),
            vec!["/b.md".to_string(), "/a.md".to_string()],
            "the reloaded list is unchanged in content and order"
        );
    }

    #[test]
    fn recent_changed_add_still_persists_through_the_seam() {
        // Negative control of the skip pin: the SAME failing seam must
        // fire exactly when the list changes — a genuinely new path and
        // a reorder-only add (existing path, not at head) both surface
        // the injected failure. Recorded honestly as green the moment
        // it compiles (against the always-persist pre-fix behavior it
        // is not a defect detector).
        let (_dir, prefs) = fresh_prefs();
        add_sync(&prefs, "/a.md");
        add_sync(&prefs, "/b.md"); // [b, a]
        let fail_rename = |_from: &std::path::Path,
                           _to: &std::path::Path|
         -> std::io::Result<()> {
            Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                "injected rename failure",
            ))
        };
        let err = recent_add_inner_with_rename(&prefs, "/new.md", &fail_rename)
            .unwrap_err();
        assert!(err.contains("injected rename failure"), "got {err}");
        // A reorder-only add persists too — the injected rename fires.
        let err = recent_add_inner_with_rename(&prefs, "/a.md", &fail_rename)
            .unwrap_err();
        assert!(err.contains("injected rename failure"), "got {err}");
        // Both failed writes must roll back the list and its promotion metadata.
        assert_eq!(
            load(&prefs),
            vec![
                "/b.md".to_string(),
                "/a.md".to_string()
            ]
        );
    }

    #[test]
    fn recent_add_performs_at_most_one_save_through_the_seam() {
        // Discipline pin (recorded honestly green both sides once it
        // compiles): one changed add performs at most one save; one
        // unchanged add performs zero saves.
        let (_dir, prefs) = fresh_prefs();
        add_sync(&prefs, "/a.md");
        let renames = std::cell::RefCell::new(0usize);
        let counting = |from: &std::path::Path, to: &std::path::Path| {
            *renames.borrow_mut() += 1;
            std::fs::rename(from, to)
        };
        // A changed add: at most one save (exactly one through the
        // counting seam).
        recent_add_inner_with_rename(&prefs, "/b.md", &counting).unwrap();
        let after_changed = *renames.borrow();
        assert!(
            after_changed <= 1,
            "at most one save per changed add, got {after_changed}"
        );
        // An unchanged add: zero saves.
        recent_add_inner_with_rename(&prefs, "/b.md", &counting).unwrap();
        assert_eq!(
            *renames.borrow(),
            after_changed,
            "an unchanged add performs zero saves"
        );
    }
}
