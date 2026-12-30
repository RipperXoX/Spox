import { tick } from "svelte";
import { onward, t } from "../i18n";
import { appState, type LayoutProfile, type PlayerPosition, type RightPaneMode } from "./app.svelte";
import { spotifyStore } from "./spotify.svelte";
import { tabsStore } from "./tabs.svelte";

/** Parts that can have a place of their own in the window. */
export const PANELS = ["queue", "friends", "info"] as const;
export type PanelId = (typeof PANELS)[number];
/** `side` is the side panel, where the parts share one place and are chosen by their names. */
export type PanelPlace = "side" | "left" | "right" | "bottom" | "float";
export type Side = "left" | "right";
/** Everything that can be moved. */
export type PartId = PanelId | "sidebar" | "player" | "side";
export type PartPlace = PanelPlace | "top";

export const PART_NAMES: Record<PartId, string> = {
  sidebar: t("Kenar çubuğu"),
  player: t("Oynatıcı çubuğu"),
  side: t("Yan panel"),
  queue: t("Çalma Sırası"),
  friends: t("Arkadaşlar"),
  info: t("Çalan Parça"),
};

export const PLACE_NAMES: Record<PartPlace, string> = {
  side: t("Yan panelde"),
  left: t("Solda"),
  right: t("Sağda"),
  top: t("Üstte"),
  bottom: t("Altta"),
  float: t("Serbest"),
};

export const PLACES_OF: Record<PartId, readonly PartPlace[]> = {
  sidebar: ["left", "right"],
  player: ["top", "bottom"],
  side: ["left", "right"],
  queue: ["side", "left", "right", "bottom", "float"],
  friends: ["side", "left", "right", "bottom", "float"],
  info: ["side", "left", "right", "bottom", "float"],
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

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

interface Arrangement {
  place: Record<PanelId, PanelPlace>;
  open: Record<PanelId, boolean>;
  sidebar: Side;
  side: Side;
  views: Views;
}

interface Saved extends Arrangement {
  leftWidth: number;
  bottomHeight: number;
  floats: Partial<Record<PanelId, Box>>;
  intro: boolean;
}

const KEY = "spox:look:v1";
const MIN_DOCK = 200;
const MAX_DOCK = 640;
const MIN_PAGE = 340;
const MIN_FLOAT = { width: 260, height: 220 };

function firstViews(): Views {
  return Object.fromEntries(Object.entries(VIEWS).map(([kind, views]) => [kind, views[0].value])) as Views;
}

const asItComes = (): Arrangement => ({
  place: { queue: "side", friends: "side", info: "side" },
  open: { queue: false, friends: false, info: false },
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
  for (const id of PANELS) place[id] = mirrored(look.place?.[id] ?? "side");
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
  place = $state<Arrangement["place"]>(asItComes().place);
  /// Parts with a place of their own. What is in the side panel follows the side panel.
  open = $state<Arrangement["open"]>(asItComes().open);
  sidebar = $state<Side>(START);
  side = $state<Side>(END);
  views = $state<Views>(firstViews());
  /// A short hello whenever Spox opens.
  intro = $state(true);
  leftWidth = $state(300);
  bottomHeight = $state(214);
  floats = $state<Partial<Record<PanelId, Box>>>({});
  /// The parts of the window can be picked up and carried somewhere else.
  arranging = $state(false);

  constructor() {
    if (typeof localStorage === "undefined") return;
    const saved = load();
    for (const id of PANELS) {
      const place = saved.place?.[id];
      if (place && PLACES_OF[id].includes(place)) this.place[id] = place;
      this.open[id] = saved.open?.[id] === true;
      const box = saved.floats?.[id];
      if (box) this.floats[id] = this.fit(box);
    }
    if (saved.sidebar === "left" || saved.sidebar === "right") this.sidebar = saved.sidebar;
    if (saved.side === "left" || saved.side === "right") this.side = saved.side;
    for (const [kind, views] of Object.entries(VIEWS)) {
      const view = saved.views?.[kind as ViewKind];
      if (views.some(({ value }) => value === view)) Object.assign(this.views, { [kind]: view });
    }
    this.intro = saved.intro !== false;
    this.leftWidth = within(saved.leftWidth, MIN_DOCK, MAX_DOCK, 300);
    this.bottomHeight = within(saved.bottomHeight, 170, 560, 214);
    $effect.root(() => {
      $effect(() => {
        for (const kind of STYLE_KINDS) document.documentElement.dataset[kind] = this.views[kind];
      });
    });
  }

  private save() {
    const { place, open, sidebar, side, views, leftWidth, bottomHeight, floats, intro } = this;
    const data: Saved = { place, open, sidebar, side, views, leftWidth, bottomHeight, floats, intro };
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

  // --- Which part is open -------------------------------------------------------------------------

  /** What the side panel shows. Nothing when all of its parts have places of their own. */
  get sideMode(): RightPaneMode | null {
    const mode = appState.rightPaneMode;
    if (mode === "jam" || this.place[mode === "recent" ? "queue" : mode] === "side") return mode;
    return PANELS.find((id) => this.place[id] === "side") ?? null;
  }

  get sideOpen(): boolean {
    const kind = tabsStore.splitTab?.kind;
    if (!kind) return false;
    return (kind !== "now-playing" && kind !== "lyrics") || this.sideMode !== null;
  }

  /** The glass player lets the page go on below it, unless another part is at the bottom. */
  get playerOverPage(): boolean {
    return this.views.player === "glass" && appState.playerPosition === "bottom" && this.at("bottom").length === 0;
  }

  isOpen(id: PanelId): boolean {
    if (this.place[id] !== "side") return this.open[id];
    const kind = tabsStore.splitTab?.kind;
    const mode = this.sideMode;
    return (kind === "now-playing" || kind === "lyrics") && (mode === id || (id === "queue" && mode === "recent"));
  }

  show(id: PanelId) {
    if (this.place[id] === "side") {
      appState.rightPaneMode = id;
      tabsStore.openNowPlayingSplit();
    } else if (!this.open[id]) {
      this.open[id] = true;
      this.save();
    }
  }

  hide(id: PanelId) {
    if (this.place[id] !== "side") {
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
    const on = !PANELS.some((id) => this.open[id]);
    for (const id of PANELS) this.open[id] = on;
    this.save();
  }

  /** The parts at one edge of the window, or those that float. */
  at(place: PanelPlace): PanelId[] {
    if (!spotifyStore.isAuthenticated) return [];
    return PANELS.filter((id) => this.place[id] === place && this.open[id]);
  }

  // --- Where the parts are ------------------------------------------------------------------------

  placeOf(part: PartId): PartPlace {
    if (part === "sidebar") return this.sidebar;
    if (part === "side") return this.side;
    if (part === "player") return appState.playerPosition;
    return this.place[part];
  }

  /** `at` is where a floating part was let go. */
  move(part: PartId, place: PartPlace, at?: { x: number; y: number }) {
    if (!PLACES_OF[part].includes(place)) return;
    if (part === "player") {
      if (place !== appState.playerPosition) this.glide(() => appState.togglePlayerPosition());
      return;
    }
    this.glide(() => {
      if (part === "sidebar") this.sidebar = place as Side;
      else if (part === "side") this.side = place as Side;
      else this.movePanel(part, place as PanelPlace, at);
      this.save();
    });
  }

  private movePanel(id: PanelId, place: PanelPlace, at?: { x: number; y: number }) {
    const inSide = this.isOpen(id) && this.place[id] === "side";
    this.place[id] = place;
    if (place === "side") {
      this.open[id] = false;
      this.show(id);
      return;
    }
    if (inSide) tabsStore.toggleSplit();
    if (place === "float") {
      const { width, height } = this.floats[id] ?? { width: 340, height: 440 };
      const x = at ? at.x - width / 2 : (innerWidth - width) / 2;
      this.floats[id] = this.fit({ x, y: at ? at.y - 20 : (innerHeight - height) / 2, width, height });
    }
    this.open[id] = true;
  }

  /** Keeps a floating part inside the window, also when that got smaller. */
  fit({ x, y, width, height }: Box): Box {
    const w = within(width, MIN_FLOAT.width, Math.max(MIN_FLOAT.width, innerWidth - 24), 340);
    const h = within(height, MIN_FLOAT.height, Math.max(MIN_FLOAT.height, innerHeight - 70), 440);
    return {
      width: w,
      height: h,
      x: within(x, 8, Math.max(8, innerWidth - w - 8), 80),
      y: within(y, 50, Math.max(50, innerHeight - h - 8), 80),
    };
  }

  setFloat(id: PanelId, box: Box, done: boolean) {
    this.floats[id] = this.fit(box);
    if (done) this.save();
  }

  private hasDock(side: Side): boolean {
    return this.at(side).length > 0 || (side === this.side && this.sideOpen);
  }

  /** What the parts at both sides can have together, so that the page between them stays usable. */
  private roomAtSides(windowWidth: number): number {
    const sidebar = appState.layout === "zen" ? 0 : (appState.layout === "compact" ? 68 : appState.sidebarWidth) + 8;
    return Math.max(MIN_DOCK, windowWidth - 32 - sidebar - MIN_PAGE);
  }

  /** How wide the parts at each side are shown. In a small window both give way. */
  widths(windowWidth: number): Record<Side, number> {
    const left = this.hasDock("left") ? this.leftWidth : 0;
    const right = this.hasDock("right") ? appState.splitWidth : 0;
    const share = Math.min(1, this.roomAtSides(windowWidth) / Math.max(1, left + right));
    return { left: Math.floor(left * share), right: Math.floor(right * share) };
  }

  /** `shown` are the widths when the edge was taken. The other side stays as it was then. */
  resize(side: Side, px: number, shown: Record<Side, number>, windowWidth: number) {
    const other = side === "left" ? "right" : "left";
    const most = Math.max(MIN_DOCK, this.roomAtSides(windowWidth) - shown[other]);
    const widths = { ...shown, [side]: Math.max(MIN_DOCK, Math.min(most, px)) };
    if (widths.left) this.leftWidth = within(widths.left, MIN_DOCK, MAX_DOCK, 300);
    if (widths.right) appState.setSplitWidth(widths.right);
    this.save();
  }

  setBottomHeight(px: number) {
    this.bottomHeight = within(px, 170, 560, 214);
    this.save();
  }

  // --- How they look ------------------------------------------------------------------------------

  /** At the bottom there is only room for one line, whatever the look. */
  hasViews(part: PanelId | "player"): boolean {
    return part === "player" || this.place[part] !== "bottom";
  }

  setView<K extends ViewKind>(kind: K, view: Views[K]) {
    if (this.views[kind] === view) return;
    this.glide(() => {
      this.views[kind] = view;
      this.save();
    });
  }

  setIntro(on: boolean) {
    this.intro = on;
    this.save();
  }

  use(preset: Preset) {
    this.glide(() => {
      const first = asItComes();
      const { sidebar = "left", side = "right", views } = preset.look;
      this.place = placesOf(preset);
      for (const id of PANELS) this.open[id] = this.place[id] !== "side";
      this.sidebar = mirrored(sidebar);
      this.side = mirrored(side);
      this.views = { ...first.views, motion: this.views.motion, ...views };
      if (tabsStore.splitTab?.kind === "now-playing") tabsStore.toggleSplit();
      appState.setLayout(preset.layout);
      if (appState.playerPosition !== preset.player) appState.togglePlayerPosition();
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
      this.side === mirrored(look.side ?? "right") &&
      PANELS.every((id) => this.place[id] === place[id]) &&
      (Object.keys(views) as ViewKind[]).every((kind) => this.views[kind] === views[kind])
    );
  }
}

export const look = new LookStore();
