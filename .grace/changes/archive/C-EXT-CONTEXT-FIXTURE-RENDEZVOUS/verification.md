# Extension context fixture rendezvous verification

The change makes the context fixture observe the existing responder counter and release its gate on scope exit. The test waits for the fixture responder to receive the request before it attempts cancellation, so a failed assertion cannot leave the fixture hanging.

The acceptance criterion requires that the request reaches its responder before disable, that the pending read is fenced promptly, and that the fixture is always released. The must-pass command runs the `m045_ext::tests::context_` Rust tests through `tools/run-rust-tests.mjs`. The durable scope is M-045 with verification anchor V-M-045.

The candidate's full regression passed these commands on the frozen 2.9.2 candidate; the release-train acceptance journal records the per-condition evidence.

Retired unimplemented (2026-12-17): C-REMOVE-LOCAL-SERVER deletes the extension host and its context test, the only target of this change, so the bundle is archived as superseded.
