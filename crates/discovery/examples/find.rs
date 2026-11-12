//! Look for a session code on the LAN: `cargo run -p syncspeaker-discovery --example find -- 48213`
use std::time::Duration;
use syncspeaker_discovery::find_host;

fn main() {
    // Show what the mDNS layer logs, as the app does.
    tracing_subscriber::fmt().init();
    let code = std::env::args().nth(1).unwrap_or_else(|| "48213".into());
    match find_host(&code, Duration::from_secs(5)) {
        Ok(Some(host)) => println!("FOUND {host:?}"),
        Ok(None) => println!("NOT FOUND"),
        Err(e) => println!("ERROR {e:#}"),
    }
}
