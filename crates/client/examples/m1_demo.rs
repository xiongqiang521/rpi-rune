use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rpi_rune_client::EngineClient;
use rpi_rune_protocol::{EngineEvent, RpcResponse};

fn main() {
    let project = std::env::temp_dir().join("rpi-rune-m1-project");
    let _ = std::fs::create_dir_all(&project);

    let events = Arc::new(Mutex::new(Vec::new()));
    let client = EngineClient::connect_default(Arc::clone(&events), Arc::new(|| {}));
    wait_connected(&client);

    let added = call(
        &client,
        "projects.add",
        serde_json::json!({ "path": project.to_string_lossy() }),
    );
    println!("projects.add: {added}");
    let project_id = added["id"].as_str().unwrap().to_string();

    let list = call(&client, "projects.list", serde_json::Value::Null);
    println!("projects.list: {list}");

    let session = call(
        &client,
        "sessions.create",
        serde_json::json!({ "project_id": project_id }),
    );
    println!("sessions.create: {session}");
    let session_id = session["id"].as_str().unwrap().to_string();

    let snapshot = call(
        &client,
        "sessions.open",
        serde_json::json!({
            "project_id": project_id,
            "session_id": session_id,
        }),
    );
    println!("sessions.open: {snapshot}");

    let started = call(
        &client,
        "sessions.prompt",
        serde_json::json!({
            "project_id": project_id,
            "session_id": session_id,
            "text": "Hello M1 session",
        }),
    );
    println!("sessions.prompt: {started}");

    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(50));
        for event in client.drain_events() {
            println!("{}: {:?}", event.session_id, event.event);
            if matches!(event.event, EngineEvent::RunFinished) {
                thread::sleep(Duration::from_millis(200));
                return;
            }
        }
    }
}

fn wait_connected(client: &EngineClient) {
    for _ in 0..100 {
        if client.connected() {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
    panic!("host did not connect");
}

fn call(client: &EngineClient, method: &str, params: serde_json::Value) -> serde_json::Value {
    let id = client.call(method, params).expect("request sent");
    for _ in 0..100 {
        if let Some(response) = client.take_response(id) {
            return finish(response);
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("{method} timed out");
}

fn finish(response: RpcResponse) -> serde_json::Value {
    if let Some(error) = response.error {
        panic!("rpc error {}: {}", error.code, error.message);
    }
    response.result.unwrap_or(serde_json::Value::Null)
}
