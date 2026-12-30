<script lang="ts">
  import { t } from "../i18n";
  import { onMount } from "svelte";
  import { Tween } from "svelte/motion";
  import { cubicOut } from "svelte/easing";
  import { findSong, percentOf, sharesOf, songOf, verdictOf } from "../blendTaste";
  import { cachedCoverUrl } from "../ipc/commands";
  import type { Blend } from "../ipc/blend";
  import { appState } from "../stores/app.svelte";
  import { jamStore } from "../stores/jam.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Faces from "./Faces.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    playlistId: string;
    name: string;
    blend: Blend;
    onClose: () => void;
  }

  let { playlistId, name, blend, onClose }: Props = $props();

  type Page = "meet" | "match" | "song" | "shares" | "artists" | "ready";

  const RING = 2 * Math.PI * 45;
  const COVERS_IN_FAN = 5;
  const PAGE_MS = 4600;
  const FADE_STEPS = 14;

  const still = $derived(appState.calm || matchMedia("(prefers-reduced-motion: reduce)").matches);
  const tracks = $derived(spotifyStore.playlistTracks[playlistId] ?? []);
  const percent = $derived(percentOf(blend.taste));
  const song = $derived(songOf(blend.taste));
  const songTrack = $derived(findSong(tracks, song));
  const songCover = $derived(songTrack?.albumImageUrl ?? blend.taste?.songImage);
  const shares = $derived(sharesOf(tracks, blend.members).slice(0, 5));

  const topArtists = $derived.by(() => {
    const found = new Map<string, { name: string; songs: number; imageUrl: string | null }>();
    for (const track of tracks) {
      const name = track.artists[0];
      if (!name) continue;
      const known = found.get(name);
      if (known) known.songs += 1;
      else found.set(name, { name, songs: 1, imageUrl: track.albumImageUrl });
    }
    return [...found.values()].sort((a, b) => b.songs - a.songs).slice(0, 3);
  });
  const covers = $derived(
    [...new Set(tracks.map((track) => track.albumImageUrl).filter((url): url is string => Boolean(url)))].slice(
      0,
      COVERS_IN_FAN
    )
  );

  const pages = $derived.by(() => {
    const list: Page[] = ["meet"];
    if (blend.taste) list.push("match");
    if (song) list.push("song");
    if (shares.length > 0) list.push("shares");
    // With one song each there is nobody at the top.
    if (topArtists.length === 3 && topArtists[0].songs > 1) list.push("artists");
    return [...list, "ready"] as Page[];
  });
  // Known by its name: a page can still join when the songs arrive.
  let page = $state<Page>("meet");
  const at = $derived(Math.max(0, pages.indexOf(page)));

  /// Not over the music that plays: then the button turns it on and pauses the other.
  let sound = $state(!spotifyStore.playback?.isPlaying);
  let pausedMusic = false;
  const hasSound = $derived(Boolean(blend.taste?.introAudio || blend.taste?.songAudio) && !jamStore.current);
  const preview = $derived.by(() => {
    if (!sound || !hasSound) return null;
    const { introAudio, songAudio } = blend.taste!;
    return page === "meet" || page === "match" ? introAudio : (songAudio ?? introAudio);
  });

  $effect(() => {
    if (!preview) return;
    const audio = new Audio(preview);
    const loudest = spotifyStore.muted ? 0 : (spotifyStore.lastVolume / 100) ** 2;
    let step = 1;
    audio.loop = true;
    audio.volume = 0;
    const fade = setInterval(() => {
      const volume = audio.volume + (step * loudest) / FADE_STEPS;
      audio.volume = Math.min(loudest, Math.max(0, volume));
      if (step < 0 && volume <= 0.001) {
        clearInterval(fade);
        audio.pause();
        audio.src = "";
      }
    }, 40);
    void audio.play().catch(() => {});
    return () => (step = -1);
  });

  function toggleSound() {
    sound = !sound;
    if (sound && spotifyStore.playback?.isPlaying) {
      pausedMusic = true;
      void spotifyStore.pauseExplicit();
    }
  }

  function close() {
    onClose();
    if (pausedMusic) void spotifyStore.playExplicit();
  }

  let dialog = $state<HTMLElement | null>(null);
  const counted = new Tween(0, { duration: 1500, easing: cubicOut, delay: 350 });

  $effect(() => {
    if (page !== "match" || percent === null) return;
    void counted.set(0, { duration: 0 });
    void counted.set(percent, still ? { duration: 0 } : undefined);
  });

  function go(by: number) {
    const next = pages[at + by];
    if (next) page = next;
  }

  /** Where each picture stands around the middle, in parts of its size. */
  function placeOf(index: number): { x: number; y: number } {
    const count = blend.members.length;
    if (count === 1) return { x: 0, y: 0 };
    if (count === 2) return { x: index ? 0.4 : -0.4, y: 0 };
    const angle = (index / count) * 2 * Math.PI - Math.PI / 2;
    const radius = Math.max(0.75, count * 0.19);
    return { x: Math.cos(angle) * radius, y: Math.sin(angle) * radius };
  }
  const faceSize = $derived(blend.members.length <= 2 ? 168 : blend.members.length <= 5 ? 108 : 76);

  function play() {
    void spotifyStore.playContext(`spotify:playlist:${playlistId}`, false);
    onClose();
  }

  onMount(() => {
    const before = document.activeElement;
    dialog?.focus();
    const onKey = (e: KeyboardEvent) => {
      const onButton = e.target instanceof HTMLElement && e.target.closest("button");
      if (e.key === "Escape") close();
      else if (e.key === "ArrowRight" || (e.key === " " && !onButton)) go(1);
      else if (e.key === "ArrowLeft") go(-1);
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      if (before instanceof HTMLElement) before.focus();
    };
  });
</script>

<div
  bind:this={dialog}
  role="dialog"
  aria-modal="true"
  aria-label={t("{0} hikâyesi", name)}
  tabindex="-1"
  class="story"
  class:still
>
  <span class="blob one"></span>
  <span class="blob two"></span>

  <!-- The left third goes back and the rest goes on, like the stories on a phone. -->
  <button type="button" class="side back" tabindex="-1" aria-label={t("Geri")} onclick={() => go(-1)}></button>
  <button type="button" class="side on" tabindex="-1" aria-label={t("İleri")} onclick={() => go(1)}></button>

  <div class="top">
    <div class="bars">
      {#each pages as each, i (each)}
        <span class="bar">
          {#if i < at || (i === at && (still || each === "ready"))}
            <span class="fill"></span>
          {:else if i === at}
            <span class="fill running" style="animation-duration: {PAGE_MS}ms" onanimationend={() => go(1)}></span>
          {/if}
        </span>
      {/each}
    </div>
    <div class="flex items-center justify-between gap-3">
      <span dir="auto" class="truncate text-[13px] font-semibold opacity-80">Blend · {name}</span>
      <span class="flex shrink-0 gap-2">
        {#if hasSound}
          {@const label = sound ? t("Sesi kapat") : t("Sesi aç")}
          <button type="button" class="round" onclick={toggleSound} aria-label={label} title={label}>
            <Icon name={sound ? "volume" : "volume-mute"} size={15} />
          </button>
        {/if}
        <button type="button" class="round" onclick={close} aria-label={t("Kapat")} title={t("Kapat")}>
          <Icon name="close" size={14} />
        </button>
      </span>
    </div>
  </div>

  {#key page}
    <div class="page" aria-live="polite">
      {#if page === "meet"}
        <div class="faces" style="--size: {faceSize}px">
          {#each blend.members as person, i (person.uri)}
            {@const place = placeOf(i)}
            <span
              class="face"
              style="--x: {place.x * faceSize}px; --y: {place.y * faceSize}px; --from-x: {place.x * 100}vw; --from-y: {place.y *
                70}vh"
            >
              <Faces people={[person]} size={faceSize} />
            </span>
          {/each}
          <span class="wave"></span>
          <span class="wave late"></span>
          {#if blend.members.length === 2}
            <span class="heart"><Icon name="heart-filled" size={30} /></span>
          {/if}
        </div>
        <h2 class="rise big" style="--wait: 1150ms">{name}</h2>
        <p class="rise note" style="--wait: 1350ms">{t("Zevkleriniz tek listede buluştu")}</p>
      {:else if page === "match"}
        {#if percent !== null}
          <div class="match">
            <svg viewBox="0 0 100 100" aria-hidden="true">
              <defs>
                <linearGradient id="spox-story-ring" x1="0" y1="0" x2="1" y2="1">
                  <stop offset="0" stop-color="rgb(var(--spox-accent-rgb, 56, 217, 232))" />
                  <stop offset="1" stop-color="#f472b6" />
                </linearGradient>
              </defs>
              <circle cx="50" cy="50" r="45" fill="none" stroke="rgba(255,255,255,0.12)" stroke-width="5" />
              <circle
                cx="50"
                cy="50"
                r="45"
                fill="none"
                stroke="url(#spox-story-ring)"
                stroke-width="5"
                stroke-linecap="round"
                stroke-dasharray={RING}
                stroke-dashoffset={RING * (1 - counted.current / 100)}
              />
            </svg>
            <span class="number">{t("%{0}", Math.round(counted.current))}</span>
          </div>
        {/if}
        <h2 class="rise big" style="--wait: {percent === null ? 100 : 900}ms">{verdictOf(blend.taste)}</h2>
        <div class="rise" style="--wait: 1200ms"><Faces people={blend.members} size={44} most={10} /></div>
      {:else if page === "song"}
        <p class="rise note" style="--wait: 100ms">{t("Sizi buluşturan şarkı")}</p>
        <div class="record">
          <span class="disc"></span>
          <span class="cover">
            {#if songCover}
              <img src={cachedCoverUrl(songCover, 230)} alt="" />
            {:else}
              <Icon name="music" size={64} />
            {/if}
          </span>
        </div>
        <h2 class="rise big" style="--wait: 800ms">{song}</h2>
        {#if songTrack}
          <p class="rise note" style="--wait: 950ms">{songTrack.artists.join(", ")}</p>
        {/if}
      {:else if page === "shares"}
        <h2 class="rise big" style="--wait: 50ms">{t("Bugün kim ne getirdi?")}</h2>
        <ol class="artists">
          {#each shares as share, i (share.person.uri)}
            <li class="rise" style="--wait: {350 + i * 220}ms">
              <Faces people={[share.person]} size={60} />
              <span class="min-w-0 flex-1">
                <span dir="auto" class="block truncate text-[17px] font-semibold">{share.person.name}</span>
                <span class="track">
                  <span class="grow" style="width: {(share.songs / shares[0].songs) * 100}%; --wait: {600 + i * 220}ms"></span>
                </span>
              </span>
              <span class="shrink-0 text-[13px] tabular-nums opacity-70">{t("{0} şarkı", share.songs)}</span>
            </li>
          {/each}
        </ol>
      {:else if page === "artists"}
        <h2 class="rise big" style="--wait: 50ms">{t("Listenizin yıldızları")}</h2>
        <ol class="artists">
          {#each topArtists as artist, i (artist.name)}
            <li class="rise" style="--wait: {350 + i * 220}ms">
              <span class="place">{i + 1}</span>
              <span class="small-cover">
                {#if artist.imageUrl}<img src={cachedCoverUrl(artist.imageUrl, 60)} alt="" />{:else}<Icon name="music" size={20} />{/if}
              </span>
              <span class="min-w-0 flex-1">
                <span dir="auto" class="block truncate text-[17px] font-semibold">{artist.name}</span>
                <span class="track">
                  <span class="grow" style="width: {(artist.songs / topArtists[0].songs) * 100}%; --wait: {600 + i * 220}ms"></span>
                </span>
              </span>
              <span class="shrink-0 text-[13px] tabular-nums opacity-70">{t("{0} şarkı", artist.songs)}</span>
            </li>
          {/each}
        </ol>
      {:else}
        {#if covers.length > 0}
          <div class="fan">
            {#each covers as cover, i (cover)}
              {@const off = i - (covers.length - 1) / 2}
              <img
                src={cachedCoverUrl(cover, 170)}
                alt=""
                style="--turn: {off * 9}deg; --x: {off * 74}px; --y: {off * off * 9}px; --wait: {i * 80}ms; z-index: {10 -
                  Math.round(Math.abs(off))}"
              />
            {/each}
          </div>
        {:else}
          <div class="rise" style="--wait: 0ms"><Faces people={blend.members} size={96} most={10} /></div>
        {/if}
        <h2 class="rise big" style="--wait: 500ms">{t("Blend'iniz hazır")}</h2>
        <p class="rise note" style="--wait: 620ms">{t("Siz dinledikçe her gün yenilenir")}</p>
        <div class="rise buttons" style="--wait: 760ms">
          <button type="button" class="main" onclick={play}><Icon name="play" size={15} />{t("Blend'i dinle")}</button>
          <button type="button" class="other" onclick={close}>{t("Listeyi gör")}</button>
        </div>
      {/if}
    </div>
  {/key}
</div>

<style>
  /* Dark in every theme, like the full screen player. */
  .story {
    position: fixed;
    inset: 0;
    z-index: 55;
    overflow: hidden;
    outline: none;
    color: #fff;
    background: #0c0e16;
    animation: appear 260ms ease-out both;
  }
  .blob {
    position: absolute;
    width: 90vmax;
    height: 90vmax;
    border-radius: 50%;
    opacity: 0.55;
    pointer-events: none;
    will-change: transform;
  }
  .one {
    top: -45vmax;
    left: -35vmax;
    background: radial-gradient(circle, rgba(var(--spox-accent-rgb, 56, 217, 232), 0.75), transparent 65%);
    animation: drift 14s ease-in-out infinite alternate;
  }
  .two {
    right: -35vmax;
    bottom: -45vmax;
    background: radial-gradient(circle, rgba(236, 72, 153, 0.75), transparent 65%);
    animation: drift 17s ease-in-out infinite alternate-reverse;
  }
  .side {
    position: absolute;
    top: 0;
    bottom: 0;
    z-index: 1;
    outline: none;
  }
  .back {
    left: 0;
    width: 33%;
  }
  .on {
    right: 0;
    width: 67%;
  }
  .top {
    position: absolute;
    top: 22px;
    left: 50%;
    z-index: 3;
    display: flex;
    width: min(560px, calc(100% - 48px));
    flex-direction: column;
    gap: 12px;
    transform: translateX(-50%);
  }
  .bars {
    display: flex;
    gap: 6px;
  }
  .bar {
    height: 3px;
    flex: 1;
    overflow: hidden;
    border-radius: 3px;
    background: rgba(255, 255, 255, 0.22);
  }
  .fill {
    display: block;
    height: 100%;
    border-radius: 3px;
    background: #fff;
    transform-origin: left;
  }
  .running {
    animation: fill linear both;
  }
  .round {
    display: flex;
    width: 32px;
    height: 32px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.12);
  }
  .round:hover {
    background: rgba(255, 255, 255, 0.22);
  }
  .page {
    position: absolute;
    inset: 84px 24px 32px;
    z-index: 2;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 14px;
    text-align: center;
    pointer-events: none;
  }
  .buttons {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 10px;
    margin-top: 14px;
    pointer-events: auto;
  }
  .main,
  .other {
    display: inline-flex;
    align-items: center;
    gap: 9px;
    border-radius: 999px;
    padding: 12px 24px;
    font-size: 14px;
    font-weight: 600;
    transition: transform 150ms;
  }
  .main {
    background: #fff;
    color: #0c0e16;
  }
  .other {
    background: rgba(255, 255, 255, 0.14);
  }
  .main:hover,
  .other:hover {
    transform: scale(1.04);
  }
  .main:focus-visible,
  .other:focus-visible,
  .round:focus-visible {
    outline: 2px solid #fff;
    outline-offset: 3px;
  }
  .big {
    max-width: min(720px, 100%);
    font-size: clamp(26px, 4.6vw, 44px);
    font-weight: 800;
    line-height: 1.12;
    letter-spacing: -0.025em;
    overflow-wrap: anywhere;
  }
  .note {
    font-size: 15px;
    opacity: 0.75;
  }
  .rise {
    animation: rise 620ms cubic-bezier(0.22, 1, 0.36, 1) var(--wait, 0ms) both;
  }

  .faces {
    position: relative;
    display: flex;
    width: calc(var(--size) * 1.9);
    height: min(44vh, calc(var(--size) * 1.9));
    align-items: center;
    justify-content: center;
    margin-bottom: 8px;
  }
  .face {
    position: absolute;
    z-index: 1;
    border-radius: 50%;
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.45);
    transform: translate(var(--x), var(--y));
    animation: meet 1100ms cubic-bezier(0.3, 1.35, 0.5, 1) both;
  }
  .wave {
    position: absolute;
    width: var(--size);
    height: var(--size);
    border-radius: 50%;
    border: 3px solid rgba(255, 255, 255, 0.7);
    opacity: 0;
    animation: wave 1500ms ease-out 720ms both;
  }
  .late {
    animation-delay: 960ms;
  }
  .heart {
    position: absolute;
    z-index: 2;
    display: flex;
    width: 66px;
    height: 66px;
    align-items: center;
    justify-content: center;
    border-radius: 50%;
    background: #fff;
    color: #ec4899;
    box-shadow: 0 10px 34px rgba(0, 0, 0, 0.4);
    animation:
      pop 520ms cubic-bezier(0.3, 1.7, 0.5, 1) 820ms both,
      beat 1100ms ease-in-out 1500ms infinite;
  }

  .match {
    position: relative;
    width: min(270px, 42vh);
    aspect-ratio: 1;
    margin-bottom: 10px;
    animation: pop 620ms cubic-bezier(0.3, 1.4, 0.5, 1) both;
  }
  .match svg {
    width: 100%;
    height: 100%;
    transform: rotate(-90deg);
    filter: drop-shadow(0 0 22px rgba(236, 72, 153, 0.35));
  }
  .number {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: min(70px, 11vh);
    font-weight: 800;
    letter-spacing: -0.04em;
    font-variant-numeric: tabular-nums;
  }

  .record {
    position: relative;
    width: min(230px, 38vh);
    aspect-ratio: 1;
    margin: 8px 0 12px;
  }
  .cover {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 20px;
    background: linear-gradient(145deg, rgb(var(--spox-accent-rgb, 56, 217, 232)), #ec4899);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.5);
    animation: pop 700ms cubic-bezier(0.3, 1.4, 0.5, 1) 200ms both;
  }
  .cover img,
  .small-cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .disc {
    position: absolute;
    inset: 4%;
    border-radius: 50%;
    background:
      radial-gradient(circle, #ec4899 0 16%, #111 17% 20%, transparent 21%),
      repeating-radial-gradient(circle, #20232c 0 3px, #3a3f4d 3px 4.5px);
    box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.16), 0 14px 40px rgba(0, 0, 0, 0.4);
    transform: translateX(38%);
    animation:
      slide-out 900ms cubic-bezier(0.22, 1, 0.36, 1) 600ms both,
      spin 3s linear infinite;
  }

  .artists {
    display: flex;
    width: min(480px, 100%);
    flex-direction: column;
    gap: 16px;
    margin-top: 18px;
    text-align: left;
  }
  .artists li {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .place {
    width: 22px;
    font-size: 24px;
    font-weight: 800;
    opacity: 0.55;
  }
  .small-cover {
    display: flex;
    width: 60px;
    height: 60px;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 14px;
    background: rgba(255, 255, 255, 0.1);
  }
  .track {
    display: block;
    height: 6px;
    margin-top: 8px;
    overflow: hidden;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.12);
  }
  .grow {
    display: block;
    height: 100%;
    border-radius: 6px;
    background: linear-gradient(90deg, rgb(var(--spox-accent-rgb, 56, 217, 232)), #f472b6);
    transform-origin: left;
    animation: fill 900ms cubic-bezier(0.22, 1, 0.36, 1) var(--wait) both;
  }

  .fan {
    position: relative;
    display: flex;
    width: 100%;
    height: min(230px, 36vh);
    align-items: center;
    justify-content: center;
    margin-bottom: 14px;
  }
  .fan img {
    position: absolute;
    width: min(170px, 28vh);
    aspect-ratio: 1;
    border-radius: 18px;
    object-fit: cover;
    box-shadow: 0 18px 44px rgba(0, 0, 0, 0.5);
    transform: translate(var(--x), var(--y)) rotate(var(--turn));
    animation: fan-out 800ms cubic-bezier(0.3, 1.3, 0.5, 1) var(--wait) both;
  }

  .still,
  .still :global(*) {
    animation: none !important;
  }

  @keyframes appear {
    from {
      opacity: 0;
    }
  }
  @keyframes drift {
    to {
      transform: translate(16vmax, 12vmax) scale(1.15);
    }
  }
  @keyframes fill {
    from {
      transform: scaleX(0);
    }
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(26px);
    }
  }
  @keyframes meet {
    from {
      opacity: 0;
      transform: translate(var(--from-x), var(--from-y)) scale(0.6);
    }
    30% {
      opacity: 1;
    }
  }
  @keyframes wave {
    from {
      opacity: 0.9;
      transform: scale(0.7);
    }
    to {
      opacity: 0;
      transform: scale(3.4);
    }
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: scale(0.4);
    }
  }
  @keyframes beat {
    0%,
    45%,
    100% {
      transform: scale(1);
    }
    20% {
      transform: scale(1.13);
    }
  }
  @keyframes slide-out {
    from {
      left: -34%;
      right: 42%;
    }
  }
  @keyframes spin {
    from {
      transform: translateX(38%) rotate(0deg);
    }
    to {
      transform: translateX(38%) rotate(360deg);
    }
  }
  @keyframes fan-out {
    from {
      opacity: 0;
      transform: translateY(60px) scale(0.7);
    }
  }
</style>
