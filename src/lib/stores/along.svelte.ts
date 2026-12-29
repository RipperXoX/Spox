import { errorMessage } from "../errorMessage";
import { t } from "../i18n";
import {
  getListenAlong,
  listenAlong,
  listenAlongChanges,
  listenAlongSongs,
  pickedWhileAlong,
  stopListeningAlong,
  type Along,
  type AlongSong,
} from "../ipc/together";
import { spotifyStore } from "./spotify.svelte";

/// A song that stops this close to its end was not paused by the user.
const END_MS = 4000;

/// The followed person whose songs are played here as well.
class AlongStore {
  current = $state<Along | null>(null);
  /// The person that was just chosen, until their song is found.
  starting = $state<string | null>(null);

  /// Called once by the main window. The result ends it.
  watch(): () => void {
    void getListenAlong()
      .then((along) => (this.current = along))
      .catch(() => {});
    spotifyStore.onPick = (uri) => void this.leftFor(uri);
    const ends = [listenAlongChanges((along) => this.changed(along)), listenAlongSongs((song) => this.play(song))];
    return () => ends.forEach((end) => void end.then((stop) => stop()));
  }

  async start(userUri: string) {
    if (this.starting) return;
    this.starting = userUri;
    try {
      this.current = await listenAlong(userUri);
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
    } finally {
      this.starting = null;
    }
  }

  async stop() {
    this.current = null;
    await stopListeningAlong().catch(() => {});
  }

  /// The user started something. It may be the next song of the person, picked by hand.
  private async leftFor(uri: string | undefined) {
    if (!this.current || uri === this.current.trackUri) return;
    // When it ends, the event about that says goodbye.
    await pickedWhileAlong(uri).catch(() => false);
  }

  private changed(along: Along | null) {
    if (along) this.current = along;
    else if (this.current) this.goodbye();
  }

  private goodbye() {
    const name = this.current?.userName;
    this.current = null;
    if (name) spotifyStore.showToast(t("{0} ile dinlemeyi bıraktın", name));
  }

  /// Rust knows this for its own engine. The other players tell only the page.
  private get pausedByUser(): boolean {
    const now = spotifyStore.playback;
    if (spotifyStore.audioEngineMode === "native" || !now?.track || now.isPlaying) return false;
    return now.progressMs > END_MS && now.track.durationMs - now.progressMs > END_MS;
  }

  private play({ track, positionMs, asked }: AlongSong) {
    if (!asked && this.pausedByUser) return;
    if (this.current) this.current = { ...this.current, trackUri: track.uri, waiting: false };
    void spotifyStore.playTrack(track, undefined, positionMs);
  }
}

export const alongStore = new AlongStore();
