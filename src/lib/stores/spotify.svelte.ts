import {
  activateLocalEngine,
  clearCache,
  getAuthStatus,
  getCacheStats,
  getCurrentUser,
  getDevices,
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
  playSpotify,
  previousTrack,
  searchSpotify,
  seekLocal,
  setVolume,
  startLocalEngine,
  stopLocalEngine,
  transferPlayback,
  type AuthStatus,
  type CacheStats,
  type LocalEngineStatus,
  type PlaybackState,
  type PlaylistSummary,
  type SearchResults,
  type SpotifyDevice,
  type SpotifyUser,
  type TrackItem,
} from "../ipc/commands";

class SpotifyStore {
  authStatus = $state<AuthStatus | null>(null);
  user = $state<SpotifyUser | null>(null);
  playlists = $state<PlaylistSummary[]>([]);
  likedTracks = $state<TrackItem[]>([]);
  playlistTracks = $state<Record<string, TrackItem[]>>({});
  searchResults = $state<SearchResults>({ tracks: [], playlists: [], artists: [], albums: [] });
  devices = $state<SpotifyDevice[]>([]);
  playback = $state<PlaybackState | null>(null);
  cacheStats = $state<CacheStats | null>(null);
  localEngine = $state<LocalEngineStatus | null>(null);

  bootstrapping = $state(true);
  loginBusy = $state(false);
  localEngineBusy = $state(false);
  searching = $state(false);
  likedLoaded = $state(false);
  errorMessage = $state<string | null>(null);
  private unlistenLocal: (() => void) | null = null;

  get isAuthenticated(): boolean {
    return Boolean(this.authStatus?.authenticated);
  }

  async bootstrap() {
    this.bootstrapping = true;
    this.errorMessage = null;
    try {
      const [status, stats, engine] = await Promise.all([
        getAuthStatus(),
        getCacheStats(),
        getLocalEngineStatus(),
      ]);
      this.authStatus = status;
      this.cacheStats = stats;
      this.localEngine = engine;

      if (!this.unlistenLocal) {
        this.unlistenLocal = await listenLocalPlayerEvents((payload) => {
          this.localEngine = payload.status;
          const localTrack = payload.status.currentTrack;
          if (localTrack) {
            this.playback = {
              isPlaying: payload.status.isPlaying,
              progressMs: payload.status.positionMs,
              device: {
                id: "local-spox",
                name: payload.status.deviceName,
                deviceType: "Computer",
                isActive: true,
                volumePercent: payload.status.volumePercent,
              },
              track: localTrack,
            };
          } else if (this.playback) {
            this.playback.isPlaying = payload.status.isPlaying;
            this.playback.progressMs = payload.status.positionMs;
          }
        });
      }

      if (status.authenticated) {
        // Start local librespot session first so SpClient loads profile & playlists with zero 429!
        if (!engine.running) {
          await this.startLocalAudio();
        }
        await this.loadAuthenticatedData(false);
      }
    } catch (err) {
      this.errorMessage = String(err);
    } finally {
      this.bootstrapping = false;
    }
  }

  async login(clientId?: string) {
    this.loginBusy = true;
    this.errorMessage = null;
    try {
      const user = await loginSpotify(clientId);
      this.user = user;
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
    try {
      await logoutSpotify();
      this.user = null;
      this.playlists = [];
      this.likedTracks = [];
      this.likedLoaded = false;
      this.playlistTracks = {};
      this.devices = [];
      this.playback = null;
      this.authStatus = await getAuthStatus();
      this.cacheStats = await getCacheStats();
      this.localEngine = await getLocalEngineStatus();
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async loadAuthenticatedData(forceRefresh = false) {
    this.errorMessage = null;
    try {
      this.user = await getCurrentUser(forceRefresh);
    } catch (err) {
      this.errorMessage = String(err);
    }

    try {
      this.playlists = await getUserPlaylists(40, 0, forceRefresh);
      if (this.playlists.length > 0) {
        this.errorMessage = null;
      }
    } catch (err) {
      this.errorMessage = String(err);
    }

    const remotePlayback = await getPlaybackState().catch(() => null);
    if (remotePlayback) {
      this.playback = remotePlayback;
    } else if (this.localEngine?.currentTrack) {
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
    }

    this.devices = await getDevices().catch(() => this.devices);
    this.cacheStats = await getCacheStats().catch(() => this.cacheStats);
  }

  async loadLikedTracks(forceRefresh = false) {
    if (!forceRefresh && this.likedLoaded) return;
    try {
      this.likedTracks = await getLikedTracks(50, 0, forceRefresh);
      this.likedLoaded = true;
      this.errorMessage = null;
      this.cacheStats = await getCacheStats().catch(() => this.cacheStats);
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async loadPlaylistTracks(playlistId: string, forceRefresh = false) {
    if (!forceRefresh && this.playlistTracks[playlistId]) return;
    try {
      const tracks = await getPlaylistTracks(playlistId, 50, 0, forceRefresh);
      this.playlistTracks = { ...this.playlistTracks, [playlistId]: tracks };
      this.cacheStats = await getCacheStats().catch(() => this.cacheStats);
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async search(query: string) {
    const trimmed = query.trim();
    if (!trimmed) {
      this.searchResults = { tracks: [], playlists: [], artists: [], albums: [] };
      return;
    }
    this.searching = true;
    this.errorMessage = null;
    try {
      this.searchResults = await searchSpotify(trimmed, 20);
    } catch (err) {
      this.errorMessage = String(err);
    } finally {
      this.searching = false;
    }
  }

  async refreshPlayback() {
    if (!this.isAuthenticated) return;
    try {
      const [playback, devices] = await Promise.all([
        getPlaybackState(),
        getDevices().catch(() => this.devices),
      ]);
      this.playback = playback;
      this.devices = devices;
    } catch {
      // Silent background refresh failure to avoid disrupting listening
    }
  }

  async playTrack(track: TrackItem, contextUri?: string) {
    this.errorMessage = null;
    try {
      await playSpotify({
        contextUri,
        trackUri: track.uri,
      });
      await this.refreshPlayback();
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async togglePlayPause() {
    this.errorMessage = null;
    try {
      if (this.playback?.isPlaying) {
        await pauseSpotify();
      } else {
        await playSpotify();
      }
      await this.refreshPlayback();
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async next() {
    try {
      await nextTrack();
      await this.refreshPlayback();
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async previous() {
    try {
      await previousTrack();
      await this.refreshPlayback();
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async changeVolume(percent: number) {
    try {
      await setVolume(Math.round(percent));
      if (this.playback?.device) {
        this.playback.device.volumePercent = Math.round(percent);
      }
    } catch (err) {
      this.errorMessage = String(err);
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
    try {
      await clearCache();
      this.playlistTracks = {};
      this.cacheStats = await getCacheStats();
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
    } catch (err) {
      this.errorMessage = String(err);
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
    try {
      await seekLocal(positionMs);
      if (this.playback) {
        this.playback.progressMs = positionMs;
      }
    } catch (err) {
      this.errorMessage = String(err);
    }
  }
}

export const spotifyStore = new SpotifyStore();
