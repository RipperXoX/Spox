pub mod audio;
pub mod auth;
pub mod cache;
pub mod commands;
pub mod extras;
pub mod i18n;
pub mod lists;
pub mod soloist;
pub mod spotify;
pub mod system;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use commands::AppState;
use std::sync::Arc;
use system::shortcuts::{
    apply_global_shortcuts, GlobalShortcutsConfig, SETTING_GLOBAL_SHORTCUTS,
};
use tauri::{Manager, RunEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Some(code) = system::cli::run_from_terminal() {
        std::process::exit(code);
    }
    let context = tauri::generate_context!();
    // Before the first window, which would show up in the taskbar as another app otherwise.
    #[cfg(target_os = "windows")]
    system::set_windows_app_id(&context.config().identifier);
    audio::init_librespot_error_logger();
    let app_state = AppState::initialize().expect("Spox çekirdek durumu başlatılamadı");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let handle = app.clone();
            std::thread::spawn(move || {
                let _ = system::open_or_focus_main_window(&handle);
            });
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_asynchronous_uri_scheme_protocol("spox-local", |ctx, request, responder| {
            let app_handle = ctx.app_handle().clone();
            let encoded = request.uri().path().trim_start_matches('/').to_string();

            tauri::async_runtime::spawn(async move {
                let decoded_path = URL_SAFE_NO_PAD
                    .decode(encoded.as_bytes())
                    .ok()
                    .and_then(|bytes| String::from_utf8(bytes).ok());

                let Some(path_str) = decoded_path else {
                    let resp = tauri::http::Response::builder()
                        .status(400)
                        .body(Vec::new())
                        .unwrap();
                    responder.respond(resp);
                    return;
                };

                let state = app_handle.state::<AppState>();
                let allowed_roots = commands::resolve_local_music_folders(&state);
                let target = std::path::PathBuf::from(&path_str);
                let canon_target = match std::fs::canonicalize(&target) {
                    Ok(p) => p,
                    Err(_) => {
                        let resp = tauri::http::Response::builder()
                            .status(404)
                            .body(Vec::new())
                            .unwrap();
                        responder.respond(resp);
                        return;
                    }
                };
                let is_allowed = allowed_roots.iter().any(|root| {
                    std::fs::canonicalize(root)
                        .map(|cr| canon_target.starts_with(cr))
                        .unwrap_or(false)
                });
                let ext = canon_target
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                let mime = match ext.as_str() {
                    "mp3" => "audio/mpeg",
                    "flac" => "audio/flac",
                    "wav" => "audio/wav",
                    "ogg" => "audio/ogg",
                    "m4a" => "audio/mp4",
                    _ => "",
                };

                if !is_allowed || mime.is_empty() {
                    let resp = tauri::http::Response::builder()
                        .status(403)
                        .body(Vec::new())
                        .unwrap();
                    responder.respond(resp);
                    return;
                }

                match tokio::fs::read(&canon_target).await {
                    Ok(bytes) => {
                        let resp = tauri::http::Response::builder()
                            .status(200)
                            .header("Content-Type", mime)
                            .header("Accept-Ranges", "bytes")
                            .body(bytes)
                            .unwrap();
                        responder.respond(resp);
                    }
                    Err(_) => {
                        let resp = tauri::http::Response::builder()
                            .status(404)
                            .body(Vec::new())
                            .unwrap();
                        responder.respond(resp);
                    }
                }
            });
        })
        .register_asynchronous_uri_scheme_protocol("spox-cover", |ctx, request, responder| {
            let app_handle = ctx.app_handle().clone();
            let path = request.uri().path().trim_start_matches('/').to_string();

            tauri::async_runtime::spawn(async move {
                let decoded_url = URL_SAFE_NO_PAD
                    .decode(path.as_bytes())
                    .ok()
                    .and_then(|bytes| String::from_utf8(bytes).ok());

                let Some(image_url) = decoded_url.filter(|u| {
                    url::Url::parse(u)
                        .ok()
                        .filter(|parsed| parsed.scheme() == "https")
                        .and_then(|parsed| parsed.host_str().map(str::to_ascii_lowercase))
                        .is_some_and(|host| {
                            host == "scdn.co"
                                || host.ends_with(".scdn.co")
                                || host == "spotifycdn.com"
                                || host.ends_with(".spotifycdn.com")
                                || host == "fbsbx.com"
                                || host.ends_with(".fbsbx.com")
                        })
                }) else {
                    let resp = tauri::http::Response::builder()
                        .status(400)
                        .body(Vec::new())
                        .unwrap();
                    responder.respond(resp);
                    return;
                };

                let state = app_handle.state::<AppState>();
                let mut cover = state.cache.get_or_fetch_cover(&state.http, &image_url).await;
                if cover.is_err() {
                    // Downloads keep the full picture only, which must also do when offline.
                    if let Some(full) = cache::full_size_cover(&image_url) {
                        cover = state.cache.get_or_fetch_cover(&state.http, &full).await;
                    }
                }
                match cover {
                    Ok((bytes, mime)) => {
                        let resp = tauri::http::Response::builder()
                            .status(200)
                            .header("Content-Type", mime)
                            .header("Cache-Control", "public, max-age=86400")
                            // The summary draws covers into a picture, which has to stay readable.
                            .header("Access-Control-Allow-Origin", "*")
                            .body(bytes)
                            .unwrap();
                        responder.respond(resp);
                    }
                    Err(_) => {
                        let resp = tauri::http::Response::builder()
                            .status(404)
                            .body(Vec::new())
                            .unwrap();
                        responder.respond(resp);
                    }
                }
            });
        })
        .manage(app_state)
        .setup(|app| {
            audio::start_log_file();
            let handle = app.handle();
            system::setup_tray(handle)?;
            system::spawn_power_watcher(handle.clone());
            system::follow_playback_in_tray(handle);

            let state = app.state::<AppState>();
            tauri::async_runtime::spawn(system::cli::listen(handle.clone()));
            tauri::async_runtime::spawn(system::cli::play_first_link(handle.clone()));
            tauri::async_runtime::spawn(lists::backup::keep_backups(handle.clone()));
            tauri::async_runtime::spawn(lists::smart::keep_written(handle.clone()));
            tauri::async_runtime::spawn(audio::reconnect::supervise(
                Arc::clone(&state.audio),
                Arc::clone(&state.auth),
                handle.clone(),
            ));
            tauri::async_runtime::spawn(Arc::clone(&state.audio).retry_missing_keys());
            tauri::async_runtime::spawn(Arc::clone(&state.audio).go_on_after_radios());
            tauri::async_runtime::spawn(Arc::clone(&state.audio).protect_existing_downloads(handle.clone()));
            if let Some(main_win) = app.get_webview_window("main") {
                state.system.attach_media_controls(
                    handle.clone(),
                    &main_win,
                );
            }

            // Restore saved global shortcuts if user enabled them.
            let shortcuts_cfg = state
                .cache
                .get_setting(SETTING_GLOBAL_SHORTCUTS)
                .ok()
                .flatten()
                .and_then(|raw| serde_json::from_str::<GlobalShortcutsConfig>(&raw).ok())
                .unwrap_or_default();
            apply_global_shortcuts(handle, &shortcuts_cfg);

            // Auto-start OBS local Browser Source server if user enabled it previously.
            if state.obs.status().enabled {
                let _ = state.obs.start(state.lyrics());
            }
            state.twitch.start(handle);
            tauri::async_runtime::spawn(extras::lastfm::keep_sending(handle.clone()));
            tauri::async_runtime::spawn(extras::kick::keep_looking(handle.clone()));
            tauri::async_runtime::spawn(system::game::watch(handle.clone()));

            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) && window.label() == "main" {
                // The compatible player went with the page.
                let state = window.app_handle().state::<AppState>();
                state.cache.song_plays(cache::history::PlayedBy::WebPlayer, false);
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    let state = window.app_handle().state::<AppState>();
                    if state.system.is_eco_tray_enabled()
                        && state.system.is_web_sdk_playing()
                        && !state.system.is_quitting()
                    {
                        // Official DRM (Web Playback SDK) streams audio inside WebView2, so the
                        // window has to live on while it plays.
                        api.prevent_close();
                        state.system.set_hidden_for_web_sdk(true);
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_system_health,
            commands::set_eco_tray_enabled,
            commands::toggle_mini_player,
            commands::open_main_window,
            commands::open_external_url,
            commands::sync_os_media,
            commands::get_local_engine_status,
            commands::start_local_engine,
            commands::stop_local_engine,
            commands::retry_connection,
            commands::activate_local_engine,
            commands::seek_local,
            commands::get_auth_status,
            commands::save_spotify_client_id,
            commands::login_spotify,
            commands::logout_spotify,
            commands::get_current_user,
            commands::get_user_playlists,
            commands::get_playlist_folders,
            commands::save_folder_to_spotify,
            commands::remove_folder_from_spotify,
            commands::get_people_news,
            commands::get_playlist_people,
            commands::get_liked_track_ids,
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
            commands::set_fade_seconds,
            commands::transfer_playback,
            commands::get_sdk_oauth_token,
            commands::play_on_device,
            commands::get_soloist_status,
            commands::install_soloist,
            commands::download_soloist,
            commands::save_soloist_key,
            commands::start_soloist,
            commands::get_soloist_settings,
            commands::set_soloist_settings,
            commands::stop_soloist,
            commands::soloist_command,
            commands::remove_soloist,
            commands::get_cache_stats,
            commands::clear_cache,
            commands::get_lyrics,
            commands::extract_cover_tint,
            commands::get_eq_config,
            commands::set_eq_config,
            commands::get_discord_rpc_enabled,
            commands::set_discord_rpc_enabled,
            commands::set_discord_rpc_paused,
            commands::get_obs_overlay_status,
            commands::set_obs_overlay_enabled,
            commands::set_obs_widget_options,
            commands::put_card_into_obs,
            i18n::set_language,
            extras::twitch::get_twitch,
            extras::lastfm::get_lastfm,
            extras::lastfm::connect_lastfm,
            extras::lastfm::cancel_lastfm,
            extras::lastfm::disconnect_lastfm,
            extras::twitch::set_twitch,
            extras::requests::get_song_requests,
            extras::requests::close_song_requests,
            extras::kick::get_kick,
            extras::kick::connect_kick,
            extras::kick::cancel_kick,
            extras::kick::set_kick,
            extras::kick::disconnect_kick,
            system::game::get_game_mode,
            system::game::set_game_mode,
            commands::get_saved_shows,
            commands::get_show_episodes,
            commands::get_artist_detail,
            commands::get_artist_playlists,
            commands::get_liked_tracks_of_artist,
            commands::get_album_detail,
            commands::get_queue,
            commands::set_sleep_timer,
            commands::get_sleep_timer,
            commands::sleep_after_song,
            commands::set_show_followed,
            commands::set_shuffle,
            commands::set_repeat,
            commands::add_to_queue,
            commands::move_queue_track,
            commands::remove_queue_track,
            commands::jump_in_queue,
            commands::clear_queue,
            commands::set_tracks_liked,
            commands::add_tracks_to_playlist,
            commands::remove_tracks_from_playlist,
            commands::put_back_playlist_tracks,
            commands::create_playlist,
            lists::cleanup::find_playlist_clutter,
            lists::backup::get_playlist_snapshots,
            lists::backup::get_backed_up_playlists,
            lists::backup::get_playlist_backups_enabled,
            lists::backup::set_playlist_backups_enabled,
            lists::backup::restore_playlist_snapshot,
            lists::backup::restore_playlist_file,
            lists::backup::export_playlist,
            lists::backup::show_downloaded_file,
            lists::smart::get_smart_lists,
            lists::smart::get_smart_list_tracks,
            lists::smart::save_smart_list,
            lists::smart::delete_smart_list,
            lists::smart::link_smart_list,
            lists::smart::unlink_smart_list,
            commands::update_playlist_details,
            commands::upload_playlist_cover,
            commands::remove_playlist_cover,
            commands::set_profile_photo,
            commands::remove_profile_photo,
            commands::open_spotify_settings,
            commands::resolve_spotify_link,
            commands::search_profiles,
            commands::set_playlist_collaborative,
            commands::move_playlist_tracks,
            commands::get_notifications,
            commands::get_diagnostic_logs,
            commands::clear_diagnostic_logs,
            commands::get_global_shortcuts,
            commands::set_global_shortcuts,
            commands::check_for_update,
            commands::install_update,
            commands::set_visualizer_active,
            commands::get_audio_levels,
            commands::set_ui_zoom,
            commands::get_audio_quality,
            commands::set_audio_quality,
            commands::set_eco_quality,
            commands::get_top_artists_month,
            commands::get_listening_activity,
            cache::recap::get_recap,
            cache::recap::save_recap_image,
            commands::clear_listening_history,
            commands::report_web_player,
            commands::get_resource_usage,
            commands::get_top_tracks_month,
            commands::get_followed_artists,
            commands::get_friend_activity,
            commands::get_user_profile_view,
            commands::login_websdk_client,
            commands::clear_websdk_client,
            commands::set_artist_followed,
            commands::set_user_followed,
            commands::set_album_saved,
            commands::get_saved_albums,
            commands::start_radio,
            commands::get_mixes,
            commands::get_new_releases,
            commands::set_playlist_followed,
            commands::get_downloads_state,
            commands::download_tracks,
            commands::stop_downloads,
            commands::remove_downloaded_track,
            commands::clear_all_downloads,
            commands::set_audio_cache_limit_mb,
            commands::trim_memory,
            commands::set_low_memory,
            commands::read_copied_client_id,
            system::cli::is_terminal_command_set,
            system::cli::set_terminal_command,
            commands::get_autostart_enabled,
            commands::set_autostart_enabled,
            commands::set_web_sdk_state,
            commands::list_audio_output_devices,
            commands::get_audio_output_device,
            commands::set_audio_output_device,
            commands::get_local_music_folders,
            commands::set_local_music_folders,
            commands::scan_local_music_files,
        ])
        .build(context)
        .expect("Spox uygulaması oluşturulamadı");

    app.run(|app_handle, event| match event {
        RunEvent::ExitRequested { api, code, .. } => {
            let state = app_handle.state::<AppState>();
            // Eco Tray Mode: allow the WebView window to close (reclaiming ~50-80 MB RAM)
            // while keeping the Rust process & librespot engine running in the system tray.
            if code.is_none()
                && state.system.is_eco_tray_enabled()
                && !state.system.is_quitting()
            {
                api.prevent_exit();
            }
        }
        // Clicking the Dock icon is how a Mac brings a closed window back.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => {
            let handle = app_handle.clone();
            std::thread::spawn(move || {
                let _ = system::open_or_focus_main_window(&handle);
            });
        }
        RunEvent::Exit => {
            let state = app_handle.state::<AppState>();
            state.obs.stop();
            state.discord.disconnect();
            tauri::async_runtime::block_on(async {
                state.soloist.stop().await;
                state.audio.shutdown().await;
            });
            state.cache.save_listening();
        }
        _ => {}
    });
}
