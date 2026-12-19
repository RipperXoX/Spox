import { setUiZoom, type CoverTint } from "../ipc/commands";

export type LayoutProfile = "classic" | "compact" | "zen";
export type PlayerPosition = "bottom" | "top";
export type ThemeMode = "dark" | "light";
export type RightPaneMode = "info" | "queue" | "friends";

export const UI_SCALE_PRESETS = [0.9, 1.0, 1.1, 1.2, 1.3, 1.4] as const;
const DEFAULT_UI_SCALE = 1.1;

const SETTINGS_KEY = "spox:ui-settings:v1";

interface PersistedSettings {
  layout: LayoutProfile;
  playerPosition: PlayerPosition;
  theme: ThemeMode;
  ecoMode: boolean;
  ambientTintEnabled: boolean;
  lyricsVisualizerEnabled: boolean;
  uiScale: number;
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
  lyricsVisualizerEnabled = $state(true);
  uiScale = $state(DEFAULT_UI_SCALE);
  sidebarWidth = $state(228);
  splitWidth = $state(336);
  rightPaneMode = $state<RightPaneMode>("info");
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
    if (typeof saved.lyricsVisualizerEnabled === "boolean") {
      this.lyricsVisualizerEnabled = saved.lyricsVisualizerEnabled;
    }
    if (typeof saved.uiScale === "number" && Number.isFinite(saved.uiScale)) {
      this.uiScale = Math.round(Math.max(0.85, Math.min(1.45, saved.uiScale)) * 100) / 100;
    }
    if (typeof saved.sidebarWidth === "number") {
      this.sidebarWidth = Math.max(170, Math.min(360, saved.sidebarWidth));
    }
    if (typeof saved.splitWidth === "number") {
      this.splitWidth = Math.max(260, Math.min(520, saved.splitWidth));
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
        lyricsVisualizerEnabled: this.lyricsVisualizerEnabled,
        uiScale: this.uiScale,
        sidebarWidth: this.sidebarWidth,
        splitWidth: this.splitWidth,
      };
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(data));
    } catch {
      // ignore storage quota errors
    }
  }

  applyUiScale() {
    void setUiZoom(this.uiScale);
  }

  setUiScale(scale: number) {
    const clamped = Math.round(Math.max(0.85, Math.min(1.45, scale)) * 100) / 100;
    this.uiScale = clamped;
    this.persist();
    void setUiZoom(clamped);
  }

  nudgeUiScale(delta: number) {
    this.setUiScale(this.uiScale + delta);
  }

  resetUiScale() {
    this.setUiScale(DEFAULT_UI_SCALE);
  }

  toggleLyricsVisualizer() {
    this.lyricsVisualizerEnabled = !this.lyricsVisualizerEnabled;
    this.persist();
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

  setTheme(mode: ThemeMode, _origin?: { x: number; y: number }) {
    if (this.theme === mode) return;

    const apply = () => {
      this.theme = mode;
      applyThemeClass(mode);
      this.persist();
    };

    if (
      typeof document === "undefined" ||
      this.ecoMode ||
      typeof document.startViewTransition !== "function"
    ) {
      apply();
      return;
    }

    // Spawn 2 staggered translucent diagonal sweep layers for a silky layered curtain feel.
    const spawnVeil = (delayMs: number, background: string, widthPct: number) => {
      const el = document.createElement("div");
      el.className = "spox-theme-veil";
      el.style.width = `${widthPct}%`;
      el.style.background = background;
      el.style.animationDelay = `${delayMs}ms`;
      document.body.appendChild(el);
      setTimeout(() => el.remove(), 1100 + delayMs);
    };

    const isToLight = mode === "light";
    spawnVeil(
      0,
      isToLight
        ? "linear-gradient(90deg, transparent 0%, rgba(56, 217, 232, 0.16) 45%, rgba(250, 251, 252, 0.38) 75%, transparent 100%)"
        : "linear-gradient(90deg, transparent 0%, rgba(56, 217, 232, 0.14) 45%, rgba(17, 18, 20, 0.45) 75%, transparent 100%)",
      34
    );
    spawnVeil(
      85,
      isToLight
        ? "linear-gradient(90deg, transparent 0%, rgba(94, 234, 212, 0.14) 50%, transparent 100%)"
        : "linear-gradient(90deg, transparent 0%, rgba(94, 234, 212, 0.12) 50%, transparent 100%)",
      22
    );

    const transition = document.startViewTransition(() => {
      apply();
    });

    void transition.ready
      .then(() => {
        document.documentElement.animate(
          {
            clipPath: [
              "polygon(-35% 0%, -5% 0%, -35% 100%, -65% 100%)",
              "polygon(0% 0%, 135% 0%, 105% 100%, 0% 100%)",
              "polygon(0% 0%, 165% 0%, 165% 100%, 0% 100%)",
            ],
          },
          {
            duration: 880,
            easing: "cubic-bezier(0.22, 1, 0.36, 1)",
            pseudoElement: "::view-transition-new(root)",
          }
        );
      })
      .catch(() => {});
  }

  toggleTheme(origin?: { x: number; y: number }) {
    this.setTheme(this.theme === "dark" ? "light" : "dark", origin);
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
