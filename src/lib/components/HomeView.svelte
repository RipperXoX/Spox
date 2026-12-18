<script lang="ts">
  import { untrack } from "svelte";
  import {
    searchSpotify,
    type PlaylistSummary,
    type SystemHealth,
  } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    health: SystemHealth | null;
  }

  let { health }: Props = $props();

  let topRowEl = $state<HTMLDivElement | null>(null);
  let recRowEl = $state<HTMLDivElement | null>(null);
  let allRowEl = $state<HTMLDivElement | null>(null);

  let recommendedPlaylists = $state<PlaylistSummary[]>([]);
  let recLoading = $state(false);
  let lastRecSeed = $state<string | null>(null);

  function readPlayCounts(): Record<string, number> {
    if (typeof localStorage === "undefined") return {};
    try {
      const raw = localStorage.getItem("spox:playlist-plays:v1");
      return raw ? (JSON.parse(raw) as Record<string, number>) : {};
    } catch {
      return {};
    }
  }

  // Prioritize the user's most-played playlists (local frequency + Spotify Top Songs + active library).
  const mostPlayedPlaylists = $derived.by(() => {
    const counts = readPlayCounts();
    const list = [...spotifyStore.playlists];
    list.sort((a, b) => {
      const countDiff = (counts[b.id] ?? 0) - (counts[a.id] ?? 0);
      if (countDiff !== 0) return countDiff;
      const aTop = /top songs|en çok|favori|on repeat/i.test(a.name) ? 1 : 0;
      const bTop = /top songs|en çok|favori|on repeat/i.test(b.name) ? 1 : 0;
      if (aTop !== bTop) return bTop - aTop;
      return (b.trackCount ?? 0) - (a.trackCount ?? 0);
    });
    return list.slice(0, 12);
  });

  // Derive a personalized seed artist/keyword from the user's currently playing track or liked songs.
  const recommendationSeed = $derived.by(() => {
    const playingArtist = spotifyStore.playback?.track?.artists?.[0];
    if (playingArtist) return `${playingArtist} mix`;
    const likedArtist = spotifyStore.likedTracks[0]?.artists?.[0];
    if (likedArtist) return `${likedArtist} radio`;
    const firstPl = spotifyStore.playlists[0]?.name;
    if (firstPl && firstPl.length >= 3 && firstPl.length <= 24) return `${firstPl} mix`;
    return "daily mix chill";
  });

  // Merge Spotify personalized mixes from library + freshly fetched recommended playlists.
  const displayRecommended = $derived.by(() => {
    const seen = new Set<string>();
    const combined: PlaylistSummary[] = [];

    // 1. User's library mixes / blends / Spotify curated lists
    for (const pl of spotifyStore.playlists) {
      if (
        /mix|blend|radar|discover|weekly|radio|spotify|\+/i.test(pl.name) ||
        /spotify/i.test(pl.ownerName ?? "")
      ) {
        if (seen.add(pl.id)) combined.push(pl);
      }
    }

    // 2. Freshly discovered recommended playlists
    for (const pl of recommendedPlaylists) {
      if (seen.add(pl.id)) combined.push(pl);
    }

    return combined.slice(0, 14);
  });

  $effect(() => {
    const auth = spotifyStore.isAuthenticated;
    const ready = Boolean(spotifyStore.localEngine?.running);
    const seed = recommendationSeed;
    if (!auth) return;

    untrack(() => {
      if (lastRecSeed === seed && recommendedPlaylists.length > 0) return;
      if (!ready && recommendedPlaylists.length > 0) return;
      lastRecSeed = seed;
      recLoading = true;

      void searchSpotify(seed, 10)
        .then((res) => {
          const ownIds = new Set(spotifyStore.playlists.map((p) => p.id));
          const fresh = res.playlists.filter((p) => !ownIds.has(p.id));
          recommendedPlaylists = fresh.length > 0 ? fresh : res.playlists;
        })
        .catch(() => {
          // Keep existing library mixes quietly if offline
        })
        .finally(() => {
          recLoading = false;
        });
    });
  });

  function scrollRow(el: HTMLDivElement | null, dir: -1 | 1) {
    if (!el) return;
    const step = Math.max(320, Math.round(el.clientWidth * 0.72));
    el.scrollBy({ left: dir * step, behavior: "smooth" });
  }

  function handleRowWheel(e: WheelEvent, el: HTMLDivElement | null) {
    if (!el) return;
    // Allow Shift+Wheel or horizontal trackpad gesture to scroll smoothly
    if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    if (e.shiftKey && e.deltaY !== 0) {
      e.preventDefault();
      el.scrollLeft += e.deltaY;
    }
  }

  function playPlaylistNow(e: MouseEvent, pl: PlaylistSummary) {
    e.stopPropagation();
    tabsStore.recordPlaylistVisit(pl.id);
    void spotifyStore.playContext(pl.uri, false);
  }
</script>

<div class="no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto pb-4">
  <!-- Header -->
  <div class="mb-6 flex flex-wrap items-center justify-between gap-3">
    <div>
      <h1 class="text-xl font-medium tracking-tight text-[#eceef2]">
        Merhaba, {spotifyStore.user?.displayName ?? "Spox"}
      </h1>
      <p class="mt-0.5 text-xs text-[#7d828e]">
        {spotifyStore.localEngine?.running
          ? "Yerel ses motoru hazır"
          : (health?.audioEngine ?? "Spotify Connect hazır")}
        {#if spotifyStore.playback?.device}
          • {spotifyStore.playback.device.name}
        {/if}
      </p>
    </div>

    {#if appState.layout === "zen"}
      <div class="flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "liked", title: "Beğenilenler", kind: "liked" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="heart" size={13} />
          <span>Beğenilenler</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "podcasts", title: "Podcastler", kind: "podcasts" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="podcast" size={13} />
          <span>Podcastler</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.toggleLyricsMain()}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="lyrics" size={13} />
          <span>Sözler</span>
        </button>
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: "settings", title: "Ayarlar", kind: "settings" })}
          class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#c5c9d2] transition-colors hover:bg-white/[0.1] hover:text-white"
        >
          <Icon name="settings" size={13} />
          <span>Ayarlar</span>
        </button>
        <button
          type="button"
          onclick={() => appState.setLayout("classic")}
          class="rounded-xl bg-white/[0.09] px-3 py-1.5 text-xs font-medium text-[#eceef2] transition-colors hover:bg-white/[0.14]"
        >
          Zen'den Çık
        </button>
      </div>
    {/if}
  </div>

  <!-- 1. En Çok Dinlediğin Listeler (Horizontal Carousel) -->
  {#if mostPlayedPlaylists.length > 0}
    <section class="mb-7">
      <div class="mb-3 flex items-center justify-between gap-2">
        <div>
          <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">En Çok Dinlediğin Listeler</h2>
          <p class="text-[11px] text-[#787d89]">Sık dinlediğin ve öne çıkan çalma listelerin</p>
        </div>
        <div class="flex items-center gap-1">
          <button
            type="button"
            onclick={() => scrollRow(topRowEl, -1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.05] text-[#989da8] transition-colors hover:bg-white/[0.1] hover:text-white"
            aria-label="Sola kaydır"
          >
            <Icon name="chevron-left" size={14} />
          </button>
          <button
            type="button"
            onclick={() => scrollRow(topRowEl, 1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.05] text-[#989da8] transition-colors hover:bg-white/[0.1] hover:text-white"
            aria-label="Sağa kaydır"
          >
            <Icon name="chevron-right" size={14} />
          </button>
        </div>
      </div>

      <div
        bind:this={topRowEl}
        onwheel={(e) => handleRowWheel(e, topRowEl)}
        class="no-scrollbar flex gap-3.5 overflow-x-auto scroll-smooth pb-1"
      >
        {#each mostPlayedPlaylists as pl (pl.id)}
          <div
            role="button"
            tabindex="0"
            onclick={() => tabsStore.openPlaylistTab(pl)}
            onkeydown={(e) => e.key === "Enter" && tabsStore.openPlaylistTab(pl)}
            class="group flex w-40 shrink-0 cursor-pointer flex-col rounded-2xl bg-white/[0.03] p-3 text-left transition-colors hover:bg-white/[0.07] sm:w-44"
          >
            <div class="relative mb-2.5 aspect-square w-full overflow-hidden rounded-xl">
              <PlaylistCover
                imageUrl={pl.imageUrl}
                mosaicUrls={pl.mosaicUrls}
                alt={pl.name}
                sizeClass="h-full w-full"
                roundedClass="rounded-xl"
                iconSize={26}
              />
              <button
                type="button"
                onclick={(e) => playPlaylistNow(e, pl)}
                class="absolute right-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-[#38d9e8] text-[#111214] opacity-0 shadow-lg transition-all duration-150 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105 hover:bg-[#5eead4]"
                title="Hemen Oynat"
                aria-label={`${pl.name} oynat`}
              >
                <Icon name="play" size={14} />
              </button>
            </div>
            <div class="truncate text-[13px] font-medium text-[#eceef2]">{pl.name}</div>
            <div class="mt-0.5 truncate text-[11.5px] text-[#7d828e]">
              {pl.trackCount > 0 ? `${pl.trackCount} parça` : (pl.ownerName || "Çalma Listesi")}
            </div>
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <!-- 2. Senin İçin Önerilen Listeler (Horizontal Carousel) -->
  <section class="mb-7">
    <div class="mb-3 flex items-center justify-between gap-2">
      <div>
        <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">Senin İçin Önerilen Listeler</h2>
        <p class="text-[11px] text-[#787d89]">Dinleme zevkine göre derlenen mix ve keşif listeleri</p>
      </div>
      <div class="flex items-center gap-1">
        <button
          type="button"
          onclick={() => scrollRow(recRowEl, -1)}
          class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.05] text-[#989da8] transition-colors hover:bg-white/[0.1] hover:text-white"
          aria-label="Sola kaydır"
        >
          <Icon name="chevron-left" size={14} />
        </button>
        <button
          type="button"
          onclick={() => scrollRow(recRowEl, 1)}
          class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.05] text-[#989da8] transition-colors hover:bg-white/[0.1] hover:text-white"
          aria-label="Sağa kaydır"
        >
          <Icon name="chevron-right" size={14} />
        </button>
      </div>
    </div>

    {#if recLoading && displayRecommended.length === 0}
      <div class="flex gap-3.5 overflow-hidden">
        {#each [1, 2, 3, 4, 5] as n (n)}
          <div class="w-40 shrink-0 rounded-2xl bg-white/[0.03] p-3 sm:w-44">
            <div class="mb-2.5 aspect-square w-full rounded-xl bg-white/[0.04]"></div>
            <div class="h-3.5 w-3/4 rounded bg-white/[0.05]"></div>
            <div class="mt-1.5 h-3 w-1/2 rounded bg-white/[0.04]"></div>
          </div>
        {/each}
      </div>
    {:else if displayRecommended.length > 0}
      <div
        bind:this={recRowEl}
        onwheel={(e) => handleRowWheel(e, recRowEl)}
        class="no-scrollbar flex gap-3.5 overflow-x-auto scroll-smooth pb-1"
      >
        {#each displayRecommended as pl (pl.id)}
          <div
            role="button"
            tabindex="0"
            onclick={() => tabsStore.openPlaylistTab(pl)}
            onkeydown={(e) => e.key === "Enter" && tabsStore.openPlaylistTab(pl)}
            class="group flex w-40 shrink-0 cursor-pointer flex-col rounded-2xl bg-white/[0.03] p-3 text-left transition-colors hover:bg-white/[0.07] sm:w-44"
          >
            <div class="relative mb-2.5 aspect-square w-full overflow-hidden rounded-xl">
              <PlaylistCover
                imageUrl={pl.imageUrl}
                mosaicUrls={pl.mosaicUrls}
                alt={pl.name}
                sizeClass="h-full w-full"
                roundedClass="rounded-xl"
                iconSize={26}
              />
              <button
                type="button"
                onclick={(e) => playPlaylistNow(e, pl)}
                class="absolute right-2 bottom-2 flex h-9 w-9 translate-y-1 items-center justify-center rounded-full bg-[#38d9e8] text-[#111214] opacity-0 shadow-lg transition-all duration-150 group-hover:translate-y-0 group-hover:opacity-100 hover:scale-105 hover:bg-[#5eead4]"
                title="Hemen Oynat"
                aria-label={`${pl.name} oynat`}
              >
                <Icon name="play" size={14} />
              </button>
            </div>
            <div class="truncate text-[13px] font-medium text-[#eceef2]">{pl.name}</div>
            <div class="mt-0.5 truncate text-[11.5px] text-[#7d828e]">
              {pl.ownerName && !/^[a-z0-9]{20,}$/i.test(pl.ownerName)
                ? pl.ownerName
                : pl.trackCount > 0
                  ? `${pl.trackCount} parça`
                  : "Önerilen Liste"}
            </div>
          </div>
        {/each}
      </div>
    {:else}
      <div class="rounded-2xl bg-white/[0.025] px-4 py-6 text-center text-xs text-[#7d828e]">
        Önerilen listeler hazırlanıyor...
      </div>
    {/if}
  </section>

  <!-- 3. Tüm Çalma Listelerin (Horizontal Carousel so Zen Mode has full library access) -->
  {#if spotifyStore.playlists.length > 0}
    <section>
      <div class="mb-3 flex items-center justify-between gap-2">
        <div>
          <h2 class="text-[14px] font-semibold tracking-tight text-[#eceef2]">
            Tüm Çalma Listelerin ({spotifyStore.playlists.length})
          </h2>
        </div>
        <div class="flex items-center gap-1">
          <button
            type="button"
            onclick={() => scrollRow(allRowEl, -1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.05] text-[#989da8] transition-colors hover:bg-white/[0.1] hover:text-white"
            aria-label="Sola kaydır"
          >
            <Icon name="chevron-left" size={14} />
          </button>
          <button
            type="button"
            onclick={() => scrollRow(allRowEl, 1)}
            class="flex h-7 w-7 items-center justify-center rounded-lg bg-white/[0.05] text-[#989da8] transition-colors hover:bg-white/[0.1] hover:text-white"
            aria-label="Sağa kaydır"
          >
            <Icon name="chevron-right" size={14} />
          </button>
        </div>
      </div>

      <div
        bind:this={allRowEl}
        onwheel={(e) => handleRowWheel(e, allRowEl)}
        class="no-scrollbar flex gap-2.5 overflow-x-auto scroll-smooth pb-1"
      >
        {#each spotifyStore.playlists as pl (pl.id)}
          <button
            type="button"
            onclick={() => tabsStore.openPlaylistTab(pl)}
            class="flex w-56 shrink-0 items-center gap-3 rounded-xl bg-white/[0.03] p-2.5 text-left transition-colors hover:bg-white/[0.07]"
          >
            <PlaylistCover
              imageUrl={pl.imageUrl}
              mosaicUrls={pl.mosaicUrls}
              alt={pl.name}
              sizeClass="h-11 w-11"
              iconSize={16}
            />
            <div class="min-w-0 flex-1">
              <div class="truncate text-[13px] font-medium text-[#eceef2]">{pl.name}</div>
              <div class="truncate text-[11.5px] text-[#7d828e]">{pl.trackCount} parça</div>
            </div>
          </button>
        {/each}
      </div>
    </section>
  {/if}
</div>
