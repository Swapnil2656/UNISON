//! Unison Desktop Application
//!
//! Tauri backend integrating the audio engine, networking, and sync crates
//! with the React frontend via commands and events.

mod calibration;
mod commands;
mod controls;
mod music_apps;
mod playlists;
mod queue;
mod spotify;
mod tray;
mod youtube;
mod yt_embed;

use tracing_subscriber::EnvFilter;

/// Let the app open enough connections at once to search the local network.
///
/// That search keeps up to `MAX_ATTEMPTS_IN_FLIGHT` connections open on top
/// of the files the app already uses, and programs started from a macOS
/// terminal are limited to 256 open files. Attempts over the limit would
/// fail silently, so part of the network would never be searched.
#[cfg(unix)]
fn raise_open_file_limit() {
    // SAFETY: getrlimit/setrlimit only read and write the struct passed in.
    unsafe {
        let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) != 0 {
            return;
        }
        // macOS refuses values above 10240 even when the hard limit is higher.
        let wanted = limit.rlim_max.min(10_240);
        if limit.rlim_cur < wanted {
            limit.rlim_cur = wanted;
            if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) != 0 {
                tracing::warn!("Could not raise the open-file limit");
            }
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,syncspeaker=debug")),
        )
        .init();

    tracing::info!("Unison starting...");

    #[cfg(unix)]
    raise_open_file_limit();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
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
            controls::list_output_devices,
            controls::set_output_device,
            controls::get_local_addresses,
            controls::play,
            controls::pause,
            controls::stop_playback,
            controls::seek,
            controls::set_loop,
            controls::set_master_gain,
            controls::list_clients,
            controls::set_client_volume,
            controls::set_client_mute,
            controls::set_client_delay,
            controls::set_client_channel_mode,
            controls::set_client_phase_invert,
            controls::set_client_balance,
            controls::set_client_solo,
            controls::kick_client,
            controls::send_test_tone,
            controls::reset_matrix,
            controls::run_calibration,
            controls::scan_lan,
            controls::get_audio_file_info,
            controls::audition_audio_file,
            controls::stop_audition,
            controls::get_audition,
            controls::set_client_output_volume,
            controls::set_client_output_mute,
            queue::get_queue,
            queue::queue_add_file,
            queue::queue_add_music_track,
            queue::queue_remove,
            queue::queue_move,
            queue::queue_action,
            queue::remote_control,
            playlists::list_saved_playlists,
            playlists::save_queue_as_playlist,
            playlists::save_community_playlist_locally,
            playlists::delete_saved_playlist,
            playlists::load_tracks_to_queue,
            playlists::load_saved_playlist_to_queue,
            playlists::community_list_playlists,
            playlists::community_publish_playlist,
            playlists::community_like_playlist,
            playlists::community_unpublish_playlist,
            music_apps::get_music_apps_state,
            music_apps::control_music_app,
            music_apps::seek_music_app,
            music_apps::play_music_track,
            music_apps::open_music_url_bg,
            music_apps::report_yt_now_playing,
            music_apps::search_apple_music_library,
            music_apps::resolve_music_link,
            spotify::spotify_status,
            spotify::spotify_connect,
            spotify::spotify_disconnect,
            spotify::spotify_search_tracks,
            youtube::youtube_status,
            youtube::youtube_save_key,
            youtube::youtube_clear_key,
            youtube::youtube_search_tracks,
            music_apps::get_system_volume,
            music_apps::set_system_volume,
            music_apps::set_system_muted,
            controls::get_eq_settings,
            controls::set_eq_settings,
            controls::start_local_monitor,
            controls::stop_local_monitor,
            controls::is_local_monitor_active,
            controls::open_audio_privacy_settings,
            calibration::acoustic_align_speaker,
        ])
        .setup(|app| {
            controls::start_events(app.handle().clone());
            // Silently wake the built-in relay in the background (keeps webview CSP strict).
            tauri::async_runtime::spawn(async {
                syncspeaker_relay::prewarm_relay(commands::DEFAULT_WSS_RELAY_URL).await;
            });
            if let Err(e) = tray::setup(app.handle()) {
                tracing::warn!("Could not create menu bar / tray icon: {e}");
            }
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
        .expect("error while running Unison")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                commands::shutdown();
            }
        });
}
