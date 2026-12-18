<script lang="ts">
  import { onMount } from "svelte";
  import { getAudioLevels, setVisualizerActive, type CoverTint } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";

  interface Props {
    enabled?: boolean;
  }

  let { enabled = true }: Props = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);

  const isPlaying = $derived(Boolean(spotifyStore.playback?.isPlaying));
  const isLocalEngine = $derived(
    Boolean(spotifyStore.localEngine?.running) &&
      (!spotifyStore.playback?.device || spotifyStore.playback.device.id === "local-spox")
  );
  const tint = $derived<CoverTint>(appState.coverTint ?? { r: 56, g: 189, b: 212 });
  const isLight = $derived(appState.theme === "light");
  const shouldAnimate = $derived(enabled && !appState.ecoMode);

  // Sync Rust AudioMeter active flag strictly with component lifecycle & playback state.
  $effect(() => {
    const active = shouldAnimate && isPlaying && isLocalEngine;
    void setVisualizerActive(active);
    return () => {
      void setVisualizerActive(false);
    };
  });

  onMount(() => {
    let rafId = 0;
    let disposed = false;

    // Smoothed energy state
    let bass = 0.08;
    let mid = 0.06;
    let treble = 0.04;
    let energy = 0.07;

    let targetBass = 0.08;
    let targetMid = 0.06;
    let targetTreble = 0.04;
    let targetEnergy = 0.07;

    let phase = 0;
    let lastFrameTime = performance.now();
    let lastPollTime = 0;
    let pollInFlight = false;

    const resize = () => {
      const canvas = canvasEl;
      if (!canvas) return;
      const rect = canvas.getBoundingClientRect();
      // Render at 0.5x logical resolution and let GPU smoothly upscale for silky waves & <1% GPU cost.
      const w = Math.max(160, Math.round(rect.width * 0.55));
      const h = Math.max(120, Math.round(rect.height * 0.55));
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w;
        canvas.height = h;
      }
    };

    const ro = new ResizeObserver(resize);
    if (canvasEl) ro.observe(canvasEl);
    resize();

    const draw = (now: number) => {
      if (disposed) return;
      rafId = requestAnimationFrame(draw);

      const canvas = canvasEl;
      if (!canvas) return;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;

      // Throttle to ~30fps when paused or document hidden to save power
      const dt = Math.min(0.08, Math.max(0.008, (now - lastFrameTime) / 1000));
      if (document.hidden || (!shouldAnimate && dt < 0.25)) {
        return;
      }
      lastFrameTime = now;

      const playing = isPlaying;
      const animate = shouldAnimate;

      if (animate && playing && isLocalEngine && !pollInFlight && now - lastPollTime >= 42) {
        lastPollTime = now;
        pollInFlight = true;
        void getAudioLevels()
          .then((lvl) => {
            targetBass = lvl.bass;
            targetMid = lvl.mid;
            targetTreble = lvl.treble;
            targetEnergy = lvl.energy;
          })
          .finally(() => {
            pollInFlight = false;
          });
      } else if (!playing || !animate) {
        targetBass = 0.04;
        targetMid = 0.03;
        targetTreble = 0.02;
        targetEnergy = 0.04;
      } else if (!isLocalEngine) {
        // Gentle organic fallback when playing on a remote Spotify Connect device
        const t = now * 0.0014;
        targetBass = 0.22 + 0.12 * Math.sin(t * 1.7) * Math.sin(t * 0.7);
        targetMid = 0.18 + 0.1 * Math.cos(t * 2.1);
        targetTreble = 0.14 + 0.08 * Math.sin(t * 3.1);
        targetEnergy = 0.2 + 0.1 * Math.sin(t * 1.3);
      }

      // Smooth attack / gentle release
      const smooth = playing ? 0.16 : 0.06;
      bass += (targetBass - bass) * smooth;
      mid += (targetMid - mid) * smooth;
      treble += (targetTreble - treble) * smooth;
      energy += (targetEnergy - energy) * smooth;

      phase += dt * (playing ? 0.85 + energy * 2.1 : 0.18);

      const w = canvas.width;
      const h = canvas.height;
      ctx.clearRect(0, 0, w, h);

      const { r, g, b } = tint;
      // Harmonious secondary (soft cyan-teal shift) and tertiary (deepened complementary) tones
      const r2 = Math.round(r * 0.45 + 56 * 0.55);
      const g2 = Math.round(g * 0.45 + 217 * 0.55);
      const b2 = Math.round(b * 0.45 + 232 * 0.55);

      const r3 = Math.round(Math.min(255, r * 0.7 + 40));
      const g3 = Math.round(Math.min(255, g * 0.55 + 30));
      const b3 = Math.round(Math.min(255, b * 0.85 + 55));

      // 1. Soft breathing ambient aura anchored to bass energy
      const auraAlpha = isLight ? 0.1 + bass * 0.09 : 0.14 + bass * 0.16;
      const cx1 = w * (0.32 + Math.sin(phase * 0.35) * 0.08);
      const cy1 = h * (0.38 + Math.cos(phase * 0.28) * 0.06);
      const rad1 = Math.max(w, h) * (0.55 + bass * 0.18);
      const grad1 = ctx.createRadialGradient(cx1, cy1, 0, cx1, cy1, rad1);
      grad1.addColorStop(0, `rgba(${r}, ${g}, ${b}, ${auraAlpha.toFixed(3)})`);
      grad1.addColorStop(0.55, `rgba(${r3}, ${g3}, ${b3}, ${(auraAlpha * 0.38).toFixed(3)})`);
      grad1.addColorStop(1, "rgba(0,0,0,0)");
      ctx.fillStyle = grad1;
      ctx.fillRect(0, 0, w, h);

      const aura2Alpha = isLight ? 0.07 + mid * 0.07 : 0.09 + mid * 0.13;
      const cx2 = w * (0.72 + Math.cos(phase * 0.3) * 0.08);
      const cy2 = h * (0.64 + Math.sin(phase * 0.24) * 0.07);
      const rad2 = Math.max(w, h) * (0.48 + mid * 0.16);
      const grad2 = ctx.createRadialGradient(cx2, cy2, 0, cx2, cy2, rad2);
      grad2.addColorStop(0, `rgba(${r2}, ${g2}, ${b2}, ${aura2Alpha.toFixed(3)})`);
      grad2.addColorStop(1, "rgba(0,0,0,0)");
      ctx.fillStyle = grad2;
      ctx.fillRect(0, 0, w, h);

      if (!animate) return;

      // 2. Flowing audio-reactive silk ribbons (bass, mid, treble layers)
      const ribbons = [
        {
          yBase: h * 0.72,
          amp: h * (0.045 + bass * 0.13),
          freq: 1.4,
          speed: 1.0,
          offset: 0.0,
          color: `rgba(${r}, ${g}, ${b}, ${(isLight ? 0.14 : 0.16 + bass * 0.14).toFixed(3)})`,
          stroke: `rgba(${r}, ${g}, ${b}, ${(isLight ? 0.24 : 0.28 + bass * 0.22).toFixed(3)})`,
        },
        {
          yBase: h * 0.77,
          amp: h * (0.032 + mid * 0.11),
          freq: 2.1,
          speed: -1.25,
          offset: 1.9,
          color: `rgba(${r2}, ${g2}, ${b2}, ${(isLight ? 0.1 : 0.12 + mid * 0.12).toFixed(3)})`,
          stroke: `rgba(${r2}, ${g2}, ${b2}, ${(isLight ? 0.2 : 0.26 + mid * 0.22).toFixed(3)})`,
        },
        {
          yBase: h * 0.82,
          amp: h * (0.022 + treble * 0.095),
          freq: 3.0,
          speed: 1.65,
          offset: 3.7,
          color: `rgba(${r3}, ${g3}, ${b3}, ${(isLight ? 0.08 : 0.1 + treble * 0.1).toFixed(3)})`,
          stroke: `rgba(255, 255, 255, ${(isLight ? 0.12 : 0.1 + treble * 0.18).toFixed(3)})`,
        },
      ];

      const steps = 36;
      for (const rib of ribbons) {
        ctx.beginPath();
        for (let i = 0; i <= steps; i++) {
          const u = i / steps;
          const x = u * w;
          const env = Math.sin(u * Math.PI); // taper smoothly at left & right edges
          const wave =
            Math.sin(u * Math.PI * 2 * rib.freq + phase * rib.speed + rib.offset) * 0.65 +
            Math.sin(u * Math.PI * 2 * (rib.freq * 1.7) - phase * rib.speed * 0.7 + rib.offset) * 0.35;
          const y = rib.yBase + wave * rib.amp * (0.35 + env * 0.65);
          if (i === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }

        // Soft upper stroke line
        ctx.strokeStyle = rib.stroke;
        ctx.lineWidth = 1.4;
        ctx.stroke();

        // Fill gently down to bottom edge
        ctx.lineTo(w, h);
        ctx.lineTo(0, h);
        ctx.closePath();
        const fillGrad = ctx.createLinearGradient(0, rib.yBase - rib.amp, 0, h);
        fillGrad.addColorStop(0, rib.color);
        fillGrad.addColorStop(1, "rgba(0,0,0,0)");
        ctx.fillStyle = fillGrad;
        ctx.fill();
      }
    };

    rafId = requestAnimationFrame(draw);

    return () => {
      disposed = true;
      cancelAnimationFrame(rafId);
      ro.disconnect();
      void setVisualizerActive(false);
    };
  });
</script>

<div class="pointer-events-none absolute inset-0 overflow-hidden rounded-2xl">
  <canvas
    bind:this={canvasEl}
    class="h-full w-full opacity-95"
    aria-hidden="true"
  ></canvas>
  <!-- Subtle matte scrim to guarantee crisp lyrics contrast -->
  <div
    class="absolute inset-0 {isLight
      ? 'bg-gradient-to-b from-[#fafbfc]/55 via-[#fafbfc]/35 to-[#fafbfc]/70'
      : 'bg-gradient-to-b from-[#15171b]/55 via-[#15171b]/30 to-[#15171b]/75'}"
  ></div>
</div>
