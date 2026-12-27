import { setUiZoom, type CoverTint, type PodcastShow } from "../ipc/commands";
import { grainTile, type Rgb } from "../softLight";

export type LayoutProfile = "classic" | "compact" | "zen";
export type PlayerPosition = "bottom" | "top";
export type RightPaneMode = "info" | "queue" | "recent" | "friends";
export type PlaylistSortMode = "default" | "alpha" | "tracks";

interface Theme {
  id: string;
  label: string;
  light?: boolean;
  /** Panels let a soft light behind them shine through. In Eco mode they are solid. */
  glass?: boolean;
  /** Comes with the theme until the user picks a colour of their own. */
  accent: string;
  /** Page, side panels, main panel and what floats above them. */
  colors: [string, string, string, string];
}

export const THEMES = [
  { id: "dark", label: "Koyu", accent: "#38d9e8", colors: ["#111214", "#151619", "#191b1f", "#1e2026"] },
  { id: "amoled", label: "Gece", accent: "#38d9e8", colors: ["#050608", "#0a0b0e", "#0e1014", "#16181d"] },
  { id: "graphite", label: "Grafit", accent: "#d6d9e0", colors: ["#161616", "#1c1c1c", "#222222", "#2b2b2b"] },
  { id: "ocean", label: "Okyanus", accent: "#5fb3ff", colors: ["#0a1019", "#0f1724", "#141e2e", "#1a263a"] },
  { id: "nordic", label: "Kutup", accent: "#88c0d0", colors: ["#20252f", "#272d38", "#2e3440", "#394150"] },
  { id: "forest", label: "Orman", accent: "#4cc38a", colors: ["#09110e", "#0e1915", "#13211c", "#1a2c25"] },
  { id: "violet", label: "Mor Gece", accent: "#b69cff", colors: ["#100d1a", "#161224", "#1c172e", "#26203d"] },
  { id: "wine", label: "Şarap", accent: "#f2788f", colors: ["#150b0f", "#1d1015", "#25151b", "#321d25"] },
  { id: "coffee", label: "Kahve", accent: "#e0a870", colors: ["#14100d", "#1b1612", "#231c17", "#2f2620"] },
  { id: "glass", label: "Cam", glass: true, accent: "#8fd3ff", colors: ["#10141c", "#171c26", "#1c2230", "#262d3d"] },
  { id: "light", label: "Açık", light: true, accent: "#38d9e8", colors: ["#eaecf0", "#f3f4f7", "#fafbfc", "#ffffff"] },
  { id: "cream", label: "Krem", light: true, accent: "#c0703c", colors: ["#ece5d8", "#f4eee3", "#fbf7ef", "#fffdf8"] },
  { id: "lavender", label: "Lavanta", light: true, accent: "#7c5cd6", colors: ["#e6e2f1", "#efecf7", "#f8f6fc", "#ffffff"] },
] as const satisfies readonly Theme[];
export type ThemeMode = (typeof THEMES)[number]["id"];

/** What is behind the full screen player. */
export const FULLSCREEN_BACKGROUNDS = [
  { value: "cover", label: "Bulanık kapak" },
  { value: "flow", label: "Akan renkler" },
  { value: "tint", label: "Kapak rengi" },
  { value: "plain", label: "Sade" },
] as const;
export type FullscreenBackground = (typeof FULLSCREEN_BACKGROUNDS)[number]["value"];

function themeOf(id: string): Theme {
  return THEMES.find((theme) => theme.id === id) ?? THEMES[0];
}

export const ACCENT_PRESETS: { id: string; label: string; hex: string }[] = [
  { id: "turquoise", label: "Turkuaz", hex: "#38d9e8" },
  { id: "emerald", label: "Yeşil", hex: "#2ec26b" },
  { id: "violet", label: "Ametist", hex: "#a78bfa" },
  { id: "coral", label: "Mercan", hex: "#fb7185" },
  { id: "amber", label: "Kehribar", hex: "#fbbf24" },
  { id: "sky", label: "Buz Mavisi", hex: "#60a5fa" },
];

export const UI_SCALE_PRESETS = [0.9, 1.0, 1.1, 1.2, 1.3, 1.4] as const;
const DEFAULT_UI_SCALE = 1.1;
const DEFAULT_ACCENT_HEX = "#38d9e8";

const SETTINGS_KEY = "spox:ui-settings:v1";

interface PersistedSettings {
  layout: LayoutProfile;
  playerPosition: PlayerPosition;
  theme: ThemeMode;
  accentColor: string;
  ecoMode: boolean;
  ecoFromBattery?: boolean;
  ecoAutoBattery?: boolean;
  ecoLowerBitrate?: boolean;
  ecoPauseDiscord?: boolean;
  ecoMinimalPanels?: boolean;
  ecoLimitQueue5?: boolean;
  ecoHideRowCovers?: boolean;
  ecoAutoZen?: boolean;
  ecoTrimMemory?: boolean;
  autoMemoryCleanMinutes?: number;
  downloadIncludeLyrics?: boolean;
  downloadIncludeCovers?: boolean;
  ambientTintEnabled: boolean;
  lyricsVisualizerEnabled: boolean;
  fullscreenBackground?: FullscreenBackground;
  uiScale: number;
  sidebarWidth: number;
  splitWidth: number;
  pinnedPlaylistIds?: string[];
  playlistSort?: PlaylistSortMode;
  crossfadeSeconds?: number;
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

function hexToRgbTuple(hex: string): [number, number, number] {
  const clean = hex.replace("#", "").trim();
  if (/^[0-9a-f]{6}$/i.test(clean)) {
    return [
      parseInt(clean.slice(0, 2), 16),
      parseInt(clean.slice(2, 4), 16),
      parseInt(clean.slice(4, 6), 16),
    ];
  }
  return [56, 217, 232];
}

function applyThemeClass(id: ThemeMode) {
  if (typeof document === "undefined") return;
  const theme = themeOf(id);
  const el = document.documentElement;
  el.classList.toggle("light", Boolean(theme.light));
  el.classList.toggle("dark", !theme.light);
  // The style sheet already has the colours of the plain dark theme.
  el.classList.toggle("themed", id !== "dark");
  theme.colors.forEach((color, i) => el.style.setProperty(`--theme-${i}`, color));
}

function applyAccentColor(hex: string) {
  if (typeof document === "undefined") return;
  const normalized = /^#[0-9a-f]{6}$/i.test(hex) ? hex : DEFAULT_ACCENT_HEX;
  const [r, g, b] = hexToRgbTuple(normalized);
  const softR = Math.min(255, Math.round(r * 0.78 + 255 * 0.22));
  const softG = Math.min(255, Math.round(g * 0.78 + 255 * 0.22));
  const softB = Math.min(255, Math.round(b * 0.78 + 255 * 0.22));
  const root = document.documentElement.style;
  root.setProperty("--spox-accent", normalized);
  root.setProperty("--spox-accent-rgb", `${r}, ${g}, ${b}`);
  root.setProperty("--spox-accent-soft", `rgb(${softR}, ${softG}, ${softB})`);
  // White would vanish on a bright accent.
  const brightness = (r * 299 + g * 587 + b * 114) / 1000;
  root.setProperty("--spox-on-accent", brightness > 190 ? "#16181d" : "#ffffff");
}

class AppSettingsStore {
  /// What is on screen. Eco can show Zen without changing the layout the user chose.
  layout = $state<LayoutProfile>("classic");
  private chosenLayout: LayoutProfile = "classic";
  playerPosition = $state<PlayerPosition>("bottom");
  theme = $state<ThemeMode>("dark");
  accentColor = $state<string>(DEFAULT_ACCENT_HEX);
  ecoMode = $state(false);
  /// Eco was turned on by the battery, so the charger turns it off again.
  private ecoFromBattery = false;
  ecoAutoBattery = $state(true);
  ecoLowerBitrate = $state(true);
  ecoPauseDiscord = $state(false);
  ecoMinimalPanels = $state(true);
  ecoLimitQueue5 = $state(true);
  ecoHideRowCovers = $state(true);
  ecoAutoZen = $state(false);
  ecoTrimMemory = $state(true);
  autoMemoryCleanMinutes = $state<number>(5);
  lastMemoryCleanAt = $state<number | null>(null);
  downloadIncludeLyrics = $state(true);
  downloadIncludeCovers = $state(true);
  ambientTintEnabled = $state(true);
  lyricsVisualizerEnabled = $state(true);
  fullscreenBackground = $state<FullscreenBackground>("cover");
  uiScale = $state(DEFAULT_UI_SCALE);
  sidebarWidth = $state(228);
  splitWidth = $state(336);
  rightPaneMode = $state<RightPaneMode>("info");
  pinnedPlaylistIds = $state<string[]>([]);
  playlistSort = $state<PlaylistSortMode>("default");
  crossfadeSeconds = $state<number>(0);
  coverTint = $state<CoverTint | null>(null);
  commandPaletteOpen = $state(false);
  /// Set while the window for pasted Spotify links is open.
  linkModal = $state<{ link: string } | null>(null);
  /// A show the podcast page opens next.
  showToOpen = $state<PodcastShow | null>(null);
  /// The search page starts with people.
  searchPeopleFirst = $state(false);
  isPlaying = $state(false);

  constructor() {
    this.reloadSaved();
    if (typeof document === "undefined") return;
    document.documentElement.style.setProperty("--spox-grain", grainTile());
    $effect.root(() => {
      $effect(() => this.paintGlass());
    });
  }

  /// Also used by the mini player, when the main window has saved something.
  reloadSaved() {
    const saved = loadSettings();
    if (saved.layout === "classic" || saved.layout === "compact" || saved.layout === "zen") {
      this.layout = this.chosenLayout = saved.layout;
    }
    if (saved.playerPosition === "bottom" || saved.playerPosition === "top") {
      this.playerPosition = saved.playerPosition;
    }
    if (THEMES.some((theme) => theme.id === saved.theme)) {
      this.theme = saved.theme as ThemeMode;
    }
    if (typeof saved.accentColor === "string" && /^#[0-9a-f]{6}$/i.test(saved.accentColor)) {
      this.accentColor = saved.accentColor;
    }
    if (typeof saved.ecoMode === "boolean") {
      this.ecoMode = saved.ecoMode;
      this.ecoFromBattery = saved.ecoFromBattery === true;
    }
    if (typeof saved.ecoAutoBattery === "boolean") {
      this.ecoAutoBattery = saved.ecoAutoBattery;
    }
    if (typeof saved.ecoLowerBitrate === "boolean") {
      this.ecoLowerBitrate = saved.ecoLowerBitrate;
    }
    if (typeof saved.ecoPauseDiscord === "boolean") {
      this.ecoPauseDiscord = saved.ecoPauseDiscord;
    }
    if (typeof saved.ecoMinimalPanels === "boolean") {
      this.ecoMinimalPanels = saved.ecoMinimalPanels;
    }
    if (typeof saved.ecoLimitQueue5 === "boolean") {
      this.ecoLimitQueue5 = saved.ecoLimitQueue5;
    }
    if (typeof saved.ecoHideRowCovers === "boolean") {
      this.ecoHideRowCovers = saved.ecoHideRowCovers;
    }
    if (typeof saved.ecoAutoZen === "boolean") {
      this.ecoAutoZen = saved.ecoAutoZen;
    }
    if (typeof saved.ecoTrimMemory === "boolean") {
      this.ecoTrimMemory = saved.ecoTrimMemory;
    }
    if (typeof saved.autoMemoryCleanMinutes === "number" && Number.isFinite(saved.autoMemoryCleanMinutes)) {
      this.autoMemoryCleanMinutes = Math.max(0, Math.min(60, Math.round(saved.autoMemoryCleanMinutes)));
    }
    if (typeof saved.downloadIncludeLyrics === "boolean") {
      this.downloadIncludeLyrics = saved.downloadIncludeLyrics;
    }
    if (typeof saved.downloadIncludeCovers === "boolean") {
      this.downloadIncludeCovers = saved.downloadIncludeCovers;
    }
    if (typeof saved.ambientTintEnabled === "boolean") {
      this.ambientTintEnabled = saved.ambientTintEnabled;
    }
    if (typeof saved.lyricsVisualizerEnabled === "boolean") {
      this.lyricsVisualizerEnabled = saved.lyricsVisualizerEnabled;
    }
    if (FULLSCREEN_BACKGROUNDS.some((background) => background.value === saved.fullscreenBackground)) {
      this.fullscreenBackground = saved.fullscreenBackground!;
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
    if (Array.isArray(saved.pinnedPlaylistIds)) {
      this.pinnedPlaylistIds = saved.pinnedPlaylistIds.filter((x): x is string => typeof x === "string");
    }
    if (
      saved.playlistSort === "default" ||
      saved.playlistSort === "alpha" ||
      saved.playlistSort === "tracks"
    ) {
      this.playlistSort = saved.playlistSort;
    }
    if (typeof saved.crossfadeSeconds === "number" && Number.isFinite(saved.crossfadeSeconds)) {
      this.crossfadeSeconds = Math.max(0, Math.min(12, Math.round(saved.crossfadeSeconds)));
    }
    applyThemeClass(this.theme);
    applyAccentColor(this.accentColor);
  }

  private paintGlass() {
    document.documentElement.classList.toggle("glass", this.isGlass);
  }

  private persist() {
    if (typeof localStorage === "undefined") return;
    try {
      const data: PersistedSettings = {
        layout: this.chosenLayout,
        playerPosition: this.playerPosition,
        theme: this.theme,
        accentColor: this.accentColor,
        ecoMode: this.ecoMode,
        ecoFromBattery: this.ecoFromBattery,
        ecoAutoBattery: this.ecoAutoBattery,
        ecoLowerBitrate: this.ecoLowerBitrate,
        ecoPauseDiscord: this.ecoPauseDiscord,
        ecoMinimalPanels: this.ecoMinimalPanels,
        ecoLimitQueue5: this.ecoLimitQueue5,
        ecoHideRowCovers: this.ecoHideRowCovers,
        ecoAutoZen: this.ecoAutoZen,
        ecoTrimMemory: this.ecoTrimMemory,
        autoMemoryCleanMinutes: this.autoMemoryCleanMinutes,
        downloadIncludeLyrics: this.downloadIncludeLyrics,
        downloadIncludeCovers: this.downloadIncludeCovers,
        ambientTintEnabled: this.ambientTintEnabled,
        lyricsVisualizerEnabled: this.lyricsVisualizerEnabled,
        fullscreenBackground: this.fullscreenBackground,
        uiScale: this.uiScale,
        sidebarWidth: this.sidebarWidth,
        splitWidth: this.splitWidth,
        pinnedPlaylistIds: this.pinnedPlaylistIds,
        playlistSort: this.playlistSort,
        crossfadeSeconds: this.crossfadeSeconds,
      };
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(data));
    } catch {
      // ignore storage quota errors
    }
  }

  setAccentColor(hex: string) {
    if (!/^#[0-9a-f]{6}$/i.test(hex)) return;
    this.accentColor = hex.toLowerCase();
    applyAccentColor(this.accentColor);
    this.persist();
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

  setFullscreenBackground(kind: FullscreenBackground) {
    this.fullscreenBackground = kind;
    this.persist();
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
    this.layout = this.chosenLayout = profile;
    this.persist();
  }

  setEcoZen(on: boolean) {
    this.layout = on ? "zen" : this.chosenLayout;
  }

  /// Page, side panels, main panel and what floats above them.
  themeColor(index: 0 | 1 | 2 | 3): Rgb {
    return hexToRgbTuple(themeOf(this.theme).colors[index]);
  }

  get accentRgb(): Rgb {
    return hexToRgbTuple(this.accentColor);
  }

  get isGlass(): boolean {
    return Boolean(themeOf(this.theme).glass) && !this.ecoMode;
  }

  get isLight(): boolean {
    return Boolean(themeOf(this.theme).light);
  }

  setTheme(mode: ThemeMode, _origin?: { x: number; y: number }) {
    if (this.theme === mode) return;

    const apply = () => {
      if (this.accentColor === themeOf(this.theme).accent) {
        this.accentColor = themeOf(mode).accent;
        applyAccentColor(this.accentColor);
      }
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

    const next = themeOf(mode);
    const tint = (color: string, percent: number) =>
      `color-mix(in srgb, ${color} ${percent}%, transparent)`;
    spawnVeil(
      0,
      `linear-gradient(90deg, transparent 0%, ${tint(next.accent, 15)} 45%, ${tint(next.colors[0], 42)} 75%, transparent 100%)`,
      34
    );
    spawnVeil(
      85,
      `linear-gradient(90deg, transparent 0%, ${tint(next.accent, 13)} 50%, transparent 100%)`,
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
    this.setTheme(this.isLight ? "dark" : "light", origin);
  }

  toggleEcoMode() {
    this.ecoMode = !this.ecoMode;
    this.ecoFromBattery = false;
    this.persist();
  }

  /// Eco that the user turned on stays on when the charger is connected.
  applyPowerSource(onBattery: boolean) {
    if (onBattery && this.ecoAutoBattery && !this.ecoMode) {
      this.ecoMode = this.ecoFromBattery = true;
    } else if (!onBattery && this.ecoFromBattery) {
      this.ecoMode = this.ecoFromBattery = false;
    } else {
      return;
    }
    this.persist();
  }

  toggleEcoAutoBattery() {
    this.ecoAutoBattery = !this.ecoAutoBattery;
    this.persist();
  }

  toggleEcoLowerBitrate() {
    this.ecoLowerBitrate = !this.ecoLowerBitrate;
    this.persist();
  }

  toggleEcoPauseDiscord() {
    this.ecoPauseDiscord = !this.ecoPauseDiscord;
    this.persist();
  }

  toggleEcoMinimalPanels() {
    this.ecoMinimalPanels = !this.ecoMinimalPanels;
    this.persist();
  }

  toggleEcoLimitQueue5() {
    this.ecoLimitQueue5 = !this.ecoLimitQueue5;
    this.persist();
  }

  toggleEcoHideRowCovers() {
    this.ecoHideRowCovers = !this.ecoHideRowCovers;
    this.persist();
  }

  toggleEcoAutoZen() {
    this.ecoAutoZen = !this.ecoAutoZen;
    this.persist();
  }

  toggleEcoTrimMemory() {
    this.ecoTrimMemory = !this.ecoTrimMemory;
    this.persist();
  }

  setAutoMemoryCleanMinutes(mins: number) {
    this.autoMemoryCleanMinutes = Math.max(0, Math.min(60, Math.round(mins)));
    this.persist();
  }

  markMemoryCleaned() {
    this.lastMemoryCleanAt = Date.now();
  }

  toggleDownloadIncludeLyrics() {
    this.downloadIncludeLyrics = !this.downloadIncludeLyrics;
    this.persist();
  }

  toggleDownloadIncludeCovers() {
    this.downloadIncludeCovers = !this.downloadIncludeCovers;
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

  isPlaylistPinned(playlistId: string): boolean {
    return this.pinnedPlaylistIds.includes(playlistId);
  }

  togglePinPlaylist(playlistId: string): boolean {
    if (this.pinnedPlaylistIds.includes(playlistId)) {
      this.pinnedPlaylistIds = this.pinnedPlaylistIds.filter((id) => id !== playlistId);
      this.persist();
      return false;
    }
    this.pinnedPlaylistIds = [playlistId, ...this.pinnedPlaylistIds];
    this.persist();
    return true;
  }

  setPlaylistSort(mode: PlaylistSortMode) {
    this.playlistSort = mode;
    this.persist();
  }

  setCrossfadeSeconds(sec: number) {
    this.crossfadeSeconds = Math.max(0, Math.min(12, Math.round(sec)));
    this.persist();
  }
}

export const appState = new AppSettingsStore();
