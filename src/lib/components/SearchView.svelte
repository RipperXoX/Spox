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
    { id: "artists", label: "Sanatçılar" },
    { id: "playlists", label: "Çalma Listeleri" },
    { id: "tracks", label: "Şarkılar" },
    { id: "albums", label: "Albümler" },
  ];

  function normTr(s: string): string {
    return s
      .replace(/[İIı]/g, "i")
      .replace(/[Öö]/g, "o")
      .replace(/[Üü]/g, "u")
      .replace(/[Şş]/g, "s")
      .replace(/[Ğğ]/g, "g")
      .replace(/[Çç]/g, "c")
      .toLowerCase()
      .trim();
  }

  function matchScore(candidate: string, qNorm: string): number {
    if (!qNorm) return 0;
    const c = normTr(candidate);
    if (c === qNorm) return 100;
    if (c.replace(/\s+/g, "") === qNorm.replace(/\s+/g, "")) return 95;
    if (c.startsWith(qNorm)) return 80;
    if (c.includes(qNorm)) return 60;
    return 10;
  }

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

  const hasResults = $derived(
    results.tracks.length > 0 ||
      results.artists.length > 0 ||
      results.albums.length > 0 ||
      results.playlists.length > 0 ||
      profiles.length > 0
  );

  type TopHit =
    | { kind: "profile"; item: (typeof profiles)[number] }
    | { kind: "artist"; item: (typeof results.artists)[number] }
    | { kind: "playlist"; item: (typeof results.playlists)[number] }
    | { kind: "album"; item: (typeof results.albums)[number] }
    | { kind: "track"; item: (typeof results.tracks)[number] };

  const topHit = $derived.by<TopHit | null>(() => {
    const qNorm = normTr(query);
    if (isProfileQuery && profiles[0]) {
      return { kind: "profile", item: profiles[0] };
    }
    const candidates: Array<{ score: number; hit: TopHit }> = [];
    if (results.artists[0]) {
      candidates.push({
        score: matchScore(results.artists[0].name, qNorm) + 6,
        hit: { kind: "artist", item: results.artists[0] },
      });
    }
    if (results.playlists[0]) {
      candidates.push({
        score: matchScore(results.playlists[0].name, qNorm) + 5,
        hit: { kind: "playlist", item: results.playlists[0] },
      });
    }
    if (results.albums[0]) {
      candidates.push({
        score: matchScore(results.albums[0].name, qNorm) + 1,
        hit: { kind: "album", item: results.albums[0] },
      });
    }
    if (results.tracks[0]) {
      candidates.push({
        score: matchScore(results.tracks[0].name, qNorm),
        hit: { kind: "track", item: results.tracks[0] },
      });
    }
    if (candidates.length === 0) return null;
    candidates.sort((a, b) => b.score - a.score);
    return candidates[0].hit;
  });

  type UnifiedRow =
    | { key: string; kind: "artist"; title: string; subtitle: string; badge: string; imageUrl?: string | null; round: true; onOpen: () => void }
    | { key: string; kind: "playlist"; title: string; subtitle: string; badge: string; imageUrl?: string | null; mosaicUrls?: string[]; round: false; onOpen: () => void }
    | { key: string; kind: "album"; title: string; subtitle: string; badge: string; imageUrl?: string | null; round: false; onOpen: () => void }
    | { key: string; kind: "profile"; title: string; subtitle: string; badge: string; imageUrl?: string | null; round: true; onOpen: () => void };

  const unifiedRows = $derived.by<UnifiedRow[]>(() => {
    const rows: UnifiedRow[] = [];
    const skipProfileUri = topHit?.kind === "profile" ? topHit.item.uri : null;
    const skipArtistId = topHit?.kind === "artist" ? topHit.item.id : null;
    const skipPlaylistId = topHit?.kind === "playlist" ? topHit.item.id : null;
    const skipAlbumId = topHit?.kind === "album" ? topHit.item.id : null;

    for (const artist of results.artists) {
      if (artist.id === skipArtistId) continue;
      rows.push({
        key: `artist:${artist.id}`,
        kind: "artist",
        title: artist.name,
        subtitle: "Sanatçı",
        badge: "Sanatçı",
        imageUrl: artist.imageUrl,
        round: true,
        onOpen: () => tabsStore.openArtistTab(artist),
      });
      if (rows.length >= 2) break;
    }

    for (const pl of results.playlists) {
      if (pl.id === skipPlaylistId) continue;
      rows.push({
        key: `playlist:${pl.id}`,
        kind: "playlist",
        title: pl.name,
        subtitle: `Çalma listesi • ${pl.ownerName}`,
        badge: "Çalma listesi",
        imageUrl: pl.imageUrl,
        mosaicUrls: pl.mosaicUrls,
        round: false,
        onOpen: () => tabsStore.openPlaylistTab(pl),
      });
      if (rows.filter((r) => r.kind === "playlist").length >= 3) break;
    }

    for (const album of results.albums) {
      if (album.id === skipAlbumId) continue;
      rows.push({
        key: `album:${album.id}`,
        kind: "album",
        title: album.name,
        subtitle: `Albüm • ${album.artists.join(", ")}`,
        badge: "Albüm",
        imageUrl: album.imageUrl,
        round: false,
        onOpen: () => tabsStore.openAlbumTab(album),
      });
      if (rows.filter((r) => r.kind === "album").length >= 2) break;
    }

    for (const person of profiles) {
      if (person.uri === skipProfileUri) continue;
      rows.push({
        key: `profile:${person.uri}`,
        kind: "profile",
        title: person.name,
        subtitle: "Profil",
        badge: "Profil",
        imageUrl: person.imageUrl,
        round: true,
        onOpen: () => tabsStore.openUserProfileTab({ id: person.uri, name: person.name }),
      });
      if (rows.filter((r) => r.kind === "profile").length >= 3) break;
    }

    return rows;
  });
</script>

<div class="flex min-h-0 flex-1 flex-col overflow-hidden">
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
    <div class="min-h-0 flex-1 overflow-y-auto">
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
    <div class="min-h-0 flex-1 space-y-6 overflow-y-auto pr-1">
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
      {#if filter === "all" && topHit}
        {@const hero = topHit}
        <button
          type="button"
          onclick={() => {
            if (hero.kind === "profile") {
              tabsStore.openUserProfileTab({ id: hero.item.uri, name: hero.item.name });
            } else if (hero.kind === "artist") {
              tabsStore.openArtistTab(hero.item);
            } else if (hero.kind === "playlist") {
              tabsStore.openPlaylistTab(hero.item);
            } else if (hero.kind === "album") {
              tabsStore.openAlbumTab(hero.item);
            } else {
              void spotifyStore.playTrack(hero.item);
            }
          }}
          class="group flex w-full items-center gap-4 rounded-2xl bg-white/[0.045] p-4 text-left ring-1 ring-white/[0.06] transition-colors hover:bg-white/[0.08]"
        >
          {#if hero.kind === "profile" || hero.kind === "artist"}
            {#if hero.item.imageUrl}
              <img
                src={cachedCoverUrl(hero.item.imageUrl)}
                alt={hero.item.name}
                class="h-16 w-16 shrink-0 rounded-full object-cover shadow-lg"
              />
            {:else}
              <div class="flex h-16 w-16 shrink-0 items-center justify-center rounded-full bg-white/[0.08] text-xl font-bold text-[#5eead4]">
                {hero.item.name.slice(0, 1).toUpperCase()}
              </div>
            {/if}
          {:else if hero.kind === "playlist"}
            <PlaylistCover
              imageUrl={hero.item.imageUrl}
              mosaicUrls={hero.item.mosaicUrls}
              alt={hero.item.name}
              sizeClass="h-16 w-16 shadow-lg"
              roundedClass="rounded-xl"
              iconSize={22}
            />
          {:else if hero.kind === "album"}
            <PlaylistCover
              imageUrl={hero.item.imageUrl}
              alt={hero.item.name}
              sizeClass="h-16 w-16 shadow-lg"
              roundedClass="rounded-xl"
              iconSize={22}
            />
          {:else}
            <PlaylistCover
              imageUrl={hero.item.albumImageUrl}
              alt={hero.item.name}
              sizeClass="h-16 w-16 shadow-lg"
              roundedClass="rounded-xl"
              iconSize={22}
            />
          {/if}

          <div class="min-w-0 flex-1">
            <div class="truncate text-lg font-bold tracking-tight text-[#eceef2]">
              {hero.item.name}
            </div>
            <div class="mt-0.5 truncate text-xs text-[#8e939f]">
              {#if hero.kind === "profile"}
                Profil
              {:else if hero.kind === "artist"}
                Sanatçı
              {:else if hero.kind === "playlist"}
                Çalma listesi • {hero.item.ownerName}
              {:else if hero.kind === "album"}
                Albüm • {hero.item.artists.join(", ")}
              {:else}
                Şarkı • {hero.item.artists.join(", ")}
              {/if}
            </div>
          </div>

          <span class="shrink-0 rounded-full px-3.5 py-1.5 text-xs font-medium text-[#d8dce3] ring-1 ring-white/[0.2] transition-colors group-hover:bg-white/[0.08] group-hover:text-white">
            {hero.kind === "track" ? "Oynat" : "Aç"}
          </span>
        </button>

        {#if unifiedRows.length > 0}
          <div class="space-y-1">
            {#each unifiedRows as row (row.key)}
              <button
                type="button"
                onclick={row.onOpen}
                class="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-white/[0.055]"
              >
                {#if row.round}
                  {#if row.imageUrl}
                    <img
                      src={cachedCoverUrl(row.imageUrl)}
                      alt={row.title}
                      loading="lazy"
                      decoding="async"
                      class="h-11 w-11 shrink-0 rounded-full object-cover"
                    />
                  {:else}
                    <div class="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-white/[0.07] text-sm font-semibold text-[#5eead4]">
                      {row.title.slice(0, 1).toUpperCase()}
                    </div>
                  {/if}
                {:else}
                  <PlaylistCover
                    imageUrl={row.imageUrl}
                    mosaicUrls={row.kind === "playlist" ? row.mosaicUrls : []}
                    alt={row.title}
                    sizeClass="h-11 w-11"
                    roundedClass="rounded-lg"
                    iconSize={16}
                  />
                {/if}
                <div class="min-w-0 flex-1">
                  <div class="truncate text-[13.5px] font-medium text-[#eceef2]">{row.title}</div>
                  <div class="truncate text-xs text-[#838894]">{row.subtitle}</div>
                </div>
                <span class="shrink-0 rounded-md bg-white/[0.06] px-2.5 py-1 text-[11px] text-[#b7bcc6]">
                  {row.badge}
                </span>
              </button>
            {/each}
          </div>
        {/if}
      {/if}

      {#if filter === "artists" && results.artists.length > 0}
        <div>
          <h2 class="mb-2.5 text-xs font-medium text-[#7d828e]">Sanatçılar</h2>
          <div class="grid gap-2 sm:grid-cols-3 lg:grid-cols-4">
            {#each results.artists as artist (artist.id)}
              <button
                type="button"
                onclick={() => tabsStore.openArtistTab(artist)}
                class="flex items-center gap-3 rounded-xl bg-white/[0.03] p-2.5 text-left transition-colors hover:bg-white/[0.065]"
                title="Sanatçı sayfasını aç"
              >
                {#if artist.imageUrl}
                  <img
                    src={cachedCoverUrl(artist.imageUrl)}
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

      {#if filter === "albums" && results.albums.length > 0}
        <div>
          <h2 class="mb-2.5 text-xs font-medium text-[#7d828e]">Albümler</h2>
          <div class="grid gap-2 sm:grid-cols-3 lg:grid-cols-4">
            {#each results.albums as album (album.id)}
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

      {#if filter === "playlists" && results.playlists.length > 0}
        <div>
          <h2 class="mb-2.5 text-xs font-medium text-[#7d828e]">Çalma Listeleri</h2>
          <div class="grid gap-2 sm:grid-cols-3">
            {#each results.playlists as pl (pl.id)}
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

      {#if filter === "profiles" && profiles.length > 0}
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
                    src={cachedCoverUrl(person.imageUrl)}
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
        <div class="flex h-96 flex-col">
          <h2 class="mb-2 text-xs font-medium text-[#7d828e]">Parçalar</h2>
          <TrackList tracks={results.tracks} emptyText="Parça bulunamadı." />
        </div>
      {/if}
    </div>
  {/if}
</div>
