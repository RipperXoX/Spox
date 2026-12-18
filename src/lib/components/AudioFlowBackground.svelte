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

    // Fast smoothed instantaneous levels
    let bass = 0.06;
    let mid = 0.05;
    let treble = 0.04;
    let energy = 0.05;

    let targetBass = 0.06;
    let targetMid = 0.05;
    let targetTreble = 0.04;
    let targetEnergy = 0.05;

    // Slow rolling baseline (~4s) to detect chorus / hype drops vs calm verses
    let avgEnergy = 0.22;
    let avgBass = 0.2;
    let hype = 0; // 0 = calm verse, 1 = full chorus/drop hype
    let beatPulse = 0; // 0..1 sharp kick/drop transient impulse

    const barCount = 24;
    const barHeights = new Float32Array(barCount);

    let phase = 0;
    let lastFrameTime = performance.now();
    let lastPollTime = 0;
    let pollInFlight = false;

    const resize = () => {
      const canvas = canvasEl;
      if (!canvas) return;
      const rect = canvas.getBoundingClientRect();
      // Render at ~0.55x logical resolution and let GPU smoothly upscale for silky fluid motion & low CPU.
      const w = Math.max(180, Math.round(rect.width * 0.55));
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

      const dt = Math.min(0.08, Math.max(0.008, (now - lastFrameTime) / 1000));
      if (document.hidden || (!shouldAnimate && dt < 0.25)) {
        return;
      }
      lastFrameTime = now;

      const playing = isPlaying;
      const animate = shouldAnimate;

      if (animate && playing && isLocalEngine && !pollInFlight && now - lastPollTime >= 36) {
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
        targetBass = 0.03;
        targetMid = 0.02;
        targetTreble = 0.02;
        targetEnergy = 0.03;
      } else if (!isLocalEngine) {
        // Organic dynamic fallback when playing on a remote Spotify Connect device
        const t = now * 0.0016;
        const swell = 0.5 + 0.5 * Math.sin(t * 0.35);
        targetBass = 0.16 + swell * 0.38 + 0.14 * Math.max(0, Math.sin(t * 3.8));
        targetMid = 0.14 + swell * 0.3 + 0.1 * Math.cos(t * 2.3);
        targetTreble = 0.1 + swell * 0.24 + 0.08 * Math.sin(t * 4.5);
        targetEnergy = 0.15 + swell * 0.36;
      }

      // Fast attack, smooth musical release
      const attack = playing ? 0.26 : 0.06;
      const release = playing ? 0.11 : 0.05;
      bass += (targetBass - bass) * (targetBass > bass ? attack : release);
      mid += (targetMid - mid) * (targetMid > mid ? attack : release);
      treble += (targetTreble - treble) * (targetTreble > treble ? attack : release);
      energy += (targetEnergy - energy) * (targetEnergy > energy ? attack : release);

      if (playing && animate) {
        // Update slow rolling song baseline (~4s time constant)
        avgEnergy += (energy - avgEnergy) * Math.min(1, dt * 0.28);
        avgBass += (bass - avgBass) * Math.min(1, dt * 0.32);

        // Hype detection: combines relative surge above verse baseline + absolute loudness
        const relativeSurge = Math.max(0, (energy - avgEnergy * 0.85) * 3.4);
        const absoluteLoudness = Math.max(0, (energy - 0.24) * 2.2);
        const targetHype = Math.min(1, relativeSurge * 0.65 + absoluteLoudness * 0.65);
        hype += (targetHype - hype) * (targetHype > hype ? 0.12 : 0.045);

        // Kick / drop beat transient impulse
        const bassRatio = avgBass > 0.04 ? bass / avgBass : 1;
        if (bassRatio > 1.2 && bass > 0.2) {
          const hit = Math.min(1, (bassRatio - 1.15) * 1.45 + bass * 0.45);
          if (hit > beatPulse) beatPulse = hit;
        }
        beatPulse *= Math.pow(0.06, dt); // punchy decay (~200ms)
      } else {
        hype *= 0.92;
        beatPulse *= 0.85;
      }

      // Wave motion accelerates noticeably during hype chorus/drops
      phase += dt * (playing ? 0.75 + energy * 1.8 + hype * 2.1 : 0.15);

      const w = canvas.width;
      const h = canvas.height;
      ctx.clearRect(0, 0, w, h);

      const { r, g, b } = tint;
      // Harmonious secondary (luminous turquoise-cyan) and tertiary (warm/deep accent)
      const r2 = Math.round(r * 0.4 + 56 * 0.6);
      const g2 = Math.round(g * 0.4 + 217 * 0.6);
      const b2 = Math.round(b * 0.4 + 232 * 0.6);

      const r3 = Math.round(Math.min(255, r * 0.85 + 65));
      const g3 = Math.round(Math.min(255, g * 0.62 + 35));
      const b3 = Math.round(Math.min(255, b * 0.92 + 70));

      // 1. Dynamic full-stage hype aura & beat-synced radial bloom behind the lyrics
      const baseAura = isLight ? 0.09 : 0.12;
      const auraAlpha = baseAura + hype * (isLight ? 0.15 : 0.24) + beatPulse * (isLight ? 0.1 : 0.18);
      const cx1 = w * (0.5 + Math.sin(phase * 0.35) * (0.14 + hype * 0.08));
      const cy1 = h * (0.48 - hype * 0.08 + Math.cos(phase * 0.28) * 0.06);
      const rad1 = Math.max(w, h) * (0.42 + hype * 0.28 + beatPulse * 0.2);
      const grad1 = ctx.createRadialGradient(cx1, cy1, 0, cx1, cy1, rad1);
      grad1.addColorStop(0, `rgba(${r}, ${g}, ${b}, ${Math.min(0.52, auraAlpha).toFixed(3)})`);
      grad1.addColorStop(0.5, `rgba(${r3}, ${g3}, ${b3}, ${(Math.min(0.45, auraAlpha) * 0.42).toFixed(3)})`);
      grad1.addColorStop(1, "rgba(0,0,0,0)");
      ctx.fillStyle = grad1;
      ctx.fillRect(0, 0, w, h);

      // Secondary counter-drifting harmonic bloom that intensifies on chorus
      const aura2Alpha = (isLight ? 0.06 : 0.08) + hype * 0.2 + mid * 0.14;
      const cx2 = w * (0.28 + Math.cos(phase * 0.32) * 0.18);
      const cy2 = h * (0.68 - hype * 0.18 + Math.sin(phase * 0.26) * 0.08);
      const rad2 = Math.max(w, h) * (0.36 + mid * 0.2 + hype * 0.22);
      const grad2 = ctx.createRadialGradient(cx2, cy2, 0, cx2, cy2, rad2);
      grad2.addColorStop(0, `rgba(${r2}, ${g2}, ${b2}, ${Math.min(0.42, aura2Alpha).toFixed(3)})`);
      grad2.addColorStop(1, "rgba(0,0,0,0)");
      ctx.fillStyle = grad2;
      ctx.fillRect(0, 0, w, h);

      if (!animate) return;

      // 2. Soft cinematic vertical light pillars rising from bottom on hype & beats
      const colW = w / barCount;
      for (let i = 0; i < barCount; i++) {
        const u = i / (barCount - 1);
        const centerWeight = 0.45 + 0.55 * Math.sin(u * Math.PI);
        // Map low -> mid -> treble across the stage symmetrically
        const distFromCenter = Math.abs(u - 0.5) * 2;
        const bandVal =
          distFromCenter < 0.35
            ? bass * 0.85 + beatPulse * 0.5
            : distFromCenter < 0.7
              ? mid * 0.9 + hype * 0.35
              : treble * 0.95 + hype * 0.25;
        const waveMod = 0.72 + 0.28 * Math.sin(phase * 2.2 + i * 0.7);
        const targetBar = Math.min(1, bandVal * centerWeight * waveMod * (0.45 + hype * 0.9));
        barHeights[i] += (targetBar - barHeights[i]) * (targetBar > barHeights[i] ? 0.3 : 0.12);

        const bh = h * (0.06 + barHeights[i] * (0.28 + hype * 0.34));
        const bx = i * colW;
        const colAlpha = (isLight ? 0.08 : 0.08) + barHeights[i] * (0.14 + hype * 0.16);
        const barGrad = ctx.createLinearGradient(0, h - bh, 0, h);
        barGrad.addColorStop(0, "rgba(0,0,0,0)");
        barGrad.addColorStop(
          0.45,
          `rgba(${i % 2 === 0 ? r : r2}, ${i % 2 === 0 ? g : g2}, ${i % 2 === 0 ? b : b2}, ${(colAlpha * 0.65).toFixed(3)})`
        );
        barGrad.addColorStop(
          1,
          `rgba(${i % 2 === 0 ? r : r2}, ${i % 2 === 0 ? g : g2}, ${i % 2 === 0 ? b : b2}, ${colAlpha.toFixed(3)})`
        );
        ctx.fillStyle = barGrad;
        ctx.fillRect(bx + colW * 0.18, h - bh, colW * 0.64, bh);
      }

      // 3. Flowing audio-reactive silk ribbons that surge upward on chorus / drops
      const lift = hype * h * 0.17 + beatPulse * h * 0.05;
      const ribbons = [
        {
          yBase: h * 0.7 - lift,
          amp: h * (0.04 + bass * 0.16 + hype * 0.12 + beatPulse * 0.09),
          freq: 1.35,
          speed: 1.15,
          offset: 0.0,
          color: `rgba(${r}, ${g}, ${b}, ${(isLight ? 0.16 : 0.2 + hype * 0.18 + beatPulse * 0.12).toFixed(3)})`,
          stroke: `rgba(${r}, ${g}, ${b}, ${(isLight ? 0.32 : 0.36 + hype * 0.3 + beatPulse * 0.25).toFixed(3)})`,
        },
        {
          yBase: h * 0.76 - lift * 0.85,
          amp: h * (0.03 + mid * 0.14 + hype * 0.1 + beatPulse * 0.06),
          freq: 2.05,
          speed: -1.45,
          offset: 1.9,
          color: `rgba(${r2}, ${g2}, ${b2}, ${(isLight ? 0.13 : 0.16 + hype * 0.16 + mid * 0.12).toFixed(3)})`,
          stroke: `rgba(${r2}, ${g2}, ${b2}, ${(isLight ? 0.26 : 0.34 + hype * 0.3 + beatPulse * 0.2).toFixed(3)})`,
        },
        {
          yBase: h * 0.82 - lift * 0.65,
          amp: h * (0.022 + treble * 0.12 + hype * 0.08),
          freq: 2.9,
          speed: 1.9,
          offset: 3.7,
          color: `rgba(${r3}, ${g3}, ${b3}, ${(isLight ? 0.1 : 0.13 + hype * 0.14 + treble * 0.1).toFixed(3)})`,
          stroke: `rgba(255, 255, 255, ${(isLight ? 0.18 : 0.16 + hype * 0.24 + beatPulse * 0.24).toFixed(3)})`,
        },
      ];

      const steps = 40;
      for (const rib of ribbons) {
        ctx.beginPath();
        for (let i = 0; i <= steps; i++) {
          const u = i / steps;
          const x = u * w;
          const env = Math.sin(u * Math.PI);
          const wave =
            Math.sin(u * Math.PI * 2 * rib.freq + phase * rib.speed + rib.offset) * 0.62 +
            Math.sin(u * Math.PI * 2 * (rib.freq * 1.75) - phase * rib.speed * 0.75 + rib.offset) * 0.38;
          const y = rib.yBase + wave * rib.amp * (0.3 + env * 0.7);
          if (i === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }

        ctx.strokeStyle = rib.stroke;
        ctx.lineWidth = 1.6 + hype * 1.0 + beatPulse * 0.8;
        ctx.stroke();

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
    class="h-full w-full opacity-100"
    aria-hidden="true"
  ></canvas>
  <!-- Subtle matte scrim to guarantee crisp lyrics contrast even during peak chorus hype -->
  <div
    class="absolute inset-0 {isLight
      ? 'bg-gradient-to-b from-[#fafbfc]/50 via-[#fafbfc]/25 to-[#fafbfc]/58'
      : 'bg-gradient-to-b from-[#15171b]/50 via-[#15171b]/20 to-[#15171b]/55'}"
  ></div>
</div>
