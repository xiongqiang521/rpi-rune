use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use rpi_rune_client::EngineClient;
use rpi_rune_protocol::EngineEvent;

fn main() {
    let events = Arc::new(Mutex::new(Vec::new()));
    let client = EngineClient::connect_default(Arc::clone(&events), Arc::new(|| {}));

    for _ in 0..50 {
        if client.connected() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    println!("connected: {}", client.connected());

    let sent = client.start_demo("hello from EngineClient");
    println!("start_demo sent: {sent:?}");

    for _ in 0..100 {
        thread::sleep(Duration::from_millis(100));
        for event in client.drain_events() {
            println!("{}: {:?}", event.session_id, event.event);
            if matches!(event.event, EngineEvent::RunFinished) {
                return;
            }
        }
    }
}
