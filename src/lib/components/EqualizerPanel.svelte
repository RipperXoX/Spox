<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { getEqConfig, setEqConfig, type EqConfig } from "../ipc/commands";

  const BAND_LABELS = ["32", "64", "125", "250", "500", "1K", "2K", "4K", "8K", "16K"];

  const PRESETS: { id: string; label: string; bands: number[] }[] = [
    { id: "flat", label: "Düz", bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
    { id: "bass", label: "Bas", bands: [5.5, 4.5, 3.0, 1.0, 0, 0, 0.5, 1.0, 1.5, 1.5] },
    { id: "vocal", label: "Vokal", bands: [-2.0, -1.5, -0.5, 1.5, 3.0, 3.5, 2.5, 1.0, 0, -1.0] },
    { id: "acoustic", label: "Akustik", bands: [2.5, 2.0, 1.0, 0.5, 1.5, 1.0, 2.0, 2.5, 2.0, 1.0] },
    { id: "electronic", label: "Elektronik", bands: [4.5, 3.5, 1.5, 0, -1.5, 0.5, 2.0, 3.0, 3.5, 4.0] },
    { id: "night", label: "Gece", bands: [-3.0, -2.0, 0.5, 1.5, 2.0, 1.5, 0.5, -0.5, -2.0, -3.0] },
  ];

  let config = $state<EqConfig>({
    enabled: false,
    preset: "flat",
    bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  });

  let saveTimer: ReturnType<typeof setTimeout> | null = null;

  onMount(() => {
    void getEqConfig().then((res) => {
      config = res;
    });
  });

  onDestroy(() => {
    if (saveTimer) clearTimeout(saveTimer);
  });

  async function persistNow(next: EqConfig) {
    const prev = config;
    config = next;
    try {
      await setEqConfig(next);
    } catch {
      config = prev;
    }
  }

  async function toggleEnabled() {
    if (saveTimer) clearTimeout(saveTimer);
    await persistNow({ ...config, enabled: !config.enabled });
  }

  async function applyPreset(preset: (typeof PRESETS)[number]) {
    if (saveTimer) clearTimeout(saveTimer);
    await persistNow({
      enabled: true,
      preset: preset.id,
      bands: [...preset.bands],
    });
  }

  function updateBand(index: number, value: number) {
    const nextBands = [...config.bands];
    nextBands[index] = value;
    const next: EqConfig = {
      enabled: true,
      preset: "custom",
      bands: nextBands,
    };
    config = next;
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      void setEqConfig(next).catch(() => {});
    }, 80);
  }
</script>

<div class="rounded-2xl bg-[#15161a] p-4 ring-1 ring-white/[0.05]">
  <div class="flex items-center justify-between gap-4">
    <div>
      <div class="text-[13px] text-[#eceef2]">10-Band Ekolayzer (Rust DSP)</div>
      <div class="text-[11.5px] text-[#787d89]">
        Kapalı veya düz profilde %0 CPU yükü; açıkken gerçek zamanlı 64-bit Biquad filtreleme.
      </div>
    </div>
    <button
      type="button"
      onclick={toggleEnabled}
      class="rounded-xl px-3 py-1.5 text-xs transition-colors {config.enabled
        ? 'bg-[#252822] text-[#b8d4a3]'
        : 'bg-white/[0.06] text-[#c5c9d2] hover:bg-white/[0.1]'}"
    >
      {config.enabled ? "Açık" : "Kapalı"}
    </button>
  </div>

  <div class="mt-3.5 flex flex-wrap gap-1.5">
    {#each PRESETS as preset (preset.id)}
      <button
        type="button"
        onclick={() => applyPreset(preset)}
        class="rounded-lg px-2.5 py-1 text-[11.5px] transition-colors {config.enabled &&
        config.preset === preset.id
          ? 'bg-white/[0.12] text-[#eceef2]'
          : 'bg-white/[0.04] text-[#878c98] hover:bg-white/[0.07] hover:text-[#d0d4dc]'}"
      >
        {preset.label}
      </button>
    {/each}
  </div>

  <div class="mt-4 grid grid-cols-10 gap-1.5 {config.enabled ? '' : 'opacity-45'}">
    {#each BAND_LABELS as label, idx (label)}
      {@const val = config.bands[idx] ?? 0}
      <div class="flex flex-col items-center gap-1.5">
        <span class="text-[10px] tabular-nums text-[#8e939f]">
          {val > 0 ? `+${val.toFixed(0)}` : val.toFixed(0)}
        </span>
        <div class="flex h-24 items-center justify-center">
          <input
            type="range"
            min="-12"
            max="12"
            step="0.5"
            value={val}
            style="--progress: {((val + 12) / 24) * 100}%;"
            oninput={(e) => updateBand(idx, Number((e.currentTarget as HTMLInputElement).value))}
            class="spox-slider w-20 -rotate-90"
            aria-label={`${label} Hz`}
          />
        </div>
        <span class="text-[10px] text-[#6d727e]">{label}</span>
      </div>
    {/each}
  </div>
</div>
