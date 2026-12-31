/** The window between the sidebar and the player is laid with tiles, like a wall: next to each other
    or on top of each other, and never with a hole. Nothing here knows what is on them. */

export type Edge = "left" | "right" | "top" | "bottom";
type Way = "row" | "col";

export interface Leaf {
  id: string;
  /** Along the row or column it stands in. The page takes what the others leave. */
  px: number;
  /** A square that the user made wider or lower is none any more. */
  free?: boolean;
}
export interface Group {
  way: Way;
  items: Tile[];
  px: number;
}
export type Tile = Leaf | Group;

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** What is between two tiles and makes one of them larger. */
export interface Bar extends Rect {
  key: string;
  way: Way;
  group: Group;
  /** The tiles before and after it. */
  at: [number, number];
  /** How large each tile of the group is shown now. Those that are not shown have none. */
  sizes: (number | null)[];
  room: number;
}

export interface Wall {
  rects: Record<string, Rect>;
  bars: Bar[];
  /** How large each tile is along its row or column. */
  real: Map<Tile, number>;
}

export interface Shown {
  has: (id: string) => boolean;
  /** Is as wide as its row is high, while something else is in the row. */
  isSquare?: (id: string) => boolean;
  gap: number;
}

export const PAGE = "page";
const LEAST = { row: 200, col: 110 };
const LEAST_PAGE = { row: 340, col: 170 };
/** The page gives way too when the window is too small for everything. */
const LEAST_SHARE = 0.3;

const wayOf = (edge: Edge): Way => (edge === "left" || edge === "right" ? "row" : "col");
const isBefore = (edge: Edge) => edge === "left" || edge === "top";
export const isGroup = (tile: Tile): tile is Group => "items" in tile;

export function holds(tile: Tile, id: string): boolean {
  return isGroup(tile) ? tile.items.some((item) => holds(item, id)) : tile.id === id;
}

export function idsOf(tile: Tile): string[] {
  return isGroup(tile) ? tile.items.flatMap(idsOf) : [tile.id];
}

/** A group in a group of the same way is one, and a group of one tile is that tile. */
function tidy(tile: Tile): Tile | null {
  if (!isGroup(tile)) return tile;
  const items = tile.items.flatMap((item) => {
    const kept = tidy(item);
    if (!kept) return [];
    return isGroup(kept) && kept.way === tile.way ? kept.items : [kept];
  });
  if (items.length === 0) return null;
  return items.length === 1 ? { ...items[0], px: tile.px } : { ...tile, items };
}

export function without(root: Tile, id: string): Tile {
  const cut = (tile: Tile): Tile =>
    isGroup(tile) ? { ...tile, items: tile.items.filter((item) => isGroup(item) || item.id !== id).map(cut) } : tile;
  return tidy(cut(root)) ?? { id: PAGE, px: 0 };
}

/** Writes down how large the tiles are shown, so that a new one can be measured against them. */
export function settled(root: Tile, { real }: Wall): Tile {
  const px = real.get(root) ?? root.px;
  return isGroup(root) ? { ...root, items: root.items.map((item) => settled(item, { real } as Wall)), px } : { ...root, px };
}

/** Puts a tile at an edge of another one, which keeps `rest`. */
export function beside(root: Tile, target: string, edge: Edge, tile: Leaf, rest = 300): Tile {
  const put = (at: Tile): Tile => {
    if (isGroup(at)) return { ...at, items: at.items.map(put) };
    if (at.id !== target) return at;
    const old = { ...at, px: rest };
    return { way: wayOf(edge), items: isBefore(edge) ? [tile, old] : [old, tile], px: at.px };
  };
  // The new pair has its sizes across the group it is in, or becomes part of it.
  return tidy(put(root)) ?? root;
}

/** Puts a tile along a whole edge of the window. */
export function atEdge(root: Tile, edge: Edge, tile: Leaf): Tile {
  const items = isBefore(edge) ? [tile, root] : [root, tile];
  return tidy({ way: wayOf(edge), items, px: 0 }) ?? root;
}

/** Puts a tile to those that already stand at this side of the page: on top of each other at the
    left and right, next to each other above and below it. */
export function intoDock(root: Tile, edge: Edge, tile: Leaf, isShown: (id: string) => boolean): Tile {
  const way = wayOf(edge);
  const upright = way === "row";
  // The sides belong to the whole window, above and below only to the page.
  const home = upright ? root : columnOfPage(root);
  if (home && isGroup(home) && home.way === way) {
    const last = isBefore(edge) ? 0 : home.items.length - 1;
    const dock = home.items[last];
    if (!holds(dock, PAGE)) {
      const across: Way = upright ? "col" : "row";
      const px = idsOf(dock).some(isShown) ? dock.px : tile.px;
      const mates = isGroup(dock) && dock.way === across ? dock.items : [{ ...dock, px: 300 }];
      const joined: Group = { way: across, items: [...mates, { ...tile, px: 300 }], px };
      return tidy(replace(root, dock, joined)) ?? root;
    }
  }
  return upright ? atEdge(root, edge, tile) : beside(root, PAGE, edge, tile);
}

function replace(root: Tile, old: Tile, next: Tile): Tile {
  if (root === old) return next;
  return isGroup(root) ? { ...root, items: root.items.map((item) => replace(item, old, next)) } : root;
}

function columnOfPage(tile: Tile): Tile | null {
  if (!isGroup(tile)) return null;
  const inner = tile.items.find((item) => holds(item, PAGE));
  if (!inner) return null;
  return isGroup(inner) ? columnOfPage(inner) : tile.way === "col" ? tile : null;
}

/** Lets a tile be a square again. */
export function unfreed(root: Tile, id: string): Tile {
  if (isGroup(root)) return { ...root, items: root.items.map((item) => unfreed(item, id)) };
  return root.id === id ? { id, px: root.px } : root;
}

export function swapped(root: Tile, a: string, b: string): Tile {
  const change = (tile: Tile): Tile => {
    if (isGroup(tile)) return { ...tile, items: tile.items.map(change) };
    return tile.id === a ? { ...tile, id: b } : tile.id === b ? { ...tile, id: a } : tile;
  };
  return change(root);
}

/** At which side of the page a tile is. */
export function sideOfPage(root: Tile, id: string): Edge | null {
  if (!isGroup(root)) return null;
  const page = root.items.findIndex((item) => holds(item, PAGE));
  const own = root.items.findIndex((item) => holds(item, id));
  if (page < 0 || own < 0) return null;
  if (page === own) return sideOfPage(root.items[page], id);
  if (root.way === "row") return own < page ? "left" : "right";
  return own < page ? "top" : "bottom";
}

/** Makes the tiles of a saved wall usable again, or gives up on it. */
export function readWall(saved: unknown, known: readonly string[]): Tile | null {
  const seen = new Set<string>();
  const read = (value: unknown): Tile | null => {
    if (!value || typeof value !== "object") return null;
    const { id, px, free, way, items } = value as Partial<Leaf & Group>;
    const size = typeof px === "number" && Number.isFinite(px) ? Math.max(0, Math.min(4000, px)) : 300;
    if (Array.isArray(items)) {
      if (way !== "row" && way !== "col") return null;
      return { way, items: items.map(read).filter((item) => item !== null), px: size };
    }
    if (typeof id !== "string" || !known.includes(id) || seen.has(id)) return null;
    seen.add(id);
    return free === true ? { id, px: size, free } : { id, px: size };
  };
  const root = read(saved);
  const tidied = root && tidy(root);
  return tidied && holds(tidied, PAGE) ? tidied : null;
}

function least(tile: Tile, way: Way, shown: Shown): number {
  if (!isGroup(tile)) return (tile.id === PAGE ? LEAST_PAGE : LEAST)[way];
  const sizes = tile.items.filter((item) => idsOf(item).some(shown.has)).map((item) => least(item, way, shown));
  if (tile.way !== way) return Math.max(0, ...sizes);
  return sizes.reduce((sum, size) => sum + size, 0) + shown.gap * Math.max(0, sizes.length - 1);
}

/** `room` in the proportions of `wanted`, but nothing gets less than it needs while there is enough for all. */
function shareOut(wanted: number[], needed: number[], room: number): number[] {
  const enough = needed.reduce((sum, need) => sum + need, 0) <= room;
  const held = new Set<number>();
  let left = room;
  for (let again = enough; again; ) {
    again = false;
    const all = wanted.reduce((sum, want, i) => (held.has(i) ? sum : sum + want), 0);
    const free = left;
    wanted.forEach((want, i) => {
      if (held.has(i) || (free * want) / all >= needed[i]) return;
      held.add(i);
      left -= needed[i];
      again = true;
    });
  }
  const all = wanted.reduce((sum, want, i) => (held.has(i) ? sum : sum + want), 0);
  const sizes = wanted.map((want, i) => (held.has(i) ? needed[i] : Math.max(0, Math.floor((left * want) / all))));
  // What the rounding left over goes to one of those that share.
  const sharing = wanted.map((_, i) => i).filter((i) => !held.has(i));
  sizes[sharing.at(-1) ?? sizes.length - 1] += room - sizes.reduce((sum, size) => sum + size, 0);
  return sizes;
}

/** How large each tile of a group is. */
function sizesOf(group: Group, visible: number[], room: number, across: number, shown: Shown): (number | null)[] {
  const sizes: (number | null)[] = group.items.map(() => null);
  const page = visible.find((i) => holds(group.items[i], PAGE));
  if (page !== undefined) {
    const others = visible.filter((i) => i !== page);
    // Two parts that share the place of one would both be too narrow for what is in them.
    const needed = others.map((i) => least(group.items[i], group.way, shown));
    const wanted = others.map((i, n) => Math.max(1, needed[n], group.items[i].px));
    const most = Math.max(room * LEAST_SHARE, room - least(group.items[page], group.way, shown));
    const taken = Math.floor(Math.min(most, wanted.reduce((sum, want) => sum + want, 0)));
    shareOut(wanted, needed, taken).forEach((size, n) => (sizes[others[n]] = size));
    sizes[page] = Math.max(0, room - taken);
    return sizes;
  }
  // The squares first, the others share what is left.
  const isSquare = (tile: Tile) => !isGroup(tile) && !tile.free && group.way === "row" && !!shown.isSquare?.(tile.id);
  const others = visible.filter((i) => !isSquare(group.items[i]));
  let left = room;
  if (others.length > 0) {
    for (const i of visible) {
      if (!others.includes(i)) left -= sizes[i] = Math.floor(Math.min(across, room * 0.45));
    }
  }
  const sharing = others.length > 0 ? others : visible;
  const wanted = sharing.map((i) => Math.max(1, group.items[i].px));
  const needed = sharing.map((i) => least(group.items[i], group.way, shown));
  shareOut(wanted, needed, Math.max(0, left)).forEach((size, n) => (sizes[sharing[n]] = size));
  return sizes;
}

export function layOut(root: Tile, box: Rect, shown: Shown): Wall {
  const wall: Wall = { rects: {}, bars: [], real: new Map() };
  const lay = (tile: Tile, rect: Rect, path: string) => {
    if (!isGroup(tile)) {
      wall.rects[tile.id] = rect;
      return;
    }
    const visible = tile.items.flatMap((item, i) => (idsOf(item).some(shown.has) ? [i] : []));
    if (visible.length === 0) return;
    const row = tile.way === "row";
    const room = (row ? rect.width : rect.height) - shown.gap * (visible.length - 1);
    const sizes = sizesOf(tile, visible, room, row ? rect.height : rect.width, shown);
    let from = row ? rect.x : rect.y;
    visible.forEach((i, n) => {
      const size = sizes[i] ?? 0;
      wall.real.set(tile.items[i], size);
      lay(tile.items[i], row ? { ...rect, x: from, width: size } : { ...rect, y: from, height: size }, `${path}/${i}`);
      from += size;
      if (n === visible.length - 1) return;
      const bar = row ? { ...rect, x: from, width: shown.gap } : { ...rect, y: from, height: shown.gap };
      const at: [number, number] = [i, visible[n + 1]];
      wall.bars.push({ ...bar, key: `${path}:${idsOf(tile.items[at[0]])}|${idsOf(tile.items[at[1]])}`, way: tile.way, group: tile, at, sizes, room });
      from += shown.gap;
    });
  };
  lay(root, box, "");
  return wall;
}

/** The sizes of a group after its bar was moved. `bar` is as it was when it was taken. */
export function pulled(bar: Bar, by: number, shown: Shown): (number | null)[] {
  const { group, at, room } = bar;
  const [a, b] = at;
  const sizes = [...bar.sizes];
  const together = (sizes[a] ?? 0) + (sizes[b] ?? 0);
  const [leastA, leastB] = [least(group.items[a], group.way, shown), least(group.items[b], group.way, shown)];
  const low = Math.min(leastA, sizes[a] ?? 0);
  const high = together - Math.min(leastB, sizes[b] ?? 0);
  const next = Math.round(Math.max(low, Math.min(high, (sizes[a] ?? 0) + by)));
  sizes[a] = next;
  sizes[b] = Math.min(room, together - next);
  return sizes;
}
