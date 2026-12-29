import { t } from "../i18n";
import { isTauriRuntime, resolveSpotifyLink } from "../ipc/commands";
import { createBlend, getBlend, joinBlend, leaveBlend, renameBlend, type Blend } from "../ipc/blend";
import { appState } from "./app.svelte";
import { playlistEdits } from "./playlistEdits.svelte";
import { spotifyStore } from "./spotify.svelte";
import { tabsStore } from "./tabs.svelte";

/** More people than this do not fit into one Blend. */
export const MOST_MEMBERS = 10;

const COVERS_KEY = "spox:blend-covers";
const LISTS_KEY = "spox:blend-lists";
const STORIES_KEY = "spox:blend-stories";
/** How often to ask whether the friend has joined, and for how long. */
const ASK_EVERY_MS = 10_000;
const ASK_FOR_MS = 15 * 60_000;
const GATHER_AGAIN_MS = 30_000;

function saved<T>(key: string): Record<string, T> {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "{}") ?? {};
  } catch {
    return {};
  }
}

class BlendsStore {
  /** Pictures the user chose, as data URLs. Spotify makes the cover of a Blend and takes no other. */
  private covers = $state.raw<Record<string, string>>(saved(COVERS_KEY));
  /** `null` is a playlist that is known not to be a Blend. */
  private known = $state.raw<Record<string, Blend | null>>({});
  private asked = new Set<string>();
  private meeting: Promise<void> = Promise.resolve();
  /** The account that `known` belongs to. */
  private session = -1;
  /** Whether a list of Spotify in the library is a Blend. That never changes, so it is asked once. */
  private lists = $state.raw<Record<string, boolean>>(saved(LISTS_KEY));
  private gathering = false;
  private gatherTimer: ReturnType<typeof setTimeout> | undefined;
  /** The Blends whose story was shown. */
  private told = saved<boolean>(STORIES_KEY);
  /** Joined just now, so its story comes even when Spotify has no numbers yet. */
  private fresh: string | null = null;
  /** The story on the screen. */
  story = $state.raw<{ playlistId: string; name: string } | null>(null);
  /** The link of an invitation that nobody has taken yet. */
  invitation = $state<string | null>(null);
  private askTimer: ReturnType<typeof setInterval> | undefined;
  /** Counts the Blends joined and left, so that the home page asks for its lists again. */
  changes = $state(0);

  of(playlistId: string): Blend | null {
    return this.known[playlistId] ?? null;
  }

  coverOf(playlistId: string | undefined): string | null {
    return (playlistId && this.covers[playlistId]) || null;
  }

  isBlend(playlistId: string): boolean {
    return this.lists[playlistId] === true;
  }

  /** Asks for the people of a Blend that is only shown as a card, one after the other. */
  meet(playlistId: string) {
    if (this.asked.has(playlistId)) return;
    this.asked.add(playlistId);
    this.meeting = this.meeting.then(async () => {
      if (this.known[playlistId] === undefined) await this.look(playlistId, "spotify");
    });
  }

  /** Finds the Blends of the library and puts new ones into their folder. */
  async gather() {
    if (!isTauriRuntime() || this.gathering) return;
    clearTimeout(this.gatherTimer);
    this.gathering = true;
    const session = spotifyStore.sessionEpoch;
    const found: string[] = [];
    try {
      for (;;) {
        const next = spotifyStore.playlists.find(
          (p) => p.ownerName.toLowerCase() === "spotify" && this.lists[p.id] === undefined
        );
        if (!next || session !== spotifyStore.sessionEpoch) break;
        const isBlend = (await getBlend(next.id)) !== null;
        if (isBlend) found.push(next.id);
        this.lists = { ...this.lists, [next.id]: isBlend };
      }
    } catch {
      this.gatherTimer = setTimeout(() => void this.gather(), GATHER_AGAIN_MS);
    } finally {
      this.gathering = false;
    }
    if (session !== spotifyStore.sessionEpoch) return;
    const undo = appState.fileBlends(found);
    localStorage.setItem(LISTS_KEY, JSON.stringify(this.lists));
    if (undo) spotifyStore.showToast(t("Blend'lerin bir klasörde toplandı"), { label: t("Geri al"), run: undo });
  }

  /** Shows the story of a Blend the first time it is open. */
  tellOnce(playlistId: string, name: string) {
    const blend = this.of(playlistId);
    if (!blend || this.story) return;
    if (this.fresh !== playlistId && (this.told[playlistId] || !blend.taste)) return;
    this.fresh = null;
    this.story = { playlistId, name };
    // Without the numbers it was not the whole story.
    if (!blend.taste) return;
    this.told = { ...this.told, [playlistId]: true };
    localStorage.setItem(STORIES_KEY, JSON.stringify(this.told));
  }

  /** Makes an invitation and waits for the friend. */
  async invite(): Promise<string> {
    const link = (this.invitation = await createBlend());
    clearInterval(this.askTimer);
    const since = Date.now();
    this.askTimer = setInterval(() => {
      if (Date.now() - since > ASK_FOR_MS || this.invitation !== link) clearInterval(this.askTimer);
      else void this.askWhetherTaken(link).catch(() => {});
    }, ASK_EVERY_MS);
    return link;
  }

  private async askWhetherTaken(link: string) {
    const blend = (await resolveSpotifyLink(link)).blend;
    if (blend?.state !== "joined" || !blend.playlistUri || this.invitation !== link) return;
    const uri = blend.playlistUri;
    clearInterval(this.askTimer);
    this.invitation = null;
    this.changes += 1;
    void spotifyStore.loadAuthenticatedData(true);
    if (appState.blendModal) {
      appState.blendModal = false;
      await this.openFresh(uri);
    } else {
      spotifyStore.showToast(t("Arkadaşın Blend davetini kabul etti"), {
        label: t("Blend'i Aç"),
        run: () => void this.openFresh(uri),
      });
    }
  }

  private async openFresh(uri: string) {
    try {
      const playlist = await this.open(uri);
      if (!playlist) return;
      this.fresh = playlist.id;
      await this.look(playlist.id, "spotify");
      this.tellOnce(playlist.id, playlist.name);
    } catch {
      // A new playlist can take a moment until it can be read.
      void spotifyStore.loadAuthenticatedData(true);
    }
  }

  setCover(playlistId: string, cover: string | null) {
    const { [playlistId]: _, ...others } = this.covers;
    const covers = cover ? { ...others, [playlistId]: cover } : others;
    localStorage.setItem(COVERS_KEY, JSON.stringify(covers));
    this.covers = covers;
  }

  /** Every Blend belongs to Spotify, so other playlists cost no request. */
  async look(playlistId: string, ownerName: string | undefined) {
    if (!isTauriRuntime() || ownerName?.toLowerCase() !== "spotify") return;
    if (this.session !== spotifyStore.sessionEpoch) {
      this.session = spotifyStore.sessionEpoch;
      this.known = {};
      this.asked.clear();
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
    await this.openFresh(uri);
  }

  async open(uri: string) {
    const { playlist } = await resolveSpotifyLink(uri);
    if (!playlist) return null;
    playlistEdits.show(playlist);
    tabsStore.openPlaylistTab(playlist);
    return playlist;
  }

  async rename(playlistId: string, name: string) {
    await renameBlend(playlistId, name);
    this.changes += 1;
    spotifyStore.playlists = spotifyStore.playlists.map((p) => (p.id === playlistId ? { ...p, name } : p));
    tabsStore.renamePlaylistTab(playlistId, name);
  }

  async leave(playlistId: string) {
    await leaveBlend(playlistId);
    this.setCover(playlistId, null);
    this.changes += 1;
    spotifyStore.playlists = spotifyStore.playlists.filter((p) => p.id !== playlistId);
    tabsStore.closeTab(`playlist:${playlistId}`);
    spotifyStore.showToast(t("Blend'den ayrıldın"));
  }
}

export const blends = new BlendsStore();
