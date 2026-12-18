pub mod audio;
pub mod auth;
pub mod cache;
pub mod commands;
pub mod extras;
pub mod spotify;
pub mod system;

use commands::AppState;
use std::sync::Arc;
use tauri::{Manager, RunEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_state = AppState::initialize().expect("Spox çekirdek durumu başlatılamadı");

    let app = tauri::Builder::default()
        .manage(app_state)
        .setup(|app| {
            let handle = app.handle();
            system::setup_tray(handle)?;
            system::spawn_power_watcher(handle.clone());

            if let Some(main_win) = app.get_webview_window("main") {
                let state = app.state::<AppState>();
                state.system.attach_media_controls(
                    handle.clone(),
                    &main_win,
                    Arc::clone(&state.audio),
                );
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_system_health,
            commands::set_eco_tray_enabled,
            commands::toggle_mini_player,
            commands::open_main_window,
            commands::sync_os_media,
            commands::get_local_engine_status,
            commands::start_local_engine,
            commands::stop_local_engine,
            commands::activate_local_engine,
            commands::seek_local,
            commands::get_auth_status,
            commands::save_spotify_client_id,
            commands::login_spotify,
            commands::logout_spotify,
            commands::get_current_user,
            commands::get_user_playlists,
            commands::get_liked_tracks,
            commands::get_playlist_tracks,
            commands::search_spotify,
            commands::get_devices,
            commands::get_playback_state,
            commands::play_spotify,
            commands::pause_spotify,
            commands::next_track,
            commands::previous_track,
            commands::set_volume,
            commands::transfer_playback,
            commands::get_cache_stats,
            commands::clear_cache,
            commands::get_lyrics,
            commands::extract_cover_tint,
            commands::get_eq_config,
            commands::set_eq_config,
            commands::get_discord_rpc_enabled,
            commands::set_discord_rpc_enabled,
            commands::get_saved_shows,
            commands::get_show_episodes,
            commands::get_queue,
        ])
        .build(tauri::generate_context!())
        .expect("Spox uygulaması oluşturulamadı");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            let state = app_handle.state::<AppState>();
            // Eco Tray Mode: allow the WebView window to close (reclaiming ~50-80 MB RAM)
            // while keeping the Rust process & librespot engine running in the system tray.
            if state.system.is_eco_tray_enabled() && !state.system.is_quitting() {
                api.prevent_exit();
            }
        }
    });
}
