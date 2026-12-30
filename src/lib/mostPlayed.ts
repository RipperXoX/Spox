import type { PlaylistSummary } from "./ipc/commands";

const TOP_NAMES = /top songs|en çok|favori|on repeat/i;

function readPlayCounts(): Record<string, number> {
  try {
    return JSON.parse(localStorage.getItem("spox:playlist-plays:v1") ?? "{}") as Record<string, number>;
  } catch {
    return {};
  }
}

/** The playlists the user opens most here come first, then Spotify's own lists of favourites. */
export function mostPlayed(playlists: PlaylistSummary[]): PlaylistSummary[] {
  const counts = readPlayCounts();
  const top = (playlist: PlaylistSummary) => Number(TOP_NAMES.test(playlist.name));
  return [...playlists].sort(
    (a, b) =>
      (counts[b.id] ?? 0) - (counts[a.id] ?? 0) ||
      top(b) - top(a) ||
      (b.trackCount ?? 0) - (a.trackCount ?? 0)
  );
}
