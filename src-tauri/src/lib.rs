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
            commands::route_system_sound,
            commands::restore_system_sound,
            commands::set_sync_trim,
            commands::get_status,
        ])
        .setup(|_app| {
            // Quitting from the terminal (Ctrl-C) or being asked to terminate
            // must tidy up too, or a switched sound output would stay switched.
            #[cfg(unix)]
            tauri::async_runtime::spawn(async {
                use tokio::signal::unix::{signal, SignalKind};
                let (Ok(mut interrupt), Ok(mut terminate)) =
                    (signal(SignalKind::interrupt()), signal(SignalKind::terminate()))
                else {
                    return;
                };
                tokio::select! {
                    _ = interrupt.recv() => {}
                    _ = terminate.recv() => {}
                }
                commands::shutdown();
                std::process::exit(0);
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running SyncSpeaker")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                commands::shutdown();
            }
        });
}
