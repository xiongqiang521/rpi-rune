use std::env;

fn main() {
    let pipe = env::args()
        .nth(1)
        .unwrap_or_else(|| rpi_rune_protocol::DEFAULT_PIPE.to_string());
    if let Err(error) = rpi_rune_client::probe(&pipe) {
        eprintln!("probe failed: {error}");
        std::process::exit(1);
    }
}
