// FILE: src-tauri/src/m001_legacy_server_cleanup.rs
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: One-time best-effort cleanup of the state the removed local server and extension host left behind: the stale live-endpoint.json discovery file and the extension pairing records in the OS credential store.
//   SCOPE: Delete live-endpoint.json from the durable data root; for every extension manifest found in the former discovery directories delete the three records ext:{id}:shared_secret, ext:{id}:approved_grant and ext:{id}:revoke_pending through an injectable credential backend; remember completion in a marker file so later launches cost one stat. Never deletes extension files or directories, never blocks startup, never reads or logs a secret value, logs content-free counts only. Records of extensions whose manifest is gone cannot be listed and stay as inert leftovers.
//   DEPENDS: mt_paths (identifier, data root), keyring 4, serde_json.
//   LINKS: .grace/graph/runtime.xml M-001; .grace/verification/runtime.xml V-M-001; .grace/changes/archive/C-REMOVE-LOCAL-SERVER R-7.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   CredentialBackend - injectable credential-store seam: delete(service, account) -> existed or error.
//   KeyringBackend - the OS credential store implementation of the seam.
//   CleanupEnv - profile inputs of one pass: identifier, home directory, durable data root.
//   CleanupReport - content-free counts of one pass, with a log-safe summary.
//   run_cleanup - one pass for an explicit profile and backend; idempotent through the marker file.
//   spawn_startup_cleanup - runs the pass for the current profile on a detached thread so startup never waits for it.
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   LAST_CHANGE: v1.0.0 - 2026-12-17 C-REMOVE-LOCAL-SERVER T-003: first version.
// END_CHANGE_SUMMARY

use std::path::{Path, PathBuf};

const ENDPOINT_FILE: &str = "live-endpoint.json";
const MARKER_FILE: &str = "legacy-server-cleanup.done";
const RECORD_KINDS: [&str; 3] = ["shared_secret", "approved_grant", "revoke_pending"];
const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
const MAX_ID_LEN: usize = 256;

// START_BLOCK_BACKEND
/// Credential-store seam. `delete` reports whether a record existed; it never
/// reads a value.
pub trait CredentialBackend {
    fn delete(&self, service: &str, account: &str) -> Result<bool, String>;
}

/// The OS credential store.
pub struct KeyringBackend;

impl CredentialBackend for KeyringBackend {
    fn delete(&self, service: &str, account: &str) -> Result<bool, String> {
        let entry = keyring::Entry::new(service, account)
            .map_err(|e| format!("credential_entry_failed: {e}"))?;
        match entry.delete_credential() {
            Ok(()) => Ok(true),
            Err(keyring::Error::NoEntry) => Ok(false),
            Err(e) => Err(format!("credential_delete_failed: {e}")),
        }
    }
}
// END_BLOCK_BACKEND

// START_BLOCK_REPORT
/// Counts of one pass. Contains no identifiers, paths or values.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CleanupReport {
    pub skipped: bool,
    pub endpoint_removed: bool,
    pub manifests: usize,
    pub records_removed: usize,
    pub failures: usize,
}

impl CleanupReport {
    pub fn summary(&self) -> String {
        format!(
            "skipped={} endpoint_removed={} manifests={} records_removed={} failures={}",
            self.skipped, self.endpoint_removed, self.manifests, self.records_removed, self.failures
        )
    }
}

/// Profile inputs of one pass.
pub struct CleanupEnv {
    pub identifier: String,
    pub home: Option<PathBuf>,
    pub data_root: Option<PathBuf>,
}
// END_BLOCK_REPORT

// START_BLOCK_DIRS
/// The directories the removed extension host scanned for manifests. The
/// canonical release identity scanned `~/.config/mark/extensions`; the data
/// root `extensions` directory was scanned on macOS and Windows and for every
/// alternate profile. Alternate profiles never scanned the release directory.
fn legacy_extension_dirs(env: &CleanupEnv) -> Vec<PathBuf> {
    let canonical = env.identifier == crate::mt_paths::APP_BUNDLE_ID;
    let mut dirs = Vec::new();
    if canonical {
        if let Some(home) = &env.home {
            dirs.push(home.join(".config").join("mark").join("extensions"));
        }
    }
    if !canonical || cfg!(any(target_os = "macos", target_os = "windows")) {
        if let Some(data) = &env.data_root {
            dirs.push(data.join("extensions"));
        }
    }
    dirs
}

/// Extension ids named by the manifests of one directory. A file that cannot
/// be read or has no usable id is skipped; nothing is ever deleted or changed.
fn manifest_ids(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let small = std::fs::metadata(&path).map(|m| m.len() <= MAX_MANIFEST_BYTES).unwrap_or(false);
        if !small {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        if let Some(id) = value.get("id").and_then(|v| v.as_str()) {
            if !id.is_empty() && id.len() <= MAX_ID_LEN && !id.chars().any(char::is_control) {
                ids.push(id.to_string());
            }
        }
    }
    ids
}
// END_BLOCK_DIRS

// START_BLOCK_PASS
/// One pass. Safe to call repeatedly: once a pass completes without failure it
/// leaves a marker in the data root and later passes cost one stat.
pub fn run_cleanup(env: &CleanupEnv, backend: &dyn CredentialBackend) -> CleanupReport {
    let mut report = CleanupReport::default();
    let Some(root) = env.data_root.as_deref() else {
        report.skipped = true;
        return report;
    };
    let marker = root.join(MARKER_FILE);
    if marker.exists() {
        report.skipped = true;
        return report;
    }

    match std::fs::remove_file(root.join(ENDPOINT_FILE)) {
        Ok(()) => report.endpoint_removed = true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => report.failures += 1,
    }

    let mut seen = std::collections::BTreeSet::new();
    for dir in legacy_extension_dirs(env) {
        for id in manifest_ids(&dir) {
            if !seen.insert(id.clone()) {
                continue;
            }
            report.manifests += 1;
            for kind in RECORD_KINDS {
                match backend.delete(&env.identifier, &format!("ext:{id}:{kind}")) {
                    Ok(true) => report.records_removed += 1,
                    Ok(false) => {}
                    Err(_) => report.failures += 1,
                }
            }
        }
    }

    if report.failures == 0 && std::fs::write(&marker, b"done\n").is_err() {
        report.failures += 1;
    }
    report
}

/// Run the pass for the current profile on a detached thread. Startup never
/// waits for it and a panic inside it cannot reach the application.
pub fn spawn_startup_cleanup() {
    let env = CleanupEnv {
        identifier: crate::mt_paths::application_identifier().to_string(),
        home: std::env::var_os("HOME").map(PathBuf::from),
        data_root: crate::mt_paths::data_root(),
    };
    let spawned = std::thread::Builder::new()
        .name("legacy-server-cleanup".to_string())
        .spawn(move || {
            let report = run_cleanup(&env, &KeyringBackend);
            if !report.skipped {
                safe_eprintln!("[m001][legacy_cleanup][BLOCK_LEGACY_SERVER_CLEANUP {}]", report.summary());
            }
        });
    if spawned.is_err() {
        safe_eprintln!("[m001][legacy_cleanup][BLOCK_LEGACY_SERVER_CLEANUP_SPAWN_FAILED]");
    }
}
// END_BLOCK_PASS

#[cfg(test)]
mod legacy_server_cleanup {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeSet;

    /// In-memory credential store keyed by (service, account); values are
    /// never modelled because the pass must never read them.
    #[derive(Default)]
    struct FakeStore {
        records: RefCell<BTreeSet<(String, String)>>,
        calls: RefCell<usize>,
        fail: bool,
    }

    impl FakeStore {
        fn seed(&self, service: &str, account: &str) {
            self.records.borrow_mut().insert((service.to_string(), account.to_string()));
        }
        fn has(&self, service: &str, account: &str) -> bool {
            self.records.borrow().contains(&(service.to_string(), account.to_string()))
        }
    }

    impl CredentialBackend for FakeStore {
        fn delete(&self, service: &str, account: &str) -> Result<bool, String> {
            *self.calls.borrow_mut() += 1;
            if self.fail {
                return Err("credential_delete_failed: backend unavailable".to_string());
            }
            Ok(self.records.borrow_mut().remove(&(service.to_string(), account.to_string())))
        }
    }

    const QA_ID: &str = "com.xronocode.mark.qa";

    fn write_manifest(dir: &Path, file: &str, id: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(file), format!("{{\"schema\":\"mark.extension/v1\",\"id\":\"{id}\"}}")).unwrap();
    }

    fn seed_all(store: &FakeStore, service: &str, id: &str) {
        for kind in RECORD_KINDS {
            store.seed(service, &format!("ext:{id}:{kind}"));
        }
    }

    fn qa_env(data: &Path) -> CleanupEnv {
        CleanupEnv { identifier: QA_ID.to_string(), home: None, data_root: Some(data.to_path_buf()) }
    }

    #[test]
    fn removes_seeded_records_and_the_stale_descriptor_then_is_a_no_op() {
        let data = tempfile::tempdir().unwrap();
        let ext_dir = data.path().join("extensions");
        write_manifest(&ext_dir, "a.json", "com.example.alpha");
        write_manifest(&ext_dir, "b.json", "com.example.beta");
        std::fs::write(data.path().join(ENDPOINT_FILE), "{\"port\":1}").unwrap();
        let store = FakeStore::default();
        seed_all(&store, QA_ID, "com.example.alpha");
        seed_all(&store, QA_ID, "com.example.beta");

        let first = run_cleanup(&qa_env(data.path()), &store);
        assert!(first.endpoint_removed);
        assert_eq!(first.manifests, 2);
        assert_eq!(first.records_removed, 6);
        assert_eq!(first.failures, 0);
        assert!(!data.path().join(ENDPOINT_FILE).exists());
        assert!(store.records.borrow().is_empty());
        // Extension files are never touched.
        assert!(ext_dir.join("a.json").exists() && ext_dir.join("b.json").exists());

        let calls_after_first = *store.calls.borrow();
        let second = run_cleanup(&qa_env(data.path()), &store);
        assert!(second.skipped);
        assert_eq!(second.records_removed, 0);
        assert_eq!(*store.calls.borrow(), calls_after_first, "second run must not touch the backend");
    }

    #[test]
    fn backend_failure_is_tolerated_and_retried_on_the_next_launch() {
        let data = tempfile::tempdir().unwrap();
        write_manifest(&data.path().join("extensions"), "a.json", "com.example.alpha");
        std::fs::write(data.path().join(ENDPOINT_FILE), "{}").unwrap();
        let broken = FakeStore { fail: true, ..Default::default() };

        let report = run_cleanup(&qa_env(data.path()), &broken);
        assert_eq!(report.failures, 3);
        assert_eq!(report.records_removed, 0);
        assert!(report.endpoint_removed, "the file cleanup does not depend on the credential store");
        assert!(!data.path().join(MARKER_FILE).exists(), "a failed pass is retried");

        let healthy = FakeStore::default();
        seed_all(&healthy, QA_ID, "com.example.alpha");
        let retry = run_cleanup(&qa_env(data.path()), &healthy);
        assert_eq!((retry.records_removed, retry.failures), (3, 0));
        assert!(data.path().join(MARKER_FILE).exists());
    }

    #[test]
    fn nothing_to_clean_costs_one_marker_and_touches_nothing() {
        let data = tempfile::tempdir().unwrap();
        let store = FakeStore::default();
        let report = run_cleanup(&qa_env(data.path()), &store);
        assert_eq!(report, CleanupReport::default());
        assert_eq!(*store.calls.borrow(), 0);
        assert!(run_cleanup(&qa_env(data.path()), &store).skipped);
    }

    #[test]
    fn a_missing_data_root_skips_without_error() {
        let env = CleanupEnv { identifier: QA_ID.to_string(), home: None, data_root: None };
        assert!(run_cleanup(&env, &FakeStore::default()).skipped);
    }

    #[test]
    fn profile_isolation_keeps_the_release_profile_untouched() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        // The release-only legacy directory must not be scanned by a QA profile.
        write_manifest(&home.path().join(".config").join("mark").join("extensions"), "r.json", "com.example.release");
        write_manifest(&data.path().join("extensions"), "q.json", "com.example.qa");
        let store = FakeStore::default();
        seed_all(&store, crate::mt_paths::APP_BUNDLE_ID, "com.example.release");
        seed_all(&store, crate::mt_paths::APP_BUNDLE_ID, "com.example.qa");
        seed_all(&store, QA_ID, "com.example.qa");
        let env = CleanupEnv {
            identifier: QA_ID.to_string(),
            home: Some(home.path().to_path_buf()),
            data_root: Some(data.path().to_path_buf()),
        };

        let report = run_cleanup(&env, &store);
        assert_eq!((report.manifests, report.records_removed), (1, 3));
        assert!(!store.has(QA_ID, "ext:com.example.qa:shared_secret"));
        for kind in RECORD_KINDS {
            assert!(store.has(crate::mt_paths::APP_BUNDLE_ID, &format!("ext:com.example.release:{kind}")));
            assert!(store.has(crate::mt_paths::APP_BUNDLE_ID, &format!("ext:com.example.qa:{kind}")));
        }
    }

    #[test]
    fn the_release_profile_scans_the_legacy_home_directory() {
        let home = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        write_manifest(&home.path().join(".config").join("mark").join("extensions"), "r.json", "com.example.release");
        let store = FakeStore::default();
        seed_all(&store, crate::mt_paths::APP_BUNDLE_ID, "com.example.release");
        let env = CleanupEnv {
            identifier: crate::mt_paths::APP_BUNDLE_ID.to_string(),
            home: Some(home.path().to_path_buf()),
            data_root: Some(data.path().to_path_buf()),
        };
        assert_eq!(run_cleanup(&env, &store).records_removed, 3);
    }

    #[test]
    fn unusable_manifests_are_skipped_and_ids_are_deduplicated() {
        let data = tempfile::tempdir().unwrap();
        let ext_dir = data.path().join("extensions");
        write_manifest(&ext_dir, "a.json", "com.example.alpha");
        write_manifest(&ext_dir, "copy.json", "com.example.alpha");
        std::fs::write(ext_dir.join("broken.json"), "{not json").unwrap();
        std::fs::write(ext_dir.join("noid.json"), "{\"name\":\"x\"}").unwrap();
        std::fs::write(ext_dir.join("empty.json"), "{\"id\":\"\"}").unwrap();
        std::fs::write(ext_dir.join("notes.txt"), "{\"id\":\"com.example.text\"}").unwrap();
        let store = FakeStore::default();
        let report = run_cleanup(&qa_env(data.path()), &store);
        assert_eq!(report.manifests, 1);
        assert_eq!(*store.calls.borrow(), 3);
    }

    #[test]
    fn the_report_summary_is_counts_only() {
        let data = tempfile::tempdir().unwrap();
        write_manifest(&data.path().join("extensions"), "a.json", "com.example.secret-looking-id");
        let store = FakeStore::default();
        seed_all(&store, QA_ID, "com.example.secret-looking-id");
        let summary = run_cleanup(&qa_env(data.path()), &store).summary();
        assert_eq!(summary, "skipped=false endpoint_removed=false manifests=1 records_removed=3 failures=0");
        assert!(!summary.contains("example"));
    }
}
