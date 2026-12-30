<script lang="ts">
  import { t } from "../i18n";
  import { look, START, type Side } from "../stores/look.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import PartPanel from "./PartPanel.svelte";
  import SidePanel from "./SidePanel.svelte";

  /** One edge of the window with the parts that stand there. */
  let { side }: { side: Side | "bottom" } = $props();

  const parts = $derived(look.at(side));
  const shared = $derived(side === look.side && look.sideOpen ? tabsStore.splitTab : undefined);
  let windowWidth = $state(innerWidth);
  let shelf = $state<HTMLElement | null>(null);
  const width = $derived(side === "bottom" ? 0 : look.widths(windowWidth)[side]);

  function startResize(e: MouseEvent) {
    e.preventDefault();
    const [startX, startY] = [e.clientX, e.clientY];
    const startH = shelf?.offsetHeight ?? look.bottomHeight;
    const shown = look.widths(windowWidth);
    const onMove = (ev: MouseEvent) => {
      if (side === "bottom") look.setBottomHeight(startH + startY - ev.clientY);
      else look.resize(side, shown[side] + (ev.clientX - startX) * (side === "left" ? 1 : -1), shown, windowWidth);
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }
</script>

<svelte:window bind:innerWidth={windowWidth} />

{#if side === "bottom" && parts.length > 0}
  <button
    type="button"
    onmousedown={startResize}
    class="spox-gap is-flat -mb-2 h-2 w-full shrink-0 cursor-row-resize bg-transparent transition-colors hover:bg-white/[0.06]"
    title={t("Yüksekliği değiştir")}
    aria-label={t("Yüksekliği değiştir")}
  ></button>
  <div bind:this={shelf} class="spox-stack mt-2 flex max-h-[60%] shrink-0 gap-2" style="height: {look.bottomHeight}px;">
    {#each parts as id (id)}<PartPanel {id} strip />{/each}
  </div>
{:else if parts.length > 0 || shared}
  <div class="flex min-h-0 shrink-0 {side === START ? 'flex-row-reverse' : ''}">
    <button
      type="button"
      onmousedown={startResize}
      class="spox-gap w-2 shrink-0 cursor-col-resize bg-transparent transition-colors hover:bg-white/[0.06]"
      title={t("Yan paneli boyutlandır")}
      aria-label={t("Yan paneli boyutlandır")}
    ></button>
    <div class="spox-stack flex min-w-0 flex-col gap-2" style="width: {width}px;">
      {#if shared}<SidePanel split={shared} />{/if}
      {#each parts as id (id)}<PartPanel {id} />{/each}
    </div>
  </div>
{/if}
