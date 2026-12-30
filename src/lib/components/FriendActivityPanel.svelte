<script module lang="ts">
  import { itemMenu } from "../itemMenu.svelte";
  import type { FriendActivityItem } from "../ipc/commands";

  let memFriends: FriendActivityItem[] = [];
  let memFriendsLoadedAt = 0;
  let memFriendsUserId: string | null = null;
</script>

<script lang="ts">
  import { locale, t } from "../i18n";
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
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon from "./Icon.svelte";
  import JamMenu from "./JamMenu.svelte";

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

<!-- The cover, which plays the song, with the friend's picture on its corner. -->
{#snippet art(item: FriendActivityItem, size: number, face: number)}
  {@const out = 5}
  {@const middle = size + out - face / 2}
  {@const hole = `radial-gradient(circle at ${middle}px ${middle}px, transparent ${face / 2 + 2}px, black ${face / 2 + 2.5}px)`}
  <div class="relative shrink-0" style={`width: ${size}px; height: ${size}px`}>
    <button
      type="button"
      onclick={() => void spotifyStore.playTrack(songOf(item))}
      oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track: songOf(item) })}
      class="group/play relative block h-full w-full overflow-hidden rounded-xl bg-white/[0.06] text-muted outline-none"
      style={`mask-image: ${hole}; -webkit-mask-image: ${hole}`}
      title={t("Bu parçayı çal")}
      aria-label={t("{0} şarkısını çal", item.trackName)}
    >
      {#if item.trackImageUrl}
        <img
          src={cachedCoverUrl(item.trackImageUrl, size)}
          alt=""
          loading="lazy"
          decoding="async"
          class="h-full w-full object-cover"
        />
      {:else}
        <span class="flex h-full w-full items-center justify-center"><Icon name="music" size={size / 3} /></span>
      {/if}
      <span
        class="absolute inset-0 flex items-center justify-center bg-black/50 opacity-0 transition-opacity group-hover/play:opacity-100 group-focus-visible/play:opacity-100"
        style="color: #fff"
      >
        <Icon name="play" size={size / 3} />
      </span>
    </button>
    <button
      type="button"
      onclick={() => openFriend(item)}
      class="absolute overflow-hidden rounded-full bg-track outline-none focus-visible:ring-2 focus-visible:ring-accent"
      style={`width: ${face}px; height: ${face}px; right: ${-out}px; bottom: ${-out}px`}
      title={t("{0} profilini aç", item.userName)}
      aria-label={t("{0} profilini aç", item.userName)}
    >
      {#if item.userImageUrl}
        <img
          src={cachedCoverUrl(item.userImageUrl, face)}
          alt=""
          loading="lazy"
          decoding="async"
          class="h-full w-full object-cover"
        />
      {:else}
        <span class="flex h-full w-full items-center justify-center text-[11px] font-semibold text-soft">
          {item.userName.slice(0, 1).toLocaleUpperCase(locale)}
        </span>
      {/if}
    </button>
  </div>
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

{#snippet heading(text: string)}
  <h3 class="text-[13px] font-semibold text-ink">{text}</h3>
{/snippet}

<div class="flex min-h-0 flex-1 flex-col">
  {#if items.length === 0}
    <div class="flex h-7 shrink-0 justify-end"><JamMenu /></div>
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
    <div class="mb-2 flex h-7 shrink-0 items-center justify-between">
      {@render heading(live.length > 0 ? t("Şimdi dinliyor") : t("Son dinledikleri"))}
      <div class="-me-1.5 flex items-center gap-1">
        <JamMenu />
        <button
          type="button"
          onclick={() => void refresh(true)}
          disabled={loading}
          class="flex h-7 w-7 items-center justify-center rounded-lg text-mid transition-colors hover:bg-white/[0.06] hover:text-ink"
          title={t("Yenile")}
          aria-label={t("Arkadaş etkinliğini yenile")}
        >
          <span class={loading ? "animate-spin" : ""}><Icon name="refresh" size={13} /></span>
        </button>
      </div>
    </div>

    <div class="no-scrollbar -mx-2 min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-2 pb-2">
      {#if live.length > 0}
        <ul class="space-y-2">
          {#each live as item (item.userUri)}
            {@const color = cardColor(item.trackImageUrl)}
            <li
              class="rounded-2xl p-3 transition-colors duration-500 {color ? '' : 'bg-white/[0.05]'}"
              style:background-color={color}
            >
              <div class="flex items-center gap-4">
                {@render art(item, 68, 30)}
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2">
                    {@render friendName(item)}
                    <span class="spox-live-bars" role="img" aria-label={t("Şu an dinliyor")}><i></i><i></i><i></i></span>
                  </div>
                  <div dir="auto" class="mt-1 truncate text-[13px] text-ink" title={item.trackName}>{item.trackName}</div>
                  <div dir="auto" class="mt-0.5 truncate text-[11.5px] text-dim" title={item.artistName}>{item.artistName}</div>
                </div>
              </div>
              <div class="mt-3 flex h-7 items-center gap-1.5 text-[11.5px] text-dim">
                {#if item.contextName}
                  <Icon name="disc" size={13} class="shrink-0" />
                  {@render source(item)}
                {/if}
                <span class="flex-1"></span>
                {@render alongButton(item)}
                {@render queueButton(item, "-me-1")}
              </div>
            </li>
          {/each}
        </ul>
        {#if earlier.length > 0}
          <div class="mt-5 mb-1">{@render heading(t("Son dinledikleri"))}</div>
        {/if}
      {/if}

      <ul class="-mx-2">
        {#each earlier as item (item.userUri)}
          <li
            class="group relative flex items-center gap-4 rounded-xl px-2 py-2.5 transition-colors hover:bg-white/[0.05]"
          >
            {@render art(item, 48, 24)}
            <div class="min-w-0 flex-1">
              <div class="flex items-baseline justify-between gap-2">
                {@render friendName(item)}
                <span class="shrink-0 text-[11px] text-mid">{ago(item.timestampMs)}</span>
              </div>
              <div class="transition-[padding] duration-150 group-focus-within:pe-8 group-hover:pe-8">
                <div dir="auto" class="mt-0.5 truncate text-[12.5px] text-soft" title={item.trackName}>{item.trackName}</div>
                <div class="flex gap-1 text-[11.5px] text-mid">
                  <span dir="auto" class="shrink-0 truncate {item.contextName ? 'max-w-[60%]' : 'max-w-full'}" title={item.artistName}>
                    {item.artistName}
                  </span>
                  {#if item.contextName && item.contextName !== item.artistName}
                    <span aria-hidden="true">·</span>
                    {@render source(item)}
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
</div>
