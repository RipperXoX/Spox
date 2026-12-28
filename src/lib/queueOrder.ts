/** The queue with one song at another place. `queued` is how many songs at the top the user added:
 *  a song put between those becomes one of them, just as the engine does it. */
export function moveInQueue<T>(songs: T[], queued: number, from: number, to: number) {
  const next = [...songs];
  const [song] = next.splice(from, 1);
  next.splice(to, 0, song);
  const wasAdded = from < queued;
  const otherAdded = wasAdded ? queued - 1 : queued;
  const isAdded = to < otherAdded || (wasAdded && to === otherAdded);
  return { songs: next, queued: otherAdded + (isAdded ? 1 : 0) };
}

/** A name for each song that stays the same when the queue changes. A song may be in it twice. */
export function withKeys<T extends { uri: string }>(songs: T[]): { key: string; song: T }[] {
  const seen = new Map<string, number>();
  return songs.map((song) => {
    const count = seen.get(song.uri) ?? 0;
    seen.set(song.uri, count + 1);
    return { key: `${song.uri}#${count}`, song };
  });
}
