use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemHealth {
    pub app_name: String,
    pub version: String,
    pub audio_engine: String,
    pub eco_tray_enabled: bool,
    pub on_battery: bool,
}

#[tauri::command]
pub fn get_system_health() -> SystemHealth {
    SystemHealth {
        app_name: "Spox".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        audio_engine: "librespot (Phase 1)".to_string(),
        eco_tray_enabled: true,
        on_battery: crate::system::is_on_battery(),
    }
}
