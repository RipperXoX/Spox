//! Desktop & power integration: Eco Tray Mode, Windows SMTC, global hotkeys, and battery detection (Phase 3).

pub fn is_on_battery() -> bool {
    // Phase 3: query OS power status (Windows GetSystemPowerStatus / cross-platform fallback).
    false
}
