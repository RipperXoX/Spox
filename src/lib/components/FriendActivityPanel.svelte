<script module lang="ts">
  import { itemMenu } from "../itemMenu.svelte";
  import type { FriendActivityItem } from "../ipc/commands";

  let memFriends: FriendActivityItem[] = [];
  let memFriendsLoadedAt = 0;
  let memFriendsUserId: string | null = null;
</script>

<script lang="ts">
  import { locale, onward, t } from "../i18n";
  import { onMount, untrack } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import {
    cachedCoverUrl,
    extractCoverTint,
    getFriendActivity,
    isTauriRuntime,
    type CoverTint,
    type TrackItem,
  } from "../ipc/commands";
  import { errorMessage } from "../errorMessage";
  import { alongStore } from "../stores/along.svelte";
  import { appState } from "../stores/app.svelte";
  import { look } from "../stores/look.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon from "./Icon.svelte";

  /** In a low and wide place the friends stand in one line. */
  let { strip = false }: { strip?: boolean } = $props();

  /// A line of friends has as much room as the panel is high: first the heading goes, then the
  /// buttons move next to the song.
  const CARD_PX = 134;
  const HEADING_PX = 36;
  let height = $state(0);
  const noHeading = $derived(strip && height > 0 && height < CARD_PX + HEADING_PX);
  const flatCards = $derived(strip && height > 0 && height < CARD_PX);

  let loading = $state(false);
  let items = $state<FriendActivityItem[]>(memFriends);
  let error = $state<string | null>(null);

  async function refresh(force = false) {
    if (!spotifyStore.isAuthenticated) return;
    const uid = spotifyStore.user?.id ?? null;
    if (memFriendsUserId && uid && memFriendsUserId !== uid) {
      memFriends = [];
      memFriendsLoadedAt = 0;
      items = [];
    }
    memFriendsUserId = uid;
    if (!force && memFriendsLoadedAt > 0 && Date.now() - memFriendsLoadedAt < 45_000) {
      return;
    }
    loading = true;
    try {
      items = memFriends = await getFriendActivity();
      error = null;
      memFriendsLoadedAt = Date.now();
    } catch (err) {
      error = errorMessage(err);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void refresh();
    let disposed = false;
    let unlisten: (() => void) | null = null;
    if (isTauriRuntime()) {
      void listen("spox://friend-activity", () => {
        if (!disposed && spotifyStore.isAuthenticated) {
          void refresh(true);
        }
      }).then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      });
    }
    const id = setInterval(() => {
      if (!document.hidden && spotifyStore.isAuthenticated) {
        void refresh(true);
      }
    }, 60000);
    return () => {
      disposed = true;
      clearInterval(id);
      unlisten?.();
    };
  });

  const live = $derived(items.filter((item) => item.isPlaying));
  const earlier = $derived(items.filter((item) => !item.isPlaying));

  /// The colour of each cover that is playing now, by its address.
  let tints = $state<Record<string, CoverTint | null>>({});

  $effect(() => {
    if (appState.calm || !appState.ambientTintEnabled) return;
    for (const { trackImageUrl: url } of live) {
      if (!url || url in untrack(() => tints)) continue;
      void extractCoverTint(url)
        .catch(() => null)
        .then((tint) => (tints[url] = tint));
    }
  });

  function cardColor(url: string | null): string | null {
    const tint = url && !appState.calm && appState.ambientTintEnabled ? tints[url] : null;
    return tint ? `rgba(${tint.r}, ${tint.g}, ${tint.b}, 0.22)` : null;
  }

  /// Whose song is shown below the faces.
  let chosenUri = $state<string | null>(null);
  const chosen = $derived(items.find((item) => item.userUri === chosenUri) ?? items[0]);

  function ringColor(url: string | null): string {
    const tint = url && !appState.calm ? tints[url] : null;
    return tint ? `rgb(${tint.r}, ${tint.g}, ${tint.b})` : "var(--spox-accent)";
  }

  function ago(tsMs: number): string {
    if (!tsMs) return "";
    const minutes = Math.max(1, Math.floor((Date.now() - tsMs) / 60_000));
    if (minutes < 60) return t("{0} dk önce", minutes);
    if (minutes < 1440) return t("{0} sa önce", Math.floor(minutes / 60));
    if (minutes < 2880) return t("dün");
    return t("{0} gün önce", Math.floor(minutes / 1440));
  }

  function songOf(item: FriendActivityItem): TrackItem {
    return {
      id: item.trackUri.slice(item.trackUri.lastIndexOf(":") + 1),
      uri: item.trackUri,
      name: item.trackName,
      artists: item.artistName ? [item.artistName] : [],
      artistUris: item.artistUri ? [item.artistUri] : [],
      albumName: item.albumName,
      albumUri: item.albumUri,
      albumImageUrl: item.trackImageUrl,
      durationMs: 0,
      explicit: false,
    };
  }

  function openFriend(item: FriendActivityItem) {
    tabsStore.openUserProfileTab({ id: item.userUri, name: item.userName });
  }

  function openContext(uri: string, name: string) {
    const id = uri.slice(uri.lastIndexOf(":") + 1);
    if (uri.startsWith("spotify:album:")) tabsStore.openAlbumTab({ uri, name });
    else if (uri.startsWith("spotify:artist:")) tabsStore.openArtistTab({ id, uri, name });
    else if (uri.startsWith("spotify:playlist:")) tabsStore.openPlaylistTab({ id, uri, name });
  }
</script>

<!-- The friend, with the cover on the corner. The cover plays the song. -->
{#snippet art(item: FriendActivityItem, size: number, cover: number)}
  {@const out = 4}
  <div class="relative shrink-0" style={`width: ${size}px; height: ${size}px`}>
    <button
      type="button"
      onclick={() => openFriend(item)}
      class="flex rounded-full outline-none focus-visible:ring-2 focus-visible:ring-accent"
      style="font-size: {size / 2.6}px"
      title={t("{0} profilini aç", item.userName)}
      aria-label={t("{0} profilini aç", item.userName)}
    >
      {@render face(item, size)}
    </button>
    <button
      type="button"
      onclick={() => void spotifyStore.playTrack(songOf(item))}
      oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track: songOf(item) })}
      class="group/play absolute overflow-hidden rounded-[7px] bg-track text-muted outline-none focus-visible:ring-2 focus-visible:ring-accent"
      style={`width: ${cover}px; height: ${cover}px; right: ${-out}px; bottom: ${-out}px`}
      title={t("Bu parçayı çal")}
      aria-label={t("{0} şarkısını çal", item.trackName)}
    >
      {#if item.trackImageUrl}
        <img
          src={cachedCoverUrl(item.trackImageUrl, cover)}
          alt=""
          loading="lazy"
          decoding="async"
          class="h-full w-full object-cover"
        />
      {:else}
        <span class="flex h-full w-full items-center justify-center"><Icon name="music" size={cover / 2} /></span>
      {/if}
      <span
        class="absolute inset-0 flex items-center justify-center bg-black/50 opacity-0 transition-opacity group-hover/play:opacity-100 group-focus-visible/play:opacity-100"
        style="color: #fff"
      >
        <Icon name="play" size={cover / 2.4} />
      </span>
    </button>
  </div>
{/snippet}

{#snippet songName(item: FriendActivityItem, look: string)}
  <button
    type="button"
    dir="auto"
    onclick={() => void spotifyStore.playTrack(songOf(item))}
    oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track: songOf(item) })}
    class="block max-w-full text-start hover:underline {look}"
    title={item.trackName}
  >
    {item.trackName}
  </button>
{/snippet}

{#snippet friendName(item: FriendActivityItem)}
  <button
    type="button"
    onclick={() => openFriend(item)}
    dir="auto"
    class="min-w-0 truncate text-[13px] font-semibold text-ink hover:underline"
  >
    {item.userName}
  </button>
{/snippet}

<!-- Where the song is played from. -->
{#snippet source(item: FriendActivityItem)}
  {#if /^spotify:(album|artist|playlist):/.test(item.contextUri ?? "")}
    <button
      type="button"
      onclick={() => openContext(item.contextUri!, item.contextName!)}
      dir="auto"
      class="min-w-0 truncate hover:text-ink hover:underline"
      title={t("{0} içinden çalıyor", item.contextName)}
    >
      {item.contextName}
    </button>
  {:else}
    <span dir="auto" class="min-w-0 truncate">{item.contextName}</span>
  {/if}
{/snippet}

{#snippet queueButton(item: FriendActivityItem, look: string)}
  <button
    type="button"
    onclick={() => void spotifyStore.enqueueTracks([songOf(item)])}
    class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-dim transition hover:bg-white/[0.1] hover:text-white {look}"
    title={t("Sıraya ekle")}
    aria-label={t("{0} şarkısını sıraya ekle", item.trackName)}
  >
    <Icon name="queue" size={14} />
  </button>
{/snippet}

{#snippet alongButton(item: FriendActivityItem)}
  {@const on = alongStore.current?.userUri === item.userUri}
  <button
    type="button"
    disabled={alongStore.starting !== null}
    onclick={() => void (on ? alongStore.stop() : alongStore.start(item.userUri))}
    class="h-7 shrink-0 rounded-lg px-2.5 text-[11.5px] font-medium transition-colors disabled:opacity-60 {on
      ? 'bg-accent/20 text-ink hover:bg-accent/30'
      : 'bg-white/[0.08] text-ink hover:bg-white/[0.14]'}"
    title={on
      ? t("Birlikte dinlemeyi bırak")
      : t("{0} hangi şarkıya geçerse sende de o çalar. Ona bildirim gitmez.", item.userName)}
  >
    {alongStore.starting === item.userUri ? t("Bağlanıyor...") : on ? t("Bırak") : t("Eşlik et")}
  </button>
{/snippet}

{#snippet card(item: FriendActivityItem, oneLine = false)}
  {@const color = item.isPlaying ? cardColor(item.trackImageUrl) : null}
  <div class="rounded-2xl p-3 @max-[250px]/part:p-2.5 transition-colors duration-500 {color ? '' : 'bg-white/[0.05]'}" style:background-color={color}>
    <div class="flex items-center gap-4 @max-[250px]/part:gap-3">
      {@render art(item, 54, 26)}
      <div class="min-w-0 flex-1">
        <div class="flex items-center gap-2">
          {@render friendName(item)}
          {#if item.isPlaying}
            <span class="spox-live-bars" role="img" aria-label={t("Şu an dinliyor")}><i></i><i></i><i></i></span>
          {:else}
            <span class="shrink-0 text-[11px] text-mid @max-[250px]/part:hidden">{ago(item.timestampMs)}</span>
          {/if}
        </div>
        {@render songName(item, `mt-1 text-[13px] leading-snug text-ink ${oneLine ? "truncate" : "line-clamp-2"}`)}
        <div dir="auto" class="mt-0.5 truncate text-[11.5px] text-dim" title={item.artistName}>{item.artistName}</div>
      </div>
    </div>
    <div class="mt-3 flex h-7 items-center gap-1.5 text-[11.5px] text-dim">
      {#if item.contextName}
        <span class="flex min-w-0 items-center gap-1.5 @max-[250px]/part:hidden">
          <Icon name="disc" size={13} class="shrink-0" />
          {@render source(item)}
        </span>
      {/if}
      <span class="flex-1"></span>
      {#if item.isPlaying}{@render alongButton(item)}{/if}
      {@render queueButton(item, "-me-1")}
    </div>
  </div>
{/snippet}

<!-- For a line that is too low for the card. -->
{#snippet flatCard(item: FriendActivityItem)}
  {@const color = item.isPlaying ? cardColor(item.trackImageUrl) : null}
  {@const slim = height < 72}
  <div
    class="flex h-full max-h-20 items-center gap-3.5 rounded-2xl px-3 transition-colors duration-500 {color ? '' : 'bg-white/[0.05]'}"
    style:background-color={color}
  >
    {@render art(item, slim ? 32 : 46, slim ? 16 : 22)}
    <div class="min-w-0 flex-1">
      <div class="flex items-center gap-2">
        {@render friendName(item)}
        {#if item.isPlaying}
          <span class="spox-live-bars" role="img" aria-label={t("Şu an dinliyor")}><i></i><i></i><i></i></span>
        {:else}
          <span class="shrink-0 text-[11px] text-mid">{ago(item.timestampMs)}</span>
        {/if}
      </div>
      {@render songName(item, "truncate text-[12.5px] text-soft")}
      {#if !slim}
        <div dir="auto" class="truncate text-[11.5px] text-dim" title={item.artistName}>{item.artistName}</div>
      {/if}
    </div>
    {#if item.isPlaying}{@render alongButton(item)}{:else}{@render queueButton(item, "-me-1")}{/if}
  </div>
{/snippet}

{#snippet face(item: FriendActivityItem, size: number)}
  <span class="relative shrink-0" style="width: {size}px; height: {size}px;">
    {#if item.isPlaying}
      <span class="spox-ring absolute -inset-1 rounded-full border-2" style="border-color: {ringColor(item.trackImageUrl)};"></span>
    {/if}
    <span class="relative flex h-full w-full items-center justify-center overflow-hidden rounded-full bg-track font-semibold text-soft {item.isPlaying ? '' : 'opacity-60'}">
      {#if item.userImageUrl}
        <img src={cachedCoverUrl(item.userImageUrl, size)} alt="" loading="lazy" decoding="async" class="h-full w-full object-cover" />
      {:else}
        {item.userName.slice(0, 1).toLocaleUpperCase(locale)}
      {/if}
    </span>
  </span>
{/snippet}

{#snippet heading(text: string)}
  <h3 class="min-w-0 truncate text-[13px] font-semibold text-ink">{text}</h3>
{/snippet}

<div bind:clientHeight={height} class="flex min-h-0 flex-1 flex-col">
  {#if items.length === 0}
    {#if loading}
      <div class="flex flex-1 items-center justify-center text-xs text-muted">
        {t("Arkadaş etkinliği yükleniyor...")}
      </div>
    {:else}
      <div class="flex flex-1 flex-col items-center justify-center gap-3 px-3 text-center">
        <div class="flex h-12 w-12 items-center justify-center rounded-full bg-white/[0.06] text-mid">
          <Icon name="users" size={20} />
        </div>
        <div class="text-[13px] font-semibold text-ink">
          {error ? t("Etkinlik alınamadı") : t("Şu an paylaşan yok")}
        </div>
        <p class="text-[11.5px] leading-relaxed text-mid">
          {error ??
            t("Takip ettiğin kişiler Spotify ayarlarından dinleme etkinliğini paylaşırsa burada canlı görünür.")}
        </p>
        <button
          type="button"
          onclick={() => void refresh(true)}
          class="rounded-xl bg-white/[0.06] px-3 py-1.5 text-[11.5px] text-soft transition-colors hover:bg-white/[0.1]"
        >
          {t("Tekrar dene")}
        </button>
      </div>
    {/if}
  {:else}
    {#if !noHeading}
    <div class="mb-2 flex h-7 shrink-0 items-center justify-between">
      {@render heading(live.length > 0 ? t("Şimdi dinliyor") : t("Son dinledikleri"))}
      <button
          type="button"
          onclick={() => void refresh(true)}
          disabled={loading}
          class="-me-1.5 flex h-7 w-7 items-center justify-center rounded-lg text-mid transition-colors hover:bg-white/[0.06] hover:text-ink"
          title={t("Yenile")}
          aria-label={t("Arkadaş etkinliğini yenile")}
        >
          <span class={loading ? "animate-spin" : ""}><Icon name="refresh" size={13} /></span>
        </button>
    </div>
    {/if}

    {#if strip}
      <ul
        onwheel={(e) => {
          if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
          e.preventDefault();
          e.currentTarget.scrollLeft += e.deltaY * onward;
        }}
        class="no-scrollbar spox-scroll-x-mask flex min-h-0 flex-1 gap-3 overflow-x-auto overflow-y-hidden pe-8"
      >
        {#each items as item (item.userUri)}
          <li class="w-72 shrink-0">{#if flatCards}{@render flatCard(item)}{:else}{@render card(item, true)}{/if}</li>
        {/each}
      </ul>
    {:else if look.views.friends === "faces"}
      <div class="no-scrollbar spox-fade-end min-h-0 flex-1 overflow-y-auto pt-2 pb-6">
        <ul class="grid grid-cols-[repeat(auto-fill,minmax(76px,1fr))] gap-x-2 gap-y-4">
          {#each items as item (item.userUri)}
            {@const on = item === chosen}
            <li class="min-w-0">
              <button
                type="button"
                aria-pressed={on}
                onclick={() => (chosenUri = item.userUri)}
                class="group flex w-full flex-col items-center gap-2 text-[17px] transition-transform active:scale-95"
              >
                {@render face(item, 54)}
                <span dir="auto" class="max-w-full truncate text-[12px] {on ? 'font-semibold text-ink' : 'text-mid group-hover:text-ink'}">
                  {item.userName}
                </span>
              </button>
            </li>
          {/each}
        </ul>
      </div>
      {#if chosen}
        {#key chosen.userUri}
          <div class="spox-view-enter mt-3 shrink-0">{@render card(chosen)}</div>
        {/key}
      {/if}
    {:else if look.views.friends === "rows"}
      <ul class="no-scrollbar spox-fade-end -mx-2 min-h-0 flex-1 overflow-x-hidden overflow-y-auto pb-6">
        {#each items as item (item.userUri)}
          <li class="group relative flex h-12 items-center gap-3 rounded-xl px-2 text-[12px] transition-colors hover:bg-white/[0.05]">
            <button type="button" onclick={() => openFriend(item)} class="flex" title={t("{0} profilini aç", item.userName)} aria-label={t("{0} profilini aç", item.userName)}>
              {@render face(item, 26)}
            </button>
            <span dir="auto" class="w-[34%] shrink-0 truncate @max-[250px]/part:w-[42%] text-[12.5px] {item.isPlaying ? 'font-semibold text-ink' : 'text-dim'}">{item.userName}</span>
            <span class="min-w-0 flex-1">
              {@render songName(item, "truncate text-soft")}
              {#if item.contextName}
                <span class="flex text-[11px] text-mid">{@render source(item)}</span>
              {/if}
            </span>
            {#if item.isPlaying}
              <span class="spox-live-bars shrink-0 group-focus-within:hidden group-hover:hidden" role="img" aria-label={t("Şu an dinliyor")}><i></i><i></i><i></i></span>
            {:else}
              <span class="shrink-0 text-[11px] text-muted group-focus-within:hidden group-hover:hidden @max-[250px]/part:hidden">{ago(item.timestampMs)}</span>
            {/if}
            <span class="hidden shrink-0 items-center gap-0.5 group-focus-within:flex group-hover:flex">
              {#if item.isPlaying}{@render alongButton(item)}{/if}
              {@render queueButton(item, "")}
            </span>
          </li>
        {/each}
      </ul>
    {:else}
    <div class="no-scrollbar spox-fade-end -mx-2 min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-2 pb-6">
      {#if live.length > 0}
        <ul class="space-y-2">
          {#each live as item (item.userUri)}
            <li>{@render card(item)}</li>
          {/each}
        </ul>
        {#if earlier.length > 0}
          <div class="mt-5 mb-1">{@render heading(t("Son dinledikleri"))}</div>
        {/if}
      {/if}

      <ul class="-mx-2">
        {#each earlier as item (item.userUri)}
          <li
            class="group relative flex items-center gap-4 rounded-xl px-2 py-2.5 @max-[250px]/part:gap-3 transition-colors hover:bg-white/[0.05]"
          >
            {@render art(item, 42, 22)}
            <div class="min-w-0 flex-1">
              <div class="flex items-baseline justify-between gap-2">
                {@render friendName(item)}
                <span class="shrink-0 text-[11px] text-mid @max-[250px]/part:hidden">{ago(item.timestampMs)}</span>
              </div>
              <div class="transition-[padding] duration-150 group-focus-within:pe-8 group-hover:pe-8">
                {@render songName(item, "mt-0.5 truncate text-[12.5px] text-soft")}
                <div class="flex gap-1 text-[11.5px] text-mid">
                  <span dir="auto" class="shrink-0 truncate @max-[250px]/part:max-w-full {item.contextName ? 'max-w-[60%]' : 'max-w-full'}" title={item.artistName}>
                    {item.artistName}
                  </span>
                  {#if item.contextName && item.contextName !== item.artistName}
                    <span class="flex min-w-0 gap-1 @max-[250px]/part:hidden">
                      <span aria-hidden="true">·</span>
                      {@render source(item)}
                    </span>
                  {/if}
                </div>
              </div>
            </div>
            {@render queueButton(
              item,
              "absolute end-1.5 bottom-2.5 opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
            )}
          </li>
        {/each}
      </ul>

      <p class="pt-3 text-center text-[11px] leading-relaxed text-mid">
        {error
          ? t("Yenilenemedi: {0}", error)
          : t("Yalnızca dinleme etkinliğini paylaşan kişiler görünür.")}
      </p>
    </div>
    {/if}
  {/if}
</div>
