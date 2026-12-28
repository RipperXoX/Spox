/// How far the user moved the lyrics of a song, for a text whose times do not fit the recording.
const STORAGE_KEY = "spox:lyric-shift:v1";
const KEPT_SONGS = 500;

function load(): Record<string, number> {
  try {
    return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") as Record<string, number>;
  } catch {
    return {};
  }
}

const shifts = $state<{ bySong: Record<string, number> }>({ bySong: load() });

export function lyricShift(uri: string | undefined): number {
  return (uri && shifts.bySong[uri]) || 0;
}

export function setLyricShift(uri: string, ms: number) {
  const { [uri]: _, ...others } = shifts.bySong;
  // The song changed last goes to the end, and the oldest ones are forgotten.
  const kept = Object.entries(others).slice(1 - KEPT_SONGS);
  shifts.bySong = Object.fromEntries(ms === 0 ? kept : [...kept, [uri, ms]]);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(shifts.bySong));
  } catch {
    // Without room for it the shift lasts until Spox is closed.
  }
}
