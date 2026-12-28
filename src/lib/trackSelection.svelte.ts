import { SvelteSet } from "svelte/reactivity";
import type { TrackItem } from "./ipc/commands";

/** The rows picked in a list. A song can be in a list twice, so the row itself is remembered and not
 *  the id of its song. */
export class TrackSelection {
  private rows = new SvelteSet<TrackItem>();
  /** Where a range starts. */
  private anchor: TrackItem | null = null;

  get size() {
    return this.rows.size;
  }

  has(track: TrackItem) {
    return this.rows.has(track);
  }

  toggle(track: TrackItem) {
    if (!this.rows.delete(track)) this.rows.add(track);
    this.anchor = track;
  }

  /** Everything between the last picked row and this one, in the order on screen. */
  extendTo(track: TrackItem, shown: readonly TrackItem[]) {
    const to = shown.indexOf(track);
    const from = this.anchor ? shown.indexOf(this.anchor) : -1;
    if (to < 0) return;
    if (from < 0) {
      this.toggle(track);
      return;
    }
    for (const row of shown.slice(Math.min(from, to), Math.max(from, to) + 1)) this.rows.add(row);
  }

  all(shown: readonly TrackItem[]) {
    for (const row of shown) this.rows.add(row);
  }

  clear() {
    this.rows.clear();
    this.anchor = null;
  }

  /** Forgets rows that are gone, for example after the list was loaded again. */
  keepOnly(tracks: readonly TrackItem[]) {
    if (this.rows.size === 0) return;
    const there = new Set(tracks);
    for (const row of this.rows) if (!there.has(row)) this.rows.delete(row);
    if (this.anchor && !there.has(this.anchor)) this.anchor = null;
  }

  /** The picked songs in the order of `tracks`. */
  in(tracks: readonly TrackItem[]) {
    return tracks.filter((track) => this.rows.has(track));
  }
}
