// FILE: src-tauri/src/m020_cli_client.rs
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: M-020 client of `mark cli`: resolve argv paths, find or launch the
//            running Mark, negotiate the protocol with `hello`, send one request,
//            and turn the answer into stdout, stderr diagnostics and an exit code.
//   SCOPE:   Pre-boot, synchronous, no Tauri. Everything that touches the world
//            (connect, launch, sleep, clock, edition) goes through the Deps trait
//            so the contract is tested against a fake channel. stdout carries
//            only the result; diagnostics go to stderr, one prefixed line each.
//   DEPENDS: m020_cli (grammar), m020_cli_proto (envelope, codes, frames),
//            m020_cli_endpoint (descriptor, connect), windows-sys (console attach).
//   LINKS:   .grace/changes/archive/C-AGENT-CLI/spec.xml R-1..R-4, R-8..R-11, R-14;
//            .grace/graph runtime M-020; .grace/verification runtime V-M-020.
//   ROLE:    RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   Outcome - stdout text, stderr lines and the exit status of one invocation
//   Deps / Channel - the seams: connect, launch, sleep, clock, edition, exchange
//   execute - the whole invocation against any Deps
//   run - the real process entry: attach console, run, print, return the exit status
//   RealDeps - descriptor discovery, connect and launch for the installed app
//   resolve_path - argv path to absolute UTF-8 form
//   strip_verbatim - drop the Windows verbatim prefix from a resolved path
//   attach_parent_console - Windows: make stdout and stderr reach the caller
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-12-16 C-AGENT-CLI T-020: initial client with launch-on-demand.
//   - 2026-12-16 C-AGENT-CLI T-060: Windows parent-console attach.
// END_CHANGE_SUMMARY

use crate::m020_cli::{CliInvocation, CliVerb};
use crate::m020_cli_endpoint::{self as endpoint, Descriptor};
use crate::m020_cli_proto::{
    diagnostic_line, negotiate, read_frame, render_human, write_frame, Envelope, ErrorCode, FrameError, Request,
    DEFAULT_TIMEOUT_MS, MAX_REQUEST_FRAME, MAX_RESPONSE_FRAME, PROTOCOL_MAX, PROTOCOL_MIN, TEXT_CAP_BYTES,
};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};

const POLL_INTERVAL_MS: u64 = 50;

// START_BLOCK_SEAMS
#[derive(Debug)]
pub enum ExchangeError {
    Timeout,
    Closed,
    TooLarge(usize),
    Io(String),
    Malformed(String),
}

/// One live connection to the app.
pub trait Channel {
    fn exchange(&mut self, request: &Request, deadline: Instant) -> Result<Envelope, ExchangeError>;
}

#[derive(Debug, PartialEq)]
pub enum DialFailure {
    /// No descriptor, a dead process, or a refused connection.
    NotRunning(String),
}

pub trait Deps {
    /// False in the store edition: the channel does not exist there.
    fn supported(&self) -> bool;
    fn dial(&self) -> Result<Box<dyn Channel>, DialFailure>;
    fn launch(&self) -> Result<(), String>;
    fn now(&self) -> Instant;
    fn sleep(&self, duration: Duration);
}

#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    pub stdout: String,
    pub stderr: Vec<String>,
    pub exit: i32,
}
// END_BLOCK_SEAMS

// START_BLOCK_PATHS
/// Resolve a path argument to absolute UTF-8 form against `cwd`. The client
/// never creates, reads or validates the file; a missing file is the app's
/// answer (exit 5).
pub fn resolve_path(path: &Path, cwd: &Path) -> Result<String, String> {
    let absolute = if path.is_absolute() { path.to_path_buf() } else { cwd.join(path) };
    std::fs::canonicalize(&absolute)
        .unwrap_or(absolute)
        .into_os_string()
        .into_string()
        .map(|resolved| strip_verbatim(&resolved))
        .map_err(|_| "path is not valid UTF-8".to_string())
}

/// Windows canonical paths carry the `\\?\` verbatim prefix; callers and the JSON
/// contract use the ordinary spelling (`D:\dir` or `\\server\share`).
pub fn strip_verbatim(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    if let Some(rest) = path.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\' {
            return rest.to_string();
        }
    }
    path.to_string()
}
// END_BLOCK_PATHS

// START_BLOCK_REQUEST_ARGS
fn request_args(verb: &CliVerb, text: bool, cwd: &Path) -> Result<Value, String> {
    Ok(match verb {
        CliVerb::Hello | CliVerb::Status | CliVerb::Workspaces | CliVerb::Docs => json!({}),
        CliVerb::Active => json!({ "text": text, "textCapBytes": TEXT_CAP_BYTES }),
        CliVerb::Open { path, line, heading, preview, focus } => json!({
            "path": resolve_path(path, cwd)?,
            "line": line,
            "heading": heading,
            "preview": preview,
            "focus": focus,
        }),
        CliVerb::Goto { document, line, heading, focus } => json!({
            "document": document,
            "line": line,
            "heading": heading,
            "focus": focus,
        }),
    })
}
// END_BLOCK_REQUEST_ARGS

fn next_request_id(counter: u32) -> String {
    format!("{:x}-{counter}", std::process::id())
}

fn remaining_ms(deadline: Instant, now: Instant) -> u64 {
    deadline.saturating_duration_since(now).as_millis() as u64
}

fn finish(invocation: &CliInvocation, envelope: Envelope, mut stderr: Vec<String>) -> Outcome {
    let exit = envelope.exit_code();
    let mut stdout = String::new();
    if invocation.json {
        stdout = envelope.to_json_line();
        if let Some(error) = envelope.error.as_ref() {
            stderr.push(diagnostic_line(&format!("error: {} ({})", error.message, error.code)));
            if !error.hint.is_empty() {
                stderr.push(diagnostic_line(&format!("hint: {}", error.hint)));
            }
        }
    } else if envelope.ok {
        stdout = render_human(&envelope);
    } else if let Some(error) = envelope.error.as_ref() {
        stderr.push(diagnostic_line(&format!("error: {}", error.message)));
        if !error.hint.is_empty() {
            stderr.push(diagnostic_line(&format!("hint: {}", error.hint)));
        }
    }
    Outcome { stdout, stderr, exit }
}

// START_BLOCK_EXECUTE
/// Run one invocation against `deps`. Never touches the process streams.
pub fn execute(invocation: &CliInvocation, deps: &dyn Deps, cwd: &Path) -> Outcome {
    let command = invocation.verb.name();
    let mut notes: Vec<String> = Vec::new();
    let verbose = invocation.verbose;
    macro_rules! note {
        ($message:expr) => {
            if verbose {
                notes.push(diagnostic_line(&$message));
            }
        };
    }

    if !deps.supported() {
        return finish(
            invocation,
            Envelope::failure(
                command,
                ErrorCode::NotSupported,
                "mark cli is not supported in the App Store edition of Mark",
                "Use the DMG or Homebrew edition to drive Mark from a terminal.",
            ),
            notes,
        );
    }

    let args = match request_args(&invocation.verb, invocation.text, cwd) {
        Ok(args) => args,
        Err(message) => return finish(invocation, Envelope::failure(command, ErrorCode::Usage, message, ""), notes),
    };

    let timeout = Duration::from_millis(invocation.timeout.unwrap_or(DEFAULT_TIMEOUT_MS));
    let deadline = deps.now() + timeout;
    let client_range = invocation.protocol.map_or((PROTOCOL_MIN, PROTOCOL_MAX), |wanted| (wanted, wanted));

    // START_BLOCK_CONNECT_OR_LAUNCH
    let mut launched = false;
    let mut last_failure;
    let mut channel = loop {
        match deps.dial() {
            Ok(channel) => break channel,
            Err(DialFailure::NotRunning(reason)) => last_failure = reason,
        }
        if invocation.no_launch {
            return finish(
                invocation,
                Envelope::failure(command, ErrorCode::Unavailable, format!("Mark is not reachable: {last_failure}"), "Run without --no-launch to start Mark."),
                notes,
            );
        }
        if !launched {
            note!("Mark is not running; launching it");
            if let Err(reason) = deps.launch() {
                return finish(
                    invocation,
                    Envelope::failure(command, ErrorCode::Unavailable, format!("could not launch Mark: {reason}"), "Start Mark manually and retry."),
                    notes,
                );
            }
            launched = true;
        }
        if deps.now() >= deadline {
            return finish(
                invocation,
                Envelope::failure(command, ErrorCode::Unavailable, format!("Mark did not publish its channel in time: {last_failure}"), "Raise --timeout or check that Mark can start."),
                notes,
            );
        }
        deps.sleep(Duration::from_millis(POLL_INTERVAL_MS));
    };
    // END_BLOCK_CONNECT_OR_LAUNCH

    let mut counter = 0u32;
    let exchange = |channel: &mut Box<dyn Channel>, request: Request, window: Option<String>| -> Result<Envelope, Envelope> {
        match channel.exchange(&request, deadline) {
            Ok(envelope) => Ok(envelope.with_window(window)),
            Err(ExchangeError::Timeout) => Err(Envelope::failure(command, ErrorCode::Timeout, "Mark did not answer in time", "Raise --timeout.")),
            Err(ExchangeError::TooLarge(size)) => Err(Envelope::failure(command, ErrorCode::Failure, format!("a frame of {size} bytes exceeded the limit"), "")),
            Err(ExchangeError::Closed) => Err(Envelope::failure(command, ErrorCode::Failure, "Mark closed the connection", "")),
            Err(ExchangeError::Io(message)) | Err(ExchangeError::Malformed(message)) => {
                Err(Envelope::failure(command, ErrorCode::Failure, format!("channel error: {message}"), ""))
            }
        }
    };

    // START_BLOCK_HELLO
    counter += 1;
    let hello = Request {
        id: next_request_id(counter),
        command: "hello".into(),
        args: json!({}),
        window: None,
        timeout_ms: remaining_ms(deadline, deps.now()),
        protocol: 0,
        protocol_min: client_range.0,
        protocol_max: client_range.1,
        client_version: env!("CARGO_PKG_VERSION").into(),
    };
    let hello_answer = match exchange(&mut channel, hello, None) {
        Ok(envelope) => envelope,
        Err(envelope) => return finish(invocation, envelope, notes),
    };
    if !hello_answer.ok {
        return finish(invocation, hello_answer, notes);
    }
    let result = hello_answer.result.clone().unwrap_or(Value::Null);
    let app_range = (
        result.get("protocolMin").and_then(Value::as_u64).unwrap_or(0) as u32,
        result.get("protocolMax").and_then(Value::as_u64).unwrap_or(0) as u32,
    );
    let Some(protocol) = result.get("protocol").and_then(Value::as_u64).map(|value| value as u32).filter(|p| negotiate(client_range, app_range) == Some(*p)) else {
        return finish(
            invocation,
            Envelope::failure(
                command,
                ErrorCode::ProtocolMismatch,
                format!("no common protocol: client {}-{}, app {}-{}", client_range.0, client_range.1, app_range.0, app_range.1),
                "Update Mark or this command so the protocol ranges overlap.",
            ),
            notes,
        );
    };
    note!(format!("protocol {protocol}"));
    if matches!(invocation.verb, CliVerb::Hello) {
        return finish(invocation, hello_answer, notes);
    }
    // END_BLOCK_HELLO

    counter += 1;
    let request = Request {
        id: next_request_id(counter),
        command: command.to_string(),
        args,
        window: invocation.window.clone(),
        timeout_ms: remaining_ms(deadline, deps.now()),
        protocol,
        protocol_min: 0,
        protocol_max: 0,
        client_version: env!("CARGO_PKG_VERSION").into(),
    };
    match exchange(&mut channel, request, None) {
        Ok(envelope) => finish(invocation, envelope, notes),
        Err(envelope) => finish(invocation, envelope, notes),
    }
}
// END_BLOCK_EXECUTE

// START_BLOCK_REAL_DEPS
struct SocketChannel {
    stream: Option<Box<dyn endpoint::Stream>>,
}

impl Channel for SocketChannel {
    fn exchange(&mut self, request: &Request, deadline: Instant) -> Result<Envelope, ExchangeError> {
        // Blocking streams have no portable read timeout (named pipes are files),
        // so the exchange runs on a helper thread and the deadline is enforced
        // here. A timed-out helper dies with the process.
        let Some(mut stream) = self.stream.take() else {
            return Err(ExchangeError::Closed);
        };
        let request = request.clone();
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let outcome = write_frame(&mut stream, &request, MAX_REQUEST_FRAME)
                .map_err(|error| match error {
                    FrameError::TooLarge(size) => ExchangeError::TooLarge(size),
                    other => ExchangeError::Io(format!("{other:?}")),
                })
                .and_then(|_| {
                    read_frame::<_, Envelope>(&mut stream, MAX_RESPONSE_FRAME).map_err(|error| match error {
                        FrameError::Closed => ExchangeError::Closed,
                        FrameError::TooLarge(size) => ExchangeError::TooLarge(size),
                        FrameError::Malformed(message) => ExchangeError::Malformed(message),
                        FrameError::Io(error) => ExchangeError::Io(error.to_string()),
                    })
                });
            let _ = sender.send((outcome, stream));
        });
        let wait = deadline.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(wait) {
            Ok((outcome, stream)) => {
                self.stream = Some(stream);
                outcome
            }
            Err(_) => Err(ExchangeError::Timeout),
        }
    }
}

pub struct RealDeps {
    data_root: std::path::PathBuf,
}

impl RealDeps {
    pub fn new(data_root: std::path::PathBuf) -> RealDeps {
        RealDeps { data_root }
    }
}

impl Deps for RealDeps {
    fn supported(&self) -> bool {
        !cfg!(feature = "app-store")
    }

    fn dial(&self) -> Result<Box<dyn Channel>, DialFailure> {
        let descriptor: Descriptor =
            endpoint::read_descriptor(&self.data_root).ok_or_else(|| DialFailure::NotRunning("no descriptor".into()))?;
        if !endpoint::is_pid_alive(descriptor.pid) {
            return Err(DialFailure::NotRunning(format!("stale descriptor (pid {} is gone)", descriptor.pid)));
        }
        let stream = endpoint::connect(&descriptor).map_err(|error| DialFailure::NotRunning(format!("connect failed: {error}")))?;
        Ok(Box::new(SocketChannel { stream: Some(stream) }))
    }

    fn launch(&self) -> Result<(), String> {
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let build = |extra_flags: u32| {
            let mut command = std::process::Command::new(&executable);
            // All three streams are detached: an inherited stdout pipe would keep a
            // `mark cli --json | tool` pipeline open for as long as the app runs.
            command.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                let _ = extra_flags;
                command.process_group(0);
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP, plus whatever the caller asks for.
                command.creation_flags(0x0000_0008 | 0x0000_0200 | extra_flags);
            }
            command
        };
        // Windows: a caller that waits on its whole process tree (a job object, as PowerShell's
        // Start-Process -Wait does) would otherwise wait for the app to exit. Leave the job
        // when the job allows it; fall back to staying inside it when it does not.
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        disinherit_standard_handles();
        if cfg!(windows) {
            if let Ok(child) = build(CREATE_BREAKAWAY_FROM_JOB).spawn() {
                drop(child);
                return Ok(());
            }
        }
        build(0).spawn().map(drop).map_err(|error| error.to_string())
    }

    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
}
// END_BLOCK_REAL_DEPS

// START_BLOCK_HANDLE_INHERITANCE
/// Windows creates child processes with handle inheritance on, so the redirected standard
/// handles of this process (a pipe into `jq`, a file) would be inherited by the launched app
/// even though its own standard streams are null, and the caller's pipeline or file would stay
/// open until the app exits. Mark them non-inheritable before the launch; this process is about
/// to print and exit and does not need them to be inheritable.
#[cfg(windows)]
fn disinherit_standard_handles() {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    // SAFETY: documented Win32 calls on this process's own standard handles.
    unsafe {
        for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            let handle = GetStdHandle(which);
            if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
                SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

#[cfg(not(windows))]
fn disinherit_standard_handles() {}
// END_BLOCK_HANDLE_INHERITANCE

// START_BLOCK_CONSOLE
/// Windows: the release binary uses the GUI subsystem and starts without a
/// console. Attach to the parent's console and bind any standard handle that
/// is not already redirected, so stdout and stderr reach the caller.
#[cfg(windows)]
pub fn attach_parent_console() {
    use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::Console::{AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE};
    // SAFETY: documented Win32 console calls with valid arguments; the opened
    // CONOUT$ handle is intentionally kept for the life of the process.
    unsafe {
        let attached = AttachConsole(ATTACH_PARENT_PROCESS) != 0;
        if !attached {
            return;
        }
        let conout: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
        for which in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            let current = GetStdHandle(which);
            if current.is_null() || current == INVALID_HANDLE_VALUE {
                let handle = CreateFileW(conout.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
                if handle != INVALID_HANDLE_VALUE {
                    SetStdHandle(which, handle);
                }
            }
        }
    }
}

#[cfg(not(windows))]
pub fn attach_parent_console() {}
// END_BLOCK_CONSOLE

/// Process entry for `mark cli ...`: returns the exit status.
pub fn run(argv: Vec<std::ffi::OsString>, data_root: Option<std::path::PathBuf>) -> i32 {
    use std::io::Write;
    attach_parent_console();
    let invocation = match crate::m020_cli::parse_cli(argv) {
        Ok(invocation) => invocation,
        Err(error) => {
            // clap prints help/version to stdout (exit 0) and usage errors to stderr (exit 2).
            let code = error.exit_code();
            let _ = error.print();
            return code;
        }
    };
    let cwd = std::env::current_dir().unwrap_or_default();
    let outcome = match data_root {
        Some(root) => execute(&invocation, &RealDeps::new(root), &cwd),
        None => finish(
            &invocation,
            Envelope::failure(invocation.verb.name(), ErrorCode::Failure, "the application data directory is unavailable", ""),
            Vec::new(),
        ),
    };
    let mut stderr = std::io::stderr().lock();
    for line in &outcome.stderr {
        let _ = stderr.write_all(line.as_bytes());
    }
    let _ = stderr.flush();
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(outcome.stdout.as_bytes());
    let _ = stdout.flush();
    outcome.exit
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::m020_cli::parse_cli;
    use crate::m020_cli_proto::object;
    use std::cell::{Cell, RefCell};

    struct FakeChannel {
        script: Vec<Result<Envelope, ExchangeError>>,
        seen: std::rc::Rc<RefCell<Vec<Request>>>,
    }

    impl Channel for FakeChannel {
        fn exchange(&mut self, request: &Request, _deadline: Instant) -> Result<Envelope, ExchangeError> {
            self.seen.borrow_mut().push(request.clone());
            self.script.remove(0)
        }
    }

    struct FakeDeps {
        supported: bool,
        running: Cell<bool>,
        launch_result: Result<(), String>,
        launches: Cell<u32>,
        becomes_ready_after: u32,
        dials: Cell<u32>,
        script: RefCell<Option<Vec<Result<Envelope, ExchangeError>>>>,
        seen: std::rc::Rc<RefCell<Vec<Request>>>,
        clock: Cell<Instant>,
    }

    impl FakeDeps {
        fn new(script: Vec<Result<Envelope, ExchangeError>>) -> FakeDeps {
            FakeDeps {
                supported: true,
                running: Cell::new(true),
                launch_result: Ok(()),
                launches: Cell::new(0),
                becomes_ready_after: 0,
                dials: Cell::new(0),
                script: RefCell::new(Some(script)),
                seen: Default::default(),
                clock: Cell::new(Instant::now()),
            }
        }
    }

    impl Deps for FakeDeps {
        fn supported(&self) -> bool {
            self.supported
        }
        fn dial(&self) -> Result<Box<dyn Channel>, DialFailure> {
            self.dials.set(self.dials.get() + 1);
            if !self.running.get() && !(self.launches.get() > 0 && self.dials.get() > self.becomes_ready_after) {
                return Err(DialFailure::NotRunning("no descriptor".into()));
            }
            let script = self.script.borrow_mut().take().expect("one connection");
            Ok(Box::new(FakeChannel { script, seen: self.seen.clone() }))
        }
        fn launch(&self) -> Result<(), String> {
            self.launches.set(self.launches.get() + 1);
            self.launch_result.clone()
        }
        fn now(&self) -> Instant {
            self.clock.get()
        }
        fn sleep(&self, duration: Duration) {
            self.clock.set(self.clock.get() + duration);
        }
    }

    fn hello_ok(min: u32, max: u32, chosen: u32) -> Result<Envelope, ExchangeError> {
        Ok(Envelope::success(
            "hello",
            None,
            object(vec![("protocol", json!(chosen)), ("protocolMin", json!(min)), ("protocolMax", json!(max)), ("appVersion", json!("9.9.9")), ("edition", json!("desktop")), ("platform", json!("test"))]),
        ))
    }

    fn argv(args: &[&str]) -> CliInvocation {
        let mut full = vec!["mark", "cli"];
        full.extend_from_slice(args);
        parse_cli(full).unwrap()
    }

    #[test]
    fn verbatim_prefixes_are_stripped_and_other_paths_are_untouched() {
        assert_eq!(strip_verbatim(r"\\?\D:\dir\a.md"), r"D:\dir\a.md");
        assert_eq!(strip_verbatim(r"\\?\UNC\server\share\a.md"), r"\\server\share\a.md");
        assert_eq!(strip_verbatim(r"\\?\Volume{1234}\a.md"), r"\\?\Volume{1234}\a.md");
        assert_eq!(strip_verbatim("/Users/me/a.md"), "/Users/me/a.md");
        assert_eq!(strip_verbatim(r"C:\x"), r"C:\x");
    }

    #[test]
    fn hello_prints_one_json_object_and_nothing_else() {
        let deps = FakeDeps::new(vec![hello_ok(1, 1, 1)]);
        let outcome = execute(&argv(&["hello", "--json"]), &deps, Path::new("/"));
        assert_eq!(outcome.exit, 0);
        assert!(outcome.stderr.is_empty());
        assert_eq!(outcome.stdout.matches('\n').count(), 1);
        let value: Value = serde_json::from_str(outcome.stdout.trim_end()).unwrap();
        assert_eq!(value["command"], "hello");
        assert_eq!(value["result"]["appVersion"], "9.9.9");
    }

    #[test]
    fn request_follows_hello_with_the_negotiated_protocol_and_absolute_path() {
        let deps = FakeDeps::new(vec![hello_ok(1, 3, 1), Ok(Envelope::success("open", Some("main".into()), json!({"documentId": "d1", "created": true})))]);
        let outcome = execute(&argv(&["open", "rel/a.md", "--line", "7", "--json", "--window", "main"]), &deps, Path::new("/work"));
        assert_eq!(outcome.exit, 0);
        let seen = deps.seen.borrow();
        assert_eq!(seen[0].command, "hello");
        assert_eq!((seen[0].protocol_min, seen[0].protocol_max), (PROTOCOL_MIN, PROTOCOL_MAX));
        assert_eq!(seen[1].command, "open");
        assert_eq!(seen[1].protocol, 1);
        assert_eq!(seen[1].window.as_deref(), Some("main"));
        // Platform-neutral: the client joins with the platform separator.
        assert_eq!(seen[1].args["path"], Path::new("/work").join("rel/a.md").to_string_lossy().as_ref());
        assert_eq!(seen[1].args["line"], 7);
    }

    #[test]
    fn no_protocol_overlap_exits_6_with_both_ranges() {
        let deps = FakeDeps::new(vec![hello_ok(5, 6, 0)]);
        let outcome = execute(&argv(&["docs", "--json"]), &deps, Path::new("/"));
        assert_eq!(outcome.exit, 6);
        let value: Value = serde_json::from_str(outcome.stdout.trim_end()).unwrap();
        let message = value["error"]["message"].as_str().unwrap();
        assert!(message.contains("client 1-1") && message.contains("app 5-6"), "{message}");
        assert_eq!(outcome.stderr.len(), 2, "message and hint on stderr");
    }

    #[test]
    fn protocol_flag_pins_the_offered_range() {
        let deps = FakeDeps::new(vec![hello_ok(1, 1, 1)]);
        let outcome = execute(&argv(&["hello", "--protocol", "2"]), &deps, Path::new("/"));
        assert_eq!(outcome.exit, 6);
        assert_eq!((deps.seen.borrow()[0].protocol_min, deps.seen.borrow()[0].protocol_max), (2, 2));
    }

    #[test]
    fn app_error_maps_to_its_exit_code_and_human_mode_keeps_stdout_empty() {
        let failure = Envelope::failure("goto", ErrorCode::NotFound, "no such heading", "run docs");
        let deps = FakeDeps::new(vec![hello_ok(1, 1, 1), Ok(failure)]);
        let outcome = execute(&argv(&["goto", "--heading", "Nope"]), &deps, Path::new("/"));
        assert_eq!(outcome.exit, 5);
        assert_eq!(outcome.stdout, "");
        assert!(outcome.stderr.iter().all(|line| line.starts_with("mark-cli: ") && line.matches('\n').count() == 1));
    }

    #[test]
    fn json_failure_still_prints_the_error_object_on_stdout() {
        let failure = Envelope::failure("active", ErrorCode::Busy, "renderer not ready", "retry");
        let deps = FakeDeps::new(vec![hello_ok(1, 1, 1), Ok(failure)]);
        let outcome = execute(&argv(&["active", "--json"]), &deps, Path::new("/"));
        assert_eq!(outcome.exit, 9);
        let value: Value = serde_json::from_str(outcome.stdout.trim_end()).unwrap();
        assert_eq!(value["error"]["code"], "busy");
        assert!(outcome.stderr[0].starts_with("mark-cli: "));
    }

    #[test]
    fn a_connected_app_that_does_not_answer_exits_4() {
        let deps = FakeDeps::new(vec![hello_ok(1, 1, 1), Err(ExchangeError::Timeout)]);
        assert_eq!(execute(&argv(&["docs"]), &deps, Path::new("/")).exit, 4);
    }

    #[test]
    fn closed_app_is_launched_and_then_served() {
        let mut deps = FakeDeps::new(vec![hello_ok(1, 1, 1), Ok(Envelope::success("status", None, json!({"windows": []})))]);
        deps.running.set(false);
        deps.becomes_ready_after = 3;
        let outcome = execute(&argv(&["status", "--json"]), &deps, Path::new("/"));
        assert_eq!(outcome.exit, 0, "{:?}", outcome.stderr);
        assert_eq!(deps.launches.get(), 1, "launched exactly once");
    }

    #[test]
    fn no_launch_exits_3_without_launching() {
        let deps = FakeDeps::new(vec![]);
        deps.running.set(false);
        let outcome = execute(&argv(&["status", "--no-launch", "--json"]), &deps, Path::new("/"));
        assert_eq!(outcome.exit, 3);
        assert_eq!(deps.launches.get(), 0);
    }

    #[test]
    fn launch_failure_and_never_ready_both_exit_3() {
        let mut failing = FakeDeps::new(vec![]);
        failing.running.set(false);
        failing.launch_result = Err("spawn failed".into());
        assert_eq!(execute(&argv(&["status"]), &failing, Path::new("/")).exit, 3);

        let mut never = FakeDeps::new(vec![]);
        never.running.set(false);
        never.becomes_ready_after = u32::MAX;
        let outcome = execute(&argv(&["status", "--timeout", "300"]), &never, Path::new("/"));
        assert_eq!(outcome.exit, 3);
        assert_eq!(never.launches.get(), 1, "the app is launched once and left running");
    }

    #[test]
    fn store_edition_answers_exit_7_without_connecting() {
        let mut deps = FakeDeps::new(vec![]);
        deps.supported = false;
        let outcome = execute(&argv(&["hello", "--json"]), &deps, Path::new("/"));
        assert_eq!(outcome.exit, 7);
        assert_eq!(deps.dials.get(), 0);
        assert_eq!(deps.launches.get(), 0);
    }

    #[test]
    fn verbose_adds_prefixed_diagnostics_only_to_stderr() {
        let deps = FakeDeps::new(vec![hello_ok(1, 1, 1)]);
        let outcome = execute(&argv(&["hello", "--json", "-v"]), &deps, Path::new("/"));
        assert_eq!(outcome.exit, 0);
        assert!(outcome.stderr.iter().any(|line| line == "mark-cli: protocol 1\n"));
        assert!(!outcome.stdout.contains("mark-cli:"));
    }

    #[test]
    fn active_asks_for_text_only_when_requested() {
        let deps = FakeDeps::new(vec![hello_ok(1, 1, 1), Ok(Envelope::success("active", None, json!({"document": null})))]);
        execute(&argv(&["active"]), &deps, Path::new("/"));
        assert_eq!(deps.seen.borrow()[1].args["text"], false);
        let deps = FakeDeps::new(vec![hello_ok(1, 1, 1), Ok(Envelope::success("active", None, json!({"document": null})))]);
        execute(&argv(&["active", "--text"]), &deps, Path::new("/"));
        assert_eq!(deps.seen.borrow()[1].args["text"], true);
        assert_eq!(deps.seen.borrow()[1].args["textCapBytes"], TEXT_CAP_BYTES);
    }

    #[cfg(unix)]
    mod socket {
        use super::*;
        use std::os::unix::net::UnixStream;

        fn serve_one(mut server: UnixStream, answer: impl FnOnce(&Request) -> Option<Envelope> + Send + 'static) {
            std::thread::spawn(move || {
                let request: Request = read_frame(&mut server, MAX_REQUEST_FRAME).unwrap();
                if let Some(envelope) = answer(&request) {
                    write_frame(&mut server, &envelope, MAX_RESPONSE_FRAME).unwrap();
                } else {
                    std::thread::sleep(Duration::from_millis(400));
                }
            });
        }

        #[test]
        fn socket_channel_round_trips_a_frame() {
            let (client, server) = UnixStream::pair().unwrap();
            serve_one(server, |request| Some(Envelope::success(&request.command, None, json!({"echo": request.id}))));
            let mut channel = SocketChannel { stream: Some(Box::new(client)) };
            let request = Request { id: "r1".into(), command: "status".into(), args: json!({}), window: None, timeout_ms: 1000, protocol: 1, protocol_min: 0, protocol_max: 0, client_version: String::new() };
            let envelope = channel.exchange(&request, Instant::now() + Duration::from_secs(2)).unwrap();
            assert_eq!(envelope.result.unwrap()["echo"], "r1");
        }

        #[test]
        fn socket_channel_times_out_on_a_silent_peer() {
            let (client, server) = UnixStream::pair().unwrap();
            serve_one(server, |_| None);
            let mut channel = SocketChannel { stream: Some(Box::new(client)) };
            let request = Request { id: "r1".into(), command: "status".into(), args: json!({}), window: None, timeout_ms: 100, protocol: 1, protocol_min: 0, protocol_max: 0, client_version: String::new() };
            let result = channel.exchange(&request, Instant::now() + Duration::from_millis(100));
            assert!(matches!(result, Err(ExchangeError::Timeout)));
        }
    }
}
