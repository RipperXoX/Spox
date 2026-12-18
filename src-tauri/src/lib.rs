pub mod audio;
pub mod auth;
pub mod cache;
pub mod commands;
pub mod extras;
pub mod spotify;
pub mod system;

use commands::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_state = AppState::initialize().expect("Spox çekirdek durumu başlatılamadı");

    tauri::Builder::default()
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            commands::get_system_health,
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running Spox");
}
