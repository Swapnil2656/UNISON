//! SyncSpeaker Desktop Application
//!
//! Tauri backend integrating the audio engine, networking, and sync crates
//! with the React frontend via commands and events.

mod commands;

use tracing_subscriber::EnvFilter;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,syncspeaker=debug")),
        )
        .init();

    tracing::info!("SyncSpeaker starting...");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::list_audio_devices,
            commands::start_host,
            commands::join_session,
            commands::stop_session,
            commands::set_sync_trim,
            commands::get_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SyncSpeaker");
}
