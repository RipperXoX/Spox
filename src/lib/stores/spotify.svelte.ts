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
  getUserPlaylists,
  listenDownloadProgress,
  listenLocalPlayerEvents,
  loginSpotify,
  logoutSpotify,
  nextTrack,
  pauseSpotify,
  playOnDevice,
  playSpotify,
  previousTrack,
  removeSavedTrack,
  removeTrackFromPlaylist,
  saveTrack,
  searchSpotify,
  seekLocal,
  setRepeat,
  setShuffle,
  fadeVolume,
  setVolume,
  startLocalEngine,
  startRadio,
  stopDownloads,
  stopLocalEngine,
  transferPlayback,
  movePlaylistTrack,
  setPlaylistCollaborative,
  updatePlaylistDetails,
  type AuthStatus,
  type CacheStats,
  type DownloadProgressPayload,
  type LocalEngineStatus,
  type PlaybackState,
  type PlaylistSummary,
  type RepeatMode,
  type SearchResults,
  type SpotifyDevice,
  type SpotifyUser,
  type TrackItem,
  getSoloistStatus,
  type SoloistStatus,
} from "../ipc/commands";
import { appState } from "./app.svelte";
import { tabsStore } from "./tabs.svelte";
import type { OfficialPlayer } from "../audio/officialPlayer";
import { soloistEngine } from "../audio/soloist";
import { webSdkEngine } from "../audio/webSdk";
import { WEB_SDK_SUPPORTED } from "../platform";

/// The local engine, or one of Spotify's own players: the DRM player and Soloist.
export type AudioEngineMode = "native" | "web-sdk" | "soloist";

const AUDIO_ENGINE_MODE_KEY = "spox:audioEngineMode";

function loadAudioEngineMode(): AudioEngineMode {
  const saved = typeof localStorage !== "undefined" ? localStorage.getItem(AUDIO_ENGINE_MODE_KEY) : null;
  return saved === "web-sdk" || saved === "soloist" ? saved : "native";
}

/// A paused DRM player is closed after this long, to give its memory back.
const DRM_IDLE_MS = 5 * 60_000;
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

interface PlaylistPageMeta {
  total: number;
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

  searchQuery = $state("");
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

  private toastTimer: ReturnType<typeof setTimeout> | null = null;
  private unlistenLocal: (() => void) | null = null;
  private searchSeq = 0;
  private sessionEpoch = 0;
  private pendingLikes = new Set<string>();
  private seekGuardUntil = 0;
  private volumeGuardUntil = 0;
  private volumeSeq = 0;
  private sleepTimerHandle: ReturnType<typeof setTimeout> | null = null;
  private sleepTickHandle: ReturnType<typeof setInterval> | null = null;
  sleepTimerEndsAt = $state<number | null>(null);
  sleepTimerRemainingMin = $state<number>(0);

  setSleepTimer(minutes: number | null) {
    if (this.sleepTimerHandle) {
      clearTimeout(this.sleepTimerHandle);
      this.sleepTimerHandle = null;
    }
    if (this.sleepTickHandle) {
      clearInterval(this.sleepTickHandle);
      this.sleepTickHandle = null;
    }
    if (!minutes || minutes <= 0) {
      this.sleepTimerEndsAt = null;
      this.sleepTimerRemainingMin = 0;
      this.showToast("Uyku zamanlayıcısı kapatıldı");
      return;
    }
    const ms = minutes * 60_000;
    this.sleepTimerEndsAt = Date.now() + ms;
    this.sleepTimerRemainingMin = minutes;
    this.showToast(`Uyku zamanlayıcısı: ${minutes} dk`);
    this.sleepTickHandle = setInterval(() => {
      if (!this.sleepTimerEndsAt) return;
      const left = Math.max(0, Math.ceil((this.sleepTimerEndsAt - Date.now()) / 60_000));
      this.sleepTimerRemainingMin = left;
    }, 30_000);
    this.sleepTimerHandle = setTimeout(() => {
      this.sleepTimerEndsAt = null;
      this.sleepTimerRemainingMin = 0;
      if (this.sleepTickHandle) {
        clearInterval(this.sleepTickHandle);
        this.sleepTickHandle = null;
      }
      this.sleepTimerHandle = null;
      void this.pauseExplicit();
      this.showToast("Uyku zamanlayıcısı doldu — oynatma duraklatıldı");
    }, ms);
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

  /// Next and previous need the song loaded first when the official player was unloaded.
  /// Returns false when it could not start.
  private async wakeOfficial(): Promise<boolean> {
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
      this.officialError = "Uyumlu (Resmi DRM) mod macOS'ta çalışmaz.";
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

  showToast(message: string) {
    this.toastMessage = message;
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => {
      this.toastMessage = null;
    }, 2200);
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
      const before = this.playlistTracks[playlistId]?.length ?? 0;
      await this.loadMorePlaylistTracks(playlistId);
      if ((this.playlistTracks[playlistId]?.length ?? 0) <= before) break;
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
        if (this.playback?.device?.id === "local-spox" && !this.restoredFromDisk) {
          this.playback = null;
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
      ? "Uyumlu (Resmi DRM) mod macOS'ta, Soloist da Intel Mac'lerde çalışmadığı için parça çalınamıyor."
      : this.soloist.installed
        ? "Ayarlar'dan ses motoru olarak Soloist'i seçersen çalar."
        : "Ayarlar'dan Soloist'i kurarsan müziği onunla çalabilirsin.";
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
    this.errorMessage = "Soloist şarkıyı başlatamadı. Yeniden dene veya Ayarlar'dan başka bir ses motoru seç.";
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
          ? "Soloist'in süresi doldu. Ayarlar'dan yenisini kur."
          : `Soloist'in süresi ${days} gün sonra doluyor. Ayarlar'dan yenisini kur.`
      );
    }
    await this.ensureOfficialReady();
  }

  /// Plays through Spotify's own DRM player until the app restarts.
  private async fallBackToWebSdk(trackUri: string | null) {
    this.autoFallbackInFlight = true;
    this.showToast("Uyumlu Ses Motoru (Resmi DRM) bu oturum için etkinleştiriliyor...");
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
      const playlists = await getUserPlaylists(100, 0, forceRefresh);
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

  async loadLikedTracks(forceRefresh = false) {
    if (this.likedLoadingMore) return;
    if (!forceRefresh && this.likedLoaded) return;
    const epoch = this.sessionEpoch;
    const withEngine = Boolean(this.localEngine?.running);
    this.likedLoadingMore = true;
    try {
      const page = await getLikedTracks(100, 0, forceRefresh);
      if (epoch !== this.sessionEpoch) return;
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
      this.likedLoaded = true;
      this.likedLoadedWithEngine = withEngine;
      this.errorMessage = String(err);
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
      const offset = this.likedTracks.length;
      const page = await getLikedTracks(100, offset, false);
      if (epoch !== this.sessionEpoch) return;
      const merged = dedupeTracks(this.likedTracks, page.items);
      this.likedTracks = merged;
      this.likedTotal = Math.max(page.total, merged.length);
      this.likedHasMore = page.hasMore && page.items.length > 0;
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
        hasMore: prevMeta?.hasMore ?? false,
        loadingMore: true,
      },
    };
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
            hasMore: false,
            loadingMore: false,
          },
        };
      } else {
        if (!this.playlistTracks[playlistId]) {
          this.playlistTracks = { ...this.playlistTracks, [playlistId]: [] };
        }
        const isOfflineNow = typeof navigator !== "undefined" && !navigator.onLine;
        if (!isOfflineNow) {
          this.errorMessage = String(err);
        }
        this.playlistMeta = {
          ...this.playlistMeta,
          [playlistId]: {
            total: prevMeta?.total ?? 0,
            hasMore: prevMeta?.hasMore ?? false,
            loadingMore: false,
          },
        };
      }
      this.playlistLoadedWithEngine = { ...this.playlistLoadedWithEngine, [playlistId]: withEngine };
    }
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
      const page = await getPlaylistTracks(playlistId, 100, existing.length, false);
      if (epoch !== this.sessionEpoch) return;
      const merged = dedupeTracks(existing, page.items);
      this.playlistTracks = { ...this.playlistTracks, [playlistId]: merged };
      this.playlistMeta = {
        ...this.playlistMeta,
        [playlistId]: {
          total: Math.max(page.total, merged.length),
          hasMore: page.hasMore && page.items.length > 0,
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
    const trimmed = query.trim();
    if (!trimmed) {
      this.searching = false;
      this.searchResults = { tracks: [], playlists: [], artists: [], albums: [], profiles: [] };
      return;
    }
    this.searching = true;
    this.errorMessage = null;
    try {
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
        this.playback = playback;
        this.syncVolumeState(playback.device?.volumePercent);
      } else if (this.playback && !this.localEngine?.isPlaying) {
        this.playback = { ...this.playback, isPlaying: false };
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
    this.recordTrackActivity(track, contextUri, positionMs);
    const activeDev = this.playback?.device ?? null;
    const isRemoteDevice = Boolean(
      activeDev?.id && activeDev.id !== "local-spox" && !this.isOfficialDevice(activeDev.id)
    );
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
    try {
      this.shuffle = shuffled;
      if (this.officialPlayer) {
        const devId = await this.ensureOfficialReady();
        if (!devId) throw new Error(this.officialError ?? "Ses motoru başlatılamadı.");
        await playOnDevice({ deviceId: devId, contextUri });
        if (shuffled) {
          void this.applyShuffle(true).catch(() => {});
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

  /// Plays the song on screen again when the engine no longer holds it: after a restart of the
  /// app, or after a reconnect that could not resume. A plain "resume" has no device to go to then.
  private async resumeRestoredTrack(): Promise<boolean> {
    const lostByEngine =
      this.audioEngineMode === "native" &&
      this.playback?.device?.id === "local-spox" &&
      this.localEngine?.connection === "connected" &&
      !this.localEngine.currentTrackUri;
    if (!(this.restoredFromDisk || lostByEngine) || !this.playback?.track) return false;
    const savedTrack = this.playback.track;
    const savedPos = this.playback.progressMs;
    const savedCtx = this.lastContextUri ?? undefined;
    const inMiddle = savedPos > 2000 && savedPos < Math.max(0, savedTrack.durationMs - 2000);
    await this.playTrack(savedTrack, savedCtx, inMiddle ? savedPos : 0);
    return true;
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
      await playSpotify();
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
        await playSpotify();
      }
      await this.refreshPlayback();
    } catch (err) {
      if (this.playback) this.playback = { ...this.playback, isPlaying: wasPlaying };
      this.errorMessage = String(err);
    }
  }

  async next() {
    try {
      if (!(await this.wakeOfficial())) return;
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
      if (!(await this.wakeOfficial())) return;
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

  /// `remember: false` is for a volume that only passes by, such as a fade.
  async changeVolume(percent: number, { remember = true } = {}) {
    const clamped = Math.max(0, Math.min(100, Math.round(percent)));
    const prevMuted = this.muted;
    const prevLast = this.lastVolume;
    const prevDeviceVol = this.playback?.device?.volumePercent;
    const prevEngineVol = this.localEngine?.volumePercent;
    const seq = ++this.volumeSeq;
    this.volumeGuardUntil = performance.now() + 900;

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
      await (remember ? setVolume(clamped) : fadeVolume(clamped));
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
        this.showToast("Beğenilenlerden çıkarıldı");
      } else {
        await saveTrack(track.id);
        this.likedTracks = [track, ...this.likedTracks.filter((t) => t.id !== track.id)];
        this.likedTotal += 1;
        this.showToast("Beğenilenlere eklendi");
      }
      try {
        localStorage.setItem(
          "spox:likeSync",
          JSON.stringify({ id: track.id, liked: !currentlyLiked, ts: Date.now() })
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

  async enqueueTrack(track: TrackItem) {
    try {
      const player = this.controlledPlayer;
      await (player?.addToQueue ? player.addToQueue(track.uri) : addToQueue(track.uri));
      this.queueVersion += 1;
      this.showToast(`Sıraya eklendi: ${track.name}`);
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async startRadioForSeed(seedUri: string, label: string) {
    this.errorMessage = null;
    this.showToast(`"${label}" radyosu hazırlanıyor...`);
    try {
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
      this.lastContextUri = null;
      this.queueVersion += 1;
      this.showToast(`"${label}" radyosu başladı (${tracks.length} parça)`);
    } catch (err) {
      this.showToast(`Radyo başlatılamadı: ${String(err)}`);
    }
  }

  async addToPlaylist(playlistId: string, playlistName: string, track: TrackItem) {
    try {
      await addTrackToPlaylist(playlistId, track.uri);
      const cached = this.playlistTracks[playlistId];
      if (cached) {
        const meta = this.playlistMeta[playlistId];
        // Append immediately if all pages are loaded so the open list reflects the addition.
        if (!meta?.hasMore) {
          this.playlistTracks = {
            ...this.playlistTracks,
            [playlistId]: [...cached, track],
          };
        }
        if (meta) {
          this.playlistMeta = {
            ...this.playlistMeta,
            [playlistId]: { ...meta, total: meta.total + 1 },
          };
        }
      }
      this.playlists = this.playlists.map((p) =>
        p.id === playlistId ? { ...p, trackCount: p.trackCount + 1 } : p
      );
      this.showToast(`"${playlistName}" listesine eklendi`);
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async removeFromPlaylist(playlistId: string, track: TrackItem) {
    try {
      await removeTrackFromPlaylist(playlistId, track.uri);
      const existing = this.playlistTracks[playlistId] ?? [];
      const filtered = existing.filter((t) => t.uri !== track.uri);
      const removedCount = Math.max(1, existing.length - filtered.length);
      this.playlistTracks = {
        ...this.playlistTracks,
        [playlistId]: filtered,
      };
      const meta = this.playlistMeta[playlistId];
      if (meta) {
        this.playlistMeta = {
          ...this.playlistMeta,
          [playlistId]: { ...meta, total: Math.max(0, meta.total - removedCount) },
        };
      }
      this.playlists = this.playlists.map((p) =>
        p.id === playlistId ? { ...p, trackCount: Math.max(0, p.trackCount - removedCount) } : p
      );
      this.showToast(`Listeden çıkarıldı: ${track.name}`);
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
    const prev = [...existing];
    const next = [...existing];
    const [moved] = next.splice(fromIndex, 1);
    next.splice(toIndex, 0, moved);
    this.playlistTracks = { ...this.playlistTracks, [playlistId]: next };
    try {
      await movePlaylistTrack(playlistId, fromIndex, toIndex);
    } catch (err) {
      this.playlistTracks = { ...this.playlistTracks, [playlistId]: prev };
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
      if (keepPlaylistIds.has(pid)) {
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
