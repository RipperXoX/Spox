<script module lang="ts">
  import { setVisualizerActive } from "../ipc/commands";

  /// The engine measures the sound only while someone looks at it.
  let watching = 0;
  function watchSound(on: boolean) {
    watching += on ? 1 : -1;
    if (watching === (on ? 1 : 0)) void setVisualizerActive(on);
  }
</script>

<script lang="ts">
  import { getAudioLevels, type AudioLevels } from "../ipc/commands";
  import { MusicMood } from "../musicMood";
  import { sight } from "../sight.svelte";
  import type { Rgb } from "../softLight";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";

  /** Soft waves for a song without lyrics. Fills its parent, which has to be `relative`. */
  let { onDark = false }: { onDark?: boolean } = $props();

  const FRAME_MS = 1000 / 30;
  const LISTEN_MS = 90;
  const POINTS = 56;
  const THREADS = 12;
  const RIBBONS = [
    { at: 0.47, wave: 1.15, pace: 1, turn: -24, seed: 0 },
    { at: 0.52, wave: 0.85, pace: -0.7, turn: 0, seed: 2.1 },
    { at: 0.56, wave: 1.5, pace: 0.55, turn: 28, seed: 4.4 },
  ];

  let canvas = $state<HTMLCanvasElement | null>(null);
  const playing = $derived(Boolean(spotifyStore.playback?.isPlaying) && !sight.hidden);
  const uri = $derived(spotifyStore.playback?.track?.uri);
  const dark = $derived(onDark || !appState.isLight);
  const colors = $derived.by(() => {
    const tint = appState.coverTint;
    const color: Rgb = tint ? [tint.r, tint.g, tint.b] : appState.accentRgb;
    const [hue, saturation] = hueOf(color);
    return RIBBONS.map(({ turn }) => `hsl(${hue + turn} ${Math.min(75, saturation)}% ${dark ? 72 : 42}%)`);
  });

  function hueOf([r, g, b]: Rgb): [number, number] {
    const [most, least] = [Math.max(r, g, b), Math.min(r, g, b)];
    const spread = most - least;
    if (spread === 0) return [0, 0];
    const hue =
      most === r ? ((g - b) / spread) % 6 : most === g ? (b - r) / spread + 2 : (r - g) / spread + 4;
    const light = (most + least) / 510;
    return [hue * 60, (spread / 255 / (1 - Math.abs(2 * light - 1))) * 100];
  }

  const mood = new MusicMood();
  let levels: AudioLevels = { bass: 0, mid: 0, treble: 0, energy: 0 };
  let now = { hype: 0.3, pulse: 0 };
  /// Goes to 0 when the song is paused, and the waves come to rest.
  let alive = 0;
  let clock = Math.random() * 100;
  let frame = 0;
  let last = 0;
  let listenedAt = 0;
  let asking = false;

  function listen(at: number) {
    if (asking || at - listenedAt < LISTEN_MS) return;
    listenedAt = at;
    asking = true;
    void getAudioLevels().then((heard) => {
      levels = heard;
      asking = false;
    });
  }

  function draw(width: number, height: number) {
    const paint = canvas?.getContext("2d");
    if (!canvas || !paint) return;
    const scale = Math.min(devicePixelRatio || 1, 1.5);
    const [w, h] = [Math.round(width * scale), Math.round(height * scale)];
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
    paint.setTransform(scale, 0, 0, scale, 0, 0);
    paint.clearRect(0, 0, width, height);
    paint.lineWidth = 1.1;

    const { hype, pulse } = now;
    const swing = height * (0.05 + 0.15 * hype + 0.05 * pulse) * (0.45 + 0.55 * alive);
    const strength = (0.13 + 0.15 * hype + 0.1 * pulse) * (0.55 + 0.45 * alive);
    RIBBONS.forEach((ribbon, r) => {
      const t = clock * ribbon.pace + ribbon.seed;
      paint.strokeStyle = colors[r];
      for (let thread = 0; thread < THREADS; thread++) {
        const across = thread / (THREADS - 1);
        // The threads in the middle of a ribbon are the clearest.
        paint.globalAlpha = strength * (0.25 + 0.75 * Math.sin(Math.PI * across));
        paint.beginPath();
        for (let i = 0; i <= POINTS; i++) {
          const x = i / POINTS;
          const angle = x * Math.PI * 2 * ribbon.wave;
          const y =
            Math.sin(angle + t + across * 0.9) * 0.62 +
            Math.sin(angle * 1.9 - t * 0.8 + across * 1.7) * 0.28 +
            Math.sin(angle * 0.5 + t * 0.5) * across * 0.5;
          // Calmer at the sides.
          const room = 0.35 + 0.65 * Math.sin(Math.PI * x);
          paint[i === 0 ? "moveTo" : "lineTo"](x * width, height * ribbon.at + y * swing * room);
        }
        paint.stroke();
      }
    });
    paint.globalAlpha = 1;
  }

  function step(at: number) {
    frame = requestAnimationFrame(step);
    const ms = Math.min(120, at - last);
    if (ms < FRAME_MS - 3) return;
    last = at;
    const width = canvas?.clientWidth ?? 0;
    const height = canvas?.clientHeight ?? 0;
    if (width === 0 || height === 0) return;
    if (playing) listen(at);
    now = mood.hear(playing ? levels : { bass: 0, mid: 0, treble: 0, energy: 0 }, ms);
    alive += ((playing ? 1 : 0) - alive) * (1 - Math.exp(-ms / 700));
    clock += (ms / 1000) * (0.16 + 0.95 * now.hype + 0.25 * now.pulse) * alive;
    draw(width, height);
    if (!playing && alive < 0.01) {
      cancelAnimationFrame(frame);
      frame = 0;
    }
  }

  $effect(() => {
    void uri;
    mood.newSong();
  });

  $effect(() => {
    watchSound(true);
    return () => watchSound(false);
  });

  // Starts again after a pause, and draws once more for another colour or size.
  let size = $state(0);
  $effect(() => {
    void [playing, colors, size];
    if (!canvas || frame) return;
    last = performance.now() - FRAME_MS;
    frame = requestAnimationFrame(step);
  });
  $effect(() => () => {
    cancelAnimationFrame(frame);
    frame = 0;
  });
</script>

<div class="spox-song-waves" bind:clientWidth={size} aria-hidden="true">
  <canvas bind:this={canvas} class="absolute inset-0 h-full w-full"></canvas>
</div>
