import { t } from "../i18n";
import { isTauriRuntime } from "../ipc/commands";
import {
  closeSongRequests,
  getSongRequests,
  listenQueuedRequests,
  listenSongRequests,
  type SongRequest,
} from "../ipc/stream";
import { spotifyStore } from "./spotify.svelte";

/** Songs that viewers ask for on Twitch or Kick. */
class SongRequestsStore {
  list = $state.raw<SongRequest[]>([]);
  busy = $state<number | null>(null);

  follow(): () => void {
    if (isTauriRuntime()) void getSongRequests().then((list) => (this.list = list));
    const listening = [
      listenSongRequests((list) => (this.list = list)),
      listenQueuedRequests(({ user, name }) => {
        spotifyStore.queueVersion += 1;
        spotifyStore.showToast(t("{0} istedi, sıraya eklendi: {1}", user, name));
      }),
    ];
    return () => listening.forEach((one) => void one.then((stop) => stop()));
  }

  async accept({ id, track }: SongRequest) {
    if (this.busy !== null) return;
    this.busy = id;
    try {
      if (await spotifyStore.enqueueTracks([track])) await closeSongRequests(id, true);
    } finally {
      this.busy = null;
    }
  }

  /** Without an id all of them. */
  async refuse(id: number | null) {
    await closeSongRequests(id, false);
  }
}

export const songRequestsStore = new SongRequestsStore();
