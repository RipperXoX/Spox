<script lang="ts">
  import { untrack } from "svelte";
  import { songTime } from "../format";
  import { t } from "../i18n";
  import { cachedCoverUrl } from "../ipc/commands";
  import { withKeys } from "../shortcuts";
  import { appState } from "../stores/app.svelte";
  import { sight } from "../sight.svelte";
  import { look } from "../stores/look.svelte";
  import { sleepTimer } from "../stores/sleepTimer.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import { WaterSway } from "../waterSway.svelte";
  import GlassLens from "./GlassLens.svelte";
  import Icon from "./Icon.svelte";
  import PartMenu from "./PartMenu.svelte";

  /** The player at a side of the window: a tall pane of glass that fills with water as the song goes on. */
  interface Props {
    menu: "song" | "sleep" | "devices" | null;
    /** The user holds the water. */
    seeking: boolean;
    onFullscreen: () => void;
    onMini: () => void;
  }

  let { menu = $bindable(), seeking = $bindable(), onFullscreen, onMini }: Props = $props();

  const KEY_STEP_MS = 5000;

  const sway = new WaterSway();
  sway.follow();
  // It has just been put here, or shows what the setting does.
  $effect(() => {
    if (look.waterSways) untrack(() => sway.push(appState.playerPosition === "left" ? -60 : 60, 20));
  });

  let pane = $state<HTMLElement | null>(null);
  let draftMs = $state(0);
  /** Where the pointer is over the water, from the top of the window. */
  let pointerY = $state<number | null>(null);

  const track = $derived(spotifyStore.playback?.track);
  const duration = $derived(track?.durationMs ?? 0);
  const playing = $derived(Boolean(spotifyStore.playback?.isPlaying));
  const shownMs = $derived(seeking ? draftMs : (spotifyStore.playback?.progressMs ?? 0));
  const filled = $derived(duration > 0 ? Math.min(1, Math.max(0, shownMs / duration)) : 0);
  /** Another song, or another place in it. */
  let jumps = $state(false);
  let before = 0;
  $effect.pre(() => {
    jumps = Math.abs(filled - before) > 0.02;
    before = filled;
  });
  const liked = $derived(track ? spotifyStore.isTrackLiked(track.id) : false);
  const lyricsOpen = $derived(look.isOpen("lyrics"));

  const GLASS_PX = 76;
  /** The level of the water inside its drawing, with room for the waves above. */
  const LEVEL_PX = 24;
  /// Twice as wide as the glass and the same in both halves, so it can move by one half and begin
  /// again unseen.
  function surface(first: number, second: number, shift: number): string {
    const points = [];
    for (let x = 0; x <= GLASS_PX * 2; x += 2) {
      const turn = (x / GLASS_PX) * 2 * Math.PI;
      points.push(`${x} ${(LEVEL_PX + first * Math.sin(turn + shift) + second * Math.sin(2 * turn)).toFixed(2)}`);
    }
    return `M${points.join("L")}`;
  }
  const WAVES = [
    { line: surface(2.6, -0.9, 2.2), back: true },
    { line: surface(3, 0.8, 0), back: false },
  ];

  const ROUND =
    "flex h-7 w-7 shrink-0 items-center justify-center rounded-full transition-all duration-150 hover:bg-white/[0.1] active:scale-90 disabled:opacity-35 disabled:hover:bg-transparent";
  const tone = (on: boolean) => (on ? "text-accent" : "text-mid hover:text-ink");
  const open = (on: boolean) => (on ? "bg-white/[0.14] text-ink" : "text-mid hover:text-ink");

  function timeAt(clientY: number): number {
    const box = pane!.getBoundingClientRect();
    return Math.round(Math.min(1, Math.max(0, (box.bottom - clientY) / box.height)) * duration);
  }

  function press(e: PointerEvent) {
    if (e.button !== 0 || duration <= 0) return;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    seeking = true;
    draftMs = timeAt(e.clientY);
  }

  function hover(e: PointerEvent) {
    pointerY = duration > 0 ? e.clientY : null;
    if (seeking) draftMs = timeAt(e.clientY);
  }

  function release() {
    if (!seeking) return;
    void spotifyStore.seekTo(draftMs);
    seeking = false;
    sway.push(0, 30);
  }

  function onKey(e: KeyboardEvent) {
    const steps: Record<string, number> = {
      ArrowUp: shownMs + KEY_STEP_MS,
      ArrowRight: shownMs + KEY_STEP_MS,
      ArrowDown: shownMs - KEY_STEP_MS,
      ArrowLeft: shownMs - KEY_STEP_MS,
      Home: 0,
      End: duration,
    };
    if (!(e.key in steps) || duration <= 0) return;
    e.preventDefault();
    e.stopPropagation();
    void spotifyStore.seekTo(Math.min(duration, Math.max(0, steps[e.key])));
  }
</script>

<footer
  bind:this={pane}
  data-tour="player"
  data-part="player"
  class="spox-player spox-column relative w-[76px] shrink-0 overflow-hidden rounded-3xl shadow-[0_14px_40px_rgba(0,0,0,0.28)]"
>
  <GlassLens solid={appState.calm} />

  <div class="water {jumps && !seeking ? 'jumps' : ''}" style="transform: translateY({(1 - filled) * 100}%);" aria-hidden="true">
    {#if filled > 0}
      <div class="sway" style="transform: translateY({-sway.lift}px) skewY({sway.tilt}deg) scaleY({sway.chop});">
        <div class="surface {playing ? '' : 'calm'} {look.still || sight.hidden ? '' : 'flows'}">
          {#each WAVES as { line, back } (back)}
            <svg class={back ? "back" : ""} style="top: -{LEVEL_PX}px; width: {GLASS_PX * 2}px;">
              <defs>
                <!-- The water gets denser below its surface. A full colour or a bright edge at the
                     top would draw a hard line across the glass, one for each wave. -->
                <linearGradient
                  id="spox-water-{back ? 'back' : 'front'}"
                  gradientUnits="userSpaceOnUse"
                  x1="0"
                  y1={LEVEL_PX - 4}
                  x2="0"
                  y2={LEVEL_PX + (back ? 60 : 44)}
                >
                  <stop offset="0" stop-color="currentColor" stop-opacity={back ? 0 : 0.16} />
                  <stop offset="0.4" stop-color="currentColor" stop-opacity={back ? 0.05 : 0.32} />
                  <stop offset="1" stop-color="currentColor" stop-opacity={back ? 0.12 : 0.42} />
                </linearGradient>
              </defs>
              <!-- Each wave reaches the ground: one that ended below the surface would show as a line. -->
              <path d="{line}V4000H0Z" fill="url(#spox-water-{back ? 'back' : 'front'})" />
            </svg>
          {/each}
        </div>
      </div>
    {/if}
  </div>

  <div
    role="slider"
    tabindex={duration > 0 ? 0 : -1}
    aria-label={t("Parça konumu")}
    aria-orientation="vertical"
    aria-valuemin={0}
    aria-valuemax={duration}
    aria-valuenow={Math.round(shownMs)}
    aria-valuetext={songTime(shownMs)}
    onpointerdown={press}
    onpointermove={hover}
    onpointerup={release}
    onpointercancel={() => (seeking = false)}
    onpointerleave={() => (pointerY = null)}
    onkeydown={onKey}
    class="absolute inset-0 cursor-pointer touch-none rounded-[inherit] outline-none focus-visible:ring-2 focus-visible:ring-accent focus-visible:ring-inset"
  ></div>

  <!-- Between the buttons the water stays within reach. -->
  <div class="content pointer-events-none relative flex h-full flex-col items-center gap-1 px-2 py-3">
    {#if track?.albumImageUrl}
      <button
        type="button"
        onclick={() => look.show("info")}
        class="shrink-0 overflow-hidden rounded-xl shadow-[0_6px_16px_rgba(0,0,0,0.4)] ring-1 ring-white/[0.1] transition-transform duration-150 hover:scale-[1.04]"
        title={t("Parça ve albüm bilgisini aç")}
      >
        <img src={cachedCoverUrl(track.albumImageUrl, 52)} alt={track.albumName} class="spox-swap h-13 w-13 bg-white/[0.05] object-cover" />
      </button>
    {:else}
      <div class="flex h-13 w-13 shrink-0 items-center justify-center rounded-xl bg-raised text-faint ring-1 ring-white/[0.05]">
        <Icon name="music" size={18} />
      </div>
    {/if}

    {#if track}
      <button
        type="button"
        onclick={() => (menu = menu === "song" ? null : "song")}
        oncontextmenu={(e) => {
          e.preventDefault();
          menu = "song";
        }}
        class="mt-1 w-full shrink-0 text-center text-ink"
        title="{track.name} • {track.artists.join(', ')}"
      >
        <span dir="auto" class="line-clamp-2 text-[11px] leading-tight font-medium break-words">{track.name}</span>
        <span dir="auto" class="tall mt-0.5 block truncate text-[10px] text-muted">{track.artists.join(", ")}</span>
      </button>
      {#if spotifyStore.isAuthenticated}
        <button
          type="button"
          onclick={() => spotifyStore.toggleLikeTrack(track)}
          class="medium {ROUND} {liked ? 'text-ok' : 'text-mid hover:text-ink'}"
          title={liked ? t("Beğenilenlerden çıkar") : t("Beğen")}
          aria-label={t("Çalan parçayı beğen")}
        >
          <Icon name={liked ? "heart-filled" : "heart"} size={14} />
        </button>
      {/if}
    {/if}

    <div class="flex-1"></div>

    {#if track}
      <div class="shrink-0 text-center text-[10.5px] leading-tight tabular-nums">
        <div class="font-medium text-ink">{songTime(shownMs)}</div>
        <div class="tall text-muted">{songTime(duration)}</div>
      </div>
    {/if}
    <button
      type="button"
      disabled={!spotifyStore.isAuthenticated}
      onclick={() => spotifyStore.toggleShuffle()}
      class="medium {ROUND} {tone(spotifyStore.shuffle)}"
      title={withKeys(t("Karıştır"), "shuffle")}
      aria-label={t("Karıştır")}
      aria-pressed={spotifyStore.shuffle}
    >
      <Icon name="shuffle" size={14} />
    </button>
    <button
      type="button"
      disabled={!spotifyStore.isAuthenticated}
      onclick={() => spotifyStore.previous()}
      class="{ROUND} text-dim hover:text-ink"
      title={withKeys(t("Önceki parça"), "previous")}
      aria-label={t("Önceki parça")}
    >
      <Icon name="prev" size={15} />
    </button>
    <button
      type="button"
      disabled={!spotifyStore.isAuthenticated}
      onclick={() => spotifyStore.togglePlayPause()}
      class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-ink text-inverse shadow-[0_4px_16px_rgba(0,0,0,0.25)] transition-all duration-150 hover:scale-[1.07] active:scale-95 disabled:opacity-40"
      title={withKeys(t("Oynat / Duraklat"), "playPause")}
      aria-label={t("Oynat / Duraklat")}
    >
      <Icon name={playing ? "pause" : "play"} size={16} />
    </button>
    <button
      type="button"
      disabled={!spotifyStore.isAuthenticated}
      onclick={() => spotifyStore.next()}
      class="{ROUND} text-dim hover:text-ink"
      title={withKeys(t("Sonraki parça"), "next")}
      aria-label={t("Sonraki parça")}
    >
      <Icon name="next" size={15} />
    </button>
    <button
      type="button"
      disabled={!spotifyStore.isAuthenticated}
      onclick={() => spotifyStore.cycleRepeat()}
      class="medium {ROUND} {tone(spotifyStore.repeatMode !== 'off')}"
      title={spotifyStore.repeatMode === "track"
        ? t("Tek parça tekrarı")
        : spotifyStore.repeatMode === "context"
          ? t("Liste tekrarı")
          : withKeys(t("Tekrarla"), "repeat")}
      aria-label={t("Tekrarla")}
    >
      <Icon name={spotifyStore.repeatMode === "track" ? "repeat-one" : "repeat"} size={14} />
    </button>

    <div class="flex-1"></div>

    <div class="grid shrink-0 grid-cols-2 gap-1">
      {#if spotifyStore.isAuthenticated}
        <button type="button" onclick={() => look.toggle("lyrics")} class="{ROUND} {open(lyricsOpen)}" title={t("Şarkı Sözleri (Büyük Ekran)")} aria-label={t("Şarkı Sözleri")}>
          <Icon name="lyrics" size={14} />
        </button>
        <button type="button" onclick={() => look.toggle("queue")} class="{ROUND} {open(look.isOpen('queue'))}" title={t("Çalma Sırası")} aria-label={t("Çalma Sırası")}>
          <Icon name="queue" size={14} />
        </button>
        <button
          type="button"
          onclick={() => {
            menu = menu === "devices" ? null : "devices";
            if (menu === "devices") void spotifyStore.refreshDevices();
          }}
          class="{ROUND} {open(menu === 'devices')}"
          title={t("Çalma Cihazı")}
          aria-label={t("Çalma Cihazı")}
        >
          <Icon name="device" size={14} />
        </button>
        <button
          type="button"
          onclick={() => (menu = menu === "sleep" ? null : "sleep")}
          class="{ROUND} {open(Boolean(sleepTimer.endsAt || sleepTimer.afterSong))}"
          title={t("Uyku Zamanlayıcısı")}
          aria-label={t("Uyku Zamanlayıcısı")}
        >
          <Icon name="activity" size={13} />
        </button>
      {/if}
      <button type="button" onclick={onFullscreen} class="{ROUND} text-mid hover:text-ink" title={withKeys(t("Tam Ekran Oynatıcı"), "fullscreen")} aria-label={t("Tam Ekran Oynatıcı")}>
        <Icon name="maximize" size={14} />
      </button>
      <button type="button" onclick={onMini} class="{ROUND} text-mid hover:text-ink" title={withKeys(t("Mini Oynatıcı, her zaman üstte"), "mini")} aria-label={t("Mini Oynatıcı")}>
        <Icon name="mini" size={14} />
      </button>
      {#if spotifyStore.isAuthenticated}
        <button
          type="button"
          onclick={() => spotifyStore.toggleMute()}
          onwheel={(e) => {
            e.preventDefault();
            void spotifyStore.nudgeVolume(e.deltaY < 0 ? 5 : -5);
          }}
          class="{ROUND} text-mid hover:text-ink"
          title="{spotifyStore.muted ? t('Sesi aç') : t('Sessize al')} • {spotifyStore.muted ? 0 : spotifyStore.lastVolume}%"
          aria-label={t("Sessize al")}
        >
          <Icon name={spotifyStore.muted ? "volume-mute" : "volume"} size={14} />
        </button>
      {/if}
      <PartMenu part="player" />
    </div>
    {#if spotifyStore.isAuthenticated}
      {@const volume = spotifyStore.muted ? 0 : spotifyStore.lastVolume}
      <input
        type="range"
        min="0"
        max="100"
        value={volume}
        style="--progress: {volume}%; --spox-accent: var(--ink); --spox-accent-soft: var(--ink);"
        oninput={(e) => void spotifyStore.changeVolume(Number(e.currentTarget.value))}
        onwheel={(e) => {
          e.preventDefault();
          void spotifyStore.nudgeVolume(e.deltaY < 0 ? 5 : -5);
        }}
        class="spox-slider mt-1 w-14 shrink-0"
        aria-label={t("Ses seviyesi")}
      />
    {/if}
  </div>
</footer>

{#if pointerY !== null && pane}
  {@const box = pane.getBoundingClientRect()}
  <div
    class="pointer-events-none fixed z-40 -translate-y-1/2 rounded-lg bg-raised px-2 py-1 text-[11px] font-medium text-ink tabular-nums shadow-lg ring-1 ring-white/[0.1]"
    style="top: {Math.min(box.bottom, Math.max(box.top, pointerY))}px; {appState.playerPosition === 'left'
      ? `left: ${box.right + 6}px`
      : `right: ${innerWidth - box.left + 6}px`};"
    aria-hidden="true"
  >
    {songTime(timeAt(pointerY))}
  </div>
{/if}

<style>
  .spox-column {
    container-type: size;
  }
  .content > :global(:is(button, input)),
  .content > .grid {
    pointer-events: auto;
  }

  .water {
    position: absolute;
    inset: 0;
    pointer-events: none;
    color: var(--spox-accent);
  }
  /* Only then: the level rises all the time, and a transition would never end. */
  .water.jumps {
    transition: transform 350ms ease-out;
  }
  .sway,
  .surface {
    position: absolute;
    inset: 0;
    transform-origin: top;
  }
  .surface {
    transition: transform 1.6s ease-out;
  }
  .surface.calm {
    transform: scaleY(0.4);
  }
  svg {
    position: absolute;
    left: 0;
    height: 4000px;
  }
  /* In steps of 1/15 s, see beat.ts. */
  .flows svg {
    animation: flow 4.2s steps(63) infinite;
  }
  .flows svg.back {
    animation-duration: 6.4s;
    animation-timing-function: steps(96);
    animation-direction: reverse;
  }
  @keyframes flow {
    to {
      transform: translateX(-50%);
    }
  }

  @container (max-height: 560px) {
    .tall {
      display: none;
    }
  }
  @container (max-height: 500px) {
    .medium {
      display: none;
    }
  }
</style>
