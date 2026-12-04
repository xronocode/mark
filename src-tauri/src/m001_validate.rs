// MODULE_CONTRACT
//   PURPOSE: M-001 BLOCK_VALIDATE_AGAINST_FIXTURE on-boot parity check.
//            Embed test/fixtures/ipc-channels/tauri.v2.json at compile
//            time, parse it, compare command names against the const
//            REGISTERED_COMMANDS list (the same list used in the
//            tauri::generate_handler! macro). On mismatch: emit a
//            stable BLOCK_VALIDATE_AGAINST_FIXTURE_FAIL marker, show
//            a native dialog (NSAlert / MessageBoxW / GTK), and
//            std::process::exit(1).
//   SCOPE:   compile-time fixture embedding + runtime comparison.
//            Does NOT panic — uses Result + dialog + exit per
//            V-M-001 contract.
//   DEPENDS: serde_json (parse), dialog::ask_native_error (display),
//            std::process::exit.
//   LINKS:   .grace/graph/runtime.xml M-001 (PhaseRef Phase-B1) step-7;
//            verification-plan.xml V-M-001;
//            test/fixtures/ipc-channels/tauri.v2.json.
//   STATUS:  Phase-B1 step-7. The const REGISTERED_COMMANDS MUST be
//            kept in sync with main.rs's tauri::generate_handler!
//            invocation by hand until B2 step-1's schema-parity
//            checker automates it. A single source of truth via
//            macro is a B2 follow-up.
//
// CHANGE_SUMMARY:
//   - 2026-04-28 B1-step-7: initial parity check.
//   - 2026-10-28 C-UPDATER-ROLLBACK T-004: register the three M-068
//     rollback commands (mt_rollback_prepare/status/restore); the
//     fixture regeneration also exposed five fs commands that were
//     always registered in generate_handler! but missing from this
//     hand-kept list (the stale fixture masked the gap) — added.
//   - 2026-11-03 C-RENDER-REVIEW-FIXES T-001: register
//     mt_rollback_restore_outcome (the read-and-clear restore-outcome
//     command) beside the M-068 rollback commands.

/// The fixture is embedded at compile time. If the file is missing or
/// the path drifts, the build fails — which is the right behavior:
/// a bin that can't validate its own contract should not link.
const TAURI_V2_FIXTURE: &str =
    include_str!("../../test/fixtures/ipc-channels/tauri.v2.json");

/// Authoritative list of Tauri command names registered via
/// generate_handler! in main.rs. Names follow Rust-identifier rules
/// (`::` becomes `_`); the fixture stores the original `mt::*` form.
/// Comparison normalizes the fixture by replacing `::` → `_`.
///
/// Keep this in sync with main.rs by hand. B2 step-1 introduces the
/// macro that derives both lists from the same #[derive] hierarchy.
// Scope: M-013-A typed contract commands ONLY. v1_compat shims
// (m_v1_compat::*) are intentionally outside this list — they do NOT
// flow through the typed CommandMap and the validator only catches
// drift in the M-013-A contract surface. Same applies to dev-only
// helpers like mt_dev_diag and save-flow handlers (mt_close_window,
// mt_response_file_save*, mt_save_and_close_tabs) which are wired
// through SavedTabState rather than M-013-A CommandMap.
const REGISTERED_COMMANDS: &[&str] = &[
    "mt_document_choose_save_target",
    "mt_document_transition",
    "mt_document_write_snapshot",
    "mt_fonts_list",
    "mt_fs_copy",
    "mt_fs_mkdir",
    "mt_fs_move",
    "mt_fs_read",
    "mt_fs_read_binary",
    "mt_fs_readdir",
    "mt_fs_stat",
    "mt_fs_unlink",
    "mt_fs_write",
    "mt_fs_write_binary",
    "mt_menu_taxonomy",
    "mt_menu_set_open_documents_label",
    "mt_pandoc_export",
    "mt_pandoc_status",
    "mt_prefs_get",
    "mt_prefs_get_all",
    "mt_prefs_set",
    "mt_prefs_mutate_pin",
    "mt_print_to_pdf",
    "mt_recent_add",
    "mt_recent_clear",
    "mt_recent_insert",
    "mt_recent_list",
    "mt_recent_remove",
    "mt_recent_restore",
    "mt_recent_remove_with_receipt",
    "mt_recent_list_dated",
    // C-UPDATER-ROLLBACK M-068 rollback manager surface.
    "mt_rollback_prepare",
    "mt_rollback_restore",
    "mt_rollback_restore_outcome",
    "mt_rollback_status",
    "mt_screenshot_capture",
    "mt_search_cancel",
    "mt_search_spawn",
    "mt_secret_delete",
    "mt_secret_get",
    "mt_secret_set",
    "mt_shortcut_list",
    "mt_shortcut_register",
    "mt_shortcut_unregister",
    "mt_spell_get_config",
    "mt_spell_set_enabled",
    "mt_spell_set_lang",
    "mt_ext_discover",
    "mt_ext_disable",
    "mt_ext_enable",
    "mt_ext_invoke",
    "mt_ext_list",
    "mt_ext_text_insert",
    "mt_ext_text_transform",
    "mt_updater_check",
    "mt_watch_subscribe",
    "mt_watch_unsubscribe",
    "mt_workspace_set",
];

/// `mt::ping` is declared in M-013-A's CommandMap as a typecheck
/// fixture but has no Rust handler — it's frontend-only documentation
/// so the typecheck self-test in contract.test.ts has a deterministic
/// name to assert against. The validator must EXCLUDE it from the
/// expected-runtime set, otherwise every boot will fail.
const FIXTURE_FRONTEND_ONLY: &[&str] = &["mt_ping"];

#[derive(Debug, PartialEq, Eq)]
pub struct ValidationReport {
    /// Commands present in fixture but NOT registered (frontend declared
    /// a name the backend doesn't implement).
    pub fixture_only: Vec<String>,
    /// Commands registered but NOT in fixture (backend exposes a name
    /// the frontend doesn't know about).
    pub registered_only: Vec<String>,
}

impl ValidationReport {
    pub fn is_clean(&self) -> bool {
        self.fixture_only.is_empty() && self.registered_only.is_empty()
    }

    pub fn fail_message(&self) -> String {
        let mut s = String::from("M-001 BLOCK_VALIDATE_AGAINST_FIXTURE_FAIL\n\n");
        if !self.fixture_only.is_empty() {
            s.push_str("Fixture declares commands NOT registered in tauri::generate_handler!:\n");
            for n in &self.fixture_only {
                s.push_str(&format!("  - {n}\n"));
            }
            s.push('\n');
        }
        if !self.registered_only.is_empty() {
            s.push_str("Handlers registered in main.rs but NOT in tauri.v2.json fixture:\n");
            for n in &self.registered_only {
                s.push_str(&format!("  - {n}\n"));
            }
            s.push('\n');
        }
        s.push_str(
            "Re-run `node tools/gen-tauri-v2-fixture.mjs` to refresh the fixture from M-013-A CommandMap, then update m001_validate::REGISTERED_COMMANDS to match.",
        );
        s
    }
}

/// Parse the embedded fixture and produce the symmetric difference
/// against REGISTERED_COMMANDS (after `::` → `_` normalization and
/// FIXTURE_FRONTEND_ONLY exclusion). Pure function — no side effects;
/// used by tests and by the runtime entry point.
pub fn validate(
    fixture_json: &str,
    registered: &[&str],
    frontend_only: &[&str],
) -> Result<ValidationReport, String> {
    let parsed: serde_json::Value =
        serde_json::from_str(fixture_json).map_err(|e| format!("fixture JSON parse: {e}"))?;
    let channels = parsed
        .get("channels")
        .and_then(|c| c.as_array())
        .ok_or_else(|| "fixture has no channels[] array".to_string())?;

    // Normalize fixture names: replace `::` and `-` with `_`, drop
    // frontend-only. v1.2.3 used hyphens inside channel segments
    // (e.g. mt::window-state); Rust command names cannot contain
    // hyphens, so the renderer-side shim translates both. Validation
    // must apply the same normalization to compare apples-to-apples.
    let mut fixture_normalized: Vec<String> = channels
        .iter()
        .filter_map(|c| c.get("name").and_then(|n| n.as_str()))
        .map(|name| name.replace("::", "_").replace('-', "_"))
        .filter(|n| !frontend_only.contains(&n.as_str()))
        .collect();
    fixture_normalized.sort();
    fixture_normalized.dedup();

    let mut registered_set: Vec<String> = registered.iter().map(|s| s.to_string()).collect();
    registered_set.sort();
    registered_set.dedup();

    let fixture_only: Vec<String> = fixture_normalized
        .iter()
        .filter(|n| !registered_set.contains(n))
        .cloned()
        .collect();
    let registered_only: Vec<String> = registered_set
        .iter()
        .filter(|n| !fixture_normalized.contains(n))
        .cloned()
        .collect();

    Ok(ValidationReport {
        fixture_only,
        registered_only,
    })
}

/// Runtime entry point. Called from main.rs BEFORE tauri::Builder.
/// Logs BLOCK_VALIDATE_AGAINST_FIXTURE_OK on success;
/// shows a native dialog + exit(1) on mismatch (V-M-001: never panic).
pub fn validate_or_exit() {
    match validate(
        TAURI_V2_FIXTURE,
        REGISTERED_COMMANDS,
        FIXTURE_FRONTEND_ONLY,
    ) {
        Ok(report) if report.is_clean() => {
            safe_eprintln!(
                "[m001][validate][BLOCK_VALIDATE_AGAINST_FIXTURE_OK registered={} fixture_only=0 registered_only=0]",
                REGISTERED_COMMANDS.len()
            );
        }
        Ok(report) => {
            safe_eprintln!(
                "[m001][validate][BLOCK_VALIDATE_AGAINST_FIXTURE_FAIL fixture_only={} registered_only={}]",
                report.fixture_only.len(),
                report.registered_only.len()
            );
            let msg = report.fail_message();
            safe_eprintln!("{msg}");
            // Native dialog — does not panic, returns unit; caller exits.
            // we exit regardless. Title kept short to fit NSAlert.
            crate::dialog::ask_native_error("Mark — IPC contract drift", &msg);
            std::process::exit(1);
        }
        Err(parse_err) => {
            safe_eprintln!("[m001][validate][BLOCK_VALIDATE_FIXTURE_PARSE_FAIL reason={parse_err}]");
            crate::dialog::ask_native_error(
                "Mark — IPC fixture parse error",
                &format!(
                    "Embedded tauri.v2.json failed to parse: {parse_err}\n\nThis is a build artifact bug — re-run `node tools/gen-tauri-v2-fixture.mjs` and rebuild."
                ),
            );
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_fixture_parses_and_matches_registered() {
        // The shipped fixture + REGISTERED_COMMANDS must agree at every
        // build of this binary. Regression net for the const list drifting
        // from the fixture — the runtime check fires too late if drift
        // sneaks past code review.
        let report = validate(
            TAURI_V2_FIXTURE,
            REGISTERED_COMMANDS,
            FIXTURE_FRONTEND_ONLY,
        )
        .expect("fixture must parse");
        assert!(
            report.is_clean(),
            "shipped tauri.v2.json drift from REGISTERED_COMMANDS:\n{}",
            report.fail_message()
        );
    }

    #[test]
    fn detects_fixture_only_drift() {
        let fix = r#"{"channels":[{"name":"mt::ping"},{"name":"mt::fs::read"},{"name":"mt::extra"}]}"#;
        let registered = &["mt_fs_read"];
        let report = validate(fix, registered, &["mt_ping"]).unwrap();
        assert_eq!(report.fixture_only, vec!["mt_extra".to_string()]);
        assert!(report.registered_only.is_empty());
    }

    #[test]
    fn detects_registered_only_drift() {
        let fix = r#"{"channels":[{"name":"mt::fs::read"}]}"#;
        let registered = &["mt_fs_read", "mt_orphan"];
        let report = validate(fix, registered, &[]).unwrap();
        assert!(report.fixture_only.is_empty());
        assert_eq!(report.registered_only, vec!["mt_orphan".to_string()]);
    }

    #[test]
    fn frontend_only_names_excluded_from_drift() {
        let fix = r#"{"channels":[{"name":"mt::ping"},{"name":"mt::fs::read"}]}"#;
        let registered = &["mt_fs_read"]; // no mt_ping handler
        let report = validate(fix, registered, &["mt_ping"]).unwrap();
        assert!(
            report.is_clean(),
            "mt_ping is FIXTURE_FRONTEND_ONLY and must be excluded from drift detection"
        );
    }

    #[test]
    fn parse_error_returns_structured_err() {
        let result = validate("{ not json", &[], &[]);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("parse"));
    }

    #[test]
    fn no_channels_array_is_parse_error() {
        let result = validate(r#"{"foo":1}"#, &[], &[]);
        assert!(result.is_err());
    }

    #[test]
    fn fail_message_lists_both_drift_kinds() {
        let report = ValidationReport {
            fixture_only: vec!["mt_a".to_string()],
            registered_only: vec!["mt_b".to_string()],
        };
        let msg = report.fail_message();
        assert!(msg.contains("mt_a"));
        assert!(msg.contains("mt_b"));
        assert!(msg.contains("BLOCK_VALIDATE_AGAINST_FIXTURE_FAIL"));
    }
}
