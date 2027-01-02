import { errorMessage } from "../errorMessage";
import { fromEngine, t } from "../i18n";
import {
  downloadTracks,
  getDownloadsState,
  getPlaylistTracks,
  stopDownloads,
  type DownloadProgressPayload,
  type TrackItem,
} from "../ipc/commands";
import { loadJson, saveJson } from "../savedJson";
import { withoutRepeats } from "../withoutRepeats";
import { appState } from "./app.svelte";
import { spotifyStore } from "./spotify.svelte";

const DOWNLOADED_PLAYLISTS_KEY = "spox:downloaded-playlists:v1";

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

class DownloadsStore {
  downloadedIds = $state<Record<string, boolean>>({});
  downloadingIds = $state<Record<string, boolean>>({});
  /// Playlists and albums whose download runs or waits.
  downloadingLists = $state<Record<string, boolean>>({});
  downloadProgress = $state<DownloadProgressPayload | null>(null);
  downloadedPlaylists = $state<Record<string, DownloadedPlaylistSnapshot>>(loadJson(DOWNLOADED_PLAYLISTS_KEY, {}));
  private syncedDlPlaylistsOnce = false;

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
    const loaded = spotifyStore.playlistTracks[playlistId];
    if (loaded && loaded.length > 0) {
      return loaded.filter((t) => this.downloadedIds[t.id]).length;
    }
    return 0;
  }

  isPlaylistFullyDownloaded(playlistId: string): boolean {
    const loaded = spotifyStore.playlistTracks[playlistId] ?? [];
    const snap = this.downloadedPlaylists[playlistId];
    const saved = snap?.trackIds ?? [];
    if (loaded.length > 0 && loaded.length >= saved.length && !spotifyStore.playlistMeta[playlistId]?.hasMore) {
      return loaded.every((t) => this.downloadedIds[t.id]);
    }
    if (saved.length === 0 || !saved.every((id) => this.downloadedIds[id])) return false;
    // Songs may be missing from the snapshot: it held one page, or the list has grown since.
    const now = spotifyStore.playlists.find((p) => p.id === playlistId)?.trackCount ?? 0;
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
          spotifyStore.playlists.find((p) => p.id === snap.id)?.trackCount ?? snap.whole ?? 0
        ),
        complete: this.isPlaylistFullyDownloaded(snap.id),
      }))
      .filter((card) => card.readyCount > 0 && (card.complete || card.chosen))
      .sort((a, b) => b.readyCount - a.readyCount || b.updatedAt - a.updatedAt);
  }

  async syncDownloadedPlaylistsFromCache() {
    if (this.syncedDlPlaylistsOnce) return;
    const dlIds = Object.keys(this.downloadedIds);
    if (dlIds.length === 0 || spotifyStore.playlists.length === 0) return;
    this.syncedDlPlaylistsOnce = true;

    const dlSet = new Set(dlIds);
    const next = { ...this.downloadedPlaylists };
    let changed = false;

    for (const pl of spotifyStore.playlists.slice(0, 30)) {
      if (next[pl.id] && next[pl.id].trackIds.some((id) => dlSet.has(id))) {
        continue;
      }
      try {
        const existing = spotifyStore.playlistTracks[pl.id];
        const page = existing
          ? { items: existing, total: pl.trackCount, hasMore: spotifyStore.playlistMeta[pl.id]?.hasMore }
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
      saveJson(DOWNLOADED_PLAYLISTS_KEY, next);
    }
  }

  /// Lists that have songs on this computer show up offline. `page` holds the first songs of one.
  noteSongs(playlistId: string, page: { items: TrackItem[]; total: number; hasMore: boolean }) {
    const playlist = spotifyStore.playlists.find((p) => p.id === playlistId);
    if (!playlist || !page.items.some((track) => this.downloadedIds[track.id])) return;
    // The whole list may be known from its download.
    const known = this.downloadedPlaylists[playlistId];
    const keepKnown = page.hasMore && (known?.trackIds.length ?? 0) > page.items.length;
    if (this.keepsUp(known)) void this.downloadNew(known, page);
    this.keepSnapshot({
      id: playlist.id,
      uri: playlist.uri,
      name: playlist.name,
      ownerName: playlist.ownerName,
      imageUrl: playlist.imageUrl,
      mosaicUrls: playlist.mosaicUrls,
      trackIds: keepKnown ? known.trackIds : page.items.map((track) => track.id),
      whole: keepKnown ? known.whole : page.hasMore ? undefined : page.total,
      chosen: known?.chosen,
      updatedAt: Date.now(),
    });
  }

  /// Whether songs that come into the list are downloaded as well: the user downloaded the list and
  /// has not deleted it since.
  private keepsUp(list: DownloadedPlaylistSnapshot | undefined): list is DownloadedPlaylistSnapshot {
    return Boolean(list?.chosen && list.trackIds.some((id) => this.downloadedIds[id]));
  }

  /// Songs that came into a downloaded list elsewhere, for example on the phone.
  private async downloadNew(
    known: DownloadedPlaylistSnapshot,
    page: { items: TrackItem[]; total: number; hasMore: boolean }
  ) {
    const before = new Set(known.trackIds);
    let songs = page.items;
    if (page.hasMore) {
      if (page.total <= (known.whole ?? known.trackIds.length)) return;
      // The page is noted down right after this was called.
      await Promise.resolve();
      try {
        songs = await this.loadWholePlaylist(known.id, page.items);
      } catch {
        return;
      }
      const now = this.downloadedPlaylists[known.id] ?? known;
      this.keepSnapshot({ ...now, trackIds: songs.map((t) => t.id), whole: Math.max(page.total, songs.length) });
    }
    await this.downloadQuietly(songs.filter((track) => !before.has(track.id)));
  }

  /// The user put songs into a list in Spox.
  async songsAdded(playlistId: string, songs: TrackItem[]) {
    const known = this.downloadedPlaylists[playlistId];
    if (!this.keepsUp(known)) return;
    this.keepSnapshot({
      ...known,
      trackIds: [...new Set([...known.trackIds, ...songs.map((track) => track.id)])],
      whole: known.whole === undefined ? undefined : known.whole + songs.length,
    });
    await this.downloadQuietly(songs);
  }

  /// Nobody asked for it just now, so only a failure is worth a message.
  private async downloadQuietly(songs: TrackItem[]) {
    const missing = withoutRepeats([], songs).filter(
      (track) => track.uri.startsWith("spotify:track:") && !this.downloadedIds[track.id]
    );
    if (missing.length === 0) return;
    try {
      const result = await downloadTracks(missing, appState.downloadIncludeLyrics, appState.downloadIncludeCovers);
      await this.refreshDownloadedIds();
      const failed = missing.length - result.already - result.downloaded - result.notOffered;
      if (failed > 0 && !result.stopped) {
        spotifyStore.showToast(t("{0} parça indirildi, {1} parça indirilemedi", result.downloaded, failed));
      }
    } catch (e) {
      spotifyStore.showToast(t("İndirme hatası: {0}", errorMessage(e)));
    }
  }

  private keepSnapshot(snapshot: DownloadedPlaylistSnapshot) {
    this.downloadedPlaylists = { ...this.downloadedPlaylists, [snapshot.id]: snapshot };
    saveJson(DOWNLOADED_PLAYLISTS_KEY, this.downloadedPlaylists);
  }

  async refreshDownloadedIds() {
    try {
      const st = await getDownloadsState();
      const map: Record<string, boolean> = {};
      for (const item of st.items) {
        if (!item.missing) map[item.track.id] = true;
      }
      this.downloadedIds = map;
      if (st.items.length > 0 && spotifyStore.playlists.length > 0) {
        void this.syncDownloadedPlaylistsFromCache();
      }
    } catch {
      // ignore
    }
  }

  async downloadTrack(track: TrackItem) {
    if (this.downloadingIds[track.id]) return;
    this.downloadingIds = { ...this.downloadingIds, [track.id]: true };
    spotifyStore.showToast(t("\"{0}\" indiriliyor...", track.name));
    try {
      const result = await downloadTracks(
        [track],
        appState.downloadIncludeLyrics,
        appState.downloadIncludeCovers
      );
      if (result.downloaded + result.already > 0) {
        this.downloadedIds = { ...this.downloadedIds, [track.id]: true };
        spotifyStore.showToast(`"${track.name}" ${result.already ? t("zaten indirilmiş") : t("indirildi")}`);
      } else if (!result.stopped) {
        spotifyStore.showToast(t("\"{0}\" indirilemedi: {1}", track.name, fromEngine(result.problem ?? "")));
      }
    } catch (e) {
      spotifyStore.showToast(t("İndirme hatası: {0}", errorMessage(e)));
    } finally {
      const next = { ...this.downloadingIds };
      delete next[track.id];
      this.downloadingIds = next;
    }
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
      tracks = withoutRepeats([], tracks);
      if (tracks.length === 0) {
        spotifyStore.showToast(t("İndirilecek parça yok"));
        return;
      }
      const missing = tracks.filter((t) => !this.downloadedIds[t.id]).length;
      if (missing > 0) spotifyStore.showToast(t("{0} parça indiriliyor...", missing));
      const result = await downloadTracks(
        tracks,
        appState.downloadIncludeLyrics,
        appState.downloadIncludeCovers
      );
      await this.refreshDownloadedIds();
      if (playlistInfo && result.downloaded + result.already > 0) {
        this.keepSnapshot({
          id: playlistInfo.id,
          uri: playlistInfo.uri,
          name: playlistInfo.name,
          ownerName: playlistInfo.ownerName ?? "",
          imageUrl: playlistInfo.imageUrl ?? null,
          mosaicUrls: playlistInfo.mosaicUrls,
          trackIds: tracks.map((t) => t.id),
          whole: Math.max(
            tracks.length,
            spotifyStore.playlistMeta[playlistInfo.id]?.total ?? 0,
            spotifyStore.playlists.find((p) => p.id === playlistInfo.id)?.trackCount ?? 0
          ),
          chosen: true,
          updatedAt: Date.now(),
        });
      }
      const failed = tracks.length - result.already - result.downloaded;
      if (result.stopped) {
        spotifyStore.showToast(t("İndirme durduruldu, {0} parça indirildi", result.downloaded));
      } else if (failed > 0 && failed === result.notOffered) {
        spotifyStore.showToast(
          t("{0} parça indirildi, {1} parçayı Spotify ülkende sunmuyor ya da kaldırmış", result.downloaded, failed)
        );
      } else if (failed > 0) {
        spotifyStore.showToast(t("{0} parça indirildi, {1} parça indirilemedi", result.downloaded, failed));
      } else if (result.downloaded > 0) {
        spotifyStore.showToast(t("{0} parça indirildi", result.downloaded));
      } else {
        spotifyStore.showToast(t("Hepsi zaten indirilmiş"));
      }
    } catch (e) {
      spotifyStore.showToast(t("İndirme hatası: {0}", errorMessage(e)));
    } finally {
      const next = { ...this.downloadingLists };
      delete next[listId];
      this.downloadingLists = next;
    }
  }

  stopDownloads() {
    void stopDownloads().catch((e) => spotifyStore.showToast(t("İndirme durdurulamadı: {0}", errorMessage(e))));
  }

  /// A playlist page holds only the songs loaded so far.
  private async loadWholePlaylist(playlistId: string, tracks: TrackItem[]): Promise<TrackItem[]> {
    while (spotifyStore.playlistMeta[playlistId]?.hasMore) {
      const before = spotifyStore.playlistMeta[playlistId].nextOffset;
      if (spotifyStore.playlistMeta[playlistId].loadingMore) {
        await new Promise((resolve) => setTimeout(resolve, 200));
        continue;
      }
      await spotifyStore.loadMorePlaylistTracks(playlistId);
      if ((spotifyStore.playlistMeta[playlistId]?.nextOffset ?? 0) <= before) {
        throw new Error(t("Listenin tamamı yüklenemedi. Yeniden dene."));
      }
    }
    return spotifyStore.playlistTracks[playlistId] ?? tracks;
  }
}

export const downloadsStore = new DownloadsStore();
