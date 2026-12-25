<script module lang="ts">
  import type { ListeningActivity } from "../ipc/commands";

  let memActivity: ListeningActivity | null = null;
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import {
    cachedCoverUrl,
    getListeningActivity,
    type HistoryEntry,
  } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import Icon from "./Icon.svelte";

  let loading = $state(false);
  let activity = $state<ListeningActivity | null>(memActivity);

  async function refresh() {
    if (!spotifyStore.isAuthenticated) return;
    loading = true;
    try {
      const res = await getListeningActivity();
      activity = res;
      memActivity = res;
    } catch {
      // keep previous state quietly
    } finally {
      loading = false;
    }
  }

  // Runs on mount and auto-refreshes when active track changes.
  $effect(() => {
    const _uri = spotifyStore.playback?.track?.uri ?? null;
    void _uri;
    untrack(() => {
      if (spotifyStore.isAuthenticated) {
        void refresh();
      }
    });
  });

  const maxDailyCount = $derived.by(() => {
    if (!activity || activity.daily.length === 0) return 1;
    return Math.max(1, ...activity.daily.map((d) => d.count));
  });

  const groupedItems = $derived.by(() => {
    if (!activity) return [] as { label: string; items: HistoryEntry[] }[];
    const now = new Date();
    const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime() / 1000;
    const yesterdayStart = todayStart - 86400;

    const today: HistoryEntry[] = [];
    const yesterday: HistoryEntry[] = [];
    const earlier: HistoryEntry[] = [];

    for (const item of activity.items) {
      if (item.playedAt >= todayStart) {
        today.push(item);
      } else if (item.playedAt >= yesterdayStart) {
        yesterday.push(item);
      } else {
        earlier.push(item);
      }
    }

    const groups: { label: string; items: HistoryEntry[] }[] = [];
    if (today.length > 0) groups.push({ label: "Bugün", items: today });
    if (yesterday.length > 0) groups.push({ label: "Dün", items: yesterday });
    if (earlier.length > 0) groups.push({ label: "Daha Önce", items: earlier });
    return groups;
  });

  function formatMinutes(mins: number): string {
    if (mins < 60) return `${mins} dk`;
    const hrs = Math.floor(mins / 60);
    const rem = mins % 60;
    return rem > 0 ? `${hrs} sa ${rem} dk` : `${hrs} sa`;
  }

  function formatPlayedAt(unixSec: number): string {
    const diff = Math.max(0, Math.floor(Date.now() / 1000) - unixSec);
    if (diff < 60) return "Az önce";
    if (diff < 3600) return `${Math.floor(diff / 60)} dk önce`;
    const d = new Date(unixSec * 1000);
    const hh = d.getHours().toString().padStart(2, "0");
    const mm = d.getMinutes().toString().padStart(2, "0");
    if (diff < 86400 * 2) return `${hh}:${mm}`;
    return `${d.getDate()}.${(d.getMonth() + 1).toString().padStart(2, "0")} ${hh}:${mm}`;
  }
</script>

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <div class="mb-6 flex items-center justify-between gap-3">
    <div>
      <h1 class="text-xl font-medium tracking-tight text-[#eceef2]">Dinleme Etkinliği</h1>
      <p class="mt-0.5 text-xs text-[#7d828e]">Son dinlediğin parçalar ve son 30 günlük özetin</p>
    </div>
    <button
      type="button"
      disabled={loading}
      onclick={() => void refresh()}
      class="inline-flex items-center gap-1.5 rounded-xl bg-white/[0.05] px-3 py-1.5 text-xs text-[#b7bcc6] transition-colors hover:bg-white/[0.09] hover:text-white disabled:opacity-50"
    >
      <Icon name="refresh" size={13} />
      <span>{loading ? "Yükleniyor..." : "Yenile"}</span>
    </button>
  </div>

  {#if activity}
    <!-- Summary Stats Row -->
    <div class="mb-6 grid grid-cols-2 gap-3 lg:grid-cols-4">
      <div class="rounded-2xl bg-white/[0.03] p-4 ring-1 ring-white/[0.05]">
        <div class="text-[11px] text-[#7d828e]">Dinlenen Parça</div>
        <div class="mt-1 text-xl font-semibold tabular-nums text-[#eceef2]">
          {activity.totalPlays}
        </div>
        <div class="mt-0.5 text-[10.5px] text-[#6d727e]">Son 30 gün</div>
      </div>

      <div class="rounded-2xl bg-white/[0.03] p-4 ring-1 ring-white/[0.05]">
        <div class="text-[11px] text-[#7d828e]">Dinleme Süresi</div>
        <div class="mt-1 text-xl font-semibold tabular-nums text-[#eceef2]">
          {formatMinutes(activity.totalMinutes)}
        </div>
        <div class="mt-0.5 text-[10.5px] text-[#6d727e]">Tahmini toplam</div>
      </div>

      <div class="rounded-2xl bg-white/[0.03] p-4 ring-1 ring-white/[0.05]">
        <div class="text-[11px] text-[#7d828e]">En Çok Dinlenen Sanatçı</div>
        <div class="mt-1 truncate text-[15px] font-semibold text-[#eceef2]">
          {activity.topArtist ?? "—"}
        </div>
        <div class="mt-0.5 text-[10.5px] text-[#6d727e]">Son 30 gün</div>
      </div>

      <div class="rounded-2xl bg-white/[0.03] p-4 ring-1 ring-white/[0.05]">
        <div class="text-[11px] text-[#7d828e]">En Çok Çalan Parça</div>
        <div class="mt-1 truncate text-[15px] font-semibold text-[#eceef2]">
          {activity.topTrack ?? "—"}
        </div>
        <div class="mt-0.5 text-[10.5px] text-[#6d727e]">Son 30 gün</div>
      </div>
    </div>

    <!-- 7-Day Daily Bar Chart -->
    {#if activity.daily.length > 0}
      <div class="mb-7 rounded-2xl bg-white/[0.03] p-4 ring-1 ring-white/[0.05]">
        <div class="mb-3 flex items-center justify-between">
          <div class="text-xs font-medium text-[#c5c9d2]">Son 7 Günlük Aktivite</div>
          <div class="text-[11px] text-[#787d89]">Günlük çalınan parça sayısı</div>
        </div>
        <div class="grid h-24 grid-cols-7 items-end gap-2">
          {#each activity.daily as day (day.label)}
            {@const pct = Math.max(8, Math.round((day.count / maxDailyCount) * 100))}
            <div class="flex h-full flex-col items-center justify-end gap-1.5">
              <div class="text-[10px] tabular-nums text-[#8e939f]">
                {day.count > 0 ? day.count : ""}
              </div>
              <div class="flex w-full flex-1 items-end justify-center">
                <div
                  style="height: {day.count > 0 ? pct : 6}%;"
                  class="w-full max-w-8 rounded-t-lg transition-all {day.count > 0
                    ? 'bg-gradient-to-t from-[#38d9e8]/80 to-[#5eead4]'
                    : 'bg-white/[0.06]'}"
                ></div>
              </div>
              <div class="text-[10.5px] text-[#7d828e]">{day.label}</div>
            </div>
          {/each}
        </div>
      </div>
    {/if}

    <!-- Grouped Recently Played History -->
    {#if groupedItems.length === 0}
      <div class="rounded-2xl bg-white/[0.025] px-4 py-10 text-center text-xs text-[#7d828e]">
        Henüz dinleme geçmişi kaydı yok. Şarkı dinledikçe etkinliklerin anında burada listelenecek.
      </div>
    {:else}
      <div class="space-y-6">
        {#each groupedItems as group (group.label)}
          <section>
            <h2 class="mb-2.5 text-xs font-semibold uppercase tracking-wider text-[#787d89]">
              {group.label}
            </h2>
            <div class="space-y-1">
              {#each group.items as entry, idx (entry.track.uri + ":" + entry.playedAt + ":" + idx)}
                {@const isPlayingThis = spotifyStore.playback?.track?.uri === entry.track.uri}
                {@const liked = spotifyStore.isTrackLiked(entry.track.id)}
                <div
                  class="group flex items-center gap-3 rounded-xl px-2.5 py-2 transition-colors hover:bg-white/[0.05]"
                >
                  <button
                    type="button"
                    onclick={() => void spotifyStore.playTrack(entry.track)}
                    class="flex min-w-0 flex-1 items-center gap-3 text-left"
                  >
                    {#if entry.track.albumImageUrl}
                      <img
                        src={cachedCoverUrl(entry.track.albumImageUrl, 40)}
                        alt={entry.track.albumName}
                        loading="lazy"
                        decoding="async"
                        class="h-10 w-10 shrink-0 rounded-lg object-cover bg-white/[0.05]"
                      />
                    {:else}
                      <div class="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-[#6d727e]">
                        <Icon name="music" size={14} />
                      </div>
                    {/if}
                    <div class="min-w-0 flex-1">
                      <div
                        class="truncate text-[13px] font-medium {isPlayingThis
                          ? 'text-[#38d9e8]'
                          : 'text-[#eceef2]'}"
                      >
                        {entry.track.name}
                      </div>
                      <div class="truncate text-[11.5px] text-[#7d828e]">
                        {entry.track.artists.join(", ")}
                        {#if entry.track.albumName}
                          <span class="opacity-50"> • </span>{entry.track.albumName}
                        {/if}
                      </div>
                    </div>
                  </button>

                  <div class="flex shrink-0 items-center gap-1">
                    {#if entry.track.artistUris?.[0]}
                      <button
                        type="button"
                        onclick={() =>
                          tabsStore.openArtistTab({
                            uri: entry.track.artistUris![0],
                            name: entry.track.artists[0] ?? "Sanatçı",
                          })}
                        class="hidden rounded-lg px-2 py-1 text-[11px] text-[#8e939f] opacity-0 transition-opacity group-hover:opacity-100 hover:bg-white/[0.07] hover:text-white sm:inline-block"
                      >
                        Sanatçı
                      </button>
                    {/if}
                    {#if entry.track.albumUri}
                      <button
                        type="button"
                        onclick={() =>
                          tabsStore.openAlbumTab({
                            uri: entry.track.albumUri!,
                            name: entry.track.albumName || "Albüm",
                          })}
                        class="hidden rounded-lg px-2 py-1 text-[11px] text-[#8e939f] opacity-0 transition-opacity group-hover:opacity-100 hover:bg-white/[0.07] hover:text-white md:inline-block"
                      >
                        Albüm
                      </button>
                    {/if}
                    <button
                      type="button"
                      onclick={() => void spotifyStore.enqueueTrack(entry.track)}
                      class="flex h-7 w-7 items-center justify-center rounded-lg text-[#7c818d] opacity-0 transition-all group-hover:opacity-100 hover:bg-white/[0.07] hover:text-white"
                      title="Sıraya ekle"
                      aria-label="Sıraya ekle"
                    >
                      <Icon name="queue" size={13} />
                    </button>
                    <AddToPlaylistMenu
                      track={entry.track}
                      position="up"
                      triggerClass="opacity-0 group-hover:opacity-100"
                    />
                    <button
                      type="button"
                      onclick={() => void spotifyStore.toggleLikeTrack(entry.track)}
                      class="flex h-7 w-7 items-center justify-center rounded-lg transition-colors {liked
                        ? 'text-[#38d9e8]'
                        : 'text-[#7c818d] opacity-0 group-hover:opacity-100 hover:text-white'}"
                      title={liked ? "Beğenilenlerden çıkar" : "Beğen"}
                      aria-label="Beğen"
                    >
                      <Icon name={liked ? "heart-filled" : "heart"} size={14} />
                    </button>
                  </div>

                  <span class="shrink-0 text-[11px] tabular-nums text-[#6d727e]">
                    {formatPlayedAt(entry.playedAt)}
                  </span>
                </div>
              {/each}
            </div>
          </section>
        {/each}
      </div>
    {/if}
  {:else}
    <div class="flex h-48 items-center justify-center text-xs text-[#7d828e]">
      Dinleme etkinliği yükleniyor...
    </div>
  {/if}
</div>
