import type { BlendInvitation } from "./blend";
import type { Jam } from "./together";
import { t } from "../i18n";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { IS_WINDOWS } from "../platform";

export type RepeatMode = "off" | "context" | "track";

export type ConnectionPhase =
  | "stopped"
  | "connecting"
  | "connected"
  | "reconnecting"
  | "waiting_network"
  | "not_premium"
  | "failed";

export interface LocalEngineStatus {
  running: boolean;
  connection?: ConnectionPhase;
  deviceName: string;
  isPlaying: boolean;
  shuffle: boolean;
  repeatMode: RepeatMode;
  volumePercent: number;
  bitrateKbps?: number;
  positionMs: number;
  currentTrackUri: string | null;
  currentTrack: TrackItem | null;
  lastError: string | null;
}

export interface PagedTracks {
  items: TrackItem[];
  total: number;
  offset: number;
  hasMore: boolean;
  /** Where the next page starts. Not the number of songs: episodes and local files are left out. */
  nextOffset: number;
}

export interface LocalPlayerPayload {
  eventType: string;
  status: LocalEngineStatus;
}

export interface LyricLine {
  timeMs: number;
  text: string;
  /** When each word is sung. Missing when only the line has a time. */
  words?: LyricWord[];
}

export interface LyricWord {
  timeMs: number;
  /** With the space behind it. */
  text: string;
}

export interface LyricsResult {
  found: boolean;
  instrumental: boolean;
  synced: LyricLine[];
  plain: string | null;
}

export interface CoverTint {
  r: number;
  g: number;
  b: number;
}

export interface PowerStatusPayload {
  onBattery: boolean;
}

export interface MediaKeyPayload {
  /** `play`, `next`, `volume_up`, … or, with a value behind a colon, `volume:40` and `open:<link>`. */
  action: string;
}

export interface EqConfig {
  enabled: boolean;
  preset: string;
  bands: number[];
}

export interface PodcastShow {
  id: string;
  uri: string;
  name: string;
  publisher: string;
  description: string;
  totalEpisodes: number;
  imageUrl: string | null;
}

export interface PodcastEpisode {
  id: string;
  uri: string;
  name: string;
  description: string;
  releaseDate: string;
  durationMs: number;
  imageUrl: string | null;
}

export interface QueueState {
  queue: TrackItem[];
  /** How many of them, from the first on, the user added. */
  queued: number;
  /** For each song the username of who added it, which Spotify knows in a Jam. */
  addedBy: (string | null)[];
}

export interface SystemHealth {
  appName: string;
  version: string;
  audioEngine: string;
  ecoTrayEnabled: boolean;
  onBattery: boolean;
}

export interface AuthStatus {
  authenticated: boolean;
  usingCustomClientId: boolean;
  customClientId: string | null;
  websdkClientId: string | null;
  redirectUri: string;
  expiresAt: number | null;
}

export interface SpotifyUser {
  id: string;
  displayName: string;
  email: string | null;
  product: string | null;
  avatarUrl: string | null;
}

export interface PlaylistSummary {
  id: string;
  uri: string;
  name: string;
  description: string;
  ownerName: string;
  trackCount: number;
  imageUrl: string | null;
  mosaicUrls?: string[];
  collaborative?: boolean;
}

export interface ArtistSummary {
  id: string;
  uri: string;
  name: string;
  imageUrl: string | null;
}

export interface AlbumSummary {
  id: string;
  uri: string;
  name: string;
  artists: string[];
  releaseDate: string;
  imageUrl: string | null;
}

export interface TrackItem {
  id: string;
  uri: string;
  name: string;
  artists: string[];
  artistUris?: string[];
  albumName: string;
  albumUri?: string | null;
  albumImageUrl: string | null;
  durationMs: number;
  explicit: boolean;
  addedBy?: string | null;
  addedById?: string | null;
  /** When it was added to the list, in Unix milliseconds. */
  addedAt?: number | null;
}

export interface NotificationItem {
  id: string;
  title: string;
  subtitle: string;
  kind: string;
  uri: string;
  imageUrl: string | null;
  releaseDate: string | null;
  /** The podcast an episode belongs to. */
  parentUri: string | null;
  isNew: boolean;
}

export interface ArtistDetail {
  id: string;
  uri: string;
  name: string;
  imageUrl: string | null;
  topTracks: TrackItem[];
  albums: AlbumSummary[];
  singles: AlbumSummary[];
  relatedArtists: ArtistSummary[];
}

export interface AlbumDetail {
  id: string;
  uri: string;
  name: string;
  artists: ArtistSummary[];
  releaseDate: string;
  label: string;
  imageUrl: string | null;
  tracks: TrackItem[];
}

export interface SearchResults {
  tracks: TrackItem[];
  playlists: PlaylistSummary[];
  artists: ArtistSummary[];
  albums: AlbumSummary[];
  profiles?: ProfilePerson[];
}

export interface SpotifyDevice {
  id: string | null;
  name: string;
  deviceType: string;
  isActive: boolean;
  volumePercent: number | null;
}

export interface PlaybackState {
  isPlaying: boolean;
  progressMs: number;
  device: SpotifyDevice | null;
  track: TrackItem | null;
}

export interface CacheStats {
  dbPath: string;
  cachedEntries: number;
  dbSizeBytes: number;
  coverCount: number;
  coverSizeBytes: number;
}

export interface GlobalShortcutsConfig {
  enabled: boolean;
  playPause: string;
  nextTrack: string;
  prevTrack: string;
  miniPlayer: string;
  volumeUp: string;
  volumeDown: string;
  mute: string;
  like: string;
  showWindow: string;
}

/** `taken` are the keys that do not work, because another program holds them. */
export type GlobalShortcutsState = GlobalShortcutsConfig & { taken: string[] };

/** The same as in `shortcuts.rs`. An empty one is not set. */
export const DEFAULT_GLOBAL_SHORTCUTS: GlobalShortcutsConfig = {
  enabled: false,
  playPause: "Ctrl+Alt+P",
  nextTrack: "Ctrl+Alt+Right",
  prevTrack: "Ctrl+Alt+Left",
  miniPlayer: "Ctrl+Alt+O",
  volumeUp: "",
  volumeDown: "",
  mute: "",
  like: "",
  showWindow: "",
};

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

/**
 * Routes Spotify cover images through Spox's 250 MB Rust LRU disk cache (`spox-cover://`).
 */
// Spotify keeps every album cover and artist photo in three sizes that differ in this prefix only.
const COVER_SIZES: { full: string; smaller: [number, string][] }[] = [
  { full: "ab67616d0000b273", smaller: [[64, "ab67616d00004851"], [300, "ab67616d00001e02"]] },
  { full: "ab6761610000e5eb", smaller: [[160, "ab6761610000f178"], [320, "ab67616100005174"]] },
];

/** The smallest cover that still looks sharp in a box of `cssPx` pixels. */
function coverForSize(rawUrl: string, cssPx: number): string {
  const wanted = cssPx * (globalThis.devicePixelRatio || 1);
  for (const { full, smaller } of COVER_SIZES) {
    if (!rawUrl.includes(`/image/${full}`)) continue;
    const fit = smaller.find(([size]) => size >= wanted);
    return fit ? rawUrl.replace(full, fit[1]) : rawUrl;
  }
  return rawUrl;
}

/** `cssPx` is the size the picture is shown at. Without it the picture comes in full size. */
export function cachedCoverUrl(rawUrl: string | null | undefined, cssPx?: number): string | null {
  if (!rawUrl) return null;
  if (cssPx) rawUrl = coverForSize(rawUrl, cssPx);
  if (!isTauriRuntime() || !rawUrl.startsWith("https://")) return rawUrl;
  try {
    const encoded = btoa(rawUrl).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/g, "");
    return IS_WINDOWS
      ? `http://spox-cover.localhost/${encoded}`
      : `spox-cover://localhost/${encoded}`;
  } catch {
    return rawUrl;
  }
}

export async function getSystemHealth(): Promise<SystemHealth> {
  if (!isTauriRuntime()) {
    return {
      appName: "Spox",
      version: "0.1.0-dev",
      audioEngine: "Spotify Connect + librespot (preview)",
      ecoTrayEnabled: true,
      onBattery: false,
    };
  }
  return invoke<SystemHealth>("get_system_health");
}

export async function getAuthStatus(): Promise<AuthStatus> {
  if (!isTauriRuntime()) {
    return {
      authenticated: false,
      usingCustomClientId: false,
      customClientId: null,
      websdkClientId: null,
      redirectUri: "http://127.0.0.1:8898/login",
      expiresAt: null,
    };
  }
  return invoke<AuthStatus>("get_auth_status");
}

export async function saveSpotifyClientId(clientId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("save_spotify_client_id", { clientId });
}

export async function loginSpotify(clientId?: string): Promise<SpotifyUser> {
  if (!isTauriRuntime()) {
    throw new Error(t("Spotify OAuth girişi için Spox masaüstü uygulamasını (`pnpm tauri dev`) çalıştırın."));
  }
  return invoke<SpotifyUser>("login_spotify", { clientId: clientId ?? null });
}

export async function logoutSpotify(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("logout_spotify");
}

export async function getCurrentUser(forceRefresh = false): Promise<SpotifyUser> {
  if (!isTauriRuntime()) {
    return { id: "preview", displayName: t("Spox Önizleme"), email: null, product: null, avatarUrl: null };
  }
  return invoke<SpotifyUser>("get_current_user", { forceRefresh });
}

export async function getUserPlaylists(
  limit = 30,
  offset = 0,
  forceRefresh = false
): Promise<PlaylistSummary[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PlaylistSummary[]>("get_user_playlists", { limit, offset, forceRefresh });
}

/** A playlist folder made in one of Spotify's own apps. */
export interface SpotifyFolder {
  id: string;
  name: string;
  playlistIds: string[];
}

export async function getPlaylistFolders(): Promise<SpotifyFolder[]> {
  if (!isTauriRuntime()) return [];
  return invoke<SpotifyFolder[]>("get_playlist_folders");
}

/** Makes the folder in Spotify, or makes it look like this again. */
export async function saveFolderToSpotify(id: string, name: string, playlistIds: string[]): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("save_folder_to_spotify", { id, name, playlistIds });
}

/** The playlists of the folder stay in the library. */
export async function removeFolderFromSpotify(id: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("remove_folder_from_spotify", { id });
}

export async function getLikedTrackIds(): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  return invoke<string[]>("get_liked_track_ids");
}

export interface LikedTags {
  filters: { title: string; tag: string }[];
  /** The genres and moods of each song, by its id. */
  songs: Record<string, string[]>;
}

export async function getLikedTags(): Promise<LikedTags> {
  if (!isTauriRuntime()) return { filters: [], songs: {} };
  return invoke<LikedTags>("get_liked_tags");
}

export async function getLikedTracks(
  limit = 100,
  offset = 0,
  forceRefresh = false
): Promise<PagedTracks> {
  if (!isTauriRuntime()) return { items: [], total: 0, offset: 0, hasMore: false, nextOffset: 0 };
  return invoke<PagedTracks>("get_liked_tracks", { limit, offset, forceRefresh });
}

export async function getPlaylistTracks(
  playlistId: string,
  limit = 100,
  offset = 0,
  forceRefresh = false
): Promise<PagedTracks> {
  if (!isTauriRuntime()) return { items: [], total: 0, offset: 0, hasMore: false, nextOffset: 0 };
  return invoke<PagedTracks>("get_playlist_tracks", { playlistId, limit, offset, forceRefresh });
}

export async function searchSpotify(query: string, limit = 20): Promise<SearchResults> {
  if (!isTauriRuntime()) return { tracks: [], playlists: [], artists: [], albums: [] };
  return invoke<SearchResults>("search_spotify", { query, limit });
}

export async function getDevices(): Promise<SpotifyDevice[]> {
  if (!isTauriRuntime()) return [];
  return invoke<SpotifyDevice[]>("get_devices");
}

export async function getPlaybackState(): Promise<PlaybackState | null> {
  if (!isTauriRuntime()) return null;
  return invoke<PlaybackState | null>("get_playback_state");
}

/** What is drawn on the desktop of a screen now, softened. Nothing when it is still the `known` one. */
export async function getWallpaper(
  known: string | null,
  screen: { x: number; y: number; width: number; height: number } | null
): Promise<{ key: string; url: string } | null> {
  if (!isTauriRuntime()) throw new Error("no desktop");
  return invoke("get_wallpaper", { known, screen });
}

export async function playSpotify(options?: {
  contextUri?: string;
  trackUri?: string;
  deviceId?: string;
  shuffle?: boolean;
  positionMs?: number;
  /** The song shown while resuming. It starts here when Spotify has no active device any more. */
  onScreen?: { trackUri: string; contextUri: string | null; positionMs: number };
  /** Played around `trackUri` in this order, instead of a list of Spotify. */
  songs?: string[];
  /** The list `songs` are from. */
  songsFrom?: string;
}): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("play_spotify", {
    positionMs: options?.positionMs ? Math.round(options.positionMs) : null,
    contextUri: options?.contextUri ?? null,
    trackUri: options?.trackUri ?? null,
    deviceId: options?.deviceId ?? null,
    shuffle: options?.shuffle ?? null,
    onScreen: options?.onScreen ?? null,
    songs: options?.songs ?? null,
    songsFrom: options?.songsFrom ?? null,
  });
}

/** Reconnects right away instead of waiting for the next scheduled attempt. */
export async function retryConnection(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("retry_connection");
}

export async function pauseSpotify(deviceId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("pause_spotify", { deviceId: deviceId ?? null });
}

export async function nextTrack(deviceId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("next_track", { deviceId: deviceId ?? null });
}

export async function previousTrack(deviceId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("previous_track", { deviceId: deviceId ?? null });
}

export async function setVolume(volumePercent: number, deviceId?: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_volume", { volumePercent, deviceId: deviceId ?? null });
}

/** How long songs fade out in Spox's own engine. It fades by itself, also in the tray. */
export async function getPrivateSession(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke("get_private_session");
}

export async function setPrivateSession(on: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_private_session", { on });
}

export async function setFadeSeconds(seconds: number): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_fade_seconds", { seconds });
}

export async function transferPlayback(deviceId: string, play = true): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("transfer_playback", { deviceId, play });
}

export async function getSdkOauthToken(): Promise<string> {
  if (!isTauriRuntime()) throw new Error(t("Masaüstü uygulaması gerekli"));
  return invoke<string>("get_sdk_oauth_token");
}

export async function playOnDevice(params: {
  deviceId: string;
  contextUri?: string;
  uris?: string[];
  offsetUri?: string;
  positionMs?: number;
  /** The list `uris` are from, when they play in the order the user sorted them. */
  songsFrom?: string;
}): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("play_on_device", {
    songsFrom: params.songsFrom ?? null,
    positionMs: params.positionMs ? Math.round(params.positionMs) : null,
    deviceId: params.deviceId,
    contextUri: params.contextUri ?? null,
    uris: params.uris ?? null,
    offsetUri: params.offsetUri ?? null,
  });
}

export async function getCacheStats(): Promise<CacheStats> {
  if (!isTauriRuntime()) {
    return {
      dbPath: t("(tarayıcı önizleme)"),
      cachedEntries: 0,
      dbSizeBytes: 0,
      coverCount: 0,
      coverSizeBytes: 0,
    };
  }
  return invoke<CacheStats>("get_cache_stats");
}

export async function clearCache(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("clear_cache");
}

export async function getLocalEngineStatus(): Promise<LocalEngineStatus> {
  if (!isTauriRuntime()) {
    return {
      running: false,
      deviceName: "Spox",
      isPlaying: false,
      shuffle: false,
      repeatMode: "off",
      volumePercent: 70,
      positionMs: 0,
      currentTrackUri: null,
      currentTrack: null,
      lastError: null,
    };
  }
  return invoke<LocalEngineStatus>("get_local_engine_status");
}

export async function startLocalEngine(): Promise<LocalEngineStatus> {
  if (!isTauriRuntime()) {
    throw new Error(t("Yerel librespot ses motoru masaüstü uygulamasında çalışır."));
  }
  return invoke<LocalEngineStatus>("start_local_engine");
}

export async function stopLocalEngine(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("stop_local_engine");
}

export async function activateLocalEngine(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("activate_local_engine");
}

export async function seekLocal(positionMs: number): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("seek_local", { positionMs: Math.max(0, Math.round(positionMs)) });
}

export async function listenLocalPlayerEvents(
  handler: (payload: LocalPlayerPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<LocalPlayerPayload>("spox://local-player", (event) => {
    handler(event.payload);
  });
}

export async function getLyrics(params: {
  trackId?: string;
  trackName: string;
  artistName: string;
  albumName: string;
  durationMs: number;
}): Promise<LyricsResult> {
  if (!isTauriRuntime()) {
    return { found: false, instrumental: false, synced: [], plain: null };
  }
  return invoke<LyricsResult>("get_lyrics", params);
}

export async function extractCoverTint(imageUrl: string): Promise<CoverTint | null> {
  if (!isTauriRuntime()) return null;
  try {
    return await invoke<CoverTint>("extract_cover_tint", { imageUrl });
  } catch {
    return null;
  }
}

export async function setEcoTrayEnabled(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_eco_tray_enabled", { enabled });
}

export async function trimMemory(): Promise<number> {
  if (!isTauriRuntime()) return 0;
  try {
    return await invoke<number>("trim_memory");
  } catch {
    return 0;
  }
}

async function setLowMemory(low: boolean): Promise<void> {
  if (isTauriRuntime()) await invoke("set_low_memory", { low }).catch(() => {});
}

let lowMemoryTimer: ReturnType<typeof setTimeout> | undefined;

/// Makes the browser behind the page give memory back. `hold` keeps it that way until
/// `endLowMemory`, for a window nobody looks at.
export function freeBrowserMemory(hold = document.hidden) {
  clearTimeout(lowMemoryTimer);
  void setLowMemory(true);
  if (!hold) lowMemoryTimer = setTimeout(endLowMemory, 4_000);
}

/** Frees the pages the user has left. The browser would keep them for minutes (about 20 MB).
 *  `gc` exists because Spox starts WebView2 with `--expose-gc`; elsewhere this does nothing. */
export function collectGarbage() {
  const { gc } = globalThis as { gc?: (options: object) => unknown };
  void gc?.({ type: "major", execution: "async" });
}

export function endLowMemory() {
  clearTimeout(lowMemoryTimer);
  void setLowMemory(false);
}

export async function readCopiedClientId(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string | null>("read_copied_client_id").catch(() => null);
}

export async function getAutostartEnabled(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  try {
    return await invoke<boolean>("get_autostart_enabled");
  } catch {
    return false;
  }
}

export async function setAutostartEnabled(enabled: boolean): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("set_autostart_enabled", { enabled });
}

export async function setWebSdkState(loaded: boolean, playing: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke("set_web_sdk_state", { loaded, playing });
  } catch {
    // ignore
  }
}

export async function listAudioOutputDevices(): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  try {
    return await invoke<string[]>("list_audio_output_devices");
  } catch {
    return [];
  }
}

export async function getAudioOutputDevice(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  try {
    return await invoke<string | null>("get_audio_output_device");
  } catch {
    return null;
  }
}

export async function setAudioOutputDevice(device: string | null): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string | null>("set_audio_output_device", { device });
}

export interface LocalMusicFile {
  id: string;
  path: string;
  title: string;
  artist: string;
  ext: string;
  sizeBytes: number;
  url: string;
}

export async function getLocalMusicFolders(): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  try {
    return await invoke<string[]>("get_local_music_folders");
  } catch {
    return [];
  }
}

export async function setLocalMusicFolders(folders: string[]): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  return invoke<string[]>("set_local_music_folders", { folders });
}

export async function scanLocalMusicFiles(): Promise<LocalMusicFile[]> {
  if (!isTauriRuntime()) return [];
  try {
    return await invoke<LocalMusicFile[]>("scan_local_music_files");
  } catch {
    return [];
  }
}

export async function toggleMiniPlayer(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("toggle_mini_player");
}

export async function openMainWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("open_main_window");
}

export async function syncOsMedia(params: {
  title: string | null;
  artist: string | null;
  album: string | null;
  coverUrl: string | null;
  positionMs?: number | null;
  durationMs: number | null;
  isPlaying: boolean;
}): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke("sync_os_media", params);
  } catch {
    // non-fatal on unsupported environments
  }
}

export async function listenPowerChanges(
  handler: (payload: PowerStatusPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<PowerStatusPayload>("spox://power-changed", (e) => handler(e.payload));
}

export async function listenMediaKeys(
  handler: (payload: MediaKeyPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<MediaKeyPayload>("spox://media-key", (e) => handler(e.payload));
}

export async function getEqConfig(): Promise<EqConfig> {
  if (!isTauriRuntime()) {
    return { enabled: false, preset: "flat", bands: Array(10).fill(0) };
  }
  return invoke<EqConfig>("get_eq_config");
}

export async function setEqConfig(config: EqConfig): Promise<EqConfig> {
  if (!isTauriRuntime()) return config;
  return invoke<EqConfig>("set_eq_config", { config });
}

export async function getSavedShows(
  limit = 30,
  offset = 0,
  forceRefresh = false
): Promise<PodcastShow[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PodcastShow[]>("get_saved_shows", { limit, offset, forceRefresh });
}

export async function getShowEpisodes(
  showId: string,
  limit = 30,
  offset = 0,
  forceRefresh = false
): Promise<PodcastEpisode[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PodcastEpisode[]>("get_show_episodes", { showId, limit, offset, forceRefresh });
}

/** `playing` is the song on screen. Spotify may need a moment to know it. */
export async function getQueue(playing: string | null): Promise<QueueState> {
  if (!isTauriRuntime()) return { queue: [], queued: 0, addedBy: [] };
  return invoke<QueueState>("get_queue", { playing });
}

export async function getArtistDetail(
  artistId: string,
  forceRefresh = false
): Promise<ArtistDetail> {
  if (!isTauriRuntime()) {
    throw new Error(t("Sanatçı detayı masaüstü uygulamasında kullanılabilir."));
  }
  return invoke<ArtistDetail>("get_artist_detail", { artistId, forceRefresh });
}

/** "This Is …" and the other playlists on the page of the artist. */
export async function getArtistPlaylists(artistId: string): Promise<PlaylistSummary[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PlaylistSummary[]>("get_artist_playlists", { artistId });
}

/** The liked songs the artist sings in, last liked first. */
export async function getLikedTracksOfArtist(artistId: string): Promise<TrackItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<TrackItem[]>("get_liked_tracks_of_artist", { artistId });
}

export async function getAlbumDetail(albumId: string, forceRefresh = false): Promise<AlbumDetail> {
  if (!isTauriRuntime()) {
    throw new Error(t("Albüm detayı masaüstü uygulamasında kullanılabilir."));
  }
  return invoke<AlbumDetail>("get_album_detail", { albumId, forceRefresh });
}

/** Whether `spox` works as a command in the terminal. */
export async function isTerminalCommandSet(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke("is_terminal_command_set");
}

export async function setTerminalCommand(enabled: boolean): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke("set_terminal_command", { enabled });
}

export async function getGlobalShortcuts(): Promise<GlobalShortcutsState> {
  if (!isTauriRuntime()) return { ...DEFAULT_GLOBAL_SHORTCUTS, taken: [] };
  return invoke<GlobalShortcutsState>("get_global_shortcuts");
}

export async function setGlobalShortcuts(
  config: GlobalShortcutsConfig
): Promise<GlobalShortcutsState> {
  if (!isTauriRuntime()) return { ...config, taken: [] };
  return invoke<GlobalShortcutsState>("set_global_shortcuts", { config });
}

/** The card as OBS shows it now. */
export interface ObsBox {
  width: number;
  height: number;
  /** How much of the wanted size the box leaves the card, in percent. */
  fit: number;
  /** A page from before the update, which tells nothing about its box. */
  outdated: boolean;
}

export interface ObsOverlayStatus {
  enabled: boolean;
  running: boolean;
  port: number;
  baseUrl: string;
  /** How the card looks, as a query string. */
  options: string;
  shownIn: ObsBox | null;
}

export async function getObsOverlayStatus(): Promise<ObsOverlayStatus> {
  if (!isTauriRuntime()) {
    return { enabled: false, running: false, port: 17492, baseUrl: "http://127.0.0.1:17492", options: "", shownIn: null };
  }
  return invoke<ObsOverlayStatus>("get_obs_overlay_status");
}

export async function setObsOverlayEnabled(enabled: boolean): Promise<ObsOverlayStatus> {
  if (!isTauriRuntime()) {
    return { enabled, running: false, port: 17492, baseUrl: "http://127.0.0.1:17492", options: "", shownIn: null };
  }
  return invoke<ObsOverlayStatus>("set_obs_overlay_enabled", { enabled });
}

export interface ObsLinkResult {
  /** "off" is an OBS that takes no connections, "password" one that refused the saved password. */
  state: "added" | "adjusted" | "closed" | "off" | "password" | "failed";
  scene: string;
  /** Further cards of Spox in the scene that were hidden. */
  hidden: number;
  detail: string;
}

export async function putCardIntoObs(): Promise<ObsLinkResult> {
  return invoke<ObsLinkResult>("put_card_into_obs");
}

export async function setObsWidgetOptions(options: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("set_obs_widget_options", { options });
}

export interface SoloistStatus {
  supported: boolean;
  installed: boolean;
  keySaved: boolean;
  running: boolean;
  loggedIn: boolean;
  deviceId: string | null;
  expiresInDays: number | null;
  error: string | null;
}

export interface SoloistEntity {
  uri: string;
  entity_type: string;
  decorations: {
    identity?: { name: string };
    visual_identity?: { cover?: { url: string; size: string }[] };
    parent?: { entity: SoloistEntity };
    creators?: { entity: SoloistEntity }[];
    playback?: { duration_ms?: number; content_ratings?: string[] };
  };
}

export interface SoloistPosition {
  position_ms: number;
  timestamp_ms: number;
  speed: number;
}

/** What Soloist reports. Which fields are there depends on `type`. "stopped" comes from Spox. */
export interface SoloistMessage {
  type: string;
  error?: string;
  /** Of a `download` message. */
  percent?: number;
  message?: string;
  logged_in?: boolean;
  is_active?: boolean;
  status?: "idle" | "playing" | "paused" | "buffering";
  item?: SoloistEntity;
  position?: SoloistPosition;
  volume?: number;
  options?: { shuffle: boolean; repeat: RepeatMode };
  upcoming?: { item: SoloistEntity }[];
  audio_quality?: {
    tier: "low" | "normal" | "high" | "very_high" | "lossless" | "unknown";
    source_bit_depth: number | null;
  };
}

export type SoloistQuality = "auto" | "normal" | "high" | "very_high" | "lossless";
export type SoloistLoudness = "auto" | "off" | "quiet" | "normal" | "loud";

export interface SoloistSettings {
  quality: SoloistQuality;
  loudness: SoloistLoudness;
  exclusive: boolean;
}

export async function getSoloistSettings(): Promise<SoloistSettings> {
  if (!isTauriRuntime()) return { quality: "auto", loudness: "auto", exclusive: false };
  return invoke("get_soloist_settings");
}

/** They count from the next start. Resolves to why Spotify did not take the quality, if so. */
export async function setSoloistSettings(settings: SoloistSettings): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke("set_soloist_settings", { settings });
}

const NO_SOLOIST: SoloistStatus = {
  supported: false,
  installed: false,
  keySaved: false,
  running: false,
  loggedIn: false,
  deviceId: null,
  expiresInDays: null,
  error: null,
};

/** The song that played last, also when it played without the page. */
export interface LastSong {
  track: TrackItem;
  contextUri: string | null;
  progressMs: number;
  savedAt: number;
  /** Whether Spox was closed in the middle of it. Only Rust knows. */
  playing?: boolean;
}

export async function getLastSong(): Promise<LastSong | null> {
  if (!isTauriRuntime()) return null;
  return invoke("get_last_song");
}

export async function getSoloistStatus(): Promise<SoloistStatus> {
  if (!isTauriRuntime()) return NO_SOLOIST;
  return invoke("get_soloist_status");
}

/** Installs a Soloist archive from the download folder, if there is a new one. */
export async function installSoloist(): Promise<SoloistStatus> {
  if (!isTauriRuntime()) return NO_SOLOIST;
  return invoke("install_soloist");
}

/** Gets the current Soloist from Spotify and installs it. Progress comes as `download` messages. */
export async function downloadSoloist(): Promise<SoloistStatus> {
  if (!isTauriRuntime()) return NO_SOLOIST;
  return invoke("download_soloist");
}

export async function saveSoloistKey(key: string): Promise<SoloistStatus> {
  if (!isTauriRuntime()) return NO_SOLOIST;
  return invoke("save_soloist_key", { key });
}

let soloistStopped: Promise<void> = Promise.resolve();

export async function startSoloist(volume: number): Promise<SoloistStatus> {
  if (!isTauriRuntime()) return NO_SOLOIST;
  // Calls run side by side in Rust, so a stop could otherwise end the new one.
  await soloistStopped;
  return invoke("start_soloist", { volume: Math.round(volume) });
}

export function stopSoloist(): Promise<void> {
  if (isTauriRuntime()) soloistStopped = invoke<void>("stop_soloist").catch(() => {});
  return soloistStopped;
}

export async function removeSoloist(): Promise<SoloistStatus> {
  if (!isTauriRuntime()) return NO_SOLOIST;
  return invoke("remove_soloist");
}

export async function sendToSoloist(
  command: string,
  fields: Record<string, unknown> = {}
): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("soloist_command", { command, fields });
}

export async function listenSoloist(
  handler: (message: SoloistMessage) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<SoloistMessage>("spox://soloist", (event) => handler(event.payload));
}

export async function setShuffle(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_shuffle", { enabled });
}

export async function setRepeat(mode: RepeatMode): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_repeat", { mode });
}

/** `first` puts the songs right after the one that plays. */
export async function addToQueue(trackUris: string[], first = false): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("add_to_queue", { trackUris, first });
}

export async function moveQueueTrack(
  trackUri: string,
  fromIndex: number,
  toIndex: number
): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("move_queue_track", { trackUri, fromIndex, toIndex });
}

/** Plays a song of the queue. The songs after it stay as they are. */
export async function jumpInQueue(trackUri: string, index: number): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("jump_in_queue", { trackUri, index });
}

export async function removeQueueTrack(trackUri: string, index: number): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("remove_queue_track", { trackUri, index });
}

export async function clearQueue(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("clear_queue");
}

export async function setTracksLiked(trackIds: string[], liked: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_tracks_liked", { trackIds, liked });
}

/** A song and the row it is shown at, or the place it should get. */
export interface SongAt {
  uri: string;
  at: number;
}

/** Returns the songs that were added. Without `allowRepeat` those already in the list are left out. */
export async function addTracksToPlaylist(
  playlistId: string,
  trackUris: string[],
  allowRepeat = false
): Promise<string[]> {
  if (!isTauriRuntime()) return trackUris;
  return invoke<string[]>("add_tracks_to_playlist", { playlistId, trackUris, allowRepeat });
}

/** Returns the places the songs had in the whole list, from the top down. */
export async function removeTracksFromPlaylist(playlistId: string, songs: SongAt[]): Promise<number[]> {
  if (!isTauriRuntime()) return songs.map((song) => song.at);
  return invoke<number[]>("remove_tracks_from_playlist", { playlistId, songs });
}

export async function putBackPlaylistTracks(playlistId: string, songs: SongAt[]): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("put_back_playlist_tracks", { playlistId, songs });
}

export async function createPlaylist(
  name: string,
  description = "",
  isPublic = false
): Promise<PlaylistSummary> {
  if (!isTauriRuntime()) {
    throw new Error(t("Çalma listesi oluşturma masaüstü uygulamasında kullanılabilir."));
  }
  return invoke<PlaylistSummary>("create_playlist", { name, description, isPublic });
}

export async function updatePlaylistDetails(
  playlistId: string,
  name: string,
  description = "",
  isPublic?: boolean
): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("update_playlist_details", { playlistId, name, description, isPublic });
}

export async function uploadPlaylistCover(
  playlistId: string,
  imageBase64: string
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string | null>("upload_playlist_cover", { playlistId, imageBase64 });
}

export async function removePlaylistCover(playlistId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("remove_playlist_cover", { playlistId });
}

/** Puts a picture (JPEG data URL) on the signed-in account's own profile. */
export async function setProfilePhoto(imageBase64: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_profile_photo", { imageBase64 });
}

export async function removeProfilePhoto(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("remove_profile_photo");
}

/** Opens the settings page of the installed Spotify app. */
export async function openSpotifySettings(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("open_spotify_settings");
}

/** What a link shared from Spotify points to. */
export interface LinkTarget {
  kind: "track" | "album" | "artist" | "playlist" | "user" | "show" | "episode" | "blend" | "jam";
  id: string;
  uri: string;
  name: string;
  subtitle: string;
  imageUrl: string | null;
  playlist: PlaylistSummary | null;
  track: TrackItem | null;
  show: PodcastShow | null;
  blend: BlendInvitation | null;
  jam: Jam | null;
}

export async function resolveSpotifyLink(link: string): Promise<LinkTarget> {
  if (!isTauriRuntime()) throw new Error(t("Bağlantılar yalnızca masaüstü uygulamasında açılır."));
  return invoke<LinkTarget>("resolve_spotify_link", { link });
}

export async function searchProfiles(query: string): Promise<ProfilePerson[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ProfilePerson[]>("search_profiles", { query });
}

export async function setPlaylistCollaborative(
  playlistId: string,
  collaborative: boolean
): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_playlist_collaborative", { playlistId, collaborative });
}

/** Moves the songs next to `target`: behind it when they go down, else before it. */
export async function movePlaylistTracks(
  playlistId: string,
  songs: SongAt[],
  target: SongAt,
  down: boolean
): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("move_playlist_tracks", { playlistId, songs, target, down });
}

/** Stops the music after some minutes, also when the window is closed. 0 turns it off. Returns
 *  when it ends, in Unix milliseconds. */
export async function setSleepTimer(minutes: number): Promise<number | null> {
  if (!isTauriRuntime()) return null;
  return invoke<number | null>("set_sleep_timer", { minutes });
}

/** Stops the music at the end of this song. Spox's own engine knows when that is. For another player
 *  `leftMs` says how long the song still takes. */
export async function sleepAfterSong(leftMs: number | null): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("sleep_after_song", { leftMs: leftMs === null ? null : Math.max(0, Math.round(leftMs)) });
}

export async function getSleepTimer(): Promise<number | null> {
  if (!isTauriRuntime()) return null;
  return invoke<number | null>("get_sleep_timer");
}

export async function listenSleepTimer(onEnd: () => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen("spox://sleep-timer", onEnd);
}

export async function setShowFollowed(showId: string, followed: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_show_followed", { showId, followed });
}

export async function getNotifications(forceRefresh = false): Promise<NotificationItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<NotificationItem[]>("get_notifications", { forceRefresh });
}

export interface WatchedList {
  id: string;
  name: string;
  /** Only the owner hears who saved a list. */
  owned: boolean;
}

export interface PersonNews {
  id: string;
  kind: "added" | "saved" | "followed";
  /** Missing when Spotify only tells how many people saved a list. */
  username: string | null;
  name: string | null;
  imageUrl: string | null;
  playlistId: string | null;
  playlistName: string | null;
  /** Songs added, or people who saved. */
  count: number;
  atMs: number;
}

export async function getPeopleNews(lists: WatchedList[]): Promise<PersonNews[]> {
  if (!isTauriRuntime()) return [];
  return invoke<PersonNews[]>("get_people_news", { lists });
}

/** The owner first, then everyone who can add or has added songs. */
export async function getPlaylistPeople(playlistId: string): Promise<ProfilePerson[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ProfilePerson[]>("get_playlist_people", { playlistId });
}

export async function getDiagnosticLogs(): Promise<string[]> {
  if (!isTauriRuntime()) return [];
  return invoke<string[]>("get_diagnostic_logs");
}

export async function clearDiagnosticLogs(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("clear_diagnostic_logs");
}

export async function openExternalUrl(url: string): Promise<void> {
  if (!isTauriRuntime()) {
    window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  return invoke("open_external_url", { url });
}

export interface UpdateInfo {
  version: string;
  currentVersion: string;
  notes: string | null;
}

export async function checkForUpdate(): Promise<UpdateInfo | null> {
  if (!isTauriRuntime()) return null;
  return invoke<UpdateInfo | null>("check_for_update");
}

export async function installUpdate(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return invoke<boolean>("install_update");
}

export interface AudioLevels {
  bass: number;
  mid: number;
  treble: number;
  energy: number;
}

export async function setVisualizerActive(active: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("set_visualizer_active", { active }).catch(() => {});
}

export async function getAudioLevels(): Promise<AudioLevels> {
  if (!isTauriRuntime()) return { bass: 0, mid: 0, treble: 0, energy: 0 };
  try {
    return await invoke<AudioLevels>("get_audio_levels");
  } catch {
    return { bass: 0, mid: 0, treble: 0, energy: 0 };
  }
}

/** `grows`: larger than that in a window larger than a 1080p screen. */
export async function setUiZoom(scale: number, grows: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke("set_ui_zoom", { scale, grows }).catch(() => {});
}

export interface HistoryEntry {
  track: TrackItem;
  playedAt: number;
}

export interface DailyActivity {
  /** Year-month-day. */
  date: string;
  count: number;
  minutes: number;
}

export interface TopArtist {
  name: string;
  uri: string | null;
  imageUrl: string | null;
  plays: number;
  minutes: number;
}

export interface TopTrack {
  track: TrackItem;
  plays: number;
}

export interface ListeningActivity {
  totalPlays: number;
  totalMinutes: number;
  artists: number;
  topArtists: TopArtist[];
  topTracks: TopTrack[];
  daily: DailyActivity[];
  items: HistoryEntry[];
}

export async function getAudioQuality(): Promise<number> {
  if (!isTauriRuntime()) return 320;
  try {
    return await invoke<number>("get_audio_quality");
  } catch {
    return 320;
  }
}

export async function setAudioQuality(kbps: number): Promise<number> {
  if (!isTauriRuntime()) return kbps;
  return invoke<number>("set_audio_quality", { kbps });
}

/** Streams in a lower quality for Eco without changing the user's setting. */
export async function setEcoQuality(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_eco_quality", { enabled });
}

export async function getTopArtistsMonth(limit = 14): Promise<ArtistSummary[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ArtistSummary[]>("get_top_artists_month", { limit });
}

export async function getListeningActivity(days = 7): Promise<ListeningActivity> {
  if (!isTauriRuntime()) {
    return {
      totalPlays: 0,
      totalMinutes: 0,
      artists: 0,
      topArtists: [],
      topTracks: [],
      daily: [],
      items: [],
    };
  }
  return invoke<ListeningActivity>("get_listening_activity", { days });
}

export async function clearListeningHistory(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("clear_listening_history");
}

/** Tells the listening history what the compatible player does. The other players report by themselves. */
export async function reportWebPlayer(
  track: TrackItem,
  playing: boolean,
  positionMs: number
): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("report_web_player", {
    track,
    playing,
    positionMs: Math.max(0, Math.round(positionMs)),
  });
}

export interface ResourceUsage {
  coreRamMb: number;
  uiRamMb: number;
  totalRamMb: number;
  processCount: number;
  onBattery: boolean;
  powerLabel: string;
}

export interface FriendActivityItem {
  timestampMs: number;
  isPlaying: boolean;
  userName: string;
  userUri: string;
  userImageUrl: string | null;
  trackName: string;
  trackUri: string;
  trackImageUrl: string | null;
  artistName: string;
  artistUri: string | null;
  albumName: string;
  albumUri: string | null;
  contextName: string | null;
  contextUri: string | null;
}

export async function getResourceUsage(): Promise<ResourceUsage> {
  if (!isTauriRuntime()) {
    return {
      coreRamMb: 15,
      uiRamMb: 125,
      totalRamMb: 140,
      processCount: 6,
      onBattery: false,
      powerLabel: t("Çok Düşük Tüketim"),
    };
  }
  return invoke<ResourceUsage>("get_resource_usage");
}

export async function getTopTracksMonth(limit = 10): Promise<TrackItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<TrackItem[]>("get_top_tracks_month", { limit });
}

export async function getFollowedArtists(limit = 20): Promise<ArtistSummary[]> {
  if (!isTauriRuntime()) return [];
  return invoke<ArtistSummary[]>("get_followed_artists", { limit });
}

export async function getFriendActivity(): Promise<FriendActivityItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<FriendActivityItem[]>("get_friend_activity");
}

export interface ProfilePerson {
  uri: string;
  name: string;
  imageUrl: string | null;
  isArtist: boolean;
}

export interface UserProfileView {
  name: string;
  imageUrl: string | null;
  followersCount: number;
  followingCount: number;
  publicPlaylists: PlaylistSummary[];
  followers: ProfilePerson[];
  following: ProfilePerson[];
}

export async function getUserProfileView(
  forceRefresh = false,
  userId?: string
): Promise<UserProfileView | null> {
  if (!isTauriRuntime()) return null;
  return invoke<UserProfileView>("get_user_profile_view", {
    forceRefresh,
    userId: userId ?? null,
  });
}

export async function loginWebsdkClient(clientId: string): Promise<AuthStatus> {
  return invoke<AuthStatus>("login_websdk_client", { clientId });
}

export async function clearWebsdkClient(): Promise<AuthStatus> {
  return invoke<AuthStatus>("clear_websdk_client");
}

export async function setArtistFollowed(artistId: string, followed: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_artist_followed", { artistId, followed });
}

export async function setUserFollowed(userId: string, followed: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_user_followed", { userId, followed });
}

export async function setAlbumSaved(albumId: string, saved: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_album_saved", { albumId, saved });
}

export async function getSavedAlbums(
  limit = 40,
  offset = 0,
  forceRefresh = false
): Promise<AlbumSummary[]> {
  if (!isTauriRuntime()) return [];
  return invoke<AlbumSummary[]>("get_saved_albums", { limit, offset, forceRefresh });
}

export async function startRadio(seedUri: string, playLocally = true): Promise<TrackItem[]> {
  if (!isTauriRuntime()) return [];
  return invoke<TrackItem[]>("start_radio", { seedUri, playLocally });
}

export interface MixGroup {
  kind: "genre" | "mood" | "decade" | "artist" | "daily" | "discover" | "friends" | "niche";
  mixes: PlaylistSummary[];
}

/** The mixes Spotify makes for the account. */
export async function getMixes(): Promise<MixGroup[]> {
  if (!isTauriRuntime()) return [];
  return invoke<MixGroup[]>("get_mixes");
}

export async function getNewReleases(forceRefresh = false): Promise<AlbumSummary[]> {
  if (!isTauriRuntime()) return [];
  return invoke<AlbumSummary[]>("get_new_releases", { forceRefresh });
}

export interface UpdateProgressPayload {
  downloaded: number;
  total: number | null;
  stage: "downloading" | "installing";
}

export async function listenUpdateProgress(
  cb: (payload: UpdateProgressPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<UpdateProgressPayload>("spox://update-progress", (e) => cb(e.payload));
}

export async function setPlaylistFollowed(playlistId: string, followed: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("set_playlist_followed", { playlistId, followed });
}

export interface DownloadedTrackItem {
  track: TrackItem;
  fileSizeBytes: number;
  hasLyrics: boolean;
  hasCover: boolean;
  downloadedAt: number;
  /** There is no file in the chosen quality, so the song streams until it is downloaded again. */
  missing: boolean;
}

export interface DownloadsState {
  items: DownloadedTrackItem[];
  totalBytes: number;
  limitMb: number;
}

export interface DownloadProgressPayload {
  current: number;
  total: number;
  trackName: string;
  /** The song that was completed just before this event. */
  finishedId?: string | null;
  active: boolean;
}

export interface DownloadResult {
  downloaded: number;
  /** Were on disk before, in the chosen quality. */
  already: number;
  /** Failed because Spotify does not offer them here. */
  notOffered: number;
  /** Why the last song that failed did. */
  problem: string | null;
  stopped: boolean;
}

export async function getDownloadsState(): Promise<DownloadsState> {
  if (!isTauriRuntime()) return { items: [], totalBytes: 0, limitMb: 1024 };
  return invoke<DownloadsState>("get_downloads_state");
}

export async function downloadTracks(
  tracks: TrackItem[],
  includeLyrics: boolean,
  includeCovers: boolean
): Promise<DownloadResult> {
  if (!isTauriRuntime()) return { downloaded: 0, already: 0, notOffered: 0, problem: null, stopped: false };
  return invoke<DownloadResult>("download_tracks", { tracks, includeLyrics, includeCovers });
}

export async function stopDownloads(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("stop_downloads");
}

export async function removeDownloadedTrack(trackId: string): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("remove_downloaded_track", { trackId });
}

export async function clearAllDownloads(): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke("clear_all_downloads");
}

export async function setAudioCacheLimitMb(limitMb: number): Promise<number> {
  if (!isTauriRuntime()) return limitMb;
  return invoke<number>("set_audio_cache_limit_mb", { limitMb });
}

export async function listenDownloadProgress(
  cb: (payload: DownloadProgressPayload) => void
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<DownloadProgressPayload>("spox://download-progress", (e) => cb(e.payload));
}
