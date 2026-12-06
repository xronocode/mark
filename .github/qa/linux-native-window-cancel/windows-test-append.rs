
#[cfg(all(test, target_os = "linux"))]
mod release_linux_cancelled_native_creation {
    use super::*;
    use std::future::Future;
    use std::sync::mpsc;
    use std::task::{Context, Poll, Waker};
    use std::time::Duration;

    #[test]
    fn release_linux_cancelled_native_creation_retires_reservation_when_dispatcher_drops() {
        let mut context = tauri::generate_context!();
        for window in &mut context.config_mut().app.windows {
            window.create = false;
        }
        let app = tauri::Builder::<tauri::Wry>::default().any_thread()
            .manage(EditorWindows::default())
            .build(context).unwrap();
        assert!(app.webview_windows().is_empty());
        let handle = app.handle().clone();
        let session = 0x7b_u128;
        let timeout = Duration::from_secs(8);
        let (queued, pending_on_main) = mpsc::sync_channel(1);
        let (outcome, finished) = mpsc::sync_channel(1);
        let worker = std::thread::spawn(move || {
            let mut creation = std::pin::pin!(create_editor_window(handle.clone(), Some(session), false));
            let current = creation.as_mut().poll(&mut Context::from_waker(Waker::noop()));
            assert_eq!(current, Poll::Pending);
            let registry = handle.state::<EditorWindows>();
            let reserved = registry.target_for_session(session).unwrap();
            assert!(registry.ready_target(reserved.label()).is_none());
            assert!(handle.webview_windows().is_empty());
            queued.send(reserved).unwrap();
            let result = tauri::async_runtime::block_on(async {
                tokio::time::timeout(timeout, creation).await
            });
            outcome.send((result, registry.target_for_session(session))).unwrap();
        });
        let reservation = pending_on_main.recv_timeout(timeout).unwrap();
        assert!(reservation.label().starts_with("editor-"));
        // The accepted task is still queued. Dropping the owning event loop
        // destroys its receiver and the task's sender without running it.
        drop(app);
        let (result, remaining) = finished.recv_timeout(timeout + Duration::from_secs(3)).unwrap();
        worker.join().unwrap();
        assert_eq!(result.unwrap().unwrap_err(), "editor creation was interrupted");
        assert!(remaining.is_none());
    }
}
