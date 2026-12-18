// FILE: src-tauri/src/m020_cli_proto.rs
// VERSION: 1.0.0
// START_MODULE_CONTRACT
//   PURPOSE: M-020 wire contract of `mark cli`: the versioned response envelope,
//            the exit-code table, the request frame, the length-prefixed frame
//            codec with bounded sizes, protocol negotiation and the human-mode
//            renderer derived from the same result object.
//   SCOPE:   Pure data and codec. No sockets, no Tauri, no filesystem. Shared by
//            the client (m020_cli_client) and the app-side channel (m001_cli_channel).
//   DEPENDS: serde, serde_json.
//   LINKS:   .grace/changes/archive/C-AGENT-CLI/spec.xml R-2, R-3, R-4, R-9, R-12;
//            .grace/graph runtime M-020; .grace/verification runtime V-M-020.
//   ROLE:    RUNTIME
//   MAP_MODE: EXPORTS
// END_MODULE_CONTRACT
//
// START_MODULE_MAP
//   SCHEMA - response schema version (additive changes keep it)
//   PROTOCOL_MIN / PROTOCOL_MAX - protocol range this build speaks
//   DEFAULT_TIMEOUT_MS / TEXT_CAP_BYTES / MAX_*_FRAME - owner-visible limits
//   ErrorCode - failure kinds with their stable string codes and exit codes
//   Envelope / ErrorBody - the one response object
//   Request - the one request frame
//   negotiate - highest common protocol of two inclusive ranges
//   write_frame / read_frame - length-prefixed JSON codec
//   render_human - human text derived from the result object
// END_MODULE_MAP
//
// START_CHANGE_SUMMARY
//   - 2026-12-16 C-AGENT-CLI T-010: initial contract.
// END_CHANGE_SUMMARY

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Write};

// START_BLOCK_CONSTANTS
/// Response schema version. Field names are stable within a schema version.
pub const SCHEMA: u32 = 1;
/// Lowest protocol this build speaks.
pub const PROTOCOL_MIN: u32 = 1;
/// Highest protocol this build speaks.
pub const PROTOCOL_MAX: u32 = 1;
/// Per-invocation deadline when --timeout is absent.
pub const DEFAULT_TIMEOUT_MS: u64 = 20_000;
/// Buffer text returned by `active --text` is cut at this many UTF-8 bytes
/// (on a character boundary) and `truncated` is set. Owner-visible constant.
pub const TEXT_CAP_BYTES: usize = 262_144;
/// Largest request frame the app accepts.
pub const MAX_REQUEST_FRAME: usize = 64 * 1024;
/// Largest response frame the client accepts.
pub const MAX_RESPONSE_FRAME: usize = 4 * 1024 * 1024;
/// Prefix of every stderr diagnostic line.
pub const DIAGNOSTIC_PREFIX: &str = "mark-cli:";
// END_BLOCK_CONSTANTS

// START_BLOCK_ERROR_CODES
/// Failure kinds. The string form is the `error.code` of the envelope; the
/// number is the process exit status (spec R-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    Failure,
    Usage,
    Unavailable,
    Timeout,
    NotFound,
    ProtocolMismatch,
    NotSupported,
    WindowNotFound,
    Busy,
}

impl ErrorCode {
    pub const ALL: [ErrorCode; 9] = [
        ErrorCode::Failure,
        ErrorCode::Usage,
        ErrorCode::Unavailable,
        ErrorCode::Timeout,
        ErrorCode::NotFound,
        ErrorCode::ProtocolMismatch,
        ErrorCode::NotSupported,
        ErrorCode::WindowNotFound,
        ErrorCode::Busy,
    ];

    pub fn exit_code(self) -> i32 {
        match self {
            ErrorCode::Failure => 1,
            ErrorCode::Usage => 2,
            ErrorCode::Unavailable => 3,
            ErrorCode::Timeout => 4,
            ErrorCode::NotFound => 5,
            ErrorCode::ProtocolMismatch => 6,
            ErrorCode::NotSupported => 7,
            ErrorCode::WindowNotFound => 8,
            ErrorCode::Busy => 9,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::Failure => "failure",
            ErrorCode::Usage => "usage",
            ErrorCode::Unavailable => "unavailable",
            ErrorCode::Timeout => "timeout",
            ErrorCode::NotFound => "not_found",
            ErrorCode::ProtocolMismatch => "protocol_mismatch",
            ErrorCode::NotSupported => "not_supported",
            ErrorCode::WindowNotFound => "window_not_found",
            ErrorCode::Busy => "busy",
        }
    }

    pub fn parse(code: &str) -> Option<ErrorCode> {
        ErrorCode::ALL.into_iter().find(|candidate| candidate.as_str() == code)
    }
}
// END_BLOCK_ERROR_CODES

// START_BLOCK_ENVELOPE
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub code: String,
    pub message: String,
    pub hint: String,
}

/// The one response object (spec R-2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub schema: u32,
    pub ok: bool,
    pub command: String,
    #[serde(rename = "windowId", default, skip_serializing_if = "Option::is_none")]
    pub window_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBody>,
}

impl Envelope {
    pub fn success(command: &str, window_id: Option<String>, result: Value) -> Envelope {
        Envelope {
            schema: SCHEMA,
            ok: true,
            command: command.to_string(),
            window_id,
            result: Some(result),
            error: None,
        }
    }

    pub fn failure(command: &str, code: ErrorCode, message: impl Into<String>, hint: impl Into<String>) -> Envelope {
        Envelope {
            schema: SCHEMA,
            ok: false,
            command: command.to_string(),
            window_id: None,
            result: None,
            error: Some(ErrorBody { code: code.as_str().to_string(), message: message.into(), hint: hint.into() }),
        }
    }

    pub fn with_window(mut self, window_id: Option<String>) -> Envelope {
        if window_id.is_some() {
            self.window_id = window_id;
        }
        self
    }

    /// Process exit status for this envelope.
    pub fn exit_code(&self) -> i32 {
        if self.ok {
            return 0;
        }
        self.error
            .as_ref()
            .and_then(|error| ErrorCode::parse(&error.code))
            .map(ErrorCode::exit_code)
            .unwrap_or(1)
    }

    /// Exactly one JSON object followed by a newline.
    pub fn to_json_line(&self) -> String {
        let mut line = serde_json::to_string(self).unwrap_or_else(|_| "{\"schema\":1,\"ok\":false}".into());
        line.push('\n');
        line
    }
}
// END_BLOCK_ENVELOPE

// START_BLOCK_REQUEST
/// One request frame. Protocol fields apply to `hello`; every other command
/// carries the protocol that `hello` selected.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: String,
    pub command: String,
    #[serde(default)]
    pub args: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
    #[serde(rename = "timeoutMs", default)]
    pub timeout_ms: u64,
    #[serde(default)]
    pub protocol: u32,
    #[serde(rename = "protocolMin", default)]
    pub protocol_min: u32,
    #[serde(rename = "protocolMax", default)]
    pub protocol_max: u32,
    #[serde(rename = "clientVersion", default)]
    pub client_version: String,
}

/// Highest protocol inside both inclusive ranges, if any.
pub fn negotiate(client: (u32, u32), app: (u32, u32)) -> Option<u32> {
    let high = client.1.min(app.1);
    let low = client.0.max(app.0);
    (client.0 <= client.1 && app.0 <= app.1 && low <= high).then_some(high)
}
// END_BLOCK_REQUEST

// START_BLOCK_FRAME_CODEC
#[derive(Debug)]
pub enum FrameError {
    /// The peer closed the stream before a frame started.
    Closed,
    TooLarge(usize),
    Io(std::io::Error),
    Malformed(String),
}

/// Write one frame: 4-byte big-endian length then the JSON body.
pub fn write_frame<W: Write>(writer: &mut W, value: &impl Serialize, limit: usize) -> Result<(), FrameError> {
    let body = serde_json::to_vec(value).map_err(|error| FrameError::Malformed(error.to_string()))?;
    if body.len() > limit {
        return Err(FrameError::TooLarge(body.len()));
    }
    let mut frame = Vec::with_capacity(body.len() + 4);
    frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
    frame.extend_from_slice(&body);
    writer.write_all(&frame).and_then(|_| writer.flush()).map_err(FrameError::Io)
}

/// Read one frame. A declared length above `limit` is refused before the body
/// is read, so an oversize frame never allocates.
pub fn read_frame<R: Read, T: for<'de> Deserialize<'de>>(reader: &mut R, limit: usize) -> Result<T, FrameError> {
    let mut header = [0u8; 4];
    match reader.read(&mut header[..1]) {
        Ok(0) => return Err(FrameError::Closed),
        Ok(_) => {}
        Err(error) => return Err(FrameError::Io(error)),
    }
    reader.read_exact(&mut header[1..]).map_err(FrameError::Io)?;
    let length = u32::from_be_bytes(header) as usize;
    if length > limit {
        return Err(FrameError::TooLarge(length));
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).map_err(FrameError::Io)?;
    serde_json::from_slice(&body).map_err(|error| FrameError::Malformed(error.to_string()))
}
// END_BLOCK_FRAME_CODEC

// START_BLOCK_HUMAN_RENDER
fn text_of(value: &Value) -> String {
    match value {
        Value::Null => "-".into(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn field(value: &Value, name: &str) -> String {
    value.get(name).map(text_of).unwrap_or_else(|| "-".into())
}

fn document_line(document: &Value) -> String {
    let mut flags = Vec::new();
    for (key, label) in [("active", "active"), ("dirty", "dirty"), ("preview", "preview"), ("readOnly", "read-only"), ("missingOnDisk", "missing")] {
        if document.get(key).and_then(Value::as_bool) == Some(true) {
            flags.push(label);
        }
    }
    let flags = if flags.is_empty() { String::new() } else { format!(" [{}]", flags.join(", ")) };
    let path = match document.get("path") {
        Some(Value::String(path)) => path.clone(),
        _ => format!("(untitled) {}", field(document, "title")),
    };
    format!("{}  {}{}", field(document, "documentId"), path, flags)
}

/// Human text for a successful envelope. It is derived from the same result
/// object and never carries information the JSON lacks.
pub fn render_human(envelope: &Envelope) -> String {
    let Some(result) = envelope.result.as_ref() else {
        return String::new();
    };
    let mut lines: Vec<String> = Vec::new();
    match envelope.command.as_str() {
        "hello" => {
            lines.push(format!("Mark {} ({}, {})", field(result, "appVersion"), field(result, "edition"), field(result, "platform")));
            lines.push(format!("protocol {}", field(result, "protocol")));
        }
        "status" => {
            lines.push(format!("Mark {} pid {} ({})", field(result, "appVersion"), field(result, "pid"), field(result, "edition")));
            for window in result.get("windows").and_then(Value::as_array).into_iter().flatten() {
                let default = window.get("default").and_then(Value::as_bool) == Some(true);
                lines.push(format!("{}{}{}", field(window, "windowId"), if default { " (default)" } else { "" }, if window.get("ready").and_then(Value::as_bool) == Some(true) { "" } else { " (starting)" }));
            }
        }
        "workspaces" => {
            for root in result.get("roots").and_then(Value::as_array).into_iter().flatten() {
                let missing = if root.get("exists").and_then(Value::as_bool) == Some(false) { " (missing)" } else { "" };
                lines.push(format!("{}  {}{}", field(root, "name"), field(root, "path"), missing));
            }
        }
        "docs" => {
            for window in result.get("windows").and_then(Value::as_array).into_iter().flatten() {
                lines.push(format!("{}:", field(window, "windowId")));
                for document in window.get("documents").and_then(Value::as_array).into_iter().flatten() {
                    lines.push(format!("  {}", document_line(document)));
                }
            }
        }
        "active" => match result.get("document") {
            Some(document) if !document.is_null() => {
                lines.push(document_line(document));
                if let Some(cursor) = document.get("cursor") {
                    lines.push(format!("cursor {}:{}", field(cursor, "line"), field(cursor, "column")));
                }
                if let Some(text) = document.get("text").and_then(Value::as_str) {
                    lines.push(text.to_string());
                }
            }
            _ => lines.push("no active document".into()),
        },
        "open" | "goto" => {
            lines.push(format!("{}{}", field(result, "documentId"), if result.get("created").and_then(Value::as_bool) == Some(true) { " (opened)" } else { "" }));
            if let Some(cursor) = result.get("cursor") {
                lines.push(format!("cursor {}:{}", field(cursor, "line"), field(cursor, "column")));
            }
        }
        _ => lines.push(serde_json::to_string_pretty(result).unwrap_or_default()),
    }
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

/// Diagnostic line for stderr: single line, prefixed, no document text.
pub fn diagnostic_line(message: &str) -> String {
    let single: String = message.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
    format!("{DIAGNOSTIC_PREFIX} {single}\n")
}
// END_BLOCK_HUMAN_RENDER

/// Test convenience: a JSON object from pairs.
#[cfg(test)]
pub fn object(pairs: Vec<(&str, Value)>) -> Value {
    let mut map = serde_json::Map::new();
    for (key, value) in pairs {
        map.insert(key.to_string(), value);
    }
    Value::Object(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exit_code_table_is_pinned() {
        let table: Vec<(&str, i32)> = ErrorCode::ALL.iter().map(|code| (code.as_str(), code.exit_code())).collect();
        assert_eq!(
            table,
            vec![
                ("failure", 1),
                ("usage", 2),
                ("unavailable", 3),
                ("timeout", 4),
                ("not_found", 5),
                ("protocol_mismatch", 6),
                ("not_supported", 7),
                ("window_not_found", 8),
                ("busy", 9),
            ]
        );
        for code in ErrorCode::ALL {
            assert_eq!(ErrorCode::parse(code.as_str()), Some(code));
        }
        assert_eq!(ErrorCode::parse("nope"), None);
    }

    #[test]
    fn success_envelope_serializes_the_pinned_fields() {
        let envelope = Envelope::success("docs", Some("main".into()), json!({"windows": []}));
        let line = envelope.to_json_line();
        assert!(line.ends_with('\n') && line.matches('\n').count() == 1);
        let value: Value = serde_json::from_str(line.trim_end()).unwrap();
        assert_eq!(value["schema"], 1);
        assert_eq!(value["ok"], true);
        assert_eq!(value["command"], "docs");
        assert_eq!(value["windowId"], "main");
        assert!(value.get("error").is_none());
        assert_eq!(envelope.exit_code(), 0);
    }

    #[test]
    fn failure_envelope_carries_code_message_hint_and_maps_to_exit() {
        for code in ErrorCode::ALL {
            let envelope = Envelope::failure("open", code, "m", "h");
            let value: Value = serde_json::from_str(envelope.to_json_line().trim_end()).unwrap();
            assert_eq!(value["ok"], false);
            assert_eq!(value["error"]["code"], code.as_str());
            assert_eq!(value["error"]["message"], "m");
            assert_eq!(value["error"]["hint"], "h");
            assert!(value.get("result").is_none());
            assert!(value.get("windowId").is_none());
            assert_eq!(envelope.exit_code(), code.exit_code());
        }
    }

    #[test]
    fn negotiation_picks_the_highest_common_protocol() {
        assert_eq!(negotiate((1, 3), (2, 5)), Some(3));
        assert_eq!(negotiate((1, 1), (1, 1)), Some(1));
        assert_eq!(negotiate((4, 6), (1, 3)), None);
        assert_eq!(negotiate((1, 2), (3, 4)), None);
        assert_eq!(negotiate((3, 1), (1, 3)), None);
    }

    #[test]
    fn frames_round_trip_and_bound_their_size() {
        let mut buffer = Vec::new();
        write_frame(&mut buffer, &json!({"a": 1}), 1024).unwrap();
        let value: Value = read_frame(&mut buffer.as_slice(), 1024).unwrap();
        assert_eq!(value["a"], 1);
        assert!(matches!(write_frame(&mut Vec::new(), &json!({"a": "x".repeat(2000)}), 1024), Err(FrameError::TooLarge(_))));
        let mut oversize = (5_000_000u32).to_be_bytes().to_vec();
        oversize.extend_from_slice(b"{}");
        let refused: Result<Value, _> = read_frame(&mut oversize.as_slice(), 1024);
        assert!(matches!(refused, Err(FrameError::TooLarge(5_000_000))));
        let empty: Result<Value, _> = read_frame(&mut [].as_slice(), 1024);
        assert!(matches!(empty, Err(FrameError::Closed)));
        let mut garbage = 3u32.to_be_bytes().to_vec();
        garbage.extend_from_slice(b"{{{");
        let bad: Result<Value, _> = read_frame(&mut garbage.as_slice(), 1024);
        assert!(matches!(bad, Err(FrameError::Malformed(_))));
    }

    #[test]
    fn human_mode_is_derived_from_the_result() {
        let docs = Envelope::success(
            "docs",
            None,
            json!({"windows": [{"windowId": "main", "documents": [
                {"documentId": "d1", "path": "/w/a.md", "title": "a.md", "dirty": true, "active": true},
                {"documentId": "d2", "path": null, "title": "Untitled-1", "dirty": false, "active": false}
            ]}]}),
        );
        let text = render_human(&docs);
        assert!(text.contains("d1  /w/a.md [active, dirty]"));
        assert!(text.contains("d2  (untitled) Untitled-1"));
        assert_eq!(render_human(&Envelope::failure("docs", ErrorCode::Failure, "x", "")), "");
    }

    #[test]
    fn diagnostics_are_single_prefixed_lines() {
        assert_eq!(diagnostic_line("a\nb"), "mark-cli: a b\n");
    }
}
