<script lang="ts">
  import { t } from "../i18n";
  import { fade } from "svelte/transition";
  import { carried, carryPart, zonesOf } from "../partDrag.svelte";
  import { appState } from "../stores/app.svelte";
  import { look, PANELS, PART_NAMES, PLACE_NAMES, PRESETS, VIEWS, type PartId } from "../stores/look.svelte";
  import Icon from "./Icon.svelte";

  interface Frame {
    part: PartId;
    x: number;
    y: number;
    width: number;
    height: number;
  }

  let frames = $state.raw<Frame[]>([]);
  let bar = $state<HTMLElement | null>(null);

  // The parts glide and can be resized meanwhile, so their places are read again and again.
  $effect(() => {
    if (!look.arranging) return;
    bar?.focus();
    let frame = 0;
    let before = "";
    const read = () => {
      const next: Frame[] = [];
      for (const element of document.querySelectorAll<HTMLElement>("[data-part]")) {
        const part = element.dataset.part as PartId | "page";
        const { x, y, width, height } = element.getBoundingClientRect();
        if (part !== "page" && width > 0) next.push({ part, x, y, width, height });
      }
      const now = JSON.stringify(next);
      if (now !== before) [frames, before] = [next, now];
      frame = requestAnimationFrame(read);
    };
    read();
    return () => cancelAnimationFrame(frame);
  });

  function onKeyDown(e: KeyboardEvent) {
    if (e.key !== "Escape" || !look.arranging || carried.part) return;
    e.preventDefault();
    e.stopPropagation();
    look.arranging = false;
  }
</script>

<svelte:window onkeydowncapture={onKeyDown} />

{#if look.arranging}
  <div class="fixed inset-0 z-50 bg-black/35" transition:fade={{ duration: appState.calm ? 0 : 160 }}>
    {#each frames as { part, x, y, width, height } (part)}
      {@const low = height < 110}
      <div
        role="presentation"
        onpointerdown={(e) => {
          if (!(e.target as HTMLElement).closest("button")) carryPart(e, part);
        }}
        style="left: {x}px; top: {y}px; width: {width}px; height: {height}px;"
        class="absolute flex cursor-grab items-center justify-center gap-2 overflow-hidden rounded-2xl bg-accent/10 p-2 ring-2 ring-accent/70 transition-colors ring-inset hover:bg-accent/20 active:cursor-grabbing {low
          ? ''
          : 'flex-col'} {carried.part === part ? 'opacity-40' : ''}"
      >
        <span class="flex max-w-full items-center gap-1.5 rounded-full bg-raised py-1.5 ps-2 pe-3 text-[12px] font-semibold text-ink shadow-lg">
          <Icon name="grip" size={13} class="shrink-0 text-mid" />
          {#if width > 100}<span dir="auto" class="truncate">{PART_NAMES[part]}</span>{/if}
        </span>
        {#if part !== "side" && part !== "sidebar" && look.hasViews(part) && width > 180}
          <span class="flex flex-wrap justify-center gap-1 rounded-xl bg-raised p-1 shadow-lg">
            {#each VIEWS[part] as view (view.value)}
              <button
                type="button"
                aria-pressed={look.views[part] === view.value}
                onclick={() => look.setView(part, view.value)}
                class="rounded-lg px-2 py-1 text-[11.5px] font-medium transition-colors {look.views[part] === view.value
                  ? 'bg-ink text-inverse'
                  : 'text-mid hover:text-ink'}"
              >
                {view.label}
              </button>
            {/each}
          </span>
        {/if}
      </div>
    {/each}

    {#if !carried.part}
      <div
        bind:this={bar}
        tabindex="-1"
        role="dialog"
        aria-label={t("Parçaları düzenle")}
        class="spox-pop-enter absolute top-1/2 left-1/2 w-[min(460px,calc(100vw-32px))] -translate-x-1/2 -translate-y-1/2 rounded-2xl bg-raised p-5 text-ink shadow-[0_24px_70px_rgba(0,0,0,0.5)] ring-1 ring-white/[0.09] outline-none"
      >
        <h2 class="text-[17px] font-semibold tracking-tight">{t("Parçaları istediğin yere sürükle")}</h2>
        <p class="mt-1 text-[12.5px] leading-relaxed text-mid">
          {t("Çerçeveli her parça taşınır. Açık olmayanları buradan tutup bırakabilirsin.")}
        </p>
        <div class="mt-3.5 flex flex-wrap gap-2">
          {#each PANELS as id (id)}
            <button
              type="button"
              onpointerdown={(e) => carryPart(e, id)}
              onclick={() => look.show(id)}
              class="flex cursor-grab items-center gap-1.5 rounded-xl bg-white/[0.07] py-2 ps-2 pe-3 text-[12.5px] font-medium text-soft transition-colors hover:bg-white/[0.12] hover:text-ink"
            >
              <Icon name="grip" size={13} class="text-faint" />
              {PART_NAMES[id]}
              <span class="text-[11px] font-normal text-muted">{PLACE_NAMES[look.place[id]]}</span>
            </button>
          {/each}
        </div>
        <div class="mt-4 flex items-center justify-between gap-2">
          <button
            type="button"
            onclick={() => look.use(PRESETS[0])}
            class="rounded-xl px-3 py-2 text-[12.5px] font-medium text-mid transition-colors hover:bg-white/[0.06] hover:text-ink"
          >
            {t("Eski haline getir")}
          </button>
          <button
            type="button"
            onclick={() => (look.arranging = false)}
            class="rounded-xl bg-ink px-5 py-2 text-[12.5px] font-semibold text-inverse transition-opacity hover:opacity-90"
          >
            {t("Bitti")}
          </button>
        </div>
      </div>
    {/if}
  </div>
{/if}

{#if carried.part}
  {@const part = carried.part}
  <div class="pointer-events-none fixed inset-0 z-[80]" transition:fade={{ duration: appState.calm ? 0 : 120 }}>
    {#each zonesOf(part) as zone (zone.place)}
      {@const on = carried.place === zone.place}
      {#if !carried.free || on}
        <div
          style="left: {zone.x * 100}%; top: {zone.y * 100}%; width: {zone.width * 100}%; height: {zone.height * 100}%;"
          class="absolute p-1.5"
        >
          <div
            class="flex h-full w-full items-center justify-center rounded-2xl text-[13px] font-semibold backdrop-blur-md transition-all duration-150 {on
              ? 'bg-accent text-inverse'
              : 'scale-[0.98] bg-page/75 text-soft ring-1 ring-white/[0.14] ring-inset'}"
          >
            {PLACE_NAMES[zone.place]}
          </div>
        </div>
      {/if}
    {/each}
    {#if !carried.free}
      <div
        style="transform: translate3d({carried.x + 12}px, {carried.y + 10}px, 0);"
        class="absolute top-0 left-0 flex items-center gap-1.5 rounded-full bg-raised py-2 ps-2.5 pe-3.5 text-[12.5px] font-semibold text-ink shadow-[0_12px_32px_rgba(0,0,0,0.5)] ring-1 ring-white/[0.12]"
      >
        <Icon name="grip" size={13} class="text-mid" />
        {PART_NAMES[part]}
      </div>
    {/if}
  </div>
{/if}
