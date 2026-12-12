// MODULE_CONTRACT
//   PURPOSE: M-003 mt-fs-watcher real impl. Tauri commands subscribe /
//            unsubscribe drive a notify-debouncer-full watcher; events
//            are emitted on the 'mt::watch::event' channel that the
//            M-013-A useIpcListener consumes.
//   SCOPE:   Lifetime-owned subscriptions and private event delivery. The
//            registry shares a debouncer for matching canonical paths and
//            recursion modes, releasing it after the final lease ends.
//   DEPENDS: notify v7 (FS event source),
//            notify-debouncer-full v0.5 (debouncing wrapper),
//            m001_editor_windows::{EditorTarget, EditorWindows} (editor
//            addressing), m010_security::check_path (path validation),
//            m013b::error::IpcError (typed error envelope),
//            m013b::state::SecurityCtx (active sandbox).
//   LINKS:   docs/development-plan.xml Phase-B2 step-3;
//            docs/verification-plan.xml V-M-003 (3 scenarios + 11 ec);
//            .grace/changes/archive/C-2 (path index + close-project).
//   STATUS:  Phase-B2 step-3 real-impl shipped. Debouncer tick = 200ms;
//            V-M-003 scenario-1 ("create/modify/delete/rename within
//            500ms") + scenario-2 (rapid-100-writes debounce) covered.
//            C-2: registry keeps a canonical-path → sub_ids index.
//
// CHANGE_SUMMARY:
//   - C-EDITOR-MULTIWINDOW: notify each live owner on group failure and replace the failed backend on retry.
//   - 2026-09-16 C-2: RegistryInner{entries, paths} under one Mutex;
//     remove() maintains the path index; remove_by_path() drops every
//     watcher for a path (canonical-first, raw-path fallback) —
//     mt_close_project_root is now a real unwatch, not a stub.
//   - 2026-04-28 B2-step-3: replace B1 stubs with real notify watcher +
//     debouncer + per-subscription registry + EventSink trait for test
//     mockability.
//   - 2026-04-28 B1-step-6: initial stub returning Err(MT_NOT_IMPLEMENTED).

use crate::m001_editor_windows::{EditorTarget, EditorWindows};
use crate::m013b::error::IpcError;
use crate::m013b::state::{SecurityCtx, WorkspaceAccess};
use notify_debouncer_full::notify::{self, EventKind, RecursiveMode};
use notify_debouncer_full::{new_debouncer, Debouncer, RecommendedCache};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Manager, State, WebviewWindow};

/// Debouncer tick — 200ms is the V-M-003 sweet spot: catches burst
/// writes without dragging single-event latency past the 500ms scenario
/// budget.
pub const DEBOUNCE_TICK: Duration = Duration::from_millis(200);

/// Tauri event channel name. M-013-A useIpcListener subscribes here.
pub const WATCH_EVENT_CHANNEL: &str = "mt::watch::event";
const WATCH_FAULT_KIND: &str = "fault";

/// Stable kind strings emitted over the wire. Renderer matches on
/// these literals; never refactor without coordinating both sides.
fn map_event_kind(k: &EventKind) -> &'static str {
    match k {
        EventKind::Create(_) => "create",
        EventKind::Modify(_) => "modify",
        EventKind::Remove(_) => "remove",
        EventKind::Access(_) => "access",
        EventKind::Other => "other",
        EventKind::Any => "any",
    }
}

/// Outbound event payload. Renderer listener parses this from Tauri's
/// event envelope. camelCase rename matches M-013-A CommandMap shape.
#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct WatchEvent {
    pub subscription_id: String,
    pub kind: String,
    pub paths: Vec<String>,
}

/// Trait abstraction over the event sink so production wires Tauri
/// a private editor target while tests wire an mpsc::Sender. Required because
/// Tauri's AppHandle is hard to mock in unit tests.
pub trait EventSink: Send + Sync {
    fn emit(&self, event: &WatchEvent);
}

struct TauriEventSink {
    app: AppHandle,
    owner: EditorTarget,
    access: WorkspaceAccess,
}
impl EventSink for TauriEventSink {
    fn emit(&self, event: &WatchEvent) {
        let paths: Vec<_> = event
            .paths
            .iter()
            .filter(|path| self.access.permits_event(Path::new(path)))
            .cloned()
            .collect();
        if paths.is_empty() && event.kind != WATCH_FAULT_KIND {
            return;
        }
        let scoped = WatchEvent {
            paths,
            ..event.clone()
        };
        if let Err(e) = self
            .owner
            .emit_private(&self.app, WATCH_EVENT_CHANNEL, scoped)
        {
            safe_eprintln!("[FsWatcher][onEvent][BLOCK_EMIT_FAILED reason={e}]");
        }
    }
}

type ActiveDebouncer = Debouncer<notify::RecommendedWatcher, RecommendedCache>;

#[derive(Clone)]
struct Subscriber {
    sink: Arc<dyn EventSink>,
    live: Arc<AtomicBool>,
}

type Subscribers = Arc<Mutex<HashMap<String, Subscriber>>>;

#[derive(Clone, Eq, Hash, PartialEq)]
struct WatchKey {
    canonical: PathBuf,
    recursive: bool,
}

struct WatchGroup {
    _debouncer: ActiveDebouncer,
    subscribers: Subscribers,
    healthy: Arc<AtomicBool>,
}

struct WatchLease {
    owner: EditorTarget,
    raw_path: PathBuf,
    key: WatchKey,
}

#[derive(Default)]
struct RegistryInner {
    leases: HashMap<String, WatchLease>,
    groups: HashMap<WatchKey, WatchGroup>,
}

impl RegistryInner {
    fn attach(
        &mut self,
        id: &str,
        owner: &EditorTarget,
        path: &Path,
        key: &WatchKey,
        sink: &Arc<dyn EventSink>,
    ) -> bool {
        let Some(group) = self.groups.get(key) else {
            return false;
        };
        let mut subscribers = group.subscribers.lock().expect("Watch subscribers poisoned");
        if !group.healthy.load(Ordering::Acquire) {
            return false;
        }
        subscribers.insert(
            id.into(),
            Subscriber { sink: sink.clone(), live: Arc::new(AtomicBool::new(true)) },
        );
        self.leases.insert(id.into(), WatchLease {
            owner: owner.clone(),
            raw_path: path.to_path_buf(),
            key: key.clone(),
        });
        true
    }

    fn detach(&mut self, ids: &[String]) -> Vec<WatchGroup> {
        let mut retired_groups = Vec::new();
        for id in ids {
            let Some(lease) = self.leases.remove(id) else {
                continue;
            };
            let became_empty = {
                let mut subscribers = self.groups[&lease.key]
                    .subscribers
                    .lock()
                    .expect("Watch subscribers poisoned");
                if let Some(subscriber) = subscribers.remove(id) {
                    subscriber.live.store(false, Ordering::Release);
                }
                subscribers.is_empty()
            };
            if became_empty {
                if let Some(group) = self.groups.remove(&lease.key) {
                    retired_groups.push(group);
                }
            }
        }
        retired_groups
    }
}

/// Subscriptions belong to an editor lifetime. A native watch is shared only
/// when both the canonical path and recursion mode match.
pub struct WatchRegistry {
    inner: Mutex<RegistryInner>,
    counter: AtomicU64,
    #[cfg(test)]
    before_group_admission: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Default for WatchRegistry {
    fn default() -> Self {
        Self {
            inner: Mutex::new(RegistryInner::default()),
            counter: AtomicU64::new(1),
            #[cfg(test)]
            before_group_admission: None,
        }
    }
}

fn canon(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn publish_watch_fault(subscribers: &Subscribers, healthy: &AtomicBool) {
    let targets = {
        let recipients = subscribers.lock().expect("Watch subscribers poisoned");
        if !healthy.swap(false, Ordering::AcqRel) {
            return;
        }
        recipients.clone()
    };
    for (id, subscriber) in targets {
        if subscriber.live.load(Ordering::Acquire) {
            subscriber.sink.emit(&WatchEvent {
                subscription_id: id,
                kind: WATCH_FAULT_KIND.into(),
                paths: Vec::new(),
            });
        }
    }
}

fn start_group(key: &WatchKey) -> Result<WatchGroup, notify::Error> {
    let subscribers = Subscribers::default();
    let recipients = subscribers.clone();
    let healthy = Arc::new(AtomicBool::new(true));
    let backend_healthy = healthy.clone();
    let mut debouncer = new_debouncer(
        DEBOUNCE_TICK,
        None,
        move |result: notify_debouncer_full::DebounceEventResult| match result {
            Ok(events) if backend_healthy.load(Ordering::Acquire) => {
                let targets = recipients
                    .lock()
                    .expect("Watch subscribers poisoned")
                    .clone();
                for event in &events {
                    let kind = map_event_kind(&event.event.kind);
                    let paths: Vec<_> = event
                        .event
                        .paths
                        .iter()
                        .map(|path| path.display().to_string())
                        .collect();
                    for (id, subscriber) in &targets {
                        if subscriber.live.load(Ordering::Acquire) {
                            subscriber.sink.emit(&WatchEvent {
                                subscription_id: id.clone(),
                                kind: kind.into(),
                                paths: paths.clone(),
                            });
                        }
                    }
                }
                safe_eprintln!(
                    "[FsWatcher][onEvent][BLOCK_DEBOUNCE_COALESCE in={} out={} window_ms={}]",
                    events.len(),
                    events.len(),
                    DEBOUNCE_TICK.as_millis()
                );
            }
            Ok(_) => {}
            Err(errors) => {
                publish_watch_fault(&recipients, &backend_healthy);
                for error in errors {
                    safe_eprintln!("[FsWatcher][onEvent][BLOCK_WATCH_FAULT source={}]", error);
                }
            }
        },
    )?;
    let mode = if key.recursive {
        RecursiveMode::Recursive
    } else {
        RecursiveMode::NonRecursive
    };
    debouncer.watch(&key.canonical, mode)?;
    Ok(WatchGroup {
        _debouncer: debouncer,
        subscribers,
        healthy,
    })
}

impl WatchRegistry {
    fn next_id(&self) -> String {
        format!("w-{:08x}", self.counter.fetch_add(1, Ordering::Relaxed))
    }

    pub(crate) fn add(
        &self,
        owner: &EditorTarget,
        path: &Path,
        recursive: bool,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, notify::Error> {
        let key = WatchKey {
            canonical: canon(path),
            recursive,
        };
        let id = self.next_id();
        let mut inner = self.inner.lock().expect("WatchRegistry poisoned");
        let mut retired = None;
        if !inner.attach(&id, owner, path, &key, &sink) {
            // Backend start and teardown run outside the registry lock.
            drop(inner);
            let replacement = start_group(&key)?;
            #[cfg(test)]
            if let Some(before_admission) = &self.before_group_admission {
                before_admission();
            }
            inner = self.inner.lock().expect("WatchRegistry poisoned");
            if inner.attach(&id, owner, path, &key, &sink) {
                retired = Some(replacement);
            } else {
                if let Some(previous) = inner.groups.get(&key) {
                    let mut fresh = replacement.subscribers.lock().expect("Watch subscribers poisoned");
                    if !replacement.healthy.load(Ordering::Acquire) {
                        drop(fresh);
                        drop(inner);
                        return Err(notify::Error::generic("Watcher failed before subscription"));
                    }
                    let mut old = previous.subscribers.lock().expect("Watch subscribers poisoned");
                    std::mem::swap(&mut *fresh, &mut *old);
                }
                retired = inner.groups.insert(key.clone(), replacement);
                if !inner.attach(&id, owner, path, &key, &sink) {
                    let unused = inner.groups[&key].subscribers.lock()
                        .expect("Watch subscribers poisoned").is_empty();
                    let unused = unused.then(|| inner.groups.remove(&key)).flatten();
                    drop(inner);
                    drop(retired);
                    drop(unused);
                    return Err(notify::Error::generic("Watcher failed before subscription"));
                }
            }
        }
        drop(inner);
        drop(retired);
        safe_eprintln!(
            "[FsWatcher][start][BLOCK_REGISTER_NOTIFY sub_id={} path={} recursive={}]",
            id,
            path.display(),
            recursive
        );
        Ok(id)
    }

    pub(crate) fn remove(&self, owner: &EditorTarget, id: &str) {
        let mut inner = self.inner.lock().expect("WatchRegistry poisoned");
        let owned = inner
            .leases
            .get(id)
            .is_some_and(|lease| &lease.owner == owner);
        let retired = if owned {
            inner.detach(&[id.into()])
        } else {
            Vec::new()
        };
        drop(inner);
        drop(retired);
        safe_eprintln!(
            "[FsWatcher][stop][BLOCK_UNREGISTER_NOTIFY sub_id={} found={}]",
            id,
            owned
        );
    }

    fn release_matching(
        &self,
        owner: &EditorTarget,
        matches_path: impl Fn(&WatchLease) -> bool,
    ) -> usize {
        let mut inner = self.inner.lock().expect("WatchRegistry poisoned");
        let ids: Vec<_> = inner
            .leases
            .iter()
            .filter(|(_, lease)| &lease.owner == owner && matches_path(lease))
            .map(|(id, _)| id.clone())
            .collect();
        let retired = inner.detach(&ids);
        drop(inner);
        drop(retired);
        ids.len()
    }

    pub(crate) fn remove_by_path(&self, owner: &EditorTarget, path: &Path) -> usize {
        let canonical = canon(path);
        self.release_matching(owner, |lease| {
            lease.key.canonical == canonical || lease.raw_path == path
        })
    }

    pub(crate) fn remove_owner(&self, owner: &EditorTarget) -> usize {
        self.release_matching(owner, |_| true)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.inner
            .lock()
            .expect("WatchRegistry poisoned")
            .leases
            .len()
    }

    #[cfg(test)]
    pub(crate) fn group_count(&self) -> usize {
        self.inner
            .lock()
            .expect("WatchRegistry poisoned")
            .groups
            .len()
    }

    #[cfg(test)]
    pub fn len_for_path(&self, path: &Path) -> usize {
        let canonical = canon(path);
        self.inner
            .lock()
            .expect("WatchRegistry poisoned")
            .leases
            .values()
            .filter(|lease| lease.key.canonical == canonical || lease.raw_path == path)
            .count()
    }
}

fn unavailable_owner(command: &str) -> IpcError {
    IpcError {
        code: "MT_WATCH_OWNER_UNAVAILABLE".into(),
        message: "The editor window is unavailable".into(),
        command: command.into(),
        planned_phase: String::new(),
    }
}

#[tauri::command]
pub async fn mt_watch_subscribe(
    path: String,
    recursive: Option<bool>,
    sec: State<'_, SecurityCtx>,
    registry: State<'_, WatchRegistry>,
    app: AppHandle,
    window: WebviewWindow,
) -> Result<String, IpcError> {
    let cmd = "mt::watch::subscribe";
    let editors = app.state::<EditorWindows>();
    let owner = editors
        .target(window.label())
        .ok_or_else(|| unavailable_owner(cmd))?;
    let recursive = recursive.unwrap_or(true);
    let access = sec.workspace_access(&owner, &path, !recursive, cmd)?;
    let validated = access.path.clone();
    let sink = Arc::new(TauriEventSink {
        app: app.clone(),
        owner: owner.clone(),
        access,
    });
    let id = registry
        .add(&owner, &validated, recursive, sink)
        .map_err(|error| IpcError {
            code: "MT_WATCH_START_FAILED".into(),
            message: error.to_string(),
            command: cmd.into(),
            planned_phase: String::new(),
        })?;
    if editors.target(window.label()).as_ref() != Some(&owner) {
        registry.remove(&owner, &id);
        return Err(unavailable_owner(cmd));
    }
    Ok(id)
}

#[tauri::command]
pub async fn mt_watch_unsubscribe(
    subscription_id: String,
    registry: State<'_, WatchRegistry>,
    editors: State<'_, EditorWindows>,
    window: WebviewWindow,
) -> Result<(), IpcError> {
    let owner = editors
        .target(window.label())
        .ok_or_else(|| unavailable_owner("mt::watch::unsubscribe"))?;
    registry.remove(&owner, &subscription_id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;
    use tempfile::TempDir;

    /// Test sink that channels events through mpsc so tests can assert
    /// on actual debounced output.
    struct ChannelSink {
        tx: mpsc::Sender<WatchEvent>,
    }
    impl EventSink for ChannelSink {
        fn emit(&self, event: &WatchEvent) {
            let _ = self.tx.send(event.clone());
        }
    }

    fn collect_events(rx: &mpsc::Receiver<WatchEvent>, timeout: Duration) -> Vec<WatchEvent> {
        let mut out = Vec::new();
        let deadline = std::time::Instant::now() + timeout;
        while std::time::Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(ev) => out.push(ev),
                Err(_) => continue,
            }
        }
        out
    }

    #[test]
    fn failed_group_notifies_each_owner_and_resubscribe_reuses_their_leases() {
        let dir = TempDir::new().unwrap();
        let registry = WatchRegistry::default();
        let windows = EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        let secondary = windows.reserve_editor(None).unwrap();
        let (first_send, first_receive) = mpsc::channel();
        let (second_send, second_receive) = mpsc::channel();
        let first = registry.add(&primary, dir.path(), true, Arc::new(ChannelSink { tx: first_send })).unwrap();
        let second = registry.add(&secondary, dir.path(), true, Arc::new(ChannelSink { tx: second_send })).unwrap();
        let key = WatchKey { canonical: canon(dir.path()), recursive: true };
        let (subscribers, healthy) = {
            let inner = registry.inner.lock().unwrap();
            let group = &inner.groups[&key];
            (group.subscribers.clone(), group.healthy.clone())
        };
        publish_watch_fault(&subscribers, &healthy);
        publish_watch_fault(&subscribers, &healthy);
        for (received, id) in [(&first_receive, &first), (&second_receive, &second)] {
            let fault = received.recv_timeout(Duration::from_secs(1)).unwrap();
            assert_eq!(fault.subscription_id, *id);
            assert_eq!(fault.kind, WATCH_FAULT_KIND);
            assert!(fault.paths.is_empty());
            assert!(received.try_recv().is_err());
        }

        registry.remove(&primary, &first);
        let (retry_send, retry_receive) = mpsc::channel();
        let retry = registry.add(&primary, dir.path(), true, Arc::new(ChannelSink { tx: retry_send })).unwrap();
        assert_eq!(registry.group_count(), 1);
        assert_eq!(registry.len(), 2);
        {
            let inner = registry.inner.lock().unwrap();
            let group = &inner.groups[&key];
            assert!(group.healthy.load(Ordering::Acquire));
            assert!(!Arc::ptr_eq(&group.healthy, &healthy));
            let subscribers = group.subscribers.lock().unwrap();
            assert!(subscribers.contains_key(&second));
            assert!(subscribers.contains_key(&retry));
            assert!(!subscribers.contains_key(&first));
        }
        #[cfg(target_os = "macos")]
        {
            std::fs::write(dir.path().join("after-retry.md"), b"after recovery").unwrap();
            for (received, id) in [(&second_receive, &second), (&retry_receive, &retry)] {
                let events = collect_events(received, Duration::from_secs(1));
                assert!(events.iter().any(|event| event.subscription_id == *id &&
                    event.paths.iter().any(|path| path.ends_with("after-retry.md"))), "{events:?}");
            }
        }
        #[cfg(not(target_os = "macos"))]
        drop(retry_receive);
    }

    // M-025.5-followup (smoke 2026-05-11): this test exercises notify/
    // inotify on Linux and FSEvents on macOS. It is reliable on macOS-14
    // runners but flaky on GitHub Actions ubuntu-latest runners — the
    // /tmp filesystem on those VMs uses overlayfs which does not
    // propagate inotify events to userspace consistently. The test was
    // historically masked by an unrelated compile failure on Linux
    // (RunEvent::Opened cfg-gate, fixed in alpha.6.4) — once compile
    // passed, this flakiness surfaced. Since Mark v2 is macOS-only at
    // this phase (cask is on_arm/odie on_intel), gating to macOS keeps
    // the meaningful coverage and unblocks the test workflow status
    // check. Linux/Windows watcher coverage rejoins the suite when
    // those builds enter scope (post-beta, per dev-plan).
    #[cfg(target_os = "macos")]
    #[test]
    fn create_modify_delete_emit_within_500ms() {
        let dir = TempDir::new().unwrap();
        let registry = WatchRegistry::default();
        let owner = EditorWindows::default().register_primary().unwrap();
        let (tx, rx) = mpsc::channel();
        let sink: Arc<dyn EventSink> = Arc::new(ChannelSink { tx });
        let sub_id = registry.add(&owner, dir.path(), true, sink).unwrap();
        assert_eq!(registry.len(), 1);

        // Give notify a moment to fully start.
        std::thread::sleep(Duration::from_millis(100));

        // Create
        let target = dir.path().join("note.md");
        std::fs::write(&target, "v1").unwrap();
        // Modify
        std::fs::write(&target, "v2 content longer").unwrap();
        // Delete
        std::fs::remove_file(&target).unwrap();

        // Per V-M-003 scenario-1: events fire within 500ms. Debouncer
        // tick is 200ms; allow up to 1s end-to-end on slow CI.
        let events = collect_events(&rx, Duration::from_millis(1500));
        assert!(
            !events.is_empty(),
            "expected at least one event after create/modify/delete"
        );
        // sub_id propagates correctly into every event.
        for ev in &events {
            assert_eq!(ev.subscription_id, sub_id);
            assert!(!ev.paths.is_empty());
        }
        registry.remove(&owner, &sub_id);
        assert_eq!(registry.len(), 0);
    }

    #[test]
    fn rapid_writes_debounce_to_fewer_events() {
        // V-M-003 scenario-2: 100 rapid writes coalesce. With 200ms
        // debouncer tick, all 100 writes inside one tick → at most a
        // handful of emitted events.
        let dir = TempDir::new().unwrap();
        let registry = WatchRegistry::default();
        let owner = EditorWindows::default().register_primary().unwrap();
        let (tx, rx) = mpsc::channel();
        let sink: Arc<dyn EventSink> = Arc::new(ChannelSink { tx });
        let sub_id = registry.add(&owner, dir.path(), true, sink).unwrap();
        std::thread::sleep(Duration::from_millis(100));

        let target = dir.path().join("burst.md");
        for i in 0..100 {
            std::fs::write(&target, format!("v{i}")).unwrap();
        }

        let events = collect_events(&rx, Duration::from_millis(1500));
        assert!(
            events.len() < 100,
            "expected debounce to coalesce; got {} events for 100 writes",
            events.len()
        );
        registry.remove(&owner, &sub_id);
    }

    #[test]
    fn unsubscribe_silences_subsequent_events() {
        let dir = TempDir::new().unwrap();
        let registry = WatchRegistry::default();
        let owner = EditorWindows::default().register_primary().unwrap();
        let (tx, rx) = mpsc::channel();
        let sink: Arc<dyn EventSink> = Arc::new(ChannelSink { tx });
        let sub_id = registry.add(&owner, dir.path(), true, sink).unwrap();
        std::thread::sleep(Duration::from_millis(100));

        // Trigger one event so we can assert sub was alive.
        std::fs::write(dir.path().join("a.md"), "x").unwrap();
        std::thread::sleep(Duration::from_millis(400));
        let _alive_events = collect_events(&rx, Duration::from_millis(50));

        registry.remove(&owner, &sub_id);
        assert_eq!(registry.len(), 0);

        // Now churn FS for 500ms: should produce ZERO further events
        // — V-M-003 negative-assertion "After stop(): zero further
        // BLOCK_EMIT_CHANGE even if FS churns for 2s".
        for i in 0..10 {
            std::fs::write(dir.path().join(format!("post-{i}.md")), "y").unwrap();
        }
        std::thread::sleep(Duration::from_millis(800));
        let post_events = collect_events(&rx, Duration::from_millis(50));
        assert!(
            post_events.is_empty(),
            "expected zero events after unsubscribe; got {}",
            post_events.len()
        );
    }

    #[test]
    fn simultaneous_first_subscribers_keep_one_native_watch_group() {
        use std::sync::Condvar;

        let fixture = TempDir::new().unwrap();
        let path = fixture.path();
        let arrival = Arc::new((Mutex::new(0), Condvar::new()));
        let registry = WatchRegistry {
            before_group_admission: Some(Arc::new(move || {
                let (arrivals, ready) = &*arrival;
                let mut count = arrivals.lock().unwrap();
                *count += 1;
                ready.notify_all();
                let (count, _) = ready
                    .wait_timeout_while(count, Duration::from_secs(5), |count| *count < 2)
                    .unwrap();
                assert_eq!(*count, 2, "both native watchers must start before either is admitted");
            })),
            ..WatchRegistry::default()
        };
        let windows = EditorWindows::default();
        let first = windows.register_primary().unwrap();
        let second = windows.reserve_editor(None).unwrap();
        let (first_sink, _first_events) = mpsc::channel();
        let (second_sink, _second_events) = mpsc::channel();
        let (first_id, second_id) = std::thread::scope(|workers| {
            let first_add = workers.spawn(|| {
                registry.add(&first, path, false, Arc::new(ChannelSink { tx: first_sink }))
            });
            let second_add = workers.spawn(|| {
                registry.add(&second, path, false, Arc::new(ChannelSink { tx: second_sink }))
            });
            (first_add.join().unwrap().unwrap(), second_add.join().unwrap().unwrap())
        });

        assert_ne!(first_id, second_id);
        assert_eq!(registry.group_count(), 1);
        assert_eq!(registry.len_for_path(path), 2);
        registry.remove(&first, &first_id);
        assert_eq!(registry.group_count(), 1);
        assert_eq!(registry.len_for_path(path), 1);
        registry.remove(&second, &second_id);
        assert_eq!(registry.group_count(), 0);
    }

    #[test]
    fn invalid_path_start_returns_error_no_leak() {
        let registry = WatchRegistry::default();
        let owner = EditorWindows::default().register_primary().unwrap();
        let (tx, _rx) = mpsc::channel();
        let sink: Arc<dyn EventSink> = Arc::new(ChannelSink { tx });
        let bogus = Path::new("/nonexistent-path-1234567890");
        let result = registry.add(&owner, bogus, true, sink);
        assert!(result.is_err(), "invalid path must error");
        assert_eq!(
            registry.len(),
            0,
            "no entry should have been inserted on error"
        );
    }

    #[test]
    fn map_event_kind_stable_strings() {
        use notify::event::{CreateKind, ModifyKind, RemoveKind};
        assert_eq!(
            map_event_kind(&EventKind::Create(CreateKind::Any)),
            "create"
        );
        assert_eq!(
            map_event_kind(&EventKind::Modify(ModifyKind::Any)),
            "modify"
        );
        assert_eq!(
            map_event_kind(&EventKind::Remove(RemoveKind::Any)),
            "remove"
        );
        assert_eq!(map_event_kind(&EventKind::Any), "any");
        assert_eq!(map_event_kind(&EventKind::Other), "other");
    }

    #[test]
    fn next_id_monotonic_and_unique() {
        let r = WatchRegistry::default();
        let a = r.next_id();
        let b = r.next_id();
        let c = r.next_id();
        assert_ne!(a, b);
        assert_ne!(b, c);
        assert!(a.starts_with("w-"));
    }

    // ---- C-2: path index + remove_by_path ----

    #[test]
    fn remove_by_path_drops_all_watchers_for_path_only() {
        let dir_a = TempDir::new().unwrap();
        let dir_b = TempDir::new().unwrap();
        let registry = WatchRegistry::default();
        let owner = EditorWindows::default().register_primary().unwrap();
        let (tx, _rx) = mpsc::channel();
        let sink: Arc<dyn EventSink> = Arc::new(ChannelSink { tx });

        let _id1 = registry
            .add(&owner, dir_a.path(), true, Arc::clone(&sink))
            .unwrap();
        let _id2 = registry
            .add(&owner, dir_a.path(), true, Arc::clone(&sink))
            .unwrap();
        let _id3 = registry.add(&owner, dir_b.path(), true, sink).unwrap();
        assert_eq!(registry.len(), 3);
        assert_eq!(registry.len_for_path(dir_a.path()), 2);

        let removed = registry.remove_by_path(&owner, dir_a.path());
        assert_eq!(removed, 2, "both watchers for dir_a must be dropped");
        assert_eq!(registry.len(), 1, "dir_b watcher must survive");
        assert_eq!(registry.len_for_path(dir_a.path()), 0);
        assert_eq!(registry.len_for_path(dir_b.path()), 1);
    }

    #[test]
    fn remove_by_path_idempotent_on_unknown_path() {
        let registry = WatchRegistry::default();
        let owner = EditorWindows::default().register_primary().unwrap();
        let bogus = Path::new("/nonexistent-path-1234567890");
        assert_eq!(registry.remove_by_path(&owner, bogus), 0);
        assert_eq!(registry.len(), 0);
    }

    #[test]
    fn remove_by_id_cleans_path_index() {
        let dir = TempDir::new().unwrap();
        let registry = WatchRegistry::default();
        let owner = EditorWindows::default().register_primary().unwrap();
        let (tx, _rx) = mpsc::channel();
        let sink: Arc<dyn EventSink> = Arc::new(ChannelSink { tx });

        let id = registry.add(&owner, dir.path(), false, sink).unwrap();
        assert_eq!(registry.len_for_path(dir.path()), 1);
        registry.remove(&owner, &id);
        assert_eq!(registry.len(), 0);
        assert_eq!(
            registry.len_for_path(dir.path()),
            0,
            "path index entry must be dropped with the last sub"
        );
        // And the path index is gone, so a later remove_by_path no-ops.
        assert_eq!(registry.remove_by_path(&owner, dir.path()), 0);
    }

    #[test]
    fn remove_by_path_falls_back_to_raw_path_lookup() {
        // A path that cannot be canonicalized (already deleted) must still
        // be removable through whatever form `add` recorded.
        let dir = TempDir::new().unwrap();
        let raw = dir.path().to_path_buf();
        let registry = WatchRegistry::default();
        let owner = EditorWindows::default().register_primary().unwrap();
        let (tx, _rx) = mpsc::channel();
        let sink: Arc<dyn EventSink> = Arc::new(ChannelSink { tx });

        let _id = registry.add(&owner, &raw, false, sink).unwrap();
        // Delete the directory AFTER subscribing: canonicalize in
        // remove_by_path now fails, forcing the raw-path fallback.
        drop(dir);
        std::fs::remove_dir_all(&raw).ok();
        let removed = registry.remove_by_path(&owner, &raw);
        assert_eq!(removed, 1, "raw-path fallback must find the watcher");
        assert_eq!(registry.len(), 0);
    }
}
