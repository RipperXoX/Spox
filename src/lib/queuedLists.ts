interface Waiting {
  uri: string;
  /** The list it was queued with, or null for a song that was added on its own. */
  list: string | null;
}

/** So long a picked song may take to start. */
const START_MS = 6_000;

/** Spotify does not tell which list a song of the queue came from, so it is noted here. */
export class QueuedLists {
  private waiting: Waiting[] = [];
  private current: string | null = null;
  /** What the user picked starts next, even when it waits in the queue as well. */
  private picked: { uri: string | null; until: number } | null = null;
  /** The list that goes on after the queue, while a queued one is shown in its place. */
  private after: { shown: string; before: string | null } | null = null;

  add(uris: string[], list: string | null, first: boolean) {
    const songs = uris.map((uri) => ({ uri, list }));
    this.waiting = first ? [...songs, ...this.waiting] : [...this.waiting, ...songs];
  }

  /** The user started something else. The queue stays and goes on after that song. */
  pick(uri: string | null) {
    this.picked = { uri, until: performance.now() + START_MS };
    this.after = null;
  }

  take(uri: string) {
    const at = this.waiting.findIndex((song) => song.uri === uri);
    if (at >= 0) this.waiting.splice(at, 1);
  }

  clear() {
    this.waiting = [];
  }

  /** The list to show for the song that plays now. `shown` is the one on screen so far. */
  follow(uri: string, shown: string | null): string | null {
    if (uri === this.current) return shown;
    const picked = this.picked && performance.now() < this.picked.until ? this.picked : null;
    // Still a word about the song before.
    if (picked?.uri && picked.uri !== uri) return shown;
    this.picked = null;
    this.current = uri;
    const before = this.after && this.after.shown === shown ? this.after.before : shown;
    this.after = null;
    if (picked) return shown;
    const song = this.waiting.find((waiting) => waiting.uri === uri);
    if (!song) {
      // The queue goes before the list, so it is through.
      this.clear();
      return before;
    }
    this.take(uri);
    if (!song.list || song.list === before) return before;
    this.after = { shown: song.list, before };
    return song.list;
  }
}
