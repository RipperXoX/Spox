import { tick } from "svelte";
import { onward, t } from "../i18n";
import * as tiles from "../tiles";
import type { Bar, Edge, Rect, Shown, Tile, Wall } from "../tiles";
import { appState, type LayoutProfile, type PlayerPosition, type RightPaneMode } from "./app.svelte";
import { spotifyStore } from "./spotify.svelte";
import { tabsStore } from "./tabs.svelte";

/** Parts that can have a place of their own in the window. */
export const PANELS = ["queue", "friends", "info", "lyrics"] as const;
export type PanelId = (typeof PANELS)[number];
/** `side` is the side panel, where the parts share one place and are chosen by their names. `page` is
    the page itself, where only the lyrics can be. A tile has a place of its own next to the others. */
export type PanelPlace = "side" | "page" | "tile" | "float";
export type Side = "left" | "right";
/** Those that can share the side panel. */
const SIDE_PARTS = ["queue", "friends", "info"] as const;
/** Everything that can be moved. */
export type PartId = PanelId | "sidebar" | "player" | "side";
/** What can be chosen by name. A tile is then at that side of the page. */
export type PartPlace = "side" | "page" | "float" | Edge;
/** Where a part is let go: next to another tile, in its place, or along an edge of the window. */
export type Drop = { edge: Edge; at?: TileId } | { swap: TileId } | { place: "side" | "float" };
export type TileId = PanelId | "side" | "page";

export const PART_NAMES: Record<PartId, string> = {
  sidebar: t("Kenar çubuğu"),
  player: t("Oynatıcı çubuğu"),
  side: t("Yan panel"),
  queue: t("Çalma Sırası"),
  friends: t("Arkadaşlar"),
  info: t("Çalan Parça"),
  lyrics: t("Sözler"),
};

export const PLACE_NAMES: Record<PartPlace, string> = {
  side: t("Yan panelde"),
  page: t("Sayfada"),
  left: t("Solda"),
  right: t("Sağda"),
  top: t("Üstte"),
  bottom: t("Altta"),
  float: t("Serbest"),
};

export const PLACES_OF: Record<PartId, readonly PartPlace[]> = {
  sidebar: ["left", "right"],
  player: ["top", "bottom", "left", "right"],
  side: ["left", "right"],
  queue: ["side", "left", "right", "top", "bottom", "float"],
  friends: ["side", "left", "right", "top", "bottom", "float"],
  info: ["side", "left", "right", "top", "bottom", "float"],
  lyrics: ["page", "left", "right", "top", "bottom", "float"],
};

/** The looks of each part and of the pages. The first one is how Spox comes. */
export const VIEWS = {
  queue: [
    { value: "list", label: t("Liste") },
    { value: "covers", label: t("Kapaklar") },
    { value: "times", label: t("Zaman çizgisi") },
  ],
  friends: [
    { value: "cards", label: t("Kartlar") },
    { value: "rows", label: t("Satırlar") },
    { value: "faces", label: t("Yüzler") },
  ],
  info: [
    { value: "full", label: t("Ayrıntılı") },
    { value: "cover", label: t("Yalnız kapak") },
  ],
  player: [
    { value: "classic", label: t("Klasik") },
    { value: "slim", label: t("İnce") },
    { value: "island", label: t("Ada") },
    { value: "glass", label: t("Cam ada") },
  ],
  home: [
    { value: "simple", label: t("Sade") },
    { value: "full", label: t("Kapaklarla dolu") },
  ],
  rows: [
    { value: "rows", label: t("Kaydırmalı") },
    { value: "grid", label: t("Izgara") },
  ],
  cards: [
    { value: "covers", label: t("Kapaklar") },
    { value: "tiles", label: t("Küçük kartlar") },
  ],
  covers: [
    { value: "medium", label: t("Orta") },
    { value: "small", label: t("Küçük") },
    { value: "large", label: t("Büyük") },
  ],
  songs: [
    { value: "table", label: t("Tablo") },
    { value: "wide", label: t("Geniş") },
    { value: "slim", label: t("Sıkı") },
  ],
  head: [
    { value: "side", label: t("Klasik") },
    { value: "big", label: t("Büyük kapak") },
    { value: "center", label: t("Ortalı") },
    { value: "slim", label: t("İnce") },
  ],
  corners: [
    { value: "round", label: t("Yuvarlak") },
    { value: "soft", label: t("Hafif") },
    { value: "sharp", label: t("Keskin") },
  ],
  surface: [
    { value: "apart", label: t("Ayrı kartlar") },
    { value: "joined", label: t("Bitişik") },
  ],
  motion: [
    { value: "lively", label: t("Canlı") },
    { value: "calm", label: t("Sakin#hareket") },
  ],
} as const;
export type ViewKind = keyof typeof VIEWS;
type Views = { [K in ViewKind]: (typeof VIEWS)[K][number]["value"] };

/** These only change the styles, see "Looks" in app.css. */
const STYLE_KINDS = ["rows", "cards", "covers", "head", "corners", "surface", "motion"] as const;

/** Where a line begins: at the right in Arabic. */
export const START: Side = onward === 1 ? "left" : "right";
export const END: Side = onward === 1 ? "right" : "left";
/** The arrangements are written for languages that begin at the left. */
const mirrored = <P extends PartPlace>(place: P): P =>
  (onward === 1 ? place : place === "left" ? "right" : place === "right" ? "left" : place) as P;

interface Arrangement {
  place: Record<PanelId, PartPlace>;
  open: Record<PanelId, boolean>;
  sidebar: Side;
  side: Side;
  views: Views;
}

interface Saved extends Omit<Arrangement, "place" | "side"> {
  place: Record<PanelId, PanelPlace>;
  wall: Tile;
  floats: Partial<Record<PanelId, Rect>>;
  intro: boolean;
  waterSways: boolean;
}

/** What 0.5.0 saved. */
interface OldSaved {
  place?: Partial<Arrangement["place"]>;
  side?: Side;
  leftWidth?: number;
  bottomHeight?: number;
}

const KEY = "spox:look:v1";
/** How large a tile begins, next to the page and above or below it. */
const NEW_TILE = { row: 320, col: 226 };
/** Lower than this and much wider, there is only room for one line. */
const STRIP_HEIGHT = 330;
/** Below this the page has room for little more than its head. */
const LOW_PAGE = 340;
const GAP = 8;
const MIN_FLOAT = { width: 260, height: 220 };

function firstViews(): Views {
  return Object.fromEntries(Object.entries(VIEWS).map(([kind, views]) => [kind, views[0].value])) as Views;
}

const asItComes = (): Arrangement => ({
  place: { queue: "side", friends: "side", info: "side", lyrics: "page" },
  open: { queue: false, friends: false, info: false, lyrics: false },
  sidebar: START,
  side: END,
  views: firstViews(),
});

interface Preset {
  id: string;
  label: string;
  layout: LayoutProfile;
  player: PlayerPosition;
  look: { place?: Partial<Arrangement["place"]>; sidebar?: Side; side?: Side; views?: Partial<Views> };
}

/** Whole arrangements to begin with. */
export const PRESETS: readonly Preset[] = [
  { id: "spox", label: "Spox", layout: "classic", player: "bottom", look: {} },
  {
    id: "plain",
    label: t("Sade"),
    layout: "compact",
    player: "bottom",
    look: { views: { player: "slim", surface: "joined", corners: "soft", queue: "times", friends: "rows", info: "cover" } },
  },
  {
    id: "covers",
    label: t("Kapak ağırlıklı"),
    layout: "compact",
    player: "bottom",
    look: {
      place: { queue: "right" },
      views: { queue: "covers", player: "island", home: "full", rows: "grid", covers: "large", head: "big", songs: "wide", info: "cover" },
    },
  },
  {
    id: "friends",
    label: t("Arkadaşlarla"),
    layout: "classic",
    player: "bottom",
    look: { place: { friends: "right", queue: "bottom" }, views: { friends: "faces", player: "island" } },
  },
  {
    id: "desk",
    label: t("Geniş masa"),
    layout: "classic",
    player: "top",
    look: {
      place: { info: "left", queue: "right" },
      sidebar: "right",
      views: { cards: "tiles", rows: "grid", songs: "slim", head: "slim", corners: "sharp", player: "slim", queue: "times", info: "cover" },
    },
  },
];

function placesOf({ look }: Preset): Arrangement["place"] {
  const place = asItComes().place;
  for (const id of PANELS) place[id] = mirrored(look.place?.[id] ?? place[id]);
  return place;
}

function load(): Partial<Saved> {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<Saved>;
  } catch {
    return {};
  }
}

const within = (value: unknown, low: number, high: number, fallback: number) =>
  typeof value === "number" && Number.isFinite(value) ? Math.max(low, Math.min(high, Math.round(value))) : fallback;

class LookStore {
  place = $state<Record<PanelId, PanelPlace>>({ queue: "side", friends: "side", info: "side", lyrics: "page" });
  /// Where the tiles stand, also those that are closed, so that they come back to the same place.
  private wall = $state.raw<Tile>(tiles.intoDock({ id: tiles.PAGE, px: 0 }, END, { id: "side", px: 336 }, () => true));
  /// The room for all tiles.
  room = $state({ width: 0, height: 0 });
  /// Parts with a place of their own. What is in the side panel follows the side panel.
  open = $state<Arrangement["open"]>(asItComes().open);
  sidebar = $state<Side>(START);
  views = $state<Views>(firstViews());
  /// A short hello whenever Spox opens.
  intro = $state(true);
  /// The water in the player at the side swings when it is moved.
  waterSways = $state(false);
  floats = $state<Partial<Record<PanelId, Rect>>>({});
  /// The parts of the window can be picked up and carried somewhere else.
  arranging = $state(false);
  /// How it was before, for those who change their mind.
  private before: string | null = null;

  constructor() {
    if (typeof localStorage === "undefined") return;
    const saved = load();
    for (const id of PANELS) {
      this.open[id] = saved.open?.[id] === true;
      const box = saved.floats?.[id];
      if (box) this.floats[id] = this.fit(box);
    }
    if (saved.sidebar === "left" || saved.sidebar === "right") this.sidebar = saved.sidebar;
    for (const [kind, views] of Object.entries(VIEWS)) {
      const view = saved.views?.[kind as ViewKind];
      if (views.some(({ value }) => value === view)) Object.assign(this.views, { [kind]: view });
    }
    this.intro = saved.intro !== false;
    this.waterSways = saved.waterSways === true;
    this.readWall(saved);
    $effect.root(() => {
      $effect(() => {
        for (const kind of STYLE_KINDS) document.documentElement.dataset[kind] = this.views[kind];
      });
    });
  }

  private readWall(saved: Partial<Saved>) {
    const wall = tiles.readWall(saved.wall, [tiles.PAGE, "side", ...PANELS]);
    if (!wall) {
      this.fromEdges(saved as OldSaved);
      return;
    }
    this.wall = tiles.holds(wall, "side") ? wall : tiles.atEdge(wall, END, { id: "side", px: NEW_TILE.row });
    for (const id of PANELS) {
      const place = saved.place?.[id];
      const fits = place === "tile" ? tiles.holds(wall, id) : place === "float" || PLACES_OF[id].includes(place as PartPlace);
      if (place && fits) this.place[id] = place;
      if (this.place[id] !== "tile") this.wall = tiles.without(this.wall, id);
    }
  }

  /// Up to 0.5.0 the parts only had the left, the right and the bottom.
  private fromEdges({ place, side, leftWidth, bottomHeight }: OldSaved) {
    const right = appState.splitWidth;
    const left = within(leftWidth, 200, 640, 300);
    this.build(side === "left" || side === "right" ? side : END, { ...asItComes().place, ...place }, (edge) =>
      edge === "left" ? left : edge === "right" ? right : within(bottomHeight, 170, 560, 214)
    );
  }

  /** Lays all tiles anew: the side panel first, then the parts in their order. */
  private build(side: Side, places: Arrangement["place"], sizeAt: (edge: Edge) => number) {
    const all = () => true;
    let wall: Tile = tiles.intoDock({ id: tiles.PAGE, px: 0 }, side, { id: "side", px: sizeAt(side) }, all);
    for (const id of PANELS) {
      const place = places[id];
      if (!PLACES_OF[id].includes(place)) continue;
      if (place === "side" || place === "page" || place === "float") {
        this.place[id] = place;
        continue;
      }
      this.place[id] = "tile";
      wall = tiles.intoDock(wall, place, { id, px: sizeAt(place) }, all);
    }
    this.wall = wall;
  }

  private save() {
    const { place, wall, open, sidebar, views, floats, intro, waterSways } = this;
    const data: Saved = { place, wall, open, sidebar, views, floats, intro, waterSways };
    try {
      localStorage.setItem(KEY, JSON.stringify(data));
    } catch {
      // The look stays until Spox closes.
    }
  }

  get still(): boolean {
    return appState.calm || this.views.motion === "calm" || matchMedia("(prefers-reduced-motion: reduce)").matches;
  }

  /** Makes a change that everybody can follow: each part glides to where it goes. */
  private glide(change: () => void) {
    if (this.still || appState.welcomeOpen || !document.startViewTransition) {
      change();
      return;
    }
    const root = document.documentElement;
    root.classList.add("spox-moving");
    const moving = (this.lastMove = document.startViewTransition(async () => {
      change();
      await tick();
    }));
    // One that is cut short by the next is no fault.
    moving.ready.catch(() => {});
    void moving.finished
      .catch(() => {})
      .then(() => {
        if (this.lastMove === moving) root.classList.remove("spox-moving");
      });
  }
  private lastMove: ViewTransition | null = null;

  startArranging() {
    this.save();
    this.before = localStorage.getItem(KEY);
    this.arranging = true;
  }

  stopArranging(keep: boolean) {
    this.arranging = false;
    const before = this.before;
    this.before = null;
    if (keep || !before) return;
    this.glide(() => {
      const saved = JSON.parse(before) as Saved;
      const sideWasOpen = this.sideOpen;
      Object.assign(this.views, saved.views);
      this.sidebar = saved.sidebar;
      this.place = saved.place;
      this.open = saved.open;
      this.floats = saved.floats;
      this.wall = saved.wall;
      if (sideWasOpen && !this.sideMode) tabsStore.toggleSplit();
      this.save();
    });
  }

  // --- Which part is open -------------------------------------------------------------------------

  /** What the side panel shows. Nothing when all of its parts have places of their own. */
  get sideMode(): RightPaneMode | null {
    const mode = appState.rightPaneMode;
    if (mode === "jam" || this.place[mode === "recent" ? "queue" : mode] === "side") return mode;
    return SIDE_PARTS.find((id) => this.place[id] === "side") ?? null;
  }

  get sideOpen(): boolean {
    const kind = tabsStore.splitTab?.kind;
    if (!kind) return false;
    return (kind !== "now-playing" && kind !== "lyrics") || this.sideMode !== null;
  }

  /** The glass player lets the page go on below it, unless another part is there. */
  get playerOverPage(): boolean {
    if (this.views.player !== "glass" || appState.playerPosition !== "bottom") return false;
    return !this.shownTiles.some((id) => id !== "page" && tiles.sideOfPage(this.wall, id) === "bottom");
  }

  /** At a side of the window the player is a tall pane of glass. */
  get playerAtSide(): boolean {
    return appState.playerPosition === "left" || appState.playerPosition === "right";
  }

  /** Where the menus of the player open. `atBar` is their place when it is a bar. */
  playerMenuAt(atBar: string): string {
    if (this.playerAtSide) return appState.playerPosition === "left" ? "left-24 bottom-4" : "right-24 bottom-4";
    return atBar;
  }

  isOpen(id: PanelId): boolean {
    if (this.place[id] === "page") return tabsStore.activeTab?.kind === id;
    if (this.place[id] !== "side") return this.open[id];
    const kind = tabsStore.splitTab?.kind;
    const mode = this.sideMode;
    return (kind === "now-playing" || kind === "lyrics") && (mode === id || (id === "queue" && mode === "recent"));
  }

  show(id: PanelId) {
    if (this.place[id] === "page") {
      if (!this.isOpen(id)) tabsStore.toggleLyricsMain();
    } else if (this.place[id] === "side") {
      appState.rightPaneMode = id as RightPaneMode;
      tabsStore.openNowPlayingSplit();
    } else if (!this.open[id]) {
      this.open[id] = true;
      this.save();
    }
  }

  hide(id: PanelId) {
    if (this.place[id] === "page") {
      if (this.isOpen(id)) tabsStore.toggleLyricsMain();
    } else if (this.place[id] !== "side") {
      this.open[id] = false;
      this.save();
    } else if (this.isOpen(id)) {
      tabsStore.toggleSplit();
    }
  }

  toggle(id: PanelId) {
    if (this.isOpen(id)) this.hide(id);
    else this.show(id);
  }

  /** For the shortcut: the side panel, or the parts themselves when it has none left. */
  toggleSide() {
    if (this.sideOpen || this.sideMode) {
      tabsStore.toggleSplit();
      return;
    }
    const own = PANELS.filter((id) => this.place[id] !== "page");
    const on = !own.some((id) => this.open[id]);
    for (const id of own) this.open[id] = on;
    this.save();
  }

  /** The open parts that float, or that have tiles of their own. */
  at(place: "float" | "tile"): PanelId[] {
    if (!spotifyStore.isAuthenticated) return [];
    return PANELS.filter((id) => this.place[id] === place && this.open[id]);
  }

  // --- The tiles ----------------------------------------------------------------------------------

  private readonly shownTiles = $derived<TileId[]>(["page", ...(this.sideOpen ? (["side"] as const) : []), ...this.at("tile")]);

  /** `more` is a part that is not there yet. */
  private shown(more?: TileId): Shown {
    const ids = new Set<string>(this.shownTiles);
    if (more) ids.add(more);
    return {
      has: (id) => ids.has(id),
      isSquare: (id) => id === "info" && this.coverOnly,
      gap: this.views.surface === "joined" ? 1 : GAP,
    };
  }

  /** The cover alone is a square. The eco mode asks before it shows covers. */
  private get coverOnly(): boolean {
    return this.views.info === "cover" && !(appState.ecoMode && appState.ecoMinimalPanels);
  }

  readonly laid = $derived<Wall>(tiles.layOut(this.wall, { x: 0, y: 0, ...this.room }, this.shown()));

  /** With parts above or below it the page can be so low that its head has to be smaller. */
  get pageIsLow(): boolean {
    return this.pageHeight > 0 && this.pageHeight < LOW_PAGE;
  }

  /** Something stands right below the page, so its end is in the middle of the window. */
  get pageEndsEarly(): boolean {
    const rect = this.laid.rects.page;
    return rect !== undefined && rect.height > 0 && rect.y + rect.height < this.room.height - 1;
  }

  /** 0 before the room is known. */
  get pageHeight(): number {
    return this.laid.rects.page?.height ?? 0;
  }

  /** Low and wide: what is inside goes on to the side. */
  isStrip(id: PanelId): boolean {
    const rect = this.place[id] === "tile" ? this.laid.rects[id] : undefined;
    return rect !== undefined && rect.height < STRIP_HEIGHT && rect.width > rect.height * 1.7;
  }

  /** The cover fills a tile that has about its shape. In a tall one the words stand below it. */
  get coverFills(): boolean {
    const rect = this.place.info === "tile" ? this.laid.rects.info : undefined;
    return rect !== undefined && this.coverOnly && rect.width < rect.height * 1.7 && rect.height < rect.width * 1.35;
  }

  /** `bar` is as it was when it was taken, `by` how far it has gone since. */
  pull(bar: Bar, by: number) {
    const sizes = tiles.pulled(bar, by, this.shown());
    const change = (tile: Tile): Tile => {
      if (!tiles.isGroup(tile)) return tile;
      if (tile !== this.pulledGroup && tile !== bar.group) return { ...tile, items: tile.items.map(change) };
      const items = tile.items.map((item, i) => {
        const px = sizes[i] ?? item.px;
        // Only what was made larger or smaller itself is no square any more.
        const freed = !tiles.isGroup(item) && bar.at.includes(i) && px !== bar.sizes[i];
        return freed ? { ...item, px, free: true } : { ...item, px };
      });
      return (this.pulledGroup = { ...tile, items });
    };
    this.wall = change(this.wall);
  }
  private pulledGroup: Tile | null = null;

  pullEnds() {
    this.pulledGroup = null;
    this.save();
  }

  /** The wall as it would be with a part let go there. */
  private withDrop(part: TileId, drop: Drop): Tile | null {
    if ("place" in drop) return null;
    let wall = tiles.settled(this.wall, this.laid);
    if ("swap" in drop) return tiles.swapped(wall, part, drop.swap);
    const { edge, at } = drop;
    const across = edge === "left" || edge === "right" ? "width" : "height";
    const usual = NEW_TILE[across === "width" ? "row" : "col"];
    const own = this.laid.rects[part]?.[across];
    wall = tiles.without(wall, part);
    if (!at) return tiles.atEdge(wall, edge, { id: part, px: usual });
    if (at === part) return null;
    const room = this.laid.rects[at]?.[across] ?? usual * 2;
    // The page keeps most of its room, any other tile gives half of it.
    const px = at === "page" ? Math.min(own ?? usual, usual * 1.4, room / 2) : (room - GAP) / 2;
    return tiles.beside(wall, at, edge, { id: part, px }, room - GAP - px);
  }

  /** Where a part would be when it is let go there. */
  whereTo(part: TileId, drop: Drop): Rect | null {
    const wall = this.withDrop(part, drop);
    return wall && (tiles.layOut(wall, { x: 0, y: 0, ...this.room }, this.shown(part)).rects[part] ?? null);
  }

  // --- Where the parts are ------------------------------------------------------------------------

  placeOf(part: PartId): PartPlace {
    if (part === "sidebar") return this.sidebar;
    if (part === "player") return appState.playerPosition;
    const place = part === "side" ? "tile" : this.place[part];
    return place === "tile" ? (tiles.sideOfPage(this.wall, part) ?? END) : place;
  }

  /** `at` is where a floating part was let go. */
  move(part: PartId, place: PartPlace, at?: { x: number; y: number }) {
    if (!PLACES_OF[part].includes(place)) return;
    if (part === "player") {
      if (place !== appState.playerPosition) this.glide(() => appState.setPlayerPosition(place as PlayerPosition));
      return;
    }
    this.glide(() => {
      if (part === "sidebar") this.sidebar = place as Side;
      else if (place === "side" || place === "page" || place === "float") this.movePanel(part as PanelId, place, at);
      else {
        const wall = tiles.without(tiles.settled(this.wall, this.laid), part);
        const px = place === "left" || place === "right" ? NEW_TILE.row : NEW_TILE.col;
        this.lay(part, tiles.intoDock(wall, place, { id: part, px }, this.shown().has));
      }
      this.save();
    });
  }

  /** Lets a part go where it was carried. */
  drop(part: PanelId | "side", drop: Drop, at: { x: number; y: number }) {
    if ("place" in drop) {
      this.move(part, drop.place, at);
      return;
    }
    // Worked out when its turn comes: the part before may still be on its way.
    this.glide(() => {
      const wall = this.withDrop(part, drop);
      if (!wall) return;
      this.lay(part, wall);
      this.save();
    });
  }

  private lay(part: PanelId | "side", wall: Tile) {
    if (part !== "side") {
      if (this.place[part] !== "tile") this.leave(part);
      this.place[part] = "tile";
      this.open[part] = true;
    }
    this.wall = wall;
  }

  /// The side panel and the page close with a part that goes.
  private leave(id: PanelId) {
    if (this.place[id] === "side" || this.place[id] === "page") this.hide(id);
  }

  private movePanel(id: PanelId, place: "side" | "page" | "float", at?: { x: number; y: number }) {
    if (this.place[id] !== place) this.leave(id);
    if (this.place[id] === "tile") this.wall = tiles.without(this.wall, id);
    this.place[id] = place;
    if (place !== "float") {
      this.open[id] = false;
      this.show(id);
      return;
    }
    if (place === "float") {
      const { width, height } = this.floats[id] ?? { width: 340, height: 440 };
      const x = at ? at.x - width / 2 : (innerWidth - width) / 2;
      this.floats[id] = this.fit({ x, y: at ? at.y - 20 : (innerHeight - height) / 2, width, height });
    }
    this.open[id] = true;
  }

  /** Keeps a floating part inside the window, also when that got smaller. */
  fit({ x, y, width, height }: Rect): Rect {
    const w = within(width, MIN_FLOAT.width, Math.max(MIN_FLOAT.width, innerWidth - 24), 340);
    const h = within(height, MIN_FLOAT.height, Math.max(MIN_FLOAT.height, innerHeight - 70), 440);
    return {
      width: w,
      height: h,
      x: within(x, 8, Math.max(8, innerWidth - w - 8), 80),
      y: within(y, 50, Math.max(50, innerHeight - h - 8), 80),
    };
  }

  setFloat(id: PanelId, box: Rect, done: boolean) {
    this.floats[id] = this.fit(box);
    if (done) this.save();
  }

  // --- How they look ------------------------------------------------------------------------------

  /** A low and wide tile only has room for one line, whatever the look, but the cover can stand alone.
      The player has one look at the sides. */
  hasViews(part: PanelId | "player"): part is Exclude<PanelId, "lyrics"> | "player" {
    if (part === "lyrics") return false;
    return part === "player" ? !this.playerAtSide : part === "info" || !this.isStrip(part);
  }

  setView<K extends ViewKind>(kind: K, view: Views[K]) {
    if (this.views[kind] === view) return;
    this.glide(() => {
      this.views[kind] = view;
      if (kind === "info") this.wall = tiles.unfreed(this.wall, "info");
      this.save();
    });
  }

  setWaterSways(on: boolean) {
    this.waterSways = on;
    this.save();
  }

  setIntro(on: boolean) {
    this.intro = on;
    this.save();
  }

  use(preset: Preset) {
    this.glide(() => {
      const first = asItComes();
      const { sidebar = "left", side = "right", views } = preset.look;
      this.build(mirrored(side), placesOf(preset), (edge) => NEW_TILE[edge === "left" || edge === "right" ? "row" : "col"]);
      for (const id of PANELS) this.open[id] = this.place[id] === "tile" || this.place[id] === "float";
      this.sidebar = mirrored(sidebar);
      this.views = { ...first.views, motion: this.views.motion, ...views };
      if (tabsStore.splitTab?.kind === "now-playing") tabsStore.toggleSplit();
      appState.setLayout(preset.layout);
      if (appState.playerPosition !== preset.player) appState.setPlayerPosition(preset.player);
      this.save();
    });
  }

  isPreset(preset: Preset): boolean {
    const first = asItComes();
    const { look, layout, player } = preset;
    const views = { ...first.views, motion: this.views.motion, ...look.views };
    const place = placesOf(preset);
    return (
      appState.layout === layout &&
      appState.playerPosition === player &&
      this.sidebar === mirrored(look.sidebar ?? "left") &&
      this.placeOf("side") === mirrored(look.side ?? "right") &&
      PANELS.every((id) => this.placeOf(id) === place[id]) &&
      (Object.keys(views) as ViewKind[]).every((kind) => this.views[kind] === views[kind])
    );
  }
}

export const look = new LookStore();
