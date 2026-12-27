import {
  activateLocalEngine,
  addToQueue,
  addTrackToPlaylist,
  clearCache,
  createPlaylist,
  downloadTracks,
  getAuthStatus,
  getCacheStats,
  getCurrentUser,
  getDevices,
  getDownloadsState,
  getLikedTrackIds,
  getLikedTracks,
  getLocalEngineStatus,
  getPlaybackState,
  getPlaylistTracks,
  getSleepTimer,
  getUserPlaylists,
  listenDownloadProgress,
  listenLocalPlayerEvents,
  listenSleepTimer,
  loginSpotify,
  logoutSpotify,
  nextTrack,
  clearListeningHistory,
  reportWebPlayer,
  pauseSpotify,
  playOnDevice,
  playSpotify,
  previousTrack,
  removePlaylistCover,
  removeSavedTrack,
  removeTrackFromPlaylist,
  resolveSpotifyLink,
  saveTrack,
  searchProfiles,
  searchSpotify,
  seekLocal,
  setRepeat,
  setShuffle,
  setSleepTimer,
  setVolume,
  startLocalEngine,
  startRadio,
  stopDownloads,
  stopLocalEngine,
  transferPlayback,
  movePlaylistTrack,
  setPlaylistCollaborative,
  updatePlaylistDetails,
  uploadPlaylistCover,
  type AuthStatus,
  type CacheStats,
  type DownloadProgressPayload,
  type LinkTarget,
  type LocalEngineStatus,
  type PlaybackState,
  type PlaylistSummary,
  type ProfilePerson,
  type RepeatMode,
  type SearchResults,
  type SpotifyDevice,
  type SpotifyUser,
  type TrackItem,
  getSoloistStatus,
  type SoloistStatus,
} from "../ipc/commands";
import { notificationsStore } from "./notifications.svelte";
import { appState } from "./app.svelte";
import { tabsStore } from "./tabs.svelte";
import type { OfficialPlayer } from "../audio/officialPlayer";
import { soloistEngine } from "../audio/soloist";
import { webSdkEngine } from "../audio/webSdk";
import { WEB_SDK_SUPPORTED } from "../platform";
import { rememberEpisode } from "../episodeProgress";
import { errorMessage } from "../errorMessage";
import { hasSpotifyLink } from "../spotifyLink";

/// The local engine, or one of Spotify's own players: the DRM player and Soloist.
export type AudioEngineMode = "native" | "web-sdk" | "soloist";

const AUDIO_ENGINE_MODE_KEY = "spox:audioEngineMode";

function loadAudioEngineMode(): AudioEngineMode {
  const saved = typeof localStorage !== "undefined" ? localStorage.getItem(AUDIO_ENGINE_MODE_KEY) : null;
  return saved === "web-sdk" || saved === "soloist" ? saved : "native";
}

/// A paused DRM player is closed after this long, to give its memory back.
const DRM_IDLE_MS = 5 * 60_000;
/// A song that was just requested is not known to Spotify's servers yet.
const PLAY_SETTLE_MS = 6_000;
/// How long a lost DRM player gets to come back by itself.
const DRM_LOST_GRACE_MS = 10_000;
const OFFICIAL_RETRY_DELAYS_MS = [0, 5_000, 15_000, 60_000];
/// Warn this long before Soloist stops working. Spotify limits every version to 90 days.
const SOLOIST_WARN_DAYS = 7;
const SOLOIST_START_LIMIT_MS = 7_000;
/// Stands for the official player while it is not loaded and has no Spotify device id.
const OFFICIAL_PLACEHOLDER_ID = "spox-official";

export interface RecentTrackEntry {
  track: TrackItem;
  contextUri?: string | null;
  playedAt: number;
}

export interface DownloadedPlaylistSnapshot {
  id: string;
  uri: string;
  name: string;
  ownerName: string;
  imageUrl: string | null;
  mosaicUrls?: string[];
  trackIds: string[];
  updatedAt: number;
}

interface SavedLastPlayback {
  track: TrackItem;
  contextUri: string | null;
  progressMs: number;
  savedAt: number;
}

const RECENT_TRACKS_KEY = "spox:recent-tracks:v1";
const LAST_PLAYBACK_KEY = "spox:last-playback:v1";
const CACHED_USER_KEY = "spox:cached-user:v1";
const CACHED_PLAYLISTS_KEY = "spox:cached-playlists:v1";
const DOWNLOADED_PLAYLISTS_KEY = "spox:downloaded-playlists:v1";

function safeLoadJson<T>(key: string, fallback: T): T {
  if (typeof localStorage === "undefined") return fallback;
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

function safeSaveJson(key: string, value: unknown) {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // ignore quota errors
  }
}

const PLAYLIST_PAGE = 50;
const MAX_PLAYLISTS = 1000;

/// A button inside the short message at the bottom.
interface ToastAction {
  label: string;
  run: () => void;
}

interface PlaylistPageMeta {
  total: number;
  /// Where the next page starts in Spotify's list, which also has items that are not shown.
  nextOffset: number;
  hasMore: boolean;
  loadingMore: boolean;
}

function dedupeTracks(existing: TrackItem[], incoming: TrackItem[]): TrackItem[] {
  const seen = new Set(existing.map((t) => t.id || t.uri));
  const merged = [...existing];
  for (const item of incoming) {
    const key = item.id || item.uri;
    if (!seen.has(key)) {
      seen.add(key);
      merged.push(item);
    }
  }
  return merged;
}

class SpotifyStore {
  authStatus = $state<AuthStatus | null>(null);
  user = $state<SpotifyUser | null>(null);
  playlists = $state<PlaylistSummary[]>([]);

  likedTracks = $state<TrackItem[]>([]);
  likedTotal = $state(0);
  likedHasMore = $state(false);
  likedLoadingMore = $state(false);
  likedLoaded = $state(false);
  likedLoadedWithEngine = $state(false);
  likedError = $state<string | null>(null);
  private likedNextOffset = 0;
  likedIds = $state<Record<string, boolean>>({});
  downloadedIds = $state<Record<string, boolean>>({});
  downloadingIds = $state<Record<string, boolean>>({});
  /// Playlists and albums whose download runs or waits.
  downloadingLists = $state<Record<string, boolean>>({});
  downloadProgress = $state<DownloadProgressPayload | null>(null);
  recentTracks = $state<RecentTrackEntry[]>(safeLoadJson<RecentTrackEntry[]>(RECENT_TRACKS_KEY, []));
  downloadedPlaylists = $state<Record<string, DownloadedPlaylistSnapshot>>(
    safeLoadJson<Record<string, DownloadedPlaylistSnapshot>>(DOWNLOADED_PLAYLISTS_KEY, {})
  );
  private restoredFromDisk = false;
  private lastRecordedTrackUri: string | null = null;
  private lastSavedPlaybackAt = 0;

  playlistTracks = $state<Record<string, TrackItem[]>>({});
  playlistMeta = $state<Record<string, PlaylistPageMeta>>({});
  playlistLoadedWithEngine = $state<Record<string, boolean>>({});
  /// Playlists whose songs could not be loaded.
  playlistErrors = $state<Record<string, string>>({});
  /// Goes up when every loaded list was thrown away, so that open pages load again.
  listsVersion = $state(0);
  /// Changes to a playlist go out one after the other. Each one builds on the one before.
  private listEdits: Promise<unknown> = Promise.resolve();

  searchQuery = $state("");
  /// What a link typed into the search points to.
  searchLink = $state<LinkTarget | null>(null);
  people = $state<ProfilePerson[]>([]);
  searchingPeople = $state(false);
  peopleError = $state<string | null>(null);
  private peopleSeq = 0;
  searchResults = $state<SearchResults>({ tracks: [], playlists: [], artists: [], albums: [], profiles: [] });
  devices = $state<SpotifyDevice[]>([]);
  playback = $state<PlaybackState | null>(null);
  cacheStats = $state<CacheStats | null>(null);
  localEngine = $state<LocalEngineStatus | null>(null);

  shuffle = $state(false);
  repeatMode = $state<RepeatMode>("off");
  muted = $state(
    typeof localStorage !== "undefined" && localStorage.getItem("spox:muted") === "1"
  );
  lastVolume = $state(
    (() => {
      if (typeof localStorage === "undefined") return 70;
      const raw = Number(localStorage.getItem("spox:volume"));
      return Number.isFinite(raw) && raw > 0 && raw <= 100 ? Math.round(raw) : 70;
    })()
  );
  lastContextUri = $state<string | null>(null);
  queueVersion = $state(0);

  bootstrapping = $state(true);
  loginBusy = $state(false);
  localEngineBusy = $state(false);
  searching = $state(false);
  errorMessage = $state<string | null>(null);
  toastMessage = $state<string | null>(null);
  toastAction = $state<ToastAction | null>(null);

  private toastTimer: ReturnType<typeof setTimeout> | null = null;
  private unlistenLocal: (() => void) | null = null;
  private searchSeq = 0;
  /// Goes up when someone signs in or out. What pages keep of an older session is not shown.
  sessionEpoch = 0;
  private pendingLikes = new Set<string>();
  private seekGuardUntil = 0;
  private volumeGuardUntil = 0;
  private volumeSeq = 0;
  /// Goes up whenever a volume is chosen, unlike one that only passes by.
  volumePicks = 0;
  private playRequestedAt = -Infinity;
  private sleepTickHandle: ReturnType<typeof setInterval> | null = null;
  private unlistenSleep: (() => void) | null = null;
  sleepTimerEndsAt = $state<number | null>(null);
  sleepTimerRemainingMin = $state<number>(0);

  /// Rust runs the timer: this page is gone once Spox is closed to the tray.
  async setSleepTimer(minutes: number | null) {
    try {
      this.showSleepTimer(await setSleepTimer(minutes ?? 0));
      this.showToast(minutes ? `Uyku zamanlayıcısı: ${minutes} dk` : "Uyku zamanlayıcısı kapatıldı");
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  private showSleepTimer(endsAt: number | null) {
    if (this.sleepTickHandle) clearInterval(this.sleepTickHandle);
    this.sleepTickHandle = null;
    this.sleepTimerEndsAt = endsAt;
    this.sleepTimerRemainingMin = 0;
    if (!endsAt) return;
    const tick = () => {
      this.sleepTimerRemainingMin = Math.max(0, Math.ceil((endsAt - Date.now()) / 60_000));
    };
    tick();
    this.sleepTickHandle = setInterval(tick, 15_000);
  }

  private async followSleepTimer() {
    this.unlistenSleep ??= await listenSleepTimer(() => {
      this.showSleepTimer(null);
      if (this.playback?.isPlaying) void this.pauseExplicit();
      this.showToast("Uyku zamanlayıcısı doldu — oynatma duraklatıldı");
    });
    this.showSleepTimer(await getSleepTimer());
  }

  private lastPlayIntent: { trackUri?: string; contextUri?: string; shuffled?: boolean } | null = null;
  private autoFallbackInFlight = false;

  audioEngineMode = $state<AudioEngineMode>(loadAudioEngineMode());
  soloist = $state<SoloistStatus | null>(null);
  officialReady = $state(false);
  officialBusy = $state(false);
  officialError = $state<string | null>(null);
  officialQueue = $state<TrackItem[]>([]);
  private officialRecovering = $state(false);
  private officialIdleTimer: ReturnType<typeof setTimeout> | null = null;
  private officialLostTimer: ReturnType<typeof setTimeout> | null = null;
  private isMiniWindow = false;

  /// The player of Spotify's own that plays the music, or null for the local engine.
  private get officialPlayer(): OfficialPlayer | null {
    if (this.audioEngineMode === "web-sdk") return webSdkEngine;
    if (this.audioEngineMode === "soloist") return soloistEngine;
    return null;
  }

  get isWebSdkLoaded(): boolean {
    if (this.audioEngineMode !== "web-sdk") return false;
    return this.officialReady || this.officialBusy || this.officialRecovering;
  }

  get isWebSdkPlaying(): boolean {
    if (this.audioEngineMode !== "web-sdk") return false;
    return (
      this.officialRecovering ||
      Boolean(this.playback?.isPlaying && this.isOfficialDevice(this.playback.device?.id))
    );
  }

  private isOfficialDevice(id: string | null | undefined): boolean {
    return !id || id === OFFICIAL_PLACEHOLDER_ID || id === this.officialPlayer?.deviceId;
  }

  /// The official player when the music plays on it. Null while another device, such as a phone,
  /// plays, so that the controls go there.
  private get controlledPlayer(): OfficialPlayer | null {
    if (!this.officialReady || !this.isOfficialDevice(this.playback?.device?.id)) return null;
    return this.officialPlayer;
  }

  /// The device that plays when it is not this computer.
  private get remoteDeviceId(): string | null {
    const id = this.playback?.device?.id;
    return id && id !== "local-spox" && !this.isOfficialDevice(id) ? id : null;
  }

  get playsHere(): boolean {
    return this.remoteDeviceId === null;
  }

  /// Unloads the official player completely.
  private stopOfficial() {
    if (this.officialIdleTimer) clearTimeout(this.officialIdleTimer);
    if (this.officialLostTimer) clearTimeout(this.officialLostTimer);
    this.officialIdleTimer = null;
    this.officialLostTimer = null;
    this.officialPlayer?.stop();
    this.officialReady = false;
    this.officialQueue = [];
  }

  /// Unloads the official player but keeps its song on screen. Play loads both again.
  private releaseOfficial() {
    const pb = this.playback;
    const ownsSong = Boolean(pb?.track && this.isOfficialDevice(pb.device?.id));
    const positionMs = this.officialPlayer?.positionMs ?? pb?.progressMs ?? 0;
    this.stopOfficial();
    if (ownsSong) this.parkSong(positionMs);
  }

  /// Keeps the song on screen, paused. Play starts it again from there with the official player.
  private parkSong(positionMs: number) {
    const pb = this.playback;
    if (!pb?.track) return;
    this.persistLastPlayback(pb.track, positionMs, true);
    this.restoredFromDisk = true;
    this.playback = {
      ...pb,
      isPlaying: false,
      progressMs: positionMs,
      device: {
        id: OFFICIAL_PLACEHOLDER_ID,
        name: this.officialPlayer?.name ?? "Spox",
        deviceType: "Computer",
        isActive: false,
        volumePercent: this.muted ? 0 : this.lastVolume,
      },
    };
  }

  /// Keeps the song on screen, paused, once no device holds it. Play starts it again on this
  /// computer. Unlike `parkSong` this works for every engine.
  private keepSongForLater() {
    const pb = this.playback;
    if (!pb?.track) {
      this.playback = null;
      return;
    }
    if (this.officialPlayer) {
      this.parkSong(this.officialPlayer.positionMs ?? pb.progressMs);
      return;
    }
    // The mini player does not know the list, which must not be lost.
    if (!this.isMiniWindow) this.persistLastPlayback(pb.track, pb.progressMs, true);
    this.restoredFromDisk = true;
    this.playback = {
      ...pb,
      isPlaying: false,
      device: {
        id: "local-spox",
        name: this.localEngine?.deviceName ?? "Spox",
        deviceType: "Computer",
        isActive: false,
        volumePercent: this.muted ? 0 : this.lastVolume,
      },
    };
  }

  /// Only the DRM player holds enough memory to be worth unloading.
  private updateOfficialIdleTimer(playing: boolean) {
    if (this.audioEngineMode !== "web-sdk") return;
    if (playing) {
      if (this.officialIdleTimer) clearTimeout(this.officialIdleTimer);
      this.officialIdleTimer = null;
    } else if (!this.officialIdleTimer) {
      this.officialIdleTimer = setTimeout(() => this.releaseOfficial(), DRM_IDLE_MS);
    }
  }

  private onOfficialLost() {
    if (this.officialLostTimer) return;
    if (this.isMiniWindow) {
      // The main window brings the player back.
      this.officialReady = false;
      return;
    }
    const wasPlaying = Boolean(this.playback?.isPlaying && this.controlledPlayer);
    this.officialLostTimer = setTimeout(() => {
      this.officialLostTimer = null;
      if (!this.officialPlayer?.ready) void this.rebuildOfficial(wasPlaying);
    }, this.audioEngineMode === "web-sdk" ? DRM_LOST_GRACE_MS : 0);
  }

  private async rebuildOfficial(resume: boolean) {
    this.releaseOfficial();
    if (!resume) return;
    const epoch = this.sessionEpoch;
    const mode = this.audioEngineMode;
    // False once the user played something, switched the engine or signed out meanwhile.
    const wanted = () =>
      epoch === this.sessionEpoch && this.audioEngineMode === mode && this.restoredFromDisk;
    this.officialRecovering = true;
    this.showToast("Bağlantı koptu, yeniden bağlanıyor…");
    try {
      for (const delay of OFFICIAL_RETRY_DELAYS_MS) {
        await new Promise((resolve) => setTimeout(resolve, delay));
        if (!navigator.onLine) {
          await new Promise((resolve) => window.addEventListener("online", resolve, { once: true }));
        }
        if (!wanted()) return;
        if (await this.ensureOfficialReady()) {
          if (wanted()) await this.resumeRestoredTrack();
          return;
        }
        if (mode === "soloist" && this.soloistExpired) break;
      }
      this.errorMessage = this.officialError ?? "Ses motoru yeniden bağlanamadı.";
    } finally {
      this.officialRecovering = false;
    }
  }

  /// Next and previous need the song loaded first when the engine does not hold it any more.
  /// Returns false when it could not start.
  private async wakePlayer(): Promise<boolean> {
    if (this.audioEngineMode === "native") {
      if (!(await this.resumeRestoredTrack())) return true;
      const deadline = performance.now() + 5_000;
      while (!this.localEngine?.isPlaying && performance.now() < deadline) {
        await new Promise((resolve) => setTimeout(resolve, 100));
      }
      return Boolean(this.localEngine?.isPlaying);
    }
    if (
      !this.officialPlayer ||
      this.officialReady ||
      !this.isOfficialDevice(this.playback?.device?.id) ||
      !(await this.resumeRestoredTrack())
    ) {
      return true;
    }
    if (!this.officialReady) return false;
    const deadline = performance.now() + 5_000;
    while (this.officialQueue.length === 0 && performance.now() < deadline) {
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    return true;
  }

  /// `remember: false` changes the engine only until the app restarts.
  async setAudioEngineMode(mode: AudioEngineMode, { remember = true } = {}) {
    if (remember) {
      try {
        localStorage.setItem(AUDIO_ENGINE_MODE_KEY, mode);
      } catch {
        // ignore
      }
    }
    if (mode === this.audioEngineMode && this.officialReady) return;

    const pb = this.playback;
    const playsHere =
      !pb?.device?.id || pb.device.id === "local-spox" || this.isOfficialDevice(pb.device.id);
    const wasPlaying = Boolean(pb?.isPlaying && playsHere);
    const positionMs = this.officialPlayer?.positionMs ?? pb?.progressMs ?? 0;
    // The local engine reports its own old volume when it starts.
    const volumePercent = this.muted ? 0 : this.lastVolume;
    const leavesOfficial = this.officialPlayer !== null && mode !== this.audioEngineMode;
    if (leavesOfficial) this.stopOfficial();
    this.audioEngineMode = mode;
    this.officialError = null;

    if (mode !== "native") {
      if (playsHere) this.parkSong(positionMs);
      if (wasPlaying && !leavesOfficial) void pauseSpotify().catch(() => {});
      const ready = await this.ensureOfficialReady();
      if (ready && wasPlaying) await this.resumeRestoredTrack();
      return;
    }

    if (!this.isAuthenticated) return;
    // Reclaim a fresh active Connect session for librespot when leaving an official player,
    // so playback never gets stuck on a deactivated Spirc state.
    if (leavesOfficial && this.localEngine?.running) {
      this.localEngineBusy = true;
      try {
        await stopLocalEngine();
        this.localEngine = await startLocalEngine();
      } catch (e) {
        this.errorMessage = String(e);
      } finally {
        this.localEngineBusy = false;
      }
    } else if (!this.localEngine?.running) {
      await this.startLocalAudio();
    }
    this.syncVolumeState(volumePercent);
    void setVolume(volumePercent).catch(() => {});
    if (!pb?.track || !playsHere) return;
    this.restoredFromDisk = true;
    this.playback = {
      ...pb,
      isPlaying: false,
      progressMs: positionMs,
      device: {
        id: "local-spox",
        name: this.localEngine?.deviceName ?? "Spox",
        deviceType: "Computer",
        isActive: true,
        volumePercent,
      },
    };
    if (wasPlaying) await this.resumeRestoredTrack();
  }

  async ensureOfficialReady(): Promise<string | null> {
    const player = this.officialPlayer;
    if (!player) return null;
    if (player.ready && player.deviceId) {
      this.officialReady = true;
      return player.deviceId;
    }
    if (player === webSdkEngine && !WEB_SDK_SUPPORTED) {
      this.officialError = "Uyumlu motor macOS'ta çalışmaz.";
      return null;
    }
    this.officialBusy = true;
    this.officialError = null;
    try {
      const devId = await player.start(this.muted ? 0 : this.lastVolume, {
        onReady: () => {
          this.officialReady = true;
          this.officialError = null;
          if (!this.playback?.isPlaying) this.updateOfficialIdleTimer(false);
        },
        onLost: () => this.onOfficialLost(),
        onMovedAway: () => void this.refreshPlayback({ force: true }),
        onStateChanged: (pb, nextQueue, options) => {
          if (this.officialPlayer !== player) return;
          this.updateOfficialIdleTimer(Boolean(pb?.isPlaying));
          if (player === webSdkEngine && pb?.track) {
            void reportWebPlayer(pb.track, pb.isPlaying, pb.progressMs).catch(() => {});
          }
          if (pb) {
            this.officialError = null;
            this.restoredFromDisk = false;
            const inSeekGuard = performance.now() < this.seekGuardUntil;
            this.playback = inSeekGuard && this.playback
              ? { ...pb, progressMs: this.playback.progressMs }
              : pb;
            if (this.playback.device) {
              if (performance.now() < this.volumeGuardUntil) {
                this.playback.device.volumePercent = this.muted ? 0 : this.lastVolume;
              } else {
                this.syncVolumeState(this.playback.device.volumePercent);
              }
            }
            if (pb.track) {
              this.recordTrackActivity(pb.track, this.lastContextUri, this.playback.progressMs);
            }
          }
          this.officialQueue = nextQueue;
          if (options) {
            this.shuffle = options.shuffle;
            this.repeatMode = options.repeatMode;
          }
        },
        onError: (msg) => {
          this.officialError = msg;
        },
      });
      this.officialReady = true;
      return devId;
    } catch (err) {
      if (this.officialPlayer !== player) return null;
      this.officialError = err instanceof Error ? err.message : String(err);
      if (player === soloistEngine) await this.refreshSoloist();
      this.officialReady = false;
      return null;
    } finally {
      this.officialBusy = false;
    }
  }

  get isAuthenticated(): boolean {
    return Boolean(this.authStatus?.authenticated);
  }

  showToast(message: string, action: ToastAction | null = null) {
    this.toastMessage = message;
    this.toastAction = action;
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => this.hideToast(), action ? 7000 : 2200);
  }

  hideToast() {
    this.toastMessage = null;
    this.toastAction = null;
  }

  /// Playlists the user may add songs to.
  get editablePlaylists(): PlaylistSummary[] {
    const user = this.user;
    if (!user) return [];
    return this.playlists.filter(
      (p) =>
        p.collaborative ||
        !p.ownerName ||
        p.ownerName === user.id ||
        p.ownerName === user.displayName
    );
  }

  isTrackLiked(trackId: string): boolean {
    return Boolean(this.likedIds[trackId]);
  }

  isTrackDownloaded(trackId: string): boolean {
    return Boolean(this.downloadedIds[trackId]);
  }

  isTrackDownloading(trackId: string): boolean {
    return Boolean(this.downloadingIds[trackId]);
  }

  getPlaylistDownloadedCount(playlistId: string): number {
    const snap = this.downloadedPlaylists[playlistId];
    if (snap && snap.trackIds.length > 0) {
      return snap.trackIds.filter((id) => this.downloadedIds[id]).length;
    }
    const loaded = this.playlistTracks[playlistId];
    if (loaded && loaded.length > 0) {
      return loaded.filter((t) => this.downloadedIds[t.id]).length;
    }
    return 0;
  }

  isPlaylistFullyDownloaded(playlistId: string): boolean {
    const loaded = (this.playlistTracks[playlistId] ?? []).map((t) => t.id);
    const saved = this.downloadedPlaylists[playlistId]?.trackIds ?? [];
    const whole = !this.playlistMeta[playlistId]?.hasMore || saved.length > loaded.length;
    const ids = saved.length > loaded.length ? saved : loaded;
    return whole && ids.length > 0 && ids.every((id) => this.downloadedIds[id]);
  }

  isPlaylistDownloaded(playlistId: string): boolean {
    return this.getPlaylistDownloadedCount(playlistId) > 0;
  }

  private syncedDlPlaylistsOnce = false;
  async syncDownloadedPlaylistsFromCache() {
    if (this.syncedDlPlaylistsOnce) return;
    const dlIds = Object.keys(this.downloadedIds);
    if (dlIds.length === 0 || this.playlists.length === 0) return;
    this.syncedDlPlaylistsOnce = true;

    const dlSet = new Set(dlIds);
    const next = { ...this.downloadedPlaylists };
    let changed = false;

    for (const pl of this.playlists.slice(0, 30)) {
      if (next[pl.id] && next[pl.id].trackIds.some((id) => dlSet.has(id))) {
        continue;
      }
      try {
        const existing = this.playlistTracks[pl.id];
        const items = existing ?? (await getPlaylistTracks(pl.id, 100, 0, false)).items;
        const matched = items.filter((t) => dlSet.has(t.id));
        if (matched.length > 0) {
          next[pl.id] = {
            id: pl.id,
            uri: pl.uri,
            name: pl.name,
            ownerName: pl.ownerName,
            imageUrl: pl.imageUrl,
            mosaicUrls: pl.mosaicUrls,
            trackIds: items.map((t) => t.id),
            updatedAt: Date.now(),
          };
          changed = true;
        }
      } catch {
        // ignore uncached/offline playlists
      }
    }

    if (changed) {
      this.downloadedPlaylists = next;
      safeSaveJson(DOWNLOADED_PLAYLISTS_KEY, next);
    }
  }

  async refreshDownloadedIds() {
    try {
      const st = await getDownloadsState();
      const map: Record<string, boolean> = {};
      for (const item of st.items) {
        if (!item.missing) map[item.track.id] = true;
      }
      this.downloadedIds = map;
      if (st.items.length > 0 && this.playlists.length > 0) {
        void this.syncDownloadedPlaylistsFromCache();
      }
    } catch {
      // ignore
    }
  }

  async downloadTrack(track: TrackItem) {
    if (this.downloadingIds[track.id]) return;
    this.downloadingIds = { ...this.downloadingIds, [track.id]: true };
    this.showToast(`"${track.name}" indiriliyor...`);
    try {
      const result = await downloadTracks(
        [track],
        appState.downloadIncludeLyrics,
        appState.downloadIncludeCovers
      );
      if (result.downloaded + result.already > 0) {
        this.downloadedIds = { ...this.downloadedIds, [track.id]: true };
        this.showToast(`"${track.name}" ${result.already ? "zaten indirilmiş" : "indirildi"}`);
      } else if (!result.stopped) {
        this.showToast(`"${track.name}" indirilemedi (yerel motor aktif olmalı)`);
      }
    } catch (e) {
      this.showToast(`İndirme hatası: ${String(e)}`);
    } finally {
      const next = { ...this.downloadingIds };
      delete next[track.id];
      this.downloadingIds = next;
    }
  }

  private persistLastPlayback(track: TrackItem, progressMs: number, force = false) {
    const now = Date.now();
    if (!force && now - this.lastSavedPlaybackAt < 3000) return;
    this.lastSavedPlaybackAt = now;
    const payload: SavedLastPlayback = {
      track,
      contextUri: this.lastContextUri,
      progressMs: Math.max(0, Math.round(progressMs)),
      savedAt: now,
    };
    safeSaveJson(LAST_PLAYBACK_KEY, payload);
    rememberEpisode(track.uri, payload.progressMs, track.durationMs);
  }

  recordTrackActivity(track: TrackItem, contextUri?: string | null, progressMs = 0) {
    const isNewTrack = this.lastRecordedTrackUri !== track.uri;
    if (isNewTrack) {
      this.lastRecordedTrackUri = track.uri;
      const filtered = this.recentTracks.filter(
        (entry) => entry.track.id !== track.id && entry.track.uri !== track.uri
      );
      const next: RecentTrackEntry[] = [
        { track, contextUri: contextUri ?? this.lastContextUri, playedAt: Date.now() },
        ...filtered,
      ].slice(0, 50);
      this.recentTracks = next;
      safeSaveJson(RECENT_TRACKS_KEY, next);
    }
    this.persistLastPlayback(track, progressMs, isNewTrack);
  }

  async clearHistory() {
    await clearListeningHistory();
    this.recentTracks = [];
    safeSaveJson(RECENT_TRACKS_KEY, []);
  }

  private restoreLastPlaybackIfEmpty() {
    if (this.playback?.track) return;
    const saved = safeLoadJson<SavedLastPlayback | null>(LAST_PLAYBACK_KEY, null);
    if (!saved?.track) return;
    this.lastContextUri = saved.contextUri ?? null;
    this.restoredFromDisk = true;
    this.playback = {
      isPlaying: false,
      progressMs: Math.min(saved.progressMs ?? 0, saved.track.durationMs || saved.progressMs || 0),
      device: {
        id: this.officialPlayer ? OFFICIAL_PLACEHOLDER_ID : "local-spox",
        name: this.officialPlayer?.name ?? this.localEngine?.deviceName ?? "Spox",
        deviceType: "Computer",
        isActive: false,
        volumePercent: this.muted ? 0 : this.lastVolume,
      },
      track: saved.track,
    };
  }

  async downloadTrackList(
    tracks: TrackItem[],
    playlistInfo?: {
      id: string;
      uri: string;
      name: string;
      ownerName?: string;
      imageUrl?: string | null;
      mosaicUrls?: string[];
    },
    listId = playlistInfo?.id ?? "tracks"
  ) {
    if (this.downloadingLists[listId]) return;
    this.downloadingLists = { ...this.downloadingLists, [listId]: true };
    try {
      if (playlistInfo) tracks = await this.loadWholePlaylist(playlistInfo.id, tracks);
      tracks = dedupeTracks([], tracks);
      if (tracks.length === 0) {
        this.showToast("İndirilecek parça yok");
        return;
      }
      const missing = tracks.filter((t) => !this.downloadedIds[t.id]).length;
      if (missing > 0) this.showToast(`${missing} parça indiriliyor...`);
      const result = await downloadTracks(
        tracks,
        appState.downloadIncludeLyrics,
        appState.downloadIncludeCovers
      );
      await this.refreshDownloadedIds();
      if (playlistInfo && result.downloaded + result.already > 0) {
        const snapshot: DownloadedPlaylistSnapshot = {
          id: playlistInfo.id,
          uri: playlistInfo.uri,
          name: playlistInfo.name,
          ownerName: playlistInfo.ownerName ?? "",
          imageUrl: playlistInfo.imageUrl ?? null,
          mosaicUrls: playlistInfo.mosaicUrls,
          trackIds: tracks.map((t) => t.id),
          updatedAt: Date.now(),
        };
        const next = { ...this.downloadedPlaylists, [playlistInfo.id]: snapshot };
        this.downloadedPlaylists = next;
        safeSaveJson(DOWNLOADED_PLAYLISTS_KEY, next);
      }
      const failed = tracks.length - result.already - result.downloaded;
      if (result.stopped) {
        this.showToast(`İndirme durduruldu, ${result.downloaded} parça indi`);
      } else if (failed > 0) {
        this.showToast(`${result.downloaded} parça indirildi, ${failed} parça indirilemedi`);
      } else if (result.downloaded > 0) {
        this.showToast(`${result.downloaded} parça indirildi`);
      } else {
        this.showToast("Hepsi zaten indirilmiş");
      }
    } catch (e) {
      this.showToast(`İndirme hatası: ${String(e)}`);
    } finally {
      const next = { ...this.downloadingLists };
      delete next[listId];
      this.downloadingLists = next;
    }
  }

  stopDownloads() {
    void stopDownloads().catch((e) => this.showToast(`İndirme durdurulamadı: ${String(e)}`));
  }

  /// A playlist page holds only the songs loaded so far.
  private async loadWholePlaylist(playlistId: string, tracks: TrackItem[]): Promise<TrackItem[]> {
    while (this.playlistMeta[playlistId]?.hasMore) {
      const before = this.playlistMeta[playlistId].nextOffset;
      if (this.playlistMeta[playlistId].loadingMore) {
        await new Promise((resolve) => setTimeout(resolve, 200));
        continue;
      }
      await this.loadMorePlaylistTracks(playlistId);
      if ((this.playlistMeta[playlistId]?.nextOffset ?? 0) <= before) {
        throw new Error("Listenin tamamı yüklenemedi. Yeniden dene.");
      }
    }
    return this.playlistTracks[playlistId] ?? tracks;
  }

  private syncVolumeState(volumePercent: number | null | undefined) {
    if (typeof volumePercent !== "number") return;
    const clamped = Math.max(0, Math.min(100, Math.round(volumePercent)));
    this.muted = clamped === 0;
    if (clamped > 0) {
      this.lastVolume = clamped;
    }
  }

  private async ensureLocalPlayerListener() {
    if (this.unlistenLocal) return;
    void listenDownloadProgress((p) => {
      this.downloadProgress = p.active ? p : null;
      if (p.finishedId) this.downloadedIds = { ...this.downloadedIds, [p.finishedId]: true };
    });
    this.unlistenLocal = await listenLocalPlayerEvents((payload) => {
      const inVolGuard = performance.now() < this.volumeGuardUntil;
      const resolvedVol = inVolGuard
        ? this.muted
          ? 0
          : this.lastVolume
        : payload.status.volumePercent;
      this.localEngine = { ...payload.status, volumePercent: resolvedVol };
      if (this.audioEngineMode !== "soloist") {
        this.shuffle = payload.status.shuffle;
        this.repeatMode = payload.status.repeatMode;
      }
      if (!inVolGuard && this.audioEngineMode === "native" && payload.eventType === "volume_changed") {
        this.syncVolumeState(payload.status.volumePercent);
      }

      if (
        payload.eventType === "audio_key_blocked" &&
        this.audioEngineMode === "native" &&
        !WEB_SDK_SUPPORTED
      ) {
        void this.explainBlockedOnMac();
        return;
      }

      // Automatic seamless fallback to Official Spotify Web Playback SDK when Spotify's servers
      // refuse `audio_key` (`error audio key 0 1`) for this account on librespot.
      if (
        payload.eventType === "audio_key_blocked" &&
        this.audioEngineMode === "native" &&
        !this.autoFallbackInFlight &&
        this.isAuthenticated
      ) {
        void this.fallBackToWebSdk(payload.status.currentTrackUri);
        return;
      }

      if (this.audioEngineMode !== "native") {
        return;
      }

      // Rust reconnects and resumes on its own. Keep the song on screen meanwhile.
      if (payload.eventType === "engine_disconnected") {
        if (this.playback?.device?.id === "local-spox") {
          this.playback = {
            ...this.playback,
            isPlaying: false,
            progressMs: payload.status.positionMs || this.playback.progressMs,
          };
        }
        return;
      }
      if (payload.eventType === "connection_changed" || payload.eventType === "started") {
        return;
      }
      // The song is still coming, so it stays on screen.
      if (payload.eventType === "key_retry") {
        this.showToast(`${payload.status.lastError ?? "Ses anahtarı alınamadı."} Yeniden deneniyor…`);
        if (this.playback?.device?.id === "local-spox") {
          this.playback = { ...this.playback, isPlaying: false };
        }
        return;
      }
      if (payload.eventType === "unavailable") {
        // While a song plays, this is about the next one, which librespot simply skips.
        if (!payload.status.isPlaying) {
          if (payload.status.lastError) this.showToast(payload.status.lastError);
          if (this.playback?.device?.id === "local-spox") {
            this.playback = { ...this.playback, isPlaying: false };
          }
        }
        return;
      }

      const localTrack = payload.status.currentTrack;
      const inSeekGuard =
        performance.now() < this.seekGuardUntil &&
        payload.eventType === "position_changed";
      const resolvedPos =
        inSeekGuard && this.playback
          ? this.playback.progressMs
          : payload.status.positionMs;

      if (localTrack) {
        this.restoredFromDisk = false;
        this.playback = {
          isPlaying: payload.status.isPlaying,
          progressMs: resolvedPos,
          device: {
            id: "local-spox",
            name: payload.status.deviceName,
            deviceType: "Computer",
            isActive: true,
            volumePercent: resolvedVol,
          },
          track: localTrack,
        };
        this.recordTrackActivity(localTrack, this.lastContextUri, resolvedPos);
      } else if (
        payload.eventType === "playback_stopped" ||
        payload.eventType === "engine_stopped"
      ) {
        // Spotify also stops the engine after a long pause. The song stays, and play loads it again.
        if (this.playback?.device?.id === "local-spox" && !this.restoredFromDisk) {
          this.keepSongForLater();
        }
      } else if (this.playback?.device?.id === "local-spox") {
        this.playback.isPlaying = payload.status.isPlaying;
        this.playback.progressMs = resolvedPos;
        if (this.playback.track) {
          this.persistLastPlayback(this.playback.track, resolvedPos, false);
        }
      }
    });
  }

  get soloistExpired(): boolean {
    const days = this.soloist?.expiresInDays;
    return typeof days === "number" && days < 0;
  }

  /// There is no DRM player on a Mac to fall back to, and Soloist only runs on Apple Silicon.
  private async explainBlockedOnMac() {
    await this.refreshSoloist();
    const advice = !this.soloist?.supported
      ? "Uyumlu motor macOS'ta, Soloist da Intel Mac'lerde çalışmadığı için parça çalınamıyor."
      : this.soloist.installed
        ? "Ayarlar > Gelişmiş'ten ses motoru olarak Soloist'i seçersen çalar."
        : "Ayarlar > Gelişmiş'ten Soloist'i kurarsan müziği onunla çalabilirsin.";
    this.errorMessage = `Spotify bu hesapta yerel motora ses anahtarı vermedi. ${advice}`;
  }

  async refreshSoloist() {
    this.soloist = await getSoloistStatus().catch(() => null);
  }

  /// Spotify can accept a song that Soloist then does not start. Without this the page would
  /// show it as playing.
  private async checkSoloistPlays() {
    const intent = this.lastPlayIntent;
    await new Promise((resolve) => setTimeout(resolve, SOLOIST_START_LIMIT_MS));
    if (
      intent !== this.lastPlayIntent ||
      this.controlledPlayer !== soloistEngine ||
      !this.playback?.isPlaying ||
      soloistEngine.isPlaying
    ) {
      return;
    }
    this.parkSong(this.playback.progressMs);
    this.errorMessage = "Soloist şarkıyı başlatamadı. Yeniden dene veya Ayarlar > Gelişmiş'ten başka bir ses motoru seç.";
  }

  /// Installing a new version ended the old one.
  onSoloistUpdated() {
    if (this.audioEngineMode === "soloist") this.releaseOfficial();
  }

  /// Soloist waits in the background from the start, so the first song plays without delay.
  private async openSoloist() {
    if (this.audioEngineMode !== "soloist") return;
    await this.refreshSoloist();
    const days = this.soloist?.expiresInDays;
    if (typeof days === "number" && days <= SOLOIST_WARN_DAYS) {
      this.showToast(
        this.soloistExpired
          ? "Soloist'in süresi doldu. Ayarlar > Gelişmiş'ten yenisini kur."
          : `Soloist'in süresi ${days} gün sonra doluyor. Ayarlar > Gelişmiş'ten yenisini kur.`
      );
    }
    await this.ensureOfficialReady();
  }

  /// Plays through Spotify's own DRM player until the app restarts.
  private async fallBackToWebSdk(trackUri: string | null) {
    this.autoFallbackInFlight = true;
    this.showToast("Uyumlu motora geçiliyor...");
    try {
      if (this.playback) this.playback = { ...this.playback, isPlaying: false };
      await this.setAudioEngineMode("web-sdk", { remember: false });
      if (!webSdkEngine.deviceId) {
        this.audioEngineMode = "native";
        throw new Error(this.officialError ?? "Uyumlu ses motoru başlatılamadı.");
      }
      const uri = trackUri ?? this.lastPlayIntent?.trackUri;
      const contextUri = this.lastContextUri ?? undefined;
      if (!uri && !contextUri) return;
      await playOnDevice({
        deviceId: webSdkEngine.deviceId,
        contextUri,
        uris: !contextUri && uri ? [uri] : undefined,
        offsetUri: contextUri ? uri : undefined,
      });
    } catch (e) {
      this.errorMessage = String(e);
    } finally {
      this.autoFallbackInFlight = false;
    }
  }

  async bootstrap() {
    this.bootstrapping = true;
    this.errorMessage = null;
    const epoch = ++this.sessionEpoch;
    try {
      const [status, stats, engine] = await Promise.all([
        getAuthStatus(),
        getCacheStats(),
        getLocalEngineStatus(),
      ]);
      if (epoch !== this.sessionEpoch) return;
      this.authStatus = status;
      this.cacheStats = stats;
      this.localEngine = engine;
      this.shuffle = engine.shuffle;
      this.repeatMode = engine.repeatMode;

      await this.ensureLocalPlayerListener();
      void this.followSleepTimer().catch(() => {});

      if (status.authenticated) {
        const isOfflineNow = typeof navigator !== "undefined" && !navigator.onLine;
        // Hydrate cached user, playlists, and last played track immediately (0ms, works offline!).
        if (!this.user) {
          this.user = safeLoadJson<SpotifyUser | null>(CACHED_USER_KEY, null);
        }
        if (this.playlists.length === 0) {
          this.playlists = safeLoadJson<PlaylistSummary[]>(CACHED_PLAYLISTS_KEY, []);
        }
        this.restoreLastPlaybackIfEmpty();
        void this.refreshDownloadedIds();

        if (isOfflineNow) {
          // Fails quickly, and leaves Rust waiting for the connection.
          if (!engine.running) void this.startLocalAudio();
        } else {
          if (!engine.running) {
            await this.startLocalAudio();
          }
          void this.openSoloist();
          const savedVol = this.muted ? 0 : this.lastVolume;
          void setVolume(savedVol).catch(() => {});
          if (this.localEngine) {
            this.localEngine.volumePercent = savedVol;
          }
          await this.loadAuthenticatedData(false);
        }
      }
    } catch (err) {
      this.errorMessage = String(err);
    } finally {
      if (epoch === this.sessionEpoch) {
        this.bootstrapping = false;
      }
    }
  }

  /// Lightweight playback-only bootstrap for the MiniPlayer window (no playlist/cache overhead).
  async bootstrapMini() {
    this.bootstrapping = true;
    this.isMiniWindow = true;
    try {
      const [status, engine] = await Promise.all([getAuthStatus(), getLocalEngineStatus()]);
      this.authStatus = status;
      this.localEngine = engine;
      this.syncVolumeState(engine.volumePercent);
      await this.ensureLocalPlayerListener();
      if (status.authenticated) {
        // Follows Soloist, but leaves starting it to the main window.
        if (this.audioEngineMode === "soloist" && (await getSoloistStatus()).running) {
          await this.ensureOfficialReady();
        }
        await this.refreshPlayback();
        void getLikedTrackIds()
          .then((ids) => {
            if (ids.length === 0) return;
            const next: Record<string, boolean> = { ...this.likedIds };
            for (const id of ids) {
              next[id] = true;
            }
            this.likedIds = next;
          })
          .catch(() => {});
      }
    } catch {
      // silent
    } finally {
      this.bootstrapping = false;
    }
  }

  async refreshAuthStatus() {
    try {
      this.authStatus = await getAuthStatus();
    } catch {
      // ignore
    }
  }

  async login(clientId?: string) {
    this.loginBusy = true;
    this.errorMessage = null;
    try {
      const user = await loginSpotify(clientId);
      this.sessionEpoch += 1;
      const before = safeLoadJson<SpotifyUser | null>(CACHED_USER_KEY, null);
      // "me" stands for an account whose name could not be asked for.
      if (before && before.id !== user.id && user.id !== "me") this.forgetAccount();
      this.user = user;
      this.playlists = [];
      this.likedTracks = [];
      this.likedTotal = 0;
      this.likedHasMore = false;
      this.likedLoaded = false;
      this.likedLoadedWithEngine = false;
      this.likedIds = {};
      this.playlistTracks = {};
      this.playlistMeta = {};
      this.playlistLoadedWithEngine = {};
      this.authStatus = await getAuthStatus();
      this.localEngine = await getLocalEngineStatus();
      await this.loadAuthenticatedData(true);
    } catch (err) {
      this.errorMessage = String(err);
    } finally {
      this.loginBusy = false;
    }
  }

  /// What was kept of one account must not show up in another. Downloads stay.
  private forgetAccount() {
    for (const key of [CACHED_USER_KEY, CACHED_PLAYLISTS_KEY, LAST_PLAYBACK_KEY, RECENT_TRACKS_KEY]) {
      try {
        localStorage.removeItem(key);
      } catch {
        // ignore
      }
    }
    this.recentTracks = [];
    this.lastRecordedTrackUri = null;
    this.lastContextUri = null;
    this.playback = null;
  }

  async logout() {
    this.errorMessage = null;
    this.sessionEpoch += 1;
    this.searchSeq += 1;
    this.stopOfficial();
    this.officialBusy = false;
    this.officialError = null;
    this.lastContextUri = null;
    this.lastPlayIntent = null;
    try {
      await logoutSpotify();
      this.restoredFromDisk = false;
      this.people = [];
      this.searchLink = null;
      this.playlistErrors = {};
      this.likedError = null;
      this.showSleepTimer(null);
      notificationsStore.reset();
      this.user = null;
      this.playlists = [];
      this.likedTracks = [];
      this.likedTotal = 0;
      this.likedHasMore = false;
      this.likedLoadingMore = false;
      this.likedLoaded = false;
      this.likedLoadedWithEngine = false;
      this.likedIds = {};
      this.playlistTracks = {};
      this.playlistMeta = {};
      this.playlistLoadedWithEngine = {};
      this.searchQuery = "";
      this.searchResults = { tracks: [], playlists: [], artists: [], albums: [], profiles: [] };
      this.searching = false;
      this.devices = [];
      this.playback = null;
      this.shuffle = false;
      this.repeatMode = "off";
      this.muted = false;
      this.lastVolume = 70;
      this.pendingLikes.clear();
      appState.coverTint = null;
      tabsStore.resetUserTabs();
      this.authStatus = await getAuthStatus();
      this.cacheStats = await getCacheStats();
      this.localEngine = await getLocalEngineStatus();
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async loadAuthenticatedData(forceRefresh = false) {
    const epoch = this.sessionEpoch;
    this.errorMessage = null;
    const offline = typeof navigator !== "undefined" && !navigator.onLine;
    try {
      const user = await getCurrentUser(forceRefresh);
      if (epoch !== this.sessionEpoch) return;
      this.user = user;
      safeSaveJson(CACHED_USER_KEY, user);
    } catch (err) {
      if (epoch !== this.sessionEpoch) return;
      if (!this.user) {
        this.user = safeLoadJson<SpotifyUser | null>(CACHED_USER_KEY, null);
      }
      if (!offline && !this.user) {
        this.errorMessage = String(err);
      }
    }

    try {
      const playlists = await this.loadAllPlaylists(forceRefresh, epoch);
      if (epoch !== this.sessionEpoch) return;
      this.playlists = playlists;
      if (playlists.length > 0) {
        safeSaveJson(CACHED_PLAYLISTS_KEY, playlists);
        this.errorMessage = null;
        if (Object.keys(this.downloadedIds).length > 0) {
          void this.syncDownloadedPlaylistsFromCache();
        }
      }
    } catch (err) {
      if (epoch !== this.sessionEpoch) return;
      if (this.playlists.length === 0) {
        this.playlists = safeLoadJson<PlaylistSummary[]>(CACHED_PLAYLISTS_KEY, []);
      }
      if (!offline && this.playlists.length === 0) {
        this.errorMessage = String(err);
      }
    }

    const remotePlayback = await getPlaybackState().catch(() => null);
    if (epoch !== this.sessionEpoch) return;
    if (remotePlayback?.track) {
      this.restoredFromDisk = false;
      this.playback = remotePlayback;
      this.syncVolumeState(remotePlayback.device?.volumePercent);
      this.recordTrackActivity(remotePlayback.track, this.lastContextUri, remotePlayback.progressMs);
    } else if (this.localEngine?.currentTrack) {
      this.restoredFromDisk = false;
      this.playback = {
        isPlaying: this.localEngine.isPlaying,
        progressMs: this.localEngine.positionMs,
        device: {
          id: "local-spox",
          name: this.localEngine.deviceName,
          deviceType: "Computer",
          isActive: true,
          volumePercent: this.localEngine.volumePercent,
        },
        track: this.localEngine.currentTrack,
      };
      this.syncVolumeState(this.localEngine.volumePercent);
      this.recordTrackActivity(
        this.localEngine.currentTrack,
        this.lastContextUri,
        this.localEngine.positionMs
      );
    } else {
      this.restoreLastPlaybackIfEmpty();
    }

    this.devices = await getDevices().catch(() => this.devices);
    this.cacheStats = await getCacheStats().catch(() => this.cacheStats);

    // Quietly preload ALL liked track IDs via zero-429 SpClient (~150ms) so heart icons
    // in playlists, albums, search, and player bar light up accurately right away.
    void getLikedTrackIds()
      .then((ids) => {
        if (epoch !== this.sessionEpoch || ids.length === 0) return;
        const map: Record<string, boolean> = { ...this.likedIds };
        for (const id of ids) map[id] = true;
        this.likedIds = map;
      })
      .catch(() => {});
  }

  /// Spotify gives the playlists in pages. They show up as they come.
  private async loadAllPlaylists(forceRefresh: boolean, epoch: number): Promise<PlaylistSummary[]> {
    const all: PlaylistSummary[] = [];
    const seen = new Set<string>();
    for (let offset = 0; offset < MAX_PLAYLISTS; offset += PLAYLIST_PAGE) {
      let page: PlaylistSummary[];
      try {
        page = await getUserPlaylists(PLAYLIST_PAGE, offset, forceRefresh);
      } catch (err) {
        if (offset === 0) throw err;
        // Better the longer list from before than one that ends in the middle.
        return this.playlists.length > all.length ? this.playlists : all;
      }
      if (epoch !== this.sessionEpoch || page.length === 0) break;
      all.push(...page.filter((p) => !seen.has(p.id) && seen.add(p.id)));
      if (all.length > this.playlists.length) this.playlists = [...all];
    }
    return all;
  }

  /// Tries the lists again that failed, for example without a connection.
  retryFailedLists() {
    for (const id of Object.keys(this.playlistErrors)) void this.loadPlaylistTracks(id);
    if (this.likedError) void this.loadLikedTracks(true);
  }

  async loadLikedTracks(forceRefresh = false) {
    if (this.likedLoadingMore) return;
    if (!forceRefresh && this.likedLoaded) return;
    const epoch = this.sessionEpoch;
    const withEngine = Boolean(this.localEngine?.running);
    this.likedLoadingMore = true;
    this.likedError = null;
    try {
      const page = await getLikedTracks(100, 0, forceRefresh);
      if (epoch !== this.sessionEpoch) return;
      this.likedNextOffset = page.nextOffset || page.items.length;
      this.likedTracks = page.items;
      this.likedTotal = page.total;
      this.likedHasMore = page.hasMore;
      this.likedLoaded = true;
      this.likedLoadedWithEngine = withEngine;
      const nextMap: Record<string, boolean> = { ...this.likedIds };
      for (const t of page.items) nextMap[t.id] = true;
      this.likedIds = nextMap;
      this.errorMessage = null;
      this.cacheStats = await getCacheStats().catch(() => this.cacheStats);

      // Quietly prefetch the 2nd batch right away so scrolling past 100 tracks feels instant.
      if (page.hasMore) {
        setTimeout(() => {
          if (
            epoch === this.sessionEpoch &&
            this.likedHasMore &&
            !this.likedLoadingMore &&
            this.likedTracks.length === page.items.length
          ) {
            void this.loadMoreLikedTracks();
          }
        }, 120);
      }
    } catch (err) {
      if (epoch !== this.sessionEpoch) return;
      // Not marked as loaded, so opening the page tries again.
      if (this.likedLoaded) this.errorMessage = String(err);
      else this.likedError = errorMessage(err);
    } finally {
      if (epoch === this.sessionEpoch) {
        this.likedLoadingMore = false;
      }
    }
  }

  async loadMoreLikedTracks() {
    if (this.likedLoadingMore || !this.likedHasMore) return;
    const epoch = this.sessionEpoch;
    this.likedLoadingMore = true;
    try {
      const offset = this.likedNextOffset;
      const page = await getLikedTracks(100, offset, false);
      if (epoch !== this.sessionEpoch) return;
      this.likedNextOffset = page.nextOffset || offset + page.items.length;
      const merged = dedupeTracks(this.likedTracks, page.items);
      this.likedTracks = merged;
      this.likedTotal = Math.max(page.total, merged.length);
      this.likedHasMore = page.hasMore && this.likedNextOffset > offset;
      const updated = { ...this.likedIds };
      for (const t of page.items) updated[t.id] = true;
      this.likedIds = updated;
    } catch {
      // keep existing items smoothly
    } finally {
      if (epoch === this.sessionEpoch) {
        this.likedLoadingMore = false;
      }
    }
  }

  async loadPlaylistTracks(playlistId: string, forceRefresh = false) {
    if (this.playlistMeta[playlistId]?.loadingMore) return;
    if (!forceRefresh && this.playlistTracks[playlistId]) return;
    const epoch = this.sessionEpoch;
    const withEngine = Boolean(this.localEngine?.running);
    const prevMeta = this.playlistMeta[playlistId];
    this.playlistMeta = {
      ...this.playlistMeta,
      [playlistId]: {
        total: prevMeta?.total ?? 0,
        nextOffset: prevMeta?.nextOffset ?? 0,
        hasMore: prevMeta?.hasMore ?? false,
        loadingMore: true,
      },
    };
    this.clearPlaylistError(playlistId);
    try {
      const page = await getPlaylistTracks(playlistId, 100, 0, forceRefresh);
      if (epoch !== this.sessionEpoch) return;
      this.playlistTracks = { ...this.playlistTracks, [playlistId]: page.items };
      this.playlistLoadedWithEngine = { ...this.playlistLoadedWithEngine, [playlistId]: withEngine };
      // Auto-register playlist in downloadedPlaylists if any of its tracks are already downloaded.
      const dlMatches = page.items.filter((t) => this.downloadedIds[t.id]);
      if (dlMatches.length > 0) {
        const plSummary = this.playlists.find((p) => p.id === playlistId);
        if (plSummary) {
          // This is only the first page. The whole list may be known from its download.
          const known = this.downloadedPlaylists[playlistId]?.trackIds ?? [];
          const snapshot: DownloadedPlaylistSnapshot = {
            id: plSummary.id,
            uri: plSummary.uri,
            name: plSummary.name,
            ownerName: plSummary.ownerName,
            imageUrl: plSummary.imageUrl,
            mosaicUrls: plSummary.mosaicUrls,
            trackIds:
              page.hasMore && known.length > page.items.length
                ? known
                : page.items.map((t) => t.id),
            updatedAt: Date.now(),
          };
          const next = { ...this.downloadedPlaylists, [playlistId]: snapshot };
          this.downloadedPlaylists = next;
          safeSaveJson(DOWNLOADED_PLAYLISTS_KEY, next);
        }
      }
      this.playlistMeta = {
        ...this.playlistMeta,
        [playlistId]: {
          total: page.total,
          nextOffset: page.nextOffset || page.items.length,
          hasMore: page.hasMore,
          loadingMore: false,
        },
      };
      this.cacheStats = await getCacheStats().catch(() => this.cacheStats);
    } catch (err) {
      if (epoch !== this.sessionEpoch) return;
      // Offline fallback: if this playlist has downloaded tracks, load them from local SQLite downloads!
      const snap = this.downloadedPlaylists[playlistId];
      let offlineTracks: TrackItem[] = [];
      if (snap && snap.trackIds.length > 0) {
        try {
          const dl = await getDownloadsState();
          const byId = new Map(dl.items.map((i) => [i.track.id, i.track]));
          offlineTracks = snap.trackIds
            .map((id) => byId.get(id))
            .filter((t): t is TrackItem => Boolean(t));
        } catch {
          // ignore
        }
      }
      if (offlineTracks.length > 0) {
        this.playlistTracks = { ...this.playlistTracks, [playlistId]: offlineTracks };
        this.playlistMeta = {
          ...this.playlistMeta,
          [playlistId]: {
            total: offlineTracks.length,
            nextOffset: offlineTracks.length,
            hasMore: false,
            loadingMore: false,
          },
        };
      } else {
        // An empty list here would claim that the playlist has no songs.
        if (!this.playlistTracks[playlistId]) {
          this.playlistErrors = {
            ...this.playlistErrors,
            [playlistId]: navigator.onLine ? errorMessage(err) : "İnternet bağlantısı yok.",
          };
        } else if (navigator.onLine) {
          this.errorMessage = String(err);
        }
        this.playlistMeta = {
          ...this.playlistMeta,
          [playlistId]: {
            total: prevMeta?.total ?? 0,
            nextOffset: prevMeta?.nextOffset ?? 0,
            hasMore: prevMeta?.hasMore ?? false,
            loadingMore: false,
          },
        };
      }
      this.playlistLoadedWithEngine = { ...this.playlistLoadedWithEngine, [playlistId]: withEngine };
    }
  }

  private clearPlaylistError(playlistId: string) {
    if (!(playlistId in this.playlistErrors)) return;
    const next = { ...this.playlistErrors };
    delete next[playlistId];
    this.playlistErrors = next;
  }

  async loadMorePlaylistTracks(playlistId: string) {
    const meta = this.playlistMeta[playlistId];
    if (!meta || meta.loadingMore || !meta.hasMore) return;
    const epoch = this.sessionEpoch;
    this.playlistMeta = {
      ...this.playlistMeta,
      [playlistId]: { ...meta, loadingMore: true },
    };
    try {
      const existing = this.playlistTracks[playlistId] ?? [];
      const page = await getPlaylistTracks(playlistId, 100, meta.nextOffset, false);
      if (epoch !== this.sessionEpoch) return;
      const nextOffset = page.nextOffset || meta.nextOffset + page.items.length;
      // A song may be in a playlist more than once.
      const merged = [...existing, ...page.items];
      this.playlistTracks = { ...this.playlistTracks, [playlistId]: merged };
      this.playlistMeta = {
        ...this.playlistMeta,
        [playlistId]: {
          total: Math.max(page.total, merged.length),
          nextOffset,
          hasMore: page.hasMore && nextOffset > meta.nextOffset,
          loadingMore: false,
        },
      };
    } catch {
      if (epoch !== this.sessionEpoch) return;
      const current = this.playlistMeta[playlistId];
      if (current) {
        this.playlistMeta = {
          ...this.playlistMeta,
          [playlistId]: { ...current, loadingMore: false },
        };
      }
    }
  }

  async search(query: string) {
    this.searchQuery = query;
    const seq = ++this.searchSeq;
    this.searchLink = null;
    const trimmed = query.trim();
    if (!trimmed) {
      this.searching = false;
      this.searchResults = { tracks: [], playlists: [], artists: [], albums: [], profiles: [] };
      return;
    }
    this.searching = true;
    this.errorMessage = null;
    try {
      if (hasSpotifyLink(trimmed)) {
        const link = await resolveSpotifyLink(trimmed);
        if (seq === this.searchSeq) this.searchLink = link;
        return;
      }
      const res = await searchSpotify(trimmed, 24);
      if (seq !== this.searchSeq) return;
      this.searchResults = res;
    } catch (err) {
      if (seq !== this.searchSeq) return;
      this.errorMessage = String(err);
    } finally {
      if (seq === this.searchSeq) {
        this.searching = false;
      }
    }
  }

  async searchPeople(query: string) {
    const seq = ++this.peopleSeq;
    const trimmed = query.trim();
    this.peopleError = null;
    if (trimmed.length < 2 || hasSpotifyLink(trimmed)) {
      this.people = [];
      this.searchingPeople = false;
      return;
    }
    this.searchingPeople = true;
    try {
      const people = await searchProfiles(trimmed);
      if (seq === this.peopleSeq) this.people = people;
    } catch (err) {
      if (seq !== this.peopleSeq) return;
      this.people = [];
      this.peopleError = errorMessage(err);
    } finally {
      if (seq === this.peopleSeq) this.searchingPeople = false;
    }
  }

  async refreshDevices() {
    if (!this.isAuthenticated) return;
    const epoch = this.sessionEpoch;
    try {
      const devices = await getDevices();
      if (epoch === this.sessionEpoch) {
        this.devices = devices;
      }
    } catch {
      // silent
    }
  }

  async refreshPlayback({ force = false } = {}) {
    if (!this.isAuthenticated) return;
    const player = this.controlledPlayer;
    if (player && this.playback && !force) {
      if (player.positionMs !== null && performance.now() >= this.seekGuardUntil) {
        this.playback.progressMs = player.positionMs;
      }
      return;
    }
    const epoch = this.sessionEpoch;
    try {
      const playback = await getPlaybackState();
      if (epoch !== this.sessionEpoch) return;
      if (playback) {
        this.restoredFromDisk = false;
        this.playback = playback;
        this.syncVolumeState(playback.device?.volumePercent);
      } else if (
        this.playback &&
        !this.localEngine?.isPlaying &&
        performance.now() - this.playRequestedAt > PLAY_SETTLE_MS
      ) {
        // No device is active any more, wherever the song played before.
        this.keepSongForLater();
      }
    } catch {
      // silent background refresh
    }
  }

  async playTrack(track: TrackItem, contextUri?: string, positionMs = 0) {
    this.errorMessage = null;
    this.restoredFromDisk = false;
    this.lastContextUri = contextUri ?? null;
    this.lastPlayIntent = { trackUri: track.uri, contextUri };
    this.playRequestedAt = performance.now();
    this.recordTrackActivity(track, contextUri, positionMs);
    const activeDev = this.playback?.device ?? null;
    const isRemoteDevice = this.remoteDeviceId !== null;
    const player = isRemoteDevice ? null : this.officialPlayer;
    // Instant 0ms optimistic UI update for the bottom player bar & progress track.
    this.seekGuardUntil = performance.now() + 1200;
    this.playback = {
      isPlaying: true,
      progressMs: positionMs,
      device: isRemoteDevice && activeDev
        ? activeDev
        : {
            id: player ? (player.deviceId ?? OFFICIAL_PLACEHOLDER_ID) : "local-spox",
            name: player?.name ?? this.localEngine?.deviceName ?? "Spox",
            deviceType: "Computer",
            isActive: true,
            volumePercent: this.muted ? 0 : this.lastVolume,
          },
      track,
    };
    try {
      if (isRemoteDevice && activeDev?.id) {
        await playOnDevice({
          deviceId: activeDev.id,
          contextUri,
          uris: contextUri ? undefined : [track.uri],
          offsetUri: contextUri ? track.uri : undefined,
          positionMs: positionMs || undefined,
        });
        this.queueVersion += 1;
        return;
      }
      if (player) {
        const devId = await this.ensureOfficialReady();
        if (!devId) {
          this.parkSong(positionMs);
          throw new Error(this.officialError ?? "Ses motoru başlatılamadı.");
        }
        await playOnDevice({
          deviceId: devId,
          contextUri,
          uris: contextUri ? undefined : [track.uri],
          offsetUri: contextUri ? track.uri : undefined,
          positionMs,
        });
        if (player === soloistEngine) void this.checkSoloistPlays();
        this.queueVersion += 1;
        return;
      }
      await playSpotify({
        contextUri,
        trackUri: track.uri,
        positionMs,
      });
      await this.refreshPlayback();
      this.queueVersion += 1;
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async playContext(contextUri: string | undefined, shuffled: boolean) {
    if (!contextUri) return;
    this.errorMessage = null;
    this.lastContextUri = contextUri;
    this.lastPlayIntent = { contextUri, shuffled };
    this.playRequestedAt = performance.now();
    try {
      const wasShuffled = this.shuffle;
      this.shuffle = shuffled;
      const remote = this.remoteDeviceId;
      if (remote || this.officialPlayer) {
        const devId = remote ?? (await this.ensureOfficialReady());
        if (!devId) throw new Error(this.officialError ?? "Ses motoru başlatılamadı.");
        await playOnDevice({ deviceId: devId, contextUri });
        this.restoredFromDisk = false;
        // The device keeps its own setting, so turning it off needs telling as well.
        if (shuffled !== wasShuffled || shuffled) {
          void this.applyShuffle(shuffled).catch(() => {});
        }
        this.queueVersion += 1;
        return;
      }
      await playSpotify({ contextUri, shuffle: shuffled });
      await this.refreshPlayback();
      this.queueVersion += 1;
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  /// No device holds the song on screen, so there is nothing to resume or to seek in.
  private get songIsOnlyOnScreen(): boolean {
    if (!this.playback?.track) return false;
    return (
      this.restoredFromDisk ||
      (this.audioEngineMode === "native" &&
        this.playback.device?.id === "local-spox" &&
        this.localEngine?.connection === "connected" &&
        !this.localEngine.currentTrackUri)
    );
  }

  /// Plays the song on screen again when the engine no longer holds it: after a restart of the
  /// app, or after a reconnect that could not resume. A plain "resume" has no device to go to then.
  private async resumeRestoredTrack(): Promise<boolean> {
    // The mini player does not know the list the song came from. Rust does.
    if (this.isMiniWindow && this.audioEngineMode === "native") return false;
    if (!this.songIsOnlyOnScreen || !this.playback?.track) return false;
    const savedTrack = this.playback.track;
    const savedPos = this.playback.progressMs;
    const savedCtx = this.lastContextUri ?? undefined;
    const inMiddle = savedPos > 2000 && savedPos < Math.max(0, savedTrack.durationMs - 2000);
    await this.playTrack(savedTrack, savedCtx, inMiddle ? savedPos : 0);
    return true;
  }

  private async resumeHere() {
    const pb = this.playback;
    this.playRequestedAt = performance.now();
    await playSpotify({
      onScreen: pb?.track
        ? {
            trackUri: pb.track.uri,
            contextUri: this.lastContextUri,
            positionMs: Math.max(0, Math.round(pb.progressMs)),
          }
        : undefined,
    });
  }

  async playExplicit() {
    this.errorMessage = null;
    if (await this.resumeRestoredTrack()) return;
    const prev = this.playback?.isPlaying;
    if (this.playback) this.playback = { ...this.playback, isPlaying: true };
    try {
      const player = this.controlledPlayer;
      if (player) {
        await player.resume();
        return;
      }
      await this.resumeHere();
      await this.refreshPlayback();
    } catch (err) {
      if (this.playback && prev !== undefined) this.playback = { ...this.playback, isPlaying: prev };
      this.errorMessage = String(err);
    }
  }

  async pauseExplicit() {
    this.errorMessage = null;
    const prev = this.playback?.isPlaying;
    if (this.playback) {
      this.playback = { ...this.playback, isPlaying: false };
      if (this.playback.track) {
        this.persistLastPlayback(this.playback.track, this.playback.progressMs, true);
      }
    }
    try {
      const player = this.controlledPlayer;
      if (player) {
        await player.pause();
        return;
      }
      await pauseSpotify();
      await this.refreshPlayback();
    } catch (err) {
      if (this.playback && prev !== undefined) this.playback = { ...this.playback, isPlaying: prev };
      this.errorMessage = String(err);
    }
  }

  async togglePlayPause() {
    this.errorMessage = null;
    const wasPlaying = Boolean(this.playback?.isPlaying);
    if (!wasPlaying && (await this.resumeRestoredTrack())) return;
    if (this.playback) {
      this.playback = { ...this.playback, isPlaying: !wasPlaying };
      if (wasPlaying && this.playback.track) {
        this.persistLastPlayback(this.playback.track, this.playback.progressMs, true);
      }
    }
    try {
      const player = this.controlledPlayer;
      if (player) {
        await player.togglePlay();
        return;
      }
      if (wasPlaying) {
        await pauseSpotify();
      } else {
        await this.resumeHere();
      }
      await this.refreshPlayback();
    } catch (err) {
      if (this.playback) this.playback = { ...this.playback, isPlaying: wasPlaying };
      this.errorMessage = String(err);
    }
  }

  async next() {
    try {
      if (!(await this.wakePlayer())) return;
      const player = this.controlledPlayer;
      if (player) {
        await player.next();
        return;
      }
      await nextTrack();
      await this.refreshPlayback();
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async previous() {
    try {
      if (!(await this.wakePlayer())) return;
      const player = this.controlledPlayer;
      if (player) {
        await player.previous();
        return;
      }
      await previousTrack();
      await this.refreshPlayback();
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  private async applyShuffle(enabled: boolean) {
    const player = this.controlledPlayer;
    await (player?.setShuffle ? player.setShuffle(enabled) : setShuffle(enabled));
  }

  async toggleShuffle() {
    const next = !this.shuffle;
    this.shuffle = next;
    try {
      await this.applyShuffle(next);
      this.showToast(next ? "Karıştır açık" : "Karıştır kapalı");
    } catch (err) {
      this.shuffle = !next;
      this.errorMessage = String(err);
    }
  }

  async cycleRepeat() {
    const order: RepeatMode[] = ["off", "context", "track"];
    const next = order[(order.indexOf(this.repeatMode) + 1) % order.length];
    const prev = this.repeatMode;
    this.repeatMode = next;
    try {
      const player = this.controlledPlayer;
      await (player?.setRepeat ? player.setRepeat(next) : setRepeat(next));
      const label =
        next === "track" ? "Tek parça tekrarı" : next === "context" ? "Liste tekrarı" : "Tekrar kapalı";
      this.showToast(label);
    } catch (err) {
      this.repeatMode = prev;
      this.errorMessage = String(err);
    }
  }

  /// `remember: false` is for a volume that only passes by, such as a fade of an official player.
  async changeVolume(percent: number, { remember = true } = {}) {
    const clamped = Math.max(0, Math.min(100, Math.round(percent)));
    const prevMuted = this.muted;
    const prevLast = this.lastVolume;
    const prevDeviceVol = this.playback?.device?.volumePercent;
    const prevEngineVol = this.localEngine?.volumePercent;
    const seq = ++this.volumeSeq;
    this.volumeGuardUntil = performance.now() + 900;
    if (remember) this.volumePicks += 1;

    // Optimistic synchronous update prevents rapid wheel nudges from reading stale volume.
    if (clamped > 0) {
      this.lastVolume = clamped;
      this.muted = false;
    } else {
      this.muted = true;
    }
    if (remember) {
      try {
        if (clamped > 0) localStorage.setItem("spox:volume", String(clamped));
        localStorage.setItem("spox:muted", clamped === 0 ? "1" : "0");
      } catch {
        // ignore
      }
    }
    if (this.playback?.device) {
      this.playback.device.volumePercent = clamped;
    }
    if (this.localEngine) {
      this.localEngine.volumePercent = clamped;
    }

    try {
      const player = this.controlledPlayer;
      if (player) {
        await player.setVolume(clamped);
        return;
      }
      await setVolume(clamped);
    } catch (err) {
      if (seq !== this.volumeSeq) return;
      this.muted = prevMuted;
      this.lastVolume = prevLast;
      if (this.playback?.device && prevDeviceVol !== undefined) {
        this.playback.device.volumePercent = prevDeviceVol;
      }
      if (this.localEngine && prevEngineVol !== undefined) {
        this.localEngine.volumePercent = prevEngineVol;
      }
      this.errorMessage = String(err);
    }
  }

  async toggleMute() {
    if (this.muted) {
      await this.changeVolume(this.lastVolume || 70);
    } else {
      const current = this.lastVolume || 70;
      if (current > 0) this.lastVolume = current;
      await this.changeVolume(0);
    }
  }

  async nudgeVolume(delta: number) {
    const current = this.muted ? 0 : this.lastVolume;
    await this.changeVolume(current + delta);
  }

  async toggleLikeTrack(track: TrackItem) {
    if (this.pendingLikes.has(track.id)) return;
    this.pendingLikes.add(track.id);
    const currentlyLiked = this.isTrackLiked(track.id);
    this.likedIds = { ...this.likedIds, [track.id]: !currentlyLiked };
    try {
      if (currentlyLiked) {
        await removeSavedTrack(track.id);
        this.likedTracks = this.likedTracks.filter((t) => t.id !== track.id);
        this.likedTotal = Math.max(0, this.likedTotal - 1);
        this.likedNextOffset = Math.max(0, this.likedNextOffset - 1);
        this.showToast("Beğenilenlerden çıkarıldı");
      } else {
        await saveTrack(track.id);
        this.likedTracks = [track, ...this.likedTracks.filter((t) => t.id !== track.id)];
        this.likedTotal += 1;
        this.likedNextOffset += 1;
        this.showToast("Beğenilenlere eklendi");
      }
      try {
        localStorage.setItem(
          "spox:likeSync",
          JSON.stringify({ track, liked: !currentlyLiked, ts: Date.now() })
        );
      } catch {
        // ignore storage quota
      }
    } catch (err) {
      this.likedIds = { ...this.likedIds, [track.id]: currentlyLiked };
      this.errorMessage = String(err);
    } finally {
      this.pendingLikes.delete(track.id);
    }
  }

  /// The other window liked or unliked a song. `message` is what it wrote to the storage.
  applyLikeSync(message: string) {
    let track: TrackItem | undefined;
    let liked: boolean | undefined;
    try {
      ({ track, liked } = JSON.parse(message) as { track?: TrackItem; liked?: boolean });
    } catch {
      return;
    }
    if (!track?.id || typeof liked !== "boolean") return;
    const { id } = track;
    this.likedIds = { ...this.likedIds, [id]: liked };
    if (!this.likedLoaded) return;
    const others = this.likedTracks.filter((t) => t.id !== id);
    const change = Number(liked) - Number(others.length < this.likedTracks.length);
    this.likedTracks = liked ? [track, ...others] : others;
    this.likedTotal = Math.max(0, this.likedTotal + change);
    this.likedNextOffset = Math.max(0, this.likedNextOffset + change);
  }

  async enqueueTrack(track: TrackItem) {
    try {
      const player = this.controlledPlayer;
      await (player?.addToQueue ? player.addToQueue(track.uri) : addToQueue(track.uri));
      this.queueVersion += 1;
      this.showToast(`Sıraya eklendi: ${track.name}`);
    } catch (err) {
      this.showToast(`Sıraya eklenemedi: ${errorMessage(err)}`);
    }
  }

  async startRadioForSeed(seedUri: string, label: string) {
    this.errorMessage = null;
    this.showToast(`"${label}" radyosu hazırlanıyor...`);
    try {
      // The radio belongs to no list. Set first, because the first song is noted down with it.
      this.lastContextUri = null;
      const usesOfficial = this.officialPlayer !== null;
      const tracks = await startRadio(seedUri, !usesOfficial);
      if (tracks.length === 0) {
        this.showToast("Benzer parça bulunamadı");
        return;
      }
      if (usesOfficial) {
        const devId = await this.ensureOfficialReady();
        if (!devId) throw new Error(this.officialError ?? "Ses motoru başlatılamadı.");
        await playOnDevice({
          deviceId: devId,
          uris: tracks.map((t) => t.uri),
        });
      } else {
        await this.refreshPlayback();
      }
      this.queueVersion += 1;
      this.showToast(`"${label}" radyosu başladı (${tracks.length} parça)`);
    } catch (err) {
      this.showToast(`Radyo başlatılamadı: ${String(err)}`);
    }
  }

  /// Runs one change to a playlist after the ones before it are through.
  private editList<T>(job: () => Promise<T>): Promise<T> {
    const result = this.listEdits.then(job, job);
    this.listEdits = result.catch(() => {});
    return result;
  }

  /// Keeps the counts right after a song was put in (1) or taken out (-1).
  private countPlaylistSong(playlistId: string, change: 1 | -1, atEnd = false) {
    const meta = this.playlistMeta[playlistId];
    if (meta) {
      this.playlistMeta = {
        ...this.playlistMeta,
        [playlistId]: {
          ...meta,
          total: Math.max(0, meta.total + change),
          nextOffset: atEnd && meta.hasMore ? meta.nextOffset : Math.max(0, meta.nextOffset + change),
        },
      };
    }
    this.playlists = this.playlists.map((p) =>
      p.id === playlistId ? { ...p, trackCount: Math.max(0, p.trackCount + change) } : p
    );
    safeSaveJson(CACHED_PLAYLISTS_KEY, this.playlists);
  }

  async addToPlaylist(
    playlistId: string,
    playlistName: string,
    track: TrackItem,
    allowRepeat = false
  ) {
    try {
      const added = await this.editList(() =>
        addTrackToPlaylist(playlistId, track.uri, { allowRepeat })
      );
      if (!added) {
        this.showToast(`"${track.name}" zaten "${playlistName}" listesinde`, {
          label: "Yine de ekle",
          run: () => void this.addToPlaylist(playlistId, playlistName, track, true),
        });
        return;
      }
      const loaded = this.playlistTracks[playlistId];
      // Append immediately if all pages are loaded so the open list reflects the addition.
      if (loaded && !this.playlistMeta[playlistId]?.hasMore) {
        const mine = { ...track, addedBy: this.user?.displayName, addedById: this.user?.id };
        this.playlistTracks = { ...this.playlistTracks, [playlistId]: [...loaded, mine] };
      }
      this.countPlaylistSong(playlistId, 1, true);
      this.showToast(`"${playlistName}" listesine eklendi`);
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  /// `index` is the row of the song. The same song may be in the list again.
  async removeFromPlaylist(playlistId: string, track: TrackItem, index: number) {
    try {
      const place = await this.editList(() =>
        removeTrackFromPlaylist(playlistId, track.uri, index)
      );
      const loaded = this.playlistTracks[playlistId] ?? [];
      const row = loaded[index]?.uri === track.uri ? index : loaded.findIndex((t) => t.uri === track.uri);
      this.playlistTracks = {
        ...this.playlistTracks,
        [playlistId]: loaded.filter((_, i) => i !== row),
      };
      this.countPlaylistSong(playlistId, -1);
      this.showToast(`Listeden çıkarıldı: ${track.name}`, {
        label: "Geri al",
        run: () => void this.putBackIntoPlaylist(playlistId, track, row, place),
      });
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  private async putBackIntoPlaylist(
    playlistId: string,
    track: TrackItem,
    row: number,
    position: number
  ) {
    try {
      await this.editList(() =>
        addTrackToPlaylist(playlistId, track.uri, { position, allowRepeat: true })
      );
      const loaded = this.playlistTracks[playlistId];
      if (loaded) {
        this.playlistTracks = {
          ...this.playlistTracks,
          [playlistId]: [...loaded.slice(0, row), track, ...loaded.slice(row)],
        };
      }
      this.countPlaylistSong(playlistId, 1);
      this.showToast(`Listeye geri kondu: ${track.name}`);
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async createUserPlaylist(name: string, description: string, isPublic: boolean) {
    const created = await createPlaylist(name, description, isPublic);
    this.playlists = [created, ...this.playlists];
    this.showToast(`"${created.name}" oluşturuldu`);
    return created;
  }

  async editUserPlaylist(
    playlistId: string,
    name: string,
    description: string,
    isPublic?: boolean
  ) {
    await updatePlaylistDetails(playlistId, name, description, isPublic);
    this.playlists = this.playlists.map((p) =>
      p.id === playlistId ? { ...p, name, description } : p
    );
    this.showToast(
      isPublic === undefined
        ? "Çalma listesi güncellendi"
        : isPublic
          ? "Çalma listesi güncellendi (Herkese Açık)"
          : "Çalma listesi güncellendi (Gizli)"
    );
  }

  /// Shows a playlist in the library before Spotify's own list has it.
  addPlaylistToList(playlist: PlaylistSummary) {
    if (this.playlists.some((p) => p.id === playlist.id)) return;
    this.playlists = [playlist, ...this.playlists];
    safeSaveJson(CACHED_PLAYLISTS_KEY, this.playlists);
  }

  /// `image` is a data URL, or null to go back to the cover Spotify makes from the songs.
  async setPlaylistCover(playlistId: string, image: string | null) {
    let imageUrl: string | null = null;
    if (image) imageUrl = await uploadPlaylistCover(playlistId, image);
    else await removePlaylistCover(playlistId);
    // Shown right away: Spotify's list takes a moment to carry the new cover.
    const shown = image ? (imageUrl ?? image) : null;
    this.playlists = this.playlists.map((p) =>
      p.id === playlistId ? { ...p, imageUrl: shown, mosaicUrls: [] } : p
    );
    if (!image || imageUrl) safeSaveJson(CACHED_PLAYLISTS_KEY, this.playlists);
    tabsStore.setPlaylistTabCover(playlistId, image ? imageUrl : null);
    this.showToast(image ? "Kapak fotoğrafı güncellendi" : "Kapak fotoğrafı kaldırıldı");
  }

  async togglePlaylistCollaborative(playlistId: string, collaborative: boolean) {
    try {
      await setPlaylistCollaborative(playlistId, collaborative);
      this.playlists = this.playlists.map((p) =>
        p.id === playlistId ? { ...p, collaborative } : p
      );
      this.showToast(
        collaborative
          ? "Liste katkıya açıldı (Ortak Çalma Listesi)"
          : "Ortak çalma listesi kapatıldı"
      );
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async reorderPlaylistTrack(playlistId: string, fromIndex: number, toIndex: number) {
    const existing = this.playlistTracks[playlistId];
    if (!existing || fromIndex === toIndex || toIndex < 0 || toIndex >= existing.length) return;
    const next = [...existing];
    const [moved] = next.splice(fromIndex, 1);
    next.splice(toIndex, 0, moved);
    this.playlistTracks = { ...this.playlistTracks, [playlistId]: next };
    const target = existing[toIndex].uri;
    try {
      await this.editList(() =>
        movePlaylistTrack(playlistId, moved.uri, fromIndex, target, toIndex)
      );
    } catch (err) {
      // Other changes may have followed, so the real order comes from Spotify.
      await this.loadPlaylistTracks(playlistId, true);
      this.errorMessage = String(err);
    }
  }

  async copyShareLink(url: string, label = "Bağlantı") {
    try {
      await navigator.clipboard.writeText(url);
      this.showToast(`${label} bağlantısı kopyalandı`);
    } catch {
      this.showToast("Bağlantı kopyalanamadı");
    }
  }

  async selectDevice(deviceId: string) {
    try {
      await transferPlayback(deviceId, true);
      await this.refreshPlayback();
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async purgeCache() {
    this.sessionEpoch += 1;
    try {
      await clearCache();
      this.playlistTracks = {};
      this.playlistMeta = {};
      this.playlistLoadedWithEngine = {};
      this.likedTracks = [];
      this.likedTotal = 0;
      this.likedHasMore = false;
      this.likedLoaded = false;
      this.likedLoadedWithEngine = false;
      // Loads that were running do not count any more and cannot clear these themselves.
      this.likedLoadingMore = false;
      this.playlistErrors = {};
      this.listsVersion += 1;
      this.cacheStats = await getCacheStats();
      this.showToast("Önbellek temizlendi");
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async startLocalAudio() {
    this.localEngineBusy = true;
    try {
      this.localEngine = await startLocalEngine();
    } catch (err) {
      if (this.localEngine) {
        this.localEngine.lastError = String(err);
      }
    } finally {
      this.localEngineBusy = false;
    }
  }

  async stopLocalAudio() {
    this.localEngineBusy = true;
    try {
      await stopLocalEngine();
      this.localEngine = await getLocalEngineStatus();
      if (this.playback?.device?.id === "local-spox") {
        this.playback = null;
      }
    } catch (err) {
      this.errorMessage = String(err);
    } finally {
      this.localEngineBusy = false;
    }
  }

  async restartLocalAudio() {
    this.localEngineBusy = true;
    this.errorMessage = null;
    try {
      await stopLocalEngine();
      this.localEngine = await startLocalEngine();
      this.showToast("Ses motoru yeniden başlatıldı");
    } catch (err) {
      this.errorMessage = String(err);
      if (this.localEngine) {
        this.localEngine.lastError = String(err);
      }
    } finally {
      this.localEngineBusy = false;
    }
  }

  async activateLocalAudio() {
    try {
      if (!this.localEngine?.running) {
        await this.startLocalAudio();
      }
      await activateLocalEngine();
      await this.refreshPlayback();
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async seekTo(positionMs: number) {
    const clamped = Math.max(0, Math.round(positionMs));
    this.seekGuardUntil = performance.now() + 1500;
    if (this.playback) {
      this.playback.progressMs = clamped;
    }
    if (this.songIsOnlyOnScreen && this.playback?.track) {
      // Play starts it from here. The list is known to the main window only.
      if (!this.isMiniWindow) this.persistLastPlayback(this.playback.track, clamped, true);
      return;
    }
    try {
      const player = this.controlledPlayer;
      if (player) {
        await player.seek(clamped);
        return;
      }
      await seekLocal(clamped);
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  /**
   * Release inactive JS-heap caches (unviewed playlist track arrays & stale search results)
   * without touching active playback, liked track IDs, or currently visible views.
   */
  pruneInactiveMemory(keepPlaylistIds: Set<string>, keepSearch: boolean): number {
    let evicted = 0;
    const nextTracks: Record<string, TrackItem[]> = {};
    const nextMeta: Record<string, PlaylistPageMeta> = {};
    const nextEngine: Record<string, boolean> = {};

    for (const pid of Object.keys(this.playlistTracks)) {
      // A download still loads the rest of its list.
      if (keepPlaylistIds.has(pid) || this.downloadingLists[pid]) {
        nextTracks[pid] = this.playlistTracks[pid];
        if (this.playlistMeta[pid]) nextMeta[pid] = this.playlistMeta[pid];
        if (this.playlistLoadedWithEngine[pid] !== undefined) {
          nextEngine[pid] = this.playlistLoadedWithEngine[pid];
        }
      } else {
        evicted += 1;
      }
    }

    if (evicted > 0) {
      this.playlistTracks = nextTracks;
      this.playlistMeta = nextMeta;
      this.playlistLoadedWithEngine = nextEngine;
    }

    if (
      !keepSearch &&
      (this.searchResults.tracks.length > 0 ||
        this.searchResults.playlists.length > 0 ||
        this.searchResults.artists.length > 0 ||
        this.searchResults.albums.length > 0 ||
        (this.searchResults.profiles?.length ?? 0) > 0)
    ) {
      this.searchResults = { tracks: [], playlists: [], artists: [], albums: [], profiles: [] };
      evicted += 1;
    }

    return evicted;
  }
}

export const spotifyStore = new SpotifyStore();
