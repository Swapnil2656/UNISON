//! Advertise a session code for a while: `cargo run -p syncspeaker-discovery --example advertise -- 48213 20`
use std::time::Duration;
use syncspeaker_discovery::ServiceAdvertiser;

fn main() {
    // Show what the mDNS layer logs, as the app does.
    tracing_subscriber::fmt().init();
    let mut args = std::env::args().skip(1);
    let code = args.next().unwrap_or_else(|| "48213".into());
    let secs: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(20);
    let _advertiser = ServiceAdvertiser::start(&code, "Example Host", 4953, 2).expect("advertise");
    println!("advertising code {code} for {secs}s");
    std::thread::sleep(Duration::from_secs(secs));
}
