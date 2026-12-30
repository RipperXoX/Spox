<script lang="ts">
  import { t } from "../i18n";
  import { onMount } from "svelte";
  import { ACCENT_PRESETS, DEFAULT_ACCENT_HEX } from "../stores/app.svelte";
  import ColorPad from "./ColorPad.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    value: string;
    onChange: (hex: string) => void;
  }

  let { value, onChange }: Props = $props();

  let open = $state(false);
  let containerEl = $state<HTMLDivElement | null>(null);

  onMount(() => {
    const onOutside = (e: PointerEvent) => {
      if (open && containerEl && !containerEl.contains(e.target as Node)) {
        open = false;
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && open) open = false;
    };
    window.addEventListener("pointerdown", onOutside, true);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("pointerdown", onOutside, true);
      window.removeEventListener("keydown", onKey);
    };
  });

  const isCustomActive = $derived(
    !ACCENT_PRESETS.some((p) => p.hex.toLowerCase() === value.toLowerCase())
  );
</script>

<div bind:this={containerEl} class="relative flex flex-wrap items-center gap-2">
  {#each ACCENT_PRESETS as preset (preset.id)}
    {@const active = value.toLowerCase() === preset.hex.toLowerCase()}
    <button
      type="button"
      onclick={() => {
        onChange(preset.hex);
        open = false;
      }}
      class="flex h-6 w-6 items-center justify-center rounded-full transition-transform hover:scale-110 {active
        ? 'ring-2 ring-white ring-offset-2 ring-offset-panel'
        : 'ring-1 ring-white/15'}"
      style="background-color: {preset.hex};"
      title={preset.label}
      aria-label={preset.label}
    ></button>
  {/each}

  <button
    type="button"
    onclick={() => (open = !open)}
    class="ms-1 inline-flex items-center gap-2 rounded-xl px-2.5 py-1.5 text-[11.5px] font-medium transition-colors {open || isCustomActive
      ? 'bg-white/[0.11] text-ink ring-1 ring-white/[0.2]'
      : 'bg-white/[0.05] text-dim ring-1 ring-white/[0.08] hover:bg-white/[0.1]'}"
  >
    <span
      class="h-3.5 w-3.5 rounded-full ring-1 ring-white/25"
      style="background-color: {value};"
    ></span>
    <span>{t("Özel")}</span>
  </button>

  {#if open}
    <div
      class="spox-pop-enter absolute end-0 top-[calc(100%+10px)] z-50 w-64 rounded-2xl bg-raised p-3.5 shadow-[0_20px_56px_rgba(0,0,0,0.72)] ring-1 ring-white/[0.1]"
    >
      <div class="mb-2.5 flex items-center justify-between">
        <span class="text-[11.5px] font-medium text-ink">{t("Özel Vurgu Rengi")}</span>
        <button
          type="button"
          onclick={() => (open = false)}
          class="flex h-5 w-5 items-center justify-center rounded-md text-muted hover:bg-white/[0.08] hover:text-white"
          aria-label={t("Kapat")}
        >
          <Icon name="close" size={11} />
        </button>
      </div>

      <ColorPad {value} fallback={DEFAULT_ACCENT_HEX} {onChange} />
    </div>
  {/if}
</div>
