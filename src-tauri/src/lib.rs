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
                let allowed_roots = commands::local_music::resolve_local_music_folders(&state);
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
                                || host == extras::discord::PICTURE_HOST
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
        // The preview of the card for OBS. As a page of its own it is free of the rules that
        // `csp` in tauri.conf.json sets for Spox, which would stop the script inside it.
        .register_uri_scheme_protocol("spox-card", |_ctx, _request| {
            tauri::http::Response::builder()
                .header("Content-Type", "text/html; charset=utf-8")
                .body(extras::obs::OBS_WIDGET_HTML.as_bytes())
                .unwrap()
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
            tauri::async_runtime::spawn(extras::discord::keep_connected(handle.clone()));
            tauri::async_runtime::spawn(audio::jam::follow_song_of_host(handle.clone()));
            tauri::async_runtime::spawn(audio::blocked::keep_out(handle.clone()));
            tauri::async_runtime::spawn(system::alarm::keep(handle.clone()));
            commands::integrations::apply_discord_shows(&state);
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
            tauri::async_runtime::spawn(extras::along::keep_following(handle.clone()));
            tauri::async_runtime::spawn(extras::lastfm::keep_sending(handle.clone()));
            tauri::async_runtime::spawn(extras::kick::keep_looking(handle.clone()));
            tauri::async_runtime::spawn(system::game::watch(handle.clone()));
            #[cfg(windows)]
            tauri::async_runtime::spawn(system::sight::watch(handle.clone()));

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main"
                && matches!(
                    event,
                    tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. }
                )
            {
                commands::window::fit_ui_zoom(window.app_handle());
            }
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
            commands::window::get_system_health,
            commands::window::set_eco_tray_enabled,
            commands::window::toggle_mini_player,
            commands::window::open_main_window,
            commands::window::open_external_url,
            commands::integrations::sync_os_media,
            commands::account::get_local_engine_status,
            commands::account::start_local_engine,
            commands::account::stop_local_engine,
            commands::account::retry_connection,
            commands::account::activate_local_engine,
            commands::playback::seek_local,
            commands::account::get_auth_status,
            commands::account::save_spotify_client_id,
            commands::account::login_spotify,
            commands::account::logout_spotify,
            commands::account::get_current_user,
            commands::playlists::get_user_playlists,
            commands::playlists::get_playlist_folders,
            commands::playlists::save_folder_to_spotify,
            commands::playlists::remove_folder_from_spotify,
            commands::listening::get_people_news,
            commands::playlists::get_playlist_people,
            commands::library::get_liked_track_ids,
            commands::library::get_liked_tags,
            commands::library::get_liked_tracks,
            commands::playlists::get_playlist_tracks,
            commands::discover::search_spotify,
            commands::devices::get_devices,
            commands::playback::get_playback_state,
            commands::playback::play_spotify,
            commands::playback::pause_spotify,
            commands::playback::next_track,
            commands::playback::previous_track,
            commands::playback::set_volume,
            commands::playback::set_fade_seconds,
            commands::playback::get_private_session,
            commands::playback::set_private_session,
            commands::devices::transfer_playback,
            commands::account::get_sdk_oauth_token,
            commands::devices::play_on_device,
            commands::soloist::get_soloist_status,
            commands::soloist::install_soloist,
            commands::soloist::download_soloist,
            commands::soloist::save_soloist_key,
            commands::soloist::start_soloist,
            commands::soloist::get_soloist_settings,
            commands::soloist::set_soloist_settings,
            commands::soloist::stop_soloist,
            commands::soloist::soloist_command,
            commands::soloist::remove_soloist,
            commands::window::get_cache_stats,
            commands::window::clear_cache,
            commands::integrations::get_lyrics,
            commands::integrations::extract_cover_tint,
            commands::sound::get_eq_config,
            commands::sound::set_eq_config,
            commands::integrations::get_discord_shows,
            commands::integrations::set_discord_shows,
            commands::integrations::set_discord_rpc_paused,
            extras::discord::take_discord_join,
            extras::discord::get_discord_requests,
            extras::discord::answer_discord_request,
            commands::integrations::get_obs_overlay_status,
            commands::integrations::set_obs_overlay_enabled,
            commands::integrations::set_obs_widget_options,
            commands::integrations::put_card_into_obs,
            i18n::get_system_language,
            i18n::set_language,
            system::alarm::get_alarm,
            system::alarm::set_alarm,
            system::alarm::snooze_alarm,
            system::alarm::take_ringing_alarm,
            system::alarm::alarm_answered,
            audio::blocked::get_blocked,
            audio::blocked::set_blocked,
            audio::jam::get_jam,
            audio::jam::join_jam,
            audio::jam::leave_jam,
            audio::jam::start_jam,
            audio::jam::set_jam_songs_only,
            audio::jam::remove_from_jam,
            audio::jam::get_qr_code,
            audio::jam::tell_jam,
            audio::jam::play_in_jam,
            audio::jam::remove_jam_song,
            audio::jam::get_jam_music,
            extras::along::get_listen_along,
            extras::along::listen_along,
            extras::along::stop_listening_along,
            extras::along::picked_while_along,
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
            commands::library::get_saved_shows,
            commands::library::get_show_episodes,
            commands::library::get_artist_detail,
            commands::library::get_artist_playlists,
            commands::library::get_liked_tracks_of_artist,
            commands::library::get_album_detail,
            commands::queue::get_queue,
            commands::integrations::set_sleep_timer,
            commands::integrations::get_sleep_timer,
            commands::integrations::sleep_after_song,
            commands::library::set_show_followed,
            commands::playback::set_shuffle,
            commands::playback::set_repeat,
            commands::queue::add_to_queue,
            commands::queue::move_queue_track,
            commands::queue::remove_queue_track,
            commands::queue::jump_in_queue,
            commands::queue::clear_queue,
            commands::library::set_tracks_liked,
            commands::playlists::add_tracks_to_playlist,
            commands::playlists::remove_tracks_from_playlist,
            commands::playlists::put_back_playlist_tracks,
            commands::playlists::create_playlist,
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
            commands::playlists::update_playlist_details,
            commands::playlists::upload_playlist_cover,
            commands::playlists::remove_playlist_cover,
            commands::library::set_profile_photo,
            commands::library::remove_profile_photo,
            commands::window::open_spotify_settings,
            commands::discover::resolve_spotify_link,
            commands::discover::search_profiles,
            commands::playlists::set_playlist_collaborative,
            commands::playlists::move_playlist_tracks,
            commands::listening::get_last_song,
            commands::listening::get_notifications,
            commands::window::get_diagnostic_logs,
            commands::window::clear_diagnostic_logs,
            commands::window::get_global_shortcuts,
            commands::window::set_global_shortcuts,
            commands::window::check_for_update,
            commands::window::install_update,
            commands::sound::set_visualizer_active,
            commands::sound::get_audio_levels,
            commands::window::set_ui_zoom,
            commands::sound::get_audio_quality,
            commands::sound::set_audio_quality,
            commands::sound::set_eco_quality,
            commands::listening::get_top_artists_month,
            commands::listening::get_listening_activity,
            cache::recap::get_recap,
            cache::recap::save_recap_image,
            commands::listening::clear_listening_history,
            commands::listening::report_web_player,
            commands::window::get_resource_usage,
            commands::window::get_wallpaper,
            commands::listening::get_top_tracks_month,
            commands::library::get_followed_artists,
            commands::listening::get_friend_activity,
            commands::library::get_user_profile_view,
            commands::account::login_websdk_client,
            commands::account::clear_websdk_client,
            commands::library::set_artist_followed,
            commands::library::set_user_followed,
            commands::library::set_album_saved,
            commands::library::get_saved_albums,
            commands::discover::start_radio,
            commands::discover::get_mixes,
            audio::blend::create_blend,
            audio::blend::join_blend,
            audio::blend::get_blend,
            audio::blend::rename_blend,
            audio::blend::leave_blend,
            commands::discover::get_new_releases,
            commands::playlists::set_playlist_followed,
            commands::downloads::get_downloads_state,
            commands::downloads::download_tracks,
            commands::downloads::stop_downloads,
            commands::downloads::remove_downloaded_track,
            commands::downloads::clear_all_downloads,
            commands::downloads::set_audio_cache_limit_mb,
            commands::window::trim_memory,
            commands::window::set_low_memory,
            commands::account::read_copied_client_id,
            system::cli::is_terminal_command_set,
            system::cli::set_terminal_command,
            commands::window::get_autostart_enabled,
            commands::window::set_autostart_enabled,
            commands::window::set_web_sdk_state,
            commands::devices::list_audio_output_devices,
            commands::devices::get_audio_output_device,
            commands::devices::set_audio_output_device,
            commands::local_music::get_local_music_folders,
            commands::local_music::set_local_music_folders,
            commands::local_music::scan_local_music_files,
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
            tauri::async_runtime::block_on(async {
                state.soloist.stop().await;
                state.audio.shutdown().await;
            });
            state.cache.save_listening();
        }
        _ => {}
    });
}
