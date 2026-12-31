import { hexToHsl, hslToHex, isHex } from "../colorMath";
import { t } from "../i18n";
import {
  setUiZoom,
  type CoverTint,
  type PlaylistSummary,
  type PodcastShow,
  type SpotifyFolder,
} from "../ipc/commands";
import {
  orderAfterPlaying,
  PLAYLIST_SORTS,
  type PlaylistFolder,
  type PlaylistLayout,
  type PlaylistSortMode,
} from "../playlistOrder";
import { IS_WINDOWS } from "../platform";
import { grainTile, type Rgb } from "../softLight";

export type LayoutProfile = "classic" | "compact" | "zen";
export type PlayerPosition = "bottom" | "top" | "left" | "right";
const PLAYER_POSITIONS: readonly PlayerPosition[] = ["bottom", "top", "left", "right"];
export type RightPaneMode = "info" | "queue" | "recent" | "friends" | "jam";

interface Theme {
  id: string;
  label: string;
  light?: boolean;
  /** Panels let a soft light behind them shine through. In Eco mode they are solid. */
  glass?: boolean;
  /** The wallpaper of the desktop is what shines through. */
  desktop?: boolean;
  /** Comes with the theme until the user picks a colour of their own. */
  accent: string;
  /** Page, side panels, main panel and what floats above them. */
  colors: [string, string, string, string];
}

export const THEMES = [
  { id: "dark", label: t("Koyu"), accent: "#38d9e8", colors: ["#111214", "#151619", "#191b1f", "#1e2026"] },
  { id: "amoled", label: t("Gece"), accent: "#38d9e8", colors: ["#050608", "#0a0b0e", "#0e1014", "#16181d"] },
  { id: "graphite", label: t("Grafit"), accent: "#d6d9e0", colors: ["#161616", "#1c1c1c", "#222222", "#2b2b2b"] },
  { id: "ocean", label: t("Okyanus"), accent: "#5fb3ff", colors: ["#0a1019", "#0f1724", "#141e2e", "#1a263a"] },
  { id: "nordic", label: t("Kutup"), accent: "#88c0d0", colors: ["#20252f", "#272d38", "#2e3440", "#394150"] },
  { id: "forest", label: t("Orman"), accent: "#4cc38a", colors: ["#09110e", "#0e1915", "#13211c", "#1a2c25"] },
  { id: "violet", label: t("Mor Gece"), accent: "#b69cff", colors: ["#100d1a", "#161224", "#1c172e", "#26203d"] },
  { id: "wine", label: t("Şarap"), accent: "#f2788f", colors: ["#150b0f", "#1d1015", "#25151b", "#321d25"] },
  { id: "coffee", label: t("Kahve"), accent: "#e0a870", colors: ["#14100d", "#1b1612", "#231c17", "#2f2620"] },
  { id: "glass", label: t("Cam"), glass: true, accent: "#8fd3ff", colors: ["#10141c", "#171c26", "#1c2230", "#262d3d"] },
  { id: "desktop", label: t("Masaüstü"), glass: true, desktop: true, accent: "#8fd3ff", colors: ["#12151b", "#191d25", "#1f242e", "#2a303c"] },
  { id: "light", label: t("Açık#tema"), light: true, accent: "#38d9e8", colors: ["#eaecf0", "#f3f4f7", "#fafbfc", "#ffffff"] },
  { id: "cream", label: t("Krem"), light: true, accent: "#c0703c", colors: ["#ece5d8", "#f4eee3", "#fbf7ef", "#fffdf8"] },
  { id: "lavender", label: t("Lavanta"), light: true, accent: "#7c5cd6", colors: ["#e6e2f1", "#efecf7", "#f8f6fc", "#ffffff"] },
] as const satisfies readonly Theme[];
/** Only Windows tells which wallpaper it shows. */
export const SHOWN_THEMES = THEMES.filter((theme) => IS_WINDOWS || theme.id !== "desktop");
export type ThemeMode = (typeof THEMES)[number]["id"] | "custom";

/** What is behind the full screen player. */
export const FULLSCREEN_BACKGROUNDS = [
  { value: "cover", label: t("Bulanık kapak") },
  { value: "flow", label: t("Akan renkler") },
  { value: "tint", label: t("Kapak rengi") },
  { value: "plain", label: t("Sade") },
] as const;
export type FullscreenBackground = (typeof FULLSCREEN_BACKGROUNDS)[number]["value"];

export const DEFAULT_THEME_COLOR = "#5b3fa8";

/// A theme made of one colour. Only its tone and depth are taken over, so that text stays readable
/// on every choice. A bright colour gives a light theme.
function themeFrom(color: string): Theme {
  const [h, s, l] = hexToHsl(color);
  const light = l > 62;
  const grey = s < 8;
  const page = light ? 86 + ((l - 62) / 38) * 7 : 4 + l * 0.2;
  const tone = Math.min(s, light ? 60 : 46);
  const steps = light ? [0, 3.5, 6.5, 8.5] : [0, 2.2, 4.6, 8.6];
  return {
    id: "custom",
    label: t("Özel"),
    light,
    accent: grey ? (light ? "#4a4e57" : "#d6d9e0") : hslToHex(h, Math.max(50, Math.min(s, 88)), light ? 42 : 70),
    colors: steps.map((step) => hslToHex(h, tone, Math.min(100, page + step))) as Theme["colors"],
  };
}

let customColor = $state(DEFAULT_THEME_COLOR);

function themeOf(id: string): Theme {
  if (id === "custom") return themeFrom(customColor);
  return THEMES.find((theme) => theme.id === id) ?? THEMES[0];
}

export const ACCENT_PRESETS: { id: string; label: string; hex: string }[] = [
  { id: "turquoise", label: t("Turkuaz"), hex: "#38d9e8" },
  { id: "emerald", label: t("Yeşil"), hex: "#2ec26b" },
  { id: "violet", label: t("Ametist"), hex: "#a78bfa" },
  { id: "coral", label: t("Mercan"), hex: "#fb7185" },
  { id: "amber", label: t("Kehribar"), hex: "#fbbf24" },
  { id: "sky", label: t("Buz Mavisi"), hex: "#60a5fa" },
];

export const UI_SCALE_PRESETS = [0.9, 1.0, 1.1, 1.2, 1.3, 1.4] as const;
const DEFAULT_UI_SCALE = 1.1;
export const DEFAULT_ACCENT_HEX = "#38d9e8";

const SETTINGS_KEY = "spox:ui-settings:v1";

interface PersistedSettings {
  layout: LayoutProfile;
  playerPosition: PlayerPosition;
  theme: ThemeMode;
  themeColor?: string;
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
  songWavesEnabled?: boolean;
  fullscreenBackground?: FullscreenBackground;
  uiScale: number;
  uiGrows: boolean;
  sidebarWidth: number;
  splitWidth: number;
  pinnedPlaylistIds?: string[];
  playlistSort?: PlaylistSortMode;
  playlistOrder?: string[];
  playlistFolders?: PlaylistFolder[];
  playlistFolderOf?: Record<string, string>;
  spotifyFolders?: Record<string, string[]>;
  crossfadeSeconds?: number;
  shortcutKeys?: Record<string, string>;
}

/** What a folder made of two playlists is called until the user names it. */
const NEW_FOLDER_NAME = t("Yeni klasör");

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
  /// A game fills the screen, see `gameMode.ts`.
  inGame = $state(false);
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
  /** Moving waves for a song without lyrics. */
  songWavesEnabled = $state(true);
  fullscreenBackground = $state<FullscreenBackground>("cover");
  uiScale = $state(DEFAULT_UI_SCALE);
  /// In a large window everything is larger than `uiScale` says.
  uiGrows = $state(true);
  sidebarWidth = $state(228);
  splitWidth = $state(336);
  rightPaneMode = $state<RightPaneMode>("info");
  pinnedPlaylistIds = $state<string[]>([]);
  playlistSort = $state<PlaylistSortMode>("default");
  /// Order and folders are kept on this computer. A folder only goes to Spotify when the user asks.
  playlistOrder = $state.raw<string[]>([]);
  playlistFolders = $state.raw<PlaylistFolder[]>([]);
  playlistFolderOf = $state.raw<Record<string, string>>({});
  /// What Spotify's own folders held when they were last looked at.
  private spotifyFolders: Record<string, string[]> = {};
  crossfadeSeconds = $state<number>(0);
  coverTint = $state<CoverTint | null>(null);
  commandPaletteOpen = $state(false);
  /// Where the settings page has to go next.
  settingsSection = $state<string | null>(null);
  /// Only what the user changed. An empty text means that the shortcut was taken away.
  shortcutKeys = $state.raw<Record<string, string>>({});
  /// Set while the window for pasted Spotify links is open.
  linkModal = $state<{ link: string } | null>(null);
  /// Set while the window that makes an invitation to a Blend is open.
  blendModal = $state(false);
  /// The page that installs Soloist, or puts a newer one over it.
  soloistSetup = $state<"setup" | "update" | null>(null);
  /// The window for the copies of a playlist and for cleaning it up.
  playlistCare = $state<{
    id: string;
    name: string;
    canEdit: boolean;
    gone?: boolean;
    page?: "clean" | "copies";
  } | null>(null);
  releaseNotesOpen = $state(false);
  /// The window that sets the alarm.
  alarmModal = $state(false);
  /// The first look around Spox.
  tourOpen = $state(false);
  /// The step the tour opens at the next time.
  tourStart = 0;
  /// The very first pages: language, colours, arrangement and account.
  welcomeOpen = $state(false);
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
    if (saved.playerPosition && PLAYER_POSITIONS.includes(saved.playerPosition)) {
      this.playerPosition = saved.playerPosition;
    }
    if (isHex(saved.themeColor)) customColor = saved.themeColor;
    if (saved.theme === "custom" || THEMES.some((theme) => theme.id === saved.theme)) {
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
    if (typeof saved.songWavesEnabled === "boolean") this.songWavesEnabled = saved.songWavesEnabled;
    if (FULLSCREEN_BACKGROUNDS.some((background) => background.value === saved.fullscreenBackground)) {
      this.fullscreenBackground = saved.fullscreenBackground!;
    }
    this.uiGrows = saved.uiGrows !== false;
    if (typeof saved.uiScale === "number" && Number.isFinite(saved.uiScale)) {
      this.uiScale = Math.round(Math.max(0.85, Math.min(1.45, saved.uiScale)) * 100) / 100;
    }
    if (typeof saved.sidebarWidth === "number") {
      this.sidebarWidth = Math.max(170, Math.min(360, saved.sidebarWidth));
    }
    if (typeof saved.splitWidth === "number") {
      this.splitWidth = Math.max(200, Math.min(640, saved.splitWidth));
    }
    if (Array.isArray(saved.pinnedPlaylistIds)) {
      this.pinnedPlaylistIds = saved.pinnedPlaylistIds.filter((x): x is string => typeof x === "string");
    }
    if (PLAYLIST_SORTS.some((sort) => sort.id === saved.playlistSort)) {
      this.playlistSort = saved.playlistSort!;
    }
    if (Array.isArray(saved.playlistOrder)) this.playlistOrder = saved.playlistOrder;
    if (Array.isArray(saved.playlistFolders)) this.playlistFolders = saved.playlistFolders;
    this.playlistFolderOf = saved.playlistFolderOf ?? {};
    this.spotifyFolders = saved.spotifyFolders ?? {};
    this.removeBareFolders();
    if (typeof saved.crossfadeSeconds === "number" && Number.isFinite(saved.crossfadeSeconds)) {
      this.crossfadeSeconds = Math.max(0, Math.min(12, Math.round(saved.crossfadeSeconds)));
    }
    this.shortcutKeys = saved.shortcutKeys ?? {};
    applyThemeClass(this.theme);
    applyAccentColor(this.accentColor);
  }

  private paintGlass() {
    document.documentElement.classList.toggle("glass", this.isGlass);
    document.documentElement.classList.toggle("desktop", this.isDesktop);
  }

  private persist() {
    if (typeof localStorage === "undefined") return;
    try {
      const data: PersistedSettings = {
        layout: this.chosenLayout,
        playerPosition: this.playerPosition,
        theme: this.theme,
        themeColor: customColor,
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
        songWavesEnabled: this.songWavesEnabled,
        fullscreenBackground: this.fullscreenBackground,
        uiScale: this.uiScale,
        uiGrows: this.uiGrows,
        sidebarWidth: this.sidebarWidth,
        splitWidth: this.splitWidth,
        pinnedPlaylistIds: this.pinnedPlaylistIds,
        playlistSort: this.playlistSort,
        playlistOrder: this.playlistOrder,
        playlistFolders: this.playlistFolders,
        playlistFolderOf: this.playlistFolderOf,
        spotifyFolders: this.spotifyFolders,
        crossfadeSeconds: this.crossfadeSeconds,
        shortcutKeys: this.shortcutKeys,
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
    void setUiZoom(this.uiScale, this.uiGrows);
  }

  toggleUiGrows() {
    this.uiGrows = !this.uiGrows;
    this.persist();
    this.applyUiScale();
  }

  setUiScale(scale: number) {
    const clamped = Math.round(Math.max(0.85, Math.min(1.45, scale)) * 100) / 100;
    this.uiScale = clamped;
    this.persist();
    this.applyUiScale();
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

  get showsSongWaves(): boolean {
    return (
      this.songWavesEnabled && !this.calm && !matchMedia("(prefers-reduced-motion: reduce)").matches
    );
  }

  toggleSongWaves() {
    this.songWavesEnabled = !this.songWavesEnabled;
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
    this.splitWidth = Math.max(200, Math.min(640, Math.round(px)));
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
    return Boolean(themeOf(this.theme).glass) && !this.calm;
  }

  /// The wallpaper of the desktop is behind the panels.
  get isDesktop(): boolean {
    return this.isGlass && Boolean(themeOf(this.theme).desktop);
  }

  get isLight(): boolean {
    return Boolean(themeOf(this.theme).light);
  }

  get customTheme(): Theme {
    return themeFrom(customColor);
  }

  get customThemeColor(): string {
    return customColor;
  }

  /// The colour the user's own theme is made of. It shows at once, also while the finger moves.
  setCustomThemeColor(hex: string) {
    const ownAccent = this.accentColor !== this.customTheme.accent;
    customColor = hex.toLowerCase();
    applyThemeClass("custom");
    if (ownAccent) this.persist();
    else this.setAccentColor(this.customTheme.accent);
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
      this.calm ||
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

  /// No effects now, whether to save power or to leave it to a game.
  get calm(): boolean {
    return this.ecoMode || this.inGame;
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
    this.setPlayerPosition(this.playerPosition === "bottom" ? "top" : "bottom");
  }

  setPlayerPosition(position: PlayerPosition) {
    this.playerPosition = position;
    this.persist();
  }

  /// Without a combo the shortcut has its first keys again.
  setShortcut(id: string, combo: string | undefined) {
    const { [id]: _, ...rest } = this.shortcutKeys;
    this.shortcutKeys = combo === undefined ? rest : { ...rest, [id]: combo };
    this.persist();
  }

  resetShortcuts(keys: Record<string, string> = {}) {
    this.shortcutKeys = keys;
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

  get playlistLayout(): PlaylistLayout {
    return {
      sort: this.playlistSort,
      order: this.playlistOrder,
      pinned: this.pinnedPlaylistIds,
      folders: this.playlistFolders,
      folderOf: this.playlistFolderOf,
    };
  }

  playlistPlayed(playlistId: string, playlists: PlaylistSummary[]) {
    if (this.playlistSort !== "default" || !playlists.some((p) => p.id === playlistId)) return;
    this.playlistOrder = orderAfterPlaying(playlistId, playlists, this.playlistLayout);
    this.persist();
  }

  /// Takes over what was dragged. A list sorted by name or size is in the user's own order then.
  setPlaylistOrder(order: string[]) {
    this.playlistOrder = order;
    if (this.playlistSort !== "default") this.playlistSort = "manual";
    this.persist();
  }

  /// `folderId` is null for a playlist that is in no folder. Tells whether the folder it was in is
  /// gone now.
  setPlaylistFolder(playlistId: string, folderId: string | null): boolean {
    const { [playlistId]: _, ...rest } = this.playlistFolderOf;
    this.playlistFolderOf = folderId ? { ...rest, [playlistId]: folderId } : rest;
    const before = this.playlistFolders.length;
    this.removeBareFolders();
    this.persist();
    return this.playlistFolders.length < before;
  }

  /// A folder nobody gave a name or a picture is of no use once it is empty.
  private removeBareFolders() {
    const used = new Set(Object.values(this.playlistFolderOf));
    const kept = this.playlistFolders.filter(
      (f) => used.has(f.id) || f.cover || f.name !== NEW_FOLDER_NAME
    );
    if (kept.length < this.playlistFolders.length) this.playlistFolders = kept;
  }

  /// Puts Blends that are in no folder into the one for Blends. Returns what takes that back if the
  /// folder is new.
  fileBlends(playlistIds: string[]): (() => void) | null {
    const loose = playlistIds.filter((id) => !this.playlistFolderOf[id]);
    if (loose.length === 0) return null;
    const undo = this.rememberPlaylistFolders();
    const known = this.playlistFolders.find((f) => f.blends);
    const folder = known ?? { ...this.createPlaylistFolder(t("Blend'ler")), blends: true };
    if (!known) this.playlistFolders = this.playlistFolders.map((f) => (f.id === folder.id ? folder : f));
    this.playlistFolderOf = {
      ...this.playlistFolderOf,
      ...Object.fromEntries(loose.map((id) => [id, folder.id])),
    };
    this.persist();
    return known ? null : undo;
  }

  /// Returns what brings the folders and the order back to how they are now.
  rememberPlaylistFolders(): () => void {
    const { playlistFolders, playlistFolderOf, playlistOrder, playlistSort } = this;
    return () => {
      Object.assign(this, { playlistFolders, playlistFolderOf, playlistOrder, playlistSort });
      this.persist();
    };
  }

  createPlaylistFolder(name: string): PlaylistFolder {
    const folder = { id: `folder:${crypto.randomUUID()}`, name, open: true };
    this.playlistFolders = [...this.playlistFolders, folder];
    this.persist();
    return folder;
  }

  /// Makes a folder of two playlists in the place of the second one. `order` is what is shown.
  combinePlaylists(playlistId: string, targetId: string, order: string[]): PlaylistFolder {
    const folder = this.createPlaylistFolder(NEW_FOLDER_NAME);
    this.playlistFolderOf = {
      ...this.playlistFolderOf,
      [playlistId]: folder.id,
      [targetId]: folder.id,
    };
    if (this.playlistSort === "default" || this.playlistSort === "manual") {
      const rest = order.filter((id) => id !== playlistId);
      this.playlistOrder = rest.flatMap((id) =>
        id === targetId ? [folder.id, targetId, playlistId] : [id]
      );
    }
    this.removeBareFolders();
    this.persist();
    return folder;
  }

  renamePlaylistFolder(folderId: string, name: string) {
    this.playlistFolders = this.playlistFolders.map((f) => (f.id === folderId ? { ...f, name } : f));
    this.persist();
  }

  /// Without a picture the folder shows the covers of its playlists again.
  setPlaylistFolderCover(folderId: string, cover: string | undefined) {
    this.playlistFolders = this.playlistFolders.map((f) => (f.id === folderId ? { ...f, cover } : f));
    this.persist();
  }

  togglePlaylistFolder(folderId: string) {
    this.playlistFolders = this.playlistFolders.map((f) =>
      f.id === folderId ? { ...f, open: !f.open } : f
    );
    this.persist();
  }

  /// The playlists in it stay. Returns what brings the folder back.
  removePlaylistFolder(folderId: string): () => void {
    const folder = this.playlistFolders.find((f) => f.id === folderId);
    const inside = Object.keys(this.playlistFolderOf).filter(
      (id) => this.playlistFolderOf[id] === folderId
    );
    this.playlistFolders = this.playlistFolders.filter((f) => f.id !== folderId);
    this.playlistFolderOf = Object.fromEntries(
      Object.entries(this.playlistFolderOf).filter(([, id]) => id !== folderId)
    );
    this.persist();
    return () => {
      if (!folder) return;
      this.playlistFolders = [...this.playlistFolders, folder];
      const back = inside.filter((id) => !this.playlistFolderOf[id]);
      this.playlistFolderOf = {
        ...this.playlistFolderOf,
        ...Object.fromEntries(back.map((id) => [id, folderId])),
      };
      this.persist();
    };
  }

  /// Takes over what is new in Spotify's folders. What the user changed in Spox stays that way.
  adoptSpotifyFolders(found: SpotifyFolder[]) {
    const folders = [...this.playlistFolders];
    const folderOf = { ...this.playlistFolderOf };
    const seen = { ...this.spotifyFolders };
    for (const { id: spotifyId, name, playlistIds } of found) {
      const id = `folder:${spotifyId}`;
      const before = seen[id];
      if (!before) folders.push({ id, name, open: false });
      seen[id] = playlistIds;
      const known = folders.findIndex((f) => f.id === id);
      if (known >= 0) folders[known] = { ...folders[known], spotifyName: name };
      // Deleted in Spox.
      if (!folders.some((f) => f.id === id)) continue;
      for (const playlistId of playlistIds) {
        if (!before?.includes(playlistId)) folderOf[playlistId] ??= id;
      }
    }
    const there = new Set(found.map((f) => `folder:${f.id}`));
    this.playlistFolders = folders.map((f) =>
      f.spotifyName !== undefined && !there.has(f.id) ? { ...f, spotifyName: undefined } : f
    );
    this.playlistFolderOf = folderOf;
    this.spotifyFolders = seen;
    this.persist();
  }

  /// The id Spotify knows the folder by. A folder made in Spox gets one of the same form.
  spotifyIdOfFolder(folderId: string): string {
    return folderId.replace(/^folder:/, "").replaceAll("-", "").slice(0, 16);
  }

  /// Whether the folder in Spotify looks different from this one.
  folderDiffersInSpotify(folderId: string, playlistIds: string[]): boolean {
    const folder = this.playlistFolders.find((f) => f.id === folderId);
    const there = this.spotifyFolders[folderId] ?? [];
    return folder?.spotifyName !== folder?.name || there.join() !== playlistIds.join();
  }

  /// Notes that Spotify has the folder now, and takes over the id it has there.
  folderSavedToSpotify(folderId: string, playlistIds: string[]) {
    const id = `folder:${this.spotifyIdOfFolder(folderId)}`;
    const swap = (other: string) => (other === folderId ? id : other);
    this.playlistFolders = this.playlistFolders.map((f) =>
      f.id === folderId ? { ...f, id, spotifyName: f.name } : f
    );
    this.playlistFolderOf = Object.fromEntries(
      Object.entries(this.playlistFolderOf).map(([playlist, folder]) => [playlist, swap(folder)])
    );
    this.playlistOrder = this.playlistOrder.map(swap);
    this.spotifyFolders = { ...this.spotifyFolders, [id]: playlistIds };
    this.persist();
  }

  folderGoneFromSpotify(folderId: string) {
    this.playlistFolders = this.playlistFolders.map((f) =>
      f.id === folderId ? { ...f, spotifyName: undefined } : f
    );
    this.persist();
  }

  setCrossfadeSeconds(sec: number) {
    this.crossfadeSeconds = Math.max(0, Math.min(12, Math.round(sec)));
    this.persist();
  }
}

export const appState = new AppSettingsStore();
