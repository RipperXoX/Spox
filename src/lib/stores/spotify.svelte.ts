import {
  clearCache,
  getAuthStatus,
  getCacheStats,
  getCurrentUser,
  getDevices,
  getLikedTracks,
  getPlaybackState,
  getPlaylistTracks,
  getUserPlaylists,
  loginSpotify,
  logoutSpotify,
  nextTrack,
  pauseSpotify,
  playSpotify,
  previousTrack,
  searchSpotify,
  setVolume,
  transferPlayback,
  type AuthStatus,
  type CacheStats,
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
  searchResults = $state<SearchResults>({ tracks: [], playlists: [] });
  devices = $state<SpotifyDevice[]>([]);
  playback = $state<PlaybackState | null>(null);
  cacheStats = $state<CacheStats | null>(null);

  bootstrapping = $state(true);
  loginBusy = $state(false);
  searching = $state(false);
  errorMessage = $state<string | null>(null);

  get isAuthenticated(): boolean {
    return Boolean(this.authStatus?.authenticated && this.user);
  }

  async bootstrap() {
    this.bootstrapping = true;
    this.errorMessage = null;
    try {
      const [status, stats] = await Promise.all([getAuthStatus(), getCacheStats()]);
      this.authStatus = status;
      this.cacheStats = stats;

      if (status.authenticated) {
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
      this.playlistTracks = {};
      this.devices = [];
      this.playback = null;
      this.authStatus = await getAuthStatus();
      this.cacheStats = await getCacheStats();
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async loadAuthenticatedData(forceRefresh = false) {
    const [user, playlists, liked, devices, playback, stats] = await Promise.all([
      getCurrentUser(forceRefresh),
      getUserPlaylists(40, 0, forceRefresh),
      getLikedTracks(50, 0, forceRefresh),
      getDevices().catch(() => [] as SpotifyDevice[]),
      getPlaybackState().catch(() => null),
      getCacheStats().catch(() => null),
    ]);

    this.user = user;
    this.playlists = playlists;
    this.likedTracks = liked;
    this.devices = devices;
    this.playback = playback;
    if (stats) this.cacheStats = stats;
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
      this.searchResults = { tracks: [], playlists: [] };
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
}

export const spotifyStore = new SpotifyStore();
