import { errorMessage } from "../errorMessage";
import { t } from "../i18n";
import {
  addTracksToPlaylist,
  createPlaylist,
  movePlaylistTracks,
  putBackPlaylistTracks,
  removePlaylistCover,
  removeTracksFromPlaylist,
  setPlaylistCollaborative,
  updatePlaylistDetails,
  uploadPlaylistCover,
  type PlaylistSummary,
  type TrackItem,
} from "../ipc/commands";
import type { RestoredPlaylist } from "../ipc/lists";
import { downloadsStore } from "./downloads.svelte";
import { spotifyStore } from "./spotify.svelte";
import { tabsStore } from "./tabs.svelte";

class PlaylistEdits {
  /// Changes to a playlist go out one after the other. Each one builds on the one before.
  private edits: Promise<unknown> = Promise.resolve();

  /// Runs one change to a playlist after the ones before it are through.
  private inTurn<T>(job: () => Promise<T>): Promise<T> {
    const result = this.edits.then(job, job);
    this.edits = result.catch(() => {});
    return result;
  }

  /// Keeps the counts right after songs were put in or taken out.
  private countSongs(playlistId: string, change: number, atEnd = false) {
    const meta = spotifyStore.playlistMeta[playlistId];
    if (meta) {
      spotifyStore.playlistMeta = {
        ...spotifyStore.playlistMeta,
        [playlistId]: {
          ...meta,
          total: Math.max(0, meta.total + change),
          nextOffset: atEnd && meta.hasMore ? meta.nextOffset : Math.max(0, meta.nextOffset + change),
        },
      };
    }
    spotifyStore.playlists = spotifyStore.playlists.map((p) =>
      p.id === playlistId ? { ...p, trackCount: Math.max(0, p.trackCount + change) } : p
    );
    spotifyStore.rememberPlaylists();
  }

  private setSongs(playlistId: string, tracks: TrackItem[]) {
    spotifyStore.playlistTracks = { ...spotifyStore.playlistTracks, [playlistId]: tracks };
  }

  async addSongs(
    playlistId: string,
    playlistName: string,
    tracks: TrackItem[],
    allowRepeat = false
  ) {
    if (tracks.length === 0) return;
    try {
      const added = await this.inTurn(() =>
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
        const loaded = spotifyStore.playlistTracks[playlistId];
        // Append immediately if all pages are loaded so the open list reflects the addition.
        if (loaded && !spotifyStore.playlistMeta[playlistId]?.hasMore) {
          const mine = songs.map((track) => ({
            ...track,
            addedBy: spotifyStore.user?.displayName,
            addedById: spotifyStore.user?.id,
            addedAt: Date.now(),
          }));
          this.setSongs(playlistId, [...loaded, ...mine]);
        }
        this.countSongs(playlistId, songs.length, true);
        void downloadsStore.songsAdded(playlistId, songs);
      }
      const again =
        skipped.length > 0
          ? {
              label: t("Yine de ekle"),
              run: () => void this.addSongs(playlistId, playlistName, skipped, true),
            }
          : null;
      if (tracks.length === 1) {
        const name = tracks[0].name;
        spotifyStore.showToast(
          again ? t("\"{0}\" zaten \"{1}\" listesinde", name, playlistName) : t("\"{0}\" listesine eklendi", playlistName),
          again
        );
      } else if (again) {
        const added = songs.length > 0 ? t("{0} şarkı \"{1}\" listesine eklendi, ", songs.length, playlistName) : "";
        spotifyStore.showToast(t("{0}{1} şarkı zaten listede", added, skipped.length), again);
      } else {
        spotifyStore.showToast(t("{0} şarkı \"{1}\" listesine eklendi", songs.length, playlistName));
      }
    } catch (err) {
      spotifyStore.errorMessage = errorMessage(err);
    }
  }

  /// `rows` are the places in the loaded list. The same song may be in the list again.
  async removeSongs(playlistId: string, rows: number[]) {
    const before = spotifyStore.playlistTracks[playlistId] ?? [];
    const picked = [...rows].sort((a, b) => a - b).filter((row) => before[row]);
    const songs = picked.map((row) => before[row]);
    if (songs.length === 0) return;
    try {
      const places = await this.inTurn(() =>
        removeTracksFromPlaylist(playlistId, picked.map((at) => ({ uri: before[at].uri, at })))
      );
      const gone = new Set(songs);
      this.setSongs(
        playlistId,
        (spotifyStore.playlistTracks[playlistId] ?? []).filter((t) => !gone.has(t))
      );
      this.countSongs(playlistId, -songs.length);
      const what = songs.length > 1 ? t("{0} şarkı", songs.length) : songs[0].name;
      spotifyStore.showToast(t("Listeden çıkarıldı: {0}", what), {
        label: t("Geri al"),
        run: () => void this.putBack(playlistId, songs, picked, places),
      });
    } catch (err) {
      spotifyStore.errorMessage = errorMessage(err);
    }
  }

  private async putBack(
    playlistId: string,
    songs: TrackItem[],
    rows: number[],
    places: number[]
  ) {
    try {
      await this.inTurn(() =>
        putBackPlaylistTracks(playlistId, songs.map((song, i) => ({ uri: song.uri, at: places[i] })))
      );
      const loaded = spotifyStore.playlistTracks[playlistId];
      if (loaded) {
        const next = [...loaded];
        songs.forEach((song, i) => next.splice(rows[i], 0, song));
        this.setSongs(playlistId, next);
      }
      this.countSongs(playlistId, songs.length);
      spotifyStore.showToast(t("Listeye geri kondu: {0}", songs.length > 1 ? t("{0} şarkı", songs.length) : songs[0].name));
    } catch (err) {
      spotifyStore.errorMessage = errorMessage(err);
    }
  }

  /// Like `removeSongs`, for songs that need not be loaded. `at` is their place in Spotify.
  async takeOut(playlistId: string, songs: { uri: string; at: number }[]) {
    const places = await this.inTurn(() => removeTracksFromPlaylist(playlistId, songs));
    this.countSongs(playlistId, -songs.length);
    void spotifyStore.loadPlaylistTracks(playlistId, true);
    spotifyStore.showToast(t("Listeden çıkarıldı: {0} şarkı", songs.length), {
      label: t("Geri al"),
      run: async () => {
        try {
          await this.inTurn(() =>
            putBackPlaylistTracks(playlistId, songs.map((song, i) => ({ uri: song.uri, at: places[i] })))
          );
          this.countSongs(playlistId, songs.length);
          void spotifyStore.loadPlaylistTracks(playlistId, true);
          spotifyStore.showToast(t("Listeye geri kondu: {0} şarkı", songs.length));
        } catch (err) {
          spotifyStore.errorMessage = errorMessage(err);
        }
      },
    });
  }

  restored({ playlist, added, skipped, problem }: RestoredPlaylist) {
    this.show(playlist);
    if (problem) {
      spotifyStore.errorMessage = t("\"{0}\" oluşturuldu ama yalnızca {1} şarkı eklenebildi: {2}", playlist.name, added, problem);
      return;
    }
    const left = skipped > 0 ? t(", {0} yerel dosya alınamadı", skipped) : "";
    spotifyStore.showToast(t("\"{0}\" oluşturuldu: {1} şarkı{2}", playlist.name, added, left));
  }

  async create(name: string, description: string, isPublic: boolean) {
    const created = await createPlaylist(name, description, isPublic);
    spotifyStore.playlists = [created, ...spotifyStore.playlists];
    spotifyStore.showToast(t("\"{0}\" oluşturuldu", created.name));
    return created;
  }

  async rename(
    playlistId: string,
    name: string,
    description: string,
    isPublic?: boolean
  ) {
    await updatePlaylistDetails(playlistId, name, description, isPublic);
    spotifyStore.playlists = spotifyStore.playlists.map((p) =>
      p.id === playlistId ? { ...p, name, description } : p
    );
    spotifyStore.showToast(
      isPublic === undefined
        ? t("Çalma listesi güncellendi")
        : isPublic
          ? t("Çalma listesi güncellendi (Herkese Açık)")
          : t("Çalma listesi güncellendi (Gizli)")
    );
  }

  /// Shows a playlist in the library before Spotify's own list has it.
  show(playlist: PlaylistSummary) {
    if (spotifyStore.playlists.some((p) => p.id === playlist.id)) return;
    spotifyStore.playlists = [playlist, ...spotifyStore.playlists];
    spotifyStore.rememberPlaylists();
  }

  /// `image` is a data URL, or null to go back to the cover Spotify makes from the songs.
  async setCover(playlistId: string, image: string | null) {
    let imageUrl: string | null = null;
    if (image) imageUrl = await uploadPlaylistCover(playlistId, image);
    else await removePlaylistCover(playlistId);
    // Shown right away: Spotify's list takes a moment to carry the new cover.
    const shown = image ? (imageUrl ?? image) : null;
    spotifyStore.playlists = spotifyStore.playlists.map((p) =>
      p.id === playlistId ? { ...p, imageUrl: shown, mosaicUrls: [] } : p
    );
    if (!image || imageUrl) spotifyStore.rememberPlaylists();
    tabsStore.setPlaylistTabCover(playlistId, image ? imageUrl : null);
    spotifyStore.showToast(image ? t("Kapak fotoğrafı güncellendi") : t("Kapak fotoğrafı kaldırıldı"));
  }

  async setCollaborative(playlistId: string, collaborative: boolean) {
    try {
      await setPlaylistCollaborative(playlistId, collaborative);
      spotifyStore.playlists = spotifyStore.playlists.map((p) =>
        p.id === playlistId ? { ...p, collaborative } : p
      );
      spotifyStore.showToast(
        collaborative
          ? t("Liste katkıya açıldı (Ortak Çalma Listesi)")
          : t("Ortak çalma listesi kapatıldı")
      );
    } catch (err) {
      spotifyStore.errorMessage = errorMessage(err);
    }
  }

  /// Moves the songs in `rows` next to the one in row `to`: behind it when they go down.
  async moveSongs(playlistId: string, rows: number[], to: number, down: boolean) {
    const existing = spotifyStore.playlistTracks[playlistId];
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
    this.setSongs(playlistId, next);
    const at = (row: number) => ({ uri: existing[row].uri, at: row });
    try {
      await this.inTurn(() =>
        movePlaylistTracks(playlistId, [...picked].map(at), at(target), down)
      );
    } catch (err) {
      // Other changes may have followed, so the real order comes from Spotify.
      await spotifyStore.loadPlaylistTracks(playlistId, true);
      spotifyStore.errorMessage = errorMessage(err);
    }
  }
}

export const playlistEdits = new PlaylistEdits();
