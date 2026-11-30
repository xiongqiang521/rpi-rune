//! M0 agent host: accepts one local named-pipe client and streams a real rpi
//! agent run driven by the deterministic faux provider.
//!
//! This is deliberately the smallest vertical slice. It proves the Rune UI ->
//! named pipe -> rpi AgentEvent -> Rune UI loop before sessions, projects,
//! MCP and skills are layered on in M1+.

#![forbid(unsafe_code)]

mod approval;
mod files;
mod sessions;
mod skill_settings;
mod skills;
mod state;
mod store;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rpi_agent::{AgentBuilder, AgentEvent, AgentMessage};
use rpi_ai::providers::faux::{FauxProvider, FauxScript};
use rpi_ai::types::{AssistantMessageEvent, Content};
use rpi_ai::Provider;
use rpi_rune_protocol::{
    method, AddProjectParams, ApprovalResolveParams, CreateSessionParams, DemoStartParams,
    DemoStartResult, EngineEvent, FilesListParams, FilesReadParams, HelloParams, HostInfo,
    OpenSessionParams, ProjectSummary, ProjectTrustParams, PromptParams, RpcNotification,
    RpcRequest, RpcResponse, SessionListParams, SkillCreateParams, SkillReadParams,
    SkillStateParams, SkillWriteParams, SkillsListParams, DEFAULT_PIPE, MAX_FRAME_BYTES,
    PROTOCOL_VERSION,
};
use state::HostState;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

#[derive(Debug)]
pub(crate) enum Outgoing {
    Response(RpcResponse),
    Notification(RpcNotification),
}

fn send(tx: &mpsc::UnboundedSender<Outgoing>, event: EngineEvent) {
    let _ = tx.send(Outgoing::Notification(RpcNotification::event(&event)));
}

fn respond(tx: &mpsc::UnboundedSender<Outgoing>, response: RpcResponse) {
    let _ = tx.send(Outgoing::Response(response));
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_target(false)
        .try_init()
        .ok();

    let pipe = arg_value("--pipe").unwrap_or_else(|| DEFAULT_PIPE.to_string());
    eprintln!("rpi-rune-host: listening on {pipe}");

    #[cfg(windows)]
    let state = match HostState::load() {
        Ok(state) => Arc::new(state),
        Err(error) => {
            eprintln!("rpi-rune-host: state: {error}");
            std::process::exit(1);
        }
    };
    #[cfg(windows)]
    if let Err(error) = serve_windows(pipe, state).await {
        eprintln!("rpi-rune-host: fatal: {error}");
        std::process::exit(1);
    }

    #[cfg(not(windows))]
    {
        let _ = pipe;
        eprintln!("rpi-rune-host: M0 only implements the Windows named-pipe transport");
        std::process::exit(2);
    }
}

fn arg_value(name: &str) -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == name {
            return args.next();
        }
        if let Some(value) = arg.strip_prefix(&format!("{name}=")) {
            return Some(value.to_string());
        }
    }
    None
}

#[cfg(windows)]
async fn serve_windows(pipe: String, state: Arc<HostState>) -> std::io::Result<()> {
    use tokio::net::windows::named_pipe::ServerOptions;

    let mut first = true;
    let mut had_client = false;
    loop {
        let server = ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create(&pipe)?;
        first = false;

        let connected = if had_client {
            tokio::select! {
                result = server.connect() => result,
                _ = tokio::time::sleep(Duration::from_secs(30)) => {
                    eprintln!("rpi-rune-host: no client for 30s; exiting");
                    return Ok(());
                }
            }
        } else {
            server.connect().await
        };
        if let Err(error) = connected {
            eprintln!("rpi-rune-host: connect failed: {error}");
            continue;
        }
        had_client = true;
        eprintln!("rpi-rune-host: client connected");

        if let Err(error) = handle_connection(server, Arc::clone(&state)).await {
            eprintln!("rpi-rune-host: connection ended: {error}");
        }
        eprintln!("rpi-rune-host: client disconnected");
    }
}

#[cfg(windows)]
async fn handle_connection(
    server: tokio::net::windows::named_pipe::NamedPipeServer,
    state: Arc<HostState>,
) -> std::io::Result<()> {
    let (mut reader, mut writer) = tokio::io::split(server);
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Outgoing>();
    let approvals = approval::ApprovalBroker::new(out_tx.clone());

    let writer_task = tokio::spawn(async move {
        while let Some(outgoing) = out_rx.recv().await {
            let frame = match outgoing {
                Outgoing::Response(response) => rpi_rune_protocol::encode_frame(&response),
                Outgoing::Notification(notification) => {
                    rpi_rune_protocol::encode_frame(&notification)
                }
            };
            let frame = match frame {
                Ok(frame) => frame,
                Err(error) => {
                    eprintln!("rpi-rune-host: encode failed: {error}");
                    break;
                }
            };
            if let Err(error) = writer.write_all(&frame).await {
                eprintln!("rpi-rune-host: write failed: {error}");
                break;
            }
            if let Err(error) = writer.flush().await {
                eprintln!("rpi-rune-host: flush failed: {error}");
                break;
            }
        }
    });

    let hello_payload = match read_payload(&mut reader).await {
        Ok(payload) => payload,
        Err(error) => {
            eprintln!("rpi-rune-host: handshake read failed: {error}");
            let _ = writer_task.await;
            return Ok(());
        }
    };
    let hello: RpcRequest = match rpi_rune_protocol::decode_payload(&hello_payload) {
        Ok(hello) => hello,
        Err(error) => {
            eprintln!("rpi-rune-host: handshake JSON failed: {error}");
            let _ = writer_task.await;
            return Ok(());
        }
    };
    if hello.method != method::HELLO {
        respond(
            &out_tx,
            RpcResponse::error(hello.id, -32600, "expected system.hello"),
        );
        drop(out_tx);
        let _ = writer_task.await;
        return Ok(());
    }
    let _hello: HelloParams = match serde_json::from_value(hello.params.clone()) {
        Ok(hello) => hello,
        Err(error) => {
            respond(
                &out_tx,
                RpcResponse::error(hello.id, -32602, format!("bad hello: {error}")),
            );
            drop(out_tx);
            let _ = writer_task.await;
            return Ok(());
        }
    };
    respond(
        &out_tx,
        RpcResponse::ok(
            hello.id,
            HostInfo {
                name: "rpi-rune-host".into(),
                version: env!("CARGO_PKG_VERSION").into(),
                protocol: PROTOCOL_VERSION.into(),
                pid: std::process::id(),
                rpi: "0.33.0".into(),
            },
        ),
    );

    let run_ids = Arc::new(AtomicU64::new(1));
    let mut agents: tokio::task::JoinSet<()> = tokio::task::JoinSet::new();

    loop {
        let payload = match read_payload(&mut reader).await {
            Ok(payload) => payload,
            Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(error) => {
                eprintln!("rpi-rune-host: read failed: {error}");
                break;
            }
        };
        let request: RpcRequest = match rpi_rune_protocol::decode_payload(&payload) {
            Ok(request) => request,
            Err(error) => {
                respond(
                    &out_tx,
                    RpcResponse::error(0, -32700, format!("bad JSON: {error}")),
                );
                continue;
            }
        };
        match request.method.as_str() {
            method::PING => {
                respond(&out_tx, RpcResponse::ok(request.id, "pong"));
            }
            method::SHUTDOWN => {
                respond(&out_tx, RpcResponse::ok(request.id, "bye"));
                break;
            }
            method::PROJECTS_LIST => match list_projects(&state).await {
                Ok(projects) => respond(&out_tx, RpcResponse::ok(request.id, projects)),
                Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
            },
            method::PROJECTS_ADD => {
                let params: AddProjectParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(request.id, -32602, format!("bad project: {error}")),
                        );
                        continue;
                    }
                };
                let added = state
                    .projects
                    .lock()
                    .map_err(|_| "project registry lock poisoned".to_string())
                    .and_then(|mut store| store.add(&params.path));
                match added {
                    Ok(project) => {
                        let summary = project_summary(&state, project).await;
                        respond(&out_tx, RpcResponse::ok(request.id, summary));
                    }
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::PROJECTS_TRUST => {
                let params: ProjectTrustParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(request.id, -32602, format!("bad trust: {error}")),
                        );
                        continue;
                    }
                };
                if let Err(error) = ensure_sessions_idle(&state).await {
                    respond(&out_tx, RpcResponse::error(request.id, -32000, error));
                    continue;
                }
                let changed = state
                    .projects
                    .lock()
                    .map_err(|_| "project registry lock poisoned".to_string())
                    .and_then(|mut store| store.set_trusted(&params.project_id, params.trusted));
                match changed {
                    Ok(project) => {
                        state
                            .sessions
                            .lock()
                            .await
                            .retain(|_, runtime| runtime.project_id != project.id);
                        let summary = project_summary(&state, project).await;
                        respond(&out_tx, RpcResponse::ok(request.id, summary));
                    }
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::SESSIONS_LIST => {
                let params: SessionListParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(request.id, -32602, format!("bad list: {error}")),
                        );
                        continue;
                    }
                };
                match sessions::list(&state, &params.project_id).await {
                    Ok(sessions) => respond(&out_tx, RpcResponse::ok(request.id, sessions)),
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::SESSIONS_CREATE => {
                let params: CreateSessionParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(request.id, -32602, format!("bad create: {error}")),
                        );
                        continue;
                    }
                };
                match sessions::create(&state, &params.project_id).await {
                    Ok(session) => respond(&out_tx, RpcResponse::ok(request.id, session)),
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::SESSIONS_OPEN => {
                let params: OpenSessionParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(request.id, -32602, format!("bad open: {error}")),
                        );
                        continue;
                    }
                };
                match sessions::open(
                    &state,
                    &params.project_id,
                    &params.session_id,
                    out_tx.clone(),
                    Arc::clone(&approvals),
                )
                .await
                {
                    Ok(snapshot) => respond(&out_tx, RpcResponse::ok(request.id, snapshot)),
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::SESSIONS_PROMPT => {
                let params: PromptParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(request.id, -32602, format!("bad prompt: {error}")),
                        );
                        continue;
                    }
                };
                match sessions::prompt(&state, &params.project_id, &params.session_id, params.text)
                    .await
                {
                    Ok(run) => respond(&out_tx, RpcResponse::ok(request.id, run)),
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::SKILLS_LIST => {
                let params: SkillsListParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(
                                request.id,
                                -32602,
                                format!("bad skills.list: {error}"),
                            ),
                        );
                        continue;
                    }
                };
                match skills::list(&state, params.project_id.as_deref()).await {
                    Ok(listing) => respond(&out_tx, RpcResponse::ok(request.id, listing)),
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::SKILLS_READ => {
                let params: SkillReadParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(
                                request.id,
                                -32602,
                                format!("bad skills.read: {error}"),
                            ),
                        );
                        continue;
                    }
                };
                match skills::read(&state, params.project_id.as_deref(), &params.path) {
                    Ok(file) => respond(&out_tx, RpcResponse::ok(request.id, file)),
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::SKILLS_WRITE => {
                let params: SkillWriteParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(
                                request.id,
                                -32602,
                                format!("bad skills.write: {error}"),
                            ),
                        );
                        continue;
                    }
                };
                if let Err(error) = ensure_sessions_idle(&state).await {
                    respond(&out_tx, RpcResponse::error(request.id, -32000, error));
                    continue;
                }
                match skills::write(
                    &state,
                    params.project_id.as_deref(),
                    &params.path,
                    &params.content,
                ) {
                    Ok(file) => {
                        state.sessions.lock().await.clear();
                        respond(&out_tx, RpcResponse::ok(request.id, file));
                    }
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::SKILLS_CREATE => {
                let params: SkillCreateParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(
                                request.id,
                                -32602,
                                format!("bad skills.create: {error}"),
                            ),
                        );
                        continue;
                    }
                };
                if let Err(error) = ensure_sessions_idle(&state).await {
                    respond(&out_tx, RpcResponse::error(request.id, -32000, error));
                    continue;
                }
                match skills::create(&state, params) {
                    Ok(file) => {
                        state.sessions.lock().await.clear();
                        respond(&out_tx, RpcResponse::ok(request.id, file));
                    }
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::SKILLS_SET_STATE => {
                let params: SkillStateParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(
                                request.id,
                                -32602,
                                format!("bad skills.set_state: {error}"),
                            ),
                        );
                        continue;
                    }
                };
                if let Err(error) = ensure_sessions_idle(&state).await {
                    respond(&out_tx, RpcResponse::error(request.id, -32000, error));
                    continue;
                }
                match skills::set_state(&state, params) {
                    Ok(updated) => {
                        state.sessions.lock().await.clear();
                        respond(&out_tx, RpcResponse::ok(request.id, updated));
                    }
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::FILES_LIST => {
                let params: FilesListParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(
                                request.id,
                                -32602,
                                format!("bad files.list: {error}"),
                            ),
                        );
                        continue;
                    }
                };
                match files::list(&state, &params.project_id, &params.path) {
                    Ok(listing) => respond(&out_tx, RpcResponse::ok(request.id, listing)),
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::FILES_READ => {
                let params: FilesReadParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(
                                request.id,
                                -32602,
                                format!("bad files.read: {error}"),
                            ),
                        );
                        continue;
                    }
                };
                match files::read(&state, &params.project_id, &params.path) {
                    Ok(content) => respond(&out_tx, RpcResponse::ok(request.id, content)),
                    Err(error) => respond(&out_tx, RpcResponse::error(request.id, -32000, error)),
                }
            }
            method::APPROVALS_RESOLVE => {
                let params: ApprovalResolveParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(
                                request.id,
                                -32602,
                                format!("bad approval: {error}"),
                            ),
                        );
                        continue;
                    }
                };
                let resolved = approvals.resolve_params(params);
                respond(&out_tx, RpcResponse::ok(request.id, resolved));
            }
            method::DEMO_START => {
                let params: DemoStartParams = match serde_json::from_value(request.params) {
                    Ok(params) => params,
                    Err(error) => {
                        respond(
                            &out_tx,
                            RpcResponse::error(request.id, -32602, format!("bad prompt: {error}")),
                        );
                        continue;
                    }
                };
                let run_id = format!("run-{}", run_ids.fetch_add(1, Ordering::Relaxed));
                respond(
                    &out_tx,
                    RpcResponse::ok(
                        request.id,
                        DemoStartResult {
                            run_id: run_id.clone(),
                        },
                    ),
                );
                let tx = out_tx.clone();
                agents.spawn(async move {
                    run_faux_agent(params.prompt, run_id, tx).await;
                });
            }
            other => {
                respond(
                    &out_tx,
                    RpcResponse::error(request.id, -32601, format!("unknown method: {other}")),
                );
            }
        }
    }

    agents.abort_all();
    state.sessions.lock().await.clear();
    drop(out_tx);
    let _ = writer_task.await;
    Ok(())
}

async fn ensure_sessions_idle(state: &HostState) -> Result<(), String> {
    let open = state.sessions.lock().await;
    if open
        .values()
        .any(|runtime| runtime.busy.load(Ordering::SeqCst))
    {
        return Err("wait for the running session to finish first".to_string());
    }
    Ok(())
}

async fn project_summary(state: &HostState, project: crate::store::Project) -> ProjectSummary {
    let session_count = sessions::list(state, &project.id)
        .await
        .map(|sessions| sessions.len())
        .unwrap_or(0);
    ProjectSummary {
        id: project.id,
        path: project.path,
        name: project.name,
        session_count,
        trusted: project.trusted,
    }
}

async fn list_projects(state: &HostState) -> Result<Vec<ProjectSummary>, String> {
    let projects = state
        .projects
        .lock()
        .map_err(|_| "project registry lock poisoned".to_string())?
        .list();
    let mut summaries = Vec::with_capacity(projects.len());
    for project in projects {
        let session_count = sessions::list(state, &project.id)
            .await
            .map(|sessions| sessions.len())
            .unwrap_or(0);
        summaries.push(ProjectSummary {
            id: project.id,
            path: project.path,
            name: project.name,
            session_count,
            trusted: project.trusted,
        });
    }
    Ok(summaries)
}

async fn read_payload<R>(reader: &mut R) -> std::io::Result<Vec<u8>>
where
    R: AsyncRead + Unpin,
{
    let mut length = [0u8; 4];
    reader.read_exact(&mut length).await?;
    let length = u32::from_le_bytes(length) as usize;
    if length > MAX_FRAME_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("frame is {length} bytes"),
        ));
    }
    let mut payload = vec![0u8; length];
    reader.read_exact(&mut payload).await?;
    Ok(payload)
}

async fn run_faux_agent(prompt: String, run_id: String, tx: mpsc::UnboundedSender<Outgoing>) {
    send(
        &tx,
        EngineEvent::RunStarted {
            run_id: run_id.clone(),
        },
    );

    let script = FauxScript::new()
        .with_text(format!(
            "Hello from rpi.\n\nYou said: **{prompt}**\n\nThis reply was produced by the deterministic faux provider, streamed through rpi-agent, across a Windows named pipe, and rendered by Rune."
        ));
    let provider = FauxProvider::new(script);
    let model = provider.default_model().clone();

    let agent = match AgentBuilder::new()
        .model(model)
        .stream_fn(make_stream_fn(provider))
        .build()
    {
        Ok(agent) => Arc::new(agent),
        Err(error) => {
            send(
                &tx,
                EngineEvent::Error {
                    message: format!("agent build failed: {error}"),
                },
            );
            return;
        }
    };

    let mut events = agent.subscribe();
    let run = tokio::spawn({
        let agent = Arc::clone(&agent);
        async move { agent.prompt(prompt).await }
    });

    loop {
        match events.recv().await {
            Ok(AgentEvent::MessageStart { message, .. }) => {
                send(
                    &tx,
                    EngineEvent::MessageStarted {
                        role: message.role().as_str().to_string(),
                    },
                );
            }
            Ok(AgentEvent::MessageUpdate {
                assistant_message_event,
                ..
            }) => match *assistant_message_event {
                AssistantMessageEvent::TextDelta { delta, .. } => {
                    send(
                        &tx,
                        EngineEvent::Delta {
                            channel: rpi_rune_protocol::DeltaChannel::Text,
                            text: delta,
                        },
                    );
                }
                AssistantMessageEvent::ThinkingDelta { delta, .. } => {
                    send(
                        &tx,
                        EngineEvent::Delta {
                            channel: rpi_rune_protocol::DeltaChannel::Thinking,
                            text: delta,
                        },
                    );
                }
                AssistantMessageEvent::Error { error, .. } => {
                    let (text, thinking) = extract_message(&error);
                    send(&tx, EngineEvent::MessageCompleted { text, thinking });
                    send(
                        &tx,
                        EngineEvent::Error {
                            message: "provider returned an error".into(),
                        },
                    );
                }
                _ => {}
            },
            Ok(AgentEvent::MessageEnd { message, .. }) => {
                if let AgentMessage::Assistant(assistant) = message {
                    let (text, thinking) = extract_message(&assistant);
                    send(&tx, EngineEvent::MessageCompleted { text, thinking });
                }
            }
            Ok(AgentEvent::AgentEnd { .. }) => {
                send(&tx, EngineEvent::RunFinished);
                break;
            }
            Ok(_) => {}
            Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                send(
                    &tx,
                    EngineEvent::Error {
                        message: format!("UI fell behind by {skipped} agent events"),
                    },
                );
            }
            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
        }
    }

    match run.await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => send(
            &tx,
            EngineEvent::Error {
                message: format!("run failed: {error}"),
            },
        ),
        Err(error) => send(
            &tx,
            EngineEvent::Error {
                message: format!("run task failed: {error}"),
            },
        ),
    }
}

fn extract_message(message: &rpi_ai::types::AssistantMessage) -> (String, String) {
    let mut text = String::new();
    let mut thinking = String::new();
    for content in &message.content {
        match content {
            Content::Text(block) => text.push_str(&block.text),
            Content::Thinking(block) => thinking.push_str(&block.thinking),
            _ => {}
        }
    }
    (text, thinking)
}

/// Bridge the synchronous StreamFn to the async faux provider.
///
/// FauxProvider::stream_simple spawns its producer before the future resolves,
/// so the returned stream is immediately usable. block_in_place requires the
/// multi-thread Tokio runtime used by main.
fn make_stream_fn(provider: Arc<FauxProvider>) -> rpi_agent::StreamFn {
    rpi_agent::stream_fn(move |model, context, options| {
        let provider = Arc::clone(&provider);
        let model = model.clone();
        let context = context.clone();
        let options = options.clone();
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current()
                .block_on(async move { provider.stream_simple(&model, &context, &options).await })
        })
    })
}
