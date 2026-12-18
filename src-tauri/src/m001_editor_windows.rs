// FILE: src-tauri/src/m001_editor_windows.rs
// START_MODULE_CONTRACT
//   PURPOSE: M-001 owns native editor registration and lifetime validation.
//   SCOPE: Map editor labels to a runtime lifetime and a stable session identity.
//          Auxiliary windows and stale callbacks have no editor authority.
//          Private events go directly to the WebView of the captured lifetime.
//   DEPENDS: std synchronization, rand, tauri, tokio.
//   LINKS: .grace/graph/runtime.xml M-001; V-M-001; C-EDITOR-MULTIWINDOW T-001.
//   ROLE: RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
// START_MODULE_MAP
//   EditorWindows - Managed registry of pending and ready editor lifetimes.
//   EditorTarget - Opaque address for a particular registered editor lifetime.
//   EditorTarget::label - Native label for an explicitly addressed event.
//   EditorWindows::register_primary_session - Reserve the initial editor with its saved identity.
//   EditorWindows::session_identity - Resolve the caller’s stable session ID and focus order.
//   EditorWindows::session_writer_identity - Resolve a live writer before its Quit freeze.
//   EditorWindows::seed_focus_order - Keep later focus ordering above persisted generations.
//   EditorWindows::record_focus - Update the most recent native window focus.
//   EditorWindows::reserve_editor - Reserve a fresh label for a secondary editor.
//   EditorWindows::target - Resolve a native label to its registered lifetime.
//   EditorWindows::mark_ready - Accept readiness from the current lifetime.
//   EditorWindows::remove - Release only the supplied lifetime.
//   EditorWindows::ready_target - Resolve a label only after listener readiness.
//   EditorWindows::attention_target - Select the last focused live editor for app attention.
//   EditorWindows::launch_target - Select the target for a native launch, including a booting editor.
//   focus_editor_for_attention - Show and focus the selected editor for an app-wide shortcut.
//   EditorTarget::emit_private - Deliver directly to the current, ready editor WebView.
//   EditorTarget::emit_to_registered - Deliver bootstrap notifications before readiness.
//   editor_origin - Resolve the app origin available to native editor delivery.
//   editor_event_script - Encode a private event for the addressed local app document.
//   track_window - Release the registered lifetime on native destruction.
//   apply_editor_chrome - Apply the shared platform editor title bar setup.
//   create_editor_window - Build a reserved editor from the configured template.
//   destroy_editor_window - Detach Linux menu state before retiring an editor window; on macOS tear the WebView down first and destroy on a later turn.
//   OpenAdmission - Result of reserving a canonical document for delivery.
//   OpenTicket - Native correlation token for an open request.
//   OpenTicket::wire - Encode the opaque token carried by the IPC event.
//   EditorWindows::reserve_open - Reserve a document or return its existing editor.
//   EditorWindows::reserve_document_open - Associate an external request with the pending document claim.
//   EditorWindows::document_ticket - Resolve the current ticket for a known editor and path.
//   OPEN_ADOPTION_TIMEOUT - Maximum wait for a delivered open claim.
//   EditorWindows::await_document_adoption - Observe ownership or the disappearance of its exact claim.
//   EditorWindows::open_delivery_expired - Track a direct delivery and report a timeout only if it retired the claim.
//   EditorWindows::cancel_delivery - Release an undelivered reservation.
//   PathMutation - Reservation held from path conflict check through a native mutation.
//   EditorWindows::reserve_mutation - Refuse other editors' files and overlapping mutations.
//   EditorWindows::reserve_move - Hold the source and destination and refuse overwriting an owned target.
//   PathMutation::commit_move - Transfer the source document claim after a successful native move.
//   EditorWindows::begin_save_picker - Capture the invoking editor and document before showing a save dialog.
//   EditorWindows::settle_save_picker - Record or cancel only the current dialog request.
//   EditorWindows::consume_save_target - Consume a matching destination and preserve its exclusive-create requirement.
//   EditorWindows::reserve_save_target - Reserve the source and destination for a snapshot write.
//   EditorWindows::save_source_claim - Validate the writer against its current document ticket.
//   PathMutation::prepare_saved_document - Hold the saved destination until the originating tab acknowledges it.
//   DocumentTransition - Renderer acknowledgement or release for one native ticket.
//   mt_document_transition - Accept document lifecycle operations from the ticket's editor.
//   EditorWindows::target_for_session - Resolve a stable saved identity to its current native lifetime.
//   EditorWindows::cli_snapshot - Label, readiness and focus order of every editor for mark cli window resolution.
//   EditorWindows::await_ready - Wait for the exact editor to register its listeners.
//   EditorWindows::adopted_owner - Resolve the current editor for a canonical open document.
//   EditorWindows::take_window_close - Consume only the matching pending close request.
//   EditorWindows::settle_window_close - Consume a matching undelivered close request.
//   EditorWindows::freeze_window_close - Freeze the recipient after accepting its exact close token.
//   EditorWindows::transition_document - Resolve and apply a ticket action after any individual close finishes.
//   EditorWindows::cancel_window_close - Revoke an exact pending close and acknowledge a retry for the same revoked token.
//   EditorWindows::booting_primary_for_quit - Capture the sole initial editor before listener readiness.
//   QuitAdmissionBlock - Identify a pending Close owner, starting editor or another busy state.
//   WindowCloseAction - Prompt the ready editor, wait for startup or report the readiness timeout.
//   EditorWindows::request_window_close - Admit a Close for the registered lifetime.
//   EditorWindows::finish_startup_close - Promote a deferred Close or report that startup timed out.
//   EditorWindows::begin_startup_notice - Reserve one native startup notice for the editor.
//   EditorWindows::finish_startup_notice - Release the exact lifetime's native notice.
//   EditorWindows::quit_participants - Capture all ready editors or report the reason Quit is blocked.
//   EditorWindows::freeze_quit_editor - Stop new mutations after one editor approves Quit.
//   EditorWindows::commit_quit - Validate all frozen editors through the final profile update.
//   EditorWindows::unfreeze_editor - Release one editor after a failed individual Close.
// END_MODULE_MAP
// START_CHANGE_SUMMARY
//   - C-EDITOR-MULTIWINDOW T-003: bind an absent destination to exclusive creation for its entire picker approval.
//   - C-EDITOR-MULTIWINDOW T-005: defer Close through startup and distinguish starting editors in Quit.
//   - C-EDITOR-MULTIWINDOW T-003: time out reserved and attaching open tickets without touching adopted documents.
//   - C-EDITOR-MULTIWINDOW T-005: identify the active Close owner when an existing prompt blocks app Quit.
//   LAST_CHANGE: Preserve an unadopted external open while its exact editor commits Close.
// END_CHANGE_SUMMARY

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tauri::{
    AppHandle, Manager, WebviewWindow, WebviewWindowBuilder, WindowEvent,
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

    pub(crate) fn emit_private<R: tauri::Runtime, S: serde::Serialize>(
        &self,
        app: &AppHandle<R>,
        event: &str,
        payload: S,
    ) -> tauri::Result<bool> {
        self.deliver(app, event, payload, EditorWindows::ready_target)
    }

    pub(crate) fn emit_to_registered<R: tauri::Runtime, S: serde::Serialize>(
        &self,
        app: &AppHandle<R>,
        event: &str,
        payload: S,
    ) -> tauri::Result<bool> {
        self.deliver(app, event, payload, EditorWindows::target)
    }

    fn deliver<R: tauri::Runtime, S: serde::Serialize>(
        &self,
        app: &AppHandle<R>,
        event: &str,
        payload: S,
        resolve: fn(&EditorWindows, &str) -> Option<EditorTarget>,
    ) -> tauri::Result<bool> {
        // Capture the native handle before checking its registration. A later
        // replacement cannot redirect delivery through this captured handle.
        let Some(window) = app.get_webview_window(self.label()) else {
            return Ok(false);
        };
        if resolve(&app.state::<EditorWindows>(), self.label()).as_ref() != Some(self) {
            return Ok(false);
        }
        // Tauri's event bus also forwards addressed events to Any listeners.
        window.eval(editor_event_script(&editor_origin(app.config()), event, payload)?)?;
        Ok(true)
    }
}

fn editor_origin(config: &tauri::Config) -> String {
    if tauri::is_dev() {
        if let Some(dev_url) = &config.build.dev_url {
            return dev_url.origin().ascii_serialization();
        }
    }
    #[cfg(any(windows, target_os = "android"))]
    {
        let https = config
            .app
            .windows
            .iter()
            .find(|window| window.label == "main")
            .is_some_and(|window| window.use_https_scheme);
        let scheme = if https { "https" } else { "http" };
        format!("{scheme}://tauri.localhost")
    }
    #[cfg(not(any(windows, target_os = "android")))]
    {
        "tauri://localhost".to_owned()
    }
}

fn editor_event_script<S: serde::Serialize>(
    origin: &str,
    event: &str,
    payload: S,
) -> serde_json::Result<String> {
    let origin = serde_json::to_string(origin)?;
    let event = serde_json::to_string(&format!("mark:native:{event}"))?;
    let payload = serde_json::to_string(&serde_json::to_string(&payload)?)?;
    Ok(format!(
        "if (window.location.protocol + '//' + window.location.host === {origin}) {{ \
         window.dispatchEvent(new CustomEvent({event}, {{ detail: JSON.parse({payload}) }})); }}"
    ))
}

struct EditorRegistration {
    target: EditorTarget,
    session_id: u128,
    focus_order: u64,
    ready: tokio::sync::watch::Sender<bool>,
    closing: Option<EditorCloseRequest>,
    startup_close: Option<StartupClose>,
    cancelled_closes: HashMap<u128, std::time::Instant>,
}

impl EditorRegistration {
    fn begin_close_prompt(&mut self) -> Option<String> {
        let now = Instant::now();
        if self.closing.as_ref().is_some_and(|request| request.expires > now) {
            return None;
        }
        let token = rand::random::<u128>();
        self.closing = Some(EditorCloseRequest { token, expires: now + WINDOW_CLOSE_REQUEST_TTL });
        Some(format!("{token:032x}"))
    }

    fn take_close(&mut self, token: u128) -> Option<EditorCloseRequest> {
        if self.closing.as_ref()?.token != token {
            return None;
        }
        self.closing.take()
    }
}

const EDITOR_READY_TIMEOUT: Duration = Duration::from_secs(8);
const EMULATED_EDITOR_READY_TIMEOUT: Duration = Duration::from_secs(150);

fn editor_ready_timeout(emulated_x64: bool) -> Duration {
    if emulated_x64 {
        EMULATED_EDITOR_READY_TIMEOUT
    } else {
        EDITOR_READY_TIMEOUT
    }
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn is_windows_x64_on_arm64() -> bool {
    use std::ffi::{c_char, c_void};

    type Handle = *mut c_void;
    type FunctionAddress = unsafe extern "system" fn() -> isize;
    type IsWow64Process2 = unsafe extern "system" fn(Handle, *mut u16, *mut u16) -> i32;
    const IMAGE_FILE_MACHINE_ARM64: u16 = 0xaa64;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(module: *const c_char) -> Handle;
        fn GetProcAddress(module: Handle, name: *const c_char) -> Option<FunctionAddress>;
        fn GetCurrentProcess() -> Handle;
    }

    // Resolve the optional API at runtime to retain support for older Windows.
    // Kernel32 is already loaded, and both output slots are writable USHORTs.
    unsafe {
        let kernel32 = GetModuleHandleA(c"kernel32.dll".as_ptr());
        if kernel32.is_null() {
            return false;
        }
        let Some(address) = GetProcAddress(kernel32, c"IsWow64Process2".as_ptr()) else {
            return false;
        };
        let query = std::mem::transmute::<FunctionAddress, IsWow64Process2>(address);
        let mut process_machine = 0;
        let mut native_machine = 0;
        query(GetCurrentProcess(), &mut process_machine, &mut native_machine) != 0
            && native_machine == IMAGE_FILE_MACHINE_ARM64
    }
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
fn is_windows_x64_on_arm64() -> bool {
    false
}

pub(crate) const OPEN_ADOPTION_TIMEOUT: Duration = Duration::from_secs(5);

const WINDOW_CLOSE_REQUEST_TTL: std::time::Duration = std::time::Duration::from_secs(120);

struct EditorCloseRequest {
    token: u128,
    expires: std::time::Instant,
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum QuitAdmissionBlock {
    ClosePrompt(EditorTarget),
    EditorStarting(EditorTarget),
    Busy,
}

#[derive(PartialEq, Eq)]
enum StartupClose {
    Waiting,
    ShowingNotice,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum WindowCloseAction {
    Prompt(String),
    WaitForStartup,
    StartupTimedOut,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct OpenTicket(u128);

impl OpenTicket {
    pub(crate) fn wire(self) -> String {
        format!("{:032x}", self.0)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum OpenAdmission {
    Deliver(OpenTicket),
    Pending(EditorTarget),
    Focus(EditorTarget),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Adoption {
    Reserved,
    Attaching,
    Adopted,
}

struct DocumentClaim {
    editor: EditorTarget,
    ticket: OpenTicket,
    adoption: Adoption,
    replaces: Option<OpenTicket>,
    external_open: Option<crate::LaunchOpen>,
    adopted: tokio::sync::watch::Sender<bool>,
}

struct SaveSelection {
    request: String,
    target: Option<SaveDestination>,
}

struct SaveDestination {
    path: PathBuf,
    create_new: bool,
}

struct MutationReservation {
    editor: EditorTarget,
    paths: Vec<PathBuf>,
}

#[derive(Default)]
struct NativeEditors {
    windows: HashMap<String, EditorRegistration>,
    documents: HashMap<PathBuf, DocumentClaim>,
    mutations: HashMap<u128, MutationReservation>,
    quit_frozen: std::collections::HashSet<EditorTarget>,
    window_close_holds: HashMap<EditorTarget, tokio::sync::watch::Sender<()>>,
    quit_sealed: bool,
    save_selections: HashMap<(EditorTarget, String), SaveSelection>,
}

#[derive(Default)]
pub(crate) struct EditorWindows {
    inner: Mutex<NativeEditors>,
    focus_sequence: AtomicU64,
}

pub(crate) struct PathMutation<'a> {
    editors: &'a EditorWindows,
    nonce: u128,
    moved_paths: Option<(PathBuf, PathBuf)>,
}

impl PathMutation<'_> {
    pub(crate) fn prepare_saved_document(
        &self,
        editor: &EditorTarget,
        target: &Path,
        previous: Option<OpenTicket>,
    ) -> Result<Option<OpenTicket>, &'static str> {
        let mut state = self.editors.lock();
        if !EditorWindows::current(&state, editor) {
            return Err("MT_EDITOR_UNAVAILABLE");
        }
        if let Some(ticket) = previous {
            let old_claim = state.documents.values().any(|claim| {
                claim.ticket == ticket && claim.editor == *editor && claim.adoption == Adoption::Adopted
            });
            if !old_claim {
                return Err("MT_DOCUMENT_INVALID_OWNER");
            }
        }
        if let Some(claim) = state.documents.get(target) {
            if previous == Some(claim.ticket) {
                return Ok(None);
            }
            return Err("MT_DOCUMENT_DESTINATION_OWNED");
        }
        if !state.mutations.get(&self.nonce).is_some_and(|reservation| reservation.paths.iter().any(|path| path == target)) {
            return Err("MT_DOCUMENT_INVALID_PATH");
        }
        let ticket = OpenTicket(rand::random());
        state.documents.insert(target.to_owned(), DocumentClaim {
            editor: editor.clone(),
            ticket,
            adoption: Adoption::Attaching,
            replaces: previous,
            external_open: None,
            adopted: tokio::sync::watch::channel(false).0,
        });
        Ok(Some(ticket))
    }

    pub(crate) fn commit_move(mut self) {
        let Some((source, destination)) = self.moved_paths.take() else {
            return;
        };
        let mut state = self.editors.lock();
        if let Some(claim) = state.documents.remove(&source) {
            state.documents.insert(destination, claim);
        }
    }
}

impl Drop for PathMutation<'_> {
    fn drop(&mut self) {
        self.editors.lock().mutations.remove(&self.nonce);
    }
}

fn overlaps(first: &Path, second: &Path) -> bool {
    first.starts_with(second) || second.starts_with(first)
}

impl EditorWindows {
    fn lock(&self) -> MutexGuard<'_, NativeEditors> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[cfg(test)]
    pub(crate) fn register_primary(&self) -> Option<EditorTarget> {
        self.register_primary_session(None)
    }

    pub(crate) fn register_primary_session(&self, restored_session: Option<u128>) -> Option<EditorTarget> {
        self.register("main", restored_session)
    }

    pub(crate) fn session_identity(&self, target: &EditorTarget) -> Option<(u128, u64)> {
        self.lock().windows.get(target.label()).filter(|entry| entry.target == *target)
            .map(|entry| (entry.session_id, entry.focus_order))
    }

    pub(crate) fn session_writer_identity(&self, target: &EditorTarget) -> Option<(u128, u64)> {
        let state = self.lock();
        if state.quit_sealed || state.quit_frozen.contains(target) {
            return None;
        }
        state.windows.get(target.label()).filter(|entry| entry.target == *target)
            .map(|entry| (entry.session_id, entry.focus_order))
    }

    pub(crate) fn seed_focus_order(&self, focus_order: u64) {
        self.focus_sequence.fetch_max(focus_order, Ordering::Relaxed);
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
        let mut state = self.lock();
        if state.quit_sealed || !state.quit_frozen.is_empty() {
            return None;
        }
        let entries = &mut state.windows;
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
                ready: tokio::sync::watch::channel(false).0,
                closing: None,
                startup_close: None,
                cancelled_closes: HashMap::new(),
            },
        );
        Some(target)
    }

    pub(crate) fn target(&self, label: &str) -> Option<EditorTarget> {
        self.lock()
            .windows
            .get(label)
            .map(|entry| entry.target.clone())
    }

    pub(crate) fn ready_target(&self, label: &str) -> Option<EditorTarget> {
        let state = self.lock();
        let entries = &state.windows;
        let entry = entries.get(label)?;
        let ready = *entry.ready.borrow();
        ready.then(|| entry.target.clone())
    }

    pub(crate) fn mark_ready(&self, target: &EditorTarget) -> bool {
        let mut state = self.lock();
        let entries = &mut state.windows;
        let Some(entry) = entries.get_mut(target.label()) else {
            return false;
        };
        if entry.target != *target {
            return false;
        }
        entry.ready.send_replace(true);
        true
    }

    pub(crate) fn record_focus(&self, target: &EditorTarget) {
        let mut state = self.lock();
        let entries = &mut state.windows;
        if let Some(entry) = entries
            .get_mut(target.label())
            .filter(|entry| entry.target == *target)
        {
            entry.focus_order = self.focus_sequence.fetch_add(1, Ordering::Relaxed) + 1;
        }
    }

    /// (label, ready, focus order) of every registered editor, for `mark cli`
    /// window resolution. Read-only: no document state is kept here.
    pub(crate) fn cli_snapshot(&self) -> Vec<(String, bool, u64)> {
        let mut windows: Vec<(String, bool, u64)> = self
            .lock()
            .windows
            .values()
            .map(|entry| (entry.target.label().to_string(), *entry.ready.borrow(), entry.focus_order))
            .collect();
        windows.sort();
        windows
    }

    pub(crate) fn attention_target(&self) -> Option<EditorTarget> {
        self.latest_editor(true, None)
    }

    pub(crate) fn launch_target(&self, excluded: Option<&EditorTarget>) -> Option<EditorTarget> {
        self.latest_editor(false, excluded)
    }

    fn latest_editor(&self, require_ready: bool, excluded: Option<&EditorTarget>) -> Option<EditorTarget> {
        self.lock()
            .windows
            .values()
            .filter(|entry| (!require_ready || *entry.ready.borrow()) && excluded != Some(&entry.target))
            .max_by_key(|entry| (entry.focus_order, entry.target.label() == "main", entry.target.label()))
            .map(|entry| entry.target.clone())
    }

    pub(crate) fn booting_primary_for_quit(&self) -> Option<EditorTarget> {
        let state = self.lock();
        if state.windows.len() != 1 {
            return None;
        }
        let primary = state.windows.get("main")?;
        let ready = *primary.ready.borrow();
        (!ready).then(|| primary.target.clone())
    }

    pub(crate) fn quit_participants(&self) -> Result<Vec<EditorTarget>, QuitAdmissionBlock> {
        let state = self.lock();
        let mut editors: Vec<_> = state.windows.values().collect();
        editors.sort_by_key(|editor| (std::cmp::Reverse(editor.focus_order), editor.target.label()));
        let now = Instant::now();
        if let Some(editor) = editors.iter().find(|editor| {
            editor.closing.as_ref().is_some_and(|request| request.expires > now)
                || (*editor.ready.borrow() && editor.startup_close == Some(StartupClose::Waiting))
        }) {
            return Err(QuitAdmissionBlock::ClosePrompt(editor.target.clone()));
        }
        if state.quit_sealed || !state.quit_frozen.is_empty() {
            return Err(QuitAdmissionBlock::Busy);
        }
        if let Some(editor) = editors.iter().find(|editor| !*editor.ready.borrow()) {
            return Err(QuitAdmissionBlock::EditorStarting(editor.target.clone()));
        }
        Ok(editors.into_iter().map(|editor| editor.target.clone()).collect())
    }

    pub(crate) fn freeze_quit_editor(&self, editor: &EditorTarget) -> bool {
        let mut state = self.lock();
        if !Self::current(&state, editor) || state.quit_sealed
            || state.windows.get(editor.label()).is_some_and(|entry| {
                entry.closing.as_ref().is_some_and(|request| request.expires > std::time::Instant::now())
            })
            || state.mutations.values().any(|reservation| reservation.editor == *editor)
            || state.documents.values().any(|claim| claim.editor == *editor && claim.adoption != Adoption::Adopted)
        {
            return false;
        }
        state.quit_frozen.insert(editor.clone())
    }

    pub(crate) fn unfreeze_editor(&self, editor: &EditorTarget) {
        let mut state = self.lock();
        state.quit_frozen.remove(editor);
        state.window_close_holds.remove(editor);
    }

    #[cfg(test)]
    pub(crate) fn unfreeze_quit(&self) {
        let mut state = self.lock();
        state.quit_frozen.clear();
        state.quit_sealed = false;
    }

    pub(crate) fn commit_quit(
        &self,
        participants: &[EditorTarget],
        persist: impl FnOnce(Vec<(u128, u64)>) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut state = self.lock();
        if state.quit_sealed
            || state.windows.len() != participants.len()
            || state.quit_frozen.len() != participants.len()
            || participants.iter().any(|editor| !Self::current(&state, editor) || !state.quit_frozen.contains(editor))
        {
            return Err("MT_EDITOR_QUIT_STALE".into());
        }
        state.quit_sealed = true;
        let identities = participants.iter().enumerate().map(|(index, editor)| {
            let entry = &state.windows[editor.label()];
            // The native Quit prompts may have raised windows since the capture.
            (entry.session_id, (participants.len() - index) as u64)
        }).collect();
        let result = persist(identities);
        if result.is_err() {
            state.quit_sealed = false;
        }
        result
    }

    pub(crate) fn target_for_session(&self, id: u128) -> Option<EditorTarget> {
        self.lock().windows.values().find(|entry| entry.session_id == id).map(|entry| entry.target.clone())
    }

    pub(crate) async fn await_ready(&self, editor: &EditorTarget) -> bool {
        static EMULATED_X64: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let limit = editor_ready_timeout(*EMULATED_X64.get_or_init(is_windows_x64_on_arm64));
        self.await_ready_with_limit(editor, limit).await
    }

    async fn await_ready_with_limit(&self, editor: &EditorTarget, limit: Duration) -> bool {
        let mut ready = {
            let state = self.lock();
            let Some(entry) = state.windows.get(editor.label()).filter(|entry| entry.target == *editor) else {
                return false;
            };
            entry.ready.subscribe()
        };
        if *ready.borrow() {
            return self.ready_target(editor.label()).as_ref() == Some(editor);
        }
        let started = Instant::now();
        let completed = tokio::time::timeout(limit, ready.wait_for(|ready| *ready))
            .await
            .is_ok_and(|result| result.is_ok())
            && self.ready_target(editor.label()).as_ref() == Some(editor);
        safe_eprintln!(
            "[m001][lifecycle][BLOCK_EDITOR_READY_WAIT elapsed_ms={} limit_ms={} ready={completed}]",
            started.elapsed().as_millis(),
            limit.as_millis(),
        );
        completed
    }

    #[cfg(test)]
    pub(crate) fn begin_window_close(&self, target: &EditorTarget) -> Option<String> {
        if self.ready_target(target.label()).as_ref() != Some(target) {
            return None;
        }
        match self.request_window_close(target) {
            Some(WindowCloseAction::Prompt(token)) => Some(token),
            _ => None,
        }
    }

    pub(crate) fn request_window_close(&self, target: &EditorTarget) -> Option<WindowCloseAction> {
        let mut state = self.lock();
        if state.quit_sealed || state.quit_frozen.contains(target) {
            return None;
        }
        let editor = state.windows.get_mut(target.label()).filter(|editor| {
            editor.target == *target && editor.startup_close.is_none()
        })?;
        if *editor.ready.borrow() {
            return editor.begin_close_prompt().map(WindowCloseAction::Prompt);
        }
        editor.startup_close = Some(StartupClose::Waiting);
        Some(WindowCloseAction::WaitForStartup)
    }

    pub(crate) fn finish_startup_close(&self, target: &EditorTarget) -> Option<WindowCloseAction> {
        let mut state = self.lock();
        let quit_blocks_close = state.quit_sealed || state.quit_frozen.contains(target);
        let editor = state.windows.get_mut(target.label()).filter(|editor| {
            editor.target == *target && editor.startup_close == Some(StartupClose::Waiting)
        })?;
        editor.startup_close = None;
        if quit_blocks_close {
            return None;
        }
        if *editor.ready.borrow() {
            return editor.begin_close_prompt().map(WindowCloseAction::Prompt);
        }
        Some(WindowCloseAction::StartupTimedOut)
    }

    pub(crate) fn begin_startup_notice(&self, target: &EditorTarget) -> bool {
        let mut state = self.lock();
        let Some(editor) = state.windows.get_mut(target.label()).filter(|editor| {
            editor.target == *target && editor.startup_close.is_none() && !*editor.ready.borrow()
        }) else {
            return false;
        };
        editor.startup_close = Some(StartupClose::ShowingNotice);
        true
    }

    pub(crate) fn finish_startup_notice(&self, target: &EditorTarget) {
        let mut state = self.lock();
        if let Some(editor) = state.windows.get_mut(target.label()).filter(|editor| {
            editor.target == *target && editor.startup_close == Some(StartupClose::ShowingNotice)
        }) {
            editor.startup_close = None;
        }
    }

    fn take_window_close(&self, target: &EditorTarget, token: &str) -> Option<EditorCloseRequest> {
        let token = u128::from_str_radix(token, 16).ok()?;
        let mut state = self.lock();
        let editor = state.windows.get_mut(target.label()).filter(|editor| editor.target == *target)?;
        editor.take_close(token)
    }

    pub(crate) fn settle_window_close(&self, target: &EditorTarget, token: &str) -> bool {
        self.take_window_close(target, token)
            .is_some_and(|request| request.expires > std::time::Instant::now())
    }

    pub(crate) fn freeze_window_close(&self, target: &EditorTarget, token: &str) -> Result<(), &'static str> {
        let token = u128::from_str_radix(token, 16).map_err(|_| "MT_EDITOR_CLOSE_STALE")?;
        let mut state = self.lock();
        let request = state.windows.get_mut(target.label())
            .filter(|editor| editor.target == *target)
            .and_then(|editor| editor.take_close(token))
            .filter(|request| request.expires > Instant::now());
        if request.is_none() {
            return Err("MT_EDITOR_CLOSE_STALE");
        }
        if state.quit_sealed || state.quit_frozen.contains(target)
            || state.mutations.values().any(|reservation| reservation.editor == *target)
            || state.documents.values().any(|claim| {
                claim.editor == *target && claim.adoption != Adoption::Adopted && claim.external_open.is_none()
            })
        {
            return Err("MT_EDITOR_CLOSE_BUSY");
        }
        state.quit_frozen.insert(target.clone());
        state.window_close_holds.insert(target.clone(), tokio::sync::watch::channel(()).0);
        Ok(())
    }

    pub(crate) fn cancel_window_close(&self, target: &EditorTarget, token: &str) -> bool {
        let Ok(token) = u128::from_str_radix(token, 16) else {
            return false;
        };
        let mut state = self.lock();
        let Some(editor) = state.windows.get_mut(target.label()).filter(|editor| editor.target == *target) else {
            return false;
        };
        let now = std::time::Instant::now();
        editor.cancelled_closes.retain(|_, expires| *expires > now);
        if editor.cancelled_closes.contains_key(&token) {
            return true;
        }
        if editor.take_close(token).is_none() {
            return false;
        }
        editor.cancelled_closes.insert(token, now + WINDOW_CLOSE_REQUEST_TTL);
        true
    }

    pub(crate) fn adopted_owner(&self, path: &Path) -> Option<EditorTarget> {
        self.lock().documents.get(path).filter(|claim| claim.adoption == Adoption::Adopted)
            .map(|claim| claim.editor.clone())
    }

    pub(crate) fn remove(&self, target: &EditorTarget) -> Vec<crate::LaunchOpen> {
        let mut state = self.lock();
        let mut external = Vec::new();
        let entries = &mut state.windows;
        if entries
            .get(target.label())
            .is_some_and(|entry| entry.target == *target)
        {
            entries.remove(target.label());
            state.documents.retain(|_, claim| {
                if claim.editor != *target {
                    return true;
                }
                external.extend(claim.external_open.take());
                false
            });
            state.save_selections.retain(|(editor, _), _| editor != target);
            state.quit_frozen.remove(target);
            state.window_close_holds.remove(target);
        }
        external
    }
}

impl EditorWindows {
    fn current(state: &NativeEditors, target: &EditorTarget) -> bool {
        state
            .windows
            .get(target.label())
            .is_some_and(|entry| entry.target == *target)
    }

    pub(crate) fn reserve_open(
        &self,
        target: &EditorTarget,
        canonical: PathBuf,
    ) -> Result<OpenAdmission, &'static str> {
        self.reserve_document_open(target, canonical, None)
    }

    pub(crate) fn reserve_document_open(
        &self,
        target: &EditorTarget,
        canonical: PathBuf,
        external_open: Option<crate::LaunchOpen>,
    ) -> Result<OpenAdmission, &'static str> {
        let mut state = self.lock();
        if !Self::current(&state, target) {
            return Err("MT_EDITOR_UNAVAILABLE");
        }
        if state.quit_sealed || state.quit_frozen.contains(target) {
            return Err("MT_EDITOR_QUIT_FROZEN");
        }
        if !canonical.is_absolute() {
            return Err("MT_DOCUMENT_INVALID_PATH");
        }
        if state
            .mutations
            .values()
            .flat_map(|reservation| &reservation.paths)
            .any(|path| overlaps(path, &canonical))
        {
            return Err("MT_DOCUMENT_PATH_BUSY");
        }
        if let Some(claim) = state.documents.get(&canonical) {
            if state.quit_frozen.contains(&claim.editor) {
                return Err("MT_EDITOR_QUIT_FROZEN");
            }
            return Ok(if claim.adoption == Adoption::Adopted {
                OpenAdmission::Focus(claim.editor.clone())
            } else {
                OpenAdmission::Pending(claim.editor.clone())
            });
        }
        let ticket = OpenTicket(rand::random());
        state.documents.insert(
            canonical,
            DocumentClaim {
                editor: target.clone(),
                ticket,
                adoption: Adoption::Reserved,
                replaces: None,
                external_open,
                adopted: tokio::sync::watch::channel(false).0,
            },
        );
        Ok(OpenAdmission::Deliver(ticket))
    }

    fn apply_open_transition(
        &self,
        editor: &EditorTarget,
        ticket: OpenTicket,
        action: DocumentTransition,
    ) -> Result<bool, tokio::sync::watch::Receiver<()>> {
        let mut guard = self.lock();
        let state = &mut *guard;
        let Some((pathname, claim)) = state.documents.iter_mut().find(|(_, claim)| {
            claim.ticket == ticket && claim.editor == *editor
        }) else {
            return Ok(false);
        };
        if claim.adoption != Adoption::Adopted && claim.external_open.is_some() {
            if let Some(hold) = state.window_close_holds.get(editor) {
                return Err(hold.subscribe());
            }
        }
        match (action, claim.adoption) {
            (DocumentTransition::Begin, Adoption::Reserved) => claim.adoption = Adoption::Attaching,
            (DocumentTransition::Commit, Adoption::Attaching) => {
                let pathname = pathname.clone();
                if let Some(previous) = claim.replaces {
                    let Some(old_path) = state.documents.iter().find_map(|(path, old)| {
                        (old.ticket == previous && old.editor == *editor && old.adoption == Adoption::Adopted)
                            .then(|| path.clone())
                    }) else {
                        state.documents.remove(&pathname);
                        return Ok(false);
                    };
                    state.documents.remove(&old_path);
                }
                let claim = state.documents.get_mut(&pathname).expect("owned attachment");
                claim.replaces = None;
                claim.external_open = None;
                claim.adoption = Adoption::Adopted;
                claim.adopted.send_replace(true);
            }
            (DocumentTransition::Decline | DocumentTransition::Release, Adoption::Attaching)
            | (DocumentTransition::Release, Adoption::Adopted) => {
                if claim.adoption == Adoption::Adopted && state.quit_frozen.contains(editor) {
                    return Ok(false);
                }
                let pathname = pathname.clone();
                state.documents.remove(&pathname);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    async fn transition_document(&self, editor: &EditorTarget, ticket: OpenTicket, action: DocumentTransition) -> bool {
        loop {
            match self.apply_open_transition(editor, ticket, action) {
                Ok(applied) => return applied,
                Err(mut hold) => { let _ = hold.changed().await; }
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn begin_adoption(&self, editor: &EditorTarget, ticket: &str) -> bool {
        self.test_document_transition(editor, ticket, DocumentTransition::Begin)
    }

    #[cfg(test)]
    pub(crate) fn commit_adoption(&self, editor: &EditorTarget, ticket: &str) -> bool {
        self.test_document_transition(editor, ticket, DocumentTransition::Commit)
    }

    #[cfg(test)]
    pub(crate) fn decline_adoption(&self, editor: &EditorTarget, ticket: &str) -> bool {
        self.test_document_transition(editor, ticket, DocumentTransition::Decline)
    }

    #[cfg(test)]
    pub(crate) fn release_document(&self, editor: &EditorTarget, ticket: &str) -> bool {
        self.test_document_transition(editor, ticket, DocumentTransition::Release)
    }

    #[cfg(test)]
    fn test_document_transition(&self, editor: &EditorTarget, ticket: &str, action: DocumentTransition) -> bool {
        u128::from_str_radix(ticket, 16)
            .is_ok_and(|ticket| self.apply_open_transition(editor, OpenTicket(ticket), action).unwrap_or(false))
    }

    pub(crate) fn document_ticket(&self, editor: &EditorTarget, pathname: &Path) -> Option<OpenTicket> {
        self.lock().documents.get(pathname).filter(|claim| claim.editor == *editor).map(|claim| claim.ticket)
    }

    pub(crate) async fn await_document_adoption(
        &self,
        editor: &EditorTarget,
        pathname: &Path,
        ticket: OpenTicket,
    ) -> bool {
        self.wait_for_open_adoption(editor, pathname, ticket, OPEN_ADOPTION_TIMEOUT).await
    }

    pub(crate) async fn open_delivery_expired(
        &self,
        editor: &EditorTarget,
        pathname: &Path,
        ticket: OpenTicket,
        limit: Duration,
    ) -> bool {
        loop {
            if self.wait_for_open_adoption(editor, pathname, ticket, limit).await {
                return false;
            }
            match self.expire_open_claim(editor, pathname, ticket) {
                Ok(expired) => return expired,
                Err(mut hold) => { let _ = hold.changed().await; }
            }
        }
    }

    fn expire_open_claim(
        &self,
        editor: &EditorTarget,
        pathname: &Path,
        ticket: OpenTicket,
    ) -> Result<bool, tokio::sync::watch::Receiver<()>> {
        let mut state = self.lock();
        let Some(claim) = state.documents.get(pathname).filter(|claim| {
            claim.editor == *editor && claim.ticket == ticket && claim.adoption != Adoption::Adopted
        }) else {
            return Ok(false);
        };
        if let Some(hold) = state.window_close_holds.get(editor).filter(|_| claim.external_open.is_some()) {
            return Err(hold.subscribe());
        }
        state.documents.remove(pathname);
        Ok(true)
    }

    async fn wait_for_open_adoption(
        &self,
        editor: &EditorTarget,
        pathname: &Path,
        ticket: OpenTicket,
        limit: Duration,
    ) -> bool {
        let mut adopted = {
            let state = self.lock();
            let Some(claim) = state.documents.get(pathname).filter(|claim| claim.editor == *editor && claim.ticket == ticket) else {
                return false;
            };
            claim.adopted.subscribe()
        };
        let completed = tokio::time::timeout(limit, adopted.wait_for(|adopted| *adopted))
            .await.is_ok_and(|result| result.is_ok());
        completed && self.lock().documents.get(pathname).is_some_and(|claim| {
            claim.ticket == ticket && claim.adoption == Adoption::Adopted
        })
    }

    pub(crate) fn cancel_delivery(&self, editor: &EditorTarget, ticket: OpenTicket) -> bool {
        let mut state = self.lock();
        let count = state.documents.len();
        state.documents.retain(|_, claim| {
            claim.ticket != ticket || claim.editor != *editor || claim.adoption != Adoption::Reserved
        });
        count != state.documents.len()
    }

    pub(crate) fn begin_save_picker(
        &self,
        editor: &EditorTarget,
        document: &str,
        request: &str,
    ) -> bool {
        let mut state = self.lock();
        if !Self::current(&state, editor) || state.quit_frozen.contains(editor) {
            return false;
        }
        state.save_selections.insert(
            (editor.clone(), document.into()),
            SaveSelection { request: request.into(), target: None },
        );
        true
    }

    pub(crate) fn settle_save_picker(
        &self,
        editor: &EditorTarget,
        document: &str,
        request: &str,
        path: Option<PathBuf>,
    ) -> bool {
        // Check existence before locking the registry. If it is unknown, only allow creation.
        let target = path.map(|path| SaveDestination {
            create_new: !path.try_exists().unwrap_or(false),
            path,
        });
        let mut state = self.lock();
        let key = (editor.clone(), document.into());
        let Some(selection) = state.save_selections.get_mut(&key) else {
            return false;
        };
        if selection.request != request || selection.target.is_some() {
            return false;
        }
        if target.is_some() {
            selection.target = target;
        } else {
            state.save_selections.remove(&key);
        }
        true
    }

    pub(crate) fn consume_save_target(
        &self,
        editor: &EditorTarget,
        document: &str,
        request: &str,
        path: &Path,
    ) -> Option<bool> {
        let mut state = self.lock();
        let key = (editor.clone(), document.into());
        let selection = state.save_selections.get(&key).filter(|selection| selection.request == request)?;
        let target = selection.target.as_ref().filter(|target| target.path == path)?;
        let create_new = target.create_new;
        state.save_selections.remove(&key);
        Some(create_new)
    }

    pub(crate) fn reserve_mutation(
        &self,
        editor: &EditorTarget,
        paths: &[&Path],
    ) -> Result<PathMutation<'_>, &'static str> {
        self.reserve_paths(editor, paths, None, None)
    }

    pub(crate) fn reserve_save_target(
        &self,
        editor: &EditorTarget,
        source: Option<&Path>,
        target: &Path,
    ) -> Result<PathMutation<'_>, &'static str> {
        let protected_destination = (source != Some(target)).then_some(target);
        let paths = match source {
            Some(source) if source != target => vec![source, target],
            _ => vec![target],
        };
        self.reserve_paths(editor, &paths, protected_destination, None)
    }

    pub(crate) fn save_source_claim(
        &self,
        editor: &EditorTarget,
        source: Option<&Path>,
        supplied_ticket: Option<&str>,
    ) -> Result<Option<OpenTicket>, &'static str> {
        let state = self.lock();
        match (source.and_then(|path| state.documents.get(path)), supplied_ticket) {
            (None, None) => Ok(None),
            (Some(claim), Some(ticket))
                if claim.editor == *editor
                    && claim.adoption == Adoption::Adopted
                    && u128::from_str_radix(ticket, 16).ok() == Some(claim.ticket.0) =>
            {
                Ok(Some(claim.ticket))
            }
            _ => Err("MT_DOCUMENT_INVALID_OWNER"),
        }
    }

    pub(crate) fn reserve_move(
        &self,
        editor: &EditorTarget,
        source: &Path,
        destination: &Path,
    ) -> Result<PathMutation<'_>, &'static str> {
        if source != destination && overlaps(source, destination) {
            return Err("MT_DOCUMENT_INVALID_PATH");
        }
        let protected_destination = (source != destination).then_some(destination);
        self.reserve_paths(editor, &[source, destination], protected_destination, Some((source, destination)))
    }

    fn reserve_paths(
        &self,
        editor: &EditorTarget,
        paths: &[&Path],
        protected_destination: Option<&Path>,
        moved_paths: Option<(&Path, &Path)>,
    ) -> Result<PathMutation<'_>, &'static str> {
        let mut state = self.lock();
        if !Self::current(&state, editor) {
            return Err("MT_EDITOR_UNAVAILABLE");
        }
        if state.quit_sealed || state.quit_frozen.contains(editor) {
            return Err("MT_EDITOR_QUIT_FROZEN");
        }
        if paths.iter().any(|path| !path.is_absolute()) {
            return Err("MT_DOCUMENT_INVALID_PATH");
        }
        if state.documents.iter().any(|(path, claim)| {
            let target_is_another_document = protected_destination.is_some_and(|destination| overlaps(path, destination));
            (claim.editor != *editor || claim.adoption != Adoption::Adopted || target_is_another_document)
                && paths.iter().any(|candidate| overlaps(path, candidate))
        }) {
            return Err("MT_DOCUMENT_PATH_OWNED");
        }
        if state
            .mutations
            .values()
            .flat_map(|reservation| &reservation.paths)
            .any(|path| paths.iter().any(|candidate| overlaps(path, candidate)))
        {
            return Err("MT_DOCUMENT_PATH_BUSY");
        }
        let nonce = rand::random();
        state
            .mutations
            .insert(nonce, MutationReservation {
                editor: editor.clone(),
                paths: paths.iter().map(|path| path.to_path_buf()).collect(),
            });
        Ok(PathMutation {
            editors: self,
            nonce,
            moved_paths: moved_paths.map(|(source, destination)| (source.to_owned(), destination.to_owned())),
        })
    }
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum DocumentTransition {
    Begin,
    Commit,
    Decline,
    Release,
}

#[tauri::command]
pub(crate) async fn mt_document_transition(
    window: WebviewWindow,
    editors: tauri::State<'_, EditorWindows>,
    ticket: String,
    action: DocumentTransition,
) -> Result<bool, String> {
    let Some(editor) = editors.ready_target(window.label()) else {
        return Ok(false);
    };
    if ticket.len() != 32 {
        return Ok(false);
    }
    let Ok(ticket) = u128::from_str_radix(&ticket, 16) else {
        return Ok(false);
    };
    Ok(editors.transition_document(&editor, OpenTicket(ticket), action).await)
}

fn retire_editor(app: &AppHandle, target: &EditorTarget) {
    let windows = app.state::<EditorWindows>();
    if windows.target(target.label()).as_ref() != Some(target) {
        return;
    }
    app.state::<crate::m058_window_effects::WindowEffectsState>()
        .remove(target.label());
    let mut retry = windows.remove(target);
    app.state::<crate::m001_save_close::AppQuit>().editor_destroyed();
    retry.extend(app.state::<crate::PendingOpens>().remove_target(target));
    app.state::<crate::m013b::SearchRegistry>().cancel_owner(target);
    app.state::<crate::m013b::WatchRegistry>().remove_owner(target);
    app.state::<crate::m013b::SecurityCtx>().remove_editor(target);
    crate::retry_launch_opens(app.clone(), retry, Some(target.clone()));
}

pub(crate) fn track_window(window: &WebviewWindow, target: EditorTarget) {
    let app = window.app_handle().clone();
    app.state::<crate::m013b::SecurityCtx>()
        .register_editor(&target);
    window.on_window_event(move |event| match event {
        WindowEvent::Focused(true) => {
            app.state::<EditorWindows>().record_focus(&target);
            let _ = target.emit_private(&app, "mt::editor-menu-state-requested", ());
        }
        WindowEvent::Destroyed => retire_editor(&app, &target),
        _ => {}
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

pub(crate) fn destroy_editor_window(window: &WebviewWindow) -> tauri::Result<()> {
    #[cfg(target_os = "linux")]
    {
        // GTK keeps the attached menu items in the application menu cache.
        // Detach while the native window is still valid so later popups can
        // read labels from the surviving menu instances.
        if let Err(error) = window.remove_menu() {
            safe_eprintln!("[m001][editor_windows][BLOCK_DETACH_MENU_FAILED reason={error}]");
        }
    }
    #[cfg(target_os = "macos")]
    {
        let deferred = window.clone();
        return window.with_webview(move |webview| {
            // Runs on the main thread. The native destroy is queued only after
            // the WebView reports that its empty document settled.
            let queue = deferred.clone();
            let target = deferred.clone();
            let raw = webview.inner() as usize;
            teardown_then_destroy(
                move |settled| macos_teardown_webview(raw as *mut std::ffi::c_void, settled),
                move |destroy| {
                    if let Err(error) = queue.run_on_main_thread(destroy) {
                        safe_eprintln!("[m001][editor_windows][BLOCK_DEFERRED_DESTROY_QUEUE_FAILED reason={error}]");
                    }
                },
                Box::new(move || {
                    if let Err(error) = target.destroy() {
                        safe_eprintln!("[m001][editor_windows][BLOCK_DEFERRED_DESTROY_FAILED reason={error}]");
                    }
                }),
            );
        });
    }
    #[allow(unreachable_code)]
    window.destroy()
}

// C-WEBKIT-CLOSE-TEARDOWN: the WebView is made inert before its window goes
// away. The teardown hands back a one-shot `settled` continuation; the destroy
// is queued only when that continuation runs.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn teardown_then_destroy(
    teardown: impl FnOnce(Box<dyn FnOnce() + Send>),
    schedule: impl FnOnce(Box<dyn FnOnce() + Send>) + Send + 'static,
    destroy: Box<dyn FnOnce() + Send>,
) {
    teardown(Box::new(move || schedule(destroy)));
}

// Public AppKit and WebKit API only. Stop loading, replace the page with an
// empty document and wait for WebKit to report that navigation settled (finish,
// failure or web content process loss), then drop the delegates, detach the view
// from its window and run `settled`.
#[cfg(target_os = "macos")]
mod webview_teardown {
    use cocoa::base::{id, nil};
    use cocoa::foundation::NSString;
    use objc::declare::ClassDecl;
    use objc::runtime::{Class, Object, Sel};
    use objc::{class, msg_send, sel, sel_impl};
    use std::ffi::c_void;
    use std::sync::Once;

    const SETTLED_IVAR: &str = "markSettled";

    fn delegate_class() -> &'static Class {
        static REGISTER: Once = Once::new();
        REGISTER.call_once(|| {
            let mut decl = ClassDecl::new("MarkTeardownNavigationDelegate", class!(NSObject))
                .expect("teardown delegate class registers once");
            decl.add_ivar::<*mut c_void>(SETTLED_IVAR);
            unsafe {
                decl.add_method(
                    sel!(webView:didFinishNavigation:),
                    settle as extern "C" fn(&Object, Sel, id, id),
                );
                decl.add_method(
                    sel!(webView:didFailNavigation:withError:),
                    settle_failed as extern "C" fn(&Object, Sel, id, id, id),
                );
                decl.add_method(
                    sel!(webView:didFailProvisionalNavigation:withError:),
                    settle_failed as extern "C" fn(&Object, Sel, id, id, id),
                );
                decl.add_method(
                    sel!(webViewWebContentProcessDidTerminate:),
                    settle_terminated as extern "C" fn(&Object, Sel, id),
                );
            }
            decl.register();
        });
        Class::get("MarkTeardownNavigationDelegate").expect("registered")
    }

    extern "C" fn settle(this: &Object, _: Sel, webview: id, _: id) {
        finish(this, webview);
    }
    extern "C" fn settle_failed(this: &Object, _: Sel, webview: id, _: id, _: id) {
        finish(this, webview);
    }
    extern "C" fn settle_terminated(this: &Object, _: Sel, webview: id) {
        finish(this, webview);
    }

    fn finish(this: &Object, webview: id) {
        unsafe {
            let slot = this as *const Object as *mut Object;
            let raw: *mut c_void = *(*slot).get_ivar(SETTLED_IVAR);
            if raw.is_null() {
                return;
            }
            (*slot).set_ivar::<*mut c_void>(SETTLED_IVAR, std::ptr::null_mut());
            let settled = Box::from_raw(raw as *mut Box<dyn FnOnce() + Send>);
            let _: () = msg_send![webview, setNavigationDelegate: nil];
            let _: () = msg_send![webview, removeFromSuperview];
            safe_eprintln!("[m001][editor_windows][BLOCK_WEBVIEW_TORN_DOWN]");
            let _: id = msg_send![this, autorelease];
            (*settled)();
        }
    }

    pub(super) fn tear_down(webview: *mut c_void, settled: Box<dyn FnOnce() + Send>) {
        if webview.is_null() {
            settled();
            return;
        }
        let webview = webview as id;
        unsafe {
            let delegate: id = msg_send![delegate_class(), new];
            let boxed: *mut Box<dyn FnOnce() + Send> = Box::into_raw(Box::new(settled));
            (*delegate).set_ivar::<*mut c_void>(SETTLED_IVAR, boxed as *mut c_void);
            let _: () = msg_send![webview, stopLoading];
            let _: () = msg_send![webview, setUIDelegate: nil];
            let _: () = msg_send![webview, setNavigationDelegate: delegate];
            let empty = NSString::alloc(nil).init_str("");
            let _: id = msg_send![webview, loadHTMLString: empty baseURL: nil];
        }
    }
}

#[cfg(target_os = "macos")]
fn macos_teardown_webview(webview: *mut std::ffi::c_void, settled: Box<dyn FnOnce() + Send>) {
    webview_teardown::tear_down(webview, settled);
}

// Maps the main-thread build result onto the caller-facing error. A dropped
// completion sender means the build never reported back.
fn editor_build_outcome<T, E: ToString>(
    received: Result<Result<T, E>, tokio::sync::oneshot::error::RecvError>,
) -> Result<(), String> {
    match received {
        Ok(built) => built.map(|_| ()).map_err(|error| error.to_string()),
        Err(_) => Err("editor creation was interrupted".to_string()),
    }
}

// Keep the caller asynchronous. Windows cannot synchronously create a
// WebView2 window inside a native menu, callback, or IPC handler.
pub(crate) async fn create_editor_window(
    app: AppHandle,
    restored_session: Option<u128>,
    show_immediately: bool,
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
    template.focus = show_immediately;
    let (complete, result) = tokio::sync::oneshot::channel();
    let build_app = app.clone();
    let build_target = target.clone();
    let scheduled = app.run_on_main_thread(move || {
        let built = (|| {
            let window = WebviewWindowBuilder::from_config(&build_app, &template)?.build()?;
            track_window(&window, build_target.clone());
            apply_editor_chrome(&window);
            crate::m001_save_close::wire_close_handler(&window);
            #[cfg(not(target_os = "macos"))]
            let _ = window.hide_menu();
            if show_immediately {
                if let Err(error) = window.show() {
                    let _ = destroy_editor_window(&window);
                    return Err(error);
                }
            }
            Ok(window)
        })();
        // A queued Destroyed event can arrive after an unsuccessful show.
        // Retire the lifetime on this thread before reporting a failed build.
        if built.is_err() {
            retire_editor(&build_app, &build_target);
        }
        if let Err(Ok(window)) = complete.send(built) {
            let _ = destroy_editor_window(&window);
            retire_editor(&build_app, &build_target);
        }
    });

    let outcome = match scheduled {
        Ok(()) => editor_build_outcome(result.await),
        Err(error) => Err(error.to_string()),
    };
    if let Err(error) = outcome {
        retire_editor(&app, &target);
        return Err(error);
    }
    Ok(target)
}

#[cfg(test)]
mod close_open_handoff {
    use super::*;
    use std::future::{poll_fn, Future};
    use std::pin::{pin, Pin};
    use std::task::Poll;

    #[tokio::test]
    async fn editor_build_outcome_reports_build_failure_and_interruption() {
        assert_eq!(editor_build_outcome::<(), String>(Ok(Ok(()))), Ok(()));
        assert_eq!(
            editor_build_outcome::<(), String>(Ok(Err("webview build failed".to_string()))),
            Err("webview build failed".to_string())
        );
        let (sender, receiver) = tokio::sync::oneshot::channel::<Result<(), String>>();
        drop(sender);
        assert_eq!(
            editor_build_outcome(receiver.await),
            Err("editor creation was interrupted".to_string())
        );
    }

    fn editor() -> (EditorWindows, EditorTarget) {
        let windows = EditorWindows::default();
        let target = windows.register_primary().unwrap();
        windows.mark_ready(&target);
        (windows, target)
    }

    fn external_claim(windows: &EditorWindows, target: &EditorTarget, path: &Path) -> (OpenTicket, crate::LaunchOpen) {
        let request = crate::LaunchOpen {
            path: path.to_str().unwrap().to_owned(), preview: false, watch: true, diff: false, retried: false,
        };
        let OpenAdmission::Deliver(ticket) = windows.reserve_document_open(target, path.to_owned(), Some(request.clone())).unwrap()
        else { panic!("fresh document must be delivered"); };
        (ticket, request)
    }

    async fn observe<F: Future>(mut future: Pin<&mut F>) -> Poll<F::Output> {
        poll_fn(|cx| Poll::Ready(future.as_mut().poll(cx))).await
    }

    #[tokio::test]
    async fn approved_close_retires_the_attaching_recipient_and_transfers_external_input_once() {
        let (windows, target) = editor();
        let other = windows.reserve_editor(None).unwrap();
        windows.mark_ready(&other);
        let folder = tempfile::tempdir().unwrap();
        let path = &folder.path().canonicalize().unwrap().join("pending-external.md");
        let (ticket, request) = external_claim(&windows, &target, path);
        assert!(windows.begin_adoption(&target, &ticket.wire()));

        let close = windows.begin_window_close(&target).unwrap();
        assert_eq!(windows.freeze_window_close(&other, &close), Err("MT_EDITOR_CLOSE_STALE"));
        assert_eq!(windows.freeze_window_close(&target, &close), Ok(()));
        assert_eq!(windows.freeze_window_close(&target, &close), Err("MT_EDITOR_CLOSE_STALE"));
        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::Busy));
        assert_eq!(windows.reserve_open(&other, path.to_owned()), Err("MT_EDITOR_QUIT_FROZEN"));

        let mut commit = pin!(windows.transition_document(&target, ticket, DocumentTransition::Commit));
        assert_eq!(observe(commit.as_mut()).await, Poll::Pending);
        assert_eq!(windows.remove(&target), vec![request.clone()]);
        assert!(windows.remove(&target).is_empty());
        assert!(!commit.await);
        assert_eq!(windows.launch_target(Some(&target)), Some(other.clone()));
        let OpenAdmission::Deliver(retried) = windows.reserve_document_open(&other, path.to_owned(), Some(request)).unwrap()
        else { panic!("surviving window must receive the released claim"); };
        assert_ne!(retried, ticket);
        assert!(!windows.begin_adoption(&target, &ticket.wire()));
        assert!(windows.begin_adoption(&other, &retried.wire()));
        assert!(windows.commit_adoption(&other, &retried.wire()));
        assert_eq!(windows.adopted_owner(path), Some(other));
    }

    #[tokio::test]
    async fn failed_close_resumes_original_begin_before_expiry() {
        let (windows, target) = editor();
        let folder = tempfile::tempdir().unwrap();
        let path = &folder.path().canonicalize().unwrap().join("reserved-external.md");
        let (ticket, _) = external_claim(&windows, &target, path);
        let close = windows.begin_window_close(&target).unwrap();
        assert_eq!(windows.freeze_window_close(&target, &close), Ok(()));

        let mut begin = pin!(windows.transition_document(&target, ticket, DocumentTransition::Begin));
        let mut expiry = pin!(windows.open_delivery_expired(&target, path, ticket, Duration::ZERO));
        assert_eq!(observe(begin.as_mut()).await, Poll::Pending);
        assert_eq!(observe(expiry.as_mut()).await, Poll::Pending);
        assert_eq!(observe(expiry.as_mut()).await, Poll::Pending);
        assert!(windows.expire_open_claim(&target, path, ticket).is_err());

        windows.unfreeze_editor(&target);
        assert!(begin.await);
        assert!(windows.commit_adoption(&target, &ticket.wire()));
        assert!(!expiry.await);
        assert_eq!(windows.adopted_owner(path), Some(target.clone()));
    }

    #[tokio::test]
    async fn expiry_and_decline_wait_for_close_retirement() {
        let (windows, target) = editor();
        let folder = tempfile::tempdir().unwrap();
        let path = &folder.path().canonicalize().unwrap().join("held-decline.md");
        let (ticket, request) = external_claim(&windows, &target, path);
        assert!(windows.begin_adoption(&target, &ticket.wire()));
        let close = windows.begin_window_close(&target).unwrap();
        assert_eq!(windows.freeze_window_close(&target, &close), Ok(()));

        let mut decline = pin!(windows.transition_document(&target, ticket, DocumentTransition::Decline));
        let mut expiry = pin!(windows.open_delivery_expired(&target, path, ticket, Duration::ZERO));
        assert_eq!(observe(decline.as_mut()).await, Poll::Pending);
        assert_eq!(observe(expiry.as_mut()).await, Poll::Pending);
        assert!(windows.expire_open_claim(&target, path, ticket).is_err());
        assert_eq!(windows.remove(&target), vec![request]);
        assert!(!decline.await);
        assert!(!expiry.await);
    }

    #[test]
    fn individual_close_keeps_busy_guards_and_global_quit_still_refuses_unadopted_claims() {
        let (windows, target) = editor();
        let folder = tempfile::tempdir().unwrap();
        let path = &folder.path().canonicalize().unwrap().join("ordinary-open.md");
        let OpenAdmission::Deliver(ticket) = windows.reserve_open(&target, path.to_owned()).unwrap()
        else { panic!("fresh document must be delivered"); };
        let close = windows.begin_window_close(&target).unwrap();
        assert_eq!(windows.freeze_window_close(&target, &close), Err("MT_EDITOR_CLOSE_BUSY"));
        assert!(windows.cancel_delivery(&target, ticket));

        let mutation = windows.reserve_mutation(&target, &[path]).unwrap();
        let close = windows.begin_window_close(&target).unwrap();
        assert_eq!(windows.freeze_window_close(&target, &close), Err("MT_EDITOR_CLOSE_BUSY"));
        drop(mutation);

        let _ = external_claim(&windows, &target, path);
        assert!(!windows.freeze_quit_editor(&target));
        let close = windows.begin_window_close(&target).unwrap();
        assert_eq!(windows.freeze_window_close(&target, &close), Ok(()));
    }
}

#[cfg(test)]
mod close_quit {
    use super::*;

    #[test]
    fn close_confirmation_is_single_use_and_cannot_follow_a_replaced_editor() {
        let windows = EditorWindows::default();
        let a = windows.register_primary().unwrap();
        let b = windows.reserve_editor(None).unwrap();
        assert!(windows.begin_window_close(&a).is_none());
        windows.mark_ready(&a);
        windows.mark_ready(&b);
        let request = windows.begin_window_close(&a).unwrap();
        assert!(windows.begin_window_close(&a).is_none());
        assert!(!windows.settle_window_close(&b, &request));
        assert!(windows.settle_window_close(&a, &request));
        assert!(!windows.settle_window_close(&a, &request));
        let late = windows.begin_window_close(&a).unwrap();
        windows.remove(&a);
        assert!(!windows.settle_window_close(&a, &late));
        let replacement = windows.register_primary().unwrap();
        windows.mark_ready(&replacement);
        let next_request = windows.begin_window_close(&replacement).unwrap();
        assert!(!windows.settle_window_close(&a, &late));
        assert!(!windows.settle_window_close(&replacement, &late));
        assert!(windows.settle_window_close(&replacement, &next_request));
    }

    #[test]
    fn cancellation_revokes_an_expired_request_without_accepting_a_late_close() {
        let windows = EditorWindows::default();
        let origin = windows.register_primary().unwrap();
        let peer = windows.reserve_editor(None).unwrap();
        assert!(windows.mark_ready(&origin));
        assert!(windows.mark_ready(&peer));
        let request = windows.begin_window_close(&origin).unwrap();
        windows.lock().windows.get_mut(origin.label()).unwrap()
            .closing.as_mut().unwrap().expires = std::time::Instant::now();

        assert!(!windows.cancel_window_close(&peer, &request));
        assert!(windows.cancel_window_close(&origin, &request));
        assert!(!windows.settle_window_close(&origin, &request));
        let renewed = windows.begin_window_close(&origin).unwrap();
        assert!(windows.cancel_window_close(&origin, &request));
        assert!(windows.settle_window_close(&origin, &renewed));
        assert!(!windows.cancel_window_close(&origin, &renewed));
    }

    #[test]
    fn a_lost_cancel_reply_can_be_retried_after_a_newer_request_is_revoked() {
        let windows = EditorWindows::default();
        let origin = windows.register_primary().unwrap();
        let peer = windows.reserve_editor(None).unwrap();
        assert!(windows.mark_ready(&origin));
        assert!(windows.mark_ready(&peer));
        let first = windows.begin_window_close(&origin).unwrap();
        assert!(windows.cancel_window_close(&origin, &first));
        let second = windows.begin_window_close(&origin).unwrap();
        assert!(windows.cancel_window_close(&origin, &second));
        assert!(windows.cancel_window_close(&origin, &first));
        assert!(!windows.cancel_window_close(&peer, &first));
        assert!(!windows.settle_window_close(&origin, &first));
        assert!(!windows.settle_window_close(&origin, &second));
        windows.remove(&origin);
        let replacement = windows.register_primary().unwrap();
        assert!(windows.mark_ready(&replacement));
        assert!(!windows.cancel_window_close(&replacement, &first));
    }

    #[test]
    fn startup_close_waits_once_then_enters_the_existing_close_prompt() {
        tauri::async_runtime::block_on(async {
            let windows = EditorWindows::default();
            let primary = windows.register_primary().unwrap();
            assert_eq!(windows.request_window_close(&primary), Some(WindowCloseAction::WaitForStartup));
            assert_eq!(windows.request_window_close(&primary), None);
            let (ready, reported) = tokio::join!(
                windows.await_ready_with_limit(&primary, Duration::from_secs(1)),
                async { windows.mark_ready(&primary) },
            );
            assert!(ready && reported);
            assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::ClosePrompt(primary.clone())));
            let Some(WindowCloseAction::Prompt(request)) = windows.finish_startup_close(&primary) else {
                panic!("the deferred Close must enter native close approval");
            };
            assert_eq!(windows.finish_startup_close(&primary), None);
            assert!(windows.cancel_window_close(&primary, &request));
            assert_eq!(windows.quit_participants(), Ok(vec![primary]));
        });
    }

    #[test]
    fn startup_close_timeout_has_one_notice_and_cannot_reach_a_replacement() {
        tauri::async_runtime::block_on(async {
            let windows = EditorWindows::default();
            let primary = windows.register_primary().unwrap();
            assert_eq!(windows.request_window_close(&primary), Some(WindowCloseAction::WaitForStartup));
            assert!(!windows.await_ready_with_limit(&primary, Duration::ZERO).await);
            assert_eq!(windows.finish_startup_close(&primary), Some(WindowCloseAction::StartupTimedOut));
            assert!(windows.begin_startup_notice(&primary));
            assert!(!windows.begin_startup_notice(&primary));
            windows.finish_startup_notice(&primary);
            assert_eq!(windows.request_window_close(&primary), Some(WindowCloseAction::WaitForStartup));
            windows.remove(&primary);
            let replacement = windows.register_primary().unwrap();
            assert_eq!(windows.finish_startup_close(&primary), None);
            assert!(!windows.begin_startup_notice(&primary));
            assert!(windows.begin_startup_notice(&replacement));
            windows.finish_startup_notice(&primary);
            assert!(!windows.begin_startup_notice(&replacement));
            windows.finish_startup_notice(&replacement);
            assert!(windows.mark_ready(&replacement));
            assert!(!windows.begin_startup_notice(&replacement));
            assert!(matches!(windows.request_window_close(&replacement), Some(WindowCloseAction::Prompt(_))));
        });
    }

    #[test]
    fn startup_quit_waits_only_for_the_initial_editor_lifetime() {
        let windows = EditorWindows::default();
        assert_eq!(windows.booting_primary_for_quit(), None);
        let initial = windows.register_primary().unwrap();
        assert_eq!(windows.booting_primary_for_quit(), Some(initial.clone()));
        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::EditorStarting(initial.clone())));

        windows.mark_ready(&initial);
        assert_eq!(windows.booting_primary_for_quit(), None);
        assert_eq!(windows.quit_participants(), Ok(vec![initial.clone()]));

        let opening = windows.reserve_editor(None).unwrap();
        assert_eq!(windows.booting_primary_for_quit(), None);
        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::EditorStarting(opening.clone())));
        windows.remove(&opening);

        let close = windows.begin_window_close(&initial).unwrap();
        assert_eq!(windows.booting_primary_for_quit(), None);
        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::ClosePrompt(initial.clone())));
        assert!(windows.settle_window_close(&initial, &close));
    }

    #[test]
    fn quit_identifies_the_most_recent_active_close_when_another_editor_is_starting() {
        let windows = EditorWindows::default();
        let main = windows.register_primary().unwrap();
        let peer = windows.reserve_editor(None).unwrap();
        let starting = windows.reserve_editor(None).unwrap();
        windows.mark_ready(&main);
        windows.mark_ready(&peer);
        windows.record_focus(&peer);
        let main_close = windows.begin_window_close(&main).unwrap();
        let peer_close = windows.begin_window_close(&peer).unwrap();

        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::ClosePrompt(peer.clone())));
        assert!(windows.cancel_window_close(&peer, &peer_close));
        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::ClosePrompt(main.clone())));
        assert!(windows.cancel_window_close(&main, &main_close));
        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::EditorStarting(starting.clone())));
        windows.mark_ready(&starting);
        assert_eq!(windows.quit_participants(), Ok(vec![peer, starting, main]));
    }

    #[test]
    fn expired_close_requests_do_not_block_quit_or_authorize_destruction() {
        let windows = EditorWindows::default();
        let main = windows.register_primary().unwrap();
        let peer = windows.reserve_editor(None).unwrap();
        windows.mark_ready(&main);
        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::EditorStarting(peer.clone())));
        windows.mark_ready(&peer);

        let request = windows.begin_window_close(&main).unwrap();
        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::ClosePrompt(main.clone())));
        assert!(!windows.freeze_quit_editor(&main));
        windows.lock().windows.get_mut(main.label()).unwrap()
            .closing.as_mut().unwrap().expires = std::time::Instant::now();

        assert_eq!(windows.quit_participants().unwrap().len(), 2);
        assert!(!windows.settle_window_close(&main, "invalid-token"));
        assert!(!windows.settle_window_close(&main, &request));
        assert!(windows.freeze_quit_editor(&main));
        assert!(windows.begin_window_close(&main).is_none());
        assert!(windows.begin_window_close(&peer).is_some());
        assert!(windows.session_writer_identity(&main).is_none());
        assert!(windows.session_writer_identity(&peer).is_some());
        assert!(windows.reserve_editor(None).is_none());
        windows.unfreeze_editor(&main);
        assert!(windows.session_writer_identity(&main).is_some());
    }

    #[test]
    fn quit_refuses_a_new_editor_outside_its_snapshot_and_blocks_admission_after_sealing() {
        let windows = EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        windows.mark_ready(&primary);
        let before = windows.quit_participants().unwrap();

        let newcomer = windows.reserve_editor(None).unwrap();
        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::EditorStarting(newcomer.clone())));
        windows.mark_ready(&newcomer);
        assert!(windows.freeze_quit_editor(&primary));
        assert_eq!(
            windows.commit_quit(&before, |_| panic!("unexpected persistence")).unwrap_err(),
            "MT_EDITOR_QUIT_STALE"
        );
        windows.unfreeze_editor(&primary);

        let current = windows.quit_participants().unwrap();
        assert_eq!(current.len(), 2);
        for target in &current {
            assert!(windows.freeze_quit_editor(target));
        }
        windows.commit_quit(&current, |ids| {
            assert_eq!(ids.len(), 2);
            Ok(())
        }).unwrap();
        assert!(windows.reserve_editor(None).is_none());
        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::Busy));
        let directory = tempfile::tempdir().unwrap();
        assert_eq!(
            windows.reserve_open(&newcomer, directory.path().join("after-quit.md")),
            Err("MT_EDITOR_QUIT_FROZEN")
        );
    }

    #[test]
    fn quit_refuses_a_replaced_participant_and_seals_only_the_current_frozen_editors() {
        let windows = EditorWindows::default();
        let old = windows.register_primary().unwrap();
        let peer = windows.reserve_editor(None).unwrap();
        windows.mark_ready(&old);
        windows.mark_ready(&peer);
        let stale_order = windows.quit_participants().unwrap();
        windows.remove(&old);
        let primary = windows.register_primary().unwrap();
        windows.mark_ready(&primary);
        windows.record_focus(&peer);
        let current_order = windows.quit_participants().unwrap();
        assert_eq!(current_order, [peer.clone(), primary.clone()]);

        assert!(!windows.freeze_quit_editor(&old));
        assert!(windows.freeze_quit_editor(&peer));
        assert_eq!(
            windows.commit_quit(&current_order, |_| panic!("unprepared participant")).unwrap_err(),
            "MT_EDITOR_QUIT_STALE"
        );
        assert!(windows.freeze_quit_editor(&primary));
        assert_eq!(
            windows.commit_quit(&stale_order, |_| panic!("stale participant")).unwrap_err(),
            "MT_EDITOR_QUIT_STALE"
        );
        assert_eq!(windows.quit_participants(), Err(QuitAdmissionBlock::Busy));

        let peer_id = windows.session_identity(&peer).unwrap().0;
        let primary_id = windows.session_identity(&primary).unwrap().0;
        windows.commit_quit(&current_order, |identities| {
            assert_eq!(identities, [(peer_id, 2), (primary_id, 1)]);
            Ok(())
        }).unwrap();

        assert!(!windows.freeze_quit_editor(&peer));
        assert!(windows.begin_window_close(&primary).is_none());
        assert!(windows.session_writer_identity(&peer).is_none());
        assert_eq!(
            windows.commit_quit(&current_order, |_| panic!("Quit already sealed")).unwrap_err(),
            "MT_EDITOR_QUIT_STALE"
        );
    }
}

#[cfg(test)]
mod registry {
    use super::*;

    #[test]
    fn private_event_preserves_json_payload_as_data() {
        let detail = serde_json::json!({
            "markdown": "quoted \"text\"\nC:\\Notes\u{2028}界",
            "__proto__": { "title": "A document key" },
            "empty": null
        });
        let script = editor_event_script("tauri://localhost", "mt::open-new-tab", &detail).unwrap();
        let encoded = script
            .strip_prefix(concat!(
                "if (window.location.protocol + '//' + window.location.host === \"tauri://localhost\") { ",
                "window.dispatchEvent(new CustomEvent(\"mark:native:mt::open-new-tab\", { detail: JSON.parse("
            ))
            .and_then(|body| body.strip_suffix(") })); }"))
            .expect("dispatch uses a window-local event with a JSON data argument");
        let json: String = serde_json::from_str(encoded).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&json).unwrap(), detail);
    }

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
            let state = windows.lock();
            let entries = &state.windows;
            assert_ne!(entries["main"].session_id, entries[EXTRA].session_id);
        }
        assert!(windows.register_primary().is_none());
        assert!(windows.ready_target(EXTRA).is_none());
        assert!(windows.mark_ready(&extra));
        assert_eq!(windows.ready_target(EXTRA), Some(extra));
        assert!(windows.ready_target("main").is_none());
        assert!(*windows.lock().windows[EXTRA].ready.borrow());
        assert!(!*windows.lock().windows["main"].ready.borrow());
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
        assert!(!*windows.lock().windows[EXTRA].ready.borrow());
        windows.remove(&failed);
        assert!(!windows.mark_ready(&failed));
        assert!(windows.ready_target(EXTRA).is_none());
        assert!(windows.target(EXTRA).is_none());
        assert_eq!(windows.target("main"), Some(main));
    }

    // C-SETTINGS-ONLY-NEW-WINDOW: with only the Settings window open
    // the registry is empty; File > New Window must still admit a fresh editor.
    #[test]
    fn settings_only_state_admits_a_new_editor_window() {
        let windows = EditorWindows::default();
        assert!(windows.attention_target().is_none());
        assert!(windows.ready_target("settings").is_none());
        assert!(windows.register("settings", None).is_none());

        let created = windows.reserve_editor(None).expect("an empty registry admits an editor");
        assert!(created.label().starts_with("editor-"));
        assert!(windows.target(created.label()).is_some());
        assert!(windows.mark_ready(&created));
        assert_eq!(windows.attention_target(), Some(created.clone()));
        assert_eq!(windows.ready_target(created.label()), Some(created));
    }

    // The last editor closing leaves the same empty registry behind.
    #[test]
    fn closing_the_last_editor_leaves_a_registry_that_admits_a_new_one() {
        let windows = EditorWindows::default();
        let only = windows.register_primary().unwrap();
        windows.mark_ready(&only);
        windows.remove(&only);
        assert!(windows.attention_target().is_none());
        let next = windows.reserve_editor(None).expect("a new editor after the last close");
        assert_ne!(next, only);
        assert!(windows.mark_ready(&next));
        assert_eq!(windows.attention_target(), Some(next));
    }

    #[test]
    fn teardown_then_destroy_queues_destruction_only_after_the_teardown_settles() {
        let order = std::sync::Arc::new(Mutex::new(Vec::new()));
        let (teardown_log, schedule_log, destroy_log) = (order.clone(), order.clone(), order.clone());
        let held = std::sync::Arc::new(Mutex::new(None));
        let held_in = held.clone();
        let queued = std::sync::Arc::new(Mutex::new(None));
        let queued_in = queued.clone();
        teardown_then_destroy(
            move |settled| {
                teardown_log.lock().unwrap().push("teardown");
                *held_in.lock().unwrap() = Some(settled);
            },
            move |destroy| {
                schedule_log.lock().unwrap().push("schedule");
                *queued_in.lock().unwrap() = Some(destroy);
            },
            Box::new(move || destroy_log.lock().unwrap().push("destroy")),
        );
        assert_eq!(*order.lock().unwrap(), vec!["teardown"]);
        held.lock().unwrap().take().expect("teardown holds the continuation")();
        assert_eq!(*order.lock().unwrap(), vec!["teardown", "schedule"]);
        queued.lock().unwrap().take().expect("destruction is queued")();
        assert_eq!(*order.lock().unwrap(), vec!["teardown", "schedule", "destroy"]);
    }

    #[test]
    fn readiness_budget_allows_emulated_x64_boot_without_changing_the_default() {
        assert_eq!(editor_ready_timeout(false), Duration::from_secs(8));
        assert_eq!(editor_ready_timeout(true), Duration::from_secs(150));
    }

    #[test]
    fn readiness_can_time_out_without_authorizing_an_unready_window() {
        tauri::async_runtime::block_on(async {
            let windows = EditorWindows::default();
            let editor = windows.reserve_editor(None).unwrap();
            assert!(!windows.await_ready_with_limit(&editor, Duration::ZERO).await);
            assert!(windows.ready_target(editor.label()).is_none());
            assert!(windows.mark_ready(&editor));
            assert!(windows.await_ready_with_limit(&editor, Duration::ZERO).await);
        });
    }

    #[test]
    fn readiness_wait_does_not_follow_a_recreated_window_with_the_same_label() {
        tauri::async_runtime::block_on(async {
            let windows = EditorWindows::default();
            let retired = windows.register_primary_session(Some(17)).unwrap();
            assert!(windows.reserve_editor(Some(17)).is_none());

            let (ready, replacement) = tokio::join!(
                biased;
                windows.await_ready(&retired),
                async {
                    windows.remove(&retired);
                    let replacement = windows.register_primary_session(Some(17)).unwrap();
                    assert!(windows.mark_ready(&replacement));
                    replacement
                }
            );

            assert!(!ready);
            assert!(!windows.await_ready(&retired).await);
            assert!(windows.await_ready(&replacement).await);
            assert_eq!(windows.target_for_session(17), Some(replacement));
        });
    }

    #[test]
    fn a_reused_label_and_session_do_not_accept_stale_readiness_or_cleanup() {
        let windows = EditorWindows::default();
        let stale = windows.register(EXTRA, Some(17)).unwrap();
        windows.remove(&stale);
        let current = windows.register(EXTRA, Some(17)).unwrap();
        assert_ne!(stale.lifetime, current.lifetime);
        assert_eq!(windows.lock().windows[EXTRA].session_id, 17);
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
    fn primary_relative_workspace_stays_in_its_sandbox_and_secondary_requires_an_absolute_grant() {
        use crate::m013b::error::MT_FS_PATH_DENIED;
        use crate::m013b::state::{GrantKind, SecurityCtx};

        let windows = EditorWindows::default();
        let primary = windows.register_primary().unwrap();
        let peer = windows.reserve_editor(None).unwrap();
        let fixture = tempfile::tempdir().unwrap();
        let workspace = fixture.path().join("workspace");
        std::fs::create_dir(&workspace).unwrap();
        let canonical = std::fs::canonicalize(&workspace).unwrap();
        let scopes = SecurityCtx::default();
        scopes.set_sandbox(fixture.path().to_path_buf());
        scopes.register_editor(&primary);
        scopes.register_editor(&peer);

        let access = scopes
            .workspace_access(&primary, "workspace", false, "search")
            .unwrap();
        assert_eq!(access.path, canonical);
        assert!(access.permits_event(&canonical.join("owned.md")));
        assert!(!access.permits_event(&canonical.with_file_name("elsewhere.md")));

        assert_eq!(
            scopes.grant(&peer, Path::new("workspace"), GrantKind::Tree, None)
                .err().unwrap().code,
            MT_FS_PATH_DENIED
        );
        assert_eq!(
            scopes.authorize(&peer, Path::new("workspace/owned.md"), "read")
                .err().unwrap().code,
            MT_FS_PATH_DENIED
        );
        assert_eq!(scopes.grant(&peer, &workspace, GrantKind::Tree, None).unwrap(), canonical);
        assert_eq!(scopes.grant(&peer, &workspace, GrantKind::Tree, None).unwrap(), canonical);
        assert_eq!(
            scopes.workspace_access(&peer, "workspace", false, "search")
                .err().unwrap().code,
            MT_FS_PATH_DENIED
        );
        let peer_access = scopes
            .workspace_access(&peer, workspace.to_str().unwrap(), false, "search")
            .unwrap();
        assert!(peer_access.permits_event(&canonical.join("owned.md")));
        assert!(!peer_access.permits_event(&canonical.with_file_name("elsewhere.md")));
    }

    #[test]
    fn a_new_walk_replaces_the_previous_lease_without_leaking_it_after_retirement() {
        use crate::m013b::state::SecurityCtx;

        let windows = EditorWindows::default();
        let owner = windows.reserve_editor(None).unwrap();
        let fixture = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(fixture.path()).unwrap();
        let scopes = SecurityCtx::default();
        scopes.register_editor(&owner);

        let previous = scopes.begin_walk(&owner, &root).unwrap();
        let replacement = scopes.begin_walk(&owner, &root).unwrap();
        assert!(!previous.load(Ordering::Acquire));
        assert!(replacement.load(Ordering::Acquire));

        scopes.finish_walk(&owner, &root, &previous);
        scopes.stop_walk(&owner, &root.join("no-active-walk"));
        assert!(replacement.load(Ordering::Acquire));
        scopes.remove_editor(&owner);
        assert!(!replacement.load(Ordering::Acquire));

        scopes.remove_editor(&owner);
        scopes.finish_walk(&owner, &root, &replacement);
        scopes.stop_walk(&owner, &root);
        assert!(scopes.begin_walk(&owner, &root).is_none());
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
        let other_search = search.insert(&a, "other-search").unwrap();
        assert!(search.insert(&a, "same-search").is_none());
        search.cancel(&a, "same-search");
        assert!(at.load(Ordering::SeqCst));
        assert!(!bt.load(Ordering::SeqCst));

        search.remove(&a, "same-search");
        assert!(!other_search.load(Ordering::SeqCst));
        assert!(search.insert(&a, "other-search").is_none());
        let new_a = search.insert(&a, "same-search").unwrap();
        assert!(!new_a.load(Ordering::SeqCst));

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

#[cfg(test)]
mod open_ownership {
    use super::*;

    #[test]
    fn unconfirmed_open_timeout_releases_the_path_for_save_and_retry() {
        tauri::async_runtime::block_on(async {
            let editors = EditorWindows::default();
            let owner = editors.register_primary().unwrap();
            let peer = editors.reserve_editor(None).unwrap();
            let folder = tempfile::tempdir().unwrap();
            for (filename, began) in [("reserved.md", false), ("attaching.md", true)] {
                let path = folder.path().join(filename);
                let OpenAdmission::Deliver(ticket) = editors.reserve_open(&owner, path.clone()).unwrap() else {
                    panic!("expected an open ticket");
                };
                if began {
                    assert!(editors.begin_adoption(&owner, &ticket.wire()));
                }
                assert_eq!(editors.reserve_open(&peer, path.clone()), Ok(OpenAdmission::Pending(owner.clone())));
                assert!(editors.reserve_save_target(&peer, None, &path).is_err());
                assert!(editors.open_delivery_expired(&owner, &path, ticket, Duration::ZERO).await);
                assert!(editors.reserve_save_target(&peer, None, &path).is_ok());
                let OpenAdmission::Deliver(retry) = editors.reserve_open(&peer, path.clone()).unwrap() else {
                    panic!("the old ticket still owns the path after elapsed delivery");
                };
                assert!(!editors.begin_adoption(&owner, &ticket.wire()));
                assert!(!editors.commit_adoption(&owner, &ticket.wire()));
                assert!(editors.begin_adoption(&peer, &retry.wire()));
                assert!(editors.commit_adoption(&peer, &retry.wire()));
                assert!(!editors.open_delivery_expired(&owner, &path, ticket, Duration::ZERO).await);
                assert!(!editors.open_delivery_expired(&peer, &path, retry, Duration::ZERO).await);
                assert_eq!(editors.adopted_owner(&path), Some(peer.clone()));
            }
        });
    }

    #[test]
    fn observed_adoption_resolves_only_for_the_exact_live_claim() {
        tauri::async_runtime::block_on(async {
            let editors = EditorWindows::default();
            let a = editors.register_primary().unwrap();
            let b = editors.reserve_editor(None).unwrap();
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("observed.md");
            let OpenAdmission::Deliver(ticket) = editors.reserve_open(&a, path.clone()).unwrap() else {
                panic!("expected an open ticket");
            };
            assert!(!editors.await_document_adoption(&b, &path, ticket).await);
            assert!(editors.begin_adoption(&a, &ticket.wire()));
            let (adopted, committed) = tokio::join!(
                editors.await_document_adoption(&a, &path, ticket),
                async { editors.commit_adoption(&a, &ticket.wire()) }
            );
            assert!(committed && adopted);
            assert!(editors.release_document(&a, &ticket.wire()));

            let OpenAdmission::Deliver(ticket) = editors.reserve_open(&b, path.clone()).unwrap() else {
                panic!("expected a replacement ticket");
            };
            assert!(editors.begin_adoption(&b, &ticket.wire()));
            let (adopted, declined) = tokio::join!(
                editors.await_document_adoption(&b, &path, ticket),
                async { editors.decline_adoption(&b, &ticket.wire()) }
            );
            assert!(declined && !adopted);
        });
    }

    #[test]
    fn an_adoption_acknowledgement_cannot_outlive_its_document_claim() {
        tauri::async_runtime::block_on(async {
            let editors = EditorWindows::default();
            let first = editors.register_primary().unwrap();
            let second = editors.reserve_editor(None).unwrap();
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("handoff.md");
            let OpenAdmission::Deliver(retired) = editors.reserve_open(&first, path.clone()).unwrap() else {
                panic!("expected the first reservation");
            };
            assert!(editors.begin_adoption(&first, &retired.wire()));

            let (observed, replacement) = tokio::join!(
                biased;
                editors.await_document_adoption(&first, &path, retired),
                async {
                    assert!(editors.commit_adoption(&first, &retired.wire()));
                    assert!(editors.release_document(&first, &retired.wire()));
                    let OpenAdmission::Deliver(replacement) = editors.reserve_open(&second, path.clone()).unwrap() else {
                        panic!("expected a ticket for the second editor");
                    };
                    assert!(editors.begin_adoption(&second, &replacement.wire()));
                    assert!(editors.commit_adoption(&second, &replacement.wire()));
                    replacement
                },
            );

            assert!(!observed);
            assert!(editors.await_document_adoption(&second, &path, replacement).await);
            assert_eq!(editors.adopted_owner(&path), Some(second));
        });
    }

    #[test]
    fn an_open_only_becomes_owned_after_matching_adoption() {
        let editors = EditorWindows::default();
        let a = editors.register_primary().unwrap();
        let b = editors.reserve_editor(None).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("same.md");
        let OpenAdmission::Deliver(ticket) = editors.reserve_open(&a, path.clone()).unwrap() else {
            panic!("first caller should reserve the file");
        };
        assert_eq!(
            editors.reserve_open(&b, path.clone()),
            Ok(OpenAdmission::Pending(a.clone()))
        );
        assert!(!editors.begin_adoption(&b, &ticket.wire()));
        assert!(!editors.commit_adoption(&a, &ticket.wire()));
        assert!(editors.begin_adoption(&a, &ticket.wire()));
        assert!(!editors.begin_adoption(&a, &ticket.wire()));
        assert!(!editors.cancel_delivery(&a, ticket));
        assert!(editors.commit_adoption(&a, &ticket.wire()));
        assert_eq!(
            editors.reserve_open(&b, path.clone()),
            Ok(OpenAdmission::Focus(a.clone()))
        );
        assert!(!editors.release_document(&b, &ticket.wire()));
        assert!(editors.release_document(&a, &ticket.wire()));
        assert!(matches!(
            editors.reserve_open(&b, path),
            Ok(OpenAdmission::Deliver(_))
        ));
    }

    #[test]
    fn closing_an_editor_releases_reservations_and_rejects_late_acknowledgements() {
        let editors = EditorWindows::default();
        let main = editors.register_primary().unwrap();
        let label = "editor-00000000000000000000000000000014";
        let old = editors.register(label, None).unwrap();
        let path = tempfile::tempdir().unwrap().path().join("pending.md");
        let OpenAdmission::Deliver(first) = editors.reserve_open(&old, path.clone()).unwrap()
        else {
            panic!("expected reservation");
        };
        assert!(editors.begin_adoption(&old, &first.wire()));
        editors.remove(&old);
        let restored = editors.register(label, None).unwrap();
        let OpenAdmission::Deliver(second) = editors.reserve_open(&restored, path.clone()).unwrap()
        else {
            panic!("expected a fresh reservation");
        };
        assert!(!editors.commit_adoption(&old, &first.wire()));
        assert!(!editors.begin_adoption(&restored, &first.wire()));
        assert!(editors.cancel_delivery(&restored, second));
        assert!(matches!(
            editors.reserve_open(&main, path),
            Ok(OpenAdmission::Deliver(_))
        ));
    }

    #[test]
    fn rejects_save_reservations_for_a_different_path_or_a_retired_window() {
        let editors = EditorWindows::default();
        let primary = editors.register_primary().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let intended = directory.path().join("intended.md");
        let unrelated = directory.path().join("unrelated.md");

        let write = editors.reserve_save_target(&primary, None, &intended).unwrap();
        assert_eq!(
            write.prepare_saved_document(&primary, &unrelated, None),
            Err("MT_DOCUMENT_INVALID_PATH")
        );
        assert_eq!(editors.adopted_owner(&unrelated), None);
        editors.remove(&primary);
        assert_eq!(
            write.prepare_saved_document(&primary, &intended, None),
            Err("MT_EDITOR_UNAVAILABLE")
        );
        drop(write);

        let replacement = editors.register_primary().unwrap();
        let actual = editors.reserve_save_target(&replacement, None, &intended).unwrap();
        let ticket = actual.prepare_saved_document(&replacement, &intended, None).unwrap().unwrap();
        assert!(editors.commit_adoption(&replacement, &ticket.wire()));
        assert_eq!(editors.adopted_owner(&intended), Some(replacement));
    }

    #[test]
    fn save_requires_an_adopted_source_and_keeps_the_ticket_when_overwriting_it() {
        let editors = EditorWindows::default();
        let owner = editors.register_primary().unwrap();
        let peer = editors.reserve_editor(None).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("source.md");
        let destination = directory.path().join("destination.md");
        let OpenAdmission::Deliver(ticket) = editors.reserve_open(&owner, source.clone()).unwrap() else {
            panic!("expected the original document reservation");
        };

        assert!(editors.begin_adoption(&owner, &ticket.wire()));
        assert_eq!(
            editors.save_source_claim(&owner, Some(&source), Some(&ticket.wire())),
            Err("MT_DOCUMENT_INVALID_OWNER")
        );
        let pending_write = editors.reserve_save_target(&owner, None, &destination).unwrap();
        assert_eq!(
            pending_write.prepare_saved_document(&owner, &destination, Some(ticket)),
            Err("MT_DOCUMENT_INVALID_OWNER")
        );
        assert_eq!(editors.document_ticket(&owner, &destination), None);
        drop(pending_write);
        assert!(editors.commit_adoption(&owner, &ticket.wire()));
        assert_eq!(
            editors.save_source_claim(&owner, Some(&source), Some(&ticket.wire())),
            Ok(Some(ticket))
        );

        let foreign_write = editors.reserve_save_target(&peer, None, &destination).unwrap();
        assert_eq!(
            foreign_write.prepare_saved_document(&peer, &destination, Some(ticket)),
            Err("MT_DOCUMENT_INVALID_OWNER")
        );
        assert_eq!(editors.document_ticket(&peer, &destination), None);
        drop(foreign_write);

        let overwrite = editors.reserve_save_target(&owner, Some(&source), &source).unwrap();
        assert_eq!(overwrite.prepare_saved_document(&owner, &source, Some(ticket)), Ok(None));
        assert_eq!(editors.document_ticket(&owner, &source), Some(ticket));
        assert_eq!(editors.adopted_owner(&source), Some(owner));
        assert_eq!(editors.adopted_owner(&destination), None);
    }

    #[test]
    fn path_reservations_reject_relative_paths_before_leasing_and_respect_quit_freeze() {
        let editors = EditorWindows::default();
        let owner = editors.register_primary().unwrap();
        let peer = editors.reserve_editor(None).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let target = directory.path().join("destination.md");

        assert!(matches!(
            editors.reserve_save_target(&owner, None, Path::new("relative.md")),
            Err("MT_DOCUMENT_INVALID_PATH")
        ));
        assert!(editors.freeze_quit_editor(&owner));
        assert!(matches!(
            editors.reserve_save_target(&owner, None, &target),
            Err("MT_EDITOR_QUIT_FROZEN")
        ));
        drop(editors.reserve_save_target(&peer, None, &target).unwrap());
        editors.unfreeze_editor(&owner);
        let reserved = editors.reserve_save_target(&owner, None, &target).unwrap();
        let ticket = reserved.prepare_saved_document(&owner, &target, None).unwrap().unwrap();
        assert!(editors.commit_adoption(&owner, &ticket.wire()));
        assert_eq!(editors.adopted_owner(&target), Some(owner));
    }

    #[test]
    fn delayed_save_as_approval_releases_the_destination_if_its_source_closed() {
        let editors = EditorWindows::default();
        let owner = editors.register_primary().unwrap();
        let peer = editors.reserve_editor(None).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("source.md");
        let destination = folder.path().join("saved-as.md");
        let OpenAdmission::Deliver(source_ticket) = editors.reserve_open(&owner, source.clone()).unwrap() else {
            panic!("expected the original document reservation");
        };
        assert!(editors.begin_adoption(&owner, &source_ticket.wire()));
        assert!(editors.commit_adoption(&owner, &source_ticket.wire()));
        assert_eq!(
            editors.save_source_claim(&owner, Some(&source), Some(&source_ticket.wire())),
            Ok(Some(source_ticket))
        );
        assert_eq!(
            editors.save_source_claim(&owner, Some(&source), Some("malformed")),
            Err("MT_DOCUMENT_INVALID_OWNER")
        );
        assert_eq!(
            editors.save_source_claim(&peer, Some(&source), Some(&source_ticket.wire())),
            Err("MT_DOCUMENT_INVALID_OWNER")
        );

        let save = editors.reserve_save_target(&owner, Some(&source), &destination).unwrap();
        let next = save.prepare_saved_document(&owner, &destination, Some(source_ticket)).unwrap().unwrap();
        drop(save);
        assert_eq!(editors.reserve_open(&peer, destination.clone()), Ok(OpenAdmission::Pending(owner.clone())));
        assert!(editors.release_document(&owner, &source_ticket.wire()));
        assert!(!editors.commit_adoption(&owner, &next.wire()));
        assert!(editors.adopted_owner(&destination).is_none());
        assert!(matches!(editors.reserve_open(&peer, destination), Ok(OpenAdmission::Deliver(_))));
    }

    #[test]
    fn quit_freeze_waits_for_open_and_write_then_keeps_the_owned_document_in_place() {
        let editors = EditorWindows::default();
        let owner = editors.register_primary().unwrap();
        let peer = editors.reserve_editor(None).unwrap();
        editors.mark_ready(&owner);
        editors.mark_ready(&peer);
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("frozen.md");

        let mutation = editors.reserve_mutation(&owner, &[&path]).unwrap();
        assert!(!editors.freeze_quit_editor(&owner));
        drop(mutation);
        let OpenAdmission::Deliver(ticket) = editors.reserve_open(&owner, path.clone()).unwrap() else {
            panic!("expected the document reservation");
        };
        assert!(editors.begin_adoption(&owner, &ticket.wire()));
        assert!(!editors.freeze_quit_editor(&owner));
        assert!(editors.commit_adoption(&owner, &ticket.wire()));

        assert!(editors.freeze_quit_editor(&owner));
        assert!(!editors.release_document(&owner, &ticket.wire()));
        assert!(!editors.begin_save_picker(&owner, "draft", "quit-in-progress"));
        assert_eq!(editors.reserve_open(&peer, path.clone()), Err("MT_EDITOR_QUIT_FROZEN"));
        assert_eq!(editors.adopted_owner(&path), Some(owner.clone()));

        editors.unfreeze_editor(&owner);
        assert_eq!(editors.reserve_open(&peer, path), Ok(OpenAdmission::Focus(owner.clone())));
        assert!(editors.begin_save_picker(&owner, "draft", "after-quit-cancelled"));
    }

    #[test]
    fn save_picker_results_belong_to_the_newest_request_in_their_editor() {
        let editors = EditorWindows::default();
        let first = editors.register_primary().unwrap();
        let second = editors.reserve_editor(None).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let older_path = directory.path().join("older.md");
        let first_path = directory.path().join("first.md");
        let second_path = directory.path().join("second.md");

        assert!(editors.begin_save_picker(&first, "shared-tab", "old-request"));
        assert!(editors.begin_save_picker(&first, "shared-tab", "shared-request"));
        assert!(editors.begin_save_picker(&second, "shared-tab", "shared-request"));
        assert!(!editors.settle_save_picker(&first, "shared-tab", "old-request", Some(older_path)));
        assert!(editors.settle_save_picker(&first, "shared-tab", "shared-request", Some(first_path.clone())));
        assert!(!editors.settle_save_picker(&first, "shared-tab", "shared-request", Some(second_path.clone())));
        assert!(editors.settle_save_picker(&second, "shared-tab", "shared-request", None));
        assert!(editors.consume_save_target(&second, "shared-tab", "shared-request", &first_path).is_none());
        assert!(editors.consume_save_target(&first, "shared-tab", "shared-request", &second_path).is_none());
        assert!(editors.consume_save_target(&first, "shared-tab", "old-request", &first_path).is_none());
        assert_eq!(editors.consume_save_target(&first, "shared-tab", "shared-request", &first_path), Some(true));
        assert!(editors.consume_save_target(&first, "shared-tab", "shared-request", &first_path).is_none());

        assert!(editors.begin_save_picker(&first, "shared-tab", "retiring"));
        assert!(editors.begin_save_picker(&second, "shared-tab", "retiring"));
        editors.remove(&first);
        assert!(!editors.begin_save_picker(&first, "shared-tab", "retiring"));
        assert!(!editors.settle_save_picker(&first, "shared-tab", "retiring", Some(first_path)));
        assert!(editors.settle_save_picker(&second, "shared-tab", "retiring", Some(second_path.clone())));
        assert_eq!(editors.consume_save_target(&second, "shared-tab", "retiring", &second_path), Some(true));
    }

    #[test]
    fn invalid_open_arguments_leave_a_live_editors_claim_untouched() {
        let editors = EditorWindows::default();
        let owner = editors.register_primary().unwrap();
        let retired = editors.reserve_editor(None).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("document.md");
        let OpenAdmission::Deliver(ticket) = editors.reserve_open(&owner, path.clone()).unwrap() else {
            panic!("expected owner reservation");
        };

        editors.remove(&retired);
        assert_eq!(editors.reserve_open(&retired, path.clone()), Err("MT_EDITOR_UNAVAILABLE"));
        assert_eq!(editors.reserve_open(&owner, PathBuf::from("relative.md")), Err("MT_DOCUMENT_INVALID_PATH"));
        assert!(!editors.begin_adoption(&owner, "not-hex"));
        assert!(editors.begin_adoption(&owner, &ticket.wire()));
        assert!(!editors.commit_adoption(&owner, "not-hex"));
        assert!(editors.commit_adoption(&owner, &ticket.wire()));

        let peer = editors.reserve_editor(None).unwrap();
        assert_eq!(editors.reserve_open(&peer, path.clone()), Ok(OpenAdmission::Focus(owner.clone())));
        assert_eq!(editors.adopted_owner(&path), Some(owner));
    }

    #[test]
    fn moving_a_closed_file_unblocks_the_destination_without_creating_an_owner() {
        let editors = EditorWindows::default();
        let first = editors.register_primary().unwrap();
        let peer = editors.reserve_editor(None).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("closed.md");
        let destination = directory.path().join("renamed.md");
        let bytes = b"# Closed document\n";
        std::fs::write(&source, bytes).unwrap();

        let move_claim = editors.reserve_move(&first, &source, &destination).unwrap();
        assert_eq!(editors.reserve_open(&peer, destination.clone()), Err("MT_DOCUMENT_PATH_BUSY"));
        std::fs::rename(&source, &destination).unwrap();
        move_claim.commit_move();

        assert!(!source.exists());
        assert_eq!(std::fs::read(&destination).unwrap(), bytes);
        assert_eq!(editors.adopted_owner(&destination), None);
        assert!(matches!(editors.reserve_open(&peer, destination), Ok(OpenAdmission::Deliver(_))));
    }

    #[test]
    fn moving_to_the_same_path_preserves_the_open_document_owner() {
        let editors = EditorWindows::default();
        let owner = editors.register_primary().unwrap();
        let peer = editors.reserve_editor(None).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("document.md");
        let bytes = b"# Still open\n";
        std::fs::write(&path, bytes).unwrap();
        let OpenAdmission::Deliver(ticket) = editors.reserve_open(&owner, path.clone()).unwrap() else {
            panic!("the owner should receive the first open delivery");
        };
        assert!(editors.begin_adoption(&owner, &ticket.wire()));
        assert!(editors.commit_adoption(&owner, &ticket.wire()));

        editors.reserve_move(&owner, &path, &path).unwrap().commit_move();

        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(editors.document_ticket(&owner, &path), Some(ticket));
        assert_eq!(editors.reserve_open(&peer, path), Ok(OpenAdmission::Focus(owner)));
    }

    #[test]
    fn move_reservation_rejects_a_retired_editor_and_a_folders_own_descendant() {
        let editors = EditorWindows::default();
        let active = editors.register_primary().unwrap();
        let retired = editors.reserve_editor(None).unwrap();
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("workspace");
        let descendant = source.join("nested");
        let destination = directory.path().join("renamed");

        editors.remove(&retired);
        assert!(matches!(editors.reserve_move(&retired, &source, &destination), Err("MT_EDITOR_UNAVAILABLE")));
        assert!(matches!(editors.reserve_move(&active, &source, &descendant), Err("MT_DOCUMENT_INVALID_PATH")));
        assert!(editors.reserve_move(&active, &source, &destination).is_ok());
    }

    #[test]
    fn a_path_mutation_excludes_competing_opens_and_refuses_ownership_of_children() {
        let editors = EditorWindows::default();
        let a = editors.register_primary().unwrap();
        let b = editors.reserve_editor(None).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let original = folder.path().join("parent");
        let child = original.join("report.md");
        let destination = folder.path().join("moved");
        let OpenAdmission::Deliver(ticket) = editors.reserve_open(&a, child.clone()).unwrap()
        else {
            panic!("expected reservation");
        };
        assert!(matches!(
            editors.reserve_mutation(&a, &[&original]),
            Err("MT_DOCUMENT_PATH_OWNED")
        ));
        assert!(editors.begin_adoption(&a, &ticket.wire()));
        assert!(editors.commit_adoption(&a, &ticket.wire()));

        assert!(matches!(
            editors.reserve_mutation(&b, &[&original, &destination]),
            Err("MT_DOCUMENT_PATH_OWNED")
        ));
        let mutation = editors
            .reserve_mutation(&a, &[&original, &destination])
            .unwrap();
        assert!(matches!(
            editors.reserve_mutation(&a, &[&destination]),
            Err("MT_DOCUMENT_PATH_BUSY")
        ));
        assert_eq!(
            editors.reserve_open(&b, destination.join("report.md")),
            Err("MT_DOCUMENT_PATH_BUSY")
        );
        drop(mutation);
        assert!(matches!(
            editors.reserve_open(&b, destination.join("report.md")),
            Ok(OpenAdmission::Deliver(_))
        ));
    }
}
