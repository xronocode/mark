// FILE: src-tauri/src/m001_editor_windows.rs
// START_MODULE_CONTRACT
//   PURPOSE: M-001 owns native editor registration and lifetime validation.
//   SCOPE: Map editor labels to a runtime lifetime and a stable session identity.
//          Auxiliary windows and stale callbacks have no editor authority.
//   DEPENDS: std synchronization, rand, tauri, tokio.
//   LINKS: .grace/graph/runtime.xml M-001; V-M-001; C-EDITOR-MULTIWINDOW T-001.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   EditorWindows - Managed registry of pending and ready editor lifetimes.
//   EditorTarget - Opaque address for a particular registered editor lifetime.
//   EditorTarget::label - Native label for an explicitly addressed event.
//   EditorWindows::register_primary - Reserve the configured initial editor.
//   EditorWindows::reserve_editor - Reserve a fresh label for a secondary editor.
//   EditorWindows::target - Resolve a native label to its registered lifetime.
//   EditorWindows::mark_ready - Accept readiness from the current lifetime.
//   EditorWindows::remove - Release only the supplied lifetime.
//   EditorWindows::ready_target - Resolve a label only after listener readiness.
//   EditorWindows::attention_target - Select the last focused live editor for app attention.
//   focus_editor_for_attention - Show and focus the selected editor for an app-wide shortcut.
//   EditorTarget::emit_private - Emit only to the current, ready editor lifetime.
//   track_window - Release the registered lifetime on native destruction.
//   apply_editor_chrome - Apply the shared platform editor title bar setup.
//   create_editor_window - Build a reserved editor from the configured template.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   LAST_CHANGE: Add a lifecycle registry for C-EDITOR-MULTIWINDOW T-001.
// END_CHANGE_SUMMARY

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};

use tauri::{
    AppHandle, Emitter, EventTarget, Manager, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct EditorTarget {
    label: String,
    lifetime: u128,
}

impl EditorTarget {
    pub(crate) fn label(&self) -> &str {
        &self.label
    }

    pub(crate) fn emit_private<S: serde::Serialize + Clone>(
        &self,
        app: &AppHandle,
        event: &str,
        payload: S,
    ) -> tauri::Result<()> {
        let windows = app.state::<EditorWindows>();
        if windows.ready_target(self.label()).as_ref() == Some(self) {
            app.emit_to(EventTarget::webview_window(self.label()), event, payload)?;
        }
        Ok(())
    }
}

struct EditorRegistration {
    target: EditorTarget,
    session_id: u128,
    focus_order: u64,
    ready: bool,
}

#[derive(Default)]
pub(crate) struct EditorWindows {
    entries: Mutex<HashMap<String, EditorRegistration>>,
    focus_sequence: AtomicU64,
}

impl EditorWindows {
    fn entries(&self) -> MutexGuard<'_, HashMap<String, EditorRegistration>> {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn register_primary(&self) -> Option<EditorTarget> {
        self.register("main", None)
    }

    pub(crate) fn reserve_editor(&self, restored_session: Option<u128>) -> Option<EditorTarget> {
        let label = format!("editor-{:032x}", rand::random::<u128>());
        self.register(&label, restored_session)
    }

    fn register(&self, label: &str, restored_session: Option<u128>) -> Option<EditorTarget> {
        let is_editor = label == "main"
            || label.strip_prefix("editor-").is_some_and(|id| {
                id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
            });
        if !is_editor {
            return None;
        }
        let target = EditorTarget {
            label: label.into(),
            lifetime: rand::random(),
        };
        let session_id = restored_session.unwrap_or_else(rand::random);
        let mut entries = self.entries();
        if entries.contains_key(label)
            || entries.values().any(|entry| entry.session_id == session_id)
        {
            return None;
        }
        entries.insert(
            label.into(),
            EditorRegistration {
                target: target.clone(),
                session_id,
                focus_order: 0,
                ready: false,
            },
        );
        Some(target)
    }

    pub(crate) fn target(&self, label: &str) -> Option<EditorTarget> {
        self.entries().get(label).map(|entry| entry.target.clone())
    }

    pub(crate) fn ready_target(&self, label: &str) -> Option<EditorTarget> {
        let entries = self.entries();
        let entry = entries.get(label)?;
        entry.ready.then(|| entry.target.clone())
    }

    pub(crate) fn mark_ready(&self, target: &EditorTarget) -> bool {
        let mut entries = self.entries();
        let Some(entry) = entries.get_mut(target.label()) else {
            return false;
        };
        if entry.target != *target {
            return false;
        }
        entry.ready = true;
        true
    }

    fn record_focus(&self, target: &EditorTarget) {
        let mut entries = self.entries();
        if let Some(entry) = entries
            .get_mut(target.label())
            .filter(|entry| entry.target == *target)
        {
            entry.focus_order = self.focus_sequence.fetch_add(1, Ordering::Relaxed) + 1;
        }
    }

    pub(crate) fn attention_target(&self) -> Option<EditorTarget> {
        self.entries()
            .values()
            .filter(|entry| entry.ready)
            .max_by_key(|entry| {
                (
                    entry.focus_order,
                    entry.target.label() == "main",
                    entry.target.label(),
                )
            })
            .map(|entry| entry.target.clone())
    }

    pub(crate) fn remove(&self, target: &EditorTarget) {
        let mut entries = self.entries();
        if entries
            .get(target.label())
            .is_some_and(|entry| entry.target == *target)
        {
            entries.remove(target.label());
        }
    }
}

pub(crate) fn track_window(window: &WebviewWindow, target: EditorTarget) {
    let app = window.app_handle().clone();
    app.state::<crate::m013b::SecurityCtx>()
        .register_editor(&target);
    window.on_window_event(move |event| {
        let windows = app.state::<EditorWindows>();
        match event {
            WindowEvent::Focused(true) => windows.record_focus(&target),
            WindowEvent::Destroyed => {
                if windows.target(target.label()).as_ref() == Some(&target) {
                    app.state::<crate::m058_window_effects::WindowEffectsState>()
                        .remove(target.label());
                    windows.remove(&target);
                    app.state::<crate::m013b::SearchRegistry>()
                        .cancel_owner(&target);
                    app.state::<crate::m013b::WatchRegistry>()
                        .remove_owner(&target);
                    app.state::<crate::m013b::SecurityCtx>()
                        .remove_editor(&target);
                }
            }
            _ => {}
        }
    });
}

pub(crate) fn focus_editor_for_attention<R: tauri::Runtime>(app: &AppHandle<R>) {
    let windows = app.state::<EditorWindows>();
    if let Some(window) = windows
        .attention_target()
        .and_then(|target| app.get_webview_window(target.label()))
    {
        let _ = window.show();
        if window.is_minimized().unwrap_or(false) {
            let _ = window.unminimize();
        }
        let _ = window.set_focus();
    }
}

pub(crate) fn apply_editor_chrome(window: &WebviewWindow) {
    // "Visible" mode gives us NSFullSizeContentViewWindowMask
    // (content extends behind titlebar) without crash on macOS 26.
    // We make the titlebar transparent post-creation so HTML
    // content shows through — equivalent to "Overlay" but safe
    // because the WKWebView is already initialized.
    #[cfg(target_os = "macos")]
    {
        use cocoa::base::id;
        use objc::{msg_send, sel, sel_impl};
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        match window.window_handle() {
            Ok(wh) => {
                if let RawWindowHandle::AppKit(appkit) = wh.as_raw() {
                    let ns_view: id = appkit.ns_view.as_ptr() as id;
                    unsafe {
                        let ns_win: id = msg_send![ns_view, window];

                        let _: () = msg_send![
                            ns_win,
                            setTitlebarAppearsTransparent: cocoa::base::YES
                        ];

                        let sel_draws: objc::runtime::Sel = sel!(drawsBackground);
                        let content_view: id = msg_send![ns_win, contentView];
                        let subviews: id = msg_send![content_view, subviews];
                        let sv_count: usize = msg_send![subviews, count];
                        let ns_num_cls = objc::runtime::Class::get("NSNumber").expect("NSNumber");
                        let no_val: id = msg_send![
                            ns_num_cls,
                            numberWithBool: cocoa::base::NO
                        ];
                        let key: id = msg_send![
                            objc::runtime::Class::get("NSString")
                                .expect("NSString"),
                            stringWithUTF8String:
                                b"drawsBackground\0".as_ptr()
                        ];
                        for i in 0..sv_count {
                            let sv: id = msg_send![subviews, objectAtIndex: i];
                            let responds: cocoa::base::BOOL = msg_send![
                                sv,
                                respondsToSelector: sel_draws
                            ];
                            if responds != cocoa::base::NO {
                                let _: () = msg_send![
                                    sv,
                                    setValue: no_val
                                    forKey: key
                                ];
                            }
                        }
                    }
                    safe_eprintln!(
                        "[m001][titlebar]\
                         [BLOCK_TITLEBAR_TRANSPARENT_OVERLAY_OK]"
                    );
                }
            }
            Err(e) => {
                safe_eprintln!(
                    "[m001][titlebar]\
                     [BLOCK_TITLEBAR_FAILED reason={e}]"
                );
            }
        }
    }
    crate::m058_window_effects::apply_editor_mica(window);
}

// Keep the caller asynchronous. Windows cannot synchronously create a
// WebView2 window inside a native menu, callback, or IPC handler.
pub(crate) async fn create_editor_window(
    app: AppHandle,
    restored_session: Option<u128>,
) -> Result<EditorTarget, String> {
    let mut template = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .cloned()
        .ok_or("missing editor window template")?;
    let windows = app.state::<EditorWindows>();
    let target = windows
        .reserve_editor(restored_session)
        .ok_or("editor reservation conflicts with a live session")?;
    template.label = target.label().to_owned();
    template.visible = false;
    let (complete, result) = tokio::sync::oneshot::channel();
    let build_app = app.clone();
    let build_target = target.clone();
    let scheduled = app.run_on_main_thread(move || {
        let built = (|| {
            let window = WebviewWindowBuilder::from_config(&build_app, &template)?.build()?;
            track_window(&window, build_target.clone());
            apply_editor_chrome(&window);
            if let Err(error) = window.show() {
                let _ = window.destroy();
                return Err(error);
            }
            Ok(window)
        })();
        if let Err(unclaimed) = complete.send(built) {
            if let Ok(window) = unclaimed {
                let _ = window.destroy();
            }
            build_app.state::<EditorWindows>().remove(&build_target);
        }
    });

    let outcome = match scheduled {
        Ok(()) => result
            .await
            .map_err(|_| "editor creation was interrupted".to_string())
            .and_then(|built: tauri::Result<WebviewWindow>| {
                built.map(|_| ()).map_err(|error| error.to_string())
            }),
        Err(error) => Err(error.to_string()),
    };
    if let Err(error) = outcome {
        windows.remove(&target);
        return Err(error);
    }
    Ok(target)
}

#[cfg(test)]
mod registry {
    use super::*;

    const EXTRA: &str = "editor-00000000000000000000000000000002";

    #[test]
    fn both_capability_variants_admit_the_editor_namespace_and_settings() {
        for capability in [
            include_str!("../capabilities/default.json"),
            include_str!("../capabilities/mas.json"),
        ] {
            let config: serde_json::Value = serde_json::from_str(capability).unwrap();
            assert_eq!(
                config["windows"],
                serde_json::json!(["main", "editor-*", "settings"])
            );
        }
    }

    #[test]
    fn system_window_templates_keep_the_same_editor_minimum_size() {
        for template in [
            include_str!("../tauri.conf.json"),
            include_str!("../tauri.windows.conf.json"),
        ] {
            let config: serde_json::Value = serde_json::from_str(template).unwrap();
            let windows = config["app"]["windows"].as_array().unwrap();
            assert_eq!(windows.len(), 1);
            assert_eq!(windows[0]["label"], "main");
            assert_eq!(windows[0]["minWidth"], 600);
            assert_eq!(windows[0]["minHeight"], 400);
        }
    }

    #[test]
    fn auxiliary_windows_have_no_editor_registration() {
        let windows = EditorWindows::default();
        for auxiliary in ["settings", "settings-dev", "editor-settings", ""] {
            assert!(windows.register(auxiliary, None).is_none());
            assert!(windows.target(auxiliary).is_none());
        }
    }

    #[test]
    fn live_editors_have_independent_lifetimes_and_sessions() {
        let windows = EditorWindows::default();
        let main = windows.register_primary().unwrap();
        let extra = windows.register(EXTRA, None).unwrap();
        assert_ne!(main.lifetime, extra.lifetime);
        {
            let entries = windows.entries();
            assert_ne!(entries["main"].session_id, entries[EXTRA].session_id);
        }
        assert!(windows.register_primary().is_none());
        assert!(windows.ready_target(EXTRA).is_none());
        assert!(windows.mark_ready(&extra));
        assert_eq!(windows.ready_target(EXTRA), Some(extra));
        assert!(windows.ready_target("main").is_none());
        assert!(windows.entries()[EXTRA].ready);
        assert!(!windows.entries()["main"].ready);
    }

    #[test]
    fn app_attention_can_use_last_focus_without_redirecting_explicit_menu_targets() {
        let windows = EditorWindows::default();
        let main = windows.register_primary().unwrap();
        let extra = windows.register(EXTRA, None).unwrap();
        windows.mark_ready(&main);
        windows.record_focus(&extra);
        assert_eq!(windows.attention_target(), Some(main.clone()));
        windows.mark_ready(&extra);
        assert_eq!(windows.attention_target(), Some(extra.clone()));

        assert_eq!(windows.ready_target("main"), Some(main.clone()));
        assert!(windows.ready_target("settings").is_none());
        windows.remove(&extra);
        windows.record_focus(&extra);
        assert_eq!(windows.attention_target(), Some(main));
    }

    #[test]
    fn failed_creations_release_only_their_own_reservation() {
        let windows = EditorWindows::default();
        let main = windows.register_primary().unwrap();
        windows.mark_ready(&main);
        let failed = windows.register(EXTRA, Some(17)).unwrap();
        assert!(!windows.entries()[EXTRA].ready);
        windows.remove(&failed);
        assert!(windows.target(EXTRA).is_none());
        assert_eq!(windows.target("main"), Some(main));
    }

    #[test]
    fn a_reused_label_and_session_do_not_accept_stale_readiness_or_cleanup() {
        let windows = EditorWindows::default();
        let stale = windows.register(EXTRA, Some(17)).unwrap();
        windows.remove(&stale);
        let current = windows.register(EXTRA, Some(17)).unwrap();
        assert_ne!(stale.lifetime, current.lifetime);
        assert_eq!(windows.entries()[EXTRA].session_id, 17);
        assert!(!windows.mark_ready(&stale));
        windows.remove(&stale);
        assert!(windows.mark_ready(&current));
        assert_eq!(windows.ready_target(EXTRA), Some(current));
    }
}

#[cfg(test)]
mod workspace_leases {
    use super::*;
    use crate::m013b::SearchRegistry;

    #[test]
    fn native_path_grants_are_independent_and_do_not_follow_reused_labels() {
        use crate::m013b::state::{GrantKind, SecurityCtx};

        let windows = EditorWindows::default();
        let a = windows.register_primary().unwrap();
        let label = "editor-00000000000000000000000000000009";
        let b = windows.register(label, None).unwrap();
        let roots = tempfile::tempdir().unwrap();
        let shared = roots.path().join("shared");
        let private = roots.path().join("private");
        std::fs::create_dir(&shared).unwrap();
        std::fs::create_dir(&private).unwrap();
        let shared_doc = shared.join("open.md");
        let private_doc = private.join("private.md");

        let grants = SecurityCtx::default();
        grants.register_editor(&a);
        grants.register_editor(&b);
        let shared_root = grants.grant(&a, &shared, GrantKind::Tree, None).unwrap();
        grants
            .grant(&a, &private_doc, GrantKind::File, None)
            .unwrap();
        assert!(grants.authorize(&b, &shared_doc, "test").is_err());
        assert!(grants
            .authorize(&a, &private.join("other.md"), "test")
            .is_err());
        let held = grants.authorize(&a, &shared_doc, "test").unwrap();
        assert_eq!(held.fence(), shared_root);
        assert_eq!(held.path, shared_root.join("open.md"));

        grants.grant(&b, &shared, GrantKind::Tree, None).unwrap();
        grants.remove_editor(&a);
        assert!(grants.authorize(&a, &shared_doc, "test").is_err());
        assert!(grants.grant(&a, &private, GrantKind::Tree, None).is_err());
        assert!(grants.authorize(&b, &shared_doc, "test").is_ok());
        assert!(grants.authorize(&b, &private_doc, "test").is_err());

        grants.remove_editor(&b);
        windows.remove(&b);
        let replacement = windows.register(label, None).unwrap();
        grants.register_editor(&replacement);
        assert!(grants.authorize(&replacement, &shared_doc, "test").is_err());
    }

    #[test]
    fn standalone_watch_admits_the_file_but_hides_other_paths_in_its_directory() {
        use crate::m013b::state::{GrantKind, SecurityCtx};

        let windows = EditorWindows::default();
        let owner = windows.reserve_editor(None).unwrap();
        let other = windows.reserve_editor(None).unwrap();
        let scopes = SecurityCtx::default();
        scopes.register_editor(&owner);
        scopes.register_editor(&other);
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("authorized.md");
        let canonical = scopes.grant(&owner, &file, GrantKind::File, None).unwrap();
        let dirname = root.path().to_str().unwrap();

        assert!(scopes
            .workspace_access(&other, dirname, true, "watch")
            .is_err());
        assert!(scopes
            .workspace_access(&owner, dirname, false, "search")
            .is_err());
        let access = scopes
            .workspace_access(&owner, dirname, true, "watch")
            .unwrap();
        assert!(access.permits_event(&canonical));
        assert!(!access.permits_event(&canonical.with_file_name("private.md")));
        assert!(!access.permits_event(canonical.parent().unwrap()));
    }

    #[test]
    fn retiring_a_workspace_walk_does_not_cancel_a_peers_walk_or_replacement() {
        use crate::m013b::state::{GrantKind, SecurityCtx};

        let windows = EditorWindows::default();
        let owner = windows.reserve_editor(None).unwrap();
        let peer = windows.reserve_editor(None).unwrap();
        let root = tempfile::tempdir().unwrap();
        let scopes = SecurityCtx::default();
        scopes.register_editor(&owner);
        scopes.register_editor(&peer);
        let canonical = scopes
            .grant(&owner, root.path(), GrantKind::Tree, None)
            .unwrap();
        scopes
            .grant(&peer, root.path(), GrantKind::Tree, None)
            .unwrap();

        let first = scopes.begin_walk(&owner, &canonical).unwrap();
        let peer_lease = scopes.begin_walk(&peer, &canonical).unwrap();
        scopes.stop_walk(&owner, root.path());
        let replacement = scopes.begin_walk(&owner, &canonical).unwrap();
        scopes.finish_walk(&owner, &canonical, &first);
        assert!(!first.load(Ordering::Acquire));
        assert!(peer_lease.load(Ordering::Acquire));
        assert!(replacement.load(Ordering::Acquire));
        scopes.remove_editor(&owner);
        assert!(!replacement.load(Ordering::Acquire));
        assert!(peer_lease.load(Ordering::Acquire));
    }

    #[test]
    fn shared_watcher_survives_one_editor_and_stops_after_the_final_lease() {
        use crate::m013b::watch::{EventSink, WatchEvent};
        use crate::m013b::WatchRegistry;
        use std::sync::{mpsc, Arc};
        use std::time::{Duration, Instant};

        struct Channel(mpsc::Sender<WatchEvent>);
        impl EventSink for Channel {
            fn emit(&self, event: &WatchEvent) {
                let _ = self.0.send(event.clone());
            }
        }

        let windows = EditorWindows::default();
        let a = windows.register_primary().unwrap();
        let label = "editor-00000000000000000000000000000007";
        let b = windows.register(label, None).unwrap();
        let shared = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let file = shared.path().join("shared.md");
        let watch = WatchRegistry::default();
        let (sink_a, a_events) = mpsc::channel();
        let (sink_b, b_events) = mpsc::channel();
        let a_id = watch
            .add(&a, shared.path(), false, Arc::new(Channel(sink_a.clone())))
            .unwrap();
        let b_id = watch
            .add(&b, shared.path(), false, Arc::new(Channel(sink_b)))
            .unwrap();
        let _other_id = watch
            .add(&a, other.path(), false, Arc::new(Channel(sink_a)))
            .unwrap();
        assert_eq!(watch.group_count(), 2);

        watch.remove(&a, &b_id);
        assert_eq!(watch.len_for_path(shared.path()), 2);
        assert_eq!(watch.remove_by_path(&a, shared.path()), 1);
        assert_eq!(watch.group_count(), 2);
        assert_eq!(watch.len_for_path(shared.path()), 1);
        std::fs::write(&file, "shared watcher remains active").unwrap();

        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            let event = b_events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap();
            assert_eq!(event.subscription_id, b_id);
            if event.paths.iter().any(|path| path.ends_with("shared.md")) {
                break;
            }
        }
        assert!(!a_events.try_iter().any(|event| {
            event.subscription_id == a_id
                || event.paths.iter().any(|path| path.ends_with("shared.md"))
        }));

        assert_eq!(watch.remove_owner(&b), 1);
        windows.remove(&b);
        let replacement = windows.register(label, None).unwrap();
        let (new_sink, _new_events) = mpsc::channel();
        watch
            .add(
                &replacement,
                shared.path(),
                false,
                Arc::new(Channel(new_sink)),
            )
            .unwrap();
        assert_eq!(watch.remove_owner(&b), 0);
        assert_eq!(watch.len_for_path(shared.path()), 1);
        assert_eq!(watch.remove_owner(&replacement), 1);
        assert_eq!(watch.group_count(), 1);
        assert_eq!(watch.remove_owner(&a), 1);
        assert_eq!(watch.group_count(), 0);
    }

    #[test]
    fn cancelling_or_releasing_one_editor_cannot_cancel_another_with_the_same_id() {
        let windows = EditorWindows::default();
        let a = windows.register_primary().unwrap();
        let label = "editor-00000000000000000000000000000003";
        let b = windows.register(label, None).unwrap();
        let search = SearchRegistry::default();

        let at = search.insert(&a, "same-search").unwrap();
        let bt = search.insert(&b, "same-search").unwrap();
        assert!(search.insert(&a, "same-search").is_none());
        search.cancel(&a, "same-search");
        assert!(at.load(Ordering::SeqCst));
        assert!(!bt.load(Ordering::SeqCst));

        search.cancel_owner(&b);
        windows.remove(&b);
        assert!(bt.load(Ordering::SeqCst));
        let replacement = windows.register(label, None).unwrap();
        let new_token = search.insert(&replacement, "same-search").unwrap();
        search.cancel(&b, "same-search");
        search.remove(&b, "same-search");
        assert!(!new_token.load(Ordering::SeqCst));
        assert!(search.insert(&replacement, "same-search").is_none());
    }
}
