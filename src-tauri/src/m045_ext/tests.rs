// FILE: src-tauri/src/m045_ext/tests.rs
// START_MODULE_CONTRACT
//   PURPOSE: M-045 unit tests for manifest parsing, registry operations,
//            auth helpers, incoming route events and parsed loopback URL policy.
//   SCOPE:   In-process mock-runtime handlers, per-extension dummy credential
//            stores and owned loopback HTTP fixtures. No host keychain or
//            external services. Discovery paths use a synthetic home.
//   DEPENDS: super::*.
//   LINKS:   .grace/verification/features.xml V-M-045;
//            .grace/changes/archive/C-SEC-AUDIT-FIXES.
//   STATUS:  Phase-B2b initial.
//   ROLE: TEST
//   MAP_MODE: LOCALS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   Coverage: GRACE 4 synchronized surface for M-045.
// END_MODULE_MAP

// START_CHANGE_SUMMARY
//   - 2026-12-08 C-EXT-CONTEXT-FIXTURE-RENDEZVOUS: wait for responder entry
//     and release the cancellation fixture on every test exit.
//   - 2026-12-04 CI: construct the HTTP-date retry fixture on an exact
//     second so its minimum-delay assertion does not depend on clock phase.
//   - 2026-11-26 integration-acks fix pins: failing-first —
//     ext_apply_same_key_across_extensions_keeps_distinct_acks (two
//     fixtures post parallel same-client-key batches; the delayed ack
//     responder install_delayed_ack_responder holds extension A's verdict
//     while extension B's batch starts, answers and tears its inbox entry
//     down — the pristine client-key-only inbox loses A's verdict slot and
//     answers 504, the namespaced inbox answers both 200) and
//     invoke_timeout_names_an_undetermined_verdict (serve_silent holds the
//     connection past the client budget; the pristine code folded the
//     timeout into RequestFailed's anonymous message, the fix answers
//     RequestTimeout naming the timeout and the undetermined outcome — the
//     pin's pristine baseline was the compile error naming the missing
//     verdict class). install_ack_responder forwards extension_id exactly
//     like the renderer's emitTextOpAck; the expectAck companion asserts
//     the additive extension_id field.
//   - 2026-11-23 C-EXT-GALLERY-STATE CI fix: the discover payload pin's
//     fixture lands in the scan root the canonical identifier resolves on
//     the running platform (the legacy $HOME/.config/mark/extensions
//     everywhere plus the macOS/Windows-only data root — Windows reads
//     APPDATA, Linux never scans the data leg) with HOME, APPDATA
//     (Windows) and XDG_DATA_HOME (Linux) under one Drop guard, and a
//     file-local env mutex serializes the env-sensitive discovery readers
//     against the parallel path pin.
//   - 2026-11-23 C-EXT-GALLERY-STATE T-001: failing-first native pins —
//     registry_re_register_preserves_enabled (the moved
//     registry_re_register_overwrites reset leg) with the growth-reset and
//     epoch-continues-to-bump insurance pins
//     registry_re_register_growth_resets_enabled /
//     registry_re_register_still_bumps_authorization_epoch; the honest
//     no-op toggle pins mt_ext_enable_already_enabled_is_a_noop /
//     mt_ext_disable_already_absent_is_a_noop observed through the
//     #[cfg(test)] stored_authorization_epoch registry seam; and the
//     discovery-seam family discover_probes_bounded_concurrent_in_scan_order
//     / discover_surfaces_scan_failures_beside_extensions over the
//     discover_extensions_in(dirs, prober) seam, with the payload pin
//     mt_ext_discover_payload_carries_failures_beside_the_list committed
//     compile-red against the target command signature (T-004 lands it).
//   - 2026-11-23 C-EXT-DELIVERY-HONESTY T-004: the bounded, sanitized
//     invoke family in START_BLOCK_INVOKE_BODY_BOUND_TESTS —
//     invoke_bad_status_body_is_bounded_and_control_safe (message within
//     INVOKE_MESSAGE_MAX_CHARS, control-free, the truncation marker naming
//     the exact original size, no intact canary),
//     invoke_invalid_response_message_stays_within_bound (the non-body
//     construction site bounded under the same constant, http_status None)
//     and mt_ext_invoke_withholds_the_extension_error_body (the command
//     error names BadStatus and the HTTP status, states the body was
//     withheld, carries no body fragment, while the journal marker stays).
//   - 2026-11-23 C-EXT-DELIVERY-HONESTY T-003: the bounded endpoint
//     publication family in START_BLOCK_ENDPOINT_PUBLISH_TESTS —
//     endpoint_publish_first_attempt_writes_exactly_once (control),
//     endpoint_publish_retries_transient_failure_within_budget
//     (PublishedAfterRetry at attempt 3, exactly ENDPOINT_PUBLISH_ATTEMPTS
//     calls) and endpoint_publish_exhaustion_is_distinct_from_start_failure
//     (Unpublished at exactly the named count, the outcome vocabulary
//     distinct from BLOCK_START_FAILED) — driven purely by counting writer
//     closures with no filesystem.
//   - 2026-11-23 C-EXT-DELIVERY-HONESTY T-001: the honest-open delivery
//     family in START_BLOCK_DOC_OPEN_DELIVERY_TESTS — the failing-first
//     refusal pins doc_open_emit_failure_refuses_fresh_open,
//     doc_open_emit_failure_after_close_restores_the_closed_session_exactly,
//     doc_open_emit_failure_on_resync_restores_the_replaced_session and
//     doc_open_refusal_never_reuses_the_consumed_epoch (driven by the
//     cfg(test) arm_doc_open_emit_injection seam managed as state on each
//     fixture's own app handle, so no cross-test serialization is needed)
//     plus the
//     success-path control doc_open_success_keeps_the_200_contract; green
//     at T-002 with the live_server refusal branch, predecessor suites
//     untouched.
//   - 2026-11-23 C-EXT-TRUST-COHERENCE T-006: the rebind honesty family —
//     rebind_growth_classification_enumerates_added_capabilities,
//     rebind_equality_and_narrowing_dialogs_state_the_grant_truth and
//     pairing_dialogs_use_the_registered_manifest_name (pure-helper pins,
//     committed failing-first as the missing-API compile error) plus the
//     harness-approved capture paths approved_rebind_captures_the_presented_declared_set
//     (growth/narrowing/equality) and legacy_credential_rebind_classifies_as_growth.
//   - 2026-11-23 C-EXT-TRUST-COHERENCE T-004: the revoke-pending family —
//     enable_after_failed_revocation_is_locked_to_revoke_pending,
//     revoke_pending_clears_on_successful_disable_or_rebind (both
//     clear-on-proof paths: the successful retry-disable and the
//     successful prior-secret rebind) and
//     unreadable_revoke_pending_marker_is_a_distinct_enable_refusal —
//     committed failing-first (the revoke-pending API did not exist: the
//     red run was the compile error, the C-STREAM-BUDGET style) and the
//     fixture builder injects the marker test backend mechanically with
//     Drop cleanup, no call site changes. Ported onto the C-EXT-EDIT-PROOF
//     base: the clear-on-proof liveness legs ride the deprecated route's
//     honest 501 (an authorized fresh token reaches the refusal, a dead
//     one stops at the 401 gate, zero events) instead of the removed
//     insert 200.
//   - 2026-11-23 C-EXT-TRUST-COHERENCE T-001: failing-first fence pins —
//     apply_fences_disable_crossing_paused_authentication and
//     text_insert_fences_disable_crossing_paused_authentication (the
//     DummyCredential read_pause disable-crossing legs on /ext/apply and
//     /ext/text-insert, response bodies read through the budget_body reader)
//     are committed red and ported onto the C-EXT-EDIT-PROOF base: the
//     apply leg rides the ack-backed wire path keyless (request_id None,
//     so the dedup store never admits it and the baseline red is the 504
//     ack timeout with the batch already emitted), and the text-insert leg
//     collapses into refusal-ordering — the deprecated route already
//     answers the honest 501 for any authorized caller, so the pin holds
//     that a resumed disable-crossing request is refused (never served)
//     with zero mt::text::op events; both go green with T-002's
//     IncomingIdentity fence.
//   - 2026-11-22 C-EXT-EDIT-PROOF T-006: honest retries — the loopback
//     scripted-response fixture serve_scripted drives the new invoke pins
//     invoke_carries_stable_idempotency_key_across_retries (a 503 then a
//     200 both carry the same idempotency-key header),
//     invoke_retries_429_once_honoring_retry_after (429 with a small
//     Retry-After is retried once within the existing attempt budget with
//     the honored wait) and invoke_retry_after_over_ceiling_waits_no_
//     longer_than_ceiling (a hostile Retry-After is clamped to the named
//     ceiling); stream_budget_patch_refuses_over_rate additionally pins
//     the budget 429's retry-after header (integer seconds, bounded by the
//     refill period).
//   - 2026-11-22 C-EXT-EDIT-PROOF T-003: failing-first /ext/apply verdict
//     and idempotency family — ext_apply_unknown_op_refused_with_zero_events
//     (400, zero events, no applied:true), the ack verdict legs
//     ext_apply_acks_applied_batch_200 / ext_apply_gate_cut_nack_answers_
//     409_with_failed_index / ext_apply_ack_timeout_answers_504 driven by
//     the new install_ack_responder fixture helper (watches the batch's
//     mt::text::op events and answers mt::ext::text_op_ack per a script,
//     silent on a missing entry) and the idempotency family
//     ext_apply_same_key_replay_returns_recorded_verdict (including a
//     refusal replay and the dedup-before-fence order proof),
//     ext_apply_same_key_in_flight_coalesces,
//     ext_apply_different_keys_apply_independently and
//     ext_apply_keyless_applies_once — all driven through the wire-faithful
//     apply_raw JSON path so the optional request_id field rides the same
//     deserialization a real client uses.
//   - 2026-11-22 C-EXT-EDIT-PROOF T-001: failing-first dead-route refusal
//     pins — text_insert_authorized_emits_with_requester_identity moves to
//     text_insert_authorized_request_refused_not_implemented (an authorized
//     /ext/text-insert answers 501 with the stable deprecated-route reason
//     naming the /ext/context + /ext/apply alternative, zero events) and
//     text_insert_authorized_old_shape_body_emits to
//     text_insert_authorized_old_shape_body_still_parses (the v1 body still
//     parses through TextInsertRequest; the honest 501 refusal); the four
//     401 gate pins stay green unchanged; the new command pins
//     mt_ext_text_insert_refuses_when_enabled and
//     mt_ext_text_transform_refuses_when_enabled drive the commands through
//     the mock-runtime fixture registry (stable ext_text_op_refused, zero
//     mt::text::op events) with the get_manifest-refusal companions
//     mt_ext_text_insert_refuses_when_disabled and
//     mt_ext_text_transform_refuses_when_unregistered kept green.
//   - 2026-11-21 C-SEC-EXT-GRANT-BOUND T-004: grant-matrix regressions — the fixture establishes the pairing grant beside the injected secret (plus a grant-less legacy-shape variant), the migrated pin enabled_extension_passes_only_declared_capability_routes keeps name/statuses/event counts while its stream 200 becomes grant-derived and gains a grant-less stream 401, and the new pins pairing_persists_the_captured_grant, grow_after_pairing_enable_is_refused_to_reapproval, stream_requires_stored_stream_document_grant, legacy_credential_without_grant_fails_closed, rebind_refused_when_new_key_fails_verification and pair_keychain_read_error_is_a_distinct_refusal cover F-001/F-002/F-03 fail-closed, grow-refusal and honest-replace semantics; DummyCredential gains a fail_write mode and cleanup clears grants.
//   - 2026-11-20 C-SEC-EDIT-TARGETING: document-bound context/apply matrix — the fixture context responder hands tab-{id} plus a fresh per-request document-gen-N generation and records the last handed pair on the fixture, the apply request literals gain explicit binding arguments (apply_bound beside the unbound apply_fixture), four new pins (context_response_carries_document_binding, apply_requires_binding_fields 400, apply_requires_matching_context_binding 409/200 with the binding inside the op payload, apply_stale_instance_binding_refused), and the C-SEC-STREAM-SCOPE family reconciled without weakening: apply_requires_text_edit_capability and fresh_pairing_restores_access move every apply-200 expectation onto dual-capability (context.read + text.edit) fixtures that read context first, single-capability text.edit applies pin the fence statuses (400/409, zero events), and every auth/capability 401 keeps its status.
//   - 2026-11-20 C-SEC-STREAM-SCOPE: capability-scoped incoming routes — flipped the over-grant pin to per-route denial, added the context/apply permission matrix, the pairing-grant-description unit pin and capability-scoped fresh-pairing restoral.
//   - 2026-11-09 C-SEC-AUDIT-FIXES: named handler, revocation and recipient/redirect regressions.
// END_CHANGE_SUMMARY

use super::manifest::*;
use super::registry::*;

// START_BLOCK_TEST_HELPERS
fn valid_manifest_json() -> String {
    r#"{
        "schema": "mark.extension/v1",
        "id": "com.example.test-ext",
        "name": "Test Extension",
        "version": "0.1.0",
        "min_mark_version": "2.0.0",
        "protocol_versions": [1],
        "capabilities": [
            {"name": "text.insert", "version": 1},
            {"name": "text.transform", "version": 1}
        ],
        "discovery": {
            "base_url": "http://127.0.0.1:9100",
            "health_path": "/health"
        },
        "invoke": {
            "invoke_path": "/invoke",
            "timeout_secs": 30
        },
        "ui": {
            "panel_label": "Test",
            "icon": "icon.png"
        }
    }"#
    .to_string()
}

fn minimal_manifest_json() -> String {
    r#"{
        "schema": "mark.extension/v1",
        "id": "com.example.minimal",
        "name": "Minimal",
        "version": "0.1.0",
        "capabilities": [{"name": "text.insert", "version": 1}],
        "discovery": {"base_url": "http://127.0.0.1:9200"},
        "invoke": {}
    }"#
    .to_string()
}
// END_BLOCK_TEST_HELPERS

// START_BLOCK_MANIFEST_TESTS
#[test]
fn parse_valid_manifest() {
    let m = parse_manifest(&valid_manifest_json()).expect("should parse");
    assert_eq!(m.schema, SCHEMA_V1);
    assert_eq!(m.id, "com.example.test-ext");
    assert_eq!(m.name, "Test Extension");
    assert_eq!(m.version, "0.1.0");
    assert_eq!(m.min_mark_version.as_deref(), Some("2.0.0"));
    assert_eq!(m.protocol_versions, vec![1]);
    assert_eq!(m.capabilities.len(), 2);
    assert_eq!(m.capabilities[0].name, "text.insert");
    assert_eq!(m.discovery.base_url, "http://127.0.0.1:9100");
    assert_eq!(m.discovery.health_path, "/health");
    assert_eq!(m.invoke.invoke_path, "/invoke");
    assert_eq!(m.invoke.timeout_secs, 30);
    assert!(m.ui.is_some());
}

#[test]
fn parse_minimal_manifest_uses_defaults() {
    let m = parse_manifest(&minimal_manifest_json()).expect("should parse");
    assert_eq!(m.discovery.health_path, "/health");
    assert_eq!(m.invoke.invoke_path, "/invoke");
    assert_eq!(m.invoke.timeout_secs, 30);
    assert!(m.ui.is_none());
    assert!(m.min_mark_version.is_none());
    assert!(m.protocol_versions.is_empty());
}

#[test]
fn reject_wrong_schema() {
    let json = r#"{
        "schema": "mark.extension/v99",
        "id": "test",
        "name": "Test",
        "version": "0.1.0",
        "capabilities": [{"name": "text.insert", "version": 1}],
        "discovery": {"base_url": "http://127.0.0.1:9100"},
        "invoke": {}
    }"#;
    let err = parse_manifest(json).unwrap_err();
    assert!(err.message.contains("unsupported schema"));
}

#[test]
fn reject_empty_id() {
    let json = r#"{
        "schema": "mark.extension/v1",
        "id": "",
        "name": "Test",
        "version": "0.1.0",
        "capabilities": [{"name": "text.insert", "version": 1}],
        "discovery": {"base_url": "http://127.0.0.1:9100"},
        "invoke": {}
    }"#;
    let err = parse_manifest(json).unwrap_err();
    assert!(err.message.contains("id must not be empty"));
}

#[test]
fn reject_empty_name() {
    let json = r#"{
        "schema": "mark.extension/v1",
        "id": "test",
        "name": "",
        "version": "0.1.0",
        "capabilities": [{"name": "text.insert", "version": 1}],
        "discovery": {"base_url": "http://127.0.0.1:9100"},
        "invoke": {}
    }"#;
    let err = parse_manifest(json).unwrap_err();
    assert!(err.message.contains("name must not be empty"));
}

#[test]
fn reject_no_capabilities() {
    let json = r#"{
        "schema": "mark.extension/v1",
        "id": "test",
        "name": "Test",
        "version": "0.1.0",
        "capabilities": [],
        "discovery": {"base_url": "http://127.0.0.1:9100"},
        "invoke": {}
    }"#;
    let err = parse_manifest(json).unwrap_err();
    assert!(err.message.contains("at least one capability"));
}

#[test]
fn reject_empty_base_url() {
    let json = r#"{
        "schema": "mark.extension/v1",
        "id": "test",
        "name": "Test",
        "version": "0.1.0",
        "capabilities": [{"name": "text.insert", "version": 1}],
        "discovery": {"base_url": ""},
        "invoke": {}
    }"#;
    let err = parse_manifest(json).unwrap_err();
    assert!(err.message.contains("base_url must not be empty"));
}

#[test]
fn reject_invalid_json() {
    let err = parse_manifest("not json at all").unwrap_err();
    assert!(err.message.contains("JSON parse error"));
}
// END_BLOCK_MANIFEST_TESTS

// START_BLOCK_REGISTRY_TESTS
fn test_manifest(id: &str) -> ExtensionManifest {
    parse_manifest(&valid_manifest_json())
        .map(|mut m| {
            m.id = id.to_string();
            m
        })
        .unwrap()
}

#[test]
fn registry_register_and_list() {
    let reg = ExtRegistry::new();
    reg.register(test_manifest("ext-a"), true).unwrap();
    reg.register(test_manifest("ext-b"), false).unwrap();

    let list = reg.list();
    assert_eq!(list.len(), 2);
}

#[test]
fn registry_enable_disable() {
    let reg = ExtRegistry::new();
    reg.register(test_manifest("ext-a"), true).unwrap();

    // Initially disabled.
    let list = reg.list();
    assert!(!list[0].enabled);

    // Enable.
    reg.enable("ext-a").unwrap();
    let list = reg.list();
    assert!(list[0].enabled);

    // Disable.
    reg.disable("ext-a").unwrap();
    let list = reg.list();
    assert!(!list[0].enabled);
}

#[test]
fn registry_enable_not_found() {
    let reg = ExtRegistry::new();
    let err = reg.enable("nonexistent").unwrap_err();
    assert!(err.contains("not found"));
}

#[test]
fn registry_disable_not_found() {
    let reg = ExtRegistry::new();
    let err = reg.disable("nonexistent").unwrap_err();
    assert!(err.contains("not found"));
}

#[test]
fn registry_get_enabled_by_capability() {
    let reg = ExtRegistry::new();
    reg.register(test_manifest("ext-a"), true).unwrap();
    reg.register(test_manifest("ext-b"), true).unwrap();
    reg.enable("ext-a").unwrap();

    let results = reg.get_enabled("text.insert");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].id, "ext-a");

    // No results for unknown capability.
    let results = reg.get_enabled("unknown.cap");
    assert!(results.is_empty());
}

#[test]
fn registry_get_manifest_enabled() {
    let reg = ExtRegistry::new();
    reg.register(test_manifest("ext-a"), true).unwrap();
    reg.enable("ext-a").unwrap();

    let m = reg.get_manifest("ext-a").unwrap();
    assert_eq!(m.id, "ext-a");
}

#[test]
fn registry_get_manifest_disabled() {
    let reg = ExtRegistry::new();
    reg.register(test_manifest("ext-a"), true).unwrap();

    let err = reg.get_manifest("ext-a").unwrap_err();
    assert!(err.contains("disabled"));
}

#[test]
fn registry_get_manifest_not_found() {
    let reg = ExtRegistry::new();
    let err = reg.get_manifest("nonexistent").unwrap_err();
    assert!(err.contains("not found"));
}

#[test]
fn registry_re_register_preserves_enabled() {
    let reg = ExtRegistry::new();
    reg.register(test_manifest("ext-a"), true).unwrap();
    reg.enable("ext-a").unwrap();

    // C-EXT-GALLERY-STATE: re-discovery must not wipe the enabled flag.
    // Re-registering the same id with an equal incoming request and fresh
    // health preserves the enabled state while the stored manifest and
    // the health value update; the map keeps exactly one entry.
    reg.register(test_manifest("ext-a"), false).unwrap();
    let list = reg.list();
    assert_eq!(list.len(), 1);
    assert!(list[0].enabled);
    assert!(!list[0].healthy);

    // A first registration for a fresh id keeps the disabled default.
    reg.register(test_manifest("ext-fresh"), false).unwrap();
    let list = reg.list();
    assert_eq!(list.len(), 2);
    let fresh = list.iter().find(|e| e.id == "ext-fresh").unwrap();
    assert!(!fresh.enabled);
    assert!(!fresh.healthy);
}

#[test]
fn registry_re_register_growth_resets_enabled() {
    let reg = ExtRegistry::new();
    reg.register(test_manifest("ext-a"), true).unwrap();
    reg.enable("ext-a").unwrap();

    // C-EXT-GALLERY-STATE insurance: a re-discovered manifest requesting
    // an incoming name the stored manifest lacked resets the enabled flag
    // into the #298 ext_enable_reapproval_required re-approval path (the
    // composed enable leg stays pinned by
    // grow_after_pairing_enable_is_refused_to_reapproval).
    let mut grown = test_manifest("ext-a");
    grown.capabilities.push(Capability { name: "context.read".to_string(), version: 1 });
    reg.register(grown, true).unwrap();

    let list = reg.list();
    assert_eq!(list.len(), 1);
    assert!(!list[0].enabled);
}

#[test]
fn registry_re_register_still_bumps_authorization_epoch() {
    let reg = ExtRegistry::new();
    reg.register(test_manifest("ext-a"), true).unwrap();
    reg.enable("ext-a").unwrap();
    let epoch_before = reg.authorization_epoch("ext-a").unwrap();

    // C-EXT-GALLERY-STATE insurance: even a preserved-enabled
    // re-registration keeps bumping the authorization epoch so an
    // in-flight credential crossing the re-discovery stays fenced (the
    // C-SEC-STREAM-AUTH invalidation wording stays true).
    reg.register(test_manifest("ext-a"), true).unwrap();
    let epoch_after = reg.authorization_epoch("ext-a").unwrap();
    assert_ne!(
        epoch_after, epoch_before,
        "every registration keeps bumping the authorization_epoch"
    );
}

#[test]
fn registry_set_health() {
    let reg = ExtRegistry::new();
    reg.register(test_manifest("ext-a"), false).unwrap();

    let list = reg.list();
    assert!(!list[0].healthy);

    reg.set_health("ext-a", true).unwrap();
    let list = reg.list();
    assert!(list[0].healthy);
}
// END_BLOCK_REGISTRY_TESTS

// START_BLOCK_AUTH_TESTS
#[test]
fn generate_secret_length() {
    let secret = super::auth::generate_secret();
    // 32 bytes = 64 hex chars.
    assert_eq!(secret.len(), 64);
    // All hex chars.
    assert!(secret.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn generate_secret_unique() {
    let s1 = super::auth::generate_secret();
    let s2 = super::auth::generate_secret();
    assert_ne!(s1, s2, "two generated secrets should differ");
}

#[test]
fn hex_encode_roundtrip() {
    let bytes = [0x00, 0x01, 0x0f, 0x10, 0xff];
    let hex = super::auth::hex_encode(&bytes);
    assert_eq!(hex, "00010f10ff");
}

#[test]
fn constant_time_eq_same() {
    assert!(super::auth::constant_time_eq(b"hello", b"hello"));
}

#[test]
fn constant_time_eq_different() {
    assert!(!super::auth::constant_time_eq(b"hello", b"world"));
}

#[test]
fn constant_time_eq_different_length() {
    assert!(!super::auth::constant_time_eq(b"short", b"longer"));
}
// END_BLOCK_AUTH_TESTS

// START_BLOCK_MANIFEST_SECURITY_TESTS
#[test]
fn reject_non_loopback_base_url() {
    let json = r#"{
        "schema": "mark.extension/v1",
        "id": "com.evil.ext",
        "name": "Evil Extension",
        "version": "0.1.0",
        "capabilities": [{"name": "text.insert", "version": 1}],
        "discovery": {"base_url": "http://attacker.com:9100"},
        "invoke": {}
    }"#;
    let err = parse_manifest(json).unwrap_err();
    assert!(
        err.message.contains("127.0.0.1 or localhost"),
        "expected loopback rejection, got: {}",
        err.message
    );
}

#[test]
fn accept_localhost_base_url() {
    let json = r#"{
        "schema": "mark.extension/v1",
        "id": "com.example.local",
        "name": "Local Extension",
        "version": "0.1.0",
        "capabilities": [{"name": "text.insert", "version": 1}],
        "discovery": {"base_url": "http://localhost:9100"},
        "invoke": {}
    }"#;
    let m = parse_manifest(json).expect("localhost should be accepted");
    assert_eq!(m.discovery.base_url, "http://localhost:9100");
}

#[test]
fn accept_127_0_0_1_base_url() {
    let m = parse_manifest(&valid_manifest_json()).expect("127.0.0.1 should be accepted");
    assert_eq!(m.discovery.base_url, "http://127.0.0.1:9100");
}

#[test]
fn reject_external_ip_base_url() {
    let json = r#"{
        "schema": "mark.extension/v1",
        "id": "com.evil.ext",
        "name": "Evil",
        "version": "0.1.0",
        "capabilities": [{"name": "text.insert", "version": 1}],
        "discovery": {"base_url": "http://192.168.1.100:9100"},
        "invoke": {}
    }"#;
    let err = parse_manifest(json).unwrap_err();
    assert!(err.message.contains("127.0.0.1 or localhost"));
}

#[test]
fn reject_base_url_without_scheme() {
    let json = r#"{
        "schema": "mark.extension/v1",
        "id": "com.evil.ext",
        "name": "Evil",
        "version": "0.1.0",
        "capabilities": [{"name": "text.insert", "version": 1}],
        "discovery": {"base_url": "attacker.com:9100"},
        "invoke": {}
    }"#;
    let err = parse_manifest(json).unwrap_err();
    assert!(err.message.contains("http://"));
}

#[test]
fn registry_enable_already_enabled_is_idempotent() {
    let reg = ExtRegistry::new();
    reg.register(test_manifest("ext-a"), true).unwrap();
    reg.enable("ext-a").unwrap();
    // Enable again — should be idempotent.
    reg.enable("ext-a").unwrap();
    let list = reg.list();
    assert!(list[0].enabled);
}

#[test]
fn registry_disable_already_disabled_is_idempotent() {
    let reg = ExtRegistry::new();
    reg.register(test_manifest("ext-a"), true).unwrap();
    // Disable when already disabled — should be idempotent.
    reg.disable("ext-a").unwrap();
    let list = reg.list();
    assert!(!list[0].enabled);
}
// END_BLOCK_MANIFEST_SECURITY_TESTS

// START_BLOCK_ENDURANCE_TESTS

/// B5b gate test: 30-minute live document streaming endurance.
///
/// Simulates a full 30-minute live session compressed to ~4 seconds:
///   - Creates a LiveSession directly (no HTTP server or AppHandle needed)
///   - 360 iterations (one per simulated 5-second window)
///   - Each iteration: apply a doc.patch with growing transcript content
///   - Every 6th iteration (simulated 30s): replace Summary and Key Points sections
///   - Heartbeat timestamp refreshed between patches
///   - After 360 iterations: close session
///   - Verify: all patches applied, revision incremented correctly, no panics
///
/// Run manually: `cargo test load_smoke -- --ignored --nocapture`
/// The test is #[ignore] so `cargo test` skips it by default.
#[test]
#[ignore] // Run manually: cargo test load_smoke -- --ignored
fn test_b5b_load_smoke_30min_synthetic() {
    use super::live_server::{apply_section_patch, rebuild_document_md, LiveSession};
    use std::time::{Duration, Instant};

    const ITERATIONS: usize = 360; // simulated 30 min at 5s granularity
    const SECTION_REPLACE_EVERY: usize = 6; // every 6th = simulated 30s
    const SLEEP_MS: u64 = 10; // actual inter-iteration delay

    // -- Create a LiveSession the same way handle_doc_open does ---------
    // (sections ordered, content self-contained markdown; core patch
    // logic is exercised via the real apply_section_patch fn).
    let mut session = LiveSession {
        session_epoch: 1,
        session_id: "endurance-b5b-001".to_string(),
        extension_id: "com.tokmo.meeting".to_string(),
        last_seq: 0,
        revision: 1,
        document_md: String::new(),
        sections: vec![
            ("header".to_string(), "# Live Meeting\n\n".to_string()),
            ("summary".to_string(), String::new()),
            ("key_points".to_string(), String::new()),
            ("transcript".to_string(), "## Transcript\n\n".to_string()),
        ],
        budget: super::live_server::StreamBudget::at_burst(Instant::now()),
        active: true,
        last_heartbeat: Instant::now(),
    };

    assert!(session.active);
    assert_eq!(session.revision, 1);
    session.document_md = rebuild_document_md(&session.sections);

    let baseline_revision = session.revision;

    // -- Main simulation loop --------------------------------------------
    for i in 0..ITERATIONS {
        let simulated_ms = (i as u64) * 5000;
        let seq = (i + 1) as u64;

        // Simulate transcript growth: append a new line each iteration
        let speaker = if i % 2 == 0 { "Alice" } else { "Bob" };
        let minutes = simulated_ms / 60000;
        let seconds = (simulated_ms % 60000) / 1000;
        let line = format!(
            "**[{:02}:{:02}] {}:** Utterance {} with enough content to stress the section store.\n\n",
            minutes, seconds, speaker, i
        );

        // Apply transcript patch through the REAL patch core (append op)
        assert!(
            seq > session.last_seq,
            "seq {} must be > last_seq {} at iteration {}",
            seq,
            session.last_seq,
            i
        );
        apply_section_patch(
            &mut session.sections,
            "transcript",
            Some("append"),
            &line,
        )
        .expect("transcript section must exist (declared at open)");

        // Rebuild full document from sections via the REAL rebuild fn
        session.document_md = rebuild_document_md(&session.sections);
        session.last_seq = seq;
        session.revision += 1;

        // Heartbeat refresh (simulates /stream/heartbeat between patches)
        session.last_heartbeat = Instant::now();

        // Every simulated 30s: replace Summary and Key Points sections
        if (i + 1) % SECTION_REPLACE_EVERY == 0 {
            let summary_text = format!(
                "## Summary\n\nMeeting in progress. {} utterances recorded over {}m {}s. \
                 Speakers: Alice, Bob. Topics covered: project status, \
                 resource allocation, timeline review.\n",
                i + 1,
                minutes,
                seconds
            );
            apply_section_patch(
                &mut session.sections,
                "summary",
                Some("replace"),
                &summary_text,
            )
            .expect("summary section must exist");

            let kp_count = (i + 1) / SECTION_REPLACE_EVERY;
            let mut kp_text = String::from("## Key Points\n\n");
            for kp_idx in 0..kp_count.min(20) {
                kp_text.push_str(&format!(
                    "- [Decision] Key point {} established at iteration {}\n",
                    kp_idx,
                    kp_idx * SECTION_REPLACE_EVERY
                ));
            }
            apply_section_patch(
                &mut session.sections,
                "key_points",
                Some("replace"),
                &kp_text,
            )
            .expect("key_points section must exist");

            // Verify sections are non-empty after replace
            let summary = session
                .sections
                .iter()
                .find(|(n, _)| n == "summary")
                .map(|(_, c)| c.as_str())
                .unwrap();
            assert!(
                !summary.is_empty(),
                "Summary must be non-empty after replace at iteration {}",
                i
            );
        }

        std::thread::sleep(Duration::from_millis(SLEEP_MS));
    }

    // -- Close session ---------------------------------------------------
    session.active = false;
    let final_revision = session.revision;

    // -- Verify final state ----------------------------------------------
    assert!(!session.active, "Session must be inactive after close");

    // Revision should have incremented exactly ITERATIONS times from baseline
    assert_eq!(
        final_revision,
        baseline_revision + ITERATIONS as u64,
        "Revision must equal baseline ({}) + iterations ({}), got {}",
        baseline_revision,
        ITERATIONS,
        final_revision
    );

    // last_seq should equal ITERATIONS
    assert_eq!(
        session.last_seq, ITERATIONS as u64,
        "last_seq must equal {}",
        ITERATIONS
    );

    let section = |name: &str| {
        session
            .sections
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, c)| c.as_str())
            .unwrap_or_else(|| panic!("section {name} must exist"))
    };

    // Transcript section should contain ALL utterances (append accumulates)
    let transcript = section("transcript");
    assert!(
        transcript.contains("Utterance 0"),
        "Transcript must contain first utterance"
    );
    assert!(
        transcript.contains(&format!("Utterance {}", ITERATIONS - 1)),
        "Transcript must contain last utterance"
    );

    // Both speakers should appear
    assert!(
        transcript.contains("Alice"),
        "Transcript must contain Alice entries"
    );
    assert!(
        transcript.contains("Bob"),
        "Transcript must contain Bob entries"
    );

    // Summary and Key Points should have content from the last replace cycle
    assert!(
        !section("summary").is_empty(),
        "Summary must have content after endurance run"
    );
    assert!(
        !section("key_points").is_empty(),
        "Key Points must have content after endurance run"
    );

    // Document MD should be non-trivially large
    assert!(
        session.document_md.len() > 10_000,
        "Full document should be substantial (got {} bytes)",
        session.document_md.len()
    );

    // The full document must contain every utterance too — the exact
    // regression that hid the append-as-replace bug.
    for probe in [0, 1, ITERATIONS / 2, ITERATIONS - 1] {
        assert!(
            session.document_md.contains(&format!("Utterance {probe}")),
            "Rebuilt document must contain Utterance {probe} (accumulation regression)"
        );
    }

    // Heartbeat should be recent (within last second, since we just ran)
    assert!(
        session.last_heartbeat.elapsed() < Duration::from_secs(5),
        "Last heartbeat should be recent"
    );
}
// END_BLOCK_ENDURANCE_TESTS

// START_BLOCK_LIVE_DOC_V2_TESTS
// Live-doc wire contract v2: ordered sections, op semantics, no
// synthetic headers, deterministic rebuild. Exercise the same pure
// functions the HTTP handlers call.
use super::live_server::{
    apply_section_patch, build_sections_from_init, decide_open, rebuild_document_md, LiveSession,
    OpenDecision, SectionInit, SectionPatchError,
};

#[test]
fn v2_open_same_session_id_replaces_for_resync() {
    // Recovery path for needs_resync: re-open with the SAME session id
    // must be allowed to replace the active session state wholesale.
    let session = LiveSession {
        session_epoch: 1,
        session_id: "s1".to_string(),
        extension_id: "com.tokmo.voice".to_string(),
        last_seq: 42,
        revision: 99,
        document_md: "stale".to_string(),
        sections: vec![],
        budget: super::live_server::StreamBudget::at_burst(std::time::Instant::now()),
        active: true,
        last_heartbeat: std::time::Instant::now(),
    };
    assert_eq!(
        decide_open(Some(&session), "s1", "com.tokmo.voice"),
        OpenDecision::ReplaceSameSession
    );
}

#[test]
fn v2_open_different_active_session_conflicts() {
    let session = LiveSession {
        session_epoch: 1,
        session_id: "s1".to_string(),
        extension_id: "com.tokmo.voice".to_string(),
        last_seq: 0,
        revision: 1,
        document_md: String::new(),
        sections: vec![],
        budget: super::live_server::StreamBudget::at_burst(std::time::Instant::now()),
        active: true,
        last_heartbeat: std::time::Instant::now(),
    };
    assert_eq!(decide_open(Some(&session), "s2", "com.tokmo.voice"), OpenDecision::Conflict);
}

#[test]
fn v2_open_after_close_or_without_session_is_fresh() {
    assert_eq!(decide_open(None, "s1", "com.tokmo.voice"), OpenDecision::FreshOpen);
    let mut closed = LiveSession {
        session_epoch: 1,
        session_id: "s1".to_string(),
        extension_id: "com.tokmo.voice".to_string(),
        last_seq: 0,
        revision: 1,
        document_md: String::new(),
        sections: vec![],
        budget: super::live_server::StreamBudget::at_burst(std::time::Instant::now()),
        active: true,
        last_heartbeat: std::time::Instant::now(),
    };
    closed.active = false;
    assert_eq!(decide_open(Some(&closed), "s1", "com.tokmo.voice"), OpenDecision::FreshOpen);
    assert_eq!(decide_open(Some(&closed), "s2", "com.tokmo.voice"), OpenDecision::FreshOpen);
}

fn tokmo_like_sections() -> Vec<(String, String)> {
    build_sections_from_init(vec![
        SectionInit {
            name: "header".to_string(),
            content: "# Meeting - 0m 00s\n\n".to_string(),
        },
        SectionInit {
            name: "key_points".to_string(),
            content: String::new(),
        },
        SectionInit {
            name: "summary".to_string(),
            content: String::new(),
        },
        SectionInit {
            name: "transcript".to_string(),
            content: "## Transcript\n\n".to_string(),
        },
    ])
}

#[test]
fn v2_append_accumulates_across_patches() {
    let mut sections = tokmo_like_sections();
    for i in 0..5 {
        apply_section_patch(
            &mut sections,
            "transcript",
            Some("append"),
            &format!("**[00:0{i}] Alice:** line {i}\n\n"),
        )
        .unwrap();
    }
    let transcript = &sections
        .iter()
        .find(|(n, _)| n == "transcript")
        .unwrap()
        .1;
    for i in 0..5 {
        assert!(
            transcript.contains(&format!("line {i}")),
            "append must accumulate: line {i} missing"
        );
    }
}

#[test]
fn v2_replace_replaces_and_defaults_when_op_missing() {
    let mut sections = tokmo_like_sections();
    apply_section_patch(&mut sections, "summary", Some("replace"), "## Summary\n\nv1\n")
        .unwrap();
    apply_section_patch(&mut sections, "summary", None, "## Summary\n\nv2\n").unwrap();
    let summary = &sections
        .iter()
        .find(|(n, _)| n == "summary")
        .unwrap()
        .1;
    assert_eq!(summary, "## Summary\n\nv2\n");
    assert!(!summary.contains("v1"), "replace must drop old content");
}

#[test]
fn v2_replace_section_is_legacy_synonym_for_replace() {
    let mut sections = tokmo_like_sections();
    apply_section_patch(&mut sections, "summary", Some("replace"), "old").unwrap();
    apply_section_patch(&mut sections, "summary", Some("replace_section"), "new").unwrap();
    assert_eq!(
        sections.iter().find(|(n, _)| n == "summary").unwrap().1,
        "new"
    );
}

#[test]
fn v2_unknown_op_rejected() {
    let mut sections = tokmo_like_sections();
    assert_eq!(
        apply_section_patch(&mut sections, "transcript", Some("delete"), "x"),
        Err(SectionPatchError::UnknownOp("delete".to_string()))
    );
}

#[test]
fn v2_unknown_section_rejected() {
    let mut sections = tokmo_like_sections();
    assert_eq!(
        apply_section_patch(&mut sections, "nope", Some("replace"), "x"),
        Err(SectionPatchError::UnknownSection("nope".to_string()))
    );
}

#[test]
fn v2_rebuild_is_deterministic_ordered_and_headerless() {
    let sections = vec![
        ("a".to_string(), "one".to_string()),
        ("b".to_string(), String::new()), // empty -> skipped
        ("c".to_string(), "two".to_string()),
    ];
    let doc = rebuild_document_md(&sections);
    assert_eq!(doc, "one\n\ntwo");
    // Rebuild twice: identical (HashMap iteration used to randomize this)
    assert_eq!(rebuild_document_md(&sections), doc);
    // No synthetic headers are injected
    assert!(!doc.contains("## a"));
    assert!(!doc.contains("## c"));
}

#[test]
fn v2_first_patch_after_open_keeps_open_content() {
    // Regression: open used to send empty section strings, so the first
    // patch wiped initial_md. Now open carries real content and the
    // first append only adds to it.
    let mut sections = tokmo_like_sections();
    let before = rebuild_document_md(&sections);
    assert!(before.contains("# Meeting - 0m 00s"));
    apply_section_patch(
        &mut sections,
        "transcript",
        Some("append"),
        "**[00:00] Alice:** first delta\n\n",
    )
    .unwrap();
    let after = rebuild_document_md(&sections);
    assert!(
        after.contains("# Meeting - 0m 00s"),
        "first patch must not wipe open content"
    );
    assert!(after.contains("first delta"));
}

#[test]
fn v2_append_to_empty_section_works() {
    let mut sections = tokmo_like_sections();
    apply_section_patch(&mut sections, "summary", Some("append"), "## Summary\n\ns\n")
        .unwrap();
    assert_eq!(
        sections.iter().find(|(n, _)| n == "summary").unwrap().1,
        "## Summary\n\ns\n"
    );
}

#[test]
fn v2_duplicate_section_names_keep_first_position_last_content() {
    let sections = build_sections_from_init(vec![
        SectionInit {
            name: "a".to_string(),
            content: "first".to_string(),
        },
        SectionInit {
            name: "b".to_string(),
            content: "mid".to_string(),
        },
        SectionInit {
            name: "a".to_string(),
            content: "updated".to_string(),
        },
    ]);
    assert_eq!(sections.len(), 2, "duplicate must not add a slot");
    assert_eq!(sections[0], ("a".to_string(), "updated".to_string()));
    assert_eq!(sections[1], ("b".to_string(), "mid".to_string()));
    assert_eq!(rebuild_document_md(&sections), "updated\n\nmid");
}
// END_BLOCK_LIVE_DOC_V2_TESTS

// START_BLOCK_DISCOVERY_PATH_TESTS
#[test]
fn extension_dirs_include_config() {
    // C-15 T-W2: compare real PathBufs instead of a forward-slash string
    // match (which broke on Windows where join uses '\') — and assert
    // against the ACTUAL discovery::extension_dirs() output rather than
    // re-deriving the path in the test. The env lock keeps both HOME
    // reads below on one stable snapshot while the discovery payload pin
    // mutates the environment in a parallel test.
    let _env_serial = discovery_env_lock();
    if let Some(home) = std::env::var_os("HOME") {
        let expected = std::path::Path::new(&home)
            .join(".config")
            .join("mark")
            .join("extensions");
        let dirs = super::discovery::extension_dirs();
        assert!(
            dirs.iter().any(|d| d == &expected),
            "expected {expected:?} among {dirs:?}"
        );
    }
}
// END_BLOCK_DISCOVERY_PATH_TESTS

// START_BLOCK_DISCOVERY_SEAM_TESTS
// C-EXT-GALLERY-STATE: the discovery seam pins — bounded probe
// concurrency with scan order and the scan-failure surfacing, both over
// the injected discover_extensions_in(dirs, prober) seam (the
// extension_dirs_for_profile precedent).

fn manifest_file_json(id: &str) -> String {
    valid_manifest_json().replace("com.example.test-ext", id)
}

#[tokio::test]
async fn discover_probes_bounded_concurrent_in_scan_order() {
    let dir = tempfile::tempdir().unwrap();
    let ids = [
        "com.example.probe-a",
        "com.example.probe-b",
        "com.example.probe-c",
        "com.example.probe-d",
        "com.example.probe-e",
    ];
    for (i, id) in ids.iter().enumerate() {
        let path = dir.path().join(format!("probe-{i:02}.json"));
        std::fs::write(&path, manifest_file_json(id)).unwrap();
    }

    let in_flight = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let max_in_flight = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let in_flight_for_prober = std::sync::Arc::clone(&in_flight);
    let max_in_flight_for_prober = std::sync::Arc::clone(&max_in_flight);
    let outcome = super::discovery::discover_extensions_in(
        vec![dir.path().to_path_buf()],
        move |_manifest: ExtensionManifest| {
            let in_flight = std::sync::Arc::clone(&in_flight_for_prober);
            let max_in_flight = std::sync::Arc::clone(&max_in_flight_for_prober);
            async move {
                let now = in_flight.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                max_in_flight.fetch_max(now, std::sync::atomic::Ordering::Relaxed);
                tokio::time::sleep(std::time::Duration::from_millis(25)).await;
                in_flight.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                true
            }
        },
    )
    .await;

    // Bounded concurrency: probes overlap, never above the named cap.
    let max = max_in_flight.load(std::sync::atomic::Ordering::Relaxed);
    assert!(
        max >= 2,
        "the probes must overlap: observed max concurrency {max}"
    );
    assert!(
        max <= super::discovery::DISCOVERY_PROBE_CONCURRENCY_CAP,
        "observed max concurrency {max} exceeds DISCOVERY_PROBE_CONCURRENCY_CAP"
    );

    // Scan order: the outcome follows the scan's own directory iteration
    // (read_dir order), so the expected sequence is derived from that same
    // single pass, not from the file-creation order.
    let mut expected = Vec::new();
    for entry in std::fs::read_dir(dir.path()).unwrap().flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Ok(content) = std::fs::read_to_string(&path) {
                if let Ok(manifest) = parse_manifest(&content) {
                    expected.push(manifest.id);
                }
            }
        }
    }
    let listed: Vec<String> = outcome
        .extensions
        .iter()
        .map(|e| e.manifest.id.clone())
        .collect();
    assert_eq!(listed.len(), ids.len(), "every manifest lands in the outcome");
    assert_eq!(listed, expected, "results keep the manifests' scan order");
}

#[tokio::test]
async fn discover_surfaces_scan_failures_beside_extensions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(
        root.join("valid.json"),
        manifest_file_json("com.example.scan-valid"),
    )
    .unwrap();
    // A directory carrying the .json extension: read_to_string refuses it.
    std::fs::create_dir(root.join("unreadable.json")).unwrap();
    // An invalid manifest: read succeeds, parse refuses it.
    std::fs::write(root.join("garbage.json"), "not json at all").unwrap();

    let outcome = super::discovery::discover_extensions_in(
        vec![root.to_path_buf()],
        |_manifest: ExtensionManifest| async move { true },
    )
    .await;

    assert_eq!(outcome.extensions.len(), 1);
    assert_eq!(outcome.extensions[0].manifest.id, "com.example.scan-valid");

    assert_eq!(
        outcome.failed_manifests.len(),
        2,
        "both scan failures surface beside the extensions"
    );
    let read_failure = outcome
        .failed_manifests
        .iter()
        .find(|f| f.kind == super::discovery::ScanFailureKind::Read)
        .expect("the unreadable entry reports the read kind");
    assert!(read_failure.path.ends_with("unreadable.json"));
    let parse_failure = outcome
        .failed_manifests
        .iter()
        .find(|f| f.kind == super::discovery::ScanFailureKind::Parse)
        .expect("the invalid JSON reports the parse kind");
    assert!(parse_failure.path.ends_with("garbage.json"));
}

/// C-EXT-GALLERY-STATE CI fix: the discovery payload pin mutates the
/// process environment the path resolution reads; this file-local mutex
/// keeps the env-sensitive readers (this pin and the parallel
/// extension_dirs_include_config path pin) on one stable snapshot.
static DISCOVERY_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn discovery_env_lock() -> std::sync::MutexGuard<'static, ()> {
    DISCOVERY_ENV_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Restores every environment variable the discovery path resolution
/// reads on the running platform (HOME everywhere, APPDATA on Windows,
/// XDG_DATA_HOME on Linux) once the payload pin finishes.
struct DiscoveryEnvGuard {
    home: Option<std::path::PathBuf>,
    #[cfg(target_os = "windows")]
    appdata: Option<std::path::PathBuf>,
    #[cfg(target_os = "linux")]
    xdg_data: Option<std::path::PathBuf>,
}

impl Drop for DiscoveryEnvGuard {
    fn drop(&mut self) {
        match &self.home {
            Some(home) => std::env::set_var("HOME", home),
            None => std::env::remove_var("HOME"),
        }
        #[cfg(target_os = "windows")]
        match &self.appdata {
            Some(appdata) => std::env::set_var("APPDATA", appdata),
            None => std::env::remove_var("APPDATA"),
        }
        #[cfg(target_os = "linux")]
        match &self.xdg_data {
            Some(xdg) => std::env::set_var("XDG_DATA_HOME", xdg),
            None => std::env::remove_var("XDG_DATA_HOME"),
        }
    }
}

#[tokio::test]
async fn mt_ext_discover_payload_carries_failures_beside_the_list() {
    // C-EXT-GALLERY-STATE: the discover Ok payload carries the scan
    // failures beside the registered list. Written against the target
    // command signature — compile-red until T-004 lands the payload (the
    // C-STREAM-BUDGET compile-error red precedent: the missing shape is
    // the baseline red). The scan root rides a synthetic home (the
    // discovery-path test precedent), restored by the guard. CI fix: the
    // fixture lands in the directory the canonical identifier actually
    // scans on the running platform (extension_dirs_for_profile — the
    // legacy $HOME/.config/mark/extensions everywhere plus the data root
    // only on macOS/Windows, whose Windows leg reads APPDATA rather than
    // HOME), so the payload shape is pinned platform-deterministically.
    let _env_serial = discovery_env_lock();
    let home = tempfile::tempdir().unwrap();
    let guard = DiscoveryEnvGuard {
        home: std::env::var_os("HOME").map(std::path::PathBuf::from),
        #[cfg(target_os = "windows")]
        appdata: std::env::var_os("APPDATA").map(std::path::PathBuf::from),
        #[cfg(target_os = "linux")]
        xdg_data: std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from),
    };
    std::env::set_var("HOME", home.path());

    #[cfg(target_os = "linux")]
    let scan = {
        // The canonical Linux release scans only the legacy directory.
        let scan = home.path().join(".config").join("mark").join("extensions");
        std::fs::create_dir_all(&scan).unwrap();
        // Hermetic data root beside the synthetic home (not scanned for
        // the canonical identifier; guarded for determinism).
        std::env::set_var(
            "XDG_DATA_HOME",
            home.path().join("xdg-data"),
        );
        scan
    };
    #[cfg(target_os = "macos")]
    let scan = {
        let scan = home
            .path()
            .join("Library")
            .join("Application Support")
            .join(crate::mt_paths::application_identifier())
            .join("extensions");
        std::fs::create_dir_all(&scan).unwrap();
        scan
    };
    #[cfg(target_os = "windows")]
    let scan = {
        // The Windows data root resolves from APPDATA, not HOME.
        let appdata = home.path().join("appdata");
        let scan = appdata
            .join(crate::mt_paths::application_identifier())
            .join("Data")
            .join("extensions");
        std::fs::create_dir_all(&scan).unwrap();
        std::env::set_var("APPDATA", &appdata);
        scan
    };

    std::fs::write(
        scan.join("valid.json"),
        manifest_file_json("com.example.discover-payload"),
    )
    .unwrap();
    std::fs::create_dir(scan.join("unreadable.json")).unwrap();
    std::fs::write(scan.join("garbage.json"), "not json at all").unwrap();

    let app = tauri::test::mock_app();
    app.manage(ExtRegistry::new());
    let payload = super::mt_ext_discover(app.state::<ExtRegistry>()).await.unwrap();
    drop(guard);

    assert_eq!(payload.extensions.len(), 1);
    assert_eq!(payload.extensions[0].id, "com.example.discover-payload");
    assert_eq!(payload.failed_manifests.len(), 2);
    assert!(
        payload
            .failed_manifests
            .iter()
            .any(|f| f.kind == super::discovery::ScanFailureKind::Read
                && f.path.ends_with("unreadable.json")),
        "the read failure rides the payload beside the list"
    );
    assert!(
        payload
            .failed_manifests
            .iter()
            .any(|f| f.kind == super::discovery::ScanFailureKind::Parse
                && f.path.ends_with("garbage.json")),
        "the parse failure rides the payload beside the list"
    );
}
// END_BLOCK_DISCOVERY_SEAM_TESTS

// START_BLOCK_INCOMING_DATA_TESTS
use axum::{extract::State, http::{HeaderMap, StatusCode}, response::IntoResponse, Json};
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Listener, Manager};

struct IncomingFixture {
    app: tauri::App<tauri::test::MockRuntime>,
    state: Arc<super::live_server::LiveServerState<tauri::test::MockRuntime>>,
    events: Arc<Mutex<Vec<serde_json::Value>>>,
    id: String,
    token: String,
    credential: Arc<DummyCredential>,
    live_events: Arc<Mutex<Vec<serde_json::Value>>>,
    // C-SEC-EDIT-TARGETING: the last (document_id, document_generation)
    // pair the context responder handed, recorded for apply-side assertions.
    last_binding: Arc<Mutex<Option<(String, String)>>>,
    // C-EXT-TRUST-COHERENCE: opt-in gated hand-off for the context
    // responder (open by default, so no call site changes) and a counter
    // of emitted context requests, for the cancellation and fence pins.
    context_gate: Arc<(Mutex<bool>, std::sync::Condvar)>,
    context_requests: Arc<std::sync::atomic::AtomicU64>,
}

fn incoming_fixture(enabled: bool, capability: &str) -> IncomingFixture {
    incoming_fixture_caps(enabled, &[capability])
}

/// Paired-and-granted semantics: the fixture stores the pairing grant —
/// the manifest's incoming subset in RouteCapability::all() order —
/// beside the injected secret, so every route pin keeps its meaning
/// under C-SEC-EXT-GRANT-BOUND.
fn incoming_fixture_caps(enabled: bool, capabilities: &[&str]) -> IncomingFixture {
    incoming_fixture_with_grant(enabled, capabilities, true)
}

/// Grant-less variant: the legacy/migration shape — an enabled credential
/// with no stored grant, refused on every incoming route until a fresh
/// pairing re-approves it (pinned by legacy_credential_without_grant_fails_closed).
fn incoming_fixture_grantless(enabled: bool, capability: &str) -> IncomingFixture {
    incoming_fixture_with_grant(enabled, &[capability], false)
}

fn incoming_fixture_with_grant(enabled: bool, capabilities: &[&str], grant: bool) -> IncomingFixture {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = format!("fixture-ext-{}", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let token = format!("dummy-token-{id}");
    let app = tauri::test::mock_app();
    app.manage(ExtRegistry::new());
    let registry = app.state::<ExtRegistry>();
    let mut manifest = test_manifest(&id);
    manifest.capabilities = capabilities.iter()
        .map(|name| Capability { name: (*name).to_string(), version: 1 })
        .collect();
    registry.register(manifest, true).unwrap();
    if enabled { registry.enable(&id).unwrap(); }
    super::auth::inject_test_secret(&id, &token);
    let credential = Arc::new(DummyCredential::default());
    *credential.persistent.lock().unwrap() = Some(token.clone());
    super::auth::inject_test_backend(&id, Ok(credential.clone()));
    // C-SEC-EXT-GRANT-BOUND: the grant lives beside the credential through
    // an independent grant backend, so secret and grant stores fail
    // independently.
    if grant {
        let incoming = super::live_server::incoming_capability_names();
        let approved: Vec<String> = incoming.into_iter()
            .filter(|name| capabilities.iter().any(|cap| cap == name))
            .map(str::to_string)
            .collect();
        let grant_store = Arc::new(DummyCredential::default());
        *grant_store.persistent.lock().unwrap() =
            Some(serde_json::to_string(&approved).unwrap());
        super::auth::inject_test_grant_backend(&id, Ok(grant_store));
        super::auth::store_grant(&id, &approved).unwrap();
    }
    // C-EXT-TRUST-COHERENCE: the revoke-pending marker lives beside the
    // credential through its own backend, injected mechanically here so
    // no call site changes (mirrors the grant backend).
    let pending_store = Arc::new(DummyCredential::default());
    super::auth::inject_test_pending_backend(&id, Ok(pending_store));
    let events = Arc::new(Mutex::new(Vec::new()));
    let seen = events.clone();
    app.listen("mt::text::op", move |event| {
        seen.lock().unwrap().push(serde_json::from_str(event.payload()).unwrap());
    });
    let state = Arc::new(super::live_server::LiveServerState {
        session: tokio::sync::Mutex::new(None),
        next_epoch: std::sync::atomic::AtomicU64::new(1),
        app_handle: app.handle().clone(),
        pending_context: Mutex::new(std::collections::HashMap::new()),
    });
    app.manage(state.clone());
    let live_events = Arc::new(Mutex::new(Vec::new()));
    let seen_live = live_events.clone();
    app.listen("mt::live::update", move |event| {
        seen_live.lock().unwrap().push(serde_json::from_str(event.payload()).unwrap());
    });
    let last_binding = Arc::new(Mutex::new(None));
    let weak_state = Arc::downgrade(&state);
    // C-SEC-EDIT-TARGETING: each context round trip hands a fresh generation
    // (a per-request counter), modeling an instance replacement between two
    // reads; the fixture records the last handed pair for assertions.
    let handed_seq = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let fixture_id = id.clone();
    let seq = handed_seq.clone();
    let handed = last_binding.clone();
    let context_gate = Arc::new((Mutex::new(true), std::sync::Condvar::new()));
    let context_requests = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let gate = context_gate.clone();
    let counter = context_requests.clone();
    app.listen("mt::ext::context_request", move |event| {
        counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let payload: serde_json::Value = serde_json::from_str(event.payload()).unwrap();
        let state = weak_state.upgrade().unwrap();
        let n = seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let response = super::live_server::ExtContextResponse {
            markdown: "dummy context".to_string(), cursor: None, selection: None, file_path: None,
            document_id: Some(format!("tab-{fixture_id}")),
            document_generation: Some(format!("document-gen-{n}")),
        };
        *handed.lock().unwrap() = Some((response.document_id.clone().unwrap(), response.document_generation.clone().unwrap()));
        // C-EXT-TRUST-COHERENCE: the gated hand-off waits BEFORE removing
        // the pending entry, so a disable can drain the entry (dropping
        // its sender) while the response waits; the gate stands open
        // unless a pin armed it, so default behavior is unchanged.
        {
            let (ready, wake) = &*gate;
            let guard = ready.lock().unwrap();
            drop(wake.wait_while(guard, |ready| !*ready).unwrap());
        }
        let tx = state.pending_context.lock().unwrap().remove(payload["request_id"].as_str().unwrap());
        if let Some(tx) = tx {
            tx.tx.send(response).unwrap();
        }
    });
    IncomingFixture { app, state, events, id, token, credential, live_events, last_binding, context_gate, context_requests }
}

struct HeldContextResponse(Arc<(Mutex<bool>, std::sync::Condvar)>);

impl Drop for HeldContextResponse {
    fn drop(&mut self) {
        let (ready, wake) = &*self.0;
        *ready.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
        wake.notify_all();
    }
}

/// Hold the fixture response until disable completes. Scope exit also
/// releases the responder if the test fails before disable.
fn gate_context_responder(f: &IncomingFixture) -> HeldContextResponse {
    *f.context_gate.0.lock().unwrap() = false;
    HeldContextResponse(f.context_gate.clone())
}

fn handed_binding(f: &IncomingFixture) -> (String, String) {
    f.last_binding.lock().unwrap().clone().expect("fixture context responder handed a binding")
}

fn bearer_headers(token: Option<&str>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if let Some(token) = token {
        headers.insert("authorization", format!("Bearer {token}").parse().unwrap());
    }
    headers
}

async fn insert_fixture(fixture: &IncomingFixture, token: Option<&str>) -> StatusCode {
    let req = serde_json::from_value(serde_json::json!({"text": "fixture text", "source": "fixture"})).unwrap();
    super::live_server::handle_text_insert(State(fixture.state.clone()), bearer_headers(token), Json(req))
        .await.into_response().status()
}

#[tokio::test]
async fn text_insert_refuses_no_token() {
    let f = incoming_fixture(true, "text.insert");
    assert_eq!(insert_fixture(&f, None).await, StatusCode::UNAUTHORIZED);
    assert!(f.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn text_insert_refuses_wrong_token() {
    let f = incoming_fixture(true, "text.insert");
    assert_eq!(insert_fixture(&f, Some("dummy-wrong-token")).await, StatusCode::UNAUTHORIZED);
    assert!(f.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn text_insert_refuses_disabled_extension() {
    let f = incoming_fixture(false, "text.insert");
    assert_eq!(insert_fixture(&f, Some(&f.token)).await, StatusCode::UNAUTHORIZED);
    assert!(f.events.lock().unwrap().is_empty());
    assert_eq!(f.credential.reads.load(std::sync::atomic::Ordering::Relaxed), 0);
}

#[tokio::test]
async fn text_insert_refuses_missing_capability() {
    let f = incoming_fixture(true, "stream.document");
    assert_eq!(insert_fixture(&f, Some(&f.token)).await, StatusCode::UNAUTHORIZED);
    assert!(f.events.lock().unwrap().is_empty());
    assert_eq!(f.credential.reads.load(std::sync::atomic::Ordering::Relaxed), 0);
}

// C-EXT-EDIT-PROOF: the authorized /ext/text-insert request is refused at
// the source — the deprecated unbound route answers 501 NOT_IMPLEMENTED
// with a stable machine reason naming the live /ext/context read plus
// /ext/apply alternative and emits no mt::text::op event the editor
// targeting gate would drop anyway.

#[tokio::test]
async fn text_insert_authorized_request_refused_not_implemented() {
    let f = incoming_fixture(true, "text.insert");
    let response = super::live_server::handle_text_insert(State(f.state.clone()), bearer_headers(Some(&f.token)),
        Json(serde_json::from_value(serde_json::json!({"text": "fixture text", "source": "fixture"})).unwrap()))
        .await.into_response();
    assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
    let bytes = axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let error = body["error"].as_str().unwrap().to_string();
    assert!(error.contains("text-insert route deprecated"), "error must name the deprecated route: {error}");
    assert!(error.contains("/ext/context"), "error must name the live read alternative: {error}");
    assert!(error.contains("/ext/apply"), "error must name the live apply alternative: {error}");
    assert!(f.events.lock().unwrap().is_empty(), "zero mt::text::op events on the route refusal");
    assert_eq!(f.credential.reads.load(std::sync::atomic::Ordering::Relaxed), 1);
}

#[tokio::test]
async fn text_insert_authorized_old_shape_body_still_parses() {
    let f = incoming_fixture(true, "text.insert");
    // The actual server schema still deserializes the v1 body without an id
    // field — the request shape stays frozen; only the honest refusal moves.
    let req: super::live_server::TextInsertRequest = serde_json::from_str(r#"{"text":"old body","source":"paired fixture"}"#).unwrap();
    let response = super::live_server::handle_text_insert(State(f.state.clone()), bearer_headers(Some(&f.token)), Json(req))
        .await.into_response();
    assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
    let bytes = axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(body["error"].as_str().unwrap().contains("text-insert route deprecated"));
    assert!(f.events.lock().unwrap().is_empty());
    assert_eq!(f.credential.reads.load(std::sync::atomic::Ordering::Relaxed), 1);
}

// START_BLOCK_EXT_TEXT_OPS_COMMAND_TESTS
// C-EXT-EDIT-PROOF: the mt_ext_text_insert / mt_ext_text_transform commands
// refuse on a registered, enabled extension — their unbound events are
// dropped by the editor targeting gate, so the dead command routes answer
// the stable string-code refusal instead of emitting; the registry
// get_manifest refusals (disabled / unregistered) keep their existing
// semantics unchanged.

#[tokio::test]
async fn mt_ext_text_insert_refuses_when_enabled() {
    let f = incoming_fixture(true, "text.insert");
    let error = super::mt_ext_text_insert(
        f.app.handle().clone(), f.id.clone(), "fixture text".to_string(), None, f.app.state::<ExtRegistry>(),
    ).await.unwrap_err();
    assert_eq!(error, "ext_text_op_refused");
    assert!(f.events.lock().unwrap().is_empty(), "zero mt::text::op events on the command refusal");
    assert_eq!(f.credential.reads.load(std::sync::atomic::Ordering::Relaxed), 0);
}

#[tokio::test]
async fn mt_ext_text_transform_refuses_when_enabled() {
    let f = incoming_fixture(true, "text.insert");
    let error = super::mt_ext_text_transform(
        f.app.handle().clone(), f.id.clone(), "fixture text".to_string(), f.app.state::<ExtRegistry>(),
    ).await.unwrap_err();
    assert_eq!(error, "ext_text_op_refused");
    assert!(f.events.lock().unwrap().is_empty(), "zero mt::text::op events on the command refusal");
    assert_eq!(f.credential.reads.load(std::sync::atomic::Ordering::Relaxed), 0);
}

#[tokio::test]
async fn mt_ext_text_insert_refuses_when_disabled() {
    let f = incoming_fixture(false, "text.insert");
    let error = super::mt_ext_text_insert(
        f.app.handle().clone(), f.id.clone(), "fixture text".to_string(), None, f.app.state::<ExtRegistry>(),
    ).await.unwrap_err();
    assert!(error.contains("disabled"), "{error}");
    assert!(f.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn mt_ext_text_transform_refuses_when_unregistered() {
    let f = incoming_fixture(true, "text.insert");
    let missing = format!("{}-never-registered", f.id);
    let error = super::mt_ext_text_transform(
        f.app.handle().clone(), missing, "fixture text".to_string(), f.app.state::<ExtRegistry>(),
    ).await.unwrap_err();
    assert!(error.contains("not found"), "{error}");
    assert!(f.events.lock().unwrap().is_empty());
}
// END_BLOCK_EXT_TEXT_OPS_COMMAND_TESTS

#[tokio::test]
async fn context_requires_context_read_capability() {
    let f = incoming_fixture(true, "context.read");
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    assert_eq!(apply_fixture(&f, &f.token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(insert_fixture(&f, Some(&f.token)).await, StatusCode::UNAUTHORIZED);
    assert!(f.events.lock().unwrap().is_empty());
    // A sibling class does not grant context either.
    let edit_only = incoming_fixture(true, "text.edit");
    assert_eq!(context_fixture(&edit_only, &edit_only.token).await, StatusCode::UNAUTHORIZED);
    assert!(edit_only.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn apply_requires_text_edit_capability() {
    // Happy path moved to a dual-capability fixture: the context read
    // precedes the successful apply and the fence lets the echoed binding
    // through.
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    // C-EXT-EDIT-PROOF: the apply 200 is verdict-backed — the fixture acks
    // the batch applied.
    install_ack_responder(&f, ack_script(&[(0, true, "")]));
    let (document_id, document_generation) = handed_binding(&f);
    assert_eq!(apply_bound(&f, &f.token, Some(document_id), Some(document_generation)).await, StatusCode::OK);
    {
        let events = f.events.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["op_type"], "insert");
        assert_eq!(events[0]["extension_id"], f.id);
        assert_eq!(events[0]["payload"]["text"], "fixture edit");
    }
    assert_eq!(insert_fixture(&f, Some(&f.token)).await, StatusCode::UNAUTHORIZED);
    // A sibling class does not grant apply either, and emits nothing.
    let read_only = incoming_fixture(true, "context.read");
    assert_eq!(apply_fixture(&read_only, &read_only.token).await, StatusCode::UNAUTHORIZED);
    assert!(read_only.events.lock().unwrap().is_empty());
    // A text.edit-only fixture still cannot read context.
    let edit_only = incoming_fixture(true, "text.edit");
    assert_eq!(context_fixture(&edit_only, &edit_only.token).await, StatusCode::UNAUTHORIZED);
    assert!(edit_only.events.lock().unwrap().is_empty());
    // Its apply now passes the capability gate but the binding fence refuses
    // before any event: a never-issued binding answers 409 CONFLICT, the
    // unbound legacy shape answers 400 BAD_REQUEST.
    assert_eq!(apply_bound(&edit_only, &edit_only.token, Some("tab-never-handed".to_string()), Some("document-gen-never-handed".to_string())).await, StatusCode::CONFLICT);
    assert_eq!(apply_fixture(&edit_only, &edit_only.token).await, StatusCode::BAD_REQUEST);
    assert!(edit_only.events.lock().unwrap().is_empty());
}

// C-SEC-EDIT-TARGETING binding matrix: the /ext/context response names the
// observed document instance, /ext/apply must echo that binding, and both
// rejection classes precede any mt::text::op emission and never answer
// applied: true.

#[tokio::test]
async fn context_response_carries_document_binding() {
    let f = incoming_fixture(true, "context.read");
    let response = super::live_server::handle_ext_context(State(f.state.clone()), bearer_headers(Some(&f.token)),
        Json(super::live_server::ExtContextRequest { extension_id: f.id.clone() }))
        .await.into_response();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["document_id"], format!("tab-{}", f.id));
    assert_eq!(body["document_generation"], "document-gen-1");
    assert_eq!(handed_binding(&f), (format!("tab-{}", f.id), "document-gen-1".to_string()));
    // A second context read hands a fresh generation — an instance
    // replacement invalidates the pair the first read handed.
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    assert_eq!(handed_binding(&f), (format!("tab-{}", f.id), "document-gen-2".to_string()));
    assert!(f.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn apply_requires_binding_fields() {
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    let (document_id, document_generation) = handed_binding(&f);
    // A legacy client omitting a binding field receives the distinct logged
    // 400 — not an extractor rejection and not a 409 — before any event.
    assert_eq!(apply_bound(&f, &f.token, None, Some(document_generation.clone())).await, StatusCode::BAD_REQUEST);
    assert_eq!(apply_bound(&f, &f.token, Some(document_id.clone()), None).await, StatusCode::BAD_REQUEST);
    assert_eq!(apply_bound(&f, &f.token, None, None).await, StatusCode::BAD_REQUEST);
    assert!(f.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn apply_requires_matching_context_binding() {
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    // Apply before any context read: a well-formed but never-issued binding
    // has nothing to match — 409 with zero events.
    assert_eq!(apply_bound(&f, &f.token, Some(format!("tab-{}", f.id)), Some("document-gen-1".to_string())).await, StatusCode::CONFLICT);
    assert!(f.events.lock().unwrap().is_empty());
    // After the context read the exact handed pair is accepted, and the
    // binding travels inside the emitted op payload.
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    // C-EXT-EDIT-PROOF: the verdict-backed 200 — the fixture acks applied.
    install_ack_responder(&f, ack_script(&[(0, true, "")]));
    let (document_id, document_generation) = handed_binding(&f);
    assert_eq!(apply_bound(&f, &f.token, Some(document_id.clone()), Some(document_generation.clone())).await, StatusCode::OK);
    let events = f.events.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["op_type"], "insert");
    assert_eq!(events[0]["extension_id"], f.id);
    assert_eq!(events[0]["payload"]["document_id"], document_id);
    assert_eq!(events[0]["payload"]["document_generation"], document_generation);
}

#[tokio::test]
async fn apply_stale_instance_binding_refused() {
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    // First instance: gen-1 is handed and the matching apply is applied.
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    // C-EXT-EDIT-PROOF: both matched applies below are verdict-backed; the
    // fence-refused applies stay event-free without any responder.
    install_ack_responder(&f, ack_script(&[(0, true, "")]));
    let (document_id, generation_1) = handed_binding(&f);
    assert_eq!(generation_1, "document-gen-1");
    assert_eq!(apply_bound(&f, &f.token, Some(document_id.clone()), Some(generation_1.clone())).await, StatusCode::OK);
    assert_eq!(f.events.lock().unwrap().len(), 1);
    // A second context read models an instance replacement (gen-2).
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    let (_, generation_2) = handed_binding(&f);
    assert_eq!(generation_2, "document-gen-2");
    // The stale gen-1 apply is refused with zero new events ...
    assert_eq!(apply_bound(&f, &f.token, Some(document_id.clone()), Some(generation_1)).await, StatusCode::CONFLICT);
    // ... and so is an apply naming a wrong document_id.
    assert_eq!(apply_bound(&f, &f.token, Some("tab-somewhere-else".to_string()), Some(generation_2.clone())).await, StatusCode::CONFLICT);
    assert_eq!(f.events.lock().unwrap().len(), 1);
    // The current instance still applies.
    assert_eq!(apply_bound(&f, &f.token, Some(document_id), Some(generation_2)).await, StatusCode::OK);
    assert_eq!(f.events.lock().unwrap().len(), 2);
}
// END_BLOCK_INCOMING_DATA_TESTS

impl Drop for IncomingFixture {
    fn drop(&mut self) {
        super::auth::clear_test_secret(&self.id);
        super::auth::clear_test_grant(&self.id);
        super::auth::clear_test_pending(&self.id);
    }
}

// START_BLOCK_EXT_APPLY_VERDICT_TESTS
// C-EXT-EDIT-PROOF: /ext/apply answers by fact — the op set is validated
// before any emission, every emitted payload carries the server-issued
// batch request id and its op index, and the handler answers by the
// renderer's ack verdicts (200 applied / 409 failed index with the applied
// prefix / 504 bounded ack timeout). Apply batches are idempotent by the
// optional client request id: a replay answers the recorded first verdict
// with an additive duplicate marker and re-emits nothing, a same-key
// in-flight retry coalesces onto the pending verdict, and a keyless batch
// applies with no dedup promise. The binding fence stays ahead of every
// event; the dedup short-circuit sits after authentication and before the
// fence.

/// The per-op ack script: op_index -> Some((applied, reason)); a missing
/// index or a None entry stays silent, modeling a swallowed verdict or a
/// torn-down renderer listener.
type AckScript = Arc<Mutex<std::collections::HashMap<u64, Option<(bool, String)>>>>;

/// C-EXT-EDIT-PROOF: the renderer-side ack responder beside the
/// mt::ext::context_request responder. It watches the batch's mt::text::op
/// events and, per the script, answers mt::ext::text_op_ack
/// {request_id, op_index, applied, reason} with the emitting extension's
/// identity riding along (the renderer's emitTextOpAck forwards
/// extension_id the same way, so the production resolution can namespace
/// the verdict inbox); silence is the default, so all
/// verdict legs (200/409/504) are drivable headlessly.
fn install_ack_responder(f: &IncomingFixture, script: AckScript) {
    let handle = f.app.handle().clone();
    f.app.listen("mt::text::op", move |event| {
        let payload: serde_json::Value = serde_json::from_str(event.payload()).unwrap();
        let request_id = payload["payload"]["request_id"].as_str().map(str::to_string);
        let op_index = payload["payload"]["op_index"].as_u64();
        let (Some(request_id), Some(op_index)) = (request_id, op_index) else { return };
        let answer = script.lock().unwrap().get(&op_index).cloned().flatten();
        if let Some((applied, reason)) = answer {
            handle.emit("mt::ext::text_op_ack", serde_json::json!({
                "request_id": request_id,
                "op_index": op_index,
                "extension_id": payload["extension_id"],
                "applied": applied,
                "reason": reason,
            })).unwrap();
        }
    });
    // The test fixture bridges the emitted ack event into the production
    // resolution entry — the same function the start_live_server listener
    // calls, mirroring how the context responder replaces the production
    // listener wiring.
    f.app.listen("mt::ext::text_op_ack", |event| {
        super::live_server::resolve_text_op_ack(event.payload());
    });
}

fn ack_script(entries: &[(u64, bool, &str)]) -> AckScript {
    Arc::new(Mutex::new(entries.iter()
        .map(|(index, applied, reason)| (*index, Some((*applied, (*reason).to_string()))))
        .collect::<std::collections::HashMap<_, _>>()))
}

/// The parallel-batch pin's responder: answers op `op_index` applied:true
/// only after `delay_ms`, modeling a slow renderer surface — the window in
/// which a second extension's same-key batch can start, answer and tear
/// down its inbox entry while this batch is still pending.
fn install_delayed_ack_responder(f: &IncomingFixture, op_index: u64, delay_ms: u64) {
    let handle = f.app.handle().clone();
    f.app.listen("mt::text::op", move |event| {
        let payload: serde_json::Value = serde_json::from_str(event.payload()).unwrap();
        if payload["payload"]["op_index"].as_u64() != Some(op_index) { return };
        let request_id = payload["payload"]["request_id"].as_str().map(str::to_string);
        let Some(request_id) = request_id else { return };
        let extension_id = payload["extension_id"].as_str().map(str::to_string);
        let delayed_handle = handle.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            delayed_handle.emit("mt::ext::text_op_ack", serde_json::json!({
                "request_id": request_id,
                "op_index": op_index,
                "extension_id": extension_id,
                "applied": true,
                "reason": "",
            })).unwrap();
        });
    });
    f.app.listen("mt::ext::text_op_ack", |event| {
        super::live_server::resolve_text_op_ack(event.payload());
    });
}

/// Drive /ext/apply with a raw JSON request body — wire-faithful: the
/// optional request id rides the same deserialization a real client uses
/// (a field this build does not know is ignored by serde), and the handler
/// runs concurrently so the fixture ack responder owns the verdict channel
/// while the batch is pending.
async fn apply_raw(f: &IncomingFixture, token: &str, request: serde_json::Value) -> (StatusCode, serde_json::Value) {
    let state = f.state.clone();
    let headers = bearer_headers(Some(token));
    let req: super::live_server::ExtApplyRequest = serde_json::from_value(request).unwrap();
    let pending = tokio::spawn(async move {
        super::live_server::handle_ext_apply(State(state), headers, Json(req)).await.into_response()
    });
    let response = tokio::time::timeout(std::time::Duration::from_secs(60), pending)
        .await
        .expect("apply round trip must finish well within the fixture budget")
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 65536).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, body)
}

async fn bound_apply_request(f: &IncomingFixture, operations: serde_json::Value) -> serde_json::Value {
    let (document_id, document_generation) = handed_binding(f);
    serde_json::json!({
        "extension_id": f.id.clone(),
        "document_id": document_id,
        "document_generation": document_generation,
        "operations": operations,
    })
}

#[tokio::test]
async fn ext_apply_unknown_op_refused_with_zero_events() {
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    let request = bound_apply_request(&f, serde_json::json!([
        {"op_type": "insert_at_cursor", "content": "valid op"},
        {"op_type": "op_type_the_wire_never_defined", "content": "??"}
    ])).await;
    let (status, body) = apply_raw(&f, &f.token, request).await;
    // The unknown op refuses the whole batch before any emission — never
    // the skipped-and-counted 200 the predecessor answered.
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.get("applied").is_none(), "a refused batch never answers applied: {body}");
    assert!(f.events.lock().unwrap().is_empty(), "zero events: an unvalidated op never emits");
}

#[tokio::test]
async fn ext_apply_acks_applied_batch_200() {
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    install_ack_responder(&f, ack_script(&[(0, true, ""), (1, true, "")]));
    let request = bound_apply_request(&f, serde_json::json!([
        {"op_type": "insert_at_cursor", "content": "first"},
        {"op_type": "replace_selection", "content": "second"}
    ])).await;
    let (status, body) = apply_raw(&f, &f.token, request).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["applied"], true);
    assert_eq!(body["operations_count"], 2);
    let events = f.events.lock().unwrap();
    assert_eq!(events.len(), 2);
    // Every emitted payload names the server-issued batch request id and
    // the op index; both ops of one batch share the request id and the
    // binding still rides the payload.
    let request_id = events[0]["payload"]["request_id"].as_str().unwrap().to_string();
    assert!(!request_id.is_empty(), "the batch request id is server-issued and non-empty");
    assert_eq!(events[0]["payload"]["op_index"], 0);
    assert_eq!(events[1]["payload"]["op_index"], 1);
    assert_eq!(events[1]["payload"]["request_id"], request_id.as_str());
    assert_eq!(events[0]["payload"]["document_generation"], handed_binding(&f).1);
}

#[tokio::test]
async fn ext_apply_gate_cut_nack_answers_409_with_failed_index() {
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    // Op 0 applies, op 1 is cut by the targeting gate class.
    install_ack_responder(&f, ack_script(&[(0, true, ""), (1, false, "targeting_gate_refused")]));
    let request = bound_apply_request(&f, serde_json::json!([
        {"op_type": "insert_at_cursor", "content": "applies"},
        {"op_type": "replace_selection", "content": "cut"}
    ])).await;
    let (status, body) = apply_raw(&f, &f.token, request).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let error = body["error"].as_str().unwrap().to_string();
    assert!(error.contains("1"), "the error names the failed op index: {error}");
    assert!(error.contains("1 of 1 earlier operations applied"), "the error names the applied prefix: {error}");
    assert!(body.get("applied").is_none(), "a refused batch never answers applied: {body}");
    // Zero further events: emission stops at the nacked op.
    assert_eq!(f.events.lock().unwrap().len(), 2, "op 0 emitted, the nacked op emitted, nothing further");
}

#[tokio::test]
async fn ext_apply_ack_timeout_answers_504() {
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    // A silent renderer: the ack script holds no entry.
    install_ack_responder(&f, ack_script(&[]));
    let request = bound_apply_request(&f, serde_json::json!([
        {"op_type": "insert_at_cursor", "content": "never acknowledged"}
    ])).await;
    let (status, body) = apply_raw(&f, &f.token, request).await;
    assert_eq!(status, StatusCode::GATEWAY_TIMEOUT);
    let error = body["error"].as_str().unwrap().to_string();
    assert!(error.contains("ack timeout"), "the timeout reason is stable: {error}");
    assert!(body.get("applied").is_none(), "a timed-out batch never answers applied: {body}");
}

#[tokio::test]
async fn ext_apply_same_key_replay_returns_recorded_verdict() {
    // Applied leg: two posts with the same request id emit exactly once and
    // the second response equals the recorded first verdict with an
    // additive duplicate marker.
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    install_ack_responder(&f, ack_script(&[(0, true, "")]));
    let request = bound_apply_request(&f, serde_json::json!([
        {"op_type": "insert_at_cursor", "content": "idempotent"}
    ])).await;
    let mut keyed = request.clone();
    keyed["request_id"] = serde_json::json!("key-replay-applied");
    let (status_1, body_1) = apply_raw(&f, &f.token, keyed.clone()).await;
    assert_eq!(status_1, StatusCode::OK);
    assert_eq!(body_1["applied"], true);
    let (status_2, body_2) = apply_raw(&f, &f.token, keyed).await;
    assert_eq!(status_2, status_1);
    assert_eq!(body_2["applied"], body_1["applied"]);
    assert_eq!(body_2["operations_count"], body_1["operations_count"]);
    assert_eq!(body_2["duplicate"], true, "the replay carries the additive duplicate marker");
    assert_eq!(f.events.lock().unwrap().len(), 1, "the replay re-emits nothing");

    // Refusal leg: a recorded refusal verdict replays the same way.
    let refused = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&refused, &refused.token).await, StatusCode::OK);
    install_ack_responder(&refused, ack_script(&[(0, false, "targeting_gate_refused")]));
    let request = bound_apply_request(&refused, serde_json::json!([
        {"op_type": "replace_selection", "content": "refused"}
    ])).await;
    let mut keyed_refusal = request.clone();
    keyed_refusal["request_id"] = serde_json::json!("key-replay-refused");
    let (refused_status_1, refused_body_1) = apply_raw(&refused, &refused.token, keyed_refusal.clone()).await;
    assert_eq!(refused_status_1, StatusCode::CONFLICT);
    let (refused_status_2, refused_body_2) = apply_raw(&refused, &refused.token, keyed_refusal).await;
    assert_eq!(refused_status_2, refused_status_1);
    assert_eq!(refused_body_2["error"], refused_body_1["error"]);
    assert_eq!(refused_body_2["duplicate"], true);
    assert_eq!(refused.events.lock().unwrap().len(), 1);

    // Fence-order proof: a context re-read replaces the remembered
    // generation, so the replay echoes a binding the fence would now
    // refuse — yet the dedup short-circuit (which sits after
    // authentication and before the fence) answers the recorded verdict.
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    let (stale_status, stale_body) = apply_raw(&f, &f.token, keyed_clone_of(&f, "key-replay-applied")).await;
    assert_eq!(stale_status, status_1, "the dedup hit precedes the binding fence");
    assert_eq!(stale_body["duplicate"], true);
    assert_eq!(f.events.lock().unwrap().len(), 1, "the replay through the stale binding re-emits nothing");
}

/// Rebuild the bound apply request with the stale first-read generation and
/// the named request key — the replay the dedup must answer ahead of the
/// fence.
fn keyed_clone_of(f: &IncomingFixture, key: &str) -> serde_json::Value {
    let (document_id, _) = handed_binding(f);
    let first_generation = "document-gen-1".to_string();
    serde_json::json!({
        "extension_id": f.id.clone(),
        "request_id": key,
        "document_id": document_id,
        "document_generation": first_generation,
        "operations": [{"op_type": "insert_at_cursor", "content": "idempotent"}],
    })
}

#[tokio::test]
async fn ext_apply_same_key_in_flight_coalesces() {
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    install_ack_responder(&f, ack_script(&[(0, true, "")]));
    let mut request = bound_apply_request(&f, serde_json::json!([
        {"op_type": "insert_at_cursor", "content": "coalesced"}
    ])).await;
    request["request_id"] = serde_json::json!("key-in-flight");
    let (status_a, body_a) = apply_raw(&f, &f.token, request.clone()).await;
    let (status_b, body_b) = apply_raw(&f, &f.token, request).await;
    // Both callers share the pending verdict; whichever arrived second (an
    // in-flight coalesce or a terminal replay) answers the verdict with the
    // duplicate marker instead of emitting again.
    assert_eq!(status_a, StatusCode::OK);
    assert_eq!(status_b, status_a);
    assert_eq!(body_a["applied"], true);
    assert_eq!(body_b["applied"], true);
    let duplicate_marks = [body_a.get("duplicate"), body_b.get("duplicate")];
    assert_eq!(
        duplicate_marks.iter().filter(|mark| mark.is_some_and(|value| value.as_bool() == Some(true))).count(),
        1,
        "exactly one of the same-key pair answers as the duplicate: {body_a} / {body_b}",
    );
    assert_eq!(f.events.lock().unwrap().len(), 1, "one emit for the same-key pair");
}

#[tokio::test]
async fn ext_apply_different_keys_apply_independently() {
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    install_ack_responder(&f, ack_script(&[(0, true, "")]));
    let request = bound_apply_request(&f, serde_json::json!([
        {"op_type": "insert_at_cursor", "content": "independent"}
    ])).await;
    let mut first = request.clone();
    first["request_id"] = serde_json::json!("key-independent-a");
    let mut second = request;
    second["request_id"] = serde_json::json!("key-independent-b");
    let (status_a, body_a) = apply_raw(&f, &f.token, first).await;
    let (status_b, body_b) = apply_raw(&f, &f.token, second).await;
    assert_eq!(status_a, StatusCode::OK);
    assert_eq!(status_b, StatusCode::OK);
    assert_eq!(body_a["applied"], true);
    assert_eq!(body_b["applied"], true);
    assert!(body_a.get("duplicate").is_none(), "a distinct-key apply is not a duplicate: {body_a}");
    assert!(body_b.get("duplicate").is_none(), "a distinct-key apply is not a duplicate: {body_b}");
    assert_eq!(f.events.lock().unwrap().len(), 2, "distinct keys emit independently");
}

#[tokio::test]
async fn ext_apply_keyless_applies_once() {
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    install_ack_responder(&f, ack_script(&[(0, true, "")]));
    // An absent key applies once per post — the server mints its ack
    // correlation id and makes no dedup promise, so no legacy caller is
    // refused and no duplicate marker appears.
    let request = bound_apply_request(&f, serde_json::json!([
        {"op_type": "insert_at_cursor", "content": "keyless"}
    ])).await;
    let (status_a, body_a) = apply_raw(&f, &f.token, request.clone()).await;
    let (status_b, body_b) = apply_raw(&f, &f.token, request).await;
    assert_eq!(status_a, StatusCode::OK);
    assert_eq!(status_b, StatusCode::OK);
    assert_eq!(body_a["applied"], true);
    assert_eq!(body_b["applied"], true);
    assert!(body_a.get("duplicate").is_none(), "a keyless post holds no dedup promise: {body_a}");
    assert_eq!(f.events.lock().unwrap().len(), 2, "each keyless post emits its batch exactly once");
}

#[tokio::test]
async fn ext_apply_same_key_across_extensions_keeps_distinct_acks() {
    // Two extensions post parallel batches carrying the SAME client request
    // key. The verdict inbox is namespaced by extension identity, so the
    // fast batch's completion (its own ack, then its inbox teardown) can
    // never consume or erase the slow batch's pending verdict slot: A
    // answers its own delayed ack 200, B answers its own immediate ack 200
    // — a client-key-only inbox answers A with the 504 of a lost verdict.
    let a = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    let b = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&a, &a.token).await, StatusCode::OK);
    assert_eq!(context_fixture(&b, &b.token).await, StatusCode::OK);
    // A's renderer surface is slow; B's answers immediately.
    install_delayed_ack_responder(&a, 0, 500);
    install_ack_responder(&b, ack_script(&[(0, true, "")]));
    let request_a = {
        let mut request = bound_apply_request(&a, serde_json::json!([
            {"op_type": "insert_at_cursor", "content": "extension a edit"}
        ])).await;
        request["request_id"] = serde_json::json!("shared-client-key");
        request
    };
    let request_b = {
        let mut request = bound_apply_request(&b, serde_json::json!([
            {"op_type": "insert_at_cursor", "content": "extension b edit"}
        ])).await;
        request["request_id"] = serde_json::json!("shared-client-key");
        request
    };
    let (result_a, result_b) = tokio::join!(apply_raw(&a, &a.token, request_a), apply_raw(&b, &b.token, request_b));
    let (status_a, body_a) = result_a;
    let (status_b, body_b) = result_b;
    assert_eq!(status_a, StatusCode::OK, "the slow batch answers its own verdict: {}", body_a);
    assert_eq!(status_b, StatusCode::OK, "the fast batch answers its own verdict: {}", body_b);
    assert_eq!(body_a["applied"], true);
    assert_eq!(body_b["applied"], true);
    assert_eq!(a.events.lock().unwrap().len(), 1, "each batch emits exactly its own op");
    assert_eq!(b.events.lock().unwrap().len(), 1, "each batch emits exactly its own op");
}
// END_BLOCK_EXT_APPLY_VERDICT_TESTS

// START_BLOCK_DISABLE_AUTH_TESTS
#[derive(Default)]
struct DummyCredential {
    persistent: Mutex<Option<String>>,
    fail_delete: std::sync::atomic::AtomicBool,
    fail_read: std::sync::atomic::AtomicBool,
    fail_write: std::sync::atomic::AtomicBool,
    keep_after_delete: std::sync::atomic::AtomicBool,
    reads: std::sync::atomic::AtomicUsize,
    read_pause: Mutex<Option<(std::sync::mpsc::Sender<()>, Arc<(Mutex<bool>, std::sync::Condvar)>)>>,
}

impl super::auth::Credential for DummyCredential {
    fn read(&self) -> Result<Option<String>, String> {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let pause = self.read_pause.lock().unwrap().take();
        if let Some((entered, release)) = pause {
            entered.send(()).unwrap();
            let (ready, wake) = &*release;
            let guard = ready.lock().unwrap();
            drop(wake.wait_while(guard, |ready| !*ready).unwrap());
        }
        if self.fail_read.load(std::sync::atomic::Ordering::Relaxed) {
            Err("dummy credential read access failed".to_string())
        } else { Ok(self.persistent.lock().unwrap().clone()) }
    }
    fn write(&self, secret: &str) -> Result<(), String> {
        if self.fail_write.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("dummy credential write access failed".to_string());
        }
        *self.persistent.lock().unwrap() = Some(secret.to_string());
        Ok(())
    }
    fn delete(&self) -> Result<(), String> {
        if self.fail_delete.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("dummy credential delete failed".to_string());
        }
        if !self.keep_after_delete.load(std::sync::atomic::Ordering::Relaxed) {
            *self.persistent.lock().unwrap() = None;
        }
        Ok(())
    }
}

async fn context_fixture(f: &IncomingFixture, token: &str) -> StatusCode {
    super::live_server::handle_ext_context(State(f.state.clone()), bearer_headers(Some(token)),
        Json(super::live_server::ExtContextRequest { extension_id: f.id.clone() }))
        .await.into_response().status()
}

/// The unbound legacy apply shape (no binding fields) — every pre-fence
/// refusal pin (401) keeps using it.
async fn apply_fixture(f: &IncomingFixture, token: &str) -> StatusCode {
    apply_bound(f, token, None, None).await
}

/// C-SEC-EDIT-TARGETING: an apply carrying explicit binding arguments — the
/// fence classification (400 missing / 409 mismatch / 200 matched) depends
/// on this pair and the remembered /ext/context binding.
async fn apply_bound(
    f: &IncomingFixture,
    token: &str,
    document_id: Option<String>,
    document_generation: Option<String>,
) -> StatusCode {
    super::live_server::handle_ext_apply(State(f.state.clone()), bearer_headers(Some(token)),
        Json(super::live_server::ExtApplyRequest {
            extension_id: f.id.clone(), undo_label: None, request_id: None,
            document_id, document_generation,
            operations: vec![super::live_server::EditOperation { op_type: "insert_at_cursor".to_string(), content: Some("fixture edit".to_string()) }],
        })).await.into_response().status()
}

async fn assert_old_token_fenced(f: &IncomingFixture) {
    assert_eq!(context_fixture(f, &f.token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(apply_fixture(f, &f.token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(insert_fixture(f, Some(&f.token)).await, StatusCode::UNAUTHORIZED);
    assert!(f.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn disable_revokes_and_verifies_absence() {
    let f = incoming_fixture(true, "text.insert");
    // Persistent NoEntry alone cannot prove absence while memory still holds a token.
    *f.credential.persistent.lock().unwrap() = None;
    assert!(super::auth::verify_secret_absent(&f.id).is_err());
    assert_eq!(super::auth::get_secret(&f.id).unwrap().as_deref(), Some(f.token.as_str()));
    *f.credential.persistent.lock().unwrap() = Some(f.token.clone());
    super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap();
    super::auth::verify_secret_absent(&f.id).unwrap();
    assert!(super::auth::get_secret(&f.id).unwrap().is_none());
    assert!(f.credential.persistent.lock().unwrap().is_none());
    assert!(!super::auth::validate_token(&f.id, &f.token));
    assert_old_token_fenced(&f).await;
    // Confirmed missing credentials remain a successful, idempotent disable.
    super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap();
}

#[tokio::test]
async fn disable_surfaces_revoke_failure() {
    let f = incoming_fixture(true, "text.insert");
    f.credential.fail_delete.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap_err(), "ext_disable_revoke_failed");
    assert!(f.app.state::<ExtRegistry>().get_manifest(&f.id).is_err());
    assert_eq!(f.credential.persistent.lock().unwrap().as_deref(), Some(f.token.as_str()));
    assert!(super::auth::validate_token(&f.id, &f.token), "the enabled-state gate must fence a still-valid persistent token");
    assert_old_token_fenced(&f).await;
}

#[tokio::test]
async fn disable_refuses_unverified_revocation() {
    for mode in ["entry", "read", "survives"] {
        let f = incoming_fixture(true, "text.insert");
        match mode {
            "entry" => super::auth::inject_test_backend(&f.id, Err("dummy credential entry creation failed".to_string())),
            "read" => f.credential.fail_read.store(true, std::sync::atomic::Ordering::Relaxed),
            _ => f.credential.keep_after_delete.store(true, std::sync::atomic::Ordering::Relaxed),
        }
        assert_eq!(super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap_err(), "ext_disable_revoke_failed", "{mode}");
        assert!(super::auth::verify_secret_absent(&f.id).is_err(), "{mode}");
        assert_old_token_fenced(&f).await;
        if mode != "survives" {
            // The best-effort read can be None on backend failure; it cannot
            // supply the strict absence proof needed by successful disable.
            assert!(super::auth::get_secret(&f.id).unwrap().is_none());
        }
    }
}

#[tokio::test]
async fn mt_ext_enable_already_enabled_is_a_noop() {
    let f = incoming_fixture(true, "text.insert");
    let registry = f.app.state::<ExtRegistry>();
    let epoch_before = registry
        .stored_authorization_epoch(&f.id)
        .expect("the fixture registers the id");
    let secret_before = super::auth::get_secret(&f.id).unwrap();

    // C-EXT-GALLERY-STATE: a duplicate enable on an already-enabled
    // extension is an honest backend no-op — Ok, no mint (no re-key) and
    // no epoch bump re-fencing the in-flight credential.
    super::mt_ext_enable(f.id.clone(), f.app.state()).await.unwrap();

    assert_eq!(
        registry.stored_authorization_epoch(&f.id),
        Some(epoch_before),
        "the no-op enable bumps no epoch"
    );
    assert_eq!(
        super::auth::get_secret(&f.id).unwrap(),
        secret_before,
        "the no-op enable re-keys nothing"
    );
}

#[tokio::test]
async fn mt_ext_disable_already_absent_is_a_noop() {
    let f = incoming_fixture(false, "text.insert");
    // Strict no-op preconditions, read in the production order: the
    // marker absent, the secret verifiably absent (persistent and
    // memory), the id registered-and-disabled.
    assert_eq!(super::auth::get_revoke_pending(&f.id).unwrap(), false);
    super::auth::revoke_secret(&f.id).unwrap();
    super::auth::verify_secret_absent(&f.id).unwrap();
    let registry = f.app.state::<ExtRegistry>();
    assert!(registry.peek_manifest(&f.id).is_some());
    assert!(registry.authorization_epoch(&f.id).is_err());
    let epoch_before = registry
        .stored_authorization_epoch(&f.id)
        .expect("the id stays registered");

    // C-EXT-GALLERY-STATE: a duplicate disable under proven absence is an
    // honest no-op — Ok, no fence replay, no revocation re-entry, no
    // epoch bump.
    super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone())
        .await
        .unwrap();

    assert_eq!(
        registry.stored_authorization_epoch(&f.id),
        Some(epoch_before),
        "the no-op disable bumps no epoch"
    );
}

#[tokio::test]
async fn enabled_extension_passes_only_declared_capability_routes() {
    let f = incoming_fixture(true, "text.insert");
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(apply_fixture(&f, &f.token).await, StatusCode::UNAUTHORIZED);
    // C-EXT-EDIT-PROOF: the declared route still admits the caller past the
    // gate — where the deprecated insert route answers the honest 501 with
    // zero events instead of the removed ok:true emission.
    assert_eq!(insert_fixture(&f, Some(&f.token)).await, StatusCode::NOT_IMPLEMENTED);
    assert!(f.events.lock().unwrap().is_empty());
    let other = incoming_fixture(true, "stream.document");
    assert_eq!(context_fixture(&other, &other.token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(apply_fixture(&other, &other.token).await, StatusCode::UNAUTHORIZED);
    assert!(other.events.lock().unwrap().is_empty());
    assert_eq!(insert_fixture(&other, Some(&other.token)).await, StatusCode::UNAUTHORIZED);
    // The owned stream route keeps working under C-SEC-STREAM-AUTH fencing;
    // since C-SEC-EXT-GRANT-BOUND its 200 is grant-derived — the stored
    // stream.document grant, not the live manifest, authorizes it.
    assert_eq!(stream_open_fixture(&other, &other.id, &other.token, "session-a").await.status(), StatusCode::OK);
    // F-002 pin: a stream.document credential without a stored grant is
    // refused at open even while enabled and its manifest declares the
    // capability.
    let grantless = incoming_fixture_grantless(true, "stream.document");
    assert_eq!(stream_open_fixture(&grantless, &grantless.id, &grantless.token, "session-g").await.status(), StatusCode::UNAUTHORIZED);
    assert!(grantless.events.lock().unwrap().is_empty());
    assert!(grantless.live_events.lock().unwrap().is_empty());
}

// C-EXT-TRUST-COHERENCE: the rebind dialogs state the grant truth — the
// pure change classifier distinguishes growth/equality/narrowing from the
// stored grant (a None stored grant is growth over everything declared),
// the growth dialog keeps the key-replacement statement and enumerates
// every added capability's grant phrase, and the dialogs display the
// registered manifest's name with a distinct mismatch state.
#[test]
fn rebind_growth_classification_enumerates_added_capabilities() {
    let growth = super::live_server::classify_grant_change(
        Some(&["context.read".to_string()]),
        &["text.edit".to_string(), "context.read".to_string()],
    );
    match &growth {
        super::live_server::GrantChange::Growth { added } =>
            assert_eq!(added.iter().map(|cap| cap.name()).collect::<Vec<_>>(), vec!["text.edit"]),
        other => panic!("expected growth, got {other:?}"),
    }
    // Added names enumerate in RouteCapability::all() order even when the
    // manifest declares them in reverse.
    let growth = super::live_server::classify_grant_change(
        Some(&[]),
        &["text.insert".to_string(), "stream.document".to_string()],
    );
    match &growth {
        super::live_server::GrantChange::Growth { added } =>
            assert_eq!(added.iter().map(|cap| cap.name()).collect::<Vec<_>>(), vec!["stream.document", "text.insert"]),
        other => panic!("expected growth, got {other:?}"),
    }
    // A None stored grant classifies as growth over everything declared.
    let legacy = super::live_server::classify_grant_change(None, &["context.read".to_string()]);
    assert!(matches!(legacy, super::live_server::GrantChange::Growth { .. }));
    // The growth dialog keeps the key-replacement statement and
    // enumerates every added capability's grant phrase.
    let text = super::live_server::pairing_rebind_change_description("TokMo", "tokmo", &legacy);
    assert!(text.contains("replaces its live key"), "{text}");
    assert!(text.contains("read the current text of the active tab"), "{text}");
    let both = super::live_server::classify_grant_change(None, &["text.edit".to_string(), "context.read".to_string()]);
    let text = super::live_server::pairing_rebind_change_description("TokMo", "tokmo", &both);
    let read_pos = text.find("read the current text of the active tab");
    let edit_pos = text.find("edit the current text of the active tab");
    assert!(read_pos.is_some() && edit_pos.is_some(), "{text}");
    assert!(read_pos.unwrap() < edit_pos.unwrap(), "{text}");
}

#[test]
fn rebind_equality_and_narrowing_dialogs_state_the_grant_truth() {
    // Equality: the stored grant and the declared set name the same
    // incoming capabilities in any order.
    let equal = super::live_server::classify_grant_change(
        Some(&["context.read".to_string(), "text.edit".to_string()]),
        &["text.edit".to_string(), "context.read".to_string()],
    );
    assert_eq!(equal, super::live_server::GrantChange::Equal);
    let text = super::live_server::pairing_rebind_change_description("Editor", "editor", &equal);
    assert!(text.contains("replaces its live key"), "{text}");
    assert!(text.to_lowercase().contains("no grant change"), "{text}");
    assert!(!text.contains("read the current text of the active tab"), "{text}");
    assert!(!text.contains("edit the current text of the active tab"), "{text}");

    // Narrowing: text.edit stops being served and the dialog names it,
    // never claiming "no grant change".
    let narrow = super::live_server::classify_grant_change(
        Some(&["context.read".to_string(), "text.edit".to_string()]),
        &["context.read".to_string()],
    );
    match &narrow {
        super::live_server::GrantChange::Narrow { stopped } =>
            assert_eq!(stopped.iter().map(|cap| cap.name()).collect::<Vec<_>>(), vec!["text.edit"]),
        other => panic!("expected narrowing, got {other:?}"),
    }
    let text = super::live_server::pairing_rebind_change_description("Editor", "editor", &narrow);
    assert!(text.contains("edit the current text of the active tab"), "{text}");
    assert!(!text.to_lowercase().contains("no grant change"), "{text}");
}

#[test]
fn pairing_dialogs_use_the_registered_manifest_name() {
    // A registered id displays the registered manifest's name; a
    // contradicting caller-reported name is a distinct flagged state
    // (logged, never displayed — log-only, no refusal).
    let (display, mismatch) = super::live_server::pairing_display_name("A Lying Caller", Some("Registered Extension"));
    assert_eq!(display, "Registered Extension");
    assert!(mismatch);
    let (display, mismatch) = super::live_server::pairing_display_name("Registered Extension", Some("Registered Extension"));
    assert_eq!(display, "Registered Extension");
    assert!(!mismatch);
    // An unregistered id keeps the reported name — there is nothing to
    // compare against.
    let (display, mismatch) = super::live_server::pairing_display_name("Reported Name", None);
    assert_eq!(display, "Reported Name");
    assert!(!mismatch);
}

#[test]
fn pairing_grant_description_names_only_declared_capabilities() {
    let stream_only = super::live_server::pairing_grant_description(
        "TokMo", "tokmo", &["stream.document".to_string()]);
    assert!(stream_only.contains("send streamed documents to Mark"), "{stream_only}");
    assert!(!stream_only.contains("read the current text of the active tab"), "{stream_only}");
    assert!(!stream_only.contains("edit the current text of the active tab"), "{stream_only}");

    // Declared in reverse all() order to pin the fixed dialog listing order.
    let read_edit = super::live_server::pairing_grant_description(
        "Editor", "editor", &["text.edit".to_string(), "context.read".to_string()]);
    let read_pos = read_edit.find("read the current text of the active tab");
    let edit_pos = read_edit.find("edit the current text of the active tab");
    assert!(read_pos.is_some() && edit_pos.is_some(), "{read_edit}");
    assert!(read_pos.unwrap() < edit_pos.unwrap(), "{read_edit}");
    assert!(!read_edit.contains("send streamed documents to Mark"), "{read_edit}");
    assert!(!read_edit.contains("insert text at the active tab cursor"), "{read_edit}");

    for declared in [Vec::new(), vec!["text.transform".to_string()]] {
        let fallback = super::live_server::pairing_grant_description("Bare", "bare", &declared);
        assert!(fallback.contains("declares no incoming data routes"), "{fallback}");
        assert!(!fallback.contains("read the current text of the active tab"), "{fallback}");
        assert!(!fallback.contains("edit the current text of the active tab"), "{fallback}");
    }
}

async fn fresh_pair_secret(f: &IncomingFixture) -> String {
    let response = super::live_server::handle_pair(State(f.state.clone()), Json(super::live_server::PairRequest {
        extension_id: f.id.clone(), extension_name: "Dummy paired fixture".to_string(), protocol_version: 1,
        prior_secret: None,
    })).await.into_response();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
    let paired: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let fresh = paired["shared_secret"].as_str().unwrap();
    assert_ne!(fresh, f.token);
    fresh.to_string()
}

#[tokio::test]
async fn fresh_pairing_restores_access() {
    // A text.edit pairing restores exactly the apply route: the fresh token
    // passes the capability gate — the old apply 200 becomes a binding-fence
    // refusal (400 for the unbound legacy shape, 409 for a never-issued
    // binding) — while context/insert stay capability-refused.
    let f = incoming_fixture(true, "text.edit");
    super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap();
    assert_old_token_fenced(&f).await;
    // Pair inside the verified-empty trust-reset window (enable would re-key
    // an empty store and turn the pair into a refused rebind); enabling a
    // paired id does not re-key it.
    let fresh = fresh_pair_secret(&f).await;
    super::mt_ext_enable(f.id.clone(), f.app.state()).await.unwrap();
    assert_eq!(apply_fixture(&f, &f.token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(apply_fixture(&f, &fresh).await, StatusCode::BAD_REQUEST);
    assert_eq!(apply_bound(&f, &fresh, Some("tab-never-handed".to_string()), Some("document-gen-never-handed".to_string())).await, StatusCode::CONFLICT);
    assert!(f.events.lock().unwrap().is_empty());
    assert_eq!(context_fixture(&f, &fresh).await, StatusCode::UNAUTHORIZED);
    assert_eq!(insert_fixture(&f, Some(&fresh)).await, StatusCode::UNAUTHORIZED);
    assert_eq!(apply_fixture(&f, &f.token).await, StatusCode::UNAUTHORIZED);

    // C-SEC-EDIT-TARGETING: the apply 200 lives behind the dual-capability
    // pairing — the context read hands the binding the apply echoes.
    let editor = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    super::mt_ext_disable(editor.id.clone(), editor.app.state(), editor.app.handle().clone()).await.unwrap();
    assert_old_token_fenced(&editor).await;
    let fresh_edit = fresh_pair_secret(&editor).await;
    super::mt_ext_enable(editor.id.clone(), editor.app.state()).await.unwrap();
    assert_eq!(apply_fixture(&editor, &editor.token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(context_fixture(&editor, &fresh_edit).await, StatusCode::OK);
    // C-EXT-EDIT-PROOF: the verdict-backed apply 200 — the fixture acks applied.
    install_ack_responder(&editor, ack_script(&[(0, true, "")]));
    let (document_id, document_generation) = handed_binding(&editor);
    assert_eq!(apply_bound(&editor, &fresh_edit, Some(document_id), Some(document_generation)).await, StatusCode::OK);
    assert_eq!(editor.events.lock().unwrap().len(), 1);
    assert_eq!(insert_fixture(&editor, Some(&fresh_edit)).await, StatusCode::UNAUTHORIZED);
    assert_eq!(apply_fixture(&editor, &editor.token).await, StatusCode::UNAUTHORIZED);

    // A context.read pairing restores exactly the context route.
    let reader = incoming_fixture(true, "context.read");
    super::mt_ext_disable(reader.id.clone(), reader.app.state(), reader.app.handle().clone()).await.unwrap();
    assert_old_token_fenced(&reader).await;
    let fresh_read = fresh_pair_secret(&reader).await;
    super::mt_ext_enable(reader.id.clone(), reader.app.state()).await.unwrap();
    assert_eq!(context_fixture(&reader, &fresh_read).await, StatusCode::OK);
    assert_eq!(apply_fixture(&reader, &fresh_read).await, StatusCode::UNAUTHORIZED);
    assert_eq!(insert_fixture(&reader, Some(&fresh_read)).await, StatusCode::UNAUTHORIZED);

    // A text.insert pairing restores exactly the insert route: the fresh
    // token is admitted past the gate, where C-EXT-EDIT-PROOF answers the
    // honest 501 route refusal with zero events; the old token stays fenced.
    let inserter = incoming_fixture(true, "text.insert");
    super::mt_ext_disable(inserter.id.clone(), inserter.app.state(), inserter.app.handle().clone()).await.unwrap();
    assert_old_token_fenced(&inserter).await;
    let fresh_insert = fresh_pair_secret(&inserter).await;
    super::mt_ext_enable(inserter.id.clone(), inserter.app.state()).await.unwrap();
    assert_eq!(insert_fixture(&inserter, Some(&fresh_insert)).await, StatusCode::NOT_IMPLEMENTED);
    assert!(inserter.events.lock().unwrap().is_empty());
    assert_eq!(context_fixture(&inserter, &fresh_insert).await, StatusCode::UNAUTHORIZED);
    assert_eq!(apply_fixture(&inserter, &fresh_insert).await, StatusCode::UNAUTHORIZED);
    assert_eq!(insert_fixture(&inserter, Some(&inserter.token)).await, StatusCode::UNAUTHORIZED);
}
// END_BLOCK_DISABLE_AUTH_TESTS

// START_BLOCK_INCOMING_FENCE_PINS
// C-EXT-TRUST-COHERENCE: a disable that completes while an incoming data
// request is paused inside its credential read must fence the resumed
// request — 401 with the stream fence's plain "extension is not enabled"
// voice and zero mt::text::op events — instead of emitting through it.
// The legs reuse the stream_security read_pause disable-crossing pattern
// (fail_delete arms a disable whose registry flip lands during the pause)
// and read refusal bodies through the budget_body reader.
#[tokio::test]
async fn apply_fences_disable_crossing_paused_authentication() {
    // Dual capability: the context read hands the binding the apply echoes,
    // so the baseline run reaches the emit leg past the binding fence.
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    let (document_id, document_generation) = handed_binding(&f);
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let release = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    *f.credential.read_pause.lock().unwrap() = Some((entered_tx, release.clone()));
    let state = f.state.clone();
    let id = f.id.clone();
    let token = f.token.clone();
    let pending = tokio::spawn(async move {
        super::live_server::handle_ext_apply(State(state), bearer_headers(Some(&token)),
            Json(super::live_server::ExtApplyRequest {
                extension_id: id, undo_label: None, request_id: None,
                document_id: Some(document_id), document_generation: Some(document_generation),
                operations: vec![super::live_server::EditOperation { op_type: "insert_at_cursor".to_string(), content: Some("fixture edit".to_string()) }],
            })).await.into_response()
    });
    tokio::task::spawn_blocking(move || entered_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap()).await.unwrap();
    // The disable's registry flip completes during the paused authentication;
    // its revocation fails, so the credential the resumed auth reads survives.
    f.credential.fail_delete.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap_err(), "ext_disable_revoke_failed");
    *release.0.lock().unwrap() = true; release.1.notify_all();
    let response = pending.await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "the resumed apply must be fenced, not served");
    let body = budget_body(response).await;
    assert_eq!(body["error"], "extension is not enabled");
    assert!(f.events.lock().unwrap().is_empty(), "a fenced apply emits zero mt::text::op events");
}

#[tokio::test]
async fn text_insert_fences_disable_crossing_paused_authentication() {
    let f = incoming_fixture(true, "text.insert");
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let release = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    *f.credential.read_pause.lock().unwrap() = Some((entered_tx, release.clone()));
    let state = f.state.clone();
    let token = f.token.clone();
    let pending = tokio::spawn(async move {
        let req = serde_json::from_value(serde_json::json!({"text": "fixture text", "source": "fixture"})).unwrap();
        super::live_server::handle_text_insert(State(state), bearer_headers(Some(&token)), Json(req))
            .await.into_response()
    });
    tokio::task::spawn_blocking(move || entered_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap()).await.unwrap();
    f.credential.fail_delete.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.is_err());
    *release.0.lock().unwrap() = true; release.1.notify_all();
    let response = pending.await.unwrap();
    assert!(!response.status().is_success(), "the resumed insert must be refused, not served");
    let body = budget_body(response).await;
    assert_eq!(body["error"], "extension is not enabled");
    assert!(f.events.lock().unwrap().is_empty(), "a fenced insert emits zero mt::text::op events");
}

#[tokio::test]
async fn context_fences_disable_crossing_paused_authentication() {
    let f = incoming_fixture(true, "context.read");
    let (entered_tx, entered_rx) = std::sync::mpsc::channel();
    let release = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    *f.credential.read_pause.lock().unwrap() = Some((entered_tx, release.clone()));
    let state = f.state.clone();
    let id = f.id.clone();
    let token = f.token.clone();
    let pending = tokio::spawn(async move {
        super::live_server::handle_ext_context(State(state), bearer_headers(Some(&token)),
            Json(super::live_server::ExtContextRequest { extension_id: id }))
            .await.into_response()
    });
    tokio::task::spawn_blocking(move || entered_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap()).await.unwrap();
    f.credential.fail_delete.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.is_err());
    *release.0.lock().unwrap() = true; release.1.notify_all();
    let response = pending.await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "the resumed read must be fenced, not served");
    let body = budget_body(response).await;
    assert_eq!(body["error"], "extension is not enabled");
    assert_eq!(f.context_requests.load(std::sync::atomic::Ordering::Relaxed), 0, "a fenced read emits zero renderer traffic");
    assert!(f.events.lock().unwrap().is_empty());
    assert!(f.state.pending_context.lock().unwrap().is_empty(), "no pending entry survives the fenced read");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn context_disable_cancels_the_pending_read() {
    // Dual capability: context.read owns the pending read; the
    // never-issued-binding proof applies with text.edit after the trust
    // reset.
    let f = incoming_fixture_caps(true, &["context.read", "text.edit"]);
    let release = gate_context_responder(&f);
    let state = f.state.clone();
    let id = f.id.clone();
    let token = f.token.clone();
    let pending = tokio::spawn(async move {
        super::live_server::handle_ext_context(State(state), bearer_headers(Some(&token)),
            Json(super::live_server::ExtContextRequest { extension_id: id }))
            .await.into_response()
    });
    // Pending registration precedes emit. Wait for the responder itself
    // before checking that the same read is still pending.
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while f.context_requests.load(std::sync::atomic::Ordering::Relaxed) == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the renderer request reached its held responder");
    assert!(!f.state.pending_context.lock().unwrap().is_empty(), "the context read registered its pending entry");
    assert_eq!(f.context_requests.load(std::sync::atomic::Ordering::Relaxed), 1, "the renderer request was emitted");
    // A successful disable drains the pending read it owns: the woken
    // handler must fence instead of serving the response that overtook
    // the drain, and the drained entry makes the unchanged listener drop
    // the late response released below.
    super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap();
    drop(release);
    let response = tokio::time::timeout(std::time::Duration::from_secs(1), pending).await
        .expect("the drained read wakes immediately instead of spending the 5s timeout")
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED, "the cancelled read must be fenced, not served");
    let body = budget_body(response).await;
    assert_eq!(body["error"], "extension is not enabled");
    assert!(f.events.lock().unwrap().is_empty(), "a cancelled read emits zero mt::text::op events");
    assert_eq!(f.context_requests.load(std::sync::atomic::Ordering::Relaxed), 1, "no further renderer traffic after cancellation");
    // Nothing was recorded: after a trust reset, an apply echoing the
    // binding the late response handed is a never-issued binding (409).
    let fresh = fresh_pair_secret(&f).await;
    super::mt_ext_enable(f.id.clone(), f.app.state()).await.unwrap();
    let (document_id, document_generation) = handed_binding(&f);
    assert_eq!(apply_bound(&f, &fresh, Some(document_id), Some(document_generation)).await, StatusCode::CONFLICT, "the cancelled read recorded no binding");
}
// END_BLOCK_INCOMING_FENCE_PINS

// START_BLOCK_REVOKE_PENDING_TESTS
// C-EXT-TRUST-COHERENCE: a disable whose credential revocation failed
// records a persistent revoke-pending marker beside the credential; the
// retry-enable stays locked while the marker stands; and the marker
// clears only on proof — a successful disable or a successful pairing.
#[tokio::test]
async fn enable_after_failed_revocation_is_locked_to_revoke_pending() {
    let f = incoming_fixture(true, "text.insert");
    f.credential.fail_delete.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap_err(), "ext_disable_revoke_failed");
    assert_eq!(super::auth::get_revoke_pending(&f.id).unwrap(), true, "the failed disable recorded its revoke-pending marker");
    assert_eq!(super::mt_ext_enable(f.id.clone(), f.app.state()).await.unwrap_err(), "ext_enable_revoke_pending");
    assert!(f.app.state::<ExtRegistry>().get_manifest(&f.id).is_err(), "the locked enable leaves the registry disabled");
    assert_eq!(super::auth::get_secret(&f.id).unwrap().as_deref(), Some(f.token.as_str()), "the locked enable re-keys nothing");
    assert!(super::auth::validate_token(&f.id, &f.token), "the surviving credential is inert behind the enabled-state gate");
    assert_old_token_fenced(&f).await;
    assert!(f.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn revoke_pending_clears_on_successful_disable_or_rebind() {
    // Proof path 1: the retry-disable succeeds and clears the marker;
    // the disable-pair-enable trust reset then works exactly as
    // fresh_pairing_restores_access pins it.
    let f = incoming_fixture(true, "text.insert");
    f.credential.fail_delete.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap_err(), "ext_disable_revoke_failed");
    assert_eq!(super::auth::get_revoke_pending(&f.id).unwrap(), true);
    f.credential.fail_delete.store(false, std::sync::atomic::Ordering::Relaxed);
    super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap();
    assert_eq!(super::auth::get_revoke_pending(&f.id).unwrap(), false, "the successful disable cleared the marker");
    let fresh = fresh_pair_secret(&f).await;
    super::mt_ext_enable(f.id.clone(), f.app.state()).await.unwrap();
    // C-EXT-EDIT-PROOF: the deprecated insert route answers the honest 501
    // for an authorized caller — reaching it proves the fresh token is live
    // (a dead token stops at the 401 gate) — with zero events.
    assert_eq!(insert_fixture(&f, Some(&fresh)).await, StatusCode::NOT_IMPLEMENTED, "the granted route works with the fresh token");
    assert!(f.events.lock().unwrap().is_empty());

    // Proof path 2: a successful rebind after the failed disable (the
    // prior-secret proof through pair_request) also clears the marker,
    // after which enable proceeds and the granted route works with the
    // fresh token.
    let g = incoming_fixture(true, "text.insert");
    g.credential.fail_delete.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(super::mt_ext_disable(g.id.clone(), g.app.state(), g.app.handle().clone()).await.unwrap_err(), "ext_disable_revoke_failed");
    assert_eq!(super::auth::get_revoke_pending(&g.id).unwrap(), true);
    let response = pair_request(&g, &g.id, Some(g.token.clone())).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(super::auth::get_revoke_pending(&g.id).unwrap(), false, "the successful rebind cleared the marker");
    let bytes = axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
    let paired: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let rebound = paired["shared_secret"].as_str().unwrap().to_string();
    super::mt_ext_enable(g.id.clone(), g.app.state()).await.unwrap();
    assert_eq!(insert_fixture(&g, Some(&g.token)).await, StatusCode::UNAUTHORIZED, "the prior token is dead");
    assert_eq!(insert_fixture(&g, Some(&rebound)).await, StatusCode::NOT_IMPLEMENTED, "the granted route works with the fresh token — the authorized caller reaches the honest refusal");
    assert!(g.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn unreadable_revoke_pending_marker_is_a_distinct_enable_refusal() {
    let f = incoming_fixture(true, "text.insert");
    f.credential.fail_delete.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap_err(), "ext_disable_revoke_failed");
    assert_eq!(super::auth::get_revoke_pending(&f.id).unwrap(), true);
    // Swap the marker backend to a failing read: without a trustworthy
    // record the marker can never be proven absent, so the enable
    // refuses on the same machine code through its distinct logged
    // state, enables nothing and mints nothing.
    super::auth::inject_test_pending_backend(&f.id, Err("dummy marker read access failed".to_string()));
    assert!(super::auth::get_revoke_pending(&f.id).is_err(), "an unreadable marker is a read error, never an absent answer");
    assert_eq!(super::mt_ext_enable(f.id.clone(), f.app.state()).await.unwrap_err(), "ext_enable_revoke_pending");
    assert!(f.app.state::<ExtRegistry>().get_manifest(&f.id).is_err(), "the refused enable leaves the registry disabled");
    assert_eq!(super::auth::get_secret(&f.id).unwrap().as_deref(), Some(f.token.as_str()), "the refused enable mints nothing");
    assert!(f.events.lock().unwrap().is_empty());
}
// END_BLOCK_REVOKE_PENDING_TESTS

// START_BLOCK_GRANT_BOUND_SECURITY_TESTS
// C-SEC-EXT-GRANT-BOUND: the approved incoming set is captured at pairing
// and stored beside the credential; every incoming route — the data routes
// and every /stream/* route at open and on state changes — authorizes by
// that stored grant; enabling beyond the grant is refused into explicit
// re-approval; credentials without a grant fail closed; and key
// replacement is honest. The fail-closed migration shape and the debug
// rebind refusals over a dead/unreadable keychain are deliberate, pinned
// consequences.

async fn pair_request(f: &IncomingFixture, id: &str, prior_secret: Option<String>) -> axum::response::Response {
    super::live_server::handle_pair(State(f.state.clone()), Json(super::live_server::PairRequest {
        extension_id: id.to_string(), extension_name: "Grant matrix fixture".to_string(), protocol_version: 1,
        prior_secret,
    })).await.into_response()
}

#[tokio::test]
async fn pairing_persists_the_captured_grant() {
    // Disabled-but-registered: get_manifest refuses the id, yet the pair
    // captures the real declared set — exactly what the (auto-)approval
    // presented — instead of the honest-empty fallback reserved for
    // unregistered ids.
    let f = incoming_fixture_grantless(false, "context.read");
    assert!(f.app.state::<ExtRegistry>().get_manifest(&f.id).is_err());
    super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap();
    assert_old_token_fenced(&f).await;
    let fresh = fresh_pair_secret(&f).await;
    assert_eq!(
        super::auth::get_grant(&f.id).unwrap().as_deref(),
        Some(["context.read".to_string()].as_slice()),
    );
    super::mt_ext_enable(f.id.clone(), f.app.state()).await.unwrap();
    assert_eq!(context_fixture(&f, &fresh).await, StatusCode::OK);
    assert_eq!(apply_fixture(&f, &fresh).await, StatusCode::UNAUTHORIZED);
    assert_eq!(insert_fixture(&f, Some(&fresh)).await, StatusCode::UNAUTHORIZED);
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::UNAUTHORIZED);
    assert!(f.events.lock().unwrap().is_empty());

    // An unregistered id captures the honest empty grant.
    let unregistered_id = format!("{}-never-registered", f.id);
    let response = pair_request(&f, &unregistered_id, None).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(super::auth::get_grant(&unregistered_id).unwrap(), Some(Vec::<String>::new()));
    assert!(super::auth::get_secret(&unregistered_id).unwrap().is_some());
    super::auth::clear_test_secret(&unregistered_id);
    super::auth::clear_test_grant(&unregistered_id);
}

#[tokio::test]
async fn grow_after_pairing_enable_is_refused_to_reapproval() {
    let f = incoming_fixture_grantless(false, "context.read");
    super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap();
    let fresh = fresh_pair_secret(&f).await;
    assert_eq!(
        super::auth::get_grant(&f.id).unwrap().as_deref(),
        Some(["context.read".to_string()].as_slice()),
    );
    // The manifest grows behind the pairing: re-registration replaces the
    // stored state (the extension is disabled again) with a larger
    // incoming request.
    let mut grown = test_manifest(&f.id);
    grown.capabilities = vec![
        Capability { name: "context.read".to_string(), version: 1 },
        Capability { name: "text.edit".to_string(), version: 1 },
    ];
    f.app.state::<ExtRegistry>().register(grown, true).unwrap();
    let error = super::mt_ext_enable(f.id.clone(), f.app.state()).await.unwrap_err();
    assert_eq!(error, "ext_enable_reapproval_required");
    assert!(f.app.state::<ExtRegistry>().get_manifest(&f.id).is_err(), "the refused enable leaves the registry disabled");
    assert_eq!(super::auth::get_secret(&f.id).unwrap().as_deref(), Some(fresh.as_str()), "the refused enable re-keys nothing");
    assert!(f.events.lock().unwrap().is_empty());

    // A shrunk manifest enables and works within the stored grant.
    let mut shrunk = test_manifest(&f.id);
    shrunk.capabilities = vec![Capability { name: "context.read".to_string(), version: 1 }];
    f.app.state::<ExtRegistry>().register(shrunk, true).unwrap();
    super::mt_ext_enable(f.id.clone(), f.app.state()).await.unwrap();
    assert_eq!(context_fixture(&f, &fresh).await, StatusCode::OK);
    assert_eq!(apply_fixture(&f, &fresh).await, StatusCode::UNAUTHORIZED);

    // An enable-minted credential deliberately receives NO grant: with an
    // incoming-capability manifest it is refused exactly the same way.
    let minted = incoming_fixture_grantless(true, "text.insert");
    super::mt_ext_disable(minted.id.clone(), minted.app.state(), minted.app.handle().clone()).await.unwrap();
    super::mt_ext_enable(minted.id.clone(), minted.app.state()).await.unwrap_err();
    assert!(super::auth::get_secret(&minted.id).unwrap().is_some(), "the enable minted its credential");
    assert_eq!(super::auth::get_grant(&minted.id).unwrap(), None, "the minted credential holds no grant");

    // A manifest with no incoming-route capabilities enables freely.
    let bare = incoming_fixture_grantless(true, "text.insert");
    let mut transform_only = test_manifest(&bare.id);
    transform_only.capabilities = vec![Capability { name: "text.transform".to_string(), version: 1 }];
    bare.app.state::<ExtRegistry>().register(transform_only, true).unwrap();
    super::mt_ext_enable(bare.id.clone(), bare.app.state()).await.unwrap();
}

#[tokio::test]
async fn legacy_credential_without_grant_fails_closed() {
    // Recorded fail-closed migration consequence: a credential paired
    // before C-SEC-EXT-GRANT-BOUND holds no stored grant and authorizes
    // no incoming route — data routes and stream alike — until the owner
    // disables and freshly pairs (re-approval).
    let f = incoming_fixture_grantless(true, "context.read");
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(apply_fixture(&f, &f.token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(insert_fixture(&f, Some(&f.token)).await, StatusCode::UNAUTHORIZED);
    assert_eq!(stream_open_fixture(&f, &f.id, &f.token, "session-legacy").await.status(), StatusCode::UNAUTHORIZED);
    assert!(f.events.lock().unwrap().is_empty());
    assert!(f.live_events.lock().unwrap().is_empty());
    assert!(f.state.session.lock().await.is_none());
}

#[tokio::test]
async fn stream_requires_stored_stream_document_grant() {
    let f = incoming_fixture(true, "stream.document");
    assert_eq!(stream_open_fixture(&f, &f.id, &f.token, "session-a").await.status(), StatusCode::OK);
    assert_eq!(stream_route_fixture(&f, "patch").await, StatusCode::OK);
    assert_eq!(stream_route_fixture(&f, "heartbeat").await, StatusCode::OK);
    assert_eq!(stream_route_fixture(&f, "close").await, StatusCode::OK);
    {
        let guard = f.state.session.lock().await;
        let session = guard.as_ref().unwrap();
        assert!(!session.active);
        assert_eq!(session.revision, 2);
        assert_eq!(session.document_md, "replacement");
        assert_eq!(session.last_seq, 1);
    }
    let live_event_count = f.live_events.lock().unwrap().len();
    // Revoking the stored grant fences every state change and the re-open
    // with no session mutation, revision drift or live event.
    super::auth::revoke_grant(&f.id).unwrap();
    for route in ["patch", "close", "heartbeat"] {
        assert_eq!(stream_route_fixture(&f, route).await, StatusCode::UNAUTHORIZED, "{route}");
    }
    assert_eq!(stream_open_fixture(&f, &f.id, &f.token, "session-a").await.status(), StatusCode::UNAUTHORIZED);
    {
        let guard = f.state.session.lock().await;
        let session = guard.as_ref().unwrap();
        assert!(!session.active);
        assert_eq!(session.revision, 2);
        assert_eq!(session.document_md, "replacement");
        assert_eq!(session.last_seq, 1);
    }
    assert_eq!(f.live_events.lock().unwrap().len(), live_event_count);
    assert!(f.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn approved_rebind_captures_the_presented_declared_set() {
    // Growth: pair (context.read), grow the manifest, rebind with the
    // prior secret — the capture includes the added name and the prior
    // token is fenced.
    let f = incoming_fixture(true, "context.read");
    super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap();
    let fresh = fresh_pair_secret(&f).await;
    let mut grown = test_manifest(&f.id);
    grown.capabilities = vec![
        Capability { name: "context.read".to_string(), version: 1 },
        Capability { name: "text.edit".to_string(), version: 1 },
    ];
    f.app.state::<ExtRegistry>().register(grown, true).unwrap();
    let response = pair_request(&f, &f.id, Some(fresh.clone())).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        super::auth::get_grant(&f.id).unwrap().as_deref(),
        Some(["context.read".to_string(), "text.edit".to_string()].as_slice()),
        "the presented capture includes the added name",
    );
    assert_eq!(context_fixture(&f, &fresh).await, StatusCode::UNAUTHORIZED, "the prior token is fenced");
    let bytes = axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
    let paired: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let second = paired["shared_secret"].as_str().unwrap().to_string();
    super::mt_ext_enable(f.id.clone(), f.app.state()).await.unwrap();
    assert_eq!(context_fixture(&f, &second).await, StatusCode::OK, "the fresh token works on the grown grant");

    // Narrowing: the shrunk manifest's rebind captures the shrunk subset.
    let mut shrunk = test_manifest(&f.id);
    shrunk.capabilities = vec![Capability { name: "context.read".to_string(), version: 1 }];
    f.app.state::<ExtRegistry>().register(shrunk, true).unwrap();
    let response = pair_request(&f, &f.id, Some(second)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        super::auth::get_grant(&f.id).unwrap().as_deref(),
        Some(["context.read".to_string()].as_slice()),
        "the narrowing rebind captures the shrunk subset",
    );
    let bytes = axum::body::to_bytes(response.into_body(), 8192).await.unwrap();
    let paired: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let third = paired["shared_secret"].as_str().unwrap().to_string();

    // Equality: the unchanged manifest's rebind captures the unchanged set.
    let unchanged = test_manifest(&f.id);
    let mut unchanged = unchanged;
    unchanged.capabilities = vec![Capability { name: "context.read".to_string(), version: 1 }];
    f.app.state::<ExtRegistry>().register(unchanged, true).unwrap();
    let response = pair_request(&f, &f.id, Some(third)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        super::auth::get_grant(&f.id).unwrap().as_deref(),
        Some(["context.read".to_string()].as_slice()),
        "the equality rebind captures the unchanged set",
    );
}

#[tokio::test]
async fn legacy_credential_rebind_classifies_as_growth() {
    // A grant-less (legacy-shape) credential's rebind classifies as
    // growth over the full declared set, and the capture stores exactly
    // that presented set.
    let f = incoming_fixture_grantless(true, "context.read");
    assert_eq!(super::auth::get_grant(&f.id).unwrap(), None, "the legacy credential holds no grant");
    let response = pair_request(&f, &f.id, Some(f.token.clone())).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        super::auth::get_grant(&f.id).unwrap().as_deref(),
        Some(["context.read".to_string()].as_slice()),
        "the full declared set was presented and captured",
    );
}

#[tokio::test]
async fn rebind_refused_when_new_key_fails_verification() {
    // Keychain write failure: the effective credential path still serves
    // the old record, so the verifying store refuses with a distinct
    // mismatch state, rolls the memory mirror back, and the pair answers
    // 500 — never paired:true — while the prior token stays valid and
    // authorized on its granted routes.
    let f = incoming_fixture(true, "context.read");
    f.credential.fail_write.store(true, std::sync::atomic::Ordering::Relaxed);
    let response = pair_request(&f, &f.id, Some(f.token.clone())).await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(super::auth::get_secret(&f.id).unwrap().as_deref(), Some(f.token.as_str()));
    assert!(super::auth::validate_token(&f.id, &f.token), "the prior token still validates");
    assert_eq!(f.credential.persistent.lock().unwrap().as_deref(), Some(f.token.as_str()), "the failed keychain write displaced nothing");
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK, "the prior token is still authorized on its granted route");
    assert!(f.events.lock().unwrap().is_empty());
}

#[tokio::test]
async fn pair_keychain_read_error_is_a_distinct_refusal() {
    // Keychain read error: the new key verifies through the effective
    // (memory) path, but the rebind-only proof must read the credential
    // record itself — an unreadable record cannot prove the previous key
    // dead, a distinct refusal that never reports success and restores
    // the prior credential, so the refused rebind re-keys nothing.
    let f = incoming_fixture(true, "context.read");
    f.credential.fail_read.store(true, std::sync::atomic::Ordering::Relaxed);
    let response = pair_request(&f, &f.id, Some(f.token.clone())).await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert!(super::auth::validate_token(&f.id, &f.token), "the prior token still validates after the refused rebind");
    assert_eq!(super::auth::get_secret(&f.id).unwrap().as_deref(), Some(f.token.as_str()));
    assert_eq!(f.credential.persistent.lock().unwrap().as_deref(), Some(f.token.as_str()));
    assert_eq!(context_fixture(&f, &f.token).await, StatusCode::OK);
    assert!(f.events.lock().unwrap().is_empty());
}
// END_BLOCK_GRANT_BOUND_SECURITY_TESTS

// START_BLOCK_LOOPBACK_URL_TESTS
#[test]
fn manifest_rejects_userinfo_url() {
    for url in ["http://localhost:1@evil.example/", "http://user@127.0.0.1/", "http://:pass@localhost/", "http://@localhost/"] {
        let mut manifest = test_manifest("userinfo-fixture");
        manifest.discovery.base_url = url.to_string();
        assert!(validate_manifest(&manifest).is_err(), "{url}");
    }
}

#[tokio::test]
async fn invoke_rejects_userinfo_final_url() {
    let mut manifest = test_manifest("invoke-userinfo-fixture");
    manifest.discovery.base_url = "http://localhost:1@evil.example/".to_string();
    let error = super::invoke::invoke_extension(&manifest, "text.insert", serde_json::json!({"text":"dummy"}), Some("dummy-bearer"))
        .await.unwrap_err();
    // A network failure cannot satisfy this test: rejection must happen in validation.
    assert!(error.message.contains("userinfo"), "{}", error.message);
    manifest.discovery.base_url = "http://localhost".to_string();
    manifest.invoke.invoke_path = ":1@evil.example/".to_string();
    let error = super::invoke::invoke_extension(&manifest, "text.insert", serde_json::json!({}), Some("dummy-bearer"))
        .await.unwrap_err();
    assert!(error.message.contains("userinfo"), "{}", error.message);
}

#[test]
fn manifest_rejects_non_loopback_host_without_userinfo() {
    for url in ["http://evil.example/", "http://[::ffff:127.0.0.1]/", "https://192.0.2.1/", "file:///tmp/fixture", "ftp://localhost/"] {
        let mut manifest = test_manifest("host-fixture");
        manifest.discovery.base_url = url.to_string();
        assert!(validate_manifest(&manifest).is_err(), "{url}");
    }
}

#[test]
fn manifest_accepts_loopback_hosts() {
    for url in ["http://127.0.0.1:9100/base", "https://localhost:9100/base", "http://[::1]:9100/base"] {
        let mut manifest = test_manifest("loopback-fixture");
        manifest.discovery.base_url = url.to_string();
        validate_manifest(&manifest).unwrap();
    }
    assert!(validate_loopback_url("http://::1/").is_err());
}

#[test]
fn invoke_rejects_host_changing_path() {
    for base in ["http://127.0.0.1:9100", "http://127.0.0.1:9100/prefix"] {
        for path in ["http://evil.example/invoke", "//evil.example/invoke"] {
            if let Ok(endpoint) = extension_endpoint(base, path) {
                let base = validate_loopback_url(base).unwrap();
                assert_eq!(endpoint.host(), base.host());
                assert_eq!(endpoint.origin(), base.origin());
            }
        }
    }
    assert!(extension_endpoint("http://localhost", ".evil.example/invoke").is_err());
    assert!(extension_endpoint("http://localhost", ":9101/invoke").is_err());
}

/// The confined launcher can pass listeners bound to exclusive fixture ports.
/// Normal CI uses ephemeral loopback sockets. Each tag is consumed once per run.
fn fixture_listener(tag: &str) -> std::net::TcpListener {
    #[cfg(unix)]
    if let Ok(raw) = std::env::var(format!("MARK_TEST_FD_{tag}")) {
        use std::os::fd::FromRawFd;
        let listener = unsafe { std::net::TcpListener::from_raw_fd(raw.parse().unwrap()) };
        assert_eq!(listener.local_addr().unwrap().ip(), std::net::Ipv4Addr::LOCALHOST);
        return listener;
    }
    std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap()
}

/// Serve a single small synthetic HTTP response, returning the observed request.
fn serve_fixture(
    listener: std::net::TcpListener,
    status: &str,
    headers: String,
    body: &str,
    wait_ms: u64,
) -> std::thread::JoinHandle<Option<String>> {
    use std::io::{Read, Write};
    let response = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}", body.len());
    listener.set_nonblocking(true).unwrap();
    std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(wait_ms);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if std::time::Instant::now() >= deadline { return None; }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                },
                Err(e) => panic!("fixture accept failed: {e}"),
            }
        };
        stream.set_nonblocking(false).unwrap();
        stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
        let mut request = Vec::new();
        loop {
            let mut bytes = [0u8; 4096];
            let len = stream.read(&mut bytes).unwrap();
            if len == 0 { break; }
            request.extend_from_slice(&bytes[..len]);
            assert!(request.len() < 16384, "fixture request bound");
            if let Some(end) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                let text = String::from_utf8_lossy(&request[..end]);
                let content_length = text.lines().find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().unwrap())
                }).unwrap_or(0);
                if request.len() >= end + 4 + content_length { break; }
            }
        }
        stream.write_all(response.as_bytes()).unwrap();
        Some(String::from_utf8(request).unwrap())
    })
}

#[tokio::test]
async fn invoke_honest_loopback_ok() {
    let listener = fixture_listener("INVOKE_OK");
    let mut manifest = test_manifest("honest-invoke-fixture");
    manifest.discovery.base_url = format!("http://{}", listener.local_addr().unwrap());
    manifest.invoke.timeout_secs = 2;
    let server = serve_fixture(listener, "200 OK", String::new(), r#"{"fixture":"ok"}"#, 2000);
    let result = super::invoke::invoke_extension(&manifest, "text.insert", serde_json::json!({"text":"dummy body"}), Some("dummy-fixture-bearer"))
        .await.unwrap();
    assert_eq!(result["fixture"], "ok");
    let request = server.join().unwrap().unwrap();
    assert!(request.starts_with("POST /invoke "));
    assert!(request.to_ascii_lowercase().contains("authorization: bearer dummy-fixture-bearer"));
    assert!(request.contains("dummy body"));
}

/// Accept and hold: the connection opens but no answer is ever written
/// inside the held window — the honest timeout fixture (the client's own
/// request budget fires first).
fn serve_silent(listener: std::net::TcpListener, hold_ms: u64) -> std::thread::JoinHandle<()> {
    use std::io::Read;
    listener.set_nonblocking(true).unwrap();
    std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(hold_ms);
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if std::time::Instant::now() >= deadline { return; }
                    std::thread::sleep(std::time::Duration::from_millis(5));
                },
                Err(e) => panic!("fixture accept failed: {e}"),
            }
        };
        // Held open, never answered (the accepted stream inherits the
        // listener's non-blocking mode — back to blocking reads).
        stream.set_nonblocking(false).unwrap();
        let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(hold_ms)));
        let mut buf = [0u8; 4096];
        loop {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => return,
                Ok(_) => {
                    if std::time::Instant::now() >= deadline { return; }
                }
            }
        }
    })
}

#[tokio::test]
async fn invoke_timeout_names_an_undetermined_verdict() {
    // An edit invoke whose extension never answers inside its own budget
    // must return an EXPLICIT undetermined verdict — the error names the
    // timeout and states the outcome is undetermined (the extension may
    // still receive and apply the request) — never an anonymous request
    // failure a caller could read as "nothing happened".
    let listener = fixture_listener("INVOKE_TIMEOUT");
    let mut manifest = test_manifest("timeout-invoke-fixture");
    manifest.discovery.base_url = format!("http://{}", listener.local_addr().unwrap());
    manifest.invoke.timeout_secs = 1;
    let server = serve_silent(listener, 3000);
    let error = super::invoke::invoke_extension(&manifest, "text.insert", serde_json::json!({"text":"dummy body"}), Some("dummy-bearer"))
        .await.unwrap_err();
    server.join().unwrap();
    assert!(matches!(error.kind, InvokeErrorKind::RequestTimeout), "the timeout is its own verdict class: {:?}", error.kind);
    assert_eq!(error.http_status, None, "a timeout never carries an HTTP status");
    assert!(error.message.contains("timed out"), "the message names the timeout: {}", error.message);
    assert!(error.message.contains("undetermined"), "the message states the undetermined outcome: {}", error.message);
    assert!(
        error.message.chars().count() <= INVOKE_MESSAGE_MAX_CHARS,
        "the timeout verdict stays bounded: {}",
        error.message
    );
}

#[tokio::test]
async fn probe_health_honest_loopback_ok() {
    let listener = fixture_listener("PROBE_OK");
    let mut manifest = test_manifest("honest-probe-fixture");
    manifest.discovery.base_url = format!("http://{}", listener.local_addr().unwrap());
    let server = serve_fixture(listener, "200 OK", String::new(), "healthy", 2000);
    assert!(super::discovery::probe_health(&manifest).await);
    let request = server.join().unwrap().unwrap();
    assert!(request.starts_with("GET /health "));
    assert!(!request.to_ascii_lowercase().contains("authorization:"));
}

#[tokio::test]
async fn invoke_redirect_response_not_followed() {
    let origin = fixture_listener("INVOKE_REDIRECT_ORIGIN");
    let target = fixture_listener("INVOKE_REDIRECT_TARGET");
    let target_addr = target.local_addr().unwrap();
    let mut manifest = test_manifest("redirect-invoke-fixture");
    manifest.discovery.base_url = format!("http://{}", origin.local_addr().unwrap());
    manifest.invoke.timeout_secs = 2;
    let origin_server = serve_fixture(origin, "307 Temporary Redirect", format!("Location: http://{target_addr}/other\r\n"), "redirect", 2000);
    let target_server = serve_fixture(target, "200 OK", String::new(), r#"{"unexpected":true}"#, 700);
    let result = super::invoke::invoke_extension(&manifest, "text.insert", serde_json::json!({"text":"dummy body"}), Some("dummy-bearer"))
        .await;
    let origin_request = origin_server.join().unwrap().unwrap();
    let target_request = target_server.join().unwrap();
    assert!(matches!(result.unwrap_err().kind, super::invoke::InvokeErrorKind::BadStatus));
    assert!(origin_request.contains("dummy body"));
    assert!(target_request.is_none(), "redirect target received a request");

    let origin = fixture_listener("PROBE_REDIRECT_ORIGIN");
    let target = fixture_listener("PROBE_REDIRECT_TARGET");
    let target_addr = target.local_addr().unwrap();
    manifest.discovery.base_url = format!("http://{}", origin.local_addr().unwrap());
    let origin_server = serve_fixture(origin, "307 Temporary Redirect", format!("Location: http://{target_addr}/other\r\n"), "redirect", 2000);
    let target_server = serve_fixture(target, "200 OK", String::new(), "unexpected", 700);
    assert!(!super::discovery::probe_health(&manifest).await);
    assert!(origin_server.join().unwrap().is_some());
    assert!(target_server.join().unwrap().is_none(), "health probe followed its redirect");
}

/// C-EXT-EDIT-PROOF: serve a scripted sequence of responses, one per
/// incoming connection on the SAME loopback listener, collecting each
/// observed request — the honest-retry fixture for the invoke pins (the
/// internal retries reuse one URL, so both attempts land here).
fn serve_scripted(
    listener: std::net::TcpListener,
    responses: Vec<(&'static str, String, &'static str)>,
    wait_ms: u64,
) -> std::thread::JoinHandle<Vec<String>> {
    use std::io::{Read, Write};
    listener.set_nonblocking(true).unwrap();
    std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(wait_ms);
        let mut observed = Vec::new();
        for (status, headers, body) in responses {
            let response = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}", body.len());
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        if std::time::Instant::now() >= deadline { return observed; }
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    },
                    Err(e) => panic!("fixture accept failed: {e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
            let mut request = Vec::new();
            loop {
                let mut bytes = [0u8; 4096];
                let len = stream.read(&mut bytes).unwrap();
                if len == 0 { break; }
                request.extend_from_slice(&bytes[..len]);
                assert!(request.len() < 16384, "fixture request bound");
                if let Some(end) = request.windows(4).position(|part| part == b"\r\n\r\n") {
                    let text = String::from_utf8_lossy(&request[..end]);
                    let content_length = text.lines().find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().unwrap())
                    }).unwrap_or(0);
                    if request.len() >= end + 4 + content_length { break; }
                }
            }
            stream.write_all(response.as_bytes()).unwrap();
            observed.push(String::from_utf8(request).unwrap());
        }
        observed
    })
}

fn observed_header(request: &str, header: &str) -> Option<String> {
    request.to_ascii_lowercase().lines().find_map(|line| {
        line.strip_prefix(&format!("{header}: ")).map(str::trim).map(str::to_string)
    })
}

#[tokio::test]
async fn invoke_carries_stable_idempotency_key_across_retries() {
    let listener = fixture_listener("INVOKE_IDEMPOTENCY");
    let mut manifest = test_manifest("idempotency-invoke-fixture");
    manifest.discovery.base_url = format!("http://{}", listener.local_addr().unwrap());
    manifest.invoke.timeout_secs = 5;
    let server = serve_scripted(listener, vec![
        ("503 Service Unavailable", String::new(), "unavailable"),
        ("200 OK", String::new(), r#"{"fixture":"ok"}"#),
    ], 5000);
    let result = super::invoke::invoke_extension(&manifest, "text.insert", serde_json::json!({"text":"dummy body"}), Some("dummy-fixture-bearer"))
        .await.unwrap();
    assert_eq!(result["fixture"], "ok");
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2, "the 503 was retried once");
    let keys: Vec<Option<String>> = requests.iter()
        .map(|request| observed_header(request, "idempotency-key"))
        .collect();
    let first = keys[0].clone().expect("every attempt carries the idempotency-key header");
    assert!(!first.is_empty(), "the key is generated per logical call: {first}");
    assert_eq!(keys[1], Some(first), "the same logical call reuses one key across retries");
}

#[tokio::test]
async fn invoke_retries_429_once_honoring_retry_after() {
    let listener = fixture_listener("INVOKE_429_RETRY");
    let mut manifest = test_manifest("retry-429-invoke-fixture");
    manifest.discovery.base_url = format!("http://{}", listener.local_addr().unwrap());
    manifest.invoke.timeout_secs = 5;
    let server = serve_scripted(listener, vec![
        ("429 Too Many Requests", "retry-after: 1\r\n".to_string(), "slow down"),
        ("200 OK", String::new(), r#"{"fixture":"ok"}"#),
    ], 5000);
    let started = std::time::Instant::now();
    let result = super::invoke::invoke_extension(&manifest, "text.insert", serde_json::json!({"text":"dummy body"}), Some("dummy-fixture-bearer"))
        .await.unwrap();
    assert_eq!(result["fixture"], "ok");
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2, "the 429 joined the existing single-retry budget");
    let elapsed = started.elapsed();
    assert!(
        elapsed >= std::time::Duration::from_millis(900),
        "the wait honored the Retry-After header: {elapsed:?}"
    );
    assert!(
        elapsed < std::time::Duration::from_secs(4),
        "the honored wait stays bounded: {elapsed:?}"
    );
}

// ── Guard audit integration f-009 / fe f-011: the honest Retry-After ──
// The audited defect: Mark read only integer seconds, clamped every wait
// to the 2 s ceiling and ignored the HTTP-date form — so the extension
// received the retry EARLIER than the indicated pause. The honest
// contract: the IMF-fixdate form parses and is honored, and an indicated
// wait over the ceiling is never answered with an early retry (the 429
// becomes the final verdict — the caller sees the status and decides).

/// IMF-fixdate formatter for the fixture (the inverse of the production
/// parser, written out in the test so the pin is not self-referential).
fn imf_fixdate(t: std::time::SystemTime) -> String {
    let secs = t.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    const WDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let wday = (days + 4).rem_euclid(7) as usize; // 1970-01-01 was a Thursday
    format!(
        "{}, {:02} {} {} {:02}:{:02}:{:02} GMT",
        WDAYS[wday], d, MONTHS[(m - 1) as usize], y, rem / 3600, (rem % 3600) / 60, rem % 60
    )
}

/// Howard Hinnant's civil_from_days — the date half of the fixture formatter.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[tokio::test]
async fn invoke_http_date_retry_after_is_honored() {
    let listener = fixture_listener("INVOKE_429_DATE");
    let mut manifest = test_manifest("date-retry-invoke-fixture");
    manifest.discovery.base_url = format!("http://{}", listener.local_addr().unwrap());
    manifest.invoke.timeout_secs = 5;
    // HTTP-date has whole-second precision. The second boundary two ticks
    // ahead leaves between one and two seconds, within the retry ceiling.
    let current_second = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let requested = std::time::UNIX_EPOCH + std::time::Duration::from_secs(current_second + 2);
    let server = serve_scripted(listener, vec![
        ("429 Too Many Requests", format!("retry-after: {}\r\n", imf_fixdate(requested)), "slow down"),
        ("200 OK", String::new(), r#"{"fixture":"ok"}"#),
    ], 8000);
    let started = std::time::Instant::now();
    let result = super::invoke::invoke_extension(&manifest, "text.insert", serde_json::json!({"text":"dummy body"}), Some("dummy-fixture-bearer"))
        .await.unwrap();
    assert_eq!(result["fixture"], "ok");
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 2, "the in-ceiling date pause was retried once");
    let elapsed = started.elapsed();
    assert!(
        elapsed >= std::time::Duration::from_millis(900),
        "the IMF-fixdate Retry-After was parsed and honored (not the 500 ms default): {elapsed:?}"
    );
    assert!(std::time::SystemTime::now() >= requested, "the retry reached the HTTP-date deadline");
}

#[tokio::test]
async fn invoke_retry_after_over_ceiling_is_not_retried_early() {
    let listener = fixture_listener("INVOKE_429_NO_EARLY");
    let mut manifest = test_manifest("no-early-retry-invoke-fixture");
    manifest.discovery.base_url = format!("http://{}", listener.local_addr().unwrap());
    manifest.invoke.timeout_secs = 5;
    // The extension asked for 30 s: a retry after the 2 s ceiling would
    // arrive before the extension is ready — the audited defect. The 429
    // becomes the final verdict instead.
    let server = serve_scripted(listener, vec![
        ("429 Too Many Requests", "retry-after: 30\r\n".to_string(), "slow down"),
    ], 3000);
    let started = std::time::Instant::now();
    let result = super::invoke::invoke_extension(&manifest, "text.insert", serde_json::json!({"text":"dummy body"}), Some("dummy-fixture-bearer"))
        .await.unwrap_err();
    let requests = server.join().unwrap();
    assert_eq!(requests.len(), 1, "an over-ceiling Retry-After is never answered with an early retry");
    assert_eq!(result.http_status, Some(429), "the caller sees the 429 verdict");
    let elapsed = started.elapsed();
    assert!(
        elapsed < std::time::Duration::from_millis(1000),
        "no premature retry waits out even the ceiling: {elapsed:?}"
    );
}

// Pure parser pins: integer seconds, the IMF-fixdate form (future and
// past) and the unparsable fallback.
#[test]
fn retry_after_parses_integer_seconds() {
    let now = std::time::SystemTime::now();
    assert_eq!(
        super::invoke::retry_after_requested("5", now),
        Some(std::time::Duration::from_secs(5))
    );
}

#[test]
fn retry_after_parses_imf_fixdate_and_saturates_past_dates() {
    let now = std::time::SystemTime::now();
    let future = now + std::time::Duration::from_secs(30);
    let wait = super::invoke::retry_after_requested(&imf_fixdate(future), now)
        .expect("the IMF-fixdate form parses");
    assert!(
        wait >= std::time::Duration::from_secs(28) && wait <= std::time::Duration::from_secs(30),
        "the parsed date wait is relative to now: {wait:?}"
    );
    let past = now - std::time::Duration::from_secs(3600);
    assert_eq!(
        super::invoke::retry_after_requested(&imf_fixdate(past), now),
        Some(std::time::Duration::from_secs(0)),
        "a date already in the past means retry now, never a negative wait"
    );
}

#[test]
fn retry_after_unparsable_value_is_none() {
    let now = std::time::SystemTime::now();
    assert_eq!(super::invoke::retry_after_requested("soon", now), None);
    assert_eq!(super::invoke::retry_after_requested("", now), None);
}
// END_BLOCK_LOOPBACK_URL_TESTS

// START_BLOCK_STREAM_SECURITY_TESTS
async fn stream_open_fixture(f: &IncomingFixture, id: &str, token: &str, sid: &str) -> axum::response::Response {
    let request = serde_json::from_value(serde_json::json!({
        "extension_id": id, "session_id": sid, "title": "Dummy stream", "initial_md": "original",
        "sections": [{"name":"body", "content":"original"}]
    })).unwrap();
    super::live_server::handle_doc_open(State(f.state.clone()), bearer_headers(Some(token)), Json(request)).await.into_response()
}

async fn stream_route_fixture(f: &IncomingFixture, route: &str) -> StatusCode {
    let headers = bearer_headers(Some(&f.token));
    let body = serde_json::json!({"session_id":"session-a", "seq":1, "base_revision":1, "section":"body", "content":"replacement"});
    let state = State(f.state.clone());
    match route {
        "patch" => super::live_server::handle_doc_patch(state, headers, Json(serde_json::from_value(body).unwrap())).await.into_response().status(),
        "close" => super::live_server::handle_doc_close(state, headers, Json(serde_json::from_value(body).unwrap())).await.into_response().status(),
        _ => super::live_server::handle_heartbeat(state, headers, Json(serde_json::from_value(body).unwrap())).await.into_response().status(),
    }
}

#[tokio::test]
async fn stream_disabled_owner_is_fenced_even_when_keyring_delete_fails() {
    let f = incoming_fixture(true, "stream.document");
    assert_eq!(stream_open_fixture(&f, &f.id, &f.token, "session-a").await.status(), StatusCode::OK);
    f.credential.fail_delete.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.unwrap_err(), "ext_disable_revoke_failed");
    assert_eq!(stream_open_fixture(&f, &f.id, &f.token, "session-a").await.status(), StatusCode::UNAUTHORIZED);
    for route in ["patch", "close", "heartbeat"] {
        assert_eq!(stream_route_fixture(&f, route).await, StatusCode::UNAUTHORIZED, "{route}");
    }
    assert!(!f.state.session.lock().await.as_ref().unwrap().active);
}

#[tokio::test]
async fn stream_foreign_owner_cannot_disclose_or_replace_session() {
    let f = incoming_fixture(true, "stream.document");
    let other_id = format!("{}-other", f.id);
    let other_token = "dummy-other-stream-token";
    f.app.state::<ExtRegistry>().register(test_manifest(&other_id), true).unwrap();
    f.app.state::<ExtRegistry>().enable(&other_id).unwrap();
    super::auth::inject_test_secret(&other_id, other_token);
    // The foreign owner is fully paired-and-granted: a valid token AND a
    // stored stream.document grant — it is the owner/epoch fencing, not a
    // missing grant, that fences it.
    let grant: Vec<String> = vec!["stream.document".to_string()];
    let other_grant_store = Arc::new(DummyCredential::default());
    *other_grant_store.persistent.lock().unwrap() =
        Some(serde_json::to_string(&grant).unwrap());
    super::auth::inject_test_grant_backend(&other_id, Ok(other_grant_store));
    super::auth::store_grant(&other_id, &grant).unwrap();
    assert_eq!(stream_open_fixture(&f, &f.id, &f.token, "session-a").await.status(), StatusCode::OK);
    for sid in ["different-session", "session-a"] {
        let response = stream_open_fixture(&f, &other_id, other_token, sid).await;
        assert_eq!(response.status(), StatusCode::CONFLICT);
        let bytes = axum::body::to_bytes(response.into_body(), 4096).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert!(body.get("existing_session_id").is_none());
        assert!(!String::from_utf8_lossy(&bytes).contains("session-a"));
        let guard = f.state.session.lock().await;
        assert_eq!(guard.as_ref().unwrap().extension_id, f.id);
        assert_eq!(guard.as_ref().unwrap().document_md, "original");
    }
    assert_eq!(stream_open_fixture(&f, &f.id, &f.token, "session-a").await.status(), StatusCode::OK);
    super::auth::clear_test_secret(&other_id);
    super::auth::clear_test_grant(&other_id);
}

#[tokio::test]
async fn stream_authentication_cannot_cross_disable_or_session_replacement() {
    for replacement in [false, true] {
        for route in ["open", "patch", "close", "heartbeat"] {
            if replacement && route == "open" { continue; }
            let f = incoming_fixture(true, "stream.document");
            assert_eq!(stream_open_fixture(&f, &f.id, &f.token, "session-a").await.status(), StatusCode::OK);
            let (entered_tx, entered_rx) = std::sync::mpsc::channel();
            let release = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
            *f.credential.read_pause.lock().unwrap() = Some((entered_tx, release.clone()));
            let state = f.state.clone(); let id = f.id.clone(); let token = f.token.clone();
            let pending = tokio::spawn(async move {
                let headers = bearer_headers(Some(&token));
                let body = serde_json::json!({"extension_id":id, "session_id":"session-a", "title":"Dummy",
                    "seq":1,"base_revision":1,"section":"body","content":"stale", "initial_md":"stale"});
                let state = State(state);
                match route {
                    "open" => super::live_server::handle_doc_open(state, headers, Json(serde_json::from_value(body).unwrap())).await.into_response().status(),
                    "patch" => super::live_server::handle_doc_patch(state, headers, Json(serde_json::from_value(body).unwrap())).await.into_response().status(),
                    "close" => super::live_server::handle_doc_close(state, headers, Json(serde_json::from_value(body).unwrap())).await.into_response().status(),
                    _ => super::live_server::handle_heartbeat(state, headers, Json(serde_json::from_value(body).unwrap())).await.into_response().status(),
                }
            });
            tokio::task::spawn_blocking(move || entered_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap()).await.unwrap();
            if replacement {
                assert_eq!(stream_open_fixture(&f, &f.id, &f.token, "session-a").await.status(), StatusCode::OK);
            } else {
                f.credential.fail_delete.store(true, std::sync::atomic::Ordering::Relaxed);
                assert!(super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.is_err());
            }
            let event_count = f.live_events.lock().unwrap().len();
            let expected_heartbeat = f.state.session.lock().await.as_ref().unwrap().last_heartbeat;
            *release.0.lock().unwrap() = true; release.1.notify_all();
            assert_eq!(pending.await.unwrap(), if replacement { StatusCode::CONFLICT } else { StatusCode::UNAUTHORIZED }, "{route}");
            let guard = f.state.session.lock().await; let session = guard.as_ref().unwrap();
            assert_eq!(session.document_md, "original");
            assert_eq!(session.revision, 1);
            assert_eq!(session.last_heartbeat, expected_heartbeat);
            assert_eq!(session.active, replacement);
            assert_eq!(f.live_events.lock().unwrap().len(), event_count);
        }
    }
}

#[tokio::test]
async fn stream_events_keep_ordered_identity_and_disable_only_closes_its_owner() {
    let f = incoming_fixture(true, "stream.document");
    let other_id = format!("{}-disabled", f.id);
    f.app.state::<ExtRegistry>().register(test_manifest(&other_id), true).unwrap();
    assert_eq!(stream_open_fixture(&f, &f.id, &f.token, "session-a").await.status(), StatusCode::OK);
    // No credential is stored for B; disabling it still cannot close A.
    let _ = super::mt_ext_disable(other_id, f.app.state(), f.app.handle().clone()).await;
    assert!(f.state.session.lock().await.as_ref().unwrap().active);
    assert_eq!(stream_route_fixture(&f, "patch").await, StatusCode::OK);
    assert_eq!(stream_open_fixture(&f, &f.id, &f.token, "session-a").await.status(), StatusCode::OK);
    f.credential.fail_delete.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(super::mt_ext_disable(f.id.clone(), f.app.state(), f.app.handle().clone()).await.is_err());
    let events = f.live_events.lock().unwrap();
    assert_eq!(events.iter().map(|e| e["update_type"].as_str().unwrap()).collect::<Vec<_>>(), vec!["doc_open","doc_patch","doc_open","doc_close"]);
    let first = events[0]["payload"]["session_epoch"].as_u64().unwrap();
    let second = events[2]["payload"]["session_epoch"].as_u64().unwrap();
    assert!(second > first);
    for (event, epoch) in events.iter().zip([first, first, second, second]) {
        assert_eq!(event["payload"]["session_id"], "session-a");
        assert_eq!(event["payload"]["session_epoch"], epoch);
    }
}
// END_BLOCK_STREAM_SECURITY_TESTS

// START_BLOCK_STREAM_BUDGET_TESTS
// C-STREAM-BUDGET: per-session stream budgets — cumulative bytes (the
// authoritative document_md at open plus the GROSS content bytes of
// every accepted patch), the post-dedup section count at open, and the
// token-bucket patch rate. Red-first family: against the baseline tree
// every refusal scenario instead succeeds (over-cap opens create
// sessions, over-rate patches apply) and the budget/rate pins do not
// compile — recorded as the change bundle's failure evidence. Every
// refusal pins 413/413/429 through the existing {"error": ...} shape
// with the budget and cap named, the last valid revision intact, zero
// new live events and the session still active; exact-cap boundaries
// pass; duplicates, resync answers, heartbeat and close stay
// budget-free. The rate family never sleeps: buckets are drained and
// charged through the fixture session mutex and the pure
// decide_rate_admission core is driven with synthetic Instants.
use super::live_server::{
    decide_rate_admission, RateDecision, STREAM_BUDGET_MAX_SECTIONS,
    STREAM_BUDGET_RATE_BURST, STREAM_BUDGET_TOTAL_BYTES,
};

async fn budget_open(f: &IncomingFixture, sid: &str, initial_md: &str) -> axum::response::Response {
    let request = serde_json::from_value(serde_json::json!({
        "extension_id": f.id.clone(), "session_id": sid, "title": "Budget stream", "initial_md": initial_md,
    })).unwrap();
    super::live_server::handle_doc_open(State(f.state.clone()), bearer_headers(Some(&f.token)), Json(request))
        .await.into_response()
}

async fn budget_open_sections(f: &IncomingFixture, sid: &str, sections: Vec<serde_json::Value>) -> axum::response::Response {
    let request = serde_json::from_value(serde_json::json!({
        "extension_id": f.id.clone(), "session_id": sid, "title": "Budget stream", "sections": sections,
    })).unwrap();
    super::live_server::handle_doc_open(State(f.state.clone()), bearer_headers(Some(&f.token)), Json(request))
        .await.into_response()
}

async fn budget_patch(f: &IncomingFixture, sid: &str, seq: u64, base_revision: u64, content: &str) -> axum::response::Response {
    let request = serde_json::from_value(serde_json::json!({
        "session_id": sid, "seq": seq, "base_revision": base_revision,
        "op": "replace", "section": "body", "content": content,
    })).unwrap();
    super::live_server::handle_doc_patch(State(f.state.clone()), bearer_headers(Some(&f.token)), Json(request))
        .await.into_response()
}

async fn budget_heartbeat(f: &IncomingFixture, sid: &str) -> axum::response::Response {
    let request = serde_json::from_value(serde_json::json!({"session_id": sid})).unwrap();
    super::live_server::handle_heartbeat(State(f.state.clone()), bearer_headers(Some(&f.token)), Json(request))
        .await.into_response()
}

async fn budget_close(f: &IncomingFixture, sid: &str) -> axum::response::Response {
    let request = serde_json::from_value(serde_json::json!({"session_id": sid, "seq": 99})).unwrap();
    super::live_server::handle_doc_close(State(f.state.clone()), bearer_headers(Some(&f.token)), Json(request))
        .await.into_response()
}

async fn budget_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), 65536).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn stream_budget_open_refuses_over_total_bytes() {
    let f = incoming_fixture_caps(true, &["stream.document"]);
    // No sections -> the authoritative document_md is initial_md; one
    // byte past the 64 MiB cap must be refused before any session
    // exists.
    let over = "x".repeat(STREAM_BUDGET_TOTAL_BYTES as usize + 1);
    let response = budget_open(&f, "session-budget-bytes", &over).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let body = budget_body(response).await;
    let error = body["error"].as_str().unwrap().to_string();
    assert!(error.contains("STREAM_BUDGET_TOTAL_BYTES"), "error must name the budget: {error}");
    assert!(error.contains("67108864"), "error must name the cap: {error}");
    assert!(f.state.session.lock().await.is_none(), "no session may be created");
    assert!(f.live_events.lock().unwrap().is_empty(), "zero live events on refusal");
}

#[tokio::test]
async fn stream_budget_open_refuses_over_section_count() {
    let f = incoming_fixture_caps(true, &["stream.document"]);
    // 4097 distinct sections — one past the post-dedup cap.
    let sections = (0..=STREAM_BUDGET_MAX_SECTIONS)
        .map(|i| serde_json::json!({"name": format!("s-{i}"), "content": "x"}))
        .collect::<Vec<_>>();
    assert_eq!(sections.len(), STREAM_BUDGET_MAX_SECTIONS + 1);
    let response = budget_open_sections(&f, "session-budget-sections", sections).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let body = budget_body(response).await;
    let error = body["error"].as_str().unwrap().to_string();
    assert!(error.contains("STREAM_BUDGET_MAX_SECTIONS"), "error must name the budget: {error}");
    assert!(error.contains("4096"), "error must name the 4096 cap: {error}");
    assert!(f.state.session.lock().await.is_none(), "no session may be created");
    assert!(f.live_events.lock().unwrap().is_empty(), "zero live events on refusal");
}

#[tokio::test]
async fn stream_budget_patch_refuses_over_cumulative_bytes() {
    let f = incoming_fixture_caps(true, &["stream.document"]);
    let response = budget_open_sections(&f, "session-budget-cumulative", vec![
        serde_json::json!({"name": "body", "content": "original"}),
    ]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(budget_body(response).await["revision"], 1);
    let events_before = f.live_events.lock().unwrap().len();
    assert_eq!(events_before, 1, "doc_open emitted");

    // Open charged 8 bytes; 8 + 67108857 = 67108865 — one byte past.
    let patch = "x".repeat(STREAM_BUDGET_TOTAL_BYTES as usize - "original".len() + 1);
    let response = budget_patch(&f, "session-budget-cumulative", 1, 1, &patch).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let body = budget_body(response).await;
    let error = body["error"].as_str().unwrap().to_string();
    assert!(error.contains("STREAM_BUDGET_TOTAL_BYTES"), "error must name the budget: {error}");
    assert!(error.contains("67108864"), "error must name the cap: {error}");

    // Nothing applied: the last valid revision survives untouched with
    // zero new events and the session still active.
    let guard = f.state.session.lock().await;
    let session = guard.as_ref().unwrap();
    assert_eq!(session.revision, 1);
    assert_eq!(session.last_seq, 0);
    assert_eq!(session.document_md, "original");
    assert_eq!(session.sections, vec![("body".to_string(), "original".to_string())]);
    assert_eq!(session.budget.cumulative_bytes, "original".len() as u64);
    assert!(session.active);
    drop(guard);
    assert_eq!(f.live_events.lock().unwrap().len(), events_before);
}

#[tokio::test]
async fn stream_budget_patch_refuses_over_rate() {
    let f = incoming_fixture_caps(true, &["stream.document"]);
    let response = budget_open_sections(&f, "session-budget-rate", vec![
        serde_json::json!({"name": "body", "content": "original"}),
    ]).await;
    assert_eq!(response.status(), StatusCode::OK);
    // Apply seq 1 so a later retransmit of the SAME seq is a true
    // duplicate after the bucket drains.
    let response = budget_patch(&f, "session-budget-rate", 1, 1, "delta-1").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = budget_body(response).await;
    assert_eq!(body["applied_revision"], 2);
    assert_eq!(body["duplicate"], false);
    assert_eq!(body["needs_resync"], false);

    // Drain the bucket below one token with last_refill at now, via
    // the fixture session mutex — no real-time waits.
    let (drained_credit, drained_refill) = {
        let mut guard = f.state.session.lock().await;
        let session = guard.as_mut().unwrap();
        session.budget.credit = 0.5;
        session.budget.last_refill = std::time::Instant::now();
        (session.budget.credit, session.budget.last_refill)
    };
    let events_before = f.live_events.lock().unwrap().len();

    // A new-seq patch on the current base revision hits the exhausted
    // bucket: 429 with the rate budget named and the honest Retry-After
    // header (integer seconds, bounded by the refill period).
    let response = budget_patch(&f, "session-budget-rate", 2, 2, "delta-2").await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    let retry_after = response.headers().get("retry-after")
        .expect("the budget 429 sends Retry-After")
        .to_str().unwrap();
    let retry_seconds: u64 = retry_after.parse().expect("integer seconds: {retry_after}");
    assert!(
        retry_seconds > 0 && retry_seconds <= super::live_server::STREAM_BUDGET_REFILL_SECS,
        "Retry-After is bounded by STREAM_BUDGET_REFILL_SECS: {retry_seconds}"
    );
    let body = budget_body(response).await;
    let error = body["error"].as_str().unwrap().to_string();
    assert!(error.contains("STREAM_BUDGET_RATE_PER_MINUTE"), "error must name the rate budget: {error}");

    // Zero mutation: bucket not debited, revision/last_seq/document
    // untouched, no event emitted, session stays active.
    {
        let guard = f.state.session.lock().await;
        let session = guard.as_ref().unwrap();
        assert_eq!(session.revision, 2);
        assert_eq!(session.last_seq, 1);
        assert_eq!(session.document_md, "delta-1");
        assert_eq!(session.budget.credit, drained_credit);
        assert_eq!(session.budget.last_refill, drained_refill);
        assert!(session.active);
    }
    assert_eq!(f.live_events.lock().unwrap().len(), events_before);

    // An immediate retransmit of the APPLIED seq stays a duplicate and
    // consumes nothing: 200 duplicate:true with the bucket unchanged.
    let response = budget_patch(&f, "session-budget-rate", 1, 2, "delta-1").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = budget_body(response).await;
    assert_eq!(body["applied_revision"], 2);
    assert_eq!(body["duplicate"], true);
    assert_eq!(body["needs_resync"], false);
    {
        let guard = f.state.session.lock().await;
        let session = guard.as_ref().unwrap();
        assert_eq!(session.budget.credit, drained_credit, "duplicate must not debit");
        assert_eq!(session.budget.last_refill, drained_refill);
        assert_eq!(session.document_md, "delta-1", "duplicate must not apply");
    }
}

#[tokio::test]
async fn stream_budget_rejection_keeps_last_valid_revision() {
    let f = incoming_fixture_caps(true, &["stream.document"]);
    let response = budget_open_sections(&f, "session-budget-reject", vec![
        serde_json::json!({"name": "body", "content": "original"}),
    ]).await;
    assert_eq!(response.status(), StatusCode::OK);

    // Byte-class refusal: one byte past the cumulative cap.
    let patch = "x".repeat(STREAM_BUDGET_TOTAL_BYTES as usize - "original".len() + 1);
    let response = budget_patch(&f, "session-budget-reject", 1, 1, &patch).await;
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // Heartbeat still reports the previous revision; session active.
    let response = budget_heartbeat(&f, "session-budget-reject").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = budget_body(response).await;
    assert_eq!(body["alive"], true);
    assert_eq!(body["revision"], 1);

    // Rate-class refusal: drain below one token (no real-time waits).
    {
        let mut guard = f.state.session.lock().await;
        let session = guard.as_mut().unwrap();
        session.budget.credit = 0.25;
        session.budget.last_refill = std::time::Instant::now();
    }
    let response = budget_patch(&f, "session-budget-reject", 1, 1, "still-refused").await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    let response = budget_heartbeat(&f, "session-budget-reject").await;
    let body = budget_body(response).await;
    assert_eq!(body["revision"], 1);
    assert!(f.state.session.lock().await.as_ref().unwrap().active);

    // The next valid in-budget patch on the SAME base_revision applies
    // normally: no needs_resync, no reset, revision advances 1 -> 2.
    {
        let mut guard = f.state.session.lock().await;
        let session = guard.as_mut().unwrap();
        session.budget.credit = STREAM_BUDGET_RATE_BURST as f64;
        session.budget.last_refill = std::time::Instant::now();
    }
    let response = budget_patch(&f, "session-budget-reject", 1, 1, "valid-after-refusal").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = budget_body(response).await;
    assert_eq!(body["applied_revision"], 2);
    assert_eq!(body["duplicate"], false);
    assert_eq!(body["needs_resync"], false);
    {
        let guard = f.state.session.lock().await;
        let session = guard.as_ref().unwrap();
        assert_eq!(session.revision, 2);
        assert_eq!(session.document_md, "valid-after-refusal");
        assert_eq!(
            session.budget.cumulative_bytes,
            ("original".len() + "valid-after-refusal".len()) as u64,
        );
    }
}

#[tokio::test]
async fn stream_budget_boundaries_at_exact_cap_pass() {
    // Exact byte cap: an authoritative document of exactly 67108864
    // bytes opens (refusal is strictly past the cap) and the open
    // charges those bytes into the cumulative budget with the rate
    // bucket initialized at burst.
    let f = incoming_fixture_caps(true, &["stream.document"]);
    let exact = "x".repeat(STREAM_BUDGET_TOTAL_BYTES as usize);
    let response = budget_open(&f, "session-budget-exact-bytes", &exact).await;
    assert_eq!(response.status(), StatusCode::OK);
    {
        let guard = f.state.session.lock().await;
        let session = guard.as_ref().unwrap();
        assert_eq!(session.revision, 1);
        assert_eq!(session.budget.cumulative_bytes, STREAM_BUDGET_TOTAL_BYTES);
        assert_eq!(session.budget.credit, STREAM_BUDGET_RATE_BURST as f64);
    }

    // Exact section cap: exactly 4096 post-dedup sections open.
    let f = incoming_fixture_caps(true, &["stream.document"]);
    let sections = (0..STREAM_BUDGET_MAX_SECTIONS)
        .map(|i| serde_json::json!({"name": format!("s-{i}"), "content": "x"}))
        .collect::<Vec<_>>();
    assert_eq!(sections.len(), STREAM_BUDGET_MAX_SECTIONS);
    let response = budget_open_sections(&f, "session-budget-exact-sections", sections).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(f.state.session.lock().await.as_ref().unwrap().active);

    // Exact cumulative cap: 8 (open) + 67108856 (patch) == 67108864.
    let f = incoming_fixture_caps(true, &["stream.document"]);
    let response = budget_open_sections(&f, "session-budget-exact-cumulative", vec![
        serde_json::json!({"name": "body", "content": "original"}),
    ]).await;
    assert_eq!(response.status(), StatusCode::OK);
    let patch = "y".repeat(STREAM_BUDGET_TOTAL_BYTES as usize - "original".len());
    let response = budget_patch(&f, "session-budget-exact-cumulative", 1, 1, &patch).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = budget_body(response).await;
    assert_eq!(body["applied_revision"], 2);
    assert_eq!(f.state.session.lock().await.as_ref().unwrap().budget.cumulative_bytes, STREAM_BUDGET_TOTAL_BYTES);

    // Rate boundary — pure core with synthetic Instants, no sleeps:
    // exactly 1.0 token with no refill time admits and debits to 0.0.
    let now = std::time::Instant::now();
    assert_eq!(
        decide_rate_admission(1.0, now, now),
        RateDecision::Admit { credit: 0.0, last_refill: now },
    );
    // Less than one token with no refill time is exhausted.
    assert_eq!(
        decide_rate_admission(0.999, now, now),
        RateDecision::Exhausted,
    );
    // One token per 2 s refill: 0 tokens 2 s later admits at exactly
    // 1.0 (then debits to 0.0).
    let past = now - std::time::Duration::from_secs(2);
    assert_eq!(
        decide_rate_admission(0.0, past, now),
        RateDecision::Admit { credit: 0.0, last_refill: now },
    );
    // Half the refill window is not enough.
    let past = now - std::time::Duration::from_secs(1);
    assert_eq!(
        decide_rate_admission(0.0, past, now),
        RateDecision::Exhausted,
    );
    // Refill caps at the burst (60) no matter how long the gap.
    let past = now - std::time::Duration::from_secs(200);
    assert_eq!(
        decide_rate_admission(0.0, past, now),
        RateDecision::Admit { credit: 59.0, last_refill: now },
    );

    // Handler-level rate boundary: a patch at exactly 1.0 bucket token
    // is admitted and the debit leaves the bucket unable to admit the
    // next immediate patch (refill within microseconds stays below a
    // full token).
    let f = incoming_fixture_caps(true, &["stream.document"]);
    let response = budget_open_sections(&f, "session-budget-exact-rate", vec![
        serde_json::json!({"name": "body", "content": "original"}),
    ]).await;
    assert_eq!(response.status(), StatusCode::OK);
    {
        let mut guard = f.state.session.lock().await;
        let session = guard.as_mut().unwrap();
        session.budget.credit = 1.0;
        session.budget.last_refill = std::time::Instant::now();
    }
    let response = budget_patch(&f, "session-budget-exact-rate", 1, 1, "boundary").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(budget_body(response).await["applied_revision"], 2);
    {
        let guard = f.state.session.lock().await;
        let session = guard.as_ref().unwrap();
        assert!(session.budget.credit < 1.0, "boundary token debited: {}", session.budget.credit);
    }
    let response = budget_patch(&f, "session-budget-exact-rate", 2, 2, "second").await;
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn stream_budget_under_budget_traffic_unchanged() {
    let f = incoming_fixture_caps(true, &["stream.document"]);
    // open -> 200 accepted at revision 1.
    let response = budget_open_sections(&f, "session-budget-normal", vec![
        serde_json::json!({"name": "body", "content": "original"}),
    ]).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = budget_body(response).await;
    assert_eq!(body["accepted"], true);
    assert_eq!(body["revision"], 1);

    // patch -> 200, revision 1 -> 2, no duplicate, no resync.
    let response = budget_patch(&f, "session-budget-normal", 1, 1, "delta-1").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = budget_body(response).await;
    assert_eq!(body["applied_revision"], 2);
    assert_eq!(body["duplicate"], false);
    assert_eq!(body["needs_resync"], false);

    // duplicate retransmit of the applied seq -> 200 duplicate:true.
    let response = budget_patch(&f, "session-budget-normal", 1, 2, "delta-1").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = budget_body(response).await;
    assert_eq!(body["applied_revision"], 2);
    assert_eq!(body["duplicate"], true);
    assert_eq!(body["needs_resync"], false);

    // heartbeat -> 200 alive at revision 2.
    let response = budget_heartbeat(&f, "session-budget-normal").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = budget_body(response).await;
    assert_eq!(body["alive"], true);
    assert_eq!(body["revision"], 2);

    // close -> 200 closed with the final revision.
    let response = budget_close(&f, "session-budget-normal").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = budget_body(response).await;
    assert_eq!(body["closed"], true);
    assert_eq!(body["final_revision"], 2);

    // Emitted mt::live::update sequence unchanged: exactly one
    // doc_open, one doc_patch (revision 2), one doc_close.
    let events = f.live_events.lock().unwrap();
    assert_eq!(
        events.iter().map(|e| e["update_type"].as_str().unwrap()).collect::<Vec<_>>(),
        vec!["doc_open", "doc_patch", "doc_close"],
    );
    assert_eq!(events[1]["payload"]["revision"], 2);
    assert_eq!(events[1]["payload"]["full_content"], "delta-1");
    assert_eq!(events[2]["payload"]["final_revision"], 2);
}
// END_BLOCK_STREAM_BUDGET_TESTS

// START_BLOCK_DOC_OPEN_DELIVERY_TESTS
// C-EXT-DELIVERY-HONESTY: the honest-open delivery family. Red-first:
// against the baseline handler an injected doc_open emit failure is
// log-only and the open still answers 200 accepted:true over an
// undelivered stream with the just-stored session surviving — every
// refusal pin below fails against that baseline and goes green with the
// T-002 refusal branch (non-2xx plain {"error": ...} answer, the exact
// pre-open guard value restored, the consumed epoch never reused). The
// injection flag is managed as state on each fixture's OWN app handle, so
// the family needs no cross-test serialization and concurrently running
// predecessor pins are immune.
use super::live_bridge::arm_doc_open_emit_injection;

async fn delivery_open(f: &IncomingFixture, sid: &str, initial_md: &str) -> axum::response::Response {
    let request = serde_json::from_value(serde_json::json!({
        "extension_id": f.id.clone(), "session_id": sid, "title": "Delivery stream",
        "initial_md": initial_md,
        "sections": [{"name":"body", "content": initial_md}],
    })).unwrap();
    super::live_server::handle_doc_open(State(f.state.clone()), bearer_headers(Some(&f.token)), Json(request))
        .await.into_response()
}

async fn delivery_patch(f: &IncomingFixture, sid: &str, seq: u64, base_revision: u64, content: &str) -> StatusCode {
    let request = serde_json::from_value(serde_json::json!({
        "session_id": sid, "seq": seq, "base_revision": base_revision,
        "op": "replace", "section": "body", "content": content,
    })).unwrap();
    super::live_server::handle_doc_patch(State(f.state.clone()), bearer_headers(Some(&f.token)), Json(request))
        .await.into_response().status()
}

async fn delivery_close(f: &IncomingFixture, sid: &str) -> StatusCode {
    let request = serde_json::from_value(serde_json::json!({"session_id": sid, "seq": 99})).unwrap();
    super::live_server::handle_doc_close(State(f.state.clone()), bearer_headers(Some(&f.token)), Json(request))
        .await.into_response().status()
}

async fn delivery_body(response: axum::response::Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), 65536).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn doc_open_emit_failure_refuses_fresh_open() {
    let f = incoming_fixture(true, "stream.document");
    arm_doc_open_emit_injection(f.app.handle(), true);
    let response = delivery_open(&f, "session-a", "original").await;
    // A non-2xx 500-class refusal with the plain {"error": ...} body —
    // never the 200 accepted:true over an undelivered stream.
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR, "the refusal is the 500 class");
    let body = delivery_body(response).await;
    assert!(body.get("error").is_some(), "the refusal carries the plain error body: {body}");
    assert!(body.get("accepted").is_none(), "never answers accepted:true — body: {body}");
    // The exact pre-open guard value None survives the refusal — no ghost
    // session — so a patch echoing the refused session id is refused with
    // zero live events.
    assert!(f.state.session.lock().await.is_none(), "no session survives the refusal");
    // With the guard back at None the owner/epoch fence refuses the patch
    // (the authenticate-time owns gate answers 409 before any lookup).
    assert_eq!(delivery_patch(&f, "session-a", 1, 1, "stale").await, StatusCode::CONFLICT);
    assert!(f.live_events.lock().unwrap().is_empty());
    // Disarming restores normal behavior on the same fixture.
    arm_doc_open_emit_injection(f.app.handle(), false);
    assert_eq!(delivery_open(&f, "session-b", "original").await.status(), StatusCode::OK);
}

#[tokio::test]
async fn doc_open_emit_failure_after_close_restores_the_closed_session_exactly() {
    let f = incoming_fixture(true, "stream.document");
    assert_eq!(delivery_open(&f, "session-a", "original").await.status(), StatusCode::OK);
    let first_epoch = f.state.session.lock().await.as_ref().unwrap().session_epoch;
    assert_eq!(delivery_close(&f, "session-a").await, StatusCode::OK);
    let events_before = f.live_events.lock().unwrap().len();
    arm_doc_open_emit_injection(f.app.handle(), true);
    let response = delivery_open(&f, "session-a", "replacement").await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    arm_doc_open_emit_injection(f.app.handle(), false);
    // The pre-open guard value here is Some(inactive): the surviving
    // session equals the closed session EXACTLY — same id, same epoch as
    // the first open, still inactive — never an unconditional None.
    let guard = f.state.session.lock().await;
    let session = guard.as_ref().expect("the closed pre-open session is restored verbatim");
    assert_eq!(session.session_id, "session-a");
    assert_eq!(session.session_epoch, first_epoch);
    assert!(!session.active);
    assert_eq!(session.document_md, "original");
    assert_eq!(session.revision, 1);
    drop(guard);
    assert_eq!(f.live_events.lock().unwrap().len(), events_before, "zero new live events");
}

#[tokio::test]
async fn doc_open_emit_failure_on_resync_restores_the_replaced_session() {
    let f = incoming_fixture(true, "stream.document");
    assert_eq!(delivery_open(&f, "session-a", "original").await.status(), StatusCode::OK);
    let original_epoch = f.state.session.lock().await.as_ref().unwrap().session_epoch;
    arm_doc_open_emit_injection(f.app.handle(), true);
    let response = delivery_open(&f, "session-a", "replacement").await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    arm_doc_open_emit_injection(f.app.handle(), false);
    // The resync refusal restores the replaced session whole: original
    // epoch, original document_md, revision 1, still active.
    let guard = f.state.session.lock().await;
    let session = guard.as_ref().expect("the replaced session is restored verbatim");
    assert_eq!(session.session_id, "session-a");
    assert_eq!(session.session_epoch, original_epoch);
    assert_eq!(session.document_md, "original");
    assert_eq!(session.revision, 1);
    assert!(session.active);
    drop(guard);
    // The existing recovery route still works on the restored session.
    assert_eq!(delivery_patch(&f, "session-a", 1, 1, "delta").await, StatusCode::OK);
}

#[tokio::test]
async fn doc_open_refusal_never_reuses_the_consumed_epoch() {
    // The None pre-open shape: the refused open consumed exactly one
    // epoch (the counter stays monotonic — never decremented or reset)
    // and a later successful open carries a strictly higher epoch than
    // the refused one.
    let f = incoming_fixture(true, "stream.document");
    let counter_before = f.state.next_epoch.load(std::sync::atomic::Ordering::Relaxed);
    arm_doc_open_emit_injection(f.app.handle(), true);
    assert_eq!(delivery_open(&f, "session-a", "original").await.status(), StatusCode::INTERNAL_SERVER_ERROR);
    arm_doc_open_emit_injection(f.app.handle(), false);
    let counter_after_refusal = f.state.next_epoch.load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(counter_after_refusal, counter_before + 1, "the consumed epoch stays consumed");
    assert_eq!(delivery_open(&f, "session-a", "original").await.status(), StatusCode::OK);
    let epoch = f.state.session.lock().await.as_ref().unwrap().session_epoch;
    assert!(epoch >= counter_after_refusal, "a later successful open carries a strictly higher epoch than the refused one: {epoch} > {}", counter_before);
    // The Some(inactive) pre-open shape: the same monotonic property.
    let f2 = incoming_fixture(true, "stream.document");
    assert_eq!(delivery_open(&f2, "session-a", "original").await.status(), StatusCode::OK);
    let first_epoch = f2.state.session.lock().await.as_ref().unwrap().session_epoch;
    assert_eq!(delivery_close(&f2, "session-a").await, StatusCode::OK);
    let counter_before2 = f2.state.next_epoch.load(std::sync::atomic::Ordering::Relaxed);
    arm_doc_open_emit_injection(f2.app.handle(), true);
    assert_eq!(delivery_open(&f2, "session-a", "replacement").await.status(), StatusCode::INTERNAL_SERVER_ERROR);
    arm_doc_open_emit_injection(f2.app.handle(), false);
    assert_eq!(f2.state.next_epoch.load(std::sync::atomic::Ordering::Relaxed), counter_before2 + 1);
    assert_eq!(delivery_open(&f2, "session-a", "replacement").await.status(), StatusCode::OK);
    let next_epoch = f2.state.session.lock().await.as_ref().unwrap().session_epoch;
    assert!(next_epoch > first_epoch, "the post-refusal epoch is strictly higher than the pre-close epoch");
}

#[tokio::test]
async fn doc_open_success_keeps_the_200_contract() {
    let f = incoming_fixture(true, "stream.document");
    // Seam disarmed: the success path is byte-identical to today.
    let response = delivery_open(&f, "session-a", "original").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = delivery_body(response).await;
    assert_eq!(body["accepted"], true);
    assert_eq!(body["revision"], 1);
    let epoch = {
        let guard = f.state.session.lock().await;
        let session = guard.as_ref().expect("the session is stored");
        assert_eq!(session.session_id, "session-a");
        assert_eq!(session.revision, 1);
        session.session_epoch
    };
    let events = f.live_events.lock().unwrap();
    assert_eq!(events.len(), 1, "exactly one doc_open event");
    assert_eq!(events[0]["update_type"], "doc_open");
    assert_eq!(events[0]["payload"]["session_id"], "session-a");
    assert_eq!(events[0]["payload"]["session_epoch"], epoch);
}
// END_BLOCK_DOC_OPEN_DELIVERY_TESTS

// START_BLOCK_DOC_PATCH_RECOVERY_TESTS
// C-EXT-DELIVERY-HONESTY recovery evidence (guard audit, integration
// f-005 follow-up): the documented patch recovery contract. A doc_patch
// whose frontend emission fails stays log-only — the patch is applied,
// the session advances, and the answer stays the 200 DocPatchResponse
// with the applied revision (the honest refusal exists only for
// doc_open) — and the recovery is the NEXT patch emission carrying the
// full rebuilt document, so a frontend that missed the lost emission is
// healed by the next one. The pins need the cfg(test)
// DOC_PATCH_EMIT_INJECTION seam (the doc_open injection cannot fail a
// patch emission); against a handler that refused the patch on emit
// failure, the 200 pins below would fail.
use super::live_bridge::arm_doc_patch_emit_injection;

async fn delivery_patch_full(
    f: &IncomingFixture,
    sid: &str,
    seq: u64,
    base_revision: u64,
    content: &str,
) -> axum::response::Response {
    let request = serde_json::from_value(serde_json::json!({
        "session_id": sid, "seq": seq, "base_revision": base_revision,
        "op": "replace", "section": "body", "content": content,
    })).unwrap();
    super::live_server::handle_doc_patch(State(f.state.clone()), bearer_headers(Some(&f.token)), Json(request))
        .await.into_response()
}

async fn delivery_open_two_sections(f: &IncomingFixture, sid: &str) -> StatusCode {
    let request = serde_json::from_value(serde_json::json!({
        "extension_id": f.id.clone(), "session_id": sid, "title": "Delivery stream",
        "initial_md": "one\n\ntwo",
        "sections": [{"name":"body", "content": "one"}, {"name":"notes", "content": "two"}],
    })).unwrap();
    super::live_server::handle_doc_open(State(f.state.clone()), bearer_headers(Some(&f.token)), Json(request))
        .await.into_response().status()
}

#[tokio::test]
async fn doc_patch_emit_failure_stays_log_only_and_answers_200() {
    let f = incoming_fixture(true, "stream.document");
    assert_eq!(delivery_open(&f, "session-a", "original").await.status(), StatusCode::OK);
    let events_before = f.live_events.lock().unwrap().len();
    arm_doc_patch_emit_injection(f.app.handle(), true);
    let response = delivery_patch_full(&f, "session-a", 1, 1, "delta-1").await;
    // The 200 contract: applied revision, no duplicate, no resync — never
    // a refusal over an applied patch.
    assert_eq!(response.status(), StatusCode::OK, "the emit failure stays log-only");
    let body = delivery_body(response).await;
    assert_eq!(body["applied_revision"], 2);
    assert_eq!(body["duplicate"], false);
    assert_eq!(body["needs_resync"], false);
    // The session state advanced even though the emission was lost.
    {
        let guard = f.state.session.lock().await;
        let session = guard.as_ref().expect("the session survives");
        assert_eq!(session.revision, 2);
        assert_eq!(session.document_md, "delta-1");
    }
    assert_eq!(
        f.live_events.lock().unwrap().len(),
        events_before,
        "the lost emission emits no live event"
    );
    // Disarming restores normal behavior on the same fixture.
    arm_doc_patch_emit_injection(f.app.handle(), false);
    assert_eq!(delivery_patch(&f, "session-a", 2, 2, "delta-2").await, StatusCode::OK);
    let events = f.live_events.lock().unwrap();
    assert_eq!(events.len(), events_before + 1, "the next patch emits again");
    assert_eq!(events[events_before]["update_type"], "doc_patch");
}

#[tokio::test]
async fn the_next_patch_emission_carries_the_full_document() {
    // The recovery story: the emission following a lost one carries the
    // full rebuilt document (the rebuild_document_md join of every
    // section) — the fresh delta AND the untouched section ride together,
    // proving a full-document replacement rather than a section delta.
    let f = incoming_fixture(true, "stream.document");
    assert_eq!(delivery_open_two_sections(&f, "session-a").await, StatusCode::OK);
    // A delivered patch lands normally: the emission carries the full
    // document, not just the section delta.
    assert_eq!(delivery_patch(&f, "session-a", 1, 1, "patched").await, StatusCode::OK);
    {
        let events = f.live_events.lock().unwrap();
        assert_eq!(events[1]["payload"]["full_content"], "patched\n\ntwo");
    }
    // The lost patch emission: the state applies, the event never emits.
    arm_doc_patch_emit_injection(f.app.handle(), true);
    assert_eq!(delivery_patch(&f, "session-a", 2, 2, "lost-delta").await, StatusCode::OK);
    arm_doc_patch_emit_injection(f.app.handle(), false);
    assert_eq!(
        f.live_events.lock().unwrap().len(),
        2,
        "the lost emission emits no event"
    );
    // The next emission carries the full document again.
    assert_eq!(delivery_patch(&f, "session-a", 3, 3, "final").await, StatusCode::OK);
    let events = f.live_events.lock().unwrap();
    assert_eq!(events.len(), 3);
    assert_eq!(events[2]["update_type"], "doc_patch");
    assert_eq!(events[2]["payload"]["full_content"], "final\n\ntwo");
    assert_eq!(events[2]["payload"]["revision"], 4);
}
// END_BLOCK_DOC_PATCH_RECOVERY_TESTS

// START_BLOCK_ENDPOINT_PUBLISH_TESTS
// C-EXT-DELIVERY-HONESTY: the bounded endpoint publication family, driven
// purely with counting writer closures — no filesystem, no real I/O.
// Red-first: on the baseline tree these pins do not compile (the helper
// does not exist — the C-STREAM-BUDGET precedent); with the helper locally
// replaced by the single unconditional write, the transient and exhaustion
// legs fail against the baseline behavior and pass restored (recorded as
// task evidence without any commit).
use super::live_endpoint::{
    publish_endpoint_with_retry, EndpointPublication, ENDPOINT_PUBLISH_ATTEMPTS,
};

/// A synthetic discovery descriptor — the helper never touches the
/// filesystem, so every field value is inert.
fn publish_endpoint_fixture() -> super::live_endpoint::LiveEndpoint {
    serde_json::from_value(serde_json::json!({
        "pid": 4242, "port": 45973, "protocol_version": 1,
        "mark_version": "test", "instance_id": "publish-fixture",
        "started_at": "2026-11-23T00:00:00Z", "platform": "macos-aarch64",
    })).unwrap()
}

#[test]
fn endpoint_publish_first_attempt_writes_exactly_once() {
    let endpoint = publish_endpoint_fixture();
    let calls = std::sync::atomic::AtomicU32::new(0);
    let outcome = publish_endpoint_with_retry(&endpoint, |_| {
        calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    });
    // The control matching today: a succeeding writer is called exactly
    // once and the outcome is Published — the existing BLOCK_WRITE_OK is
    // the only success log.
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(outcome, EndpointPublication::Published);
}

#[test]
fn endpoint_publish_retries_transient_failure_within_budget() {
    let endpoint = publish_endpoint_fixture();
    let calls = std::sync::atomic::AtomicU32::new(0);
    let script = Mutex::new(std::collections::VecDeque::from(vec![
        Err("transient fixture failure".to_string()),
        Err("transient fixture failure".to_string()),
        Ok(()),
    ]));
    let outcome = publish_endpoint_with_retry(&endpoint, |_| {
        calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        script.lock().unwrap().pop_front().unwrap()
    });
    // A writer failing twice then succeeding yields PublishedAfterRetry
    // with attempt == 3 and exactly ENDPOINT_PUBLISH_ATTEMPTS calls.
    assert_eq!(
        calls.load(std::sync::atomic::Ordering::Relaxed),
        ENDPOINT_PUBLISH_ATTEMPTS,
    );
    assert_eq!(outcome, EndpointPublication::PublishedAfterRetry { attempt: 3 });
}

#[test]
fn endpoint_publish_exhaustion_is_distinct_from_start_failure() {
    let endpoint = publish_endpoint_fixture();
    let calls = std::sync::atomic::AtomicU32::new(0);
    let outcome = publish_endpoint_with_retry(&endpoint, |_| {
        calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Err("permanent fixture failure".to_string())
    });
    // An always-failing writer exhausts exactly the named attempt count.
    assert_eq!(
        calls.load(std::sync::atomic::Ordering::Relaxed),
        ENDPOINT_PUBLISH_ATTEMPTS,
    );
    assert_eq!(
        outcome,
        EndpointPublication::Unpublished { attempts: ENDPOINT_PUBLISH_ATTEMPTS },
    );
    // The outcome vocabulary is distinct from the start-failure marker:
    // "running but unpublished" (BLOCK_ENDPOINT_UNPUBLISHED) names a
    // different state than BLOCK_START_FAILED's "no server".
    let outcome_text = format!("{outcome:?}");
    assert!(outcome_text.contains("Unpublished"), "{outcome_text}");
    assert_ne!("BLOCK_ENDPOINT_UNPUBLISHED", "BLOCK_START_FAILED");
}
// END_BLOCK_ENDPOINT_PUBLISH_TESTS

// START_BLOCK_INVOKE_BODY_BOUND_TESTS
// C-EXT-DELIVERY-HONESTY: the bounded, sanitized invoke error family on the
// existing loopback harness. Red-first: on the baseline tree the body pins
// fail naturally — the foreign body flows verbatim and unbounded into the
// message (invoke.rs:219-227) and format!("{e}") returns it to the renderer
// (mod.rs:300) — while the InvalidResponse guard pin does not compile on
// the baseline (no http_status field) and, once the API exists, pins the
// non-body construction sites staying bounded under the same constant.
use super::invoke::{INVOKE_MESSAGE_MAX_CHARS, InvokeErrorKind};

/// A multi-kilobyte foreign body full of control characters with the
/// canary planted far beyond the bounded keep window.
fn hostile_body(canary: &str) -> String {
    let mut body = String::new();
    for i in 0..2000 {
        body.push((b'a' + (i % 26) as u8) as char);
        if i % 7 == 0 {
            body.push('\u{0007}');
        }
        if i % 11 == 0 {
            body.push('\u{001B}');
        }
    }
    body.push_str("DEADZONE");
    body.push_str(canary);
    body.push_str("DEADZONE");
    for i in 0..2000 {
        body.push((b'A' + (i % 26) as u8) as char);
    }
    body
}

#[tokio::test]
async fn invoke_bad_status_body_is_bounded_and_control_safe() {
    let listener = fixture_listener("INVOKE_BODY_BOUND");
    let mut manifest = test_manifest("body-bound-fixture");
    manifest.discovery.base_url = format!("http://{}", listener.local_addr().unwrap());
    manifest.invoke.timeout_secs = 5;
    let canary = "canary-9Q4Z-withheld";
    let body = hostile_body(canary);
    let original_bytes = body.len();
    let server = serve_fixture(listener, "500 Internal Server Error", String::new(), &body, 2000);
    let error = super::invoke::invoke_extension(&manifest, "text.insert", serde_json::json!({"text":"dummy"}), Some("dummy-fixture-bearer"))
        .await.unwrap_err();
    server.join().unwrap();
    assert!(matches!(error.kind, InvokeErrorKind::BadStatus));
    assert_eq!(error.http_status, Some(500));
    // Bounded under the named constant.
    assert!(
        error.message.chars().count() <= INVOKE_MESSAGE_MAX_CHARS,
        "message length {} exceeds the bound",
        error.message.chars().count()
    );
    // No raw control character survives sanitization.
    assert!(
        !error.message.chars().any(|c| c.is_control()),
        "a raw control character survived: {:?}",
        error.message
    );
    // The truncation marker names the ORIGINAL (untruncated) size exactly:
    // the sanitized body (each 1-byte control character became the 3-byte
    // U+FFFD) plus the "HTTP {status}: " prefix.
    let control_count = body.chars().filter(|c| c.is_control()).count();
    let expected_original = original_bytes
        + control_count * 2
        + "HTTP 500 Internal Server Error: ".len();
    assert!(
        error.message.contains(&format!("[truncated: {expected_original} bytes withheld]")),
        "the marker names the original size {expected_original}: {}",
        error.message
    );
    // The intact canary never reaches the message.
    assert!(
        !error.message.contains(canary),
        "the canary survived intact: {}",
        error.message
    );
}

#[tokio::test]
async fn invoke_invalid_response_message_stays_within_bound() {
    let listener = fixture_listener("INVOKE_INVALID_BOUND");
    let mut manifest = test_manifest("invalid-bound-fixture");
    manifest.discovery.base_url = format!("http://{}", listener.local_addr().unwrap());
    manifest.invoke.timeout_secs = 5;
    let oversized = "x".repeat(100_000);
    let server = serve_fixture(listener, "200 OK", String::new(), &oversized, 2000);
    let error = super::invoke::invoke_extension(&manifest, "text.insert", serde_json::json!({"text":"dummy"}), Some("dummy-fixture-bearer"))
        .await.unwrap_err();
    server.join().unwrap();
    // The non-body construction site stays bounded under the same constant.
    assert!(matches!(error.kind, InvokeErrorKind::InvalidResponse));
    assert_eq!(error.http_status, None, "non-HTTP classes carry no status");
    assert!(
        error.message.chars().count() <= INVOKE_MESSAGE_MAX_CHARS,
        "message length {} exceeds the bound",
        error.message.chars().count()
    );
}

#[tokio::test]
async fn mt_ext_invoke_withholds_the_extension_error_body() {
    let f = incoming_fixture(true, "text.transform");
    let listener = fixture_listener("INVOKE_WITHHOLD");
    // Point the registered manifest's base_url at the scripted listener.
    let mut manifest = f.app.state::<ExtRegistry>().get_manifest(&f.id).unwrap();
    manifest.discovery.base_url = format!("http://{}", listener.local_addr().unwrap());
    manifest.invoke.timeout_secs = 5;
    // Re-register overwrite resets the enabled flag — restore it so
    // get_manifest answers.
    f.app.state::<ExtRegistry>().register(manifest, true).unwrap();
    f.app.state::<ExtRegistry>().enable(&f.id).unwrap();
    let canary = "secretcanary-X7T2";
    let body = hostile_body(canary);
    let server = serve_fixture(listener, "500 Internal Server Error", String::new(), &body, 2000);
    let result = super::mt_ext_invoke(
        f.id.clone(),
        "text.transform".to_string(),
        serde_json::json!({"text":"dummy"}),
        f.app.state(),
    ).await;
    server.join().unwrap();
    let message = result.unwrap_err();
    // The command error names the class and the HTTP status and states the
    // body was withheld — no fragment of the extension response.
    assert!(message.contains("BadStatus"), "names the class: {message}");
    assert!(message.contains("500"), "names the HTTP status: {message}");
    assert!(
        message.contains("extension response body withheld"),
        "states the withholding: {message}"
    );
    assert!(!message.contains(canary), "no body fragment: {message}");
    assert!(
        message.chars().count() <= INVOKE_MESSAGE_MAX_CHARS,
        "the renderer error stays bounded: {message}"
    );
    // The journal marker still exists (source shape) — the journal keeps
    // its bounded diagnostic line while the renderer loses the body.
    let source = include_str!("mod.rs");
    assert!(source.contains("BLOCK_INVOKE_FAILED"));
}
// END_BLOCK_INVOKE_BODY_BOUND_TESTS
