//! RPI Rune M1 desktop shell.
//!
//! Projects and sessions come from the host; sessions are real rpi-harness
//! JSONL journals. The model remains the deterministic faux provider until the
//! provider/settings slice lands.

#![forbid(unsafe_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::Command;
use std::sync::{Arc, Mutex};

use rpi_rune_client::EngineClient;
use rpi_rune_protocol::{
    method, AddProjectParams, ApprovalDecision, ApprovalRequest, ApprovalResolveParams,
    CreateSessionParams, DeltaChannel, EngineEvent, FileContent, FileEntry, FileListing,
    FilesListParams, FilesReadParams, OpenSessionParams, ProjectSummary, ProjectTrustParams,
    PromptParams, RpcResponse, SessionEntryView, SessionEvent, SessionListParams, SessionSnapshot,
    SessionSummary, SkillCreateParams, SkillFile, SkillReadParams, SkillState, SkillStateParams,
    SkillSummary, SkillWriteParams, SkillsListParams, SkillsListing,
};
use rune::{
    col, el, row, text, text_input, AppSpec, Color, Cx, El, FileDialogOptions, ScrollSpec,
    TextEdit, TextStyle, Tx, Waker,
};

const BG: Color = Color {
    r: 0.035,
    g: 0.043,
    b: 0.055,
    a: 1.0,
};
const PANEL: Color = Color {
    r: 0.065,
    g: 0.078,
    b: 0.095,
    a: 1.0,
};
const TEXT: Color = Color {
    r: 0.90,
    g: 0.93,
    b: 0.96,
    a: 1.0,
};
const MUTED: Color = Color {
    r: 0.55,
    g: 0.62,
    b: 0.70,
    a: 1.0,
};
const LINE: Color = Color {
    r: 0.14,
    g: 0.17,
    b: 0.21,
    a: 1.0,
};
const ACCENT: Color = Color {
    r: 0.30,
    g: 0.75,
    b: 0.66,
    a: 1.0,
};
const WARN: Color = Color {
    r: 0.95,
    g: 0.68,
    b: 0.30,
    a: 1.0,
};
const BAD: Color = Color {
    r: 0.95,
    g: 0.38,
    b: 0.38,
    a: 1.0,
};

enum Item {
    Message(SessionEntryView),
    Tool(ToolCard),
}

struct ToolCard {
    id: String,
    name: String,
    args: serde_json::Value,
    status: ToolStatus,
    output: String,
    details: serde_json::Value,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolStatus {
    Running,
    Ok,
    Error,
}

struct State {
    client: Option<EngineClient>,
    events: Arc<Mutex<Vec<SessionEvent>>>,
    connected: bool,
    projects: Vec<ProjectSummary>,
    sessions: Vec<SessionSummary>,
    active_project: Option<String>,
    active_session: Option<String>,
    title: String,
    model: String,
    transcript: Vec<Item>,
    input: TextEdit,
    busy: bool,
    assistant_open: bool,
    status: String,
    error: Option<String>,
    pending_approval: Option<ApprovalRequest>,
    approval_backlog: Vec<ApprovalRequest>,
    show_files: bool,
    files_path: String,
    files_parent: Option<String>,
    files: Vec<FileEntry>,
    file_preview: Option<FileContent>,
    pending_files: Option<u64>,
    pending_file: Option<u64>,
    show_skills: bool,
    skills: Vec<SkillSummary>,
    skill_path: Option<String>,
    skill_editor: TextEdit,
    skill_name: TextEdit,
    skill_status: String,
    pending_skills: Option<u64>,
    pending_skill_read: Option<u64>,
    pending_skill_save: Option<u64>,
    pending_skill_create: Option<u64>,
    pending_skill_state: Option<u64>,
    pending_projects: Option<u64>,
    pending_add: Option<u64>,
    pending_trust: Option<u64>,
    pending_sessions: Option<u64>,
    pending_create: Option<u64>,
    pending_open: Option<u64>,
    pending_prompt: Option<u64>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            client: None,
            events: Arc::new(Mutex::new(Vec::new())),
            connected: false,
            projects: Vec::new(),
            sessions: Vec::new(),
            active_project: None,
            active_session: None,
            title: "RPI Rune".into(),
            model: "none".into(),
            transcript: Vec::new(),
            input: TextEdit::default(),
            busy: false,
            assistant_open: false,
            status: "Connecting to host...".into(),
            error: None,
            pending_approval: None,
            approval_backlog: Vec::new(),
            show_files: true,
            files_path: String::new(),
            files_parent: None,
            files: Vec::new(),
            file_preview: None,
            pending_files: None,
            pending_file: None,
            show_skills: false,
            skills: Vec::new(),
            skill_path: None,
            skill_editor: TextEdit::default(),
            skill_name: TextEdit::default(),
            skill_status: String::new(),
            pending_skills: None,
            pending_skill_read: None,
            pending_skill_save: None,
            pending_skill_create: None,
            pending_skill_state: None,
            pending_projects: None,
            pending_add: None,
            pending_trust: None,
            pending_sessions: None,
            pending_create: None,
            pending_open: None,
            pending_prompt: None,
        }
    }
}

fn main() {
    rune::run(AppSpec::<State> {
        scenes: &[("demo", |state: &mut State| {
            state.connected = true;
            state.status = "Idle".into();
            state.projects = vec![ProjectSummary {
                id: "prj_demo".into(),
                path: "C:/code/rust/rpi-rune".into(),
                name: "rpi-rune".into(),
                session_count: 2,
                trusted: true,
            }];
            state.active_project = Some("prj_demo".into());
            state.sessions = vec![SessionSummary {
                id: "ses_demo".into(),
                project_id: "prj_demo".into(),
                title: "M1 JSONL session".into(),
                created_at: 0,
                updated_at: 0,
            }];
            state.active_session = Some("ses_demo".into());
            state.title = "M1 JSONL session".into();
            state.model = "faux/faux".into();
            state.transcript = vec![
                Item::Message(SessionEntryView { role: "user".into(), text: "Create a session and persist it.".into() }),
                Item::Message(SessionEntryView { role: "assistant".into(), text: "The session is a real JSONL journal under .rpi/sessions. This reply came through rpi-harness.".into() }),
            ];
        })],
        setup: Some(setup),
        poll: Some(poll),
        ..AppSpec::new("RPI Rune - M1", (1120.0, 760.0), State::default, view)
    });
}

fn setup(state: &mut State, wake: Waker) {
    if rune::is_headless() && std::env::var_os("RPI_RUNE_HEADLESS_CONNECT").is_none() {
        return;
    }
    spawn_host();
    state.client = Some(EngineClient::connect_default(
        Arc::clone(&state.events),
        wake,
    ));
}

fn spawn_host() {
    if std::env::var_os("RPI_RUNE_NO_SPAWN").is_some() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(host) = exe.parent().map(|dir| dir.join("rpi-rune-host.exe")) else {
        return;
    };
    if !host.exists() {
        return;
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new(host).creation_flags(CREATE_NO_WINDOW).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new(host).spawn();
    }
}

fn poll(state: &mut State, _time: f64, _tx: &mut Tx) -> bool {
    let mut changed = false;

    if let Some(client) = &state.client {
        let connected = client.connected();
        if connected != state.connected {
            state.connected = connected;
            if connected {
                state.status = "Connected".into();
                state.error = None;
                request_projects(state);
            } else {
                state.status = "Disconnected".into();
            }
            changed = true;
        }
    }

    loop {
        let response = state
            .client
            .as_ref()
            .and_then(|client| client.take_any_response());
        let Some(response) = response else {
            break;
        };
        changed = true;
        handle_response(state, response);
    }

    let events: Vec<SessionEvent> = match state.events.lock() {
        Ok(mut queue) => queue.drain(..).collect(),
        Err(poisoned) => poisoned.into_inner().drain(..).collect(),
    };
    for event in events {
        changed = true;
        handle_event(state, event);
    }

    if let Some(client) = &state.client {
        let approvals = client.drain_approvals();
        if !approvals.is_empty() {
            changed = true;
            state.approval_backlog.extend(approvals);
        }
    }
    if state.pending_approval.is_none() && !state.approval_backlog.is_empty() {
        let next = state.approval_backlog.remove(0);
        state.pending_approval = Some(next);
        state.status = "Waiting for approval".into();
    }

    changed
}

fn handle_response(state: &mut State, response: RpcResponse) {
    let id = response.id;
    if let Some(error) = response.error {
        state.error = Some(format!("{}: {}", error.code, error.message));
        state.busy = false;
        state.status = "Error".into();
        clear_pending(state, id);
        return;
    }
    let value = response.result.unwrap_or(serde_json::Value::Null);

    if state.pending_projects == Some(id) {
        state.pending_projects = None;
        match serde_json::from_value::<Vec<ProjectSummary>>(value) {
            Ok(projects) => {
                state.projects = projects;
                if state
                    .active_project
                    .as_ref()
                    .is_none_or(|id| !state.projects.iter().any(|project| &project.id == id))
                {
                    state.active_project = None;
                    state.active_session = None;
                    state.sessions.clear();
                    state.transcript.clear();
                    if let Some(first) = state.projects.first() {
                        select_project(state, first.id.clone());
                    }
                }
                if state.projects.is_empty() {
                    state.status = "Add a project to start".into();
                }
            }
            Err(error) => state.error = Some(format!("bad projects response: {error}")),
        }
        return;
    }

    if state.pending_add == Some(id) {
        state.pending_add = None;
        match serde_json::from_value::<ProjectSummary>(value) {
            Ok(project) => {
                if !state.projects.iter().any(|known| known.id == project.id) {
                    state.projects.push(project.clone());
                }
                select_project(state, project.id);
                request_projects(state);
            }
            Err(error) => state.error = Some(format!("bad project response: {error}")),
        }
        return;
    }

    if state.pending_trust == Some(id) {
        state.pending_trust = None;
        match serde_json::from_value::<ProjectSummary>(value) {
            Ok(project) => {
                match state
                    .projects
                    .iter_mut()
                    .find(|known| known.id == project.id)
                {
                    Some(known) => *known = project.clone(),
                    None => state.projects.push(project.clone()),
                }
                if state.active_project.as_deref() == Some(project.id.as_str()) {
                    if state.show_skills {
                        request_skills(state);
                    }
                    if state.active_session.is_some() {
                        reload_active_session(state);
                    }
                }
                state.status = if project.trusted {
                    "Project trusted".into()
                } else {
                    "Project trust revoked".into()
                };
            }
            Err(error) => state.error = Some(format!("bad trust response: {error}")),
        }
        return;
    }

    if state.pending_sessions == Some(id) {
        state.pending_sessions = None;
        match serde_json::from_value::<Vec<SessionSummary>>(value) {
            Ok(sessions) => {
                state.sessions = sessions;
                if state.active_session.is_none() && state.pending_open.is_none() {
                    if let Some(first) = state.sessions.first() {
                        open_session(state, first.id.clone());
                    }
                }
            }
            Err(error) => state.error = Some(format!("bad sessions response: {error}")),
        }
        return;
    }

    if state.pending_create == Some(id) {
        state.pending_create = None;
        match serde_json::from_value::<SessionSummary>(value) {
            Ok(session) => {
                state.status = "Opening new session...".into();
                open_session(state, session.id);
            }
            Err(error) => state.error = Some(format!("bad create response: {error}")),
        }
        return;
    }

    if state.pending_open == Some(id) {
        state.pending_open = None;
        match serde_json::from_value::<SessionSnapshot>(value) {
            Ok(snapshot) => {
                state.active_project = Some(snapshot.project_id);
                state.active_session = Some(snapshot.session_id);
                state.title = snapshot.title;
                state.model = snapshot.model.unwrap_or_else(|| "unknown".into());
                state.transcript = snapshot.entries.into_iter().map(Item::Message).collect();
                state.busy = false;
                state.assistant_open = false;
                state.status = "Idle".into();
                request_sessions(state);
                request_projects(state);
            }
            Err(error) => state.error = Some(format!("bad snapshot response: {error}")),
        }
        return;
    }

    if state.pending_prompt == Some(id) {
        state.pending_prompt = None;
        state.status = "Running".into();
        state.busy = true;
    }

    if state.pending_files == Some(id) {
        state.pending_files = None;
        match serde_json::from_value::<FileListing>(value) {
            Ok(listing) => {
                state.files_path = listing.path;
                state.files_parent = listing.parent;
                state.files = listing.entries;
                state.file_preview = None;
            }
            Err(error) => state.error = Some(format!("bad file listing: {error}")),
        }
        return;
    }

    if state.pending_file == Some(id) {
        state.pending_file = None;
        match serde_json::from_value::<FileContent>(value) {
            Ok(content) => state.file_preview = Some(content),
            Err(error) => state.error = Some(format!("bad file content: {error}")),
        }
        return;
    }

    if state.pending_skills == Some(id) {
        state.pending_skills = None;
        match serde_json::from_value::<SkillsListing>(value) {
            Ok(listing) => state.skills = listing.skills,
            Err(error) => state.error = Some(format!("bad skills listing: {error}")),
        }
        return;
    }

    if state.pending_skill_state == Some(id) {
        state.pending_skill_state = None;
        match serde_json::from_value::<SkillState>(value) {
            Ok(updated) => {
                if let Some(skill) = state
                    .skills
                    .iter_mut()
                    .find(|skill| skill.path == updated.path)
                {
                    skill.enabled = updated.enabled;
                    skill.model_visible = updated.model_visible;
                }
                state.skill_status = if updated.enabled {
                    "Skill enabled".into()
                } else {
                    "Skill disabled".into()
                };
                reload_active_session(state);
            }
            Err(error) => state.error = Some(format!("bad skill state: {error}")),
        }
        return;
    }

    if state.pending_skill_read == Some(id) {
        state.pending_skill_read = None;
        match serde_json::from_value::<SkillFile>(value) {
            Ok(file) => {
                state.skill_path = Some(file.path);
                state.skill_editor.replace_text(file.content);
                state.skill_status = "Loaded".into();
            }
            Err(error) => state.error = Some(format!("bad skill file: {error}")),
        }
        return;
    }

    if state.pending_skill_save == Some(id) {
        state.pending_skill_save = None;
        match serde_json::from_value::<SkillFile>(value) {
            Ok(file) => {
                state.skill_status = format!("Saved {}", short_path(&file.path));
                request_skills(state);
                reload_active_session(state);
            }
            Err(error) => state.error = Some(format!("bad skill save: {error}")),
        }
        return;
    }

    if state.pending_skill_create == Some(id) {
        state.pending_skill_create = None;
        match serde_json::from_value::<SkillFile>(value) {
            Ok(file) => {
                state.skill_path = Some(file.path);
                state.skill_editor.replace_text(file.content);
                state.skill_name.replace_text(String::new());
                state.skill_status = "Created".into();
                request_skills(state);
                reload_active_session(state);
            }
            Err(error) => state.error = Some(format!("bad skill create: {error}")),
        }
    }
}

fn clear_pending(state: &mut State, id: u64) {
    if state.pending_projects == Some(id) {
        state.pending_projects = None;
    }
    if state.pending_add == Some(id) {
        state.pending_add = None;
    }
    if state.pending_trust == Some(id) {
        state.pending_trust = None;
    }
    if state.pending_sessions == Some(id) {
        state.pending_sessions = None;
    }
    if state.pending_create == Some(id) {
        state.pending_create = None;
    }
    if state.pending_open == Some(id) {
        state.pending_open = None;
    }
    if state.pending_prompt == Some(id) {
        state.pending_prompt = None;
    }
    if state.pending_files == Some(id) {
        state.pending_files = None;
    }
    if state.pending_file == Some(id) {
        state.pending_file = None;
    }
    if state.pending_skills == Some(id) {
        state.pending_skills = None;
    }
    if state.pending_skill_read == Some(id) {
        state.pending_skill_read = None;
    }
    if state.pending_skill_save == Some(id) {
        state.pending_skill_save = None;
    }
    if state.pending_skill_create == Some(id) {
        state.pending_skill_create = None;
    }
    if state.pending_skill_state == Some(id) {
        state.pending_skill_state = None;
    }
}

fn handle_event(state: &mut State, event: SessionEvent) {
    if event.session_id == "system" {
        if let EngineEvent::Error { message } = event.event {
            if message == "host disconnected" {
                state.connected = false;
                state.status = "Disconnected".into();
            }
            state.busy = false;
            state.error = Some(message);
        }
        return;
    }
    if state.active_session.as_deref() != Some(event.session_id.as_str()) {
        return;
    }

    match event.event {
        EngineEvent::RunStarted { .. } => {
            state.busy = true;
            state.assistant_open = false;
            state.status = "Running".into();
            state.error = None;
        }
        EngineEvent::MessageStarted { role } => {
            if role == "assistant" {
                // Tool-call-only assistant messages produce no visible row.
                state.assistant_open = false;
            }
        }
        EngineEvent::Delta { channel, text } => {
            if channel == DeltaChannel::Text {
                if !state.assistant_open {
                    state.transcript.push(Item::Message(SessionEntryView {
                        role: "assistant".into(),
                        text: String::new(),
                    }));
                    state.assistant_open = true;
                }
                if let Some(entry) = last_assistant_mut(&mut state.transcript) {
                    entry.text.push_str(&text);
                }
            }
        }
        EngineEvent::MessageCompleted { text, .. } => {
            if text.is_empty() {
                state.assistant_open = false;
                return;
            }
            if !state.assistant_open {
                state.transcript.push(Item::Message(SessionEntryView {
                    role: "assistant".into(),
                    text: String::new(),
                }));
                state.assistant_open = true;
            }
            if let Some(entry) = last_assistant_mut(&mut state.transcript) {
                entry.text = text;
            }
            state.assistant_open = false;
        }
        EngineEvent::ToolStarted {
            tool_call_id,
            tool_name,
            args,
        } => {
            state.transcript.push(Item::Tool(ToolCard {
                id: tool_call_id,
                name: tool_name,
                args,
                status: ToolStatus::Running,
                output: String::new(),
                details: serde_json::Value::Null,
            }));
        }
        EngineEvent::ToolCompleted {
            tool_call_id,
            is_error,
            output,
            details,
            ..
        } => {
            for item in &mut state.transcript {
                if let Item::Tool(card) = item {
                    if card.id == tool_call_id {
                        card.status = if is_error {
                            ToolStatus::Error
                        } else {
                            ToolStatus::Ok
                        };
                        card.output = output;
                        card.details = details;
                        break;
                    }
                }
            }
        }
        EngineEvent::RunFinished => {
            state.busy = false;
            state.assistant_open = false;
            state.status = "Idle".into();
            state.pending_prompt = None;
        }
        EngineEvent::Error { message } => {
            state.busy = false;
            state.status = "Error".into();
            state.error = Some(message);
        }
    }
}

fn last_assistant_mut(transcript: &mut [Item]) -> Option<&mut SessionEntryView> {
    transcript.iter_mut().rev().find_map(|item| match item {
        Item::Message(message) if message.role == "assistant" => Some(message),
        _ => None,
    })
}

fn request_projects(state: &mut State) {
    if let Some(client) = &state.client {
        state.pending_projects = client.call(method::PROJECTS_LIST, serde_json::Value::Null);
    }
}

fn select_project(state: &mut State, id: String) {
    state.active_project = Some(id);
    state.active_session = None;
    state.sessions.clear();
    state.transcript.clear();
    state.title = "Project".into();
    state.file_preview = None;
    request_sessions(state);
    request_files(state, String::new());
    if state.show_skills {
        request_skills(state);
    }
}

fn set_project_trust(state: &mut State, project_id: String, trusted: bool) {
    let Some(client) = &state.client else {
        return;
    };
    state.pending_trust = client.call(
        method::PROJECTS_TRUST,
        ProjectTrustParams {
            project_id,
            trusted,
        },
    );
    state.status = if trusted {
        "Trusting project...".into()
    } else {
        "Revoking trust...".into()
    };
}

fn reload_active_session(state: &mut State) {
    let Some(session_id) = state.active_session.clone() else {
        return;
    };
    state.active_session = None;
    open_session(state, session_id);
}

fn request_sessions(state: &mut State) {
    let Some(project_id) = state.active_project.clone() else {
        return;
    };
    if let Some(client) = &state.client {
        state.pending_sessions =
            client.call(method::SESSIONS_LIST, SessionListParams { project_id });
    }
}

fn open_session(state: &mut State, session_id: String) {
    if state.active_session.as_deref() == Some(session_id.as_str()) {
        return;
    }
    let (Some(project_id), Some(client)) = (state.active_project.clone(), state.client.as_ref())
    else {
        return;
    };
    state.pending_open = client.call(
        method::SESSIONS_OPEN,
        OpenSessionParams {
            project_id,
            session_id,
        },
    );
    state.status = "Opening session...".into();
    state.error = None;
}

fn create_session(state: &mut State) {
    let (Some(project_id), Some(client)) = (state.active_project.clone(), state.client.as_ref())
    else {
        return;
    };
    state.pending_create = client.call(method::SESSIONS_CREATE, CreateSessionParams { project_id });
    state.status = "Creating session...".into();
}

fn send_prompt(state: &mut State) {
    if !state.connected || state.busy {
        return;
    }
    let (Some(project_id), Some(session_id)) =
        (state.active_project.clone(), state.active_session.clone())
    else {
        return;
    };
    let text = state.input.text.trim().to_string();
    if text.is_empty() {
        return;
    }
    let Some(client) = &state.client else {
        return;
    };
    let request_id = client.call(
        method::SESSIONS_PROMPT,
        PromptParams {
            project_id,
            session_id,
            text: text.clone(),
        },
    );
    if let Some(request_id) = request_id {
        state.pending_prompt = Some(request_id);
        state.transcript.push(Item::Message(SessionEntryView {
            role: "user".into(),
            text,
        }));
        state.input.clear();
        state.busy = true;
        state.status = "Starting...".into();
        state.error = None;
    }
}

fn add_project(_state: &mut State, tx: &mut Tx) {
    tx.open_folder(
        FileDialogOptions {
            title: "Add project".into(),
            directory: None,
            file_name: None,
            filters: Vec::new(),
        },
        |state: &mut State, result, _tx| match result {
            Ok(Some(path)) => {
                if let Some(client) = &state.client {
                    state.pending_add = client.call(
                        method::PROJECTS_ADD,
                        AddProjectParams {
                            path: path.to_string_lossy().into_owned(),
                        },
                    );
                    state.status = "Adding project...".into();
                }
            }
            Ok(None) => {}
            Err(error) => state.error = Some(format!("folder dialog: {error}")),
        },
    );
}

fn resolve_approval(state: &mut State, decision: ApprovalDecision) {
    let Some(request) = state.pending_approval.take() else {
        return;
    };
    if let Some(client) = &state.client {
        client.call(
            method::APPROVALS_RESOLVE,
            ApprovalResolveParams {
                request_id: request.request_id,
                decision,
                reason: None,
            },
        );
    }
    state.status = "Running".into();
    if !state.approval_backlog.is_empty() {
        let next = state.approval_backlog.remove(0);
        state.pending_approval = Some(next);
    }
}

fn tool_summary(card: &ToolCard) -> String {
    match card.name.as_str() {
        "read" | "write" | "edit" => format!(
            "{} {}",
            card.name,
            card.args
                .get("path")
                .and_then(|value| value.as_str())
                .unwrap_or("?")
        ),
        "bash" | "powershell" => format!(
            "$ {}",
            card.args
                .get("command")
                .and_then(|value| value.as_str())
                .unwrap_or("?")
        ),
        _ => format!(
            "{} {}",
            card.name,
            preview_text(serde_json::to_string(&card.args).unwrap_or_default(), 600)
        ),
    }
}

fn approval_preview(tool: &str, args: &serde_json::Value) -> String {
    let text = match tool {
        "write" => format!(
            "path: {}\n\n{}",
            args.get("path")
                .and_then(|value| value.as_str())
                .unwrap_or("?"),
            args.get("content")
                .and_then(|value| value.as_str())
                .unwrap_or("")
        ),
        "edit" => {
            let mut out = String::new();
            if let Some(edits) = args.get("edits").and_then(|value| value.as_array()) {
                for edit in edits {
                    out.push_str("- ");
                    out.push_str(
                        edit.get("oldText")
                            .and_then(|value| value.as_str())
                            .unwrap_or(""),
                    );
                    out.push_str("\n+ ");
                    out.push_str(
                        edit.get("newText")
                            .and_then(|value| value.as_str())
                            .unwrap_or(""),
                    );
                    out.push_str("\n\n");
                }
            }
            if out.is_empty() {
                serde_json::to_string_pretty(args).unwrap_or_default()
            } else {
                out
            }
        }
        "bash" | "powershell" => format!(
            "$ {}",
            args.get("command")
                .and_then(|value| value.as_str())
                .unwrap_or("?")
        ),
        _ => serde_json::to_string_pretty(args).unwrap_or_default(),
    };
    preview_text(text, 4000)
}

fn preview_text(text: String, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text;
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push_str("\n... (truncated)");
    out
}

fn open_skills(state: &mut State) {
    state.show_skills = true;
    request_skills(state);
}

fn set_skill_state(
    state: &mut State,
    path: String,
    enabled: Option<bool>,
    model_visible: Option<bool>,
) {
    let Some(client) = &state.client else {
        return;
    };
    state.pending_skill_state = client.call(
        method::SKILLS_SET_STATE,
        SkillStateParams {
            project_id: state.active_project.clone(),
            path,
            enabled,
            model_visible,
        },
    );
    state.skill_status = "Updating skill...".into();
}

fn request_skills(state: &mut State) {
    let Some(client) = &state.client else {
        return;
    };
    state.pending_skills = client.call(
        method::SKILLS_LIST,
        SkillsListParams {
            project_id: state.active_project.clone(),
        },
    );
}

fn read_skill(state: &mut State, path: String) {
    let Some(client) = &state.client else {
        return;
    };
    state.pending_skill_read = client.call(
        method::SKILLS_READ,
        SkillReadParams {
            project_id: state.active_project.clone(),
            path,
        },
    );
    state.skill_status = "Loading...".into();
}

fn save_skill(state: &mut State) {
    let (Some(path), Some(client)) = (state.skill_path.clone(), state.client.as_ref()) else {
        return;
    };
    state.pending_skill_save = client.call(
        method::SKILLS_WRITE,
        SkillWriteParams {
            project_id: state.active_project.clone(),
            path,
            content: state.skill_editor.text.clone(),
        },
    );
    state.skill_status = "Saving...".into();
}

fn create_skill(state: &mut State, scope: &str) {
    let name = state.skill_name.text.trim().to_string();
    if name.is_empty() {
        state.skill_status = "Enter a skill name".into();
        return;
    }
    let Some(client) = &state.client else {
        return;
    };
    state.pending_skill_create = client.call(
        method::SKILLS_CREATE,
        SkillCreateParams {
            project_id: state.active_project.clone(),
            scope: scope.to_string(),
            name,
        },
    );
    state.skill_status = "Creating...".into();
}

fn short_path(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

fn request_files(state: &mut State, path: String) {
    let (Some(project_id), Some(client)) = (state.active_project.clone(), state.client.as_ref())
    else {
        return;
    };
    state.pending_files = client.call(method::FILES_LIST, FilesListParams { project_id, path });
}

fn open_dir(state: &mut State, path: String) {
    state.file_preview = None;
    request_files(state, path);
}

fn open_file(state: &mut State, path: String) {
    let (Some(project_id), Some(client)) = (state.active_project.clone(), state.client.as_ref())
    else {
        return;
    };
    state.pending_file = client.call(method::FILES_READ, FilesReadParams { project_id, path });
}

fn approval_card(state: &State, label: TextStyle, body: TextStyle) -> Option<El> {
    let request = state.pending_approval.as_ref()?;
    let args = approval_preview(&request.tool, &request.args);
    let allow = el()
        .key("allow")
        .padding(10.0)
        .radius(6.0)
        .fill(ACCENT)
        .on_press(|state: &mut State| resolve_approval(state, ApprovalDecision::Allow))
        .child(text("Allow").font(label).color(BG));
    let allow_session = el()
        .key("allow-session")
        .padding(10.0)
        .radius(6.0)
        .fill(LINE)
        .on_press(|state: &mut State| resolve_approval(state, ApprovalDecision::AllowSession))
        .child(text("Allow for session").font(label).color(TEXT));
    let deny = el()
        .key("deny")
        .padding(10.0)
        .radius(6.0)
        .fill(LINE)
        .on_press(|state: &mut State| resolve_approval(state, ApprovalDecision::Deny))
        .child(text("Deny").font(label).color(TEXT));
    Some(
        col()
            .key("approval")
            .w_full()
            .padding(12.0)
            .radius(8.0)
            .gap(6.0)
            .fill(PANEL)
            .child(
                text(format!("Approval required: {}", request.tool))
                    .font(body)
                    .color(WARN),
            )
            .child(
                text(args)
                    .font(label)
                    .color(MUTED)
                    .w_full()
                    .max_lines(8)
                    .wrap(),
            )
            .child(row().gap(8.0).child(allow).child(allow_session).child(deny)),
    )
}

fn skills_view(state: &State) -> El {
    let title = TextStyle::new(22.0, 620.0);
    let body = TextStyle::new(14.0, 400.0);
    let label = TextStyle::new(11.0, 540.0);
    let mono = TextStyle::new(12.0, 400.0);

    let back = el()
        .key("close-skills")
        .padding(8.0)
        .radius(6.0)
        .fill(LINE)
        .on_press(|state: &mut State| state.show_skills = false)
        .child(text("Back").font(label).color(TEXT));
    let name_input = text_input(&state.skill_name, body)
        .key("skill-name")
        .label("skill name")
        .placeholder("skill name", MUTED)
        .single_line()
        .w(180.0)
        .h(32.0)
        .padding(6.0)
        .radius(6.0)
        .fill(PANEL)
        .on_edit(|state: &mut State| &mut state.skill_name);
    let new_project = el()
        .key("new-skill-project")
        .padding(8.0)
        .radius(6.0)
        .fill(if state.active_project.is_some() {
            LINE
        } else {
            PANEL
        })
        .on_press(|state: &mut State| create_skill(state, "project"))
        .child(text("+ project skill").font(label).color(TEXT));
    let new_global = el()
        .key("new-skill-global")
        .padding(8.0)
        .radius(6.0)
        .fill(LINE)
        .on_press(|state: &mut State| create_skill(state, "global"))
        .child(text("+ global skill").font(label).color(TEXT));
    let refresh = el()
        .key("refresh-skills")
        .padding(8.0)
        .radius(6.0)
        .fill(LINE)
        .on_press(|state: &mut State| request_skills(state))
        .child(text("Refresh").font(label).color(TEXT));

    let project_trusted = state.active_project.as_ref().and_then(|project_id| {
        state
            .projects
            .iter()
            .find(|project| &project.id == project_id)
            .map(|project| project.trusted)
    });
    let trust_banner = if project_trusted == Some(false) {
        let project_id = state.active_project.clone().unwrap_or_default();
        Some(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .padding(10.0)
                .radius(8.0)
                .fill(PANEL)
                .child(
                    text("Project is untrusted: project Skills are hidden and are not loaded into the agent.")
                        .font(body)
                        .color(BAD)
                        .grow(1.0),
                )
                .child(
                    el()
                        .key("trust-project-skills")
                        .padding(8.0)
                        .radius(6.0)
                        .fill(LINE)
                        .on_press(move |state: &mut State| {
                            set_project_trust(state, project_id.clone(), true)
                        })
                        .child(text("Trust project").font(label).color(ACCENT)),
                ),
        )
    } else {
        None
    };

    let header = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(back)
        .child(text("Skills").font(title).color(TEXT))
        .child(row().grow(1.0))
        .child(name_input)
        .child(new_project)
        .child(new_global)
        .child(refresh)
        .child(text(state.skill_status.clone()).font(label).color(MUTED));

    let mut list = col()
        .key("skills-list")
        .w(300.0)
        .h_full()
        .gap(4.0)
        .padding(10.0)
        .radius(8.0)
        .fill(PANEL)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    if state.skills.is_empty() {
        list = list.child(text("No skills found").font(label).color(MUTED));
    }
    for (index, skill) in state.skills.iter().enumerate() {
        let path = skill.path.clone();
        let color = if skill.valid { TEXT } else { BAD };
        let mut row = col()
            .key(format!("skill-{index}"))
            .w_full()
            .padding(8.0)
            .radius(6.0)
            .gap(2.0)
            .fill(
                if state.skill_path.as_deref() == Some(skill.path.as_str()) {
                    LINE
                } else {
                    PANEL
                },
            )
            .on_press(move |state: &mut State| read_skill(state, path.clone()))
            .child(text(skill.name.clone()).font(body).color(color).truncate())
            .child(text(skill.scope.clone()).font(label).color(MUTED));
        if let Some(error) = &skill.error {
            row = row.child(text(error.clone()).font(label).color(BAD).max_lines(2));
        }
        list = list.child(row);
    }

    let mut editor = col().key("skills-editor").grow(1.0).min_h(0.0).gap(8.0);
    if state.skill_path.is_some() {
        let selected = state
            .skill_path
            .as_deref()
            .and_then(|path| state.skills.iter().find(|skill| skill.path == path))
            .cloned();
        let save = el()
            .key("save-skill")
            .padding(8.0)
            .radius(6.0)
            .fill(ACCENT)
            .on_press(|state: &mut State| save_skill(state))
            .child(text("Save").font(label).color(BG));
        let mut controls = row().gap(6.0).center_y();
        if let Some(skill) = &selected {
            if skill.valid {
                let enabled = skill.enabled;
                let model_visible = skill.model_visible;
                let enabled_path = skill.path.clone();
                let model_path = skill.path.clone();
                controls = controls
                    .child(
                        el().key("toggle-skill-enabled")
                            .padding(6.0)
                            .radius(6.0)
                            .fill(LINE)
                            .on_press(move |state: &mut State| {
                                set_skill_state(state, enabled_path.clone(), Some(!enabled), None)
                            })
                            .child(
                                text(if enabled { "Enabled" } else { "Disabled" })
                                    .font(label)
                                    .color(if enabled { ACCENT } else { BAD }),
                            ),
                    )
                    .child(
                        el().key("toggle-skill-model")
                            .padding(6.0)
                            .radius(6.0)
                            .fill(LINE)
                            .on_press(move |state: &mut State| {
                                set_skill_state(
                                    state,
                                    model_path.clone(),
                                    None,
                                    Some(!model_visible),
                                )
                            })
                            .child(
                                text(if model_visible {
                                    "Model on"
                                } else {
                                    "Model off"
                                })
                                .font(label)
                                .color(if model_visible {
                                    ACCENT
                                } else {
                                    BAD
                                }),
                            ),
                    );
            }
        }
        controls = controls.child(save);
        editor = editor
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .center_y()
                    .child(
                        text(short_path(state.skill_path.as_deref().unwrap_or("")))
                            .font(body)
                            .color(TEXT)
                            .truncate(),
                    )
                    .child(controls),
            )
            .child(
                text_input(&state.skill_editor, mono)
                    .key("skill-editor")
                    .label("Skill markdown")
                    .w_full()
                    .h(560.0)
                    .padding(10.0)
                    .radius(8.0)
                    .fill(PANEL)
                    .on_edit(|state: &mut State| &mut state.skill_editor),
            );
    } else {
        editor = editor.child(
            text("Select a skill, or create a new project/global skill.")
                .font(body)
                .color(MUTED),
        );
    }

    let mut root = col()
        .key("skills-root")
        .w_full()
        .h_full()
        .padding(20.0)
        .gap(12.0)
        .fill(BG)
        .child(header);
    if let Some(banner) = trust_banner {
        root = root.child(banner);
    }
    root.child(
        row()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(14.0)
            .child(list)
            .child(editor),
    )
}

fn files_panel(state: &State, label: TextStyle, body: TextStyle) -> El {
    let mut panel = col()
        .key("files-panel")
        .w(320.0)
        .h_full()
        .padding(14.0)
        .gap(8.0)
        .fill(PANEL)
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(text("FILES").font(label).color(MUTED))
                .child(
                    el().key("close-files")
                        .padding(4.0)
                        .radius(4.0)
                        .on_press(|state: &mut State| state.show_files = false)
                        .child(text("x").font(label).color(MUTED)),
                ),
        );

    let breadcrumb = if state.files_path.is_empty() {
        "/".to_string()
    } else {
        state.files_path.clone()
    };
    let mut crumb = row().w_full().gap(6.0).center_y();
    if let Some(parent) = &state.files_parent {
        let parent = parent.clone();
        crumb = crumb.child(
            el().key("files-up")
                .padding(4.0)
                .radius(4.0)
                .fill(LINE)
                .on_press(move |state: &mut State| open_dir(state, parent.clone()))
                .child(text("..").font(label).color(TEXT)),
        );
    }
    panel = panel.child(crumb.child(text(breadcrumb).font(label).color(MUTED).truncate()));

    let mut list = col()
        .key("file-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(2.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    if state.files.is_empty() {
        list = list.child(text("(empty)").font(label).color(MUTED));
    }
    for (index, entry) in state.files.iter().enumerate() {
        let is_dir = entry.is_dir;
        let path = entry.path.clone();
        let name = if is_dir {
            format!("▸ {}", entry.name)
        } else {
            entry.name.clone()
        };
        list = list.child(
            el().key(format!("file-{index}"))
                .w_full()
                .padding(5.0)
                .radius(4.0)
                .on_press(move |state: &mut State| {
                    if is_dir {
                        open_dir(state, path.clone());
                    } else {
                        open_file(state, path.clone());
                    }
                })
                .child(
                    text(name)
                        .font(body)
                        .color(if is_dir { ACCENT } else { TEXT })
                        .truncate(),
                ),
        );
    }
    panel = panel.child(list);

    if let Some(content) = &state.file_preview {
        let mut header = format!("{} · {} bytes", content.path, content.size);
        if content.truncated {
            header.push_str(" · truncated");
        }
        let text_body = if content.binary {
            "Binary file".to_string()
        } else {
            preview_text(content.text.clone().unwrap_or_default(), 12000)
        };
        panel = panel
            .child(el().key("file-rule").w_full().h(1.0).fill(LINE))
            .child(text(header).font(label).color(MUTED).truncate())
            .child(
                col()
                    .key("file-preview")
                    .w_full()
                    .h(260.0)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(
                        text(text_body)
                            .font(TextStyle::new(12.0, 400.0))
                            .color(TEXT)
                            .w_full()
                            .wrap(),
                    ),
            );
    }

    panel
}

fn view(state: &State, _cx: &mut Cx<State>) -> El {
    if state.show_skills {
        return skills_view(state);
    }
    let title = TextStyle::new(22.0, 620.0);
    let body = TextStyle::new(14.0, 400.0);
    let label = TextStyle::new(11.0, 540.0);
    let status_color = if !state.connected {
        BAD
    } else if state.busy {
        WARN
    } else {
        ACCENT
    };

    let mut sidebar = col()
        .key("sidebar")
        .w(280.0)
        .h_full()
        .padding(16.0)
        .gap(10.0)
        .fill(PANEL);
    sidebar = sidebar.child(
        row()
            .w_full()
            .justify_between()
            .center_y()
            .child(
                text("RPI Rune")
                    .font(TextStyle::new(18.0, 640.0))
                    .color(TEXT),
            )
            .child(
                el().key("add-project")
                    .padding(6.0)
                    .radius(6.0)
                    .fill(LINE)
                    .on_press_tx(add_project)
                    .child(text("+ project").font(label).color(TEXT)),
            ),
    );
    sidebar = sidebar.child(text("PROJECTS").font(label).color(MUTED));
    for project in &state.projects {
        let active = state.active_project.as_deref() == Some(project.id.as_str());
        let project_id = project.id.clone();
        sidebar = sidebar.child(
            col()
                .key(format!("project-{}", project.id))
                .w_full()
                .padding(8.0)
                .radius(6.0)
                .gap(2.0)
                .fill(if active { LINE } else { PANEL })
                .on_press(move |state: &mut State| select_project(state, project_id.clone()))
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .center_y()
                        .child(text(project.name.clone()).font(body).color(TEXT))
                        .child(
                            el().key(format!("trust-{}", project.id))
                                .padding(4.0)
                                .radius(4.0)
                                .fill(LINE)
                                .on_press({
                                    let project_id = project.id.clone();
                                    let trusted = project.trusted;
                                    move |state: &mut State| {
                                        set_project_trust(state, project_id.clone(), !trusted)
                                    }
                                })
                                .child(
                                    text(if project.trusted { "trusted" } else { "trust" })
                                        .font(label)
                                        .color(if project.trusted { ACCENT } else { BAD }),
                                ),
                        ),
                )
                .child(
                    text(format!(
                        "{} · {} sessions",
                        project.path, project.session_count
                    ))
                    .font(label)
                    .color(MUTED)
                    .truncate(),
                )
                .child(
                    text(if project.trusted {
                        "project skills enabled"
                    } else {
                        "project skills disabled · click trust"
                    })
                    .font(label)
                    .color(if project.trusted { MUTED } else { BAD }),
                ),
        );
    }

    if state.active_project.is_some() {
        sidebar = sidebar.child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(text("SESSIONS").font(label).color(MUTED))
                .child(
                    el().key("new-session")
                        .padding(6.0)
                        .radius(6.0)
                        .fill(LINE)
                        .on_press(|state: &mut State| create_session(state))
                        .child(text("+ session").font(label).color(TEXT)),
                ),
        );
        if state.sessions.is_empty() {
            sidebar = sidebar.child(text("No sessions yet").font(label).color(MUTED));
        }
        for session in &state.sessions {
            let active = state.active_session.as_deref() == Some(session.id.as_str());
            let session_id = session.id.clone();
            sidebar = sidebar.child(
                col()
                    .key(format!("session-{}", session.id))
                    .w_full()
                    .padding(8.0)
                    .radius(6.0)
                    .gap(2.0)
                    .fill(if active { LINE } else { PANEL })
                    .on_press(move |state: &mut State| open_session(state, session_id.clone()))
                    .child(
                        text(session.title.clone())
                            .font(body)
                            .color(TEXT)
                            .truncate(),
                    )
                    .child(text(short_id(&session.id)).font(label).color(MUTED)),
            );
        }
    }

    let mut main = col()
        .key("main")
        .grow(1.0)
        .h_full()
        .padding(22.0)
        .gap(12.0)
        .fill(BG);
    let skills_button = el()
        .key("toggle-skills")
        .padding(6.0)
        .radius(6.0)
        .fill(PANEL)
        .on_press(|state: &mut State| open_skills(state))
        .child(text("Skills").font(label).color(TEXT));
    let files_button = el()
        .key("toggle-files")
        .padding(6.0)
        .radius(6.0)
        .fill(if state.show_files { LINE } else { PANEL })
        .on_press(|state: &mut State| {
            state.show_files = !state.show_files;
            if state.show_files && state.files.is_empty() {
                request_files(state, String::new());
            }
        })
        .child(text("Files").font(label).color(TEXT));
    main = main.child(
        row()
            .w_full()
            .justify_between()
            .center_y()
            .child(text(state.title.clone()).font(title).color(TEXT))
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(skills_button)
                    .child(files_button)
                    .child(text(state.status.clone()).font(label).color(status_color)),
            ),
    );
    if let Some(error) = &state.error {
        main = main.child(
            col()
                .w_full()
                .padding(10.0)
                .radius(8.0)
                .gap(4.0)
                .fill(PANEL)
                .child(text("Error").font(label).color(BAD))
                .child(text(error.clone()).font(body).color(BAD).w_full().wrap()),
        );
    }

    let mut transcript = col()
        .key("transcript")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .scroll(ScrollSpec::stick_bottom());
    if state.transcript.is_empty() {
        transcript = transcript.child(
            text("Select a session or create one to begin.")
                .font(body)
                .color(MUTED)
                .w_full()
                .wrap(),
        );
    }
    for (index, item) in state.transcript.iter().enumerate() {
        match item {
            Item::Message(entry) => {
                let user = entry.role == "user";
                transcript = transcript.child(
                    col()
                        .key(format!("entry-{index}"))
                        .w_full()
                        .padding(12.0)
                        .radius(8.0)
                        .gap(4.0)
                        .fill(if user { PANEL } else { BG })
                        .child(
                            text(if user { "YOU" } else { "ASSISTANT" })
                                .font(label)
                                .color(if user { MUTED } else { ACCENT }),
                        )
                        .child(
                            text(entry.text.clone())
                                .font(body)
                                .color(TEXT)
                                .w_full()
                                .wrap(),
                        ),
                );
            }
            Item::Tool(card) => {
                let (status, color) = match card.status {
                    ToolStatus::Running => ("running", WARN),
                    ToolStatus::Ok => ("done", ACCENT),
                    ToolStatus::Error => ("error", BAD),
                };
                let mut output = tool_summary(card);
                if !card.output.is_empty() {
                    output.push_str("\n\n");
                    output.push_str(&card.output);
                }
                if let Some(diff) = card.details.get("diff").and_then(|value| value.as_str()) {
                    output.push_str("\n\n");
                    output.push_str(diff);
                }
                transcript = transcript.child(
                    col()
                        .key(format!("tool-{index}"))
                        .w_full()
                        .padding(10.0)
                        .radius(8.0)
                        .gap(4.0)
                        .fill(PANEL)
                        .child(
                            row()
                                .w_full()
                                .justify_between()
                                .child(
                                    text(format!("TOOL · {}", card.name))
                                        .font(label)
                                        .color(color),
                                )
                                .child(text(status).font(label).color(color)),
                        )
                        .child(
                            text(preview_text(output, 4000))
                                .font(TextStyle::new(12.0, 400.0))
                                .color(TEXT)
                                .w_full()
                                .wrap(),
                        ),
                );
            }
        }
    }

    let input = text_input(&state.input, body)
        .key("prompt")
        .label("Prompt")
        .placeholder("Ask anything...", MUTED)
        .grow(1.0)
        .min_w(0.0)
        .h(64.0)
        .padding(10.0)
        .radius(8.0)
        .fill(PANEL)
        .on_edit(|state: &mut State| &mut state.input)
        .on_submit(|state: &mut State, _tx| send_prompt(state));
    let send_label = if state.busy { "Running..." } else { "Send" };
    let send = el()
        .key("send")
        .padding(12.0)
        .radius(8.0)
        .fill(if state.busy { LINE } else { ACCENT })
        .on_press(|state: &mut State| send_prompt(state))
        .child(
            text(send_label)
                .font(label)
                .color(if state.busy { MUTED } else { BG }),
        );

    main = main.child(transcript);
    if let Some(card) = approval_card(state, label, body) {
        main = main.child(card);
    }
    main = main
        .child(row().w_full().gap(10.0).child(input).child(send))
        .child(
            text(format!(
                "host: {}  |  model: {}  |  protocol 0.1",
                if state.connected {
                    "connected"
                } else {
                    "offline"
                },
                state.model
            ))
            .font(label)
            .color(MUTED),
        );

    let mut root = row()
        .key("root")
        .w_full()
        .h_full()
        .fill(BG)
        .child(sidebar)
        .child(main);
    if state.show_files && state.active_project.is_some() {
        root = root.child(files_panel(state, label, body));
    }
    root
}

fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}
