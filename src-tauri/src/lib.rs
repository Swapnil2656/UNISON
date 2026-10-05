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
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::get_status,
            commands::get_audio_file_info,
            commands::audition_audio_file,
            commands::stop_audition,
            commands::start_host,
            commands::stop_host,
            commands::connect_client,
            commands::disconnect_client,
            commands::play,
            commands::pause,
            commands::stop_playback,
            commands::seek,
            commands::set_loop,
            commands::set_master_gain,
            commands::list_clients,
            commands::set_client_volume,
            commands::set_client_mute,
            commands::kick_client,
            commands::set_client_delay,
            commands::set_client_channel_mode,
            commands::set_client_phase_invert,
            commands::set_client_balance,
            commands::set_client_solo,
            commands::send_test_tone,
            commands::run_calibration,
            commands::reset_matrix,
            commands::scan_lan,
            commands::get_local_addresses,
            commands::list_output_devices,
            commands::set_output_device,
            commands::set_client_output_volume,
            commands::set_client_output_mute,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SyncSpeaker");
}
