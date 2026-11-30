//! Session lifecycle for M1: JSONL storage plus an rpi AgentHarness per open
//! session. The deterministic faux provider keeps M1 offline while the
//! persistence path is real.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use futures::future::BoxFuture;
use rpi_agent::{AgentEvent, AgentMessage, TextContentOrImage};
use rpi_ai::providers::faux::{FauxProvider, FauxScript};
use rpi_ai::types::{AssistantMessage, AssistantMessageEvent, Content, UserContent};
use rpi_ai::{Provider, ThinkingLevel};
use rpi_harness::agent_harness::AgentHarness;
use rpi_harness::session::jsonl::{
    JsonlSessionCreateOptions, JsonlSessionListOptions, JsonlSessionMetadata, JsonlSessionRepo,
    JsonlSessionRepoOptions,
};
use rpi_harness::session::memory::SystemClock;
use rpi_harness::session::session::{DefaultIdGenerator, Session};
use rpi_harness::session::types::{Entry, SessionStorage, TranscriptPageQuery};
use rpi_harness::types::{AgentHarnessOptions, AgentHarnessResources, HarnessTool, ToolReplay};
use rpi_rune_protocol::{
    ApprovalDecision, EngineEvent, RunRef, SessionEntryView, SessionSnapshot, SessionSummary,
};
use rpi_runtime::config::{AuthStore, ModelsConfig};
use rpi_runtime::{
    ModelRequest, ProviderRegistry, ResolvedModel, Runtime, RuntimeConfig, RuntimeSettings,
};
#[cfg(windows)]
use rpi_tools::create_powershell_tool;
use rpi_tools::{
    create_bash_tool, create_edit_tool, create_read_tool, create_write_tool, ExecutionToolContext,
    FileSystem, OsExecutionEnv,
};
use tokio::sync::mpsc;

use crate::approval::ApprovalBroker;
use crate::state::HostState;
use crate::store::Project;
use crate::Outgoing;

pub struct SessionRuntime {
    pub harness: Arc<AgentHarness>,
    pub busy: Arc<AtomicBool>,
    pub out: mpsc::UnboundedSender<Outgoing>,
    pub project_id: String,
    pub session_id: String,
    pub title: String,
    pub model: String,
}

fn key(project_id: &str, session_id: &str) -> String {
    format!("{project_id}:{session_id}")
}

pub async fn list(state: &HostState, project_id: &str) -> Result<Vec<SessionSummary>, String> {
    let project = state
        .projects
        .lock()
        .map_err(|_| "project registry lock poisoned".to_string())?
        .get(project_id)
        .ok_or_else(|| format!("project {project_id} not found"))?;
    let repo = repo_for(&project);
    let metas = repo
        .list_typed(&JsonlSessionListOptions {
            cwd: Some(project.path.clone()),
        })
        .await
        .map_err(|error| format!("list sessions: {error}"))?;
    Ok(metas
        .iter()
        .map(|meta| SessionSummary {
            id: meta.id.clone(),
            project_id: project_id.to_string(),
            title: title_of(meta),
            created_at: meta.created_at,
            updated_at: meta.modified_at,
        })
        .collect())
}

pub async fn create(state: &HostState, project_id: &str) -> Result<SessionSummary, String> {
    let project = state
        .projects
        .lock()
        .map_err(|_| "project registry lock poisoned".to_string())?
        .get(project_id)
        .ok_or_else(|| format!("project {project_id} not found"))?;
    let repo = repo_for(&project);
    let mut metadata = serde_json::Map::new();
    metadata.insert(
        "title".to_string(),
        serde_json::Value::String("New session".to_string()),
    );
    let storage = repo
        .create_typed(&JsonlSessionCreateOptions {
            id: None,
            parent_session_id: None,
            cwd: project.path.clone(),
            metadata: Some(metadata),
        })
        .await
        .map_err(|error| format!("create session: {error}"))?;
    let id = storage.metadata().id.clone();
    let created_at = storage.metadata().created_at;
    // Release the creation lease; the UI opens the session explicitly.
    drop(storage);
    Ok(SessionSummary {
        id,
        project_id: project_id.to_string(),
        title: "New session".to_string(),
        created_at,
        updated_at: now_ms(),
    })
}

pub async fn open(
    state: &HostState,
    project_id: &str,
    session_id: &str,
    out: mpsc::UnboundedSender<Outgoing>,
    approvals: Arc<ApprovalBroker>,
) -> Result<SessionSnapshot, String> {
    let existing = state
        .sessions
        .lock()
        .await
        .get(&key(project_id, session_id))
        .cloned();
    if let Some(runtime) = existing {
        return snapshot_of(&runtime).await;
    }
    let project = state
        .projects
        .lock()
        .map_err(|_| "project registry lock poisoned".to_string())?
        .get(project_id)
        .ok_or_else(|| format!("project {project_id} not found"))?;
    let repo = repo_for(&project);
    let metas = repo
        .list_typed_for_id(
            &JsonlSessionListOptions {
                cwd: Some(project.path.clone()),
            },
            session_id,
        )
        .await
        .map_err(|error| format!("find session: {error}"))?;
    let meta = metas
        .into_iter()
        .find(|meta| meta.id == session_id)
        .ok_or_else(|| format!("session {session_id} not found"))?;
    let storage = repo
        .open_by_jsonl_metadata(&meta)
        .await
        .map_err(|error| format!("open session: {error}"))?;
    storage
        .acquire_writer_lease()
        .await
        .map_err(|error| format!("acquire session lease: {error}"))?;
    let title = title_of(&meta);
    let session = Session::new(Arc::new(storage), None);
    let skill_settings = state
        .skill_settings
        .lock()
        .map_err(|_| "skill settings lock poisoned".to_string())?
        .clone();
    let runtime = build_runtime(
        session,
        &project,
        session_id,
        &title,
        out,
        approvals,
        skill_settings,
    )
    .await?;
    let snapshot = snapshot_of(&runtime).await?;
    state
        .sessions
        .lock()
        .await
        .insert(key(project_id, session_id), Arc::new(runtime));
    Ok(snapshot)
}

pub async fn prompt(
    state: &HostState,
    project_id: &str,
    session_id: &str,
    text: String,
) -> Result<RunRef, String> {
    let runtime = state
        .sessions
        .lock()
        .await
        .get(&key(project_id, session_id))
        .cloned()
        .ok_or_else(|| "open the session before sending a prompt".to_string())?;
    if runtime.busy.swap(true, Ordering::SeqCst) {
        return Err("session is already running".to_string());
    }

    let harness = Arc::clone(&runtime.harness);
    let out = runtime.out.clone();
    let id = runtime.session_id.clone();
    let busy = Arc::clone(&runtime.busy);
    let run_id = format!("run-{}", now_ms());
    tokio::spawn(async move {
        let result = harness.lane("main").prompt_text(&text, Vec::new()).await;
        if let Err(error) = result {
            let _ = out.send(Outgoing::Notification(
                rpi_rune_protocol::RpcNotification::session_event(
                    &id,
                    &EngineEvent::Error {
                        message: format!("prompt failed: {error}"),
                    },
                ),
            ));
        }
        busy.store(false, Ordering::SeqCst);
    });
    Ok(RunRef { run_id })
}

async fn snapshot_of(runtime: &SessionRuntime) -> Result<SessionSnapshot, String> {
    let page = runtime
        .harness
        .transcript_page(&TranscriptPageQuery {
            limit: 200,
            before_id: None,
        })
        .await
        .map_err(|error| format!("read transcript: {error}"))?;
    let entries = page
        .map(|page| page.entries.iter().filter_map(entry_view).collect())
        .unwrap_or_default();
    Ok(SessionSnapshot {
        project_id: runtime.project_id.clone(),
        session_id: runtime.session_id.clone(),
        title: runtime.title.clone(),
        model: Some(runtime.model.clone()),
        entries,
    })
}

async fn build_runtime(
    session: Session,
    project: &Project,
    session_id: &str,
    title: &str,
    out: mpsc::UnboundedSender<Outgoing>,
    approvals: Arc<ApprovalBroker>,
    skill_settings: crate::skill_settings::SkillSettings,
) -> Result<SessionRuntime, String> {
    let live = resolve_live_model();
    let (model, models, thinking, model_label) = match live {
        Some(resolved) => {
            let label = format!("{}/{}", resolved.model.provider, resolved.model.id);
            (
                resolved.model,
                resolved.providers,
                resolved.thinking_level,
                label,
            )
        }
        None => {
            let mut script = FauxScript::new();
            for _ in 0..64 {
                script = script.with_text(
                    "M2 faux reply: no live provider is configured. Set ANTHROPIC_API_KEY or OPENAI_API_KEY, or add models.json, and reopen the session.",
                );
            }
            let provider = FauxProvider::new(script);
            let model = provider.default_model().clone();
            let provider: Arc<dyn Provider> = provider;
            (
                model,
                vec![provider],
                ThinkingLevel::Off,
                "faux/faux".to_string(),
            )
        }
    };
    eprintln!("rpi-rune-host: session {session_id} model {model_label}");

    let active_skills =
        crate::skills::active_skills(&project.path, project.trusted, &skill_settings).await;
    let system_prompt = format!(
        "You are RPI Rune, a desktop coding agent working in {}.\nReply concisely and use tools when they are available.",
        project.path
    );
    let emitter: Arc<dyn rpi_agent::AgentEmitter> = Arc::new(SessionEmitter {
        session_id: session_id.to_string(),
        out: out.clone(),
    });
    let env = Arc::new(OsExecutionEnv::with_cwd(PathBuf::from(&project.path)));
    let env_dyn: Arc<dyn rpi_tools::ExecutionEnv> = env.clone();
    let mut_env: Arc<dyn rpi_tools::MutatingEnv> = env;
    let tool_context = ExecutionToolContext::new(env_dyn, Some(mut_env));
    let mut tools = vec![
        HarnessTool::new(create_read_tool(&tool_context, None)).with_replay(ToolReplay::Safe),
        HarnessTool::new(create_write_tool(&tool_context)),
        HarnessTool::new(create_edit_tool(&tool_context)),
        HarnessTool::new(create_bash_tool(&tool_context, None)),
    ];
    #[cfg(windows)]
    tools.push(HarnessTool::new(create_powershell_tool(&tool_context)));
    let mut active_tools = vec![
        "read".to_string(),
        "write".to_string(),
        "edit".to_string(),
        "bash".to_string(),
    ];
    #[cfg(windows)]
    active_tools.push("powershell".to_string());

    let session_allow = Arc::new(Mutex::new(HashSet::<String>::new()));
    let allow_for_hook = Arc::clone(&session_allow);
    let broker = Arc::clone(&approvals);
    let session_for_hook = session_id.to_string();
    let before_tool_call: rpi_agent::BeforeToolCall = Arc::new(move |context, _signal| {
        let broker = Arc::clone(&broker);
        let allow_for_hook = Arc::clone(&allow_for_hook);
        let session_id = session_for_hook.clone();
        let tool = context.tool_call.name.clone();
        let args = context.args.clone();
        Box::pin(async move {
            if tool == "read" {
                return None;
            }
            if let Ok(allowed) = allow_for_hook.lock() {
                if allowed.contains(&tool) {
                    return None;
                }
            }
            match broker.request(&session_id, &tool, args).await {
                ApprovalDecision::Allow => None,
                ApprovalDecision::AllowSession => {
                    if let Ok(mut allowed) = allow_for_hook.lock() {
                        allowed.insert(tool);
                    }
                    None
                }
                ApprovalDecision::Deny => Some(rpi_agent::BeforeToolCallResult {
                    block: true,
                    reason: Some("The user denied this tool call.".to_string()),
                    terminate: false,
                    args: None,
                }),
            }
        })
    });
    let options = AgentHarnessOptions {
        model,
        models,
        thinking_level: thinking,
        session,
        tools,
        active_tool_names: active_tools,
        before_tool_call: Some(before_tool_call),
        resources: AgentHarnessResources {
            skills: if active_skills.is_empty() {
                None
            } else {
                Some(active_skills)
            },
            ..Default::default()
        },
        system_prompt: Some(system_prompt),
        agent_emitter: Some(emitter),
        allow_existing_session: true,
        ..Default::default()
    };
    let harness = AgentHarness::create(options)
        .await
        .map_err(|error| format!("create harness: {error}"))?;
    Ok(SessionRuntime {
        harness: Arc::new(harness),
        busy: Arc::new(AtomicBool::new(false)),
        out,
        project_id: project.id.clone(),
        session_id: session_id.to_string(),
        title: title.to_string(),
        model: model_label,
    })
}

fn resolve_live_model() -> Option<ResolvedModel> {
    let agent_dir = std::env::var_os("RPI_CODING_AGENT_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(|home| PathBuf::from(home).join(".rpi").join("agent"))
        })?;
    let models = std::fs::read_to_string(agent_dir.join("models.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<ModelsConfig>(&text).ok())
        .unwrap_or_default();
    let credentials = std::fs::read_to_string(agent_dir.join("auth.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<AuthStore>(&text).ok())
        .unwrap_or_default();

    let provider = std::env::var("RPI_RUNE_PROVIDER").ok();
    let model = std::env::var("RPI_RUNE_MODEL").ok();
    let settings = RuntimeSettings {
        default_provider: provider.clone(),
        default_model: model.clone(),
        default_thinking_level: std::env::var("RPI_RUNE_THINKING").ok(),
        ..Default::default()
    };
    let config = RuntimeConfig {
        models,
        credentials,
        settings,
    };
    let registry = ProviderRegistry::default();
    let values: BTreeMap<String, String> = std::env::vars().collect();
    let request = ModelRequest {
        provider: provider.as_deref(),
        model: model.as_deref(),
        ..Default::default()
    };
    match Runtime::new(&config, &registry, &values, &request) {
        Ok(runtime) => Some((*runtime.current()).clone()),
        Err(error) => {
            eprintln!("rpi-rune-host: no live provider: {error}");
            None
        }
    }
}

fn repo_for(project: &Project) -> JsonlSessionRepo {
    let root = PathBuf::from(&project.path).join(".rpi").join("sessions");
    let env = Arc::new(OsExecutionEnv::with_cwd(PathBuf::from(&project.path)));
    let fs: Arc<dyn FileSystem> = env;
    JsonlSessionRepo::new(
        JsonlSessionRepoOptions {
            fs,
            sessions_root: root.to_string_lossy().into_owned(),
            clock: Arc::new(SystemClock),
            ids: Arc::new(DefaultIdGenerator::new()),
        },
        project.path.clone(),
    )
}

fn title_of(meta: &JsonlSessionMetadata) -> String {
    meta.metadata
        .as_ref()
        .and_then(|metadata| metadata.get("title"))
        .and_then(|title| title.as_str())
        .filter(|title| !title.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("Session {}", &meta.id[..meta.id.len().min(8)]))
}

fn entry_view(entry: &Entry) -> Option<SessionEntryView> {
    let Entry::Message(message) = entry else {
        return None;
    };
    let (role, text) = match &message.message {
        AgentMessage::User(user) => ("user", user_text(&user.content)),
        AgentMessage::Assistant(assistant) => ("assistant", assistant_text(assistant)),
        _ => return None,
    };
    if text.trim().is_empty() {
        return None;
    }
    Some(SessionEntryView {
        role: role.to_string(),
        text,
    })
}

fn user_text(content: &UserContent) -> String {
    match content {
        UserContent::Text(text) => text.clone(),
        UserContent::Blocks(blocks) => blocks
            .iter()
            .filter_map(|block| match block {
                Content::Text(text) => Some(text.text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

fn assistant_text(message: &AssistantMessage) -> String {
    message
        .content
        .iter()
        .filter_map(|content| match content {
            Content::Text(text) => Some(text.text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("")
}

fn preview(text: String, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text;
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push_str("\n... (truncated)");
    out
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

struct SessionEmitter {
    session_id: String,
    out: mpsc::UnboundedSender<Outgoing>,
}

impl SessionEmitter {
    fn forward(&self, event: AgentEvent) {
        let engine_event = match event {
            AgentEvent::AgentStart => Some(EngineEvent::RunStarted {
                run_id: self.session_id.clone(),
            }),
            AgentEvent::MessageStart { message, .. } => Some(EngineEvent::MessageStarted {
                role: message.role().as_str().to_string(),
            }),
            AgentEvent::MessageUpdate {
                assistant_message_event,
                ..
            } => match *assistant_message_event {
                AssistantMessageEvent::TextDelta { delta, .. } => Some(EngineEvent::Delta {
                    channel: rpi_rune_protocol::DeltaChannel::Text,
                    text: delta,
                }),
                AssistantMessageEvent::ThinkingDelta { delta, .. } => Some(EngineEvent::Delta {
                    channel: rpi_rune_protocol::DeltaChannel::Thinking,
                    text: delta,
                }),
                AssistantMessageEvent::Error { error, .. } => Some(EngineEvent::Error {
                    message: error
                        .error_message
                        .clone()
                        .unwrap_or_else(|| "provider returned an error".to_string()),
                }),
                _ => None,
            },
            AgentEvent::MessageEnd {
                message: AgentMessage::Assistant(assistant),
                ..
            } => Some(EngineEvent::MessageCompleted {
                text: assistant_text(&assistant),
                thinking: String::new(),
            }),
            AgentEvent::ToolExecutionStart {
                tool_call_id,
                tool_name,
                args,
            } => Some(EngineEvent::ToolStarted {
                tool_call_id,
                tool_name,
                args,
            }),
            AgentEvent::ToolExecutionEnd {
                tool_call_id,
                tool_name,
                result,
                is_error,
            } => {
                let output = result
                    .content
                    .iter()
                    .filter_map(|block| match block {
                        TextContentOrImage::Text(text) => Some(text.text.as_str()),
                        TextContentOrImage::Image(_) => None,
                    })
                    .collect::<Vec<_>>()
                    .join(
                        "
",
                    );
                Some(EngineEvent::ToolCompleted {
                    tool_call_id,
                    tool_name,
                    is_error,
                    output: preview(output, 8000),
                    details: result.details.clone(),
                })
            }
            AgentEvent::AgentEnd { .. } => Some(EngineEvent::RunFinished),
            _ => None,
        };
        if let Some(event) = engine_event {
            let _ = self.out.send(Outgoing::Notification(
                rpi_rune_protocol::RpcNotification::session_event(&self.session_id, &event),
            ));
        }
    }
}

impl rpi_agent::AgentEmitter for SessionEmitter {
    fn emit(&self, event: AgentEvent) -> BoxFuture<'static, ()> {
        self.forward(event);
        Box::pin(async {})
    }

    fn try_emit(&self, event: AgentEvent) {
        self.forward(event);
    }
}
