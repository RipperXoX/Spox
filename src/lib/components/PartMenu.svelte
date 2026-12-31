<script lang="ts">
  import { t } from "../i18n";
  import { portal } from "../portal";
  import { look, PART_NAMES, PLACE_NAMES, PLACES_OF, type PanelId } from "../stores/look.svelte";
  import Icon from "./Icon.svelte";
  import Toggle from "./Toggle.svelte";
  import ViewChoice from "./ViewChoice.svelte";

  /** How a part looks and where it stands, asked at the part itself. */
  let { part }: { part: PanelId | "player" } = $props();

  const WIDTH = 268;
  let button = $state<HTMLButtonElement | null>(null);
  let height = $state(0);
  let at = $state<DOMRect | null>(null);

  const left = $derived(at ? Math.max(8, Math.min(at.right - WIDTH, innerWidth - WIDTH - 8)) : 0);
  const top = $derived(
    at ? Math.max(8, at.bottom + 6 + height > innerHeight - 8 ? at.top - height - 6 : at.bottom + 6) : 0
  );
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && (at = null)} onresize={() => (at = null)} />

<button
  bind:this={button}
  type="button"
  aria-expanded={at !== null}
  onclick={() => (at = at ? null : button!.getBoundingClientRect())}
  class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg transition-colors hover:bg-white/[0.07] hover:text-ink {at
    ? 'bg-white/[0.1] text-ink'
    : 'text-muted'}"
  title={t("Görünümü ve yeri")}
  aria-label={t("{0}: görünümü ve yeri", PART_NAMES[part])}
>
  <Icon name="arrange" size={14} />
</button>

{#if at}
  <div use:portal>
    <div class="fixed inset-0 z-[70]" role="presentation" onclick={() => (at = null)}></div>
    <div
      bind:offsetHeight={height}
      style="left: {left}px; top: {top}px; width: {WIDTH}px;"
      class="spox-pop-enter fixed z-[71] rounded-2xl bg-raised p-3 text-ink shadow-[0_18px_48px_rgba(0,0,0,0.5)] ring-1 ring-white/[0.08]"
    >
      {#if look.hasViews(part)}
        <div class="mb-2 text-[12px] font-semibold">{t("Görünüm")}</div>
        <div class="mb-3.5"><ViewChoice kind={part} /></div>
      {/if}
      {#if part === "player" && look.playerAtSide}
        <div class="mb-3.5 flex items-center justify-between gap-3">
          <span class="text-[12px] font-semibold">{t("Su sallansın")}</span>
          <Toggle checked={look.waterSways} label={t("Su sallansın")} onToggle={() => look.setWaterSways(!look.waterSways)} />
        </div>
      {/if}
      <div class="mb-2 text-[12px] font-semibold">{t("Yeri")}</div>
      <div class="flex flex-wrap gap-1.5">
        {#each PLACES_OF[part] as place (place)}
          {@const on = look.placeOf(part) === place}
          <button
            type="button"
            aria-pressed={on}
            onclick={() => {
              at = null;
              if (!on) look.move(part, place);
            }}
            class="rounded-lg px-2.5 py-1.5 text-[12px] font-medium transition-colors {on
              ? 'bg-ink text-inverse'
              : 'bg-white/[0.07] text-soft hover:bg-white/[0.12] hover:text-ink'}"
          >
            {PLACE_NAMES[place]}
          </button>
        {/each}
      </div>
      <button
        type="button"
        onclick={() => {
          at = null;
          look.startArranging();
        }}
        class="mt-3 w-full rounded-lg py-1.5 text-[12px] font-medium text-mid transition-colors hover:bg-white/[0.06] hover:text-ink"
      >
        {t("Bütün parçaları düzenle")}
      </button>
    </div>
  </div>
{/if}
