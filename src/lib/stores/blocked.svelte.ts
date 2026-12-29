import { errorMessage } from "../errorMessage";
import { t } from "../i18n";
import {
  getBlocked,
  listenBlocked,
  listenBlockedSkips,
  setBlocked,
  type BlockedItem,
} from "../ipc/blocked";
import type { TrackItem } from "../ipc/commands";
import { spotifyStore } from "./spotify.svelte";

const isArtist = (uri: string) => uri.startsWith("spotify:artist:");

class BlockedStore {
  items = $state.raw<BlockedItem[]>([]);
  private readonly uris = $derived(new Set(this.items.map((item) => item.uri)));

  /// Called once by the main window. The result ends it.
  watch(): () => void {
    void getBlocked()
      .then((items) => (this.items = items))
      .catch(() => {});
    const ends = [
      listenBlocked((items) => (this.items = items)),
      listenBlockedSkips((name) => spotifyStore.showToast(t("{0} engellendiği için geçildi", name))),
    ];
    return () => ends.forEach((end) => void end.then((stop) => stop()));
  }

  has(uri: string): boolean {
    return this.uris.has(uri);
  }

  /// The song itself, or one of its artists.
  hides(track: TrackItem): boolean {
    if (this.uris.size === 0) return false;
    return this.has(track.uri) || Boolean(track.artistUris?.some((uri) => this.has(uri)));
  }

  async toggle(item: BlockedItem) {
    const blocked = !this.has(item.uri);
    const before = this.items;
    this.items = blocked ? [item, ...before] : before.filter(({ uri }) => uri !== item.uri);
    try {
      await setBlocked(item, blocked);
    } catch (err) {
      this.items = before;
      spotifyStore.showToast(errorMessage(err));
      return;
    }
    if (!blocked) {
      spotifyStore.showToast(t("{0} engeli kaldırıldı", item.name));
      return;
    }
    const done = isArtist(item.uri)
      ? t("{0} engellendi, şarkıları kendiliğinden çalmaz", item.name)
      : t("{0} engellendi, kendiliğinden çalmaz", item.name);
    spotifyStore.showToast(done, { label: t("Geri Al"), run: () => void this.toggle(item) });
  }
}

export const blockedStore = new BlockedStore();
