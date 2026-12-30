import { followDrag } from "./followDrag";
import { look, PLACES_OF, type PartId, type PartPlace } from "./stores/look.svelte";

export interface Zone {
  place: PartPlace;
  /** In parts of the window. */
  x: number;
  y: number;
  width: number;
  height: number;
}

const EDGE_PX = 40;

const ZONES: Record<PartPlace, Omit<Zone, "place">> = {
  left: { x: 0, y: 0.08, width: 0.22, height: 0.8 },
  right: { x: 0.78, y: 0.08, width: 0.22, height: 0.8 },
  top: { x: 0, y: 0.06, width: 1, height: 0.18 },
  bottom: { x: 0.23, y: 0.68, width: 0.54, height: 0.2 },
  side: { x: 0.23, y: 0.08, width: 0.54, height: 0.16 },
  float: { x: 0.23, y: 0.26, width: 0.54, height: 0.4 },
};

/** The part in the user's hand, and where it would go. */
export const carried = $state<{ part: PartId | null; x: number; y: number; place: PartPlace | null; free: boolean }>({
  part: null,
  x: 0,
  y: 0,
  place: null,
  free: false,
});

export function zonesOf(part: PartId): Zone[] {
  return PLACES_OF[part].map((place) =>
    part === "player" && place === "bottom"
      ? { place, x: 0, y: 0.76, width: 1, height: 0.22 }
      : { place, ...ZONES[place] }
  );
}

function placeUnder(part: PartId, x: number, y: number): PartPlace | null {
  const across = x / innerWidth;
  const down = y / innerHeight;
  return (
    zonesOf(part).find(
      (zone) => across >= zone.x && across <= zone.x + zone.width && down >= zone.y && down <= zone.y + zone.height
    )?.place ?? null
  );
}

/** A floating part comes along with the pointer and only docks at the edges of the window. */
function edgeUnder(x: number, y: number): PartPlace | null {
  if (x < EDGE_PX) return "left";
  if (x > innerWidth - EDGE_PX) return "right";
  return y > innerHeight - EDGE_PX ? "bottom" : null;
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
    start: () => Object.assign(carried, { part, x: press.clientX, y: press.clientY, place: null, free: box !== null }),
    move: ({ x, y }) => {
      carried.x = x;
      carried.y = y;
      carried.place = box ? edgeUnder(x, y) : placeUnder(part, x, y);
      if (box) {
        const { start, id } = box;
        look.setFloat(id, { ...start, x: start.x + x - press.clientX, y: start.y + y - press.clientY }, false);
      }
    },
    end: (keep) => {
      const { place, x, y } = carried;
      carried.part = null;
      if (box && (!keep || !place)) look.setFloat(box.id, keep ? look.floats[box.id]! : box.start, true);
      else if (keep && place) look.move(part, place, { x, y });
    },
  });
}
