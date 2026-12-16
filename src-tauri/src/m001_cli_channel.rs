// FILE: src-tauri/src/m001_cli_channel.rs
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: M-001 app side of `mark cli`: the owner-only control channel (Unix
//            domain socket, Windows named pipe), its descriptor file, the request
//            dispatcher, window resolution and the typed bridge that asks the
//            addressed editor window's renderer for document truth.
//   SCOPE:   Listener lifecycle, per-connection framing with bounded sizes and
//            deadlines, protocol negotiation, window targeting, correlation of
//            renderer replies by request id. Keeps no document state: open
//            documents, cursor and selection live only in the renderer. The
//            listener is compiled out of the store edition (no socket is opened);
//            only the reply command stays registered there as an inert refusal.
//   DEPENDS: m020_cli_proto (envelope, codes, frames), m020_cli_endpoint
//            (descriptor, address), m001_editor_windows (window registry),
//            tokio (net, sync, time, io-util), tauri.
//   LINKS:   .grace/changes/active/C-AGENT-CLI/spec.xml R-5..R-14;
//            .grace/graph runtime M-001; .grace/verification runtime V-M-001.
//   ROLE:    RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   Host - the seams the dispatcher needs from the running app
//   handle - dispatch one request frame to an Envelope
//   CliBridge - request-id correlation of renderer replies (managed state)
//   mt_cli_reply - the one renderer-to-native reply command
//   start - bind the channel, publish the descriptor, accept connections
//   shutdown - remove the descriptor and socket
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-12-16 C-AGENT-CLI T-020/T-030: initial channel, bridge and dispatcher.
// END_CHANGE_SUMMARY

use crate::m020_cli_proto::{
    negotiate, Envelope, ErrorCode, Request, PROTOCOL_MAX, PROTOCOL_MIN,
};
#[cfg(not(feature = "app-store"))]
use crate::m020_cli_proto::{MAX_REQUEST_FRAME, MAX_RESPONSE_FRAME};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Upper bound for one renderer round trip. The overall request deadline still
/// applies; a renderer that does not answer inside this window yields exit 9.
const RENDERER_ROUNDTRIP: Duration = Duration::from_secs(5);
/// A connection that sends nothing for this long is closed.
const IDLE_CONNECTION: Duration = Duration::from_secs(30);
/// The app answers this much before the client's own deadline expires.
const DEADLINE_MARGIN: Duration = Duration::from_millis(250);
/// Readiness poll step while a window is still booting.
const READY_POLL: Duration = Duration::from_millis(100);
const MIN_REQUEST_TIMEOUT_MS: u64 = 500;
const MAX_REQUEST_TIMEOUT_MS: u64 = 120_000;
#[cfg(not(feature = "app-store"))]
const MAX_CONNECTIONS: usize = 16;

pub(crate) type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

// START_BLOCK_HOST_SEAMS
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WindowInfo {
    pub label: String,
    pub ready: bool,
    pub focus_order: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AskError {
    pub code: ErrorCode,
    pub message: String,
    pub hint: String,
}

impl AskError {
    fn busy(message: &str) -> AskError {
        AskError { code: ErrorCode::Busy, message: message.into(), hint: "Retry in a moment.".into() }
    }
}

/// Everything the dispatcher needs from the running app.
pub(crate) trait Host: Send + Sync {
    fn windows(&self) -> Vec<WindowInfo>;
    /// Ask one editor window's renderer to perform `op` and return its result.
    fn ask<'a>(&'a self, label: &'a str, op: &'a str, args: Value, within: Duration) -> BoxFuture<'a, Result<Value, AskError>>;
    /// Hand a path to the existing document routes of this editor window.
    fn deliver_open(&self, label: &str, path: &str, preview: bool) -> Result<(), String>;
    fn focus(&self, label: &str);
    fn edition(&self) -> &'static str;
}
// END_BLOCK_HOST_SEAMS

fn default_window(windows: &[WindowInfo]) -> Option<&WindowInfo> {
    windows.iter().filter(|window| window.ready).max_by_key(|window| (window.focus_order, window.label.as_str()))
}

fn app_range() -> (u32, u32) {
    (PROTOCOL_MIN, PROTOCOL_MAX)
}

fn hello_result(host: &dyn Host, protocol: u32) -> Value {
    json!({
        "protocol": protocol,
        "protocolMin": PROTOCOL_MIN,
        "protocolMax": PROTOCOL_MAX,
        "appVersion": env!("CARGO_PKG_VERSION"),
        "edition": host.edition(),
        "platform": format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        "pid": std::process::id(),
        "capabilities": ["hello", "status", "workspaces", "docs", "active", "open", "goto"],
    })
}

fn error_from(command: &str, error: AskError) -> Envelope {
    Envelope::failure(command, error.code, error.message, error.hint)
}

// START_BLOCK_WINDOW_RESOLUTION
/// Resolve the addressed window. A named window that is gone is exit 8 with no
/// fallback; with no name the default is the focused, else most recently
/// focused, ready editor. A window that is still booting is waited for until
/// the deadline, then reported as busy.
async fn resolve_window(host: &dyn Host, requested: Option<&str>, deadline: Instant, command: &str) -> Result<String, Envelope> {
    loop {
        let windows = host.windows();
        let explicit = requested.filter(|name| *name != "active");
        if let Some(name) = explicit {
            match windows.iter().find(|window| window.label == name) {
                None => {
                    return Err(Envelope::failure(
                        command,
                        ErrorCode::WindowNotFound,
                        format!("window {name} does not exist"),
                        "List windows with `mark cli status`.",
                    ))
                }
                Some(window) if window.ready => return Ok(window.label.clone()),
                Some(_) => {}
            }
        } else if let Some(window) = default_window(&windows) {
            return Ok(window.label.clone());
        }
        if Instant::now() + READY_POLL >= deadline {
            return Err(Envelope::failure(command, ErrorCode::Busy, "no editor window is ready", "Mark is still starting; retry."));
        }
        tokio::time::sleep(READY_POLL).await;
    }
}
// END_BLOCK_WINDOW_RESOLUTION

fn within(deadline: Instant) -> Duration {
    deadline.saturating_duration_since(Instant::now()).min(RENDERER_ROUNDTRIP)
}

fn with_exists(mut result: Value) -> Value {
    if let Some(roots) = result.get_mut("roots").and_then(Value::as_array_mut) {
        for root in roots {
            let exists = root.get("path").and_then(Value::as_str).is_some_and(|path| std::path::Path::new(path).exists());
            if let Some(object) = root.as_object_mut() {
                object.insert("exists".into(), json!(exists));
            }
        }
    }
    result
}

// START_BLOCK_DISPATCH
/// Dispatch one request. Every outcome, including every failure, is an Envelope.
pub(crate) async fn handle(host: &dyn Host, request: Request) -> Envelope {
    let command = request.command.clone();
    let command = command.as_str();
    if command == "hello" {
        return match negotiate((request.protocol_min, request.protocol_max), app_range()) {
            Some(protocol) => Envelope::success("hello", None, hello_result(host, protocol)),
            None => Envelope::failure(
                "hello",
                ErrorCode::ProtocolMismatch,
                format!(
                    "no common protocol: client {}-{}, app {}-{}",
                    request.protocol_min, request.protocol_max, PROTOCOL_MIN, PROTOCOL_MAX
                ),
                "Update Mark or this command so the protocol ranges overlap.",
            ),
        };
    }
    if request.protocol < PROTOCOL_MIN || request.protocol > PROTOCOL_MAX {
        return Envelope::failure(command, ErrorCode::ProtocolMismatch, format!("protocol {} is not supported by this Mark", request.protocol), "Run `mark cli hello` first.");
    }
    let timeout = Duration::from_millis(request.timeout_ms.clamp(MIN_REQUEST_TIMEOUT_MS, MAX_REQUEST_TIMEOUT_MS));
    let deadline = Instant::now() + timeout.saturating_sub(DEADLINE_MARGIN);
    let requested = request.window.as_deref();

    match command {
        "status" => {
            let windows = host.windows();
            let default = default_window(&windows).map(|window| window.label.clone());
            let list: Vec<Value> = windows
                .iter()
                .map(|window| json!({ "windowId": window.label, "ready": window.ready, "default": default.as_deref() == Some(window.label.as_str()) }))
                .collect();
            let mut result = hello_result(host, request.protocol);
            if let Some(object) = result.as_object_mut() {
                object.insert("windows".into(), json!(list));
                object.insert("defaultWindowId".into(), json!(default));
            }
            Envelope::success("status", None, result)
        }
        "workspaces" | "active" => {
            let label = match resolve_window(host, requested, deadline, command).await {
                Ok(label) => label,
                Err(envelope) => return envelope,
            };
            match host.ask(&label, command, request.args.clone(), within(deadline)).await {
                Ok(result) if command == "workspaces" => Envelope::success(command, Some(label), with_exists(result)),
                Ok(result) => Envelope::success(command, Some(label), result),
                Err(error) => error_from(command, error).with_window(Some(label)),
            }
        }
        "docs" => docs(host, requested, deadline).await,
        "open" => open(host, &request, deadline).await,
        "goto" => goto(host, &request, deadline).await,
        other => Envelope::failure(
            other,
            ErrorCode::ProtocolMismatch,
            format!("this Mark does not know the command {other}"),
            "Update Mark to a version that supports it.",
        ),
    }
}

async fn docs(host: &dyn Host, requested: Option<&str>, deadline: Instant) -> Envelope {
    let windows = host.windows();
    let targets: Vec<String> = match requested.filter(|name| *name != "active") {
        Some(name) => match windows.iter().find(|window| window.label == name) {
            Some(_) => vec![name.to_string()],
            None => {
                return Envelope::failure("docs", ErrorCode::WindowNotFound, format!("window {name} does not exist"), "List windows with `mark cli status`.")
            }
        },
        None => {
            if default_window(&windows).is_none() {
                match resolve_window(host, None, deadline, "docs").await {
                    Ok(_) => {}
                    Err(envelope) => return envelope,
                }
            }
            let mut ready: Vec<WindowInfo> = host.windows().into_iter().filter(|window| window.ready).collect();
            ready.sort_by(|a, b| b.focus_order.cmp(&a.focus_order).then_with(|| a.label.cmp(&b.label)));
            ready.into_iter().map(|window| window.label).collect()
        }
    };
    let mut entries = Vec::new();
    for label in &targets {
        match host.ask(label, "docs", json!({}), within(deadline)).await {
            Ok(result) => {
                entries.push(json!({ "windowId": label, "documents": result.get("documents").cloned().unwrap_or_else(|| json!([])) }));
            }
            Err(error) if targets.len() == 1 => return error_from("docs", error).with_window(Some(label.clone())),
            Err(error) => entries.push(json!({ "windowId": label, "documents": [], "error": error.message })),
        }
    }
    Envelope::success("docs", if targets.len() == 1 { targets.first().cloned() } else { None }, json!({ "windows": entries }))
}

/// Find the window that owns a document, by path or document id.
async fn find_owner(host: &dyn Host, key: Value, deadline: Instant, preferred: Option<&str>) -> Option<(String, Value)> {
    let mut windows: Vec<WindowInfo> = host.windows().into_iter().filter(|window| window.ready).collect();
    windows.sort_by(|a, b| (preferred == Some(b.label.as_str())).cmp(&(preferred == Some(a.label.as_str()))).then(b.focus_order.cmp(&a.focus_order)));
    for window in windows {
        if let Ok(found) = host.ask(&window.label, "find-doc", key.clone(), within(deadline)).await {
            if found.get("found").and_then(Value::as_bool) == Some(true) {
                return Some((window.label, found));
            }
        }
    }
    None
}

async fn open(host: &dyn Host, request: &Request, deadline: Instant) -> Envelope {
    let args = &request.args;
    let Some(path) = args.get("path").and_then(Value::as_str).filter(|path| !path.is_empty()) else {
        return Envelope::failure("open", ErrorCode::Usage, "open needs a path", "");
    };
    if !std::path::Path::new(path).exists() {
        return Envelope::failure("open", ErrorCode::NotFound, format!("no such file: {path}"), "The CLI never creates files.");
    }
    let requested = request.window.as_deref();
    let target = match resolve_window(host, requested, deadline, "open").await {
        Ok(label) => label,
        Err(envelope) => return envelope,
    };
    let preview = args.get("preview").and_then(Value::as_bool).unwrap_or(false);
    let key = json!({ "path": path });

    let (owner, created) = match find_owner(host, key.clone(), deadline, Some(&target)).await {
        Some((owner, _)) => (owner, false),
        None => {
            if let Err(message) = host.deliver_open(&target, path, preview) {
                return Envelope::failure("open", ErrorCode::Failure, format!("Mark refused to open the file ({message})"), "").with_window(Some(target));
            }
            let mut owner = None;
            while Instant::now() < deadline {
                tokio::time::sleep(READY_POLL).await;
                if let Some((label, _)) = find_owner(host, key.clone(), deadline, Some(&target)).await {
                    owner = Some(label);
                    break;
                }
            }
            match owner {
                Some(owner) => (owner, true),
                None => {
                    return Envelope::failure(
                        "open",
                        ErrorCode::Timeout,
                        "the document did not open in time",
                        "A dialog in Mark may be waiting for an answer.",
                    )
                    .with_window(Some(target))
                }
            }
        }
    };
    if args.get("focus").and_then(Value::as_bool) == Some(true) {
        host.focus(&owner);
    }
    let navigate = json!({
        "path": path,
        "line": args.get("line").cloned().unwrap_or(Value::Null),
        "heading": args.get("heading").cloned().unwrap_or(Value::Null),
        "activate": true,
        "focus": args.get("focus").cloned().unwrap_or(json!(false)),
    });
    match host.ask(&owner, "goto", navigate, within(deadline)).await {
        Ok(mut result) => {
            if let Some(object) = result.as_object_mut() {
                object.insert("created".into(), json!(created));
                object.insert("path".into(), json!(path));
            }
            Envelope::success("open", Some(owner), result)
        }
        Err(error) => error_from("open", error).with_window(Some(owner)),
    }
}

async fn goto(host: &dyn Host, request: &Request, deadline: Instant) -> Envelope {
    let args = &request.args;
    let document = args.get("document").and_then(Value::as_str).unwrap_or("active");
    let label = if request.window.is_none() && document != "active" {
        match find_owner(host, json!({ "documentId": document }), deadline, None).await {
            Some((label, _)) => label,
            None => return Envelope::failure("goto", ErrorCode::NotFound, format!("no open document {document}"), "List documents with `mark cli docs`."),
        }
    } else {
        match resolve_window(host, request.window.as_deref(), deadline, "goto").await {
            Ok(label) => label,
            Err(envelope) => return envelope,
        }
    };
    if args.get("line").map_or(true, Value::is_null) && args.get("heading").map_or(true, Value::is_null) {
        return Envelope::failure("goto", ErrorCode::Usage, "goto needs --line or --heading", "").with_window(Some(label));
    }
    let navigate = json!({
        "documentId": if document == "active" { Value::Null } else { json!(document) },
        "line": args.get("line").cloned().unwrap_or(Value::Null),
        "heading": args.get("heading").cloned().unwrap_or(Value::Null),
        "activate": document != "active",
        "focus": args.get("focus").cloned().unwrap_or(json!(false)),
    });
    if args.get("focus").and_then(Value::as_bool) == Some(true) {
        host.focus(&label);
    }
    match host.ask(&label, "goto", navigate, within(deadline)).await {
        Ok(result) => Envelope::success("goto", Some(label), result),
        Err(error) => error_from("goto", error).with_window(Some(label)),
    }
}
// END_BLOCK_DISPATCH

// START_BLOCK_BRIDGE
struct Pending {
    label: String,
    reply: tokio::sync::oneshot::Sender<Value>,
}

/// Correlates renderer replies with requests by id. Holds no document state.
#[derive(Default)]
pub(crate) struct CliBridge {
    pending: Mutex<HashMap<String, Pending>>,
    sequence: std::sync::atomic::AtomicU64,
}

impl CliBridge {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Pending>> {
        self.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn register(&self, label: &str) -> (String, tokio::sync::oneshot::Receiver<Value>) {
        let sequence = self.sequence.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let id = format!("cli-{}-{sequence}", std::process::id());
        let (reply, receiver) = tokio::sync::oneshot::channel();
        self.lock().insert(id.clone(), Pending { label: label.to_string(), reply });
        (id, receiver)
    }

    pub(crate) fn forget(&self, id: &str) {
        self.lock().remove(id);
    }

    /// Accept a reply only from the window the request was addressed to. An
    /// unknown, expired or foreign id is dropped and logged.
    pub(crate) fn complete(&self, id: &str, label: &str, response: Value) -> bool {
        let pending = {
            let mut map = self.lock();
            match map.get(id) {
                Some(entry) if entry.label == label => map.remove(id),
                _ => None,
            }
        };
        match pending {
            Some(entry) => entry.reply.send(response).is_ok(),
            None => {
                safe_eprintln!("[CliChannel][reply][BLOCK_CLI_REPLY_DROPPED id={id}]");
                false
            }
        }
    }
}

/// The renderer answers a `mt::cli-request` event through this one command.
#[tauri::command]
pub(crate) fn mt_cli_reply(window: tauri::WebviewWindow, request_id: String, response: Value) -> bool {
    use tauri::Manager;
    match window.app_handle().try_state::<CliBridge>() {
        Some(bridge) => bridge.complete(&request_id, window.label(), response),
        None => false,
    }
}
// END_BLOCK_BRIDGE

// START_BLOCK_REAL_HOST
#[cfg(not(feature = "app-store"))]
struct AppHost {
    app: tauri::AppHandle,
}

#[cfg(not(feature = "app-store"))]
impl Host for AppHost {
    fn windows(&self) -> Vec<WindowInfo> {
        use tauri::Manager;
        self.app
            .state::<crate::m001_editor_windows::EditorWindows>()
            .cli_snapshot()
            .into_iter()
            .map(|(label, ready, focus_order)| WindowInfo { label, ready, focus_order })
            .collect()
    }

    fn ask<'a>(&'a self, label: &'a str, op: &'a str, args: Value, within: Duration) -> BoxFuture<'a, Result<Value, AskError>> {
        Box::pin(async move {
            use tauri::Manager;
            let editors = self.app.state::<crate::m001_editor_windows::EditorWindows>();
            let Some(target) = editors.ready_target(label) else {
                return Err(AskError::busy("the editor window is not ready"));
            };
            let bridge = self.app.state::<CliBridge>();
            let (id, receiver) = bridge.register(label);
            let delivered = target.emit_private(&self.app, "mt::cli-request", json!({ "requestId": id, "op": op, "args": args }));
            if !matches!(delivered, Ok(true)) {
                bridge.forget(&id);
                return Err(AskError::busy("the editor window is not ready"));
            }
            match tokio::time::timeout(within, receiver).await {
                Ok(Ok(response)) => {
                    if response.get("ok").and_then(Value::as_bool) == Some(true) {
                        Ok(response.get("result").cloned().unwrap_or(Value::Null))
                    } else {
                        let error = response.get("error").cloned().unwrap_or(Value::Null);
                        let text = |key: &str| error.get(key).and_then(Value::as_str).unwrap_or("").to_string();
                        Err(AskError {
                            code: error.get("code").and_then(Value::as_str).and_then(ErrorCode::parse).unwrap_or(ErrorCode::Failure),
                            message: text("message"),
                            hint: text("hint"),
                        })
                    }
                }
                _ => {
                    bridge.forget(&id);
                    safe_eprintln!("[CliChannel][ask][BLOCK_CLI_RENDERER_SILENT op={op} window={label}]");
                    Err(AskError::busy("the editor window did not answer"))
                }
            }
        })
    }

    fn deliver_open(&self, label: &str, path: &str, preview: bool) -> Result<(), String> {
        use tauri::Manager;
        let editors = self.app.state::<crate::m001_editor_windows::EditorWindows>();
        let target = editors.ready_target(label).ok_or("MT_EDITOR_UNAVAILABLE")?;
        let request = crate::LaunchOpen { path: path.to_string(), preview, watch: false, diff: false, retried: false };
        crate::deliver_launch_open(&self.app, &target, &request, "cli");
        Ok(())
    }

    fn focus(&self, label: &str) {
        use tauri::Manager;
        if let Some(window) = self.app.get_webview_window(label) {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
    }

    fn edition(&self) -> &'static str {
        "desktop"
    }
}
// END_BLOCK_REAL_HOST

// START_BLOCK_CONNECTION
#[cfg(not(feature = "app-store"))]
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

#[cfg(not(feature = "app-store"))]
#[derive(Debug, PartialEq)]
pub(crate) enum ReadOutcome {
    Request(Box<Request>),
    Closed,
    TooLarge(usize),
    Malformed(String),
}

#[cfg(not(feature = "app-store"))]
pub(crate) async fn read_request<S: AsyncRead + Unpin>(stream: &mut S, idle: Duration) -> ReadOutcome {
    let mut header = [0u8; 4];
    match tokio::time::timeout(idle, stream.read_exact(&mut header)).await {
        Ok(Ok(_)) => {}
        _ => return ReadOutcome::Closed,
    }
    let length = u32::from_be_bytes(header) as usize;
    if length > MAX_REQUEST_FRAME {
        return ReadOutcome::TooLarge(length);
    }
    let mut body = vec![0u8; length];
    match tokio::time::timeout(idle, stream.read_exact(&mut body)).await {
        Ok(Ok(_)) => {}
        _ => return ReadOutcome::Closed,
    }
    match serde_json::from_slice::<Request>(&body) {
        Ok(request) => ReadOutcome::Request(Box::new(request)),
        Err(error) => ReadOutcome::Malformed(error.to_string()),
    }
}

#[cfg(not(feature = "app-store"))]
pub(crate) async fn write_envelope<S: AsyncWrite + Unpin>(stream: &mut S, envelope: &Envelope) -> std::io::Result<()> {
    let mut body = serde_json::to_vec(envelope).map_err(std::io::Error::other)?;
    if body.len() > MAX_RESPONSE_FRAME {
        body = serde_json::to_vec(&Envelope::failure(&envelope.command, ErrorCode::Failure, "the response exceeded the frame limit", "")).map_err(std::io::Error::other)?;
    }
    stream.write_all(&(body.len() as u32).to_be_bytes()).await?;
    stream.write_all(&body).await?;
    stream.flush().await
}

/// Serve one connection until the peer closes, errs or goes idle.
#[cfg(not(feature = "app-store"))]
pub(crate) async fn serve_connection<S: AsyncRead + AsyncWrite + Unpin>(host: &dyn Host, mut stream: S) {
    loop {
        match read_request(&mut stream, IDLE_CONNECTION).await {
            ReadOutcome::Request(request) => {
                let envelope = handle(host, *request).await;
                if write_envelope(&mut stream, &envelope).await.is_err() {
                    return;
                }
            }
            ReadOutcome::TooLarge(size) => {
                let envelope = Envelope::failure("request", ErrorCode::Failure, format!("request frame of {size} bytes exceeds the {MAX_REQUEST_FRAME} byte limit"), "");
                let _ = write_envelope(&mut stream, &envelope).await;
                return;
            }
            ReadOutcome::Malformed(message) => {
                let envelope = Envelope::failure("request", ErrorCode::Failure, format!("malformed request: {message}"), "");
                let _ = write_envelope(&mut stream, &envelope).await;
                return;
            }
            ReadOutcome::Closed => return,
        }
    }
}
// END_BLOCK_CONNECTION

// START_BLOCK_LISTENER
#[cfg(not(feature = "app-store"))]
static ACTIVE_ADDRESS: Mutex<Option<(std::path::PathBuf, String)>> = Mutex::new(None);

/// Bind the channel, publish the descriptor and accept connections. Errors are
/// logged; the app keeps running without the channel.
#[cfg(not(feature = "app-store"))]
pub(crate) fn start(app: &tauri::AppHandle) {
    let Some(data_root) = crate::mt_paths::data_root() else {
        safe_eprintln!("[CliChannel][start][BLOCK_CLI_NO_DATA_ROOT]");
        return;
    };
    let host = std::sync::Arc::new(AppHost { app: app.clone() });
    tauri::async_runtime::spawn(async move {
        if let Err(error) = listen(host, data_root).await {
            safe_eprintln!("[CliChannel][start][BLOCK_CLI_LISTEN_FAILED reason={error}]");
        }
    });
}

#[cfg(not(feature = "app-store"))]
fn publish(data_root: &std::path::Path, address: &str) -> std::io::Result<()> {
    let descriptor = crate::m020_cli_endpoint::Descriptor {
        pid: std::process::id(),
        started_at: started_at(),
        protocol_min: PROTOCOL_MIN,
        protocol_max: PROTOCOL_MAX,
        app_version: env!("CARGO_PKG_VERSION").into(),
        edition: "desktop".into(),
        address: address.to_string(),
    };
    crate::m020_cli_endpoint::write_descriptor(data_root, &descriptor)?;
    *ACTIVE_ADDRESS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some((data_root.to_path_buf(), address.to_string()));
    safe_eprintln!("[CliChannel][start][BLOCK_CLI_CHANNEL_PUBLISHED]");
    Ok(())
}

#[cfg(not(feature = "app-store"))]
fn started_at() -> String {
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    format!("unix:{seconds}")
}

/// Remove the descriptor and the socket file. Safe to call more than once.
#[cfg(not(feature = "app-store"))]
pub(crate) fn shutdown() {
    let active = ACTIVE_ADDRESS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
    if let Some((data_root, address)) = active {
        crate::m020_cli_endpoint::remove_descriptor(&data_root, std::process::id());
        #[cfg(unix)]
        let _ = std::fs::remove_file(address);
        #[cfg(not(unix))]
        let _ = address;
    }
}

#[cfg(all(unix, not(feature = "app-store")))]
async fn listen(host: std::sync::Arc<AppHost>, data_root: std::path::PathBuf) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    let address = crate::m020_cli_endpoint::channel_address(&data_root);
    let socket = std::path::PathBuf::from(&address);
    if let Some(parent) = socket.parent() {
        if parent.starts_with("/tmp") {
            // The short fallback directory is private to this user.
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(parent)?;
            let metadata = std::fs::metadata(parent)?;
            if metadata.uid() != rustix::process::geteuid().as_raw() {
                return Err(std::io::Error::other("socket directory belongs to another user"));
            }
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
        } else {
            std::fs::create_dir_all(parent)?;
        }
    }
    let _ = std::fs::remove_file(&socket);
    // Bind with a restrictive umask so the socket never exists with wider access.
    let previous = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o177));
    let bound = tokio::net::UnixListener::bind(&socket);
    rustix::process::umask(previous);
    let listener = bound?;
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
    publish(&data_root, &address)?;
    let limit = std::sync::Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    let owner = rustix::process::geteuid().as_raw();
    loop {
        let (stream, _) = listener.accept().await?;
        // Defence in depth on top of the 0600 socket: only the owning user.
        if stream.peer_cred().map(|cred| cred.uid() != owner).unwrap_or(true) {
            safe_eprintln!("[CliChannel][accept][BLOCK_CLI_PEER_REFUSED]");
            continue;
        }
        let Ok(permit) = limit.clone().try_acquire_owned() else {
            safe_eprintln!("[CliChannel][accept][BLOCK_CLI_TOO_MANY_CONNECTIONS]");
            continue;
        };
        let host = host.clone();
        tauri::async_runtime::spawn(async move {
            serve_connection(host.as_ref(), stream).await;
            drop(permit);
        });
    }
}

#[cfg(all(windows, not(feature = "app-store")))]
async fn listen(host: std::sync::Arc<AppHost>, data_root: std::path::PathBuf) -> std::io::Result<()> {
    use tokio::net::windows::named_pipe::ServerOptions;
    let address = crate::m020_cli_endpoint::channel_address(&data_root);
    let security = windows_pipe::OwnerOnly::new()?;
    let create = |first: bool| -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
        let mut options = ServerOptions::new();
        options.first_pipe_instance(first).reject_remote_clients(true);
        // SAFETY: the attributes outlive the call; the descriptor grants access to the current user only.
        unsafe { options.create_with_security_attributes_raw(&address, security.as_ptr()) }
    };
    let mut server = create(true)?;
    publish(&data_root, &address)?;
    let limit = std::sync::Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    loop {
        server.connect().await?;
        let connected = std::mem::replace(&mut server, create(false)?);
        let Ok(permit) = limit.clone().try_acquire_owned() else {
            safe_eprintln!("[CliChannel][accept][BLOCK_CLI_TOO_MANY_CONNECTIONS]");
            continue;
        };
        let host = host.clone();
        tauri::async_runtime::spawn(async move {
            serve_connection(host.as_ref(), connected).await;
            drop(permit);
        });
    }
}

/// Security attributes whose DACL grants full control to the current user only.
#[cfg(all(windows, not(feature = "app-store")))]
mod windows_pipe {
    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
    use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
    use windows_sys::Win32::Security::{GetTokenInformation, TokenUser, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    pub(super) struct OwnerOnly {
        attributes: Box<SECURITY_ATTRIBUTES>,
        descriptor: *mut core::ffi::c_void,
    }

    // SAFETY: the raw descriptor is immutable after construction and freed once in Drop.
    unsafe impl Send for OwnerOnly {}
    unsafe impl Sync for OwnerOnly {}

    impl OwnerOnly {
        pub(super) fn new() -> std::io::Result<OwnerOnly> {
            // SAFETY: plain Win32 calls with correctly sized buffers; every handle and
            // allocation obtained here is released before returning or in Drop.
            unsafe {
                let mut token: HANDLE = std::ptr::null_mut();
                if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                let mut size = 0u32;
                GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut size);
                let mut buffer = vec![0u8; size as usize];
                let ok = GetTokenInformation(token, TokenUser, buffer.as_mut_ptr().cast(), size, &mut size);
                CloseHandle(token);
                if ok == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                let user = &*(buffer.as_ptr() as *const TOKEN_USER);
                let mut sid_text: *mut u16 = std::ptr::null_mut();
                if ConvertSidToStringSidW(user.User.Sid, &mut sid_text) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                let mut length = 0usize;
                while *sid_text.add(length) != 0 {
                    length += 1;
                }
                let sid = String::from_utf16_lossy(std::slice::from_raw_parts(sid_text, length));
                LocalFree(sid_text.cast());
                // Protected DACL: full control for this user only (no inheritance, no other ACE).
                let sddl: Vec<u16> = format!("D:P(A;;GA;;;{sid})\0").encode_utf16().collect();
                let mut descriptor = std::ptr::null_mut();
                if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut descriptor, std::ptr::null_mut()) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                let attributes = Box::new(SECURITY_ATTRIBUTES {
                    nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: descriptor,
                    bInheritHandle: 0,
                });
                Ok(OwnerOnly { attributes, descriptor })
            }
        }

        pub(super) fn as_ptr(&self) -> *mut core::ffi::c_void {
            (&*self.attributes as *const SECURITY_ATTRIBUTES).cast_mut().cast()
        }
    }

    impl Drop for OwnerOnly {
        fn drop(&mut self) {
            // SAFETY: allocated by ConvertStringSecurityDescriptorToSecurityDescriptorW.
            unsafe {
                LocalFree(self.descriptor);
            }
        }
    }
}
// END_BLOCK_LISTENER

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    struct FakeHost {
        windows: StdMutex<Vec<WindowInfo>>,
        /// (label, op) -> canned answer
        answers: StdMutex<HashMap<(String, String), Result<Value, AskError>>>,
        asked: StdMutex<Vec<(String, String, Value)>>,
        opened: StdMutex<Vec<(String, String, bool)>>,
        /// After deliver_open, find-doc starts answering found for this label.
        owner_after_open: StdMutex<Option<String>>,
        delivered: std::sync::atomic::AtomicBool,
    }

    impl FakeHost {
        fn new(windows: &[(&str, bool, u64)]) -> FakeHost {
            FakeHost {
                windows: StdMutex::new(windows.iter().map(|(label, ready, order)| WindowInfo { label: label.to_string(), ready: *ready, focus_order: *order }).collect()),
                answers: Default::default(),
                asked: Default::default(),
                opened: Default::default(),
                owner_after_open: Default::default(),
                delivered: Default::default(),
            }
        }
        fn answer(&self, label: &str, op: &str, value: Result<Value, AskError>) {
            self.answers.lock().unwrap().insert((label.into(), op.into()), value);
        }
    }

    impl Host for FakeHost {
        fn windows(&self) -> Vec<WindowInfo> {
            self.windows.lock().unwrap().clone()
        }
        fn ask<'a>(&'a self, label: &'a str, op: &'a str, args: Value, _within: Duration) -> BoxFuture<'a, Result<Value, AskError>> {
            Box::pin(async move {
                self.asked.lock().unwrap().push((label.into(), op.into(), args));
                if op == "find-doc" && self.delivered.load(std::sync::atomic::Ordering::SeqCst) && self.owner_after_open.lock().unwrap().as_deref() == Some(label) {
                    return Ok(json!({"found": true, "documentId": "d-new"}));
                }
                self.answers.lock().unwrap().get(&(label.to_string(), op.to_string())).cloned().unwrap_or(Ok(json!({"found": false})))
            })
        }
        fn deliver_open(&self, label: &str, path: &str, preview: bool) -> Result<(), String> {
            self.opened.lock().unwrap().push((label.into(), path.into(), preview));
            self.delivered.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
        fn focus(&self, _label: &str) {}
        fn edition(&self) -> &'static str {
            "desktop"
        }
    }

    fn request(command: &str, args: Value, window: Option<&str>) -> Request {
        Request { id: "r".into(), command: command.into(), args, window: window.map(String::from), timeout_ms: 2000, protocol: 1, protocol_min: 1, protocol_max: 1, client_version: String::new() }
    }

    fn run<F: Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(future)
    }

    #[test]
    fn hello_negotiates_highest_common_and_refuses_no_overlap() {
        let host = FakeHost::new(&[]);
        let ok = run(handle(&host, Request { protocol_min: 1, protocol_max: 4, protocol: 0, ..request("hello", json!({}), None) }));
        assert!(ok.ok);
        assert_eq!(ok.result.as_ref().unwrap()["protocol"], PROTOCOL_MAX);
        assert_eq!(ok.result.as_ref().unwrap()["edition"], "desktop");
        let none = run(handle(&host, Request { protocol_min: 7, protocol_max: 9, protocol: 0, ..request("hello", json!({}), None) }));
        assert_eq!(none.exit_code(), 6);
        assert!(none.error.unwrap().message.contains("client 7-9"));
    }

    #[test]
    fn unknown_command_on_this_app_is_a_protocol_mismatch_with_a_hint() {
        let host = FakeHost::new(&[("main", true, 1)]);
        let envelope = run(handle(&host, request("teleport", json!({}), None)));
        assert_eq!(envelope.exit_code(), 6);
        assert!(!envelope.error.unwrap().hint.is_empty());
        let wrong = run(handle(&host, Request { protocol: 9, ..request("docs", json!({}), None) }));
        assert_eq!(wrong.exit_code(), 6);
    }

    #[test]
    fn named_window_that_is_gone_exits_8_without_fallback() {
        let host = FakeHost::new(&[("main", true, 1)]);
        for command in ["workspaces", "active", "docs"] {
            let envelope = run(handle(&host, request(command, json!({}), Some("editor-9"))));
            assert_eq!(envelope.exit_code(), 8, "{command}");
        }
        assert!(host.asked.lock().unwrap().is_empty(), "no implicit fallback to another window");
    }

    #[test]
    fn default_window_is_the_most_recently_focused_ready_one_and_is_echoed() {
        let host = FakeHost::new(&[("main", true, 3), ("editor-a", true, 9), ("editor-b", false, 20)]);
        host.answer("editor-a", "workspaces", Ok(json!({"roots": [{"path": "/definitely/missing", "name": "x"}]})));
        let envelope = run(handle(&host, request("workspaces", json!({}), None)));
        assert_eq!(envelope.window_id.as_deref(), Some("editor-a"));
        assert_eq!(envelope.result.unwrap()["roots"][0]["exists"], false);
        let status = run(handle(&host, request("status", json!({}), None)));
        let windows = status.result.unwrap()["windows"].clone();
        assert_eq!(windows.as_array().unwrap().len(), 3);
        assert!(windows.as_array().unwrap().iter().any(|w| w["windowId"] == "editor-a" && w["default"] == true));
    }

    #[test]
    fn silent_renderer_is_busy_and_unready_app_waits_then_is_busy() {
        let host = FakeHost::new(&[("main", true, 1)]);
        host.answer("main", "active", Err(AskError::busy("no answer")));
        assert_eq!(run(handle(&host, request("active", json!({}), None))).exit_code(), 9);
        let booting = FakeHost::new(&[("main", false, 1)]);
        let started = Instant::now();
        let envelope = run(handle(&booting, Request { timeout_ms: 700, ..request("workspaces", json!({}), None) }));
        assert_eq!(envelope.exit_code(), 9);
        assert!(started.elapsed() >= Duration::from_millis(300), "waited for readiness first");
    }

    #[test]
    fn open_missing_file_exits_5_before_touching_any_window() {
        let host = FakeHost::new(&[("main", true, 1)]);
        let envelope = run(handle(&host, request("open", json!({"path": "/definitely/not/here.md"}), None)));
        assert_eq!(envelope.exit_code(), 5);
        assert!(host.opened.lock().unwrap().is_empty());
        assert!(host.asked.lock().unwrap().is_empty());
    }

    #[test]
    fn open_new_file_routes_through_the_existing_open_and_reports_created() {
        let file = std::env::temp_dir().join(format!("mark-cli-open-{}.md", std::process::id()));
        std::fs::write(&file, "# A\n").unwrap();
        let path = file.to_string_lossy().to_string();
        let host = FakeHost::new(&[("main", true, 1), ("editor-a", true, 5)]);
        *host.owner_after_open.lock().unwrap() = Some("editor-a".into());
        host.answer("editor-a", "goto", Ok(json!({"documentId": "d-new", "cursor": {"line": 4, "column": 1}})));
        let envelope = run(handle(&host, request("open", json!({"path": path, "line": 4, "preview": true}), None)));
        assert!(envelope.ok, "{:?}", envelope.error);
        assert_eq!(envelope.window_id.as_deref(), Some("editor-a"));
        let result = envelope.result.unwrap();
        assert_eq!(result["created"], true);
        assert_eq!(result["cursor"]["line"], 4);
        assert_eq!(host.opened.lock().unwrap()[0], ("editor-a".to_string(), path.clone(), true));
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn open_of_an_already_open_file_reuses_its_owner_window() {
        let file = std::env::temp_dir().join(format!("mark-cli-reuse-{}.md", std::process::id()));
        std::fs::write(&file, "# A\n").unwrap();
        let path = file.to_string_lossy().to_string();
        let host = FakeHost::new(&[("main", true, 9), ("editor-a", true, 1)]);
        host.answer("editor-a", "find-doc", Ok(json!({"found": true, "documentId": "d1"})));
        host.answer("editor-a", "goto", Ok(json!({"documentId": "d1", "cursor": {"line": 1, "column": 1}})));
        let envelope = run(handle(&host, request("open", json!({"path": path}), None)));
        assert_eq!(envelope.window_id.as_deref(), Some("editor-a"));
        assert_eq!(envelope.result.unwrap()["created"], false);
        assert!(host.opened.lock().unwrap().is_empty(), "an open document is not delivered again");
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn goto_requires_a_target_and_passes_renderer_not_found_through() {
        let host = FakeHost::new(&[("main", true, 1)]);
        assert_eq!(run(handle(&host, request("goto", json!({"document": "active"}), None))).exit_code(), 2);
        host.answer("main", "goto", Err(AskError { code: ErrorCode::NotFound, message: "no heading".into(), hint: String::new() }));
        let envelope = run(handle(&host, request("goto", json!({"document": "active", "heading": "Nope"}), None)));
        assert_eq!(envelope.exit_code(), 5);
        assert_eq!(envelope.window_id.as_deref(), Some("main"));
        assert_eq!(run(handle(&host, request("goto", json!({"document": "d404", "line": 1}), None))).exit_code(), 5);
    }

    #[test]
    fn docs_lists_every_ready_window_and_survives_a_silent_one() {
        let host = FakeHost::new(&[("main", true, 1), ("editor-a", true, 2)]);
        host.answer("main", "docs", Ok(json!({"documents": [{"documentId": "d1"}]})));
        host.answer("editor-a", "docs", Err(AskError::busy("silent")));
        let envelope = run(handle(&host, request("docs", json!({}), None)));
        assert!(envelope.ok);
        let windows = envelope.result.unwrap()["windows"].clone();
        assert_eq!(windows.as_array().unwrap().len(), 2);
        assert_eq!(windows[0]["windowId"], "editor-a");
        assert_eq!(windows[1]["documents"][0]["documentId"], "d1");
    }

    #[test]
    fn bridge_drops_unknown_expired_and_foreign_replies() {
        let bridge = CliBridge::default();
        let (id, mut receiver) = bridge.register("main");
        assert!(!bridge.complete("nope", "main", json!({})));
        assert!(!bridge.complete(&id, "editor-x", json!({})), "only the addressed window may answer");
        assert!(bridge.complete(&id, "main", json!({"ok": true})));
        assert_eq!(receiver.try_recv().unwrap()["ok"], true);
        assert!(!bridge.complete(&id, "main", json!({})), "a reply is accepted once");
        let (late, _receiver) = bridge.register("main");
        bridge.forget(&late);
        assert!(!bridge.complete(&late, "main", json!({})), "an expired id is dropped");
    }

    #[cfg(not(feature = "app-store"))]
    mod wire {
        use super::*;
        use tokio::io::duplex;

        fn frame(value: &impl serde::Serialize) -> Vec<u8> {
            let body = serde_json::to_vec(value).unwrap();
            let mut bytes = (body.len() as u32).to_be_bytes().to_vec();
            bytes.extend(body);
            bytes
        }

        async fn read_envelope<S: AsyncRead + Unpin>(stream: &mut S) -> Envelope {
            let mut header = [0u8; 4];
            stream.read_exact(&mut header).await.unwrap();
            let mut body = vec![0u8; u32::from_be_bytes(header) as usize];
            stream.read_exact(&mut body).await.unwrap();
            serde_json::from_slice(&body).unwrap()
        }

        #[test]
        fn connection_serves_sequential_requests_and_closes_cleanly() {
            run(async {
                let host = FakeHost::new(&[("main", true, 1)]);
                let (mut client, server) = duplex(64 * 1024);
                let serving = tokio::spawn(async move {
                    let host = FakeHost::new(&[("main", true, 1)]);
                    serve_connection(&host, server).await;
                });
                client.write_all(&frame(&Request { protocol_min: 1, protocol_max: 1, protocol: 0, ..request("hello", json!({}), None) })).await.unwrap();
                assert!(read_envelope(&mut client).await.ok);
                client.write_all(&frame(&request("status", json!({}), None))).await.unwrap();
                assert_eq!(read_envelope(&mut client).await.command, "status");
                drop(client);
                serving.await.unwrap();
                drop(host);
            });
        }

        #[test]
        fn oversize_frames_are_refused_without_reading_the_body() {
            run(async {
                let (mut client, server) = duplex(1024);
                let serving = tokio::spawn(async move {
                    let host = FakeHost::new(&[]);
                    serve_connection(&host, server).await;
                });
                client.write_all(&((MAX_REQUEST_FRAME as u32) + 1).to_be_bytes()).await.unwrap();
                let envelope = read_envelope(&mut client).await;
                assert_eq!(envelope.exit_code(), 1);
                assert!(envelope.error.unwrap().message.contains("exceeds"));
                serving.await.unwrap();
            });
        }

        #[test]
        fn malformed_json_is_answered_then_closed() {
            run(async {
                let (mut client, server) = duplex(1024);
                let serving = tokio::spawn(async move {
                    let host = FakeHost::new(&[]);
                    serve_connection(&host, server).await;
                });
                let mut bytes = 3u32.to_be_bytes().to_vec();
                bytes.extend_from_slice(b"{{{");
                client.write_all(&bytes).await.unwrap();
                assert!(read_envelope(&mut client).await.error.unwrap().message.starts_with("malformed"));
                serving.await.unwrap();
            });
        }
    }

    #[cfg(all(unix, not(feature = "app-store")))]
    #[test]
    fn real_socket_is_owner_only_and_the_descriptor_points_at_it() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::path::PathBuf::from(format!("/tmp/mcc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let address = crate::m020_cli_endpoint::channel_address(&root);
        run(async {
            let socket = std::path::PathBuf::from(&address);
            let previous = rustix::process::umask(rustix::fs::Mode::from_raw_mode(0o177));
            let listener = tokio::net::UnixListener::bind(&socket).unwrap();
            rustix::process::umask(previous);
            std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).unwrap();
            assert_eq!(std::fs::metadata(&socket).unwrap().permissions().mode() & 0o777, 0o600);
            publish(&root, &address).unwrap();
            let descriptor = crate::m020_cli_endpoint::read_descriptor(&root).unwrap();
            assert_eq!(descriptor.address, address);
            assert_eq!(descriptor.pid, std::process::id());
            let serving = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let host = FakeHost::new(&[("main", true, 1)]);
                serve_connection(&host, stream).await;
            });
            let client = tokio::task::spawn_blocking(move || {
                let mut stream = crate::m020_cli_endpoint::connect(&descriptor).unwrap();
                crate::m020_cli_proto::write_frame(&mut stream, &Request { protocol_min: 1, protocol_max: 1, protocol: 0, ..request("hello", json!({}), None) }, MAX_REQUEST_FRAME).unwrap();
                crate::m020_cli_proto::read_frame::<_, Envelope>(&mut stream, MAX_RESPONSE_FRAME).unwrap()
            })
            .await
            .unwrap();
            assert!(client.ok);
            serving.await.unwrap();
        });
        shutdown();
        assert!(crate::m020_cli_endpoint::read_descriptor(&root).is_none(), "shutdown removes the descriptor");
        assert!(!std::path::Path::new(&address).exists(), "shutdown removes the socket");
        let _ = std::fs::remove_dir_all(&root);
    }
}
