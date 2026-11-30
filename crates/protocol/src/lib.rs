//! Wire protocol shared by the Rune UI and the agent host.
//!
//! The transport is a local named pipe. Every message is a 4-byte little-endian
//! length followed by a UTF-8 JSON payload. This crate is deliberately free of
//! transport, async runtime, rpi and Rune dependencies.

#![forbid(unsafe_code)]

use std::fmt;
use std::io::{self, Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PROTOCOL_VERSION: &str = "0.1";
pub const DEFAULT_PIPE: &str = r"\\.\pipe\rpi-rune-m0";
pub const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

pub mod method {
    pub const HELLO: &str = "system.hello";
    pub const PING: &str = "system.ping";
    pub const SHUTDOWN: &str = "system.shutdown";
    pub const DEMO_START: &str = "demo.start";
    pub const PROJECTS_LIST: &str = "projects.list";
    pub const PROJECTS_ADD: &str = "projects.add";
    pub const PROJECTS_TRUST: &str = "projects.trust";
    pub const SESSIONS_LIST: &str = "sessions.list";
    pub const SESSIONS_CREATE: &str = "sessions.create";
    pub const SESSIONS_OPEN: &str = "sessions.open";
    pub const SESSIONS_PROMPT: &str = "sessions.prompt";
    pub const APPROVALS_RESOLVE: &str = "approvals.resolve";
    pub const FILES_LIST: &str = "files.list";
    pub const FILES_READ: &str = "files.read";
    pub const SKILLS_LIST: &str = "skills.list";
    pub const SKILLS_READ: &str = "skills.read";
    pub const SKILLS_WRITE: &str = "skills.write";
    pub const SKILLS_CREATE: &str = "skills.create";
    pub const SKILLS_SET_STATE: &str = "skills.set_state";
}

pub mod notify {
    pub const SESSION_EVENT: &str = "session.event";
    pub const APPROVAL_REQUESTED: &str = "approval.requested";
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcRequest {
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcResponse {
    pub id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl RpcResponse {
    pub fn ok(id: u64, result: impl Serialize) -> Self {
        Self {
            id,
            result: Some(serde_json::to_value(result).unwrap_or(Value::Null)),
            error: None,
        }
    }

    pub fn error(id: u64, code: i32, message: impl Into<String>) -> Self {
        Self {
            id,
            result: None,
            error: Some(RpcError {
                code,
                message: message.into(),
                data: None,
            }),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcNotification {
    pub method: String,
    pub params: Value,
}

impl RpcNotification {
    pub fn event(event: &EngineEvent) -> Self {
        Self {
            method: notify::SESSION_EVENT.to_string(),
            params: serde_json::to_value(event).unwrap_or(Value::Null),
        }
    }

    pub fn session_event(session_id: impl Into<String>, event: &EngineEvent) -> Self {
        Self {
            method: notify::SESSION_EVENT.to_string(),
            params: serde_json::to_value(SessionEvent {
                session_id: session_id.into(),
                event: event.clone(),
            })
            .unwrap_or(Value::Null),
        }
    }

    pub fn approval(request: &ApprovalRequest) -> Self {
        Self {
            method: notify::APPROVAL_REQUESTED.to_string(),
            params: serde_json::to_value(request).unwrap_or(Value::Null),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelloParams {
    pub client: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostInfo {
    pub name: String,
    pub version: String,
    pub protocol: String,
    pub pid: u32,
    pub rpi: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoStartParams {
    pub prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemoStartResult {
    pub run_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EngineEvent {
    RunStarted {
        run_id: String,
    },
    MessageStarted {
        role: String,
    },
    Delta {
        channel: DeltaChannel,
        text: String,
    },
    MessageCompleted {
        text: String,
        thinking: String,
    },
    ToolStarted {
        tool_call_id: String,
        tool_name: String,
        args: Value,
    },
    ToolCompleted {
        tool_call_id: String,
        tool_name: String,
        is_error: bool,
        output: String,
        details: Value,
    },
    RunFinished,
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeltaChannel {
    Text,
    Thinking,
}

/// One session event on the wire, tagged with the session it belongs to.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionEvent {
    pub session_id: String,
    pub event: EngineEvent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub id: String,
    pub path: String,
    pub name: String,
    pub session_count: usize,
    #[serde(default)]
    pub trusted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddProjectParams {
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectIdParams {
    pub project_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectTrustParams {
    pub project_id: String,
    pub trusted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSummary {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionListParams {
    pub project_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSessionParams {
    pub project_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenSessionParams {
    pub project_id: String,
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptParams {
    pub project_id: String,
    pub session_id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionEntryView {
    pub role: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub project_id: String,
    pub session_id: String,
    pub title: String,
    #[serde(default)]
    pub model: Option<String>,
    pub entries: Vec<SessionEntryView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunRef {
    pub run_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRequest {
    pub request_id: String,
    pub session_id: String,
    pub tool: String,
    pub args: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    Allow,
    AllowSession,
    Deny,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilesListParams {
    pub project_id: String,
    #[serde(default)]
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilesReadParams {
    pub project_id: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileListing {
    pub path: String,
    pub parent: Option<String>,
    pub entries: Vec<FileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileContent {
    pub path: String,
    pub text: Option<String>,
    pub binary: bool,
    pub truncated: bool,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillsListParams {
    #[serde(default)]
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillSummary {
    pub name: String,
    pub description: String,
    pub path: String,
    pub scope: String,
    pub valid: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub model_visible: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillsListing {
    pub skills: Vec<SkillSummary>,
    /// None when no project is selected. False means project skills are
    /// intentionally hidden until the user trusts the checkout.
    #[serde(default)]
    pub project_trusted: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillReadParams {
    #[serde(default)]
    pub project_id: Option<String>,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillWriteParams {
    #[serde(default)]
    pub project_id: Option<String>,
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillCreateParams {
    #[serde(default)]
    pub project_id: Option<String>,
    pub scope: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillFile {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillStateParams {
    #[serde(default)]
    pub project_id: Option<String>,
    pub path: String,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub model_visible: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillState {
    pub path: String,
    pub enabled: bool,
    pub model_visible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalResolveParams {
    pub request_id: String,
    pub decision: ApprovalDecision,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug)]
pub enum FrameError {
    Io(io::Error),
    Json(serde_json::Error),
    TooLarge(usize),
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::Io(error) => write!(f, "frame I/O: {error}"),
            FrameError::Json(error) => write!(f, "frame JSON: {error}"),
            FrameError::TooLarge(size) => {
                write!(f, "frame is {size} bytes (max {MAX_FRAME_BYTES})")
            }
        }
    }
}

impl std::error::Error for FrameError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FrameError::Io(error) => Some(error),
            FrameError::Json(error) => Some(error),
            FrameError::TooLarge(_) => None,
        }
    }
}

impl From<io::Error> for FrameError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for FrameError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

/// Encode one message into a length-prefixed frame.
pub fn encode_frame<T: Serialize>(value: &T) -> Result<Vec<u8>, FrameError> {
    let payload = serde_json::to_vec(value)?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge(payload.len()));
    }
    let mut frame = Vec::with_capacity(4 + payload.len());
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

pub fn decode_payload<T: DeserializeOwned>(payload: &[u8]) -> Result<T, FrameError> {
    Ok(serde_json::from_slice(payload)?)
}

pub fn read_frame<R: Read>(reader: &mut R) -> Result<Vec<u8>, FrameError> {
    let mut length = [0u8; 4];
    reader.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > MAX_FRAME_BYTES {
        return Err(FrameError::TooLarge(length));
    }
    let mut payload = vec![0u8; length];
    reader.read_exact(&mut payload)?;
    Ok(payload)
}

pub fn write_frame<W: Write, T: Serialize>(writer: &mut W, value: &T) -> Result<(), FrameError> {
    let frame = encode_frame(value)?;
    writer.write_all(&frame)?;
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn frame_round_trip() {
        let request = RpcRequest {
            id: 7,
            method: method::DEMO_START.to_string(),
            params: serde_json::json!({ "prompt": "hi" }),
        };
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &request).unwrap();
        let payload = read_frame(&mut Cursor::new(bytes)).unwrap();
        let decoded: RpcRequest = decode_payload(&payload).unwrap();
        assert_eq!(decoded.id, 7);
        assert_eq!(decoded.method, "demo.start");
    }

    #[test]
    fn event_round_trip() {
        let event = EngineEvent::Delta {
            channel: DeltaChannel::Text,
            text: "hello".into(),
        };
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["type"], "delta");
        let decoded: EngineEvent = serde_json::from_value(value).unwrap();
        assert!(matches!(decoded, EngineEvent::Delta { text, .. } if text == "hello"));
    }

    #[test]
    fn approval_request_round_trip() {
        let request = ApprovalRequest {
            request_id: "apr-1".into(),
            session_id: "ses-1".into(),
            tool: "write".into(),
            args: serde_json::json!({ "path": "a.txt", "content": "hi" }),
        };
        let notification = RpcNotification::approval(&request);
        assert_eq!(notification.method, notify::APPROVAL_REQUESTED);
        let decoded: ApprovalRequest = serde_json::from_value(notification.params).unwrap();
        assert_eq!(decoded.request_id, "apr-1");
        assert_eq!(decoded.tool, "write");
    }

    #[test]
    fn project_summary_defaults_to_untrusted() {
        let project: ProjectSummary = serde_json::from_value(serde_json::json!({
            "id": "prj_1",
            "path": "C:/code/project",
            "name": "project",
            "session_count": 0
        }))
        .unwrap();
        assert!(!project.trusted);
    }

    #[test]
    fn skill_summary_defaults_to_enabled_and_model_visible() {
        let skill: SkillSummary = serde_json::from_value(serde_json::json!({
            "name": "review",
            "description": "review code",
            "path": "C:/code/project/.rpi/skills/review/SKILL.md",
            "scope": "project",
            "valid": true
        }))
        .unwrap();
        assert!(skill.enabled);
        assert!(skill.model_visible);
    }

    #[test]
    fn skill_state_round_trip() {
        let state = SkillState {
            path: "C:/code/project/.rpi/skills/review/SKILL.md".into(),
            enabled: false,
            model_visible: false,
        };
        let value = serde_json::to_value(&state).unwrap();
        let decoded: SkillState = serde_json::from_value(value).unwrap();
        assert!(!decoded.enabled);
        assert!(!decoded.model_visible);
    }

    #[test]
    fn rejects_oversized_frame_length() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(MAX_FRAME_BYTES as u32 + 1).to_le_bytes());
        let error = read_frame(&mut Cursor::new(bytes)).unwrap_err();
        assert!(matches!(error, FrameError::TooLarge(_)));
    }
}
