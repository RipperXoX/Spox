<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "../i18n";
  import { look } from "../stores/look.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import type { Bar, Rect } from "../tiles";
  import CoverCorner from "./CoverCorner.svelte";
  import PartPanel from "./PartPanel.svelte";
  import SidePanel from "./SidePanel.svelte";

  /** The page and every part next to it. All of them stay where they are in the document, whatever
      their places are, so that moving one does not begin the others anew. */
  let { page }: { page: Snippet } = $props();

  /** Wide enough to be caught, also where the tiles touch. */
  const GRIP = 8;
  /** What the glass player covers. The page goes on below it, nothing else does. */
  const UNDER_PLAYER = 80;

  const laid = $derived(look.laid);
  const split = $derived(tabsStore.splitTab);

  function placeOf(rect: Rect | undefined, isPage = false): string {
    // Before the room is known, the page has all of it.
    if (!rect || rect.width === 0) return isPage ? "inset: 0;" : "display: none;";
    const covered = !isPage && look.playerOverPage && rect.y + rect.height > look.room.height - UNDER_PLAYER;
    const height = covered ? Math.max(0, rect.height - UNDER_PLAYER) : rect.height;
    return `left: ${rect.x}px; top: ${rect.y}px; width: ${rect.width}px; height: ${height}px;`;
  }

  function gripOf({ x, y, width, height, way }: Bar): string {
    return way === "row"
      ? `position: absolute; margin: 0; left: ${x + width / 2 - GRIP / 2}px; top: ${y}px; width: ${GRIP}px; height: ${height}px;`
      : `position: absolute; margin: 0; left: ${x}px; top: ${y + height / 2 - GRIP / 2}px; width: ${width}px; height: ${GRIP}px;`;
  }

  function take(press: PointerEvent & { currentTarget: HTMLElement }, bar: Bar) {
    if (press.button !== 0) return;
    press.preventDefault();
    const grip = press.currentTarget;
    grip.setPointerCapture(press.pointerId);
    const onMove = (e: PointerEvent) =>
      look.pull(bar, bar.way === "row" ? e.clientX - press.clientX : e.clientY - press.clientY);
    const onEnd = () => {
      grip.removeEventListener("pointermove", onMove);
      grip.removeEventListener("lostpointercapture", onEnd);
      look.pullEnds();
    };
    grip.addEventListener("pointermove", onMove);
    grip.addEventListener("lostpointercapture", onEnd);
  }

  function pullByKey(e: KeyboardEvent, bar: Bar) {
    const by = { row: { ArrowLeft: -16, ArrowRight: 16 }, col: { ArrowUp: -16, ArrowDown: 16 } }[bar.way] as Record<string, number>;
    if (!by[e.key]) return;
    e.preventDefault();
    look.pull(bar, by[e.key]);
    look.pullEnds();
  }
</script>

<main
  data-tiles
  bind:clientWidth={look.room.width}
  bind:clientHeight={look.room.height}
  class="relative min-w-0 flex-1 overflow-hidden"
>
  <div class="absolute flex flex-col {look.pageEndsEarly ? 'ends-early' : ''}" style={placeOf(laid.rects.page, true)}>{@render page()}</div>

  {#if split && look.sideOpen}
    <div class="absolute flex" style={placeOf(laid.rects.side)}><SidePanel {split} /></div>
  {/if}
  {#each look.at("tile") as id (id)}
    <div class="@container/part absolute flex" style={placeOf(laid.rects[id])}>
      {#if id === "info" && look.coverFills}<CoverCorner />{:else}<PartPanel {id} strip={look.isStrip(id)} />{/if}
    </div>
  {/each}

  {#each laid.bars as bar (bar.key)}
    <button
      type="button"
      onpointerdown={(e) => take(e, bar)}
      onkeydown={(e) => pullByKey(e, bar)}
      class="spox-gap {bar.way === 'row' ? 'cursor-col-resize' : 'is-flat cursor-row-resize'}"
      style={gripOf(bar)}
      aria-label={bar.way === "row" ? t("Yan paneli boyutlandır") : t("Yüksekliği değiştir")}
    ></button>
  {/each}
</main>
