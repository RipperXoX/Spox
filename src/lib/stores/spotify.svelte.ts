import { fromEngine, t } from "../i18n";
import {
  activateLocalEngine,
  addToQueue,
  addTracksToPlaylist,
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
  getPlaylistFolders,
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
  setTracksLiked,
  putBackPlaylistTracks,
  removeTracksFromPlaylist,
  resolveSpotifyLink,
  searchProfiles,
  searchSpotify,
  seekLocal,
  setRepeat,
  setShuffle,
  setSleepTimer,
  sleepAfterSong,
  setVolume,
  startLocalEngine,
  startRadio,
  jumpInQueue,
  stopDownloads,
  stopLocalEngine,
  transferPlayback,
  movePlaylistTracks,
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
import { inOrder, orderOf, songsAround } from "../trackOrder.svelte";
import { tabsStore } from "./tabs.svelte";
import type { OfficialPlayer } from "../audio/officialPlayer";
import type { RestoredPlaylist } from "../ipc/lists";
import { soloistEngine } from "../audio/soloist";
import { webSdkEngine } from "../audio/webSdk";
import { WEB_SDK_SUPPORTED } from "../platform";
import { rememberEpisode } from "../episodeProgress";
import { errorMessage } from "../errorMessage";
import { hasSpotifyLink } from "../spotifyLink";
import { playlistIdOf } from "../playlistOrder";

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
  /** How long the list was on Spotify, if `trackIds` are all of its songs and not just a page. */
  whole?: number;
  /** The user downloaded the list, and not only a song that is also in it. */
  chosen?: boolean;
  updatedAt: number;
}

export interface DownloadedPlaylistCard extends DownloadedPlaylistSnapshot {
  readyCount: number;
  total: number;
  complete: boolean;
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

/// A longer queue makes the players of Spotify slow. This is also one page of a playlist.
const QUEUE_LIST_MAX = 100;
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
  /// The song that Soloist or the web player last told of.
  private playerSong: string | undefined;
  private volumeGuardUntil = 0;
  private volumeSeq = 0;
  private volumeToSend: number | null = null;
  private volumeSending: Promise<void> | null = null;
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
      this.showToast(minutes ? t("Uyku zamanlayıcısı: {0} dk", minutes) : t("Uyku zamanlayıcısı kapatıldı"));
    } catch (err) {
      this.errorMessage = errorMessage(err);
    }
  }

  /// The song still has to play to its end.
  sleepsAfterSong = $state(false);
  private songSleepEndsAt: number | null = null;

  async setSleepAfterSong() {
    this.showSleepTimer(null);
    this.sleepsAfterSong = true;
    this.songSleepEndsAt = null;
    try {
      if (this.playsInEngine) await sleepAfterSong(null);
      else await this.followSongForSleep();
      this.showToast(t("Bu şarkı bitince müzik duracak"));
    } catch (err) {
      this.sleepsAfterSong = false;
      this.errorMessage = errorMessage(err);
    }
  }

  private get playsInEngine(): boolean {
    return this.remoteDeviceId === null && this.officialPlayer === null;
  }

  /// Another player does not tell Rust when its song is over. Called with everything that changes it.
  async followSongForSleep() {
    if (!this.sleepsAfterSong || this.playsInEngine) return;
    const { track, isPlaying, progressMs } = this.playback ?? {};
    const left = track && isPlaying ? track.durationMs - (progressMs ?? 0) - 500 : null;
    const endsAt = left === null ? Infinity : Date.now() + left;
    if (this.songSleepEndsAt !== null && Math.abs(endsAt - this.songSleepEndsAt) < 1200) return;
    if (endsAt === this.songSleepEndsAt) return;
    this.songSleepEndsAt = endsAt;
    // While it is paused nothing has to end. A day is as good as never.
    await sleepAfterSong(left ?? 86_400_000);
  }

  private showSleepTimer(endsAt: number | null) {
    this.sleepsAfterSong = false;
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
      this.showToast(t("Uyku zamanlayıcısı doldu — oynatma duraklatıldı"));
    });
    this.showSleepTimer(await getSleepTimer());
  }

  private lastPlayIntent: { trackUri?: string; contextUri?: string; shuffled?: boolean } | null = null;
  private autoFallbackInFlight = false;
  /// Set while the shown error is solved by setting up another engine.
  engineHelp = $state<string | null>(null);

  audioEngineMode = $state<AudioEngineMode>(loadAudioEngineMode());
  soloist = $state<SoloistStatus | null>(null);
  /// The quality of the song that plays now, as Soloist reports it.
  soloistQuality = $state<string | null>(null);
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

  /// Where Soloist or the web player really is. Right after a jump, and until a chosen song has
  /// come, it still tells the old place.
  get playerPositionMs(): number | null {
    if (performance.now() < this.seekGuardUntil || this.playerSong !== this.playback?.track?.uri) return null;
    return this.controlledPlayer?.positionMs ?? null;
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
    this.soloistQuality = null;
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
    this.showToast(t("Bağlantı koptu, yeniden bağlanıyor…"));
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
      this.errorMessage = this.officialError ?? t("Ses motoru yeniden bağlanamadı.");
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
        this.errorMessage = errorMessage(e);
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
      this.officialError = t("Uyumlu motor macOS'ta çalışmaz.");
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
          this.playerSong = pb?.track?.uri;
          this.updateOfficialIdleTimer(Boolean(pb?.isPlaying));
          if (player === soloistEngine) this.soloistQuality = soloistEngine.quality;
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
      this.officialError = errorMessage(err);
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
    const loaded = this.playlistTracks[playlistId] ?? [];
    const snap = this.downloadedPlaylists[playlistId];
    const saved = snap?.trackIds ?? [];
    if (loaded.length > 0 && loaded.length >= saved.length && !this.playlistMeta[playlistId]?.hasMore) {
      return loaded.every((t) => this.downloadedIds[t.id]);
    }
    if (saved.length === 0 || !saved.every((id) => this.downloadedIds[id])) return false;
    // Songs may be missing from the snapshot: it held one page, or the list has grown since.
    const now = this.playlists.find((p) => p.id === playlistId)?.trackCount ?? 0;
    return now <= (snap.whole ?? saved.length);
  }

  /// Lists that are on this computer as a whole, and those the user wanted to have there.
  get downloadedPlaylistCards(): DownloadedPlaylistCard[] {
    return Object.values(this.downloadedPlaylists)
      .map((snap) => ({
        ...snap,
        readyCount: snap.trackIds.filter((id) => this.downloadedIds[id]).length,
        total: Math.max(
          snap.trackIds.length,
          this.playlists.find((p) => p.id === snap.id)?.trackCount ?? snap.whole ?? 0
        ),
        complete: this.isPlaylistFullyDownloaded(snap.id),
      }))
      .filter((card) => card.readyCount > 0 && (card.complete || card.chosen))
      .sort((a, b) => b.readyCount - a.readyCount || b.updatedAt - a.updatedAt);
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
        const page = existing
          ? { items: existing, total: pl.trackCount, hasMore: this.playlistMeta[pl.id]?.hasMore }
          : await getPlaylistTracks(pl.id, 100, 0, false);
        const items = page.items;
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
            whole: page.hasMore ? undefined : page.total,
            chosen: next[pl.id]?.chosen,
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
    this.showToast(t("\"{0}\" indiriliyor...", track.name));
    try {
      const result = await downloadTracks(
        [track],
        appState.downloadIncludeLyrics,
        appState.downloadIncludeCovers
      );
      if (result.downloaded + result.already > 0) {
        this.downloadedIds = { ...this.downloadedIds, [track.id]: true };
        this.showToast(`"${track.name}" ${result.already ? t("zaten indirilmiş") : t("indirildi")}`);
      } else if (!result.stopped) {
        this.showToast(t("\"{0}\" indirilemedi (yerel motor aktif olmalı)", track.name));
      }
    } catch (e) {
      this.showToast(t("İndirme hatası: {0}", errorMessage(e)));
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
        this.showToast(t("İndirilecek parça yok"));
        return;
      }
      const missing = tracks.filter((t) => !this.downloadedIds[t.id]).length;
      if (missing > 0) this.showToast(t("{0} parça indiriliyor...", missing));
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
          whole: Math.max(
            tracks.length,
            this.playlistMeta[playlistInfo.id]?.total ?? 0,
            this.playlists.find((p) => p.id === playlistInfo.id)?.trackCount ?? 0
          ),
          chosen: true,
          updatedAt: Date.now(),
        };
        const next = { ...this.downloadedPlaylists, [playlistInfo.id]: snapshot };
        this.downloadedPlaylists = next;
        safeSaveJson(DOWNLOADED_PLAYLISTS_KEY, next);
      }
      const failed = tracks.length - result.already - result.downloaded;
      if (result.stopped) {
        this.showToast(t("İndirme durduruldu, {0} parça indirildi", result.downloaded));
      } else if (failed > 0) {
        this.showToast(t("{0} parça indirildi, {1} parça indirilemedi", result.downloaded, failed));
      } else if (result.downloaded > 0) {
        this.showToast(t("{0} parça indirildi", result.downloaded));
      } else {
        this.showToast(t("Hepsi zaten indirilmiş"));
      }
    } catch (e) {
      this.showToast(t("İndirme hatası: {0}", errorMessage(e)));
    } finally {
      const next = { ...this.downloadingLists };
      delete next[listId];
      this.downloadingLists = next;
    }
  }

  stopDownloads() {
    void stopDownloads().catch((e) => this.showToast(t("İndirme durdurulamadı: {0}", errorMessage(e))));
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
        throw new Error(t("Listenin tamamı yüklenemedi. Yeniden dene."));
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

      // Starting another engine is left to the main window.
      if (
        payload.eventType === "audio_key_blocked" &&
        this.audioEngineMode === "native" &&
        !this.autoFallbackInFlight &&
        !this.isMiniWindow &&
        this.isAuthenticated
      ) {
        void this.fallBackToOfficial(payload.status.currentTrackUri);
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
        this.showToast(t("{0} Yeniden deneniyor…", fromEngine(payload.status.lastError ?? "") || t("Ses anahtarı alınamadı.")));
        if (this.playback?.device?.id === "local-spox") {
          this.playback = { ...this.playback, isPlaying: false };
        }
        return;
      }
      if (payload.eventType === "unavailable") {
        // While a song plays, this is about the next one, which librespot simply skips.
        if (!payload.status.isPlaying) {
          if (payload.status.lastError) this.showToast(fromEngine(payload.status.lastError));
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
    this.errorMessage = t("Soloist şarkıyı başlatamadı. Yeniden dene veya Ayarlar > Gelişmiş'ten başka bir ses motoru seç.");
  }

  /// Installing a new version ended the old one.
  /// Soloist reads its settings only when it starts. The song goes on from where it was.
  async restartSoloist() {
    if (this.audioEngineMode !== "soloist" || !this.officialReady) return;
    const { device, isPlaying } = this.playback ?? {};
    const wasPlaying = Boolean(isPlaying && this.isOfficialDevice(device?.id));
    this.releaseOfficial();
    const ready = await this.ensureOfficialReady();
    if (ready && wasPlaying) await this.resumeRestoredTrack();
  }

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
          ? t("Soloist'in süresi doldu. Ayarlar > Gelişmiş'ten yenisini kur.")
          : t("Soloist'in süresi {0} gün sonra doluyor. Ayarlar > Gelişmiş'ten yenisini kur.", days)
      );
    }
    await this.ensureOfficialReady();
  }

  /// Spotify refuses song keys to accounts that have not used this kind of player before, and
  /// nothing here can change that. One of Spotify's own players takes over until the app restarts.
  private async fallBackToOfficial(trackUri: string | null) {
    this.autoFallbackInFlight = true;
    const startedAt = this.lastPlayIntent;
    try {
      if (this.playback) this.playback = { ...this.playback, isPlaying: false };
      await this.refreshSoloist();
      const engines: AudioEngineMode[] = [];
      if (this.soloist?.installed && this.soloist.keySaved && !this.soloistExpired) engines.push("soloist");
      if (WEB_SDK_SUPPORTED) engines.push("web-sdk");
      let deviceId: string | null = null;
      let setUpError: string | null = null;
      for (const engine of engines) {
        this.showToast(t("{0} geçiliyor...", engine === "soloist" ? t("Soloist'e") : t("Uyumlu motora")));
        await this.setAudioEngineMode(engine, { remember: false });
        // The user chose an engine meanwhile.
        if (this.audioEngineMode !== engine) return;
        deviceId = this.officialPlayer?.deviceId ?? null;
        if (deviceId) break;
        // Without its own ID the DRM player never starts, which is no news.
        if (engine === "soloist" || this.authStatus?.websdkClientId) setUpError ??= this.officialError;
        this.stopOfficial();
        this.audioEngineMode = "native";
      }
      if (!deviceId) {
        this.errorMessage = this.engineHelp = this.blockedAdvice(setUpError);
        return;
      }
      // Something else was started meanwhile, and it plays on the new engine already.
      if (startedAt !== this.lastPlayIntent) return;
      const uri = trackUri ?? this.lastPlayIntent?.trackUri;
      const contextUri = this.lastContextUri ?? undefined;
      if (!uri && !contextUri) return;
      await playOnDevice({
        deviceId,
        contextUri,
        uris: !contextUri && uri ? [uri] : undefined,
        offsetUri: contextUri ? uri : undefined,
      });
    } catch (e) {
      this.errorMessage = errorMessage(e);
    } finally {
      this.autoFallbackInFlight = false;
    }
  }

  private blockedAdvice(setUpError: string | null): string {
    const reason = t("Spotify, Spox'un kendi motoruna bu hesapta izin vermiyor.");
    if (setUpError) return t("{0} Diğer motor da başlamadı: {1}", reason, setUpError);
    if (this.soloist?.supported) {
      if (this.soloist.installed && this.soloist.keySaved && this.soloistExpired) {
        return t("{0} Soloist'in süresi dolmuş, yenisini kurunca şarkılar onunla çalar.", reason);
      }
      return t("{0} Spotify'ın kendi oynatıcısı Soloist'i bir kez kurunca şarkılar onunla çalar.", reason);
    }
    return WEB_SDK_SUPPORTED
      ? t("{0} Uyumlu motoru bir kez bağlayınca şarkılar onunla çalar.", reason)
      : t("{0} Diğer motorlar da Intel Mac'lerde çalışmadığı için parça çalınamıyor.", reason);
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
      this.errorMessage = errorMessage(err);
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
      this.errorMessage = errorMessage(err);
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
      this.errorMessage = errorMessage(err);
    }
  }

  /** Shows a new profile photo everywhere. `keep` also remembers it for the next start. */
  setOwnAvatar(avatarUrl: string | null, keep: boolean) {
    if (!this.user) return;
    this.user = { ...this.user, avatarUrl };
    if (keep) safeSaveJson(CACHED_USER_KEY, this.user);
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
        this.errorMessage = errorMessage(err);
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
        this.errorMessage = errorMessage(err);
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

  async loadPlaylistFolders() {
    try {
      appState.adoptSpotifyFolders(await getPlaylistFolders());
    } catch {
      // The folders from before stay. The next start tries again.
    }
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
      if (this.likedLoaded) this.errorMessage = errorMessage(err);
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
          const known = this.downloadedPlaylists[playlistId];
          const keepKnown = page.hasMore && (known?.trackIds.length ?? 0) > page.items.length;
          const snapshot: DownloadedPlaylistSnapshot = {
            id: plSummary.id,
            uri: plSummary.uri,
            name: plSummary.name,
            ownerName: plSummary.ownerName,
            imageUrl: plSummary.imageUrl,
            mosaicUrls: plSummary.mosaicUrls,
            trackIds: keepKnown ? known.trackIds : page.items.map((t) => t.id),
            whole: keepKnown ? known.whole : page.hasMore ? undefined : page.total,
            chosen: known?.chosen,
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
            [playlistId]: navigator.onLine ? errorMessage(err) : t("İnternet bağlantısı yok."),
          };
        } else if (navigator.onLine) {
          this.errorMessage = errorMessage(err);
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
      this.errorMessage = errorMessage(err);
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

  /// `songs` is the order on screen when it is not the one of the list on Spotify. The player then
  /// gets these songs instead of the list.
  async playTrack(track: TrackItem, contextUri?: string, positionMs = 0, songs?: TrackItem[]) {
    this.errorMessage = null;
    this.restoredFromDisk = false;
    this.lastContextUri = contextUri ?? null;
    this.lastPlayIntent = { trackUri: track.uri, contextUri };
    this.playRequestedAt = performance.now();
    this.recordTrackActivity(track, contextUri, positionMs);
    this.raisePlayedPlaylist(contextUri);
    const list = songs && songs.length > 1 ? songsAround(songs, track).map((t) => t.uri) : null;
    const inList = contextUri !== undefined && !list;
    const what = {
      contextUri: inList ? contextUri : undefined,
      uris: inList ? undefined : (list ?? [track.uri]),
      offsetUri: inList || list ? track.uri : undefined,
    };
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
          ...what,
          positionMs: positionMs || undefined,
        });
        this.queueVersion += 1;
        return;
      }
      if (player) {
        const devId = await this.ensureOfficialReady();
        if (!devId) {
          this.parkSong(positionMs);
          throw new Error(this.officialError ?? t("Ses motoru başlatılamadı."));
        }
        await playOnDevice({
          deviceId: devId,
          ...what,
          positionMs,
        });
        if (player === soloistEngine) void this.checkSoloistPlays();
        this.queueVersion += 1;
        return;
      }
      await playSpotify({
        contextUri: what.contextUri,
        trackUri: track.uri,
        positionMs,
        songs: list ?? undefined,
      });
      await this.refreshPlayback();
      this.queueVersion += 1;
    } catch (err) {
      this.errorMessage = errorMessage(err);
    }
  }

  /// Goes on with a song of the queue. False when the device did not do it.
  async playFromQueue(track: TrackItem, index: number): Promise<boolean> {
    const before = this.playback;
    if (!before?.track || this.songIsOnlyOnScreen) return false;
    this.errorMessage = null;
    this.playRequestedAt = performance.now();
    this.seekGuardUntil = performance.now() + 1200;
    this.playback = { ...before, track, progressMs: 0, isPlaying: true };
    try {
      await jumpInQueue(track.uri, index);
    } catch {
      this.playback = before;
      return false;
    }
    this.recordTrackActivity(track, this.lastContextUri, 0);
    this.queueVersion += 1;
    return true;
  }

  /// Whether the song on screen was started from this list.
  isFrom(contextUri: string | null | undefined): boolean {
    if (!contextUri || !this.lastContextUri || !this.playback?.track) return false;
    if (contextUri === this.lastContextUri) return true;
    const id = playlistIdOf(contextUri);
    return id !== null && id === playlistIdOf(this.lastContextUri);
  }

  /// The play button of a list: goes on with it, or stops it, when it is the one that plays.
  async playOrPauseContext(contextUri: string | undefined) {
    if (this.isFrom(contextUri)) await this.togglePlayPause();
    else await this.playContext(contextUri, false);
  }

  private raisePlayedPlaylist(contextUri: string | undefined) {
    const id = playlistIdOf(contextUri);
    if (id) appState.playlistPlayed(id, this.playlists);
  }

  /// The songs of a list the user has sorted, and nothing for one in its own order.
  private songsAsShown(contextUri: string): TrackItem[] {
    const order = orderOf(contextUri);
    if (order.key === "index") return [];
    const id = playlistIdOf(contextUri);
    const songs = id ? this.playlistTracks[id] : contextUri.endsWith(":collection") ? this.likedTracks : [];
    return inOrder(songs ?? [], order);
  }

  /// Plays what a link from the terminal points to.
  async playLink(text: string) {
    try {
      const target = await resolveSpotifyLink(text);
      if (target.kind === "user") return this.showToast(t("Bir profil çalınamaz"));
      if (target.track) await this.playTrack(target.track);
      else await this.playContext(target.uri, false);
    } catch (err) {
      this.showToast(t("Bağlantı açılamadı: {0}", errorMessage(err)));
    }
  }

  async playContext(contextUri: string | undefined, shuffled: boolean) {
    if (!contextUri) return;
    const shown = shuffled ? [] : this.songsAsShown(contextUri);
    if (shown.length > 0) {
      if (this.shuffle) await this.toggleShuffle();
      await this.playTrack(shown[0], contextUri, 0, shown);
      return;
    }
    this.errorMessage = null;
    this.lastContextUri = contextUri;
    this.lastPlayIntent = { contextUri, shuffled };
    this.raisePlayedPlaylist(contextUri);
    this.playRequestedAt = performance.now();
    try {
      const wasShuffled = this.shuffle;
      this.shuffle = shuffled;
      const remote = this.remoteDeviceId;
      if (remote || this.officialPlayer) {
        const devId = remote ?? (await this.ensureOfficialReady());
        if (!devId) throw new Error(this.officialError ?? t("Ses motoru başlatılamadı."));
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
      this.errorMessage = errorMessage(err);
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
      this.errorMessage = errorMessage(err);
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
      this.errorMessage = errorMessage(err);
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
      this.errorMessage = errorMessage(err);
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
      this.errorMessage = errorMessage(err);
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
      this.errorMessage = errorMessage(err);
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
      this.showToast(next ? t("Karıştır açık") : t("Karıştır kapalı"));
    } catch (err) {
      this.shuffle = !next;
      this.errorMessage = errorMessage(err);
    }
  }

  private async applyRepeat(mode: RepeatMode) {
    const player = this.controlledPlayer;
    await (player?.setRepeat ? player.setRepeat(mode) : setRepeat(mode));
    this.repeatMode = mode;
  }

  async cycleRepeat() {
    const order: RepeatMode[] = ["off", "context", "track"];
    const next = order[(order.indexOf(this.repeatMode) + 1) % order.length];
    const prev = this.repeatMode;
    this.repeatMode = next;
    try {
      await this.applyRepeat(next);
      const label =
        next === "track" ? t("Tek parça tekrarı") : next === "context" ? t("Liste tekrarı") : t("Tekrar kapalı");
      this.showToast(label);
    } catch (err) {
      this.repeatMode = prev;
      this.errorMessage = errorMessage(err);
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
      this.volumeToSend = clamped;
      await (this.volumeSending ??= this.sendVolume());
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
      this.errorMessage = errorMessage(err);
    }
  }

  /// One at a time, and what the bar passed in the meantime is left out. Otherwise a long drag lines
  /// up hundreds of them, and the sound follows late.
  private async sendVolume() {
    try {
      while (this.volumeToSend !== null) {
        const volume = this.volumeToSend;
        this.volumeToSend = null;
        const player = this.controlledPlayer;
        await (player ? player.setVolume(volume) : setVolume(volume));
        // Another device is reached through Spotify, which refuses too many requests.
        if (!this.playsHere) await new Promise((done) => setTimeout(done, 300));
      }
    } finally {
      this.volumeSending = null;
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
    await this.likeTracks([track], !this.isTrackLiked(track.id));
  }

  async likeTracks(tracks: TrackItem[], liked = true) {
    const changed = dedupeTracks([], tracks).filter(
      (t) => this.isTrackLiked(t.id) !== liked && !this.pendingLikes.has(t.id)
    );
    if (changed.length === 0) {
      if (tracks.length > 1) this.showToast(liked ? t("Hepsi zaten beğenilmiş") : t("Hiçbiri beğenilmemiş"));
      return;
    }
    const ids = changed.map((t) => t.id);
    const mark = (value: boolean) => {
      this.likedIds = { ...this.likedIds, ...Object.fromEntries(ids.map((id) => [id, value])) };
    };
    ids.forEach((id) => this.pendingLikes.add(id));
    mark(liked);
    try {
      await setTracksLiked(ids, liked);
      const others = this.likedTracks.filter((t) => !ids.includes(t.id));
      const change = liked ? ids.length : -ids.length;
      this.likedTracks = liked ? [...changed, ...others] : others;
      this.likedTotal = Math.max(0, this.likedTotal + change);
      this.likedNextOffset = Math.max(0, this.likedNextOffset + change);
      const what = ids.length > 1 ? t("{0} şarkı beğenilenlere eklendi", ids.length) : t("Beğenilenlere eklendi");
      const undone = ids.length > 1 ? t("{0} şarkı beğenilenlerden çıkarıldı", ids.length) : t("Beğenilenlerden çıkarıldı");
      this.showToast(liked ? what : undone, ids.length > 1
        ? { label: t("Geri al"), run: () => void this.likeTracks(changed, !liked) }
        : null);
      for (const track of changed) {
        try {
          localStorage.setItem("spox:likeSync", JSON.stringify({ track, liked, ts: Date.now() }));
        } catch {
          // ignore storage quota
        }
      }
    } catch (err) {
      mark(!liked);
      this.errorMessage = errorMessage(err);
    } finally {
      ids.forEach((id) => this.pendingLikes.delete(id));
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

  /// `first` puts them right after the song that plays.
  /// Resolves to whether they got in.
  async enqueueTracks(tracks: TrackItem[], { first = false, done = "" } = {}): Promise<boolean> {
    if (tracks.length === 0) return false;
    const what = tracks.length > 1 ? t("{0} şarkı", tracks.length) : tracks[0].name;
    try {
      const uris = tracks.map((t) => t.uri);
      const player = this.controlledPlayer;
      if (player?.addToQueue && !first) {
        for (const uri of uris) await player.addToQueue(uri);
      } else {
        await addToQueue(uris, first);
      }
      this.queueVersion += 1;
      this.showToast(done || (first ? t("Sıradaki: {0}", what) : t("Sıraya eklendi: {0}", what)));
      return true;
    } catch (err) {
      this.showToast(t("Sıraya eklenemedi: {0}", errorMessage(err)));
      return false;
    }
  }

  /// The song that plays goes on until it was heard `times` times. Any other one waits in the queue
  /// that often. The copies stand in the queue, where the user sees them and can take them out.
  async playTimes(track: TrackItem, times: number) {
    const playing = this.playback?.track?.uri === track.uri;
    if (!playing) {
      const done = t("{0} sıraya {1} kez eklendi", track.name, times);
      return this.enqueueTracks(Array<TrackItem>(times).fill(track), { done });
    }
    // The queue would never get its turn.
    if (this.repeatMode === "track") {
      try {
        await this.applyRepeat("off");
      } catch (err) {
        this.showToast(t("Sıraya eklenemedi: {0}", errorMessage(err)));
        return false;
      }
    }
    const done = t("{0} toplam {1} kez çalacak", track.name, times);
    return this.enqueueTracks(Array<TrackItem>(times - 1).fill(track), { first: true, done });
  }

  /// Adds the songs in the order on screen, up to `QUEUE_LIST_MAX` of them.
  async enqueuePlaylist(id: string, uri: string) {
    try {
      const sorted = this.songsAsShown(uri);
      let songs = sorted.length > 0 ? sorted : (this.playlistTracks[id] ?? []);
      let total = Math.max(songs.length, this.playlistMeta[id]?.total ?? 0);
      if (songs.length === 0) {
        const page = await getPlaylistTracks(id, QUEUE_LIST_MAX, 0);
        [songs, total] = [page.items, page.total];
      }
      songs = songs.filter((song) => song.uri.startsWith("spotify:track:")).slice(0, QUEUE_LIST_MAX);
      if (songs.length === 0) return this.showToast(t("Bu listede sıraya eklenecek şarkı yok"));
      if ((await this.enqueueTracks(songs)) && total > QUEUE_LIST_MAX) {
        this.showToast(t("Listenin ilk {0} şarkısı sıraya eklendi", songs.length));
      }
    } catch (err) {
      this.showToast(t("Sıraya eklenemedi: {0}", errorMessage(err)));
    }
  }

  async startRadioForSeed(seedUri: string, label: string) {
    this.errorMessage = null;
    this.showToast(t("\"{0}\" radyosu hazırlanıyor...", label));
    try {
      // The radio belongs to no list. Set first, because the first song is noted down with it.
      this.lastContextUri = null;
      const usesOfficial = this.officialPlayer !== null;
      const tracks = await startRadio(seedUri, !usesOfficial);
      if (tracks.length === 0) {
        this.showToast(t("Benzer parça bulunamadı"));
        return;
      }
      if (usesOfficial) {
        const devId = await this.ensureOfficialReady();
        if (!devId) throw new Error(this.officialError ?? t("Ses motoru başlatılamadı."));
        await playOnDevice({
          deviceId: devId,
          uris: tracks.map((t) => t.uri),
        });
      } else {
        await this.refreshPlayback();
      }
      this.queueVersion += 1;
      this.showToast(t("\"{0}\" radyosu başladı ({1} parça)", label, tracks.length));
    } catch (err) {
      this.showToast(t("Radyo başlatılamadı: {0}", errorMessage(err)));
    }
  }

  /// Runs one change to a playlist after the ones before it are through.
  private editList<T>(job: () => Promise<T>): Promise<T> {
    const result = this.listEdits.then(job, job);
    this.listEdits = result.catch(() => {});
    return result;
  }

  /// Keeps the counts right after songs were put in or taken out.
  private countPlaylistSongs(playlistId: string, change: number, atEnd = false) {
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

  private setPlaylistSongs(playlistId: string, tracks: TrackItem[]) {
    this.playlistTracks = { ...this.playlistTracks, [playlistId]: tracks };
  }

  async addToPlaylist(
    playlistId: string,
    playlistName: string,
    tracks: TrackItem[],
    allowRepeat = false
  ) {
    if (tracks.length === 0) return;
    try {
      const added = await this.editList(() =>
        addTracksToPlaylist(playlistId, tracks.map((t) => t.uri), allowRepeat)
      );
      const left = [...added];
      const songs: TrackItem[] = [];
      const skipped: TrackItem[] = [];
      for (const track of tracks) {
        const at = left.indexOf(track.uri);
        (at < 0 ? skipped : songs).push(track);
        if (at >= 0) left.splice(at, 1);
      }
      if (songs.length > 0) {
        const loaded = this.playlistTracks[playlistId];
        // Append immediately if all pages are loaded so the open list reflects the addition.
        if (loaded && !this.playlistMeta[playlistId]?.hasMore) {
          const mine = songs.map((track) => ({
            ...track,
            addedBy: this.user?.displayName,
            addedById: this.user?.id,
            addedAt: Date.now(),
          }));
          this.setPlaylistSongs(playlistId, [...loaded, ...mine]);
        }
        this.countPlaylistSongs(playlistId, songs.length, true);
      }
      const again =
        skipped.length > 0
          ? {
              label: t("Yine de ekle"),
              run: () => void this.addToPlaylist(playlistId, playlistName, skipped, true),
            }
          : null;
      if (tracks.length === 1) {
        const name = tracks[0].name;
        this.showToast(
          again ? t("\"{0}\" zaten \"{1}\" listesinde", name, playlistName) : t("\"{0}\" listesine eklendi", playlistName),
          again
        );
      } else if (again) {
        const added = songs.length > 0 ? t("{0} şarkı \"{1}\" listesine eklendi, ", songs.length, playlistName) : "";
        this.showToast(t("{0}{1} şarkı zaten listede", added, skipped.length), again);
      } else {
        this.showToast(t("{0} şarkı \"{1}\" listesine eklendi", songs.length, playlistName));
      }
    } catch (err) {
      this.errorMessage = errorMessage(err);
    }
  }

  /// `rows` are the places in the loaded list. The same song may be in the list again.
  async removeFromPlaylist(playlistId: string, rows: number[]) {
    const before = this.playlistTracks[playlistId] ?? [];
    const picked = [...rows].sort((a, b) => a - b).filter((row) => before[row]);
    const songs = picked.map((row) => before[row]);
    if (songs.length === 0) return;
    try {
      const places = await this.editList(() =>
        removeTracksFromPlaylist(playlistId, picked.map((at) => ({ uri: before[at].uri, at })))
      );
      const gone = new Set(songs);
      this.setPlaylistSongs(
        playlistId,
        (this.playlistTracks[playlistId] ?? []).filter((t) => !gone.has(t))
      );
      this.countPlaylistSongs(playlistId, -songs.length);
      const what = songs.length > 1 ? t("{0} şarkı", songs.length) : songs[0].name;
      this.showToast(t("Listeden çıkarıldı: {0}", what), {
        label: t("Geri al"),
        run: () => void this.putBackIntoPlaylist(playlistId, songs, picked, places),
      });
    } catch (err) {
      this.errorMessage = errorMessage(err);
    }
  }

  private async putBackIntoPlaylist(
    playlistId: string,
    songs: TrackItem[],
    rows: number[],
    places: number[]
  ) {
    try {
      await this.editList(() =>
        putBackPlaylistTracks(playlistId, songs.map((song, i) => ({ uri: song.uri, at: places[i] })))
      );
      const loaded = this.playlistTracks[playlistId];
      if (loaded) {
        const next = [...loaded];
        songs.forEach((song, i) => next.splice(rows[i], 0, song));
        this.setPlaylistSongs(playlistId, next);
      }
      this.countPlaylistSongs(playlistId, songs.length);
      this.showToast(t("Listeye geri kondu: {0}", songs.length > 1 ? t("{0} şarkı", songs.length) : songs[0].name));
    } catch (err) {
      this.errorMessage = errorMessage(err);
    }
  }

  /// Like `removeFromPlaylist`, for songs that need not be loaded. `at` is their place in Spotify.
  async takeOutOfPlaylist(playlistId: string, songs: { uri: string; at: number }[]) {
    const places = await this.editList(() => removeTracksFromPlaylist(playlistId, songs));
    this.countPlaylistSongs(playlistId, -songs.length);
    void this.loadPlaylistTracks(playlistId, true);
    this.showToast(t("Listeden çıkarıldı: {0} şarkı", songs.length), {
      label: t("Geri al"),
      run: async () => {
        try {
          await this.editList(() =>
            putBackPlaylistTracks(playlistId, songs.map((song, i) => ({ uri: song.uri, at: places[i] })))
          );
          this.countPlaylistSongs(playlistId, songs.length);
          void this.loadPlaylistTracks(playlistId, true);
          this.showToast(t("Listeye geri kondu: {0} şarkı", songs.length));
        } catch (err) {
          this.errorMessage = errorMessage(err);
        }
      },
    });
  }

  playlistRestored({ playlist, added, skipped, problem }: RestoredPlaylist) {
    this.addPlaylistToList(playlist);
    if (problem) {
      this.errorMessage = t("\"{0}\" oluşturuldu ama yalnızca {1} şarkı eklenebildi: {2}", playlist.name, added, problem);
      return;
    }
    const left = skipped > 0 ? t(", {0} yerel dosya alınamadı", skipped) : "";
    this.showToast(t("\"{0}\" oluşturuldu: {1} şarkı{2}", playlist.name, added, left));
  }

  async createUserPlaylist(name: string, description: string, isPublic: boolean) {
    const created = await createPlaylist(name, description, isPublic);
    this.playlists = [created, ...this.playlists];
    this.showToast(t("\"{0}\" oluşturuldu", created.name));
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
        ? t("Çalma listesi güncellendi")
        : isPublic
          ? t("Çalma listesi güncellendi (Herkese Açık)")
          : t("Çalma listesi güncellendi (Gizli)")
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
    this.showToast(image ? t("Kapak fotoğrafı güncellendi") : t("Kapak fotoğrafı kaldırıldı"));
  }

  async togglePlaylistCollaborative(playlistId: string, collaborative: boolean) {
    try {
      await setPlaylistCollaborative(playlistId, collaborative);
      this.playlists = this.playlists.map((p) =>
        p.id === playlistId ? { ...p, collaborative } : p
      );
      this.showToast(
        collaborative
          ? t("Liste katkıya açıldı (Ortak Çalma Listesi)")
          : t("Ortak çalma listesi kapatıldı")
      );
    } catch (err) {
      this.errorMessage = errorMessage(err);
    }
  }

  /// Moves the songs in `rows` next to the one in row `to`: behind it when they go down.
  async reorderPlaylistTracks(playlistId: string, rows: number[], to: number, down: boolean) {
    const existing = this.playlistTracks[playlistId];
    if (!existing) return;
    const picked = new Set(rows.filter((row) => existing[row]));
    // The place is told by a song that stays.
    let target = to;
    while (picked.has(target)) target += down ? -1 : 1;
    if (picked.size === 0 || !existing[target]) return;
    const songs = [...picked].sort((a, b) => a - b).map((row) => existing[row]);
    const next = existing.filter((_, row) => !picked.has(row));
    next.splice(next.indexOf(existing[target]) + (down ? 1 : 0), 0, ...songs);
    if (next.every((song, row) => song === existing[row])) return;
    this.setPlaylistSongs(playlistId, next);
    const at = (row: number) => ({ uri: existing[row].uri, at: row });
    try {
      await this.editList(() =>
        movePlaylistTracks(playlistId, [...picked].map(at), at(target), down)
      );
    } catch (err) {
      // Other changes may have followed, so the real order comes from Spotify.
      await this.loadPlaylistTracks(playlistId, true);
      this.errorMessage = errorMessage(err);
    }
  }

  async copyShareLink(url: string, label = t("Bağlantı")) {
    try {
      await navigator.clipboard.writeText(url);
      this.showToast(t("{0} bağlantısı kopyalandı", label));
    } catch {
      this.showToast(t("Bağlantı kopyalanamadı"));
    }
  }

  async selectDevice(deviceId: string) {
    try {
      await transferPlayback(deviceId, true);
      await this.refreshPlayback();
    } catch (err) {
      this.errorMessage = errorMessage(err);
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
      this.showToast(t("Önbellek temizlendi"));
    } catch (err) {
      this.errorMessage = errorMessage(err);
    }
  }

  async startLocalAudio() {
    this.localEngineBusy = true;
    try {
      this.localEngine = await startLocalEngine();
    } catch (err) {
      if (this.localEngine) {
        this.localEngine.lastError = errorMessage(err);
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
      this.errorMessage = errorMessage(err);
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
      this.showToast(t("Ses motoru yeniden başlatıldı"));
    } catch (err) {
      this.errorMessage = errorMessage(err);
      if (this.localEngine) {
        this.localEngine.lastError = errorMessage(err);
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
      this.errorMessage = errorMessage(err);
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
      this.errorMessage = errorMessage(err);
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
