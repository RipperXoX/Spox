import { errorMessage } from "../errorMessage";
import {
  answerDiscordRequest,
  getDiscordRequests,
  getDiscordShows,
  listenDiscordJoin,
  listenDiscordRequests,
  setDiscordShows,
  takeDiscordJoin,
  type DiscordShows,
  type JoinRequest,
} from "../ipc/discord";
import { appState } from "./app.svelte";
import { jamStore } from "./jam.svelte";
import { spotifyStore } from "./spotify.svelte";

const JAM_LINK = "https://open.spotify.com/socialsession/";

class DiscordStore {
  shows = $state.raw<DiscordShows>({ song: false, jam: false });
  /// Those who ask to join the Jam.
  requests = $state.raw<JoinRequest[]>([]);

  /// Called once by the main window. The result ends it.
  watch(): () => void {
    void getDiscordShows()
      .then((shows) => (this.shows = shows))
      .catch(() => {});
    void getDiscordRequests()
      .then((requests) => (this.requests = requests))
      .catch(() => {});
    const ends = [
      listenDiscordRequests((requests) => (this.requests = requests)),
      listenDiscordJoin(() => void this.join()),
    ];
    // Discord may have opened Spox for it.
    void this.join();
    return () => ends.forEach((end) => void end.then((stop) => stop()));
  }

  async toggle(what: keyof DiscordShows) {
    const before = this.shows;
    this.shows = { ...before, [what]: !before[what] };
    try {
      await setDiscordShows(this.shows);
    } catch (err) {
      this.shows = before;
      spotifyStore.showToast(errorMessage(err));
    }
  }

  answer(request: JoinRequest, mayJoin: boolean) {
    this.requests = this.requests.filter(({ id }) => id !== request.id);
    void answerDiscordRequest(request.id, mayJoin).catch((err) => spotifyStore.showToast(errorMessage(err)));
  }

  /// The user pressed join on Discord.
  private async join() {
    const token = await takeDiscordJoin().catch(() => null);
    if (!token) return;
    const link = JAM_LINK + token;
    if (jamStore.current?.link === link) {
      jamStore.show();
    } else if (jamStore.current) {
      // Joining leaves this one, and ends it for the others when the user started it.
      appState.linkModal = { link };
    } else {
      await jamStore.join(token).catch((err) => spotifyStore.showToast(errorMessage(err)));
    }
  }
}

export const discordStore = new DiscordStore();
