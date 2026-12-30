import { locale, t } from "./i18n";
import type { PlaylistSummary } from "./ipc/commands";

/** `default` puts the playlist played last on top, `manual` leaves the order as it is. */
export type PlaylistSortMode = "default" | "manual" | "alpha" | "tracks";

export const PLAYLIST_SORTS: { id: PlaylistSortMode; label: string; short: string }[] = [
  { id: "default", label: t("Son çalınan üstte"), short: t("Son") },
  { id: "manual", label: t("Elle"), short: t("Elle") },
  { id: "alpha", label: t("A-Z"), short: t("A-Z") },
  { id: "tracks", label: t("Parça sayısı"), short: t("Parça") },
];

export interface PlaylistFolder {
  /** Starts with `folder:`, so it can stand next to playlist ids in the order. */
  id: string;
  name: string;
  open: boolean;
  /** The name it has in Spotify. Not set for a folder that is only in Spox. */
  spotifyName?: string;
  /** A small picture as a data URL. */
  cover?: string;
  /** New Blends go in here. */
  blends?: boolean;
}

export interface PlaylistLayout {
  sort: PlaylistSortMode;
  /** Ids of playlists and folders. Those in the same folder are compared with each other only. */
  order: string[];
  pinned: string[];
  folders: PlaylistFolder[];
  /** Playlist id to folder id. */
  folderOf: Record<string, string>;
}

export type SidebarRow =
  | { id: string; kind: "folder"; folder: PlaylistFolder; playlists: PlaylistSummary[] }
  | { id: string; kind: "playlist"; playlist: PlaylistSummary; folderId: string | null; last: boolean };

/** Puts ids the order does not know behind the one they follow in `ids`, or in front. */
function withMissing(order: string[], ids: string[]): string[] {
  const known = new Set(order);
  const missingAfter = new Map<string | null, string[]>();
  let previous: string | null = null;
  for (const id of ids) {
    if (known.has(id)) {
      previous = id;
    } else {
      missingAfter.set(previous, [...(missingAfter.get(previous) ?? []), id]);
    }
  }
  if (missingAfter.size === 0) return order;
  return [
    ...(missingAfter.get(null) ?? []),
    ...order.flatMap((id) => [id, ...(missingAfter.get(id) ?? [])]),
  ];
}

/** The saved order with every playlist and folder there is now. */
function fullOrder(playlists: PlaylistSummary[], layout: PlaylistLayout): string[] {
  const withPlaylists = withMissing(layout.order, playlists.map((p) => p.id));
  return withMissing(withPlaylists, layout.folders.map((f) => f.id));
}

interface Sortable {
  id: string;
  name: string;
  trackCount: number;
}

function comparer(playlists: PlaylistSummary[], layout: PlaylistLayout) {
  const rank = new Map(fullOrder(playlists, layout).map((id, index) => [id, index]));
  const pinned = new Set(layout.pinned);
  return (a: Sortable, b: Sortable) => {
    const pins = Number(pinned.has(b.id)) - Number(pinned.has(a.id));
    if (pins !== 0) return pins;
    if (layout.sort === "alpha") return a.name.localeCompare(b.name, locale);
    if (layout.sort === "tracks") return b.trackCount - a.trackCount;
    return (rank.get(a.id) ?? 0) - (rank.get(b.id) ?? 0);
  };
}

/** All given playlists in one row, without folders. `all` are the ones the order is about. */
export function sortPlaylists(
  shown: PlaylistSummary[],
  all: PlaylistSummary[],
  layout: PlaylistLayout
): PlaylistSummary[] {
  return [...shown].sort(comparer(all, layout));
}

function arrange(playlists: PlaylistSummary[], layout: PlaylistLayout) {
  const compare = comparer(playlists, layout);
  const inFolder = new Map<string, PlaylistSummary[]>(layout.folders.map((f) => [f.id, []]));
  const loose: PlaylistSummary[] = [];
  for (const playlist of playlists) {
    (inFolder.get(layout.folderOf[playlist.id]) ?? loose).push(playlist);
  }
  for (const list of inFolder.values()) list.sort(compare);

  const folders = layout.folders.map((folder) => ({
    id: folder.id,
    name: folder.name,
    trackCount: (inFolder.get(folder.id) ?? []).reduce((sum, p) => sum + p.trackCount, 0),
    folder,
  }));
  const top: (Sortable & { folder?: PlaylistFolder })[] = [...loose, ...folders].sort(compare);
  return { top, inFolder };
}

/** What the sidebar shows from top to bottom. */
export function sidebarRows(playlists: PlaylistSummary[], layout: PlaylistLayout): SidebarRow[] {
  const { top, inFolder } = arrange(playlists, layout);
  const byId = new Map(playlists.map((p) => [p.id, p]));
  return top.flatMap((item): SidebarRow[] => {
    if (!item.folder) {
      const playlist = byId.get(item.id)!;
      return [{ id: item.id, kind: "playlist", playlist, folderId: null, last: false }];
    }
    const inside = inFolder.get(item.id) ?? [];
    const header: SidebarRow = { id: item.id, kind: "folder", folder: item.folder, playlists: inside };
    if (!item.folder.open) return [header];
    return [
      header,
      ...inside.map(
        (playlist, index): SidebarRow => ({
          id: playlist.id,
          kind: "playlist",
          playlist,
          folderId: item.id,
          last: index === inside.length - 1,
        })
      ),
    ];
  });
}

/** The order that looks just like what is shown now, whatever it is sorted by. */
export function shownOrder(playlists: PlaylistSummary[], layout: PlaylistLayout): string[] {
  const { top, inFolder } = arrange(playlists, layout);
  return [
    ...top.map((item) => item.id),
    ...[...inFolder.values()].flatMap((list) => list.map((p) => p.id)),
  ];
}

export function moveNextTo(order: string[], id: string, target: string, after: boolean): string[] {
  if (id === target) return order;
  const rest = order.filter((other) => other !== id);
  const at = rest.indexOf(target);
  if (at < 0) return order;
  rest.splice(after ? at + 1 : at, 0, id);
  return rest;
}

/** The order after a playlist started to play. Its folder comes up with it, pinned ones stay. */
export function orderAfterPlaying(
  id: string,
  playlists: PlaylistSummary[],
  layout: PlaylistLayout
): string[] {
  const folderId = layout.folders.find((f) => f.id === layout.folderOf[id])?.id;
  const front = [folderId, id].filter((x): x is string => x !== undefined && !layout.pinned.includes(x));
  const rest = fullOrder(playlists, layout).filter((other) => !front.includes(other));
  return [...front, ...rest];
}

export function playlistIdOf(contextUri: string | null | undefined): string | null {
  return contextUri?.match(/^spotify:(?:user:[^:]+:)?playlist:([A-Za-z0-9]+)$/)?.[1] ?? null;
}
