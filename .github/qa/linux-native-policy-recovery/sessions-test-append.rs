
#[cfg(all(test, target_os = "linux"))]
mod release_linux_poisoned_session_delivery {
    use super::*;
    use crate::m013b::SecurityCtx;

    #[test]
    fn release_linux_poisoned_session_delivery_releases_unclaimed_folder_receipt() {
        let app = tauri::Builder::<tauri::Wry>::default().any_thread()
            .manage(EditorWindows::default())
            .manage(SecurityCtx::default())
            .build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
        let window = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::App("index.html".into()))
            .visible(false).build().unwrap();
        assert_eq!(window.label(), "main");
        let editors = app.state::<EditorWindows>();
        let target = editors.register_primary_session(None).unwrap();
        assert!(editors.ready_target("main").is_none());
        let security = app.state::<SecurityCtx>();
        security.register_editor(&target);
        let sandbox = tempfile::tempdir().unwrap();
        let path = sandbox.path().canonicalize().unwrap();
        let sessions = EditorSessions::default();
        std::thread::scope(|scope| {
            let result = scope.spawn(|| {
                let _guard = sessions.workspace_receipts.lock().unwrap();
                panic!("controlled workspace-receipt lock poison");
            }).join();
            assert!(result.is_err());
        });
        assert!(sessions.workspace_receipts.is_poisoned());
        let count = tauri::async_runtime::block_on(sessions.restore_folders(
            app.handle(), &target, vec![path.to_string_lossy().into_owned()],
        ));
        assert_eq!(count, 0);
        assert!(security.workspace_access(&target, path.to_str().unwrap(), false, "qa restore").is_ok());
        let receipt_state = sessions.workspace_receipts.lock().err().unwrap().into_inner();
        assert!(receipt_state.is_empty());
        drop(receipt_state);
        window.destroy().unwrap();
    }
}
