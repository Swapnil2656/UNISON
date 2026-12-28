//! Standalone self-hostable SyncSpeaker WebSocket relay binary.
//!
//! Run locally: `cargo run -p syncspeaker-relay`
//! Deploy behind TLS (port 443) on Fly.io, Railway, Render, or any VPS with
//! Caddy/nginx. Honors the `PORT` environment variable (default `8080`).

use syncspeaker_relay::RelayServer;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,syncspeaker_relay=info")),
        )
        .init();

    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
    let bind = format!("0.0.0.0:{port}");
    let _server = RelayServer::start(&bind).await?;
    tracing::info!("Press Ctrl-C to stop the relay server.");
    tokio::signal::ctrl_c().await?;
    Ok(())
}
