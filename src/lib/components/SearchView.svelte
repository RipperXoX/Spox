<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { cachedCoverUrl } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import TrackList from "./TrackList.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import Icon from "./Icon.svelte";

  type SearchFilter = "all" | "tracks" | "artists" | "albums" | "playlists" | "profiles";
  const HISTORY_KEY = "spox:search-history:v1";

  let query = $state(spotifyStore.searchQuery);
  let filter = $state<SearchFilter>("all");
  let history = $state<string[]>(loadHistory());
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;

  function isProfileLink(raw: string): boolean {
    const trimmed = raw.trim();
    if (!trimmed) return false;
    return (
      /^spotify:user:[^\s/?#]+/i.test(trimmed) ||
      /(?:https?:\/\/)?open\.spotify\.com\/(?:intl-[a-z-]+\/)?user\/[^/?#\s]+/i.test(trimmed)
    );
  }

  $effect(() => {
    const storeQ = spotifyStore.searchQuery;
    untrack(() => {
      if (storeQ !== query.trim()) {
        query = storeQ;
      }
    });
  });

  onDestroy(() => {
    if (debounceTimer) clearTimeout(debounceTimer);
  });

  const baseFilters: { id: SearchFilter; label: string }[] = [
    { id: "all", label: "Tümü" },
    { id: "tracks", label: "Şarkılar" },
    { id: "playlists", label: "Çalma Listeleri" },
    { id: "artists", label: "Sanatçılar" },
    { id: "albums", label: "Albümler" },
  ];

  function loadHistory(): string[] {
    if (typeof localStorage === "undefined") return [];
    try {
      const raw = localStorage.getItem(HISTORY_KEY);
      return raw ? (JSON.parse(raw) as string[]).slice(0, 8) : [];
    } catch {
      return [];
    }
  }

  function recordHistory(q: string) {
    const trimmed = q.trim();
    if (trimmed.length < 2) return;
    history = [trimmed, ...history.filter((h) => h.toLowerCase() !== trimmed.toLowerCase())].slice(0, 8);
    try {
      localStorage.setItem(HISTORY_KEY, JSON.stringify(history));
    } catch {
      // ignore
    }
  }

  function clearHistory() {
    history = [];
    try {
      localStorage.removeItem(HISTORY_KEY);
    } catch {
      // ignore
    }
  }

  function runSearchNow(q: string) {
    if (debounceTimer) clearTimeout(debounceTimer);
    const trimmed = q.trim();
    if (!trimmed) {
      void spotifyStore.search("");
      return;
    }
    recordHistory(trimmed);
    void spotifyStore.search(trimmed);
  }

  function handleInput() {
    if (debounceTimer) clearTimeout(debounceTimer);
    const current = query.trim();
    if (!current) {
      void spotifyStore.search("");
      return;
    }
    if (current.length < 2) return;
    debounceTimer = setTimeout(() => {
      void spotifyStore.search(current);
    }, 320);
  }

  function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    runSearchNow(query);
  }

  const results = $derived(spotifyStore.searchResults);
  const isProfileQuery = $derived(isProfileLink(query));
  const profiles = $derived(isProfileQuery ? (results.profiles ?? []) : []);
  const visibleFilters = $derived(
    isProfileQuery || profiles.length > 0
      ? [...baseFilters, { id: "profiles" as const, label: "Profiller" }]
      : baseFilters
  );

  $effect(() => {
    if (filter === "profiles" && !isProfileQuery && profiles.length === 0) {
      filter = "all";
    }
  });

  // "Tümü" shows the songs first and a few of everything else below them.
  const TRACK_PREVIEW_COUNT = 5;
  const PREVIEW_COUNT = 6;
  const show = (kind: SearchFilter) => filter === "all" || filter === kind;
  const preview = <T,>(items: T[]): T[] =>
    filter === "all" ? items.slice(0, PREVIEW_COUNT) : items;

  const hasResults = $derived(
    results.tracks.length > 0 ||
      results.artists.length > 0 ||
      results.albums.length > 0 ||
      results.playlists.length > 0 ||
      profiles.length > 0
  );
</script>

<div class="flex min-h-0 flex-1 flex-col">
  <div class="mb-4 shrink-0">
    <h1 class="text-xl font-medium tracking-tight text-[#eceef2]">Ara</h1>
    <form onsubmit={handleSubmit} class="mt-3 flex gap-2">
      <div
        class="flex flex-1 items-center gap-2.5 rounded-xl bg-[#131418] px-3.5 py-2 ring-1 ring-white/[0.07] focus-within:ring-white/[0.18]"
      >
        <Icon name="search" size={15} class="text-[#727783]" />
        <input
          type="text"
          bind:value={query}
          oninput={handleInput}
          placeholder="Şarkı, sanatçı, albüm veya çalma listesi..."
          class="w-full bg-transparent text-[13px] text-[#eceef2] placeholder-[#656a75] outline-none"
        />
        {#if query}
          <button
            type="button"
            onclick={() => {
              if (debounceTimer) clearTimeout(debounceTimer);
              query = "";
              void spotifyStore.search("");
            }}
            class="flex h-5 w-5 items-center justify-center rounded-md text-[#787d89] hover:bg-white/[0.08] hover:text-white"
            aria-label="Temizle"
          >
            <Icon name="close" size={12} />
          </button>
        {/if}
      </div>
      <button
        type="submit"
        disabled={spotifyStore.searching}
        class="rounded-xl bg-[#eceef2] px-4 py-2 text-xs font-medium text-[#111214] transition-colors hover:bg-white disabled:opacity-50"
      >
        {spotifyStore.searching ? "Aranıyor..." : "Ara"}
      </button>
    </form>

    {#if spotifyStore.errorMessage}
      <div class="mt-3 rounded-xl bg-red-500/10 px-3.5 py-2 text-xs text-red-300 ring-1 ring-red-500/20">
        Arama sırasında bir hata oluştu: {spotifyStore.errorMessage}
      </div>
    {/if}

    {#if hasResults}
      <div class="mt-3 flex flex-wrap gap-1.5">
        {#each visibleFilters as f (f.id)}
          <button
            type="button"
            onclick={() => (filter = f.id)}
            class="rounded-full px-3 py-1 text-[11.5px] font-medium transition-colors {filter === f.id
              ? 'bg-[#eceef2] text-[#111214]'
              : 'bg-white/[0.06] text-[#c5c9d2] hover:bg-white/[0.11] hover:text-white'}"
          >
            {f.label}
          </button>
        {/each}
      </div>
    {/if}
  </div>

  {#if !query.trim() && !hasResults}
    <div class="spox-page-scroll min-h-0 flex-1 overflow-y-auto">
      {#if history.length > 0}
        <div class="mb-2 flex items-center justify-between">
          <span class="text-xs font-medium text-[#7d828e]">Son Aramalar</span>
          <button
            type="button"
            onclick={clearHistory}
            class="text-[11px] text-[#6d727e] hover:text-[#eceef2]"
          >
            Temizle
          </button>
        </div>
        <div class="flex flex-wrap gap-1.5">
          {#each history as item (item)}
            <button
              type="button"
              onclick={() => {
                query = item;
                runSearchNow(item);
              }}
              class="rounded-xl bg-white/[0.04] px-3 py-1.5 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.08] hover:text-white"
            >
              {item}
            </button>
          {/each}
        </div>
      {:else}
        <div class="rounded-xl bg-white/[0.02] px-6 py-10 text-center text-xs text-[#727783]">
          Şarkı, sanatçı, albüm veya çalma listesi aramak için yazmaya başla.
        </div>
      {/if}
    </div>
  {:else if spotifyStore.searching && !hasResults}
    <div class="flex flex-1 items-center justify-center text-xs text-[#757a86]">
      Aranıyor...
    </div>
  {:else if !hasResults}
    <div class="rounded-xl bg-white/[0.02] px-6 py-10 text-center text-xs text-[#727783]">
      “{query.trim()}” için sonuç bulunamadı.
    </div>
  {:else if filter === "tracks"}
    <TrackList tracks={results.tracks} emptyText="Parça bulunamadı." />
  {:else}
    <div class="spox-page-scroll min-h-0 flex-1 space-y-6 overflow-y-auto">
      {#if filter === "artists" && results.artists.length === 0}
        <div class="rounded-2xl bg-white/[0.025] px-5 py-10 text-center text-xs text-[#787d89]">
          Bu arama için eşleşen sanatçı bulunamadı.
        </div>
      {:else if filter === "albums" && results.albums.length === 0}
        <div class="rounded-2xl bg-white/[0.025] px-5 py-10 text-center text-xs text-[#787d89]">
          Bu arama için eşleşen albüm bulunamadı.
        </div>
      {:else if filter === "playlists" && results.playlists.length === 0}
        <div class="rounded-2xl bg-white/[0.025] px-5 py-10 text-center text-xs text-[#787d89]">
          Bu arama için eşleşen çalma listesi bulunamadı.
        </div>
      {:else if filter === "profiles" && profiles.length === 0}
        <div class="rounded-2xl bg-white/[0.025] px-5 py-10 text-center text-xs text-[#787d89]">
          Bu bağlantı için kullanıcı profili bulunamadı.
        </div>
      {/if}

      {#if show("profiles") && profiles.length > 0}
        <div>
          <h2 class="mb-2.5 text-xs font-medium text-[#7d828e]">Profiller</h2>
          <div class="grid gap-2 sm:grid-cols-3 lg:grid-cols-4">
            {#each profiles as person (person.uri)}
              <button
                type="button"
                onclick={() => tabsStore.openUserProfileTab({ id: person.uri, name: person.name })}
                class="flex items-center gap-3 rounded-xl bg-white/[0.03] p-2.5 text-left transition-colors hover:bg-white/[0.065]"
              >
                {#if person.imageUrl}
                  <img
                    src={cachedCoverUrl(person.imageUrl, 40)}
                    alt={person.name}
                    loading="lazy"
                    decoding="async"
                    class="h-10 w-10 shrink-0 rounded-full object-cover"
                  />
                {:else}
                  <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-white/[0.06] text-xs font-semibold text-[#5eead4]">
                    {person.name.slice(0, 1).toUpperCase()}
                  </div>
                {/if}
                <div class="min-w-0">
                  <div class="truncate text-xs font-medium text-[#eceef2]">{person.name}</div>
                  <div class="text-[11px] text-[#7d828e]">Profil</div>
                </div>
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {#if filter === "all" && results.tracks.length > 0}
        <div>
          <div class="mb-2 flex items-center justify-between">
            <h2 class="text-xs font-medium text-[#7d828e]">Şarkılar</h2>
            {#if results.tracks.length > TRACK_PREVIEW_COUNT}
              <button
                type="button"
                onclick={() => (filter = "tracks")}
                class="text-[11px] text-[#7d828e] transition-colors hover:text-[#eceef2]"
              >
                Tümünü gör ({results.tracks.length})
              </button>
            {/if}
          </div>
          <div class="flex h-[312px] flex-col">
            <TrackList
              tracks={results.tracks.slice(0, TRACK_PREVIEW_COUNT)}
              emptyText="Parça bulunamadı."
            />
          </div>
        </div>
      {/if}

      {#if show("playlists") && results.playlists.length > 0}
        <div>
          <h2 class="mb-2.5 text-xs font-medium text-[#7d828e]">Çalma Listeleri</h2>
          <div class="grid gap-2 sm:grid-cols-3">
            {#each preview(results.playlists) as pl (pl.id)}
              <button
                type="button"
                onclick={() => tabsStore.openPlaylistTab(pl)}
                class="flex items-center gap-3 rounded-xl bg-white/[0.03] p-2.5 text-left transition-colors hover:bg-white/[0.065]"
              >
                <PlaylistCover imageUrl={pl.imageUrl} mosaicUrls={pl.mosaicUrls} alt={pl.name} sizeClass="h-10 w-10" />
                <div class="min-w-0">
                  <div class="truncate text-xs font-medium text-[#eceef2]">{pl.name}</div>
                  <div class="truncate text-[11px] text-[#7d828e]">{pl.ownerName}</div>
                </div>
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {#if show("artists") && results.artists.length > 0}
        <div>
          <h2 class="mb-2.5 text-xs font-medium text-[#7d828e]">Sanatçılar</h2>
          <div class="grid gap-2 sm:grid-cols-3 lg:grid-cols-4">
            {#each preview(results.artists) as artist (artist.id)}
              <button
                type="button"
                onclick={() => tabsStore.openArtistTab(artist)}
                class="flex items-center gap-3 rounded-xl bg-white/[0.03] p-2.5 text-left transition-colors hover:bg-white/[0.065]"
                title="Sanatçı sayfasını aç"
              >
                {#if artist.imageUrl}
                  <img
                    src={cachedCoverUrl(artist.imageUrl, 40)}
                    alt={artist.name}
                    loading="lazy"
                    decoding="async"
                    class="h-10 w-10 shrink-0 rounded-full object-cover"
                  />
                {:else}
                  <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-white/[0.06] text-[#6d727e]">
                    <Icon name="music" size={14} />
                  </div>
                {/if}
                <div class="min-w-0">
                  <div class="truncate text-xs font-medium text-[#eceef2]">{artist.name}</div>
                  <div class="text-[11px] text-[#7d828e]">Sanatçı</div>
                </div>
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {#if show("albums") && results.albums.length > 0}
        <div>
          <h2 class="mb-2.5 text-xs font-medium text-[#7d828e]">Albümler</h2>
          <div class="grid gap-2 sm:grid-cols-3 lg:grid-cols-4">
            {#each preview(results.albums) as album (album.id)}
              <button
                type="button"
                onclick={() => tabsStore.openAlbumTab(album)}
                class="flex items-center gap-3 rounded-xl bg-white/[0.03] p-2.5 text-left transition-colors hover:bg-white/[0.065]"
                title="Albüm sayfasını aç"
              >
                <PlaylistCover imageUrl={album.imageUrl} alt={album.name} sizeClass="h-10 w-10" />
                <div class="min-w-0">
                  <div class="truncate text-xs font-medium text-[#eceef2]">{album.name}</div>
                  <div class="truncate text-[11px] text-[#7d828e]">
                    {album.artists.join(", ")}{album.releaseDate ? ` • ${album.releaseDate.slice(0, 4)}` : ""}
                  </div>
                </div>
              </button>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {/if}
</div>
