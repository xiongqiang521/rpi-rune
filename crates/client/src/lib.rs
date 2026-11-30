//! Blocking UI-side client for the local rpi-rune agent host.
//!
//! The client owns one background thread with a current-thread Tokio runtime.
//! It connects to the host pipe, writes requests from a channel, and pushes
//! session events and request responses into shared queues that the Rune UI
//! drains from its poll hook.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rpi_rune_protocol::{
    decode_payload, notify, read_frame, write_frame, ApprovalRequest, DemoStartParams, EngineEvent,
    HelloParams, RpcNotification, RpcRequest, RpcResponse, SessionEvent, DEFAULT_PIPE,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

/// Called after a shared queue changes, so the UI can wake its event loop.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

pub struct EngineClient {
    tx: mpsc::UnboundedSender<RpcRequest>,
    events: Arc<Mutex<Vec<SessionEvent>>>,
    responses: Arc<Mutex<HashMap<u64, RpcResponse>>>,
    approvals: Arc<Mutex<Vec<ApprovalRequest>>>,
    connected: Arc<AtomicBool>,
    next_id: AtomicU64,
}

impl EngineClient {
    /// Start a client. Connection retries for up to 15 seconds in the background.
    pub fn connect(
        pipe: impl Into<String>,
        events: Arc<Mutex<Vec<SessionEvent>>>,
        wake: Waker,
    ) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let connected = Arc::new(AtomicBool::new(false));
        let responses = Arc::new(Mutex::new(HashMap::new()));
        let approvals = Arc::new(Mutex::new(Vec::new()));
        let pipe = pipe.into();
        let thread_events = Arc::clone(&events);
        let thread_responses = Arc::clone(&responses);
        let thread_approvals = Arc::clone(&approvals);
        let thread_connected = Arc::clone(&connected);
        let _ = thread::Builder::new()
            .name("rpi-rune-ipc".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        push_event(
                            &thread_events,
                            SessionEvent {
                                session_id: "system".into(),
                                event: EngineEvent::Error {
                                    message: format!("cannot start IPC runtime: {error}"),
                                },
                            },
                            &wake,
                        );
                        return;
                    }
                };
                runtime.block_on(run_client(
                    pipe,
                    rx,
                    thread_events,
                    thread_responses,
                    thread_approvals,
                    thread_connected,
                    wake,
                ));
            });
        Self {
            tx,
            events,
            responses,
            approvals,
            connected,
            next_id: AtomicU64::new(1),
        }
    }

    pub fn connect_default(events: Arc<Mutex<Vec<SessionEvent>>>, wake: Waker) -> Self {
        Self::connect(DEFAULT_PIPE, events, wake)
    }

    pub fn connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn drain_events(&self) -> Vec<SessionEvent> {
        match self.events.lock() {
            Ok(mut events) => events.drain(..).collect(),
            Err(poisoned) => poisoned.into_inner().drain(..).collect(),
        }
    }

    /// Send a request and return its wire id. The response can be collected by
    /// Self::take_response once the background reader has seen it.
    pub fn call(&self, method: &str, params: impl serde::Serialize) -> Option<u64> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let params = serde_json::to_value(params).ok()?;
        self.tx
            .send(RpcRequest {
                id,
                method: method.to_string(),
                params,
            })
            .ok()?;
        Some(id)
    }

    pub fn take_response(&self, id: u64) -> Option<RpcResponse> {
        match self.responses.lock() {
            Ok(mut responses) => responses.remove(&id),
            Err(poisoned) => poisoned.into_inner().remove(&id),
        }
    }

    pub fn drain_approvals(&self) -> Vec<ApprovalRequest> {
        match self.approvals.lock() {
            Ok(mut approvals) => approvals.drain(..).collect(),
            Err(poisoned) => poisoned.into_inner().drain(..).collect(),
        }
    }

    pub fn take_any_response(&self) -> Option<RpcResponse> {
        match self.responses.lock() {
            Ok(mut responses) => {
                let id = *responses.keys().next()?;
                responses.remove(&id)
            }
            Err(poisoned) => {
                let mut responses = poisoned.into_inner();
                let id = *responses.keys().next()?;
                responses.remove(&id)
            }
        }
    }

    pub fn start_demo(&self, prompt: impl Into<String>) -> Option<u64> {
        self.call(
            rpi_rune_protocol::method::DEMO_START,
            DemoStartParams {
                prompt: prompt.into(),
            },
        )
    }

    pub fn ping(&self) -> Option<u64> {
        self.call(rpi_rune_protocol::method::PING, serde_json::Value::Null)
    }

    pub fn shutdown(&self) -> Option<u64> {
        self.call(rpi_rune_protocol::method::SHUTDOWN, serde_json::Value::Null)
    }
}

fn push_event(events: &Arc<Mutex<Vec<SessionEvent>>>, event: SessionEvent, wake: &Waker) {
    match events.lock() {
        Ok(mut queue) => queue.push(event),
        Err(poisoned) => poisoned.into_inner().push(event),
    }
    wake();
}

async fn run_client(
    pipe: String,
    mut rx: mpsc::UnboundedReceiver<RpcRequest>,
    events: Arc<Mutex<Vec<SessionEvent>>>,
    responses: Arc<Mutex<HashMap<u64, RpcResponse>>>,
    approvals: Arc<Mutex<Vec<ApprovalRequest>>>,
    connected: Arc<AtomicBool>,
    wake: Waker,
) {
    let deadline = Instant::now() + Duration::from_secs(15);
    let client = loop {
        match connect_pipe(&pipe).await {
            Ok(client) => break client,
            Err(error) => {
                if Instant::now() >= deadline {
                    push_event(
                        &events,
                        SessionEvent {
                            session_id: "system".into(),
                            event: EngineEvent::Error {
                                message: format!("cannot connect to host pipe {pipe}: {error}"),
                            },
                        },
                        &wake,
                    );
                    return;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        }
    };

    let (mut reader, mut writer) = tokio::io::split(client);
    let hello = RpcRequest {
        id: 0,
        method: rpi_rune_protocol::method::HELLO.to_string(),
        params: serde_json::to_value(HelloParams {
            client: "rpi-rune-desktop".into(),
            version: env!("CARGO_PKG_VERSION").into(),
        })
        .unwrap_or(serde_json::Value::Null),
    };
    if let Err(error) = write_value(&mut writer, &hello).await {
        push_event(
            &events,
            SessionEvent {
                session_id: "system".into(),
                event: EngineEvent::Error {
                    message: format!("hello failed: {error}"),
                },
            },
            &wake,
        );
        return;
    }

    connected.store(true, Ordering::Relaxed);
    wake();

    // Each direction gets its own task, so a write never cancels a partially
    // read frame and a read never cancels a partially written frame.
    let writer_task = tokio::spawn({
        let events = Arc::clone(&events);
        let wake = Arc::clone(&wake);
        let connected = Arc::clone(&connected);
        async move {
            while let Some(request) = rx.recv().await {
                if let Err(error) = write_value(&mut writer, &request).await {
                    connected.store(false, Ordering::Relaxed);
                    push_event(
                        &events,
                        SessionEvent {
                            session_id: "system".into(),
                            event: EngineEvent::Error {
                                message: format!("write to host failed: {error}"),
                            },
                        },
                        &wake,
                    );
                    break;
                }
            }
        }
    });

    let (frame_tx, mut frame_rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let reader_task = tokio::spawn(async move {
        loop {
            match read_payload(&mut reader).await {
                Ok(payload) => {
                    if frame_tx.send(payload).is_err() {
                        break;
                    }
                }
                Err(error) => {
                    if error.kind() != std::io::ErrorKind::UnexpectedEof {
                        eprintln!("rpi-rune-client: read failed: {error}");
                    }
                    break;
                }
            }
        }
    });

    while let Some(payload) = frame_rx.recv().await {
        if let Ok(response) = decode_payload::<RpcResponse>(&payload) {
            if response.id != 0 {
                match responses.lock() {
                    Ok(mut responses) => {
                        responses.insert(response.id, response);
                    }
                    Err(poisoned) => {
                        poisoned.into_inner().insert(response.id, response);
                    }
                }
                wake();
            }
            continue;
        }

        let Ok(notification) = decode_payload::<RpcNotification>(&payload) else {
            continue;
        };
        if notification.method == notify::APPROVAL_REQUESTED {
            match serde_json::from_value::<ApprovalRequest>(notification.params) {
                Ok(request) => {
                    match approvals.lock() {
                        Ok(mut approvals) => approvals.push(request),
                        Err(poisoned) => poisoned.into_inner().push(request),
                    }
                    wake();
                }
                Err(error) => eprintln!("rpi-rune-client: bad approval request: {error}"),
            }
            continue;
        }
        if notification.method != notify::SESSION_EVENT {
            continue;
        }

        if notification.params.get("event").is_some() {
            match serde_json::from_value::<SessionEvent>(notification.params) {
                Ok(event) => push_event(&events, event, &wake),
                Err(error) => push_event(
                    &events,
                    SessionEvent {
                        session_id: "system".into(),
                        event: EngineEvent::Error {
                            message: format!("bad session event: {error}"),
                        },
                    },
                    &wake,
                ),
            }
        } else if let Ok(event) = serde_json::from_value::<EngineEvent>(notification.params) {
            push_event(
                &events,
                SessionEvent {
                    session_id: "demo".into(),
                    event,
                },
                &wake,
            );
        }
    }

    reader_task.abort();
    writer_task.abort();
    connected.store(false, Ordering::Relaxed);
    push_event(
        &events,
        SessionEvent {
            session_id: "system".into(),
            event: EngineEvent::Error {
                message: "host disconnected".into(),
            },
        },
        &wake,
    );
}

#[cfg(windows)]
async fn connect_pipe(
    pipe: &str,
) -> std::io::Result<tokio::net::windows::named_pipe::NamedPipeClient> {
    tokio::net::windows::named_pipe::ClientOptions::new().open(pipe)
}

#[cfg(not(windows))]
async fn connect_pipe(_pipe: &str) -> std::io::Result<tokio::net::TcpStream> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "M0 IPC currently supports Windows named pipes only",
    ))
}

async fn read_payload<R>(reader: &mut R) -> std::io::Result<Vec<u8>>
where
    R: AsyncRead + Unpin,
{
    let mut length = [0u8; 4];
    reader.read_exact(&mut length).await?;
    let length = u32::from_le_bytes(length) as usize;
    if length > rpi_rune_protocol::MAX_FRAME_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("frame is {length} bytes"),
        ));
    }
    let mut payload = vec![0u8; length];
    reader.read_exact(&mut payload).await?;
    Ok(payload)
}

async fn write_value<W, T>(writer: &mut W, value: &T) -> std::io::Result<()>
where
    W: AsyncWrite + Unpin,
    T: serde::Serialize,
{
    let frame = rpi_rune_protocol::encode_frame(value)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    writer.write_all(&frame).await?;
    writer.flush().await?;
    Ok(())
}

/// A convenience for tests and probes: connect, send one demo prompt, print events.
pub fn probe(pipe: &str) -> std::io::Result<()> {
    use std::io::Write;

    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(pipe)?;
    let hello = RpcRequest {
        id: 0,
        method: rpi_rune_protocol::method::HELLO.to_string(),
        params: serde_json::to_value(HelloParams {
            client: "rpi-rune-probe".into(),
            version: env!("CARGO_PKG_VERSION").into(),
        })
        .unwrap_or(serde_json::Value::Null),
    };
    write_frame(&mut file, &hello).map_err(std::io::Error::other)?;

    let start = RpcRequest {
        id: 1,
        method: rpi_rune_protocol::method::DEMO_START.to_string(),
        params: serde_json::to_value(DemoStartParams {
            prompt: "hello from the probe".into(),
        })
        .unwrap_or(serde_json::Value::Null),
    };
    write_frame(&mut file, &start).map_err(std::io::Error::other)?;

    let mut reader = file.try_clone()?;
    loop {
        let payload = match read_frame(&mut reader) {
            Ok(payload) => payload,
            Err(error) => {
                eprintln!("read stopped: {error}");
                break;
            }
        };
        if let Ok(notification) = decode_payload::<RpcNotification>(&payload) {
            if notification.method == notify::SESSION_EVENT {
                if let Ok(event) = serde_json::from_value::<EngineEvent>(notification.params) {
                    println!("{event:?}");
                    if matches!(event, EngineEvent::RunFinished) {
                        break;
                    }
                }
            }
        }
    }
    let _ = std::io::stdout().flush();
    Ok(())
}
