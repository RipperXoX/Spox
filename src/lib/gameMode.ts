import { getGameMode, listenGame } from "./ipc/stream";
import { appState } from "./stores/app.svelte";

interface Volume {
  get: () => number;
  set: (volume: number) => void;
}

/** Drops the effects of this window while a game runs. `volume` is for the window that plays. */
export function followGames(volume?: Volume): () => void {
  let lowered: { before: number; now: number } | null = null;
  let stop = () => {};
  let closed = false;
  void getGameMode().then(({ running }) => (appState.inGame = running));
  void listenGame((news) => {
    appState.inGame = news.running;
    if (!volume) return;
    if (!news.running) {
      // A volume the user chose during the game stays.
      if (lowered && volume.get() === lowered.now) volume.set(lowered.before);
      lowered = null;
    } else if (news.volume !== null && news.volume < 100 && volume.get() > 0) {
      const before = volume.get();
      lowered = { before, now: Math.max(1, Math.floor((before * news.volume) / 100)) };
      volume.set(lowered.now);
    }
  }).then((unlisten) => {
    if (closed) unlisten();
    else stop = unlisten;
  });
  return () => {
    closed = true;
    stop();
  };
}
