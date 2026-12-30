<script lang="ts">
  import { t } from "../i18n";
  import { itemMenu } from "../itemMenu.svelte";
  import { onDestroy, untrack } from "svelte";
  import { cachedCoverUrl } from "../ipc/commands";
  import { isSearchForPerson } from "../peopleMatch";
  import { hasSpotifyLink } from "../spotifyLink";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import BlendInvite from "./BlendInvite.svelte";
  import JamInvite from "./JamInvite.svelte";
  import LinkCard from "./LinkCard.svelte";
  import TrackList from "./TrackList.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import Icon from "./Icon.svelte";

  type SearchFilter = "all" | "tracks" | "artists" | "albums" | "playlists" | "profiles";
  const HISTORY_KEY = "spox:search-history:v1";

  let query = $state(spotifyStore.searchQuery);
  let filter = $state<SearchFilter>("all");
  let history = $state<string[]>(loadHistory());
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  let peopleTimer: ReturnType<typeof setTimeout> | null = null;
  let inputEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    const storeQ = spotifyStore.searchQuery;
    untrack(() => {
      if (storeQ !== query.trim()) query = storeQ;
    });
  });

  // Asked for by "Kişi Bul".
  $effect(() => {
    if (!appState.searchPeopleFirst) return;
    untrack(() => {
      appState.searchPeopleFirst = false;
      filter = "profiles";
      inputEl?.focus();
    });
  });

  onDestroy(() => {
    clearTimers();
  });

  function clearTimers() {
    if (debounceTimer) clearTimeout(debounceTimer);
    if (peopleTimer) clearTimeout(peopleTimer);
  }

  const filters: { id: SearchFilter; label: string }[] = [
    { id: "all", label: t("Tümü") },
    { id: "tracks", label: t("Şarkılar") },
    { id: "playlists", label: t("Çalma Listeleri") },
    { id: "artists", label: t("Sanatçılar") },
    { id: "albums", label: t("Albümler") },
    { id: "profiles", label: t("Profiller") },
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
    if (trimmed.length < 2 || hasSpotifyLink(trimmed)) return;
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
    clearTimers();
    const trimmed = q.trim();
    void spotifyStore.searchPeople(trimmed);
    if (trimmed) recordHistory(trimmed);
    void spotifyStore.search(trimmed);
  }

  function handleInput() {
    clearTimers();
    const current = query.trim();
    if (!current) {
      runSearchNow("");
      return;
    }
    if (current.length < 2) return;
    debounceTimer = setTimeout(() => void spotifyStore.search(current), 320);
    // People are a second request, so songs come first unless people were asked for.
    peopleTimer = setTimeout(
      () => void spotifyStore.searchPeople(current),
      filter === "profiles" ? 320 : 700
    );
  }

  function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    runSearchNow(query);
  }

  const results = $derived(spotifyStore.searchResults);
  /** Accounts have a readable name of their own or a long random one, which says nothing. */
  function personHandle(uri: string): string {
    const id = uri.split(":").pop() ?? "";
    return id.length > 0 && id.length <= 22 ? id : t("Profil");
  }

  const people = $derived(spotifyStore.people);
  const isLink = $derived(hasSpotifyLink(query));
  const peopleFirst = $derived(filter === "all" && isSearchForPerson(query, people, results));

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
      people.length > 0
  );
</script>

{#snippet peopleSection()}
  <div>
    <div class="mb-2.5 flex items-center justify-between">
      <h2 class="text-[17px] font-bold tracking-tight text-ink">{t("Profiller")}</h2>
      {#if filter === "all" && people.length > PREVIEW_COUNT}
        <button
          type="button"
          onclick={() => (filter = "profiles")}
          class="text-[11px] text-muted transition-colors hover:text-ink"
        >
          {t("Tümünü gör ({0})", people.length)}
        </button>
      {/if}
    </div>
    <div class="-mx-2.5 grid gap-1 sm:grid-cols-3 lg:grid-cols-4">
      {#each preview(people) as person (person.uri)}
        <button
          type="button"
          onclick={() => tabsStore.openUserProfileTab({ id: person.uri, name: person.name })}
          oncontextmenu={(e) => itemMenu.show(e, { kind: "user", uri: person.uri, name: person.name })}
          class="flex items-center gap-3 rounded-xl p-2.5 text-start transition-colors hover:bg-white/[0.06]"
        >
          {#if person.imageUrl}
            <img
              src={cachedCoverUrl(person.imageUrl, 40)}
              alt=""
              loading="lazy"
              decoding="async"
              class="h-10 w-10 shrink-0 rounded-full object-cover"
            />
          {:else}
            <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-white/[0.06] text-xs font-semibold text-accent-soft">
              {person.name.slice(0, 1).toUpperCase()}
            </div>
          {/if}
          <div class="min-w-0">
            <div dir="auto" class="truncate text-xs font-medium text-ink">{person.name}</div>
            <div dir="auto" class="truncate text-[11px] text-muted">
              {personHandle(person.uri)}
            </div>
          </div>
        </button>
      {/each}
    </div>
  </div>
{/snippet}

<div class="flex min-h-0 flex-1 flex-col">
  <div class="mb-4 shrink-0">
    <h1 class="text-2xl font-bold tracking-tight text-ink">{t("Ara")}</h1>
    <form onsubmit={handleSubmit} class="mt-3 flex gap-2">
      <div
        class="flex flex-1 items-center gap-2.5 rounded-xl bg-panel px-3.5 py-2 ring-1 ring-white/[0.07] focus-within:ring-white/[0.18]"
      >
        <Icon name="search" size={15} class="text-muted" />
        <input
          type="text"
          bind:this={inputEl}
          bind:value={query}
          oninput={handleInput}
          placeholder={filter === "profiles" ? t("Kişi adı, kullanıcı adı veya profil bağlantısı...") : t("Şarkı, sanatçı, liste, kişi veya Spotify bağlantısı...")}
          class="w-full bg-transparent text-[13px] text-ink placeholder-faint outline-none"
        />
        {#if query}
          <button
            type="button"
            onclick={() => {
              query = "";
              runSearchNow("");
              inputEl?.focus();
            }}
            class="flex h-5 w-5 items-center justify-center rounded-md text-muted hover:bg-white/[0.08] hover:text-white"
            aria-label={t("Temizle")}
          >
            <Icon name="close" size={12} />
          </button>
        {/if}
      </div>
      <button
        type="submit"
        disabled={spotifyStore.searching}
        class="rounded-xl bg-ink px-4 py-2 text-xs font-medium text-inverse transition-colors hover:bg-white disabled:opacity-50"
      >
        {spotifyStore.searching ? t("Aranıyor...") : t("Ara")}
      </button>
    </form>

    {#if spotifyStore.errorMessage}
      <div class="mt-3 rounded-xl bg-red-500/10 px-3.5 py-2 text-xs text-red-300 ring-1 ring-red-500/20">
        {isLink ? "" : t("Arama sırasında bir hata oluştu: ")}{spotifyStore.errorMessage}
      </div>
    {/if}

    {#if !isLink}
      <div class="mt-3 flex flex-wrap gap-1.5">
        {#each filters as f (f.id)}
          <button
            type="button"
            onclick={() => (filter = f.id)}
            aria-pressed={filter === f.id}
            class="rounded-full px-3 py-1 text-[11.5px] font-medium transition-colors {filter === f.id
              ? 'bg-ink text-inverse'
              : 'bg-white/[0.06] text-dim hover:bg-white/[0.11] hover:text-white'}"
          >
            {f.label}
          </button>
        {/each}
      </div>
    {/if}
  </div>

  {#if isLink}
    <div aria-live="polite">
      {#if spotifyStore.searchLink}
        {#if spotifyStore.searchLink.blend}
          <BlendInvite id={spotifyStore.searchLink.id} invitation={spotifyStore.searchLink.blend} />
        {:else if spotifyStore.searchLink.jam}
          <JamInvite token={spotifyStore.searchLink.id} jam={spotifyStore.searchLink.jam} />
        {:else}
          <LinkCard target={spotifyStore.searchLink} />
        {/if}
      {:else if !spotifyStore.errorMessage}
        <div class="h-[108px] animate-pulse rounded-2xl bg-white/[0.04]"></div>
      {/if}
    </div>
  {:else if !query.trim() && filter === "profiles"}
    <div class="flex flex-col items-center px-6 py-12 text-center">
      <Icon name="users" size={26} class="text-muted" />
      <p class="mt-3 text-[13px] font-medium text-ink">{t("Arkadaşlarını bul")}</p>
      <p class="mt-1 max-w-sm text-xs text-muted">
        {t("Profil adını yaz. Bulamazsan kullanıcı adını tam olarak gir ya da profil bağlantısını yapıştır.")}
      </p>
    </div>
  {:else if !query.trim() && !hasResults}
    <div class="spox-page-scroll min-h-0 flex-1 overflow-y-auto">
      {#if history.length > 0}
        <div class="mb-2 flex items-center justify-between">
          <span class="text-xs font-medium text-muted">{t("Son Aramalar")}</span>
          <button
            type="button"
            onclick={clearHistory}
            class="text-[11px] text-faint hover:text-ink"
          >
            {t("Temizle")}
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
              class="rounded-xl bg-white/[0.04] px-3 py-1.5 text-xs text-dim transition-colors hover:bg-white/[0.08] hover:text-white"
            >
              {item}
            </button>
          {/each}
        </div>
      {:else}
        <div class="px-6 py-10 text-center text-xs text-muted">
          {t("Aramak için yazmaya başla veya bir Spotify bağlantısı yapıştır.")}
        </div>
      {/if}
    </div>
  {:else if filter !== "profiles" && !hasResults && (spotifyStore.searching || (filter === "all" && spotifyStore.searchingPeople))}
    <div class="flex flex-1 items-center justify-center text-xs text-muted">
      {t("Aranıyor...")}
    </div>
  {:else if filter !== "profiles" && !hasResults}
    <div class="px-6 py-10 text-center text-xs text-muted">
      {t("“{0}” için sonuç bulunamadı.", query.trim())}
    </div>
  {:else if filter === "tracks"}
    <TrackList tracks={results.tracks} emptyText={t("Parça bulunamadı.")} />
  {:else}
    <div class="spox-page-scroll min-h-0 flex-1 space-y-6 overflow-y-auto">
      {#if filter === "artists" && results.artists.length === 0}
        <div class="px-5 py-10 text-center text-xs text-muted">
          {t("Bu arama için eşleşen sanatçı bulunamadı.")}
        </div>
      {:else if filter === "albums" && results.albums.length === 0}
        <div class="px-5 py-10 text-center text-xs text-muted">
          {t("Bu arama için eşleşen albüm bulunamadı.")}
        </div>
      {:else if filter === "playlists" && results.playlists.length === 0}
        <div class="px-5 py-10 text-center text-xs text-muted">
          {t("Bu arama için eşleşen çalma listesi bulunamadı.")}
        </div>
      {/if}

      {#if peopleFirst}
        {@render peopleSection()}
      {/if}

      {#if filter === "all" && results.tracks.length > 0}
        <div>
          <div class="mb-2 flex items-center justify-between">
            <h2 class="text-[17px] font-bold tracking-tight text-ink">{t("Şarkılar")}</h2>
            {#if results.tracks.length > TRACK_PREVIEW_COUNT}
              <button
                type="button"
                onclick={() => (filter = "tracks")}
                class="text-[11px] text-muted transition-colors hover:text-ink"
              >
                {t("Tümünü gör ({0})", results.tracks.length)}
              </button>
            {/if}
          </div>
          <div class="flex h-[312px] flex-col">
            <TrackList
              tracks={results.tracks.slice(0, TRACK_PREVIEW_COUNT)}
              emptyText={t("Parça bulunamadı.")}
            />
          </div>
        </div>
      {/if}

      {#if show("playlists") && results.playlists.length > 0}
        <div>
          <h2 class="mb-2.5 text-[17px] font-bold tracking-tight text-ink">{t("Çalma Listeleri")}</h2>
          <div class="-mx-2.5 grid gap-1 sm:grid-cols-3">
            {#each preview(results.playlists) as pl (pl.id)}
              <button
                type="button"
                onclick={() => tabsStore.openPlaylistTab(pl)}
                oncontextmenu={(e) => itemMenu.show(e, { ...pl, kind: "playlist" })}
                class="flex items-center gap-3 rounded-xl p-2.5 text-start transition-colors hover:bg-white/[0.06]"
              >
                <PlaylistCover playlistId={pl.id} imageUrl={pl.imageUrl} mosaicUrls={pl.mosaicUrls} alt={pl.name} sizeClass="h-10 w-10" />
                <div class="min-w-0">
                  <div dir="auto" class="truncate text-xs font-medium text-ink">{pl.name}</div>
                  <div dir="auto" class="truncate text-[11px] text-muted">{pl.ownerName}</div>
                </div>
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {#if show("artists") && results.artists.length > 0}
        <div>
          <h2 class="mb-2.5 text-[17px] font-bold tracking-tight text-ink">{t("Sanatçılar")}</h2>
          <div class="-mx-2.5 grid gap-1 sm:grid-cols-3 lg:grid-cols-4">
            {#each preview(results.artists) as artist (artist.id)}
              <button
                type="button"
                onclick={() => tabsStore.openArtistTab(artist)}
                oncontextmenu={(e) => itemMenu.show(e, { kind: "artist", uri: artist.uri, name: artist.name })}
                class="flex items-center gap-3 rounded-xl p-2.5 text-start transition-colors hover:bg-white/[0.06]"
                title={t("Sanatçı sayfasını aç")}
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
                  <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-white/[0.06] text-faint">
                    <Icon name="music" size={14} />
                  </div>
                {/if}
                <div class="min-w-0">
                  <div dir="auto" class="truncate text-xs font-medium text-ink">{artist.name}</div>
                  <div class="text-[11px] text-muted">{t("Sanatçı")}</div>
                </div>
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {#if show("albums") && results.albums.length > 0}
        <div>
          <h2 class="mb-2.5 text-[17px] font-bold tracking-tight text-ink">{t("Albümler")}</h2>
          <div class="-mx-2.5 grid gap-1 sm:grid-cols-3 lg:grid-cols-4">
            {#each preview(results.albums) as album (album.id)}
              <button
                type="button"
                onclick={() => tabsStore.openAlbumTab(album)}
                oncontextmenu={(e) => itemMenu.show(e, { kind: "album", uri: album.uri, name: album.name })}
                class="flex items-center gap-3 rounded-xl p-2.5 text-start transition-colors hover:bg-white/[0.06]"
                title={t("Albüm sayfasını aç")}
              >
                <PlaylistCover imageUrl={album.imageUrl} alt={album.name} sizeClass="h-10 w-10" />
                <div class="min-w-0">
                  <div dir="auto" class="truncate text-xs font-medium text-ink">{album.name}</div>
                  <div dir="auto" class="truncate text-[11px] text-muted">
                    {album.artists.join(", ")}{album.releaseDate ? ` • ${album.releaseDate.slice(0, 4)}` : ""}
                  </div>
                </div>
              </button>
            {/each}
          </div>
        </div>
      {/if}

      {#if filter === "profiles" && people.length === 0}
        {#if spotifyStore.searchingPeople}
          <div class="-mx-2.5 grid gap-1 sm:grid-cols-3 lg:grid-cols-4">
            {#each [1, 2, 3, 4, 5, 6, 7, 8] as i (i)}
              <div class="h-[60px] animate-pulse rounded-xl bg-white/[0.03]"></div>
            {/each}
          </div>
        {:else if spotifyStore.peopleError}
          <div class="rounded-xl bg-red-500/10 px-3.5 py-2 text-xs text-red-300 ring-1 ring-red-500/20">
            {spotifyStore.peopleError}
          </div>
        {:else}
          <div class="px-5 py-10 text-center text-xs text-muted">
            {t("“{0}” adında bir profil bulunamadı. Kullanıcı adını tam olarak yazmayı ya da profil bağlantısını yapıştırmayı dene.", query.trim())}
          </div>
        {/if}
      {:else if show("profiles") && people.length > 0 && !peopleFirst}
        {@render peopleSection()}
      {/if}
    </div>
  {/if}
</div>
