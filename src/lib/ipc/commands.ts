import { invoke } from "@tauri-apps/api/core";

export interface SystemHealth {
  appName: string;
  version: string;
  audioEngine: string;
  ecoTrayEnabled: boolean;
  onBattery: boolean;
}

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export async function getSystemHealth(): Promise<SystemHealth> {
  if (!isTauriRuntime()) {
    return {
      appName: "Spox",
      version: "0.1.0-dev",
      audioEngine: "librespot (preview)",
      ecoTrayEnabled: true,
      onBattery: false,
    };
  }
  return invoke<SystemHealth>("get_system_health");
}
