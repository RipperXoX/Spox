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
  setVolume,
  startLocalEngine,
  startRadio,
  stopLocalEngine,
  transferPlayback,
  movePlaylistTrack,
  setPlaylistCollaborative,
  updatePlaylistDetails,
  type AuthStatus,
  type CacheStats,
  type LocalEngineStatus,
  type PlaybackState,
  type PlaylistSummary,
  type RepeatMode,
  type SearchResults,
  type SpotifyDevice,
  type SpotifyUser,
  type TrackItem,
} from "../ipc/commands";
import { appState } from "./app.svelte";
import { tabsStore } from "./tabs.svelte";
import { webSdkEngine } from "../audio/webSdk";
import { WEB_SDK_SUPPORTED } from "../platform";

export type AudioEngineMode = "native" | "web-sdk";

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
  recentTracks = $state<RecentTrackEntry[]>(safeLoadJson<RecentTrackEntry[]>(RECENT_TRACKS_KEY, []));
  downloadedPlaylists = $state<Record<string, DownloadedPlaylistSnapshot>>(
    safeLoadJson<Record<string, DownloadedPlaylistSnapshot>>(DOWNLOADED_PLAYLISTS_KEY, {})
  );
  private restoredFromDisk = false;
  private lastRecordedTrackUri: string | null = null;
  private lastSavedPlaybackAt = 0;
  private autoReconnectInFlight = false;
  private autoReconnectAttempts = 0;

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

  audioEngineMode = $state<AudioEngineMode>(
    typeof localStorage !== "undefined" && localStorage.getItem("spox:audioEngineMode") === "web-sdk"
      ? "web-sdk"
      : "native"
  );
  webSdkReady = $state(false);
  webSdkBusy = $state(false);
  webSdkError = $state<string | null>(null);
  webSdkQueue = $state<TrackItem[]>([]);

  get isWebSdkActive(): boolean {
    return this.audioEngineMode === "web-sdk";
  }

  /// True only when Web SDK is ready AND currently the active playback device
  /// (so switching to a remote device like a phone routes controls to that phone, not Web SDK).
  get isControllingWebSdk(): boolean {
    if (this.audioEngineMode !== "web-sdk" || !this.webSdkReady) return false;
    const activeDevId = this.playback?.device?.id;
    return !activeDevId || activeDevId === webSdkEngine.deviceId || activeDevId === "spox-web";
  }

  async setAudioEngineMode(mode: AudioEngineMode) {
    const prevMode = this.audioEngineMode;
    this.audioEngineMode = mode;
    try {
      localStorage.setItem("spox:audioEngineMode", mode);
    } catch {
      // ignore
    }
    const targetVol = this.muted ? 0 : this.lastVolume;
    if (mode === "web-sdk") {
      const devId = await this.ensureWebSdkReady();
      if (devId) {
        void webSdkEngine.setVolume(targetVol).catch(() => {});
      }
      if (devId && this.playback?.track) {
        const currentTrack = this.playback.track;
        const shouldPlay = this.playback.isPlaying;
        void pauseSpotify().catch(() => {});
        if (shouldPlay) {
          void playOnDevice({
            deviceId: devId,
            uris: [currentTrack.uri],
          }).catch(() => {});
        }
      }
    } else {
      const prevTrack = this.playback?.track ?? null;
      const wasPlaying = Boolean(this.playback?.isPlaying);
      webSdkEngine.stop();
      this.webSdkReady = false;
      this.webSdkError = null;
      this.webSdkQueue = [];

      if (this.isAuthenticated) {
        // Reclaim a fresh active Connect session for librespot when leaving Web SDK
        // so playback never gets stuck on a deactivated Spirc state.
        if (prevMode === "web-sdk" && this.localEngine?.running) {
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
        void setVolume(targetVol).catch(() => {});
        if (this.playback?.device) {
          this.playback = {
            ...this.playback,
            isPlaying: wasPlaying,
            device: {
              id: "local-spox",
              name: this.localEngine?.deviceName ?? "Spox",
              deviceType: "Computer",
              isActive: true,
              volumePercent: targetVol,
            },
          };
        }
        if (prevTrack && wasPlaying) {
          void playSpotify({ trackUri: prevTrack.uri }).catch(() => {});
        }
      }
    }
  }

  async ensureWebSdkReady(): Promise<string | null> {
    if (webSdkEngine.ready && webSdkEngine.deviceId) {
      this.webSdkReady = true;
      return webSdkEngine.deviceId;
    }
    if (!WEB_SDK_SUPPORTED) {
      this.webSdkError = "Uyumlu (Resmi DRM) mod macOS'ta çalışmaz.";
      return null;
    }
    this.webSdkBusy = true;
    this.webSdkError = null;
    try {
      const devId = await webSdkEngine.start(this.muted ? 0 : this.lastVolume, {
        onReady: () => {
          this.webSdkReady = true;
          this.webSdkError = null;
        },
        onStateChanged: (pb, nextQueue) => {
          if (this.audioEngineMode !== "web-sdk") return;
          if (pb) {
            this.webSdkError = null;
            this.restoredFromDisk = false;
            const inSeekGuard = performance.now() < this.seekGuardUntil;
            this.playback = inSeekGuard && this.playback
              ? { ...pb, progressMs: this.playback.progressMs }
              : pb;
            if (pb.track) {
              this.recordTrackActivity(pb.track, this.lastContextUri, this.playback.progressMs);
            }
          }
          this.webSdkQueue = nextQueue;
        },
        onError: (msg) => {
          this.webSdkError = msg;
        },
      });
      this.webSdkReady = true;
      return devId;
    } catch (err) {
      this.webSdkError = String(err);
      this.webSdkReady = false;
      return null;
    } finally {
      this.webSdkBusy = false;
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
        map[item.track.id] = true;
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
      const count = await downloadTracks(
        [track],
        appState.downloadIncludeLyrics,
        appState.downloadIncludeCovers
      );
      if (count > 0) {
        this.downloadedIds = { ...this.downloadedIds, [track.id]: true };
        this.showToast(`"${track.name}" indirildi`);
      } else {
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
        id: this.audioEngineMode === "web-sdk" ? "spox-web-restored" : "local-spox",
        name: this.audioEngineMode === "web-sdk" ? "Spox Web" : (this.localEngine?.deviceName ?? "Spox"),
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
    }
  ) {
    if (tracks.length === 0) {
      this.showToast("İndirilecek parça yok");
      return;
    }
    this.showToast(`${tracks.length} parça önbelleğe indiriliyor...`);
    try {
      const count = await downloadTracks(
        tracks,
        appState.downloadIncludeLyrics,
        appState.downloadIncludeCovers
      );
      await this.refreshDownloadedIds();
      if (playlistInfo && count > 0) {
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
      this.showToast(`${count} / ${tracks.length} parça indirildi (İndirilenler)`);
    } catch (e) {
      this.showToast(`İndirme hatası: ${String(e)}`);
    }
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
    this.unlistenLocal = await listenLocalPlayerEvents((payload) => {
      const inVolGuard = performance.now() < this.volumeGuardUntil;
      const resolvedVol = inVolGuard
        ? this.muted
          ? 0
          : this.lastVolume
        : payload.status.volumePercent;
      this.localEngine = { ...payload.status, volumePercent: resolvedVol };
      this.shuffle = payload.status.shuffle;
      this.repeatMode = payload.status.repeatMode;
      if (!inVolGuard && this.audioEngineMode === "native" && payload.eventType === "volume_changed") {
        this.syncVolumeState(payload.status.volumePercent);
      }

      if (payload.eventType === "audio_key_blocked" && !WEB_SDK_SUPPORTED) {
        this.errorMessage =
          "Spotify bu hesapta yerel motora ses anahtarı vermedi. Uyumlu (Resmi DRM) mod macOS'ta çalışmadığı için parça çalınamıyor.";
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
        this.autoFallbackInFlight = true;
        this.showToast("Uyumlu Ses Motoru (Resmi DRM) otomatik etkinleştiriliyor...");
        void this.setAudioEngineMode("web-sdk")
          .then(async () => {
            const intent = this.lastPlayIntent;
            if (intent && webSdkEngine.deviceId) {
              await playOnDevice({
                deviceId: webSdkEngine.deviceId,
                contextUri: intent.contextUri,
                uris: !intent.contextUri && intent.trackUri ? [intent.trackUri] : undefined,
                offsetUri: intent.contextUri ? intent.trackUri : undefined,
              });
            }
          })
          .catch((e) => {
            this.errorMessage = String(e);
          })
          .finally(() => {
            this.autoFallbackInFlight = false;
          });
        return;
      }

      // Seamless auto-reconnect when Spotify drops the Access Point / dealer socket unexpectedly.
      if (
        payload.eventType === "engine_disconnected" &&
        this.isAuthenticated &&
        !this.autoReconnectInFlight &&
        (typeof navigator === "undefined" || navigator.onLine)
      ) {
        if (this.autoReconnectAttempts >= 3) {
          this.autoReconnectAttempts = 0;
          return;
        }
        this.autoReconnectInFlight = true;
        this.autoReconnectAttempts += 1;
        const delayMs = 1500 * this.autoReconnectAttempts;
        const wasPlaying = Boolean(this.playback?.isPlaying);
        const resumeTrack = this.playback?.track ?? payload.status.currentTrack ?? null;
        const resumePos = this.playback?.progressMs ?? payload.status.positionMs ?? 0;
        const resumeCtx = this.lastContextUri ?? undefined;
        const isNative = this.audioEngineMode === "native";
        const epoch = this.sessionEpoch;

        setTimeout(() => {
          void (async () => {
            try {
              if (epoch !== this.sessionEpoch || !this.isAuthenticated) return;
              if (typeof navigator !== "undefined" && !navigator.onLine) return;
              await this.startLocalAudio();
              if (epoch !== this.sessionEpoch || !this.localEngine?.running) return;
              const savedVol = this.muted ? 0 : this.lastVolume;
              void setVolume(savedVol).catch(() => {});
              if (isNative && wasPlaying && resumeTrack) {
                await this.playTrack(resumeTrack, resumeCtx);
                if (resumePos > 2000 && resumePos < Math.max(0, resumeTrack.durationMs - 2000)) {
                  setTimeout(() => {
                    if (this.playback?.track?.uri === resumeTrack.uri) {
                      void this.seekTo(resumePos);
                    }
                  }, 600);
                }
              }
              this.autoReconnectAttempts = 0;
            } catch {
              // next drop or manual play will retry cleanly
            } finally {
              this.autoReconnectInFlight = false;
            }
          })();
        }, delayMs);
        return;
      }

      if (this.audioEngineMode === "web-sdk") {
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
        if (payload.status.isPlaying) {
          this.autoReconnectAttempts = 0;
        }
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

        if (!isOfflineNow) {
          if (!engine.running) {
            await this.startLocalAudio();
          }
          const savedVol = this.muted ? 0 : this.lastVolume;
          void setVolume(savedVol).catch(() => {});
          if (this.localEngine) {
            this.localEngine.volumePercent = savedVol;
          }
          if (this.audioEngineMode === "web-sdk") {
            void this.ensureWebSdkReady();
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
    try {
      const [status, engine] = await Promise.all([getAuthStatus(), getLocalEngineStatus()]);
      this.authStatus = status;
      this.localEngine = engine;
      this.syncVolumeState(engine.volumePercent);
      await this.ensureLocalPlayerListener();
      if (status.authenticated) {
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
    webSdkEngine.stop();
    this.webSdkReady = false;
    this.webSdkBusy = false;
    this.webSdkError = null;
    this.webSdkQueue = [];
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
          const snapshot: DownloadedPlaylistSnapshot = {
            id: plSummary.id,
            uri: plSummary.uri,
            name: plSummary.name,
            ownerName: plSummary.ownerName,
            imageUrl: plSummary.imageUrl,
            mosaicUrls: plSummary.mosaicUrls,
            trackIds: page.items.map((t) => t.id),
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

  async refreshPlayback() {
    if (!this.isAuthenticated) return;
    if (this.isControllingWebSdk && this.playback) {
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

  async playTrack(track: TrackItem, contextUri?: string) {
    this.errorMessage = null;
    this.restoredFromDisk = false;
    this.lastContextUri = contextUri ?? null;
    this.lastPlayIntent = { trackUri: track.uri, contextUri };
    this.recordTrackActivity(track, contextUri, 0);
    const activeDev = this.playback?.device ?? null;
    const isRemoteDevice = Boolean(
      activeDev?.id &&
        activeDev.id !== "local-spox" &&
        activeDev.id !== "spox-web" &&
        activeDev.id !== webSdkEngine.deviceId
    );
    const isWeb = !isRemoteDevice && this.audioEngineMode === "web-sdk";
    // Instant 0ms optimistic UI update for the bottom player bar & progress track.
    this.seekGuardUntil = performance.now() + 1200;
    this.playback = {
      isPlaying: true,
      progressMs: 0,
      device: isRemoteDevice && activeDev
        ? activeDev
        : {
            id: isWeb ? (webSdkEngine.deviceId ?? "spox-web") : "local-spox",
            name: isWeb ? "Spox Web" : (this.localEngine?.deviceName ?? "Spox"),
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
      if (isWeb) {
        const devId = await this.ensureWebSdkReady();
        if (!devId) throw new Error(this.webSdkError ?? "Uyumlu ses motoru başlatılamadı.");
        await playOnDevice({
          deviceId: devId,
          contextUri,
          uris: contextUri ? undefined : [track.uri],
          offsetUri: contextUri ? track.uri : undefined,
        });
        this.queueVersion += 1;
        return;
      }
      await playSpotify({
        contextUri,
        trackUri: track.uri,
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
      if (this.audioEngineMode === "web-sdk") {
        const devId = await this.ensureWebSdkReady();
        if (!devId) throw new Error(this.webSdkError ?? "Uyumlu ses motoru başlatılamadı.");
        await playOnDevice({ deviceId: devId, contextUri });
        if (shuffled) {
          void setShuffle(true).catch(() => {});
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

  private async resumeRestoredTrack(): Promise<boolean> {
    if (!this.restoredFromDisk || !this.playback?.track) return false;
    const savedTrack = this.playback.track;
    const savedPos = this.playback.progressMs;
    const savedCtx = this.lastContextUri ?? undefined;
    this.restoredFromDisk = false;
    await this.playTrack(savedTrack, savedCtx);
    if (savedPos > 2000 && savedPos < Math.max(0, savedTrack.durationMs - 2000)) {
      setTimeout(() => {
        if (this.playback?.track?.uri === savedTrack.uri) {
          void this.seekTo(savedPos);
        }
      }, 650);
    }
    return true;
  }

  async playExplicit() {
    this.errorMessage = null;
    if (await this.resumeRestoredTrack()) return;
    const prev = this.playback?.isPlaying;
    if (this.playback) this.playback = { ...this.playback, isPlaying: true };
    try {
      if (this.isControllingWebSdk) {
        await webSdkEngine.resume();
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
      if (this.isControllingWebSdk) {
        await webSdkEngine.pause();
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
      if (this.isControllingWebSdk) {
        await webSdkEngine.togglePlay();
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
      if (this.isControllingWebSdk) {
        await webSdkEngine.next();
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
      if (this.isControllingWebSdk) {
        await webSdkEngine.previous();
        return;
      }
      await previousTrack();
      await this.refreshPlayback();
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async toggleShuffle() {
    const next = !this.shuffle;
    this.shuffle = next;
    try {
      await setShuffle(next);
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
      await setRepeat(next);
      const label =
        next === "track" ? "Tek parça tekrarı" : next === "context" ? "Liste tekrarı" : "Tekrar kapalı";
      this.showToast(label);
    } catch (err) {
      this.repeatMode = prev;
      this.errorMessage = String(err);
    }
  }

  async changeVolume(percent: number) {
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
    try {
      if (clamped > 0) localStorage.setItem("spox:volume", String(clamped));
      localStorage.setItem("spox:muted", clamped === 0 ? "1" : "0");
    } catch {
      // ignore
    }
    if (this.playback?.device) {
      this.playback.device.volumePercent = clamped;
    }
    if (this.localEngine) {
      this.localEngine.volumePercent = clamped;
    }

    try {
      if (this.isControllingWebSdk) {
        await webSdkEngine.setVolume(clamped);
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
      await addToQueue(track.uri);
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
      const isWeb = this.audioEngineMode === "web-sdk";
      const tracks = await startRadio(seedUri, !isWeb);
      if (tracks.length === 0) {
        this.showToast("Benzer parça bulunamadı");
        return;
      }
      if (isWeb) {
        const devId = await this.ensureWebSdkReady();
        if (!devId) throw new Error(this.webSdkError ?? "Uyumlu ses motoru başlatılamadı.");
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
      if (this.isControllingWebSdk) {
        await webSdkEngine.seek(clamped);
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
