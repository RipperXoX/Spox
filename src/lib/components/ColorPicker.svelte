<script lang="ts">
  import { t } from "../i18n";
  import { onMount } from "svelte";
  import { ACCENT_PRESETS } from "../stores/app.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    value: string;
    onChange: (hex: string) => void;
  }

  let { value, onChange }: Props = $props();

  let open = $state(false);
  let containerEl = $state<HTMLDivElement | null>(null);
  let padEl = $state<HTMLDivElement | null>(null);
  let hue = $state(186);
  let sat = $state(78);
  let val = $state(91);
  let hexDraft = $state("#38d9e8");
  let draggingPad = false;

  function hexToHsv(hex: string): [number, number, number] {
    const clean = hex.replace("#", "").trim();
    if (!/^[0-9a-f]{6}$/i.test(clean)) return [186, 78, 91];
    const r = parseInt(clean.slice(0, 2), 16) / 255;
    const g = parseInt(clean.slice(2, 4), 16) / 255;
    const b = parseInt(clean.slice(4, 6), 16) / 255;
    const max = Math.max(r, g, b);
    const min = Math.min(r, g, b);
    const d = max - min;
    let h = 0;
    if (d !== 0) {
      if (max === r) h = ((g - b) / d + (g < b ? 6 : 0)) * 60;
      else if (max === g) h = ((b - r) / d + 2) * 60;
      else h = ((r - g) / d + 4) * 60;
    }
    const s = max === 0 ? 0 : (d / max) * 100;
    const v = max * 100;
    return [Math.round(h), Math.round(s), Math.round(v)];
  }

  function hsvToHex(h: number, s: number, v: number): string {
    const sn = Math.max(0, Math.min(100, s)) / 100;
    const vn = Math.max(0, Math.min(100, v)) / 100;
    const c = vn * sn;
    const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
    const m = vn - c;
    let r = 0,
      g = 0,
      b = 0;
    if (h < 60) [r, g, b] = [c, x, 0];
    else if (h < 120) [r, g, b] = [x, c, 0];
    else if (h < 180) [r, g, b] = [0, c, x];
    else if (h < 240) [r, g, b] = [0, x, c];
    else if (h < 300) [r, g, b] = [x, 0, c];
    else [r, g, b] = [c, 0, x];
    const toHex = (n: number) =>
      Math.round((n + m) * 255)
        .toString(16)
        .padStart(2, "0");
    return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
  }

  function syncFromProp(hex: string) {
    const [h, s, v] = hexToHsv(hex);
    hue = h;
    sat = s;
    val = v;
    hexDraft = hex.toLowerCase();
  }

  $effect(() => {
    if (!draggingPad) {
      syncFromProp(value);
    }
  });

  function emitCurrent() {
    const next = hsvToHex(hue, sat, val);
    hexDraft = next;
    onChange(next);
  }

  function updatePadFromPointer(clientX: number, clientY: number) {
    if (!padEl) return;
    const rect = padEl.getBoundingClientRect();
    const x = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    const y = Math.max(0, Math.min(1, (clientY - rect.top) / rect.height));
    sat = Math.round(x * 100);
    val = Math.round((1 - y) * 100);
    emitCurrent();
  }

  function onPadPointerDown(e: PointerEvent) {
    e.preventDefault();
    draggingPad = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    updatePadFromPointer(e.clientX, e.clientY);
  }

  function onPadPointerMove(e: PointerEvent) {
    if (!draggingPad) return;
    updatePadFromPointer(e.clientX, e.clientY);
  }

  function onPadPointerUp() {
    draggingPad = false;
  }

  function handleHexInput(raw: string) {
    hexDraft = raw;
    const clean = raw.startsWith("#") ? raw : `#${raw}`;
    if (/^#[0-9a-f]{6}$/i.test(clean)) {
      syncFromProp(clean);
      onChange(clean.toLowerCase());
    }
  }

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
        ? 'ring-2 ring-white ring-offset-2 ring-offset-[#15161a]'
        : 'ring-1 ring-white/15'}"
      style="background-color: {preset.hex};"
      title={preset.label}
      aria-label={preset.label}
    ></button>
  {/each}

  <button
    type="button"
    onclick={() => (open = !open)}
    class="ml-1 inline-flex items-center gap-2 rounded-xl px-2.5 py-1.5 text-[11.5px] font-medium transition-colors {open || isCustomActive
      ? 'bg-white/[0.11] text-[#eceef2] ring-1 ring-white/[0.2]'
      : 'bg-white/[0.05] text-[#c5c9d2] ring-1 ring-white/[0.08] hover:bg-white/[0.1]'}"
  >
    <span
      class="h-3.5 w-3.5 rounded-full ring-1 ring-white/25"
      style="background-color: {value};"
    ></span>
    <span>{t("Özel")}</span>
  </button>

  {#if open}
    <div
      class="spox-pop-enter absolute right-0 top-[calc(100%+10px)] z-50 w-64 rounded-2xl bg-[#1a1c22] p-3.5 shadow-[0_20px_56px_rgba(0,0,0,0.72)] ring-1 ring-white/[0.1]"
    >
      <div class="mb-2.5 flex items-center justify-between">
        <span class="text-[11.5px] font-medium text-[#eceef2]">{t("Özel Vurgu Rengi")}</span>
        <button
          type="button"
          onclick={() => (open = false)}
          class="flex h-5 w-5 items-center justify-center rounded-md text-[#7c818d] hover:bg-white/[0.08] hover:text-white"
          aria-label={t("Kapat")}
        >
          <Icon name="close" size={11} />
        </button>
      </div>

      <!-- 2D Saturation / Brightness Pad -->
      <div
        bind:this={padEl}
        role="slider"
        tabindex="0"
        aria-label={t("Renk doygunluğu ve parlaklığı")}
        aria-valuenow={sat}
        onpointerdown={onPadPointerDown}
        onpointermove={onPadPointerMove}
        onpointerup={onPadPointerUp}
        onpointercancel={onPadPointerUp}
        class="relative mb-3 h-36 w-full cursor-crosshair overflow-hidden rounded-xl ring-1 ring-white/[0.1]"
        style="background: linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, hsl({hue}, 100%, 50%));"
      >
        <div
          class="pointer-events-none absolute h-3.5 w-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow-[0_0_6px_rgba(0,0,0,0.85)]"
          style="left: {sat}%; top: {100 - val}%; background-color: {value};"
        ></div>
      </div>

      <!-- Hue Rainbow Slider -->
      <div class="mb-3">
        <input
          type="range"
          min="0"
          max="359"
          value={hue}
          oninput={(e) => {
            hue = Number((e.currentTarget as HTMLInputElement).value);
            emitCurrent();
          }}
          class="h-2.5 w-full cursor-pointer appearance-none rounded-full outline-none"
          style="background: linear-gradient(to right, #ff3b30, #ffcc00, #34c759, #38d9e8, #007aff, #af52de, #ff2d55, #ff3b30);"
          aria-label={t("Renk tonu")}
        />
      </div>

      <!-- Hex Input + Reset -->
      <div class="flex items-center gap-2">
        <span
          class="h-7 w-7 shrink-0 rounded-lg ring-1 ring-white/[0.15]"
          style="background-color: {value};"
        ></span>
        <input
          type="text"
          value={hexDraft}
          oninput={(e) => handleHexInput((e.currentTarget as HTMLInputElement).value)}
          maxlength="7"
          spellcheck="false"
          class="h-7 min-w-0 flex-1 rounded-lg bg-[#111214] px-2.5 font-mono text-xs text-[#eceef2] uppercase ring-1 ring-white/[0.08] outline-none focus:ring-white/[0.22]"
          aria-label={t("HEX renk kodu")}
        />
        <button
          type="button"
          onclick={() => {
            onChange("#38d9e8");
            syncFromProp("#38d9e8");
          }}
          class="h-7 shrink-0 rounded-lg bg-white/[0.06] px-2 text-[11px] text-[#c5c9d2] transition-colors hover:bg-white/[0.12] hover:text-white"
          title={t("Varsayılan turkuaza dön")}
        >
          {t("Sıfırla")}
        </button>
      </div>
    </div>
  {/if}
</div>
