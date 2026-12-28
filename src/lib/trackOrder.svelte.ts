import { locale } from "./i18n";
import type { TrackItem } from "./ipc/commands";

/** How a list is sorted. It is remembered for each list, and playing the list follows it. */
export type SortKey = "index" | "name" | "artist" | "album" | "added" | "duration";
export interface TrackOrder {
  key: SortKey;
  asc: boolean;
}

const STORAGE_KEY = "spox:trackOrders";
const OWN_ORDER: TrackOrder = { key: "index", asc: true };
/** More songs than this make the request to a player too big. */
const MOST_SONGS = 800;

function load(): Record<string, TrackOrder> {
  try {
    return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") as Record<string, TrackOrder>;
  } catch {
    return {};
  }
}

const orders = $state<{ byList: Record<string, TrackOrder> }>({ byList: load() });

export function orderOf(list: string | undefined): TrackOrder {
  return (list && orders.byList[list]) || OWN_ORDER;
}

export function setOrder(list: string, order: TrackOrder) {
  const { [list]: _, ...others } = orders.byList;
  orders.byList = order.key === "index" ? others : { ...others, [list]: order };
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(orders.byList));
  } catch {
    // The order still counts until Spox is closed.
  }
}

export function inOrder(tracks: TrackItem[], { key, asc }: TrackOrder): TrackItem[] {
  if (key === "index") return tracks;
  const compare = new Intl.Collator(locale, { numeric: true }).compare;
  const by: Record<Exclude<SortKey, "index">, (a: TrackItem, b: TrackItem) => number> = {
    name: (a, b) => compare(a.name, b.name),
    // The songs of an artist stay together by album.
    artist: (a, b) =>
      compare(a.artists[0] ?? "", b.artists[0] ?? "") || compare(a.albumName, b.albumName),
    album: (a, b) => compare(a.albumName, b.albumName),
    added: (a, b) => (a.addedAt ?? 0) - (b.addedAt ?? 0),
    duration: (a, b) => a.durationMs - b.durationMs,
  };
  const sorted = [...tracks].sort(by[key]);
  return asc ? sorted : sorted.reverse();
}

/** The songs to send to a player so that it goes on in this order. */
export function songsAround(shown: TrackItem[], track: TrackItem): TrackItem[] {
  if (shown.length <= MOST_SONGS) return shown;
  const start = Math.max(0, Math.min(shown.indexOf(track) - 50, shown.length - MOST_SONGS));
  return shown.slice(start, start + MOST_SONGS);
}
