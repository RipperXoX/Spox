pub mod audio;
pub mod auth;
pub mod cache;
pub mod commands;
pub mod extras;
pub mod spotify;
pub mod system;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![commands::get_system_health])
        .run(tauri::generate_context!())
        .expect("error while running Spox");
}
