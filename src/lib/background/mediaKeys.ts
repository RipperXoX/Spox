import { listenMediaKeys } from "../ipc/commands";
import { spotifyStore } from "../stores/spotify.svelte";

/** The media keys, the menu of the tray icon and commands from outside. Returns how to stop. */
export function followMediaKeys(): () => void {
  let stopped = false;
  let unlisten: (() => void) | null = null;
  void listenMediaKeys(({ action }) => {
    if (!spotifyStore.isAuthenticated) return;
    if (action === "volume_up" || action === "volume_down") {
      void spotifyStore.nudgeVolume(action === "volume_up" ? 5 : -5);
      return;
    }
    if (action.startsWith("volume:")) {
      void spotifyStore.changeVolume(Number(action.slice(7)));
      return;
    }
    if (action.startsWith("volume_by:")) {
      void spotifyStore.nudgeVolume(Number(action.slice(10)));
      return;
    }
    if (action === "mute") {
      void spotifyStore.toggleMute();
      return;
    }
    if (action === "like") {
      spotifyStore.likeCurrentSong();
      return;
    }
    if (action.startsWith("open:")) {
      void spotifyStore.playLink(action.slice(5));
      return;
    }
    // Rust already executes local engine media actions; only handle remote Connect actions here.
    if (spotifyStore.playback?.device?.id === "local-spox") return;
    if (action === "play") {
      void spotifyStore.playExplicit();
    } else if (action === "pause") {
      void spotifyStore.pauseExplicit();
    } else if (action === "toggle") {
      void spotifyStore.togglePlayPause();
    } else if (action === "next") {
      void spotifyStore.next();
    } else if (action === "previous") {
      void spotifyStore.previous();
    }
  }).then((stop) => {
    if (stopped) stop();
    else unlisten = stop;
  });
  return () => {
    stopped = true;
    unlisten?.();
  };
}
