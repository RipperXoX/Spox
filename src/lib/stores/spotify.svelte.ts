import {
  activateLocalEngine,
  addToQueue,
  addTrackToPlaylist,
  clearCache,
  createPlaylist,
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
  removeSavedTrack,
  removeTrackFromPlaylist,
  saveTrack,
  searchSpotify,
  seekLocal,
  setRepeat,
  setShuffle,
  setVolume,
  startLocalEngine,
  stopLocalEngine,
  transferPlayback,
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

interface PlaylistPageMeta {
  total: number;
  hasMore: boolean;
  loadingMore: boolean;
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

  playlistTracks = $state<Record<string, TrackItem[]>>({});
  playlistMeta = $state<Record<string, PlaylistPageMeta>>({});
  playlistLoadedWithEngine = $state<Record<string, boolean>>({});

  searchQuery = $state("");
  searchResults = $state<SearchResults>({ tracks: [], playlists: [], artists: [], albums: [] });
  devices = $state<SpotifyDevice[]>([]);
  playback = $state<PlaybackState | null>(null);
  cacheStats = $state<CacheStats | null>(null);
  localEngine = $state<LocalEngineStatus | null>(null);

  shuffle = $state(false);
  repeatMode = $state<RepeatMode>("off");
  muted = $state(false);
  lastVolume = $state(70);

  bootstrapping = $state(true);
  loginBusy = $state(false);
  localEngineBusy = $state(false);
  searching = $state(false);
  errorMessage = $state<string | null>(null);
  toastMessage = $state<string | null>(null);

  private toastTimer: ReturnType<typeof setTimeout> | null = null;
  private unlistenLocal: (() => void) | null = null;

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
      this.shuffle = engine.shuffle;
      this.repeatMode = engine.repeatMode;

      if (!this.unlistenLocal) {
        this.unlistenLocal = await listenLocalPlayerEvents((payload) => {
          this.localEngine = payload.status;
          this.shuffle = payload.status.shuffle;
          this.repeatMode = payload.status.repeatMode;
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
      this.likedTotal = 0;
      this.likedHasMore = false;
      this.likedLoaded = false;
      this.likedLoadedWithEngine = false;
      this.likedIds = {};
      this.playlistTracks = {};
      this.playlistMeta = {};
      this.playlistLoadedWithEngine = {};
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
    if (this.likedLoadingMore) return;
    if (!forceRefresh && this.likedLoaded) return;
    const withEngine = Boolean(this.localEngine?.running);
    this.likedLoadingMore = true;
    try {
      const page = await getLikedTracks(100, 0, forceRefresh);
      this.likedTracks = page.items;
      this.likedTotal = page.total;
      this.likedHasMore = page.hasMore;
      this.likedLoaded = true;
      this.likedLoadedWithEngine = withEngine;
      const nextMap: Record<string, boolean> = {};
      for (const t of page.items) nextMap[t.id] = true;
      this.likedIds = nextMap;
      this.errorMessage = null;
      this.cacheStats = await getCacheStats().catch(() => this.cacheStats);

      // Quietly prefetch the 2nd batch right away so scrolling past 100 tracks feels instant.
      if (page.hasMore) {
        setTimeout(() => {
          if (this.likedHasMore && !this.likedLoadingMore && this.likedTracks.length === page.items.length) {
            void this.loadMoreLikedTracks();
          }
        }, 120);
      }
    } catch (err) {
      this.likedLoaded = true;
      this.likedLoadedWithEngine = withEngine;
      this.errorMessage = String(err);
    } finally {
      this.likedLoadingMore = false;
    }
  }

  async loadMoreLikedTracks() {
    if (this.likedLoadingMore || !this.likedHasMore) return;
    this.likedLoadingMore = true;
    try {
      const offset = this.likedTracks.length;
      const page = await getLikedTracks(100, offset, false);
      this.likedTracks = [...this.likedTracks, ...page.items];
      this.likedTotal = Math.max(page.total, this.likedTracks.length);
      this.likedHasMore = page.hasMore && page.items.length > 0;
      const updated = { ...this.likedIds };
      for (const t of page.items) updated[t.id] = true;
      this.likedIds = updated;
    } catch {
      // keep existing items smoothly
    } finally {
      this.likedLoadingMore = false;
    }
  }

  async loadPlaylistTracks(playlistId: string, forceRefresh = false) {
    if (this.playlistMeta[playlistId]?.loadingMore) return;
    if (!forceRefresh && this.playlistTracks[playlistId]) return;
    const withEngine = Boolean(this.localEngine?.running);
    this.playlistMeta = {
      ...this.playlistMeta,
      [playlistId]: {
        total: this.playlistMeta[playlistId]?.total ?? 0,
        hasMore: false,
        loadingMore: true,
      },
    };
    try {
      const page = await getPlaylistTracks(playlistId, 100, 0, forceRefresh);
      this.playlistTracks = { ...this.playlistTracks, [playlistId]: page.items };
      this.playlistLoadedWithEngine = { ...this.playlistLoadedWithEngine, [playlistId]: withEngine };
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
      if (!this.playlistTracks[playlistId]) {
        this.playlistTracks = { ...this.playlistTracks, [playlistId]: [] };
      }
      this.playlistLoadedWithEngine = { ...this.playlistLoadedWithEngine, [playlistId]: withEngine };
      this.errorMessage = String(err);
      this.playlistMeta = {
        ...this.playlistMeta,
        [playlistId]: { total: 0, hasMore: false, loadingMore: false },
      };
    }
  }

  async loadMorePlaylistTracks(playlistId: string) {
    const meta = this.playlistMeta[playlistId];
    if (!meta || meta.loadingMore || !meta.hasMore) return;
    this.playlistMeta = {
      ...this.playlistMeta,
      [playlistId]: { ...meta, loadingMore: true },
    };
    try {
      const existing = this.playlistTracks[playlistId] ?? [];
      const page = await getPlaylistTracks(playlistId, 100, existing.length, false);
      const merged = [...existing, ...page.items];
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
      this.playlistMeta = {
        ...this.playlistMeta,
        [playlistId]: { ...meta, loadingMore: false },
      };
    }
  }

  async search(query: string) {
    this.searchQuery = query;
    const trimmed = query.trim();
    if (!trimmed) {
      this.searchResults = { tracks: [], playlists: [], artists: [], albums: [] };
      return;
    }
    this.searching = true;
    this.errorMessage = null;
    try {
      this.searchResults = await searchSpotify(trimmed, 24);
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
      if (playback) {
        this.playback = playback;
      }
      this.devices = devices;
    } catch {
      // silent background refresh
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
    if (clamped > 0) {
      this.lastVolume = clamped;
      this.muted = false;
    } else {
      this.muted = true;
    }
    try {
      await setVolume(clamped);
      if (this.playback?.device) {
        this.playback.device.volumePercent = clamped;
      }
      if (this.localEngine) {
        this.localEngine.volumePercent = clamped;
      }
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async toggleMute() {
    if (this.muted) {
      await this.changeVolume(this.lastVolume || 70);
    } else {
      const current = this.playback?.device?.volumePercent ?? this.localEngine?.volumePercent ?? 70;
      if (current > 0) this.lastVolume = current;
      await this.changeVolume(0);
    }
  }

  async nudgeVolume(delta: number) {
    const current = this.playback?.device?.volumePercent ?? this.localEngine?.volumePercent ?? 70;
    await this.changeVolume(current + delta);
  }

  async toggleLikeTrack(track: TrackItem) {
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
    } catch (err) {
      this.likedIds = { ...this.likedIds, [track.id]: currentlyLiked };
      this.errorMessage = String(err);
    }
  }

  async enqueueTrack(track: TrackItem) {
    try {
      await addToQueue(track.uri);
      this.showToast(`Sıraya eklendi: ${track.name}`);
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async addToPlaylist(playlistId: string, playlistName: string, track: TrackItem) {
    try {
      await addTrackToPlaylist(playlistId, track.uri);
      this.showToast(`"${playlistName}" listesine eklendi`);
    } catch (err) {
      this.errorMessage = String(err);
    }
  }

  async removeFromPlaylist(playlistId: string, track: TrackItem) {
    try {
      await removeTrackFromPlaylist(playlistId, track.uri);
      const existing = this.playlistTracks[playlistId] ?? [];
      this.playlistTracks = {
        ...this.playlistTracks,
        [playlistId]: existing.filter((t) => t.uri !== track.uri),
      };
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

  async editUserPlaylist(playlistId: string, name: string, description: string) {
    await updatePlaylistDetails(playlistId, name, description);
    this.playlists = this.playlists.map((p) =>
      p.id === playlistId ? { ...p, name, description } : p
    );
    this.showToast("Çalma listesi güncellendi");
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
      this.playlistMeta = {};
      this.likedLoaded = false;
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
