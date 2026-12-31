import { followDrag } from "./followDrag";
import { look, PLACES_OF, type Drop, type PanelId, type PartId, type PartPlace, type TileId } from "./stores/look.svelte";
import type { Edge, Rect } from "./tiles";

export interface Zone extends Rect {
  /** A rectangle in parts of the window. */
  place: PartPlace;
}

const EDGE_PX = 40;
/** So near to the edge of all tiles, a part goes along the whole edge. */
const WHOLE_EDGE_PX = 26;
/** How much of a tile is its middle. */
const MIDDLE = 0.17;
/** Where a part is let go to come into the side panel while that is closed. */
export const SIDE_TARGET = { width: 220, height: 52, top: 14 };

/** The bar with the pages and the player have fixed places, everything else is a tile. */
const ZONES: Partial<Record<PartId, Zone[]>> = {
  sidebar: [
    { place: "left", x: 0, y: 0.08, width: 0.22, height: 0.8 },
    { place: "right", x: 0.78, y: 0.08, width: 0.22, height: 0.8 },
  ],
  player: [
    { place: "top", x: 0, y: 0.06, width: 1, height: 0.18 },
    { place: "left", x: 0, y: 0.26, width: 0.22, height: 0.48 },
    { place: "right", x: 0.78, y: 0.26, width: 0.22, height: 0.48 },
    { place: "bottom", x: 0, y: 0.76, width: 1, height: 0.22 },
  ],
};

/** The part in the user's hand, and where it would go. */
export const carried = $state<{
  part: PartId | null;
  x: number;
  y: number;
  /** For those with fixed places. */
  place: PartPlace | null;
  /** For the tiles, with the rectangle they would have in the window. */
  drop: Drop | null;
  preview: Rect | null;
  free: boolean;
}>({ part: null, x: 0, y: 0, place: null, drop: null, preview: null, free: false });

export const zonesOf = (part: PartId): Zone[] => ZONES[part] ?? [];

function placeUnder(part: PartId, x: number, y: number): PartPlace | null {
  const across = x / innerWidth;
  const down = y / innerHeight;
  return (
    zonesOf(part).find(
      (zone) => across >= zone.x && across <= zone.x + zone.width && down >= zone.y && down <= zone.y + zone.height
    )?.place ?? null
  );
}

const wallBox = () => document.querySelector("[data-tiles]")?.getBoundingClientRect() ?? null;

function edgeWithin(x: number, y: number, width: number, height: number, reach: number): Edge | null {
  const [near, edge] = (
    [
      [x, "left"],
      [width - x, "right"],
      [y, "top"],
      [height - y, "bottom"],
    ] as [number, Edge][]
  ).reduce((best, next) => (next[0] < best[0] ? next : best));
  return near < reach ? edge : null;
}

export const canGoToSide = (part: PartId): part is PanelId => part !== "sidebar" && part !== "player" && PLACES_OF[part].includes("side");

function dropUnder(part: PanelId | "side", wall: DOMRect, px: number, py: number): Drop | null {
  const x = px - wall.x;
  const y = py - wall.y;
  if (canGoToSide(part) && !look.sideOpen) {
    const { width, height, top } = SIDE_TARGET;
    if (Math.abs(x - wall.width / 2) < width / 2 && y > top && y < top + height) return { place: "side" };
  }
  const whole = edgeWithin(x, y, wall.width, wall.height, WHOLE_EDGE_PX);
  if (whole) return { edge: whole };
  const under = Object.entries(look.laid.rects).find(
    ([, r]) => x >= r.x && x <= r.x + r.width && y >= r.y && y <= r.y + r.height
  );
  if (!under) return null;
  const [id, rect] = under as [TileId, Rect];
  if (id === part) return null;
  const across = (x - rect.x) / rect.width;
  const down = (y - rect.y) / rect.height;
  const inMiddle = (reach: number) => Math.abs(across - 0.5) < reach && Math.abs(down - 0.5) < reach;
  if (id === "side" && canGoToSide(part) && inMiddle(MIDDLE * 1.7)) return look.place[part] === "side" ? null : { place: "side" };
  if (id === "page" && part !== "side" && inMiddle(MIDDLE)) return { place: "float" };
  if (id !== "page" && id !== "side" && look.laid.rects[part] && inMiddle(MIDDLE)) return { swap: id };
  return { edge: edgeWithin(across, down, 1, 1, 1)!, at: id };
}

/** A floating part comes along with the pointer and only docks at the edges of the window. */
function edgeUnder(x: number, y: number): Edge | null {
  if (x < EDGE_PX) return "left";
  if (x > innerWidth - EDGE_PX) return "right";
  return y > innerHeight - EDGE_PX ? "bottom" : null;
}

function previewOf(part: PanelId | "side", drop: Drop | null, wall: DOMRect): Rect | null {
  if (!drop) return null;
  if ("place" in drop) {
    const side = look.laid.rects.side;
    if (drop.place === "float" || !look.sideOpen || !side) return null;
    return { ...side, x: side.x + wall.x, y: side.y + wall.y };
  }
  const rect = look.whereTo(part, drop);
  return rect && { ...rect, x: rect.x + wall.x, y: rect.y + wall.y };
}

/** Carries a part of the window from the press on its handle to where it is let go. */
export function carryPart(press: PointerEvent, part: PartId) {
  if (press.button !== 0) return;
  press.preventDefault();
  const box =
    part !== "sidebar" && part !== "player" && part !== "side" && look.place[part] === "float" && look.open[part]
      ? { id: part, start: { ...look.floats[part]! } }
      : null;
  followDrag(press, {
    list: () => null,
    start: () => Object.assign(carried, { part, x: press.clientX, y: press.clientY, place: null, drop: null, preview: null, free: box !== null }),
    move: ({ x, y }) => {
      carried.x = x;
      carried.y = y;
      if (part === "sidebar" || part === "player") {
        carried.place = placeUnder(part, x, y);
        return;
      }
      const wall = wallBox();
      const edge = box ? edgeUnder(x, y) : null;
      const drop = !wall ? null : box ? edge && { edge } : dropUnder(part, wall, x, y);
      // The rectangle is only worked out when it is another one.
      if (JSON.stringify(drop) !== JSON.stringify(carried.drop)) {
        carried.drop = drop;
        carried.preview = wall && previewOf(part, drop, wall);
      }
      if (box) {
        const { start, id } = box;
        look.setFloat(id, { ...start, x: start.x + x - press.clientX, y: start.y + y - press.clientY }, false);
      }
    },
    end: (keep) => {
      const { place, drop, x, y } = carried;
      carried.part = null;
      if (box && (!keep || !drop)) look.setFloat(box.id, keep ? look.floats[box.id]! : box.start, true);
      else if (keep && place) look.move(part, place);
      else if (keep && drop && part !== "sidebar" && part !== "player") look.drop(part, drop, { x, y });
    },
  });
}
