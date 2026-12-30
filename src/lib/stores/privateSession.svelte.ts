import { errorMessage } from "../errorMessage";
import { t } from "../i18n";
import { getPrivateSession, setPrivateSession } from "../ipc/commands";
import { spotifyStore } from "./spotify.svelte";

/** While it is on, others do not see what Spox plays. The engine keeps it until Spox is closed. */
class PrivateSession {
  on = $state(false);
  /// Only the engine of Spox can tell Spotify.
  readonly possible = $derived(spotifyStore.audioEngineMode === "native");

  async load() {
    this.on = await getPrivateSession().catch(() => false);
  }

  async toggle() {
    if (!this.on && !this.possible) {
      spotifyStore.showToast(t("Gizli oturum yalnızca Spox motoruyla çalışır."));
      return;
    }
    const before = this.on;
    this.on = !before;
    try {
      await setPrivateSession(!before);
    } catch (err) {
      this.on = before;
      spotifyStore.showToast(errorMessage(err));
    }
  }

  /// Another engine took over, and there the songs are seen again.
  endWithoutEngine() {
    if (!this.on || this.possible) return;
    void this.toggle();
    spotifyStore.showToast(t("Gizli oturum yalnızca Spox motoruyla çalışır."));
  }
}

export const privateSession = new PrivateSession();
