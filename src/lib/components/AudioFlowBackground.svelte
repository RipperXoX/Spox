<script lang="ts">
  import { onMount } from "svelte";
  import {
    cachedCoverUrl,
    getAudioLevels,
    setVisualizerActive,
    type CoverTint,
  } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";

  interface Props {
    enabled?: boolean;
    stageEl?: HTMLElement | null;
  }

  let { enabled = true, stageEl = null }: Props = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let coverBgEl = $state<HTMLImageElement | null>(null);

  const isPlaying = $derived(Boolean(spotifyStore.playback?.isPlaying));
  const isLocalEngine = $derived(
    Boolean(spotifyStore.localEngine?.running) &&
      (!spotifyStore.playback?.device || spotifyStore.playback.device.id === "local-spox")
  );
  const coverUrl = $derived(spotifyStore.playback?.track?.albumImageUrl ?? null);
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

    let bass = 0.05;
    let mid = 0.05;
    let treble = 0.04;
    let energy = 0.05;

    let targetBass = 0.05;
    let targetMid = 0.05;
    let targetTreble = 0.04;
    let targetEnergy = 0.05;

    // Rolling song baseline for real drop / chorus / hype detection
    let avgEnergy = 0.2;
    let avgBass = 0.18;
    let hype = 0;
    let beatPulse = 0;

    // Expanding shockwave rings triggered on strong bass drops
    const rings: { r: number; alpha: number; speed: number; width: number }[] = [];

    // Floating atmospheric light sparks that rise faster on hype
    const particles = Array.from({ length: 34 }, (_, i) => ({
      x: (i * 0.6180339) % 1,
      y: (i * 0.37123) % 1,
      size: 1.2 + (i % 4) * 0.85,
      speed: 0.025 + (i % 5) * 0.012,
      drift: (i % 2 === 0 ? 1 : -1) * (0.01 + (i % 3) * 0.008),
      phase: i * 1.13,
    }));

    // 48 symmetric spectrum points for the living center audio horizon
    const specCount = 48;
    const specVals = new Float32Array(specCount);

    let phase = 0;
    let lastFrameTime = performance.now();
    let lastPollTime = 0;
    let lastRingTime = 0;
    let pollInFlight = false;

    const resize = () => {
      const canvas = canvasEl;
      if (!canvas) return;
      const rect = canvas.getBoundingClientRect();
      const w = Math.max(240, Math.round(rect.width * 0.65));
      const h = Math.max(160, Math.round(rect.height * 0.65));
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

      const dt = Math.min(0.06, Math.max(0.008, (now - lastFrameTime) / 1000));
      if (document.hidden || (!shouldAnimate && dt < 0.25)) {
        return;
      }
      lastFrameTime = now;

      const playing = isPlaying;
      const animate = shouldAnimate;

      if (animate && playing && isLocalEngine && !pollInFlight && now - lastPollTime >= 32) {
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
        targetBass = 0.02;
        targetMid = 0.02;
        targetTreble = 0.02;
        targetEnergy = 0.02;
      } else if (!isLocalEngine) {
        const t = now * 0.0018;
        const swell = 0.5 + 0.5 * Math.sin(t * 0.4);
        targetBass = 0.16 + swell * 0.42 + 0.18 * Math.max(0, Math.sin(t * 4.2));
        targetMid = 0.14 + swell * 0.34 + 0.12 * Math.cos(t * 2.7);
        targetTreble = 0.1 + swell * 0.26 + 0.1 * Math.sin(t * 5.1);
        targetEnergy = 0.16 + swell * 0.4;
      }

      // Snappy attack, musical decay
      bass += (targetBass - bass) * (targetBass > bass ? 0.34 : 0.13);
      mid += (targetMid - mid) * (targetMid > mid ? 0.28 : 0.12);
      treble += (targetTreble - treble) * (targetTreble > treble ? 0.32 : 0.14);
      energy += (targetEnergy - energy) * (targetEnergy > energy ? 0.26 : 0.1);

      if (playing && animate) {
        avgEnergy += (energy - avgEnergy) * Math.min(1, dt * 0.3);
        avgBass += (bass - avgBass) * Math.min(1, dt * 0.35);

        const surge = Math.max(0, (energy - avgEnergy * 0.82) * 3.8);
        const loud = Math.max(0, (energy - 0.22) * 2.4);
        const targetHype = Math.min(1, surge * 0.65 + loud * 0.65);
        hype += (targetHype - hype) * (targetHype > hype ? 0.16 : 0.05);

        const bassRatio = avgBass > 0.03 ? bass / avgBass : 1;
        if (bassRatio > 1.18 && bass > 0.18) {
          const hit = Math.min(1, (bassRatio - 1.12) * 1.7 + bass * 0.5);
          if (hit > beatPulse) beatPulse = hit;
          if (hit > 0.38 && now - lastRingTime > 260) {
            lastRingTime = now;
            rings.push({
              r: 0.08,
              alpha: 0.26 + hit * 0.24,
              speed: 0.45 + hype * 0.45,
              width: 1.5 + hit * 2.5,
            });
            if (rings.length > 5) rings.shift();
          }
        }
        beatPulse *= Math.pow(0.035, dt);
      } else {
        hype *= 0.9;
        beatPulse *= 0.84;
      }

      // Push live audio state to parent stage CSS vars (zero Svelte re-renders!) so active lyrics pulse with the beat!
      if (stageEl) {
        stageEl.style.setProperty("--beat", beatPulse.toFixed(3));
        stageEl.style.setProperty("--hype", hype.toFixed(3));
      }

      // Animate blurred album-art fluid backdrop scale & brightness with the kick & hype!
      if (coverBgEl) {
        const bgScale = 1.18 + hype * 0.08 + beatPulse * 0.06;
        const bgOpacity = isLight
          ? 0.22 + hype * 0.14 + beatPulse * 0.08
          : 0.32 + hype * 0.22 + beatPulse * 0.14;
        coverBgEl.style.transform = `scale(${bgScale.toFixed(3)}) rotate(${(Math.sin(phase * 0.08) * 3).toFixed(2)}deg)`;
        coverBgEl.style.opacity = bgOpacity.toFixed(3);
      }

      phase += dt * (playing ? 0.9 + energy * 2.2 + hype * 2.6 : 0.14);

      const w = canvas.width;
      const h = canvas.height;
      ctx.clearRect(0, 0, w, h);

      const { r, g, b } = tint;
      // Vibrant harmonic turquoise-cyan + warm electric highlight
      const r2 = Math.round(r * 0.35 + 56 * 0.65);
      const g2 = Math.round(g * 0.35 + 217 * 0.65);
      const b2 = Math.round(b * 0.35 + 232 * 0.65);

      const r3 = Math.round(Math.min(255, r * 0.95 + 75));
      const g3 = Math.round(Math.min(255, g * 0.72 + 55));
      const b3 = Math.round(Math.min(255, b * 0.95 + 80));

      // 1. Concert-stage twin spotlights / liquid color orbs orbiting behind the lyrics
      const orb1X = w * (0.28 + Math.sin(phase * 0.42) * 0.22);
      const orb1Y = h * (0.38 + Math.cos(phase * 0.33) * 0.18);
      const orb1R = Math.max(w, h) * (0.38 + hype * 0.24 + beatPulse * 0.18);
      const orb1Alpha = (isLight ? 0.14 : 0.18) + hype * 0.26 + beatPulse * 0.22;
      const g1 = ctx.createRadialGradient(orb1X, orb1Y, 0, orb1X, orb1Y, orb1R);
      g1.addColorStop(0, `rgba(${r}, ${g}, ${b}, ${Math.min(0.65, orb1Alpha).toFixed(3)})`);
      g1.addColorStop(0.55, `rgba(${r3}, ${g3}, ${b3}, ${(Math.min(0.5, orb1Alpha) * 0.35).toFixed(3)})`);
      g1.addColorStop(1, "rgba(0,0,0,0)");
      ctx.fillStyle = g1;
      ctx.fillRect(0, 0, w, h);

      const orb2X = w * (0.74 + Math.cos(phase * 0.37) * 0.2);
      const orb2Y = h * (0.6 + Math.sin(phase * 0.45) * 0.2);
      const orb2R = Math.max(w, h) * (0.35 + mid * 0.22 + hype * 0.2);
      const orb2Alpha = (isLight ? 0.1 : 0.14) + hype * 0.24 + mid * 0.18;
      const g2Grad = ctx.createRadialGradient(orb2X, orb2Y, 0, orb2X, orb2Y, orb2R);
      g2Grad.addColorStop(0, `rgba(${r2}, ${g2}, ${b2}, ${Math.min(0.58, orb2Alpha).toFixed(3)})`);
      g2Grad.addColorStop(1, "rgba(0,0,0,0)");
      ctx.fillStyle = g2Grad;
      ctx.fillRect(0, 0, w, h);

      if (!animate) return;

      // 2. Beat-drop expanding shockwave rings emanating from behind the active lyric line
      const centerX = w * 0.5;
      const centerY = h * 0.52;
      const maxDim = Math.hypot(w, h) * 0.55;
      for (let i = rings.length - 1; i >= 0; i--) {
        const ring = rings[i];
        ring.r += ring.speed * dt;
        ring.alpha *= Math.pow(0.18, dt);
        if (ring.alpha < 0.015 || ring.r > 1.15) {
          rings.splice(i, 1);
          continue;
        }
        ctx.beginPath();
        ctx.ellipse(
          centerX,
          centerY,
          ring.r * maxDim,
          ring.r * maxDim * 0.56,
          0,
          0,
          Math.PI * 2
        );
        ctx.strokeStyle = `rgba(${r2}, ${g2}, ${b2}, ${ring.alpha.toFixed(3)})`;
        ctx.lineWidth = ring.width;
        ctx.stroke();
      }

      // 3. Full-width mirrored audio-reactive soundwave horizon across the center stage
      const midY = h * 0.52;
      const half = specCount / 2;
      for (let i = 0; i < specCount; i++) {
        const dist = Math.abs(i - half) / half; // 0 at center, 1 at edges
        const band =
          dist < 0.35
            ? bass * 1.1 + beatPulse * 0.65
            : dist < 0.7
              ? mid * 1.05 + hype * 0.45
              : treble * 1.15 + hype * 0.35;
        const harmonic =
          0.55 +
          0.3 * Math.sin(phase * 3.6 + i * 0.55) +
          0.15 * Math.cos(phase * 5.8 - i * 0.9);
        const envelope = Math.sin((i / (specCount - 1)) * Math.PI);
        const target = Math.min(1, band * harmonic * (0.25 + envelope * 0.75) * (0.55 + hype * 0.85));
        specVals[i] += (target - specVals[i]) * (target > specVals[i] ? 0.38 : 0.14);
      }

      // Draw glowing upper & lower mirrored soundwave silhouette
      const maxWaveH = h * (0.14 + hype * 0.22 + beatPulse * 0.12);
      ctx.beginPath();
      for (let i = 0; i < specCount; i++) {
        const x = (i / (specCount - 1)) * w;
        const y = midY - specVals[i] * maxWaveH;
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      for (let i = specCount - 1; i >= 0; i--) {
        const x = (i / (specCount - 1)) * w;
        const y = midY + specVals[i] * maxWaveH * 0.75;
        ctx.lineTo(x, y);
      }
      ctx.closePath();

      const waveGrad = ctx.createLinearGradient(0, midY - maxWaveH, 0, midY + maxWaveH);
      const waveAlpha = (isLight ? 0.12 : 0.14) + hype * 0.2 + beatPulse * 0.16;
      waveGrad.addColorStop(0, `rgba(${r2}, ${g2}, ${b2}, 0)`);
      waveGrad.addColorStop(0.5, `rgba(${r2}, ${g2}, ${b2}, ${waveAlpha.toFixed(3)})`);
      waveGrad.addColorStop(1, `rgba(${r}, ${g}, ${b}, 0)`);
      ctx.fillStyle = waveGrad;
      ctx.fill();

      // Crisp luminous center spine line that reacts to every vocal/kick
      ctx.beginPath();
      for (let i = 0; i < specCount; i++) {
        const x = (i / (specCount - 1)) * w;
        const y = midY - specVals[i] * maxWaveH * 0.85;
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = `rgba(${r2}, ${g2}, ${b2}, ${(0.22 + hype * 0.35 + beatPulse * 0.35).toFixed(3)})`;
      ctx.lineWidth = 1.6 + beatPulse * 1.4;
      ctx.stroke();

      // 4. Floating energetic embers / light sparks rising faster on chorus hype
      const sparkSpeedBoost = 1 + hype * 3.2 + beatPulse * 2.5;
      for (const p of particles) {
        p.y -= p.speed * sparkSpeedBoost * dt;
        p.x += Math.sin(phase * 0.9 + p.phase) * p.drift * dt;
        if (p.y < -0.05) {
          p.y = 1.05;
          p.x = (p.x + 0.37) % 1;
        }
        const px = ((p.x % 1) + 1) % 1 * w;
        const py = p.y * h;
        const pAlpha = (0.1 + hype * 0.38 + beatPulse * 0.28) * Math.sin(Math.max(0, Math.min(1, p.y)) * Math.PI);
        if (pAlpha <= 0.01) continue;
        ctx.beginPath();
        ctx.arc(px, py, p.size * (0.9 + beatPulse * 0.65), 0, Math.PI * 2);
        ctx.fillStyle = `rgba(${r2}, ${g2}, ${b2}, ${pAlpha.toFixed(3)})`;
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
  <!-- Living, beat-pulsing blurred album-art fluid backdrop -->
  {#if coverUrl}
    <img
      bind:this={coverBgEl}
      src={cachedCoverUrl(coverUrl)}
      alt=""
      aria-hidden="true"
      class="absolute inset-0 h-full w-full scale-125 object-cover blur-[56px] saturate-150 transition-opacity duration-500 will-change-transform"
      style="opacity: {isLight ? 0.24 : 0.34};"
    />
  {/if}

  <!-- Real-time audio-reactive spotlight orbs, beat shockwaves, mirrored soundwave & embers -->
  <canvas
    bind:this={canvasEl}
    class="relative h-full w-full"
    aria-hidden="true"
  ></canvas>

  <!-- Soft vignette scrim to keep lyrics razor-sharp even at maximum chorus hype -->
  <div
    class="absolute inset-0 {isLight
      ? 'bg-gradient-to-b from-[#fafbfc]/58 via-[#fafbfc]/32 to-[#fafbfc]/65'
      : 'bg-gradient-to-b from-[#121418]/62 via-[#121418]/28 to-[#121418]/68'}"
  ></div>
</div>
