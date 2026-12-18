import type { CoverTint } from "../ipc/commands";

export type LayoutProfile = "classic" | "compact" | "zen";
export type PlayerPosition = "bottom" | "top";
export type ThemeMode = "dark" | "light";

const SETTINGS_KEY = "spox:ui-settings:v1";

interface PersistedSettings {
  layout: LayoutProfile;
  playerPosition: PlayerPosition;
  theme: ThemeMode;
  ecoMode: boolean;
  ambientTintEnabled: boolean;
  sidebarWidth: number;
  splitWidth: number;
}

function loadSettings(): Partial<PersistedSettings> {
  if (typeof localStorage === "undefined") return {};
  try {
    const raw = localStorage.getItem(SETTINGS_KEY);
    return raw ? (JSON.parse(raw) as Partial<PersistedSettings>) : {};
  } catch {
    return {};
  }
}

function applyThemeClass(theme: ThemeMode) {
  if (typeof document === "undefined") return;
  document.documentElement.classList.toggle("light", theme === "light");
  document.documentElement.classList.toggle("dark", theme === "dark");
}

class AppSettingsStore {
  layout = $state<LayoutProfile>("classic");
  playerPosition = $state<PlayerPosition>("bottom");
  theme = $state<ThemeMode>("dark");
  ecoMode = $state(false);
  ambientTintEnabled = $state(true);
  sidebarWidth = $state(228);
  splitWidth = $state(320);
  coverTint = $state<CoverTint | null>(null);
  commandPaletteOpen = $state(false);
  isPlaying = $state(false);

  constructor() {
    const saved = loadSettings();
    if (saved.layout === "classic" || saved.layout === "compact" || saved.layout === "zen") {
      this.layout = saved.layout;
    }
    if (saved.playerPosition === "bottom" || saved.playerPosition === "top") {
      this.playerPosition = saved.playerPosition;
    }
    if (saved.theme === "dark" || saved.theme === "light") {
      this.theme = saved.theme;
    }
    if (typeof saved.ecoMode === "boolean") {
      this.ecoMode = saved.ecoMode;
    }
    if (typeof saved.ambientTintEnabled === "boolean") {
      this.ambientTintEnabled = saved.ambientTintEnabled;
    }
    if (typeof saved.sidebarWidth === "number") {
      this.sidebarWidth = Math.max(170, Math.min(360, saved.sidebarWidth));
    }
    if (typeof saved.splitWidth === "number") {
      this.splitWidth = Math.max(250, Math.min(520, saved.splitWidth));
    }
    applyThemeClass(this.theme);
  }

  private persist() {
    if (typeof localStorage === "undefined") return;
    try {
      const data: PersistedSettings = {
        layout: this.layout,
        playerPosition: this.playerPosition,
        theme: this.theme,
        ecoMode: this.ecoMode,
        ambientTintEnabled: this.ambientTintEnabled,
        sidebarWidth: this.sidebarWidth,
        splitWidth: this.splitWidth,
      };
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(data));
    } catch {
      // ignore storage quota errors
    }
  }

  setSidebarWidth(px: number) {
    this.sidebarWidth = Math.max(170, Math.min(360, Math.round(px)));
    this.persist();
  }

  setSplitWidth(px: number) {
    this.splitWidth = Math.max(250, Math.min(520, Math.round(px)));
    this.persist();
  }

  setLayout(profile: LayoutProfile) {
    this.layout = profile;
    this.persist();
  }

  setTheme(mode: ThemeMode) {
    this.theme = mode;
    applyThemeClass(mode);
    this.persist();
  }

  toggleTheme() {
    this.setTheme(this.theme === "dark" ? "light" : "dark");
  }

  toggleEcoMode() {
    this.ecoMode = !this.ecoMode;
    this.persist();
  }

  toggleAmbientTint() {
    this.ambientTintEnabled = !this.ambientTintEnabled;
    this.persist();
  }

  togglePlayerPosition() {
    this.playerPosition = this.playerPosition === "bottom" ? "top" : "bottom";
    this.persist();
  }

  toggleCommandPalette() {
    this.commandPaletteOpen = !this.commandPaletteOpen;
  }

  togglePlayback() {
    this.isPlaying = !this.isPlaying;
  }
}

export const appState = new AppSettingsStore();
