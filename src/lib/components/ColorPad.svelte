<script lang="ts">
  import { t } from "../i18n";
  import { hexToHsv, hsvToHex, isHex } from "../colorMath";

  interface Props {
    value: string;
    /** What the reset button goes back to. */
    fallback: string;
    onChange: (hex: string) => void;
  }

  let { value, fallback, onChange }: Props = $props();

  let padEl = $state<HTMLDivElement | null>(null);
  let hue = $state(0);
  let sat = $state(0);
  let val = $state(0);
  let hexDraft = $state("");
  let draggingPad = false;

  function syncFromProp(hex: string) {
    const [h, s, v] = hexToHsv(hex);
    hue = h;
    sat = s;
    val = v;
    hexDraft = hex.toLowerCase();
  }

  // A grey has no hue of its own, so what was just picked here stays as it is.
  $effect(() => {
    if (!draggingPad && value.toLowerCase() !== hsvToHex(hue, sat, val)) syncFromProp(value);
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
    if (isHex(clean)) {
      syncFromProp(clean);
      onChange(clean.toLowerCase());
    }
  }
</script>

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
    class="h-7 min-w-0 flex-1 rounded-lg bg-page px-2.5 font-mono text-xs text-ink uppercase ring-1 ring-white/[0.08] outline-none focus:ring-white/[0.22]"
    aria-label={t("HEX renk kodu")}
  />
  <button
    type="button"
    onclick={() => {
      onChange(fallback);
      syncFromProp(fallback);
    }}
    class="h-7 shrink-0 rounded-lg bg-white/[0.06] px-2 text-[11px] text-dim transition-colors hover:bg-white/[0.12] hover:text-white"
  >
    {t("Sıfırla")}
  </button>
</div>
