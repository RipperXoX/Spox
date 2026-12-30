<script lang="ts">
  import { look } from "../stores/look.svelte";

  /** A pane of glass for a rounded bar: clear in the middle, and its rim bends what is behind it. */
  let { solid = false }: { solid?: boolean } = $props();

  const RIM = 20;
  const BEND = 46;
  /** Only Chromium can bend a backdrop. Elsewhere the glass is frosted. */
  const bends = "chrome" in window || navigator.userAgent.includes("Chrome/");

  let el = $state<HTMLElement | null>(null);
  let width = $state(0);
  let height = $state(0);
  let map = $state("");

  /// Red says how far each point looks to the side, green how far up or down. 128 is straight ahead.
  function drawMap(w: number, h: number, radius: number): string {
    const canvas = document.createElement("canvas");
    canvas.width = w;
    canvas.height = h;
    const ctx = canvas.getContext("2d");
    if (!ctx) return "";
    const image = ctx.createImageData(w, h);
    const r = Math.min(radius, h / 2, w / 2);
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const px = x + 0.5 - w / 2;
        const py = y + 0.5 - h / 2;
        const qx = Math.abs(px) - (w / 2 - r);
        const qy = Math.abs(py) - (h / 2 - r);
        const corner = qx > 0 && qy > 0;
        const away = corner ? Math.hypot(qx, qy) : Math.max(qx, qy);
        const rim = Math.max(0, 1 - Math.max(0, r - away) / RIM);
        const force = rim * rim * 127;
        const nx = corner ? qx / away : qx > qy ? 1 : 0;
        const ny = corner ? qy / away : qx > qy ? 0 : 1;
        const at = (y * w + x) * 4;
        image.data[at] = 128 - Math.sign(px) * nx * force;
        image.data[at + 1] = 128 - Math.sign(py) * ny * force;
        image.data[at + 2] = 128;
        image.data[at + 3] = 255;
      }
    }
    ctx.putImageData(image, 0, 0);
    return canvas.toDataURL();
  }

  $effect(() => {
    if (!el || !bends || solid || width < 2 || height < 2) return;
    const pane = el;
    void look.views.corners;
    const [w, h] = [Math.round(width), Math.round(height)];
    const id = setTimeout(() => (map = drawMap(w, h, parseFloat(getComputedStyle(pane).borderTopLeftRadius) || 0)), map ? 120 : 0);
    return () => clearTimeout(id);
  });
</script>

<div
  bind:this={el}
  bind:clientWidth={width}
  bind:clientHeight={height}
  class="spox-lens pointer-events-none absolute inset-0 rounded-[inherit] {solid ? 'is-solid' : ''}"
  style:backdrop-filter={map && !solid ? "url(#spox-lens) blur(7px) saturate(1.6)" : undefined}
  aria-hidden="true"
></div>
{#if map && !solid}
  <svg width="0" height="0" class="absolute" aria-hidden="true">
    <filter id="spox-lens" x="0" y="0" {width} {height} filterUnits="userSpaceOnUse" color-interpolation-filters="sRGB">
      <feImage href={map} x="0" y="0" {width} {height} result="map" preserveAspectRatio="none" />
      <feDisplacementMap in="SourceGraphic" in2="map" scale={BEND} xChannelSelector="R" yChannelSelector="G" />
    </filter>
  </svg>
{/if}
