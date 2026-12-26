<script module lang="ts">
  import type { FriendActivityItem } from "../ipc/commands";

  let memFriends: FriendActivityItem[] = [];
  let memFriendsLoadedAt = 0;
  let memFriendsUserId: string | null = null;
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import {
    cachedCoverUrl,
    getFriendActivity,
    isTauriRuntime,
    type TrackItem,
  } from "../ipc/commands";
  import { errorMessage } from "../errorMessage";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon from "./Icon.svelte";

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

  function formatAgo(tsMs: number, live: boolean): { label: string; live: boolean } {
    if (live) return { label: "Şimdi", live };
    if (!tsMs) return { label: "", live };
    const diffSec = Math.max(0, Math.floor((Date.now() - tsMs) / 1000));
    if (diffSec < 3600) return { label: `${Math.max(1, Math.floor(diffSec / 60))} dk`, live };
    if (diffSec < 86400) return { label: `${Math.floor(diffSec / 3600)} sa`, live };
    return { label: `${Math.floor(diffSec / 86400)} g`, live };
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

  function openContext(uri: string, name: string) {
    const id = uri.slice(uri.lastIndexOf(":") + 1);
    if (uri.startsWith("spotify:album:")) tabsStore.openAlbumTab({ uri, name });
    else if (uri.startsWith("spotify:artist:")) tabsStore.openArtistTab({ id, uri, name });
    else if (uri.startsWith("spotify:playlist:")) tabsStore.openPlaylistTab({ id, uri, name });
  }
</script>

<div class="flex min-h-0 flex-1 flex-col">
  <div class="mb-2.5 flex items-center justify-between">
    <span class="text-[11px] font-medium text-[#727783]">Arkadaş Etkinliği</span>
    <button
      type="button"
      onclick={() => void refresh(true)}
      disabled={loading}
      class="text-[11px] text-[#7c818d] hover:text-[#eceef2] disabled:opacity-50"
    >
      {loading ? "..." : "Yenile"}
    </button>
  </div>

  {#if loading && items.length === 0}
    <div class="flex flex-1 items-center justify-center text-xs text-[#727783]">
      Arkadaş etkinliği yükleniyor...
    </div>
  {:else if items.length === 0}
    <div class="flex flex-1 flex-col items-center justify-center gap-3 px-3 text-center">
      <div class="flex h-11 w-11 items-center justify-center rounded-2xl bg-white/[0.04] text-[#6d727e]">
        <Icon name="users" size={18} />
      </div>
      <div class="text-xs font-medium text-[#c5c9d2]">
        {error ? "Etkinlik Alınamadı" : "Şu An Paylaşan Yok"}
      </div>
      <p class="text-[11.5px] leading-relaxed text-[#7c818d]">
        {error ??
          "Takip ettiğin kişiler Spotify ayarlarından dinleme etkinliğini paylaşırsa burada canlı görünür."}
      </p>
      <button
        type="button"
        onclick={() => void refresh(true)}
        class="rounded-xl bg-white/[0.06] px-3 py-1.5 text-[11.5px] text-[#d8dce3] transition-colors hover:bg-white/[0.1]"
      >
        Tekrar Dene
      </button>
    </div>
  {:else}
    <div class="no-scrollbar min-h-0 -mx-2 flex-1 space-y-1 overflow-x-hidden overflow-y-auto">
      {#each items as item (item.userUri + ":" + item.timestampMs)}
        {@const ago = formatAgo(item.timestampMs, item.isPlaying)}
        <div class="rounded-xl p-2 transition-colors hover:bg-white/[0.04]">
          <div class="flex items-start gap-2.5">
            <!-- Friend Avatar -->
            <div class="relative shrink-0">
              {#if item.userImageUrl}
                <img
                  src={cachedCoverUrl(item.userImageUrl, 36)}
                  alt={item.userName}
                  loading="lazy"
                  decoding="async"
                  class="h-9 w-9 rounded-full object-cover bg-white/[0.06]"
                />
              {:else}
                <div class="flex h-9 w-9 items-center justify-center rounded-full bg-[#22262e] text-xs font-semibold text-[#5eead4]">
                  {item.userName.slice(0, 1).toUpperCase()}
                </div>
              {/if}
              {#if ago.live}
                <span
                  class="absolute -right-0.5 -bottom-0.5 h-2.5 w-2.5 rounded-full bg-[#38d9e8] ring-2 ring-[#16171b]"
                  title="Şu an dinliyor"
                ></span>
              {/if}
            </div>

            <!-- Friend + Track Info -->
            <div class="min-w-0 flex-1">
              <div class="flex items-center justify-between gap-2">
                <button
                  type="button"
                  onclick={() => tabsStore.openUserProfileTab({ id: item.userUri, name: item.userName })}
                  class="truncate text-[12.5px] font-medium text-[#eceef2] hover:underline"
                  title="Profili aç"
                >
                  {item.userName}
                </button>
                <span class="shrink-0 text-[10.5px] tabular-nums {ago.live ? 'text-[#5eead4]' : 'text-[#6d727e]'}">
                  {ago.label}
                </span>
              </div>

              <div class="mt-1 flex items-center gap-1">
              <button
                type="button"
                onclick={() => void spotifyStore.playTrack(songOf(item))}
                class="flex min-w-0 flex-1 items-center gap-2 rounded-lg text-left transition-colors hover:text-white"
                title="Bu parçayı çal"
              >
                {#if item.trackImageUrl}
                  <img
                    src={cachedCoverUrl(item.trackImageUrl, 28)}
                    alt={item.trackName}
                    loading="lazy"
                    decoding="async"
                    class="h-7 w-7 shrink-0 rounded-md object-cover"
                  />
                {/if}
                <div class="min-w-0 flex-1">
                  <div class="truncate text-[12px] text-[#d8dce3] hover:underline">
                    {item.trackName}
                  </div>
                  <div class="truncate text-[11px] text-[#838894]">{item.artistName}</div>
                </div>
              </button>
              <button
                type="button"
                onclick={() => void spotifyStore.enqueueTrack(songOf(item))}
                class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-[#7d828e] transition-colors hover:bg-white/[0.1] hover:text-[#5eead4]"
                title="Sıraya ekle"
                aria-label={`${item.trackName} şarkısını sıraya ekle`}
              >
                <Icon name="queue" size={13} />
              </button>
              </div>

              {#if item.contextName}
                <div class="mt-1.5 flex items-center gap-1 truncate text-[10.5px] text-[#6d727e]">
                  <Icon name="disc" size={11} class="shrink-0" />
                  {#if /^spotify:(album|artist|playlist):/.test(item.contextUri ?? "")}
                    <button
                      type="button"
                      onclick={() => openContext(item.contextUri!, item.contextName!)}
                      class="truncate hover:text-[#c5c9d2] hover:underline"
                    >
                      {item.contextName}
                    </button>
                  {:else}
                    <span class="truncate">{item.contextName}</span>
                  {/if}
                </div>
              {/if}
            </div>
          </div>
        </div>
      {/each}
      <p class="px-2 pt-1 text-center text-[10.5px] leading-relaxed text-[#787d89]">
        {error
          ? `Yenilenemedi: ${error}`
          : "Yalnızca dinleme etkinliğini paylaşan kişiler görünür."}
      </p>
    </div>
  {/if}
</div>
