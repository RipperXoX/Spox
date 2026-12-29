import { t } from "../i18n";
import { isTauriRuntime, resolveSpotifyLink } from "../ipc/commands";
import { getBlend, joinBlend, leaveBlend, renameBlend, type Blend } from "../ipc/blend";
import { playlistEdits } from "./playlistEdits.svelte";
import { spotifyStore } from "./spotify.svelte";
import { tabsStore } from "./tabs.svelte";

/** More people than this do not fit into one Blend. */
export const MOST_MEMBERS = 10;

class BlendsStore {
  /** `null` is a playlist that is known not to be a Blend. */
  private known = $state.raw<Record<string, Blend | null>>({});
  /** The account that `known` belongs to. */
  private session = -1;
  /** Counts the Blends joined and left, so that the home page asks for its lists again. */
  changes = $state(0);

  of(playlistId: string): Blend | null {
    return this.known[playlistId] ?? null;
  }

  /** Every Blend belongs to Spotify, so other playlists cost no request. */
  async look(playlistId: string, ownerName: string | undefined) {
    if (!isTauriRuntime() || ownerName?.toLowerCase() !== "spotify") return;
    if (this.session !== spotifyStore.sessionEpoch) {
      this.session = spotifyStore.sessionEpoch;
      this.known = {};
    }
    if (this.known[playlistId] === null) return;
    const session = this.session;
    try {
      const found = await getBlend(playlistId);
      if (session === this.session) this.known = { ...this.known, [playlistId]: found };
    } catch {
      // The playlist itself works without this. The next visit asks again.
    }
  }

  async join(invitationId: string) {
    const uri = await joinBlend(invitationId);
    this.changes += 1;
    spotifyStore.showToast(t("Blend'e katıldın"));
    await this.open(uri).catch(() => {
      // A new playlist can take a moment until it can be read.
      void spotifyStore.loadAuthenticatedData(true);
    });
  }

  async open(uri: string) {
    const { playlist } = await resolveSpotifyLink(uri);
    if (!playlist) return;
    playlistEdits.show(playlist);
    tabsStore.openPlaylistTab(playlist);
  }

  async rename(playlistId: string, name: string) {
    await renameBlend(playlistId, name);
    this.changes += 1;
    spotifyStore.playlists = spotifyStore.playlists.map((p) => (p.id === playlistId ? { ...p, name } : p));
    tabsStore.renamePlaylistTab(playlistId, name);
  }

  async leave(playlistId: string) {
    await leaveBlend(playlistId);
    this.changes += 1;
    spotifyStore.playlists = spotifyStore.playlists.filter((p) => p.id !== playlistId);
    tabsStore.closeTab(`playlist:${playlistId}`);
    spotifyStore.showToast(t("Blend'den ayrıldın"));
  }
}

export const blends = new BlendsStore();
