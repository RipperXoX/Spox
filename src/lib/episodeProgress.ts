/** Remembers where each podcast episode was left, so that it goes on from there. */

interface Progress {
  positionMs: number;
  done: boolean;
  at: number;
}

const KEY = "spox:episode-progress:v1";
const MAX_EPISODES = 300;
const START_MS = 15_000;
const END_MS = 45_000;

function load(): Record<string, Progress> {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}") as Record<string, Progress>;
  } catch {
    return {};
  }
}

export function episodeProgress(): Readonly<Record<string, Progress>> {
  return load();
}

/** Does nothing for a song. */
export function rememberEpisode(uri: string, positionMs: number, durationMs: number) {
  if (!uri.startsWith("spotify:episode:") || durationMs <= 0) return;
  // Every start passes through the first seconds, which must not wipe the place that was saved.
  if (positionMs < START_MS) return;
  const id = uri.slice(uri.lastIndexOf(":") + 1);
  const all = load();
  const done = positionMs >= durationMs - END_MS;
  all[id] = { positionMs: done ? 0 : Math.round(positionMs), done, at: Date.now() };
  const kept = Object.entries(all)
    .sort((a, b) => b[1].at - a[1].at)
    .slice(0, MAX_EPISODES);
  try {
    localStorage.setItem(KEY, JSON.stringify(Object.fromEntries(kept)));
  } catch {
    // The storage is full. The episode then starts from the beginning.
  }
}
