<script module lang="ts">
  import { locale, t } from "../i18n";
  import { itemMenu } from "../itemMenu.svelte";
  import type { ListeningActivity } from "../ipc/commands";

  const PERIODS = [
    { value: 7, label: t("7 gün") },
    { value: 30, label: t("30 gün") },
  ] as const;
  type Period = (typeof PERIODS)[number]["value"];

  // Shown at once when the page is opened again.
  let lastPeriod: Period = 7;
  const known = new Map<Period, ListeningActivity>();
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import { cachedCoverUrl, getListeningActivity, type DailyActivity, type HistoryEntry } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import { BUTTON, DANGER } from "../buttonStyles";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import CoverWall from "./CoverWall.svelte";
  import Icon from "./Icon.svelte";
  import Segmented from "./Segmented.svelte";

  const ROWS_AT_ONCE = 40;

  let period = $state<Period>(lastPeriod);
  let activity = $state<ListeningActivity | null>(known.get(lastPeriod) ?? null);
  let failed = $state(false);
  let confirmingClear = $state(false);
  let clearing = $state(false);
  /** Its date, so that it shows new numbers as well. */
  let pointedDate = $state<string | null>(null);
  let rowsShown = $state(ROWS_AT_ONCE);

  async function refresh() {
    if (!spotifyStore.isAuthenticated) return;
    const asked = period;
    try {
      const found = await getListeningActivity(asked);
      known.set(asked, found);
      if (asked === period) activity = found;
      failed = false;
    } catch {
      failed = true;
    }
  }

  function choosePeriod(next: Period) {
    period = lastPeriod = next;
    pointedDate = null;
    activity = known.get(next) ?? activity;
    void refresh();
  }

  async function clearHistory() {
    clearing = true;
    try {
      await spotifyStore.clearHistory();
      confirmingClear = false;
      known.clear();
      await refresh();
      spotifyStore.showToast(t("Dinleme geçmişi silindi"));
    } catch {
      spotifyStore.showToast(t("Dinleme geçmişi silinemedi"));
    } finally {
      clearing = false;
    }
  }

  // Values of their own, so that a new report about the same song changes nothing.
  const songUri = $derived(spotifyStore.playback?.track?.uri);
  const playing = $derived(spotifyStore.playback?.isPlaying ?? false);

  // On opening the page and with every new song.
  $effect(() => {
    void songUri;
    untrack(() => void refresh());
  });

  // A song counts after 30 seconds, so the page looks again just after that and while it goes on.
  $effect(() => {
    void songUri;
    if (!playing) return;
    const timer = setInterval(() => {
      if (!document.hidden) void refresh();
    }, 32_000);
    return () => clearInterval(timer);
  });

  const wallCovers = $derived.by<string[]>(() => {
    if (!activity || appState.ecoMode) return [];
    const covers = [
      ...activity.topTracks.map((top) => top.track.albumImageUrl),
      ...activity.topArtists.map((top) => top.imageUrl),
      ...activity.items.map((entry) => entry.track.albumImageUrl),
    ].filter((url) => url != null);
    const found = [...new Set(covers)];
    // A handful repeated all over would look like a mistake.
    return found.length < 5 ? [] : found.slice(0, 12);
  });

  const longestDay = $derived(Math.max(1, ...(activity?.daily ?? []).map((day) => day.minutes)));
  const busiestDay = $derived(activity?.daily.find((day) => day.minutes === longestDay) ?? null);
  const pointedDay = $derived(activity?.daily.find((day) => day.date === pointedDate) ?? null);
  const shownDay = $derived(pointedDay ?? busiestDay);

  const WEEKDAY = new Intl.DateTimeFormat(locale, { weekday: "short" });
  const LONG_DAY = new Intl.DateTimeFormat(locale, { day: "numeric", month: "long", weekday: "long" });
  const CLOCK = new Intl.DateTimeFormat(locale, { hour: "2-digit", minute: "2-digit" });

  /// Noon, so that no change of the clocks moves it to another day.
  const dateOf = (day: DailyActivity) => new Date(`${day.date}T12:00`);

  function dayMark(day: DailyActivity, index: number, count: number): string {
    const ago = count - 1 - index;
    if (ago === 0) return t("Bugün");
    if (count <= 7) return WEEKDAY.format(dateOf(day));
    return ago % 5 === 0 ? String(dateOf(day).getDate()) : "";
  }

  function dayName(date: Date): string {
    const today = new Date();
    if (date.toDateString() === today.toDateString()) return t("Bugün");
    today.setDate(today.getDate() - 1);
    if (date.toDateString() === today.toDateString()) return t("Dün");
    return LONG_DAY.format(date);
  }

  const historyDays = $derived.by(() => {
    const days: { name: string; items: HistoryEntry[] }[] = [];
    for (const entry of activity?.items.slice(0, rowsShown) ?? []) {
      const name = dayName(new Date(entry.playedAt * 1000));
      if (days.at(-1)?.name !== name) days.push({ name, items: [] });
      days.at(-1)!.items.push(entry);
    }
    return days;
  });

  /// The songs of a day, each once.
  function songsOf(items: HistoryEntry[]) {
    const seen = new Set<string>();
    return items.map((entry) => entry.track).filter((track) => !seen.has(track.uri) && seen.add(track.uri));
  }

  function duration(minutes: number): string {
    const hours = Math.floor(minutes / 60);
    if (hours === 0) return t("{0} dk", minutes);
    return minutes % 60 > 0 ? t("{0} sa {1} dk", hours, minutes % 60) : t("{0} sa", hours);
  }

  function openArtist(uri: string | null | undefined, name: string) {
    if (uri) tabsStore.openArtistTab({ uri, name });
  }
</script>

{#snippet cover(url: string | null | undefined, px: number, shape: string)}
  {#if url}
    <img
      src={cachedCoverUrl(url, px)}
      alt=""
      loading="lazy"
      decoding="async"
      class="shrink-0 bg-white/[0.05] object-cover {shape}"
    />
  {:else}
    <div class="flex shrink-0 items-center justify-center bg-white/[0.05] text-faint {shape}">
      <Icon name="music" size={Math.round(px / 3)} />
    </div>
  {/if}
{/snippet}

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <div class="spox-profile-hero relative {wallCovers.length > 0 ? 'min-h-64' : ''}">
    {#if wallCovers.length > 0}
      <CoverWall covers={wallCovers} />
    {/if}

    <div class="relative">
      <h1 class="text-[13px] font-medium text-dim">{t("Dinleme Etkinliği")}</h1>
      {#if activity && activity.totalPlays > 0}
        <p class="spox-profile-name mt-1 font-extrabold text-ink">{duration(activity.totalMinutes)}</p>
        <p class="mt-1.5 text-[13px] text-dim">
          {t("Son {0} günde {1} şarkı ve {2} sanatçı dinledin.", activity.daily.length, activity.totalPlays, activity.artists)}
        </p>
      {:else if activity}
        <p class="spox-profile-name mt-1 font-extrabold text-ink">{t("Henüz sessiz")}</p>
        <p class="mt-1.5 text-[13px] text-dim">{t("Son {0} günde Spox'ta bir şey dinlemedin.", period)}</p>
      {/if}

      <div class="mt-5 flex min-h-9 flex-wrap items-center gap-2">
        {#if confirmingClear}
          <span role="status" class="text-xs text-soft">{t("Bu bilgisayardaki geçmiş kalıcı olarak silinsin mi?")}</span>
          <button type="button" disabled={clearing} onclick={() => void clearHistory()} class={DANGER}>
            {clearing ? t("Siliniyor...") : t("Sil")}
          </button>
          <button type="button" disabled={clearing} onclick={() => (confirmingClear = false)} class={BUTTON}>{t("Vazgeç")}</button>
        {:else}
          <Segmented label={t("Dönem")} value={period} options={PERIODS} onSelect={choosePeriod} />
          <button
            type="button"
            onclick={() => tabsStore.openTab({ id: "recap", title: t("Spox Özeti"), kind: "recap" })}
            class={BUTTON}
          >
            {t("Spox Özeti")}
          </button>
          {#if activity && activity.items.length > 0}
            <button type="button" onclick={() => (confirmingClear = true)} class={BUTTON}>{t("Geçmişi sil")}</button>
          {/if}
        {/if}
      </div>
    </div>
  </div>

  {#if !activity}
    <div class="flex h-48 items-center justify-center text-xs text-muted">
      {failed ? t("Dinleme etkinliği yüklenemedi.") : t("Dinleme etkinliği yükleniyor...")}
    </div>
  {:else}
    {#if activity.totalPlays > 0}
      <div class="@container relative mt-6">
        <div class="grid grid-cols-1 gap-x-12 gap-y-10 @3xl:grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)]">
          <!-- Time per day -->
          <section class="flex min-w-0 flex-col">
            <h2 class="text-base font-semibold tracking-tight text-ink">{t("Günlere göre")}</h2>
            <p dir="auto" class="mt-0.5 h-5 truncate text-xs text-mid" aria-live="polite">
              {#if shownDay}
                {t("{0}{1}, {2}, {3} şarkı", pointedDay ? "" : t("En çok: "), dayName(dateOf(shownDay)), duration(shownDay.minutes), shownDay.count)}
              {/if}
            </p>
            <div
              class="relative mt-4 min-h-52 flex-1 border-b border-white/[0.06]"
              role="group"
              aria-label={t("Günlere göre dinleme süresi")}
              onpointerleave={() => (pointedDate = null)}
            >
              <!-- Out of the flow, because the bars need a height to be a share of. -->
              <div class="absolute inset-0 flex">
                {#each activity.daily as day (day.date)}
                  <button
                    type="button"
                    aria-label={t("{0}: {1}, {2} şarkı", dayName(dateOf(day)), duration(day.minutes), day.count)}
                    onpointerenter={() => (pointedDate = day.date)}
                    onfocus={() => (pointedDate = day.date)}
                    onblur={() => (pointedDate = null)}
                    class="group flex h-full min-w-0 flex-1 cursor-default items-end justify-center px-px outline-none"
                  >
                    <span
                      class="block w-full rounded-t-[4px] bg-accent transition-[height,opacity] duration-300 group-focus-visible:ring-2 group-focus-visible:ring-white/60 {activity.daily
                        .length > 7
                        ? 'max-w-3'
                        : 'max-w-9'} {shownDay?.date === day.date ? '' : 'opacity-45'}"
                      style="height: {day.minutes > 0 ? Math.max(2, (day.minutes / longestDay) * 100) : 0}%;"
                    ></span>
                  </button>
                {/each}
              </div>
            </div>
            <div class="mt-2 flex" aria-hidden="true">
              {#each activity.daily as day, i (day.date)}
                <span class="flex min-w-0 flex-1 justify-center text-[11px] whitespace-nowrap text-mid">
                  {dayMark(day, i, activity.daily.length)}
                </span>
              {/each}
            </div>
          </section>

          <!-- Songs -->
          <section class="min-w-0">
            <h2 class="text-base font-semibold tracking-tight text-ink">{t("En çok dinlediğin şarkılar")}</h2>
            <ol class="-mx-2.5 mt-3">
              {#each activity.topTracks.slice(0, 5) as top, i (top.track.uri)}
                {@const isPlayingThis = spotifyStore.playback?.track?.uri === top.track.uri}
                <li>
                  <button
                    type="button"
                    onclick={() => void spotifyStore.playTrack(top.track, undefined, 0, activity?.topTracks.map((t) => t.track))}
                    oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track: top.track })}
                    class="flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-start transition-colors hover:bg-white/[0.05]"
                  >
                    <span class="w-4 shrink-0 text-center text-[13px] font-semibold tabular-nums text-mid">{i + 1}</span>
                    {@render cover(top.track.albumImageUrl, 44, "h-11 w-11 rounded-lg")}
                    <span class="min-w-0 flex-1">
                      <span dir="auto" class="block truncate text-[13px] font-medium {isPlayingThis ? 'text-accent' : 'text-ink'}">
                        {top.track.name}
                      </span>
                      <span dir="auto" class="block truncate text-[11.5px] text-mid">{top.track.artists.join(", ")}</span>
                    </span>
                    <span class="shrink-0 text-[11.5px] tabular-nums text-mid">{t("{0} kez", top.plays)}</span>
                  </button>
                </li>
              {/each}
            </ol>
          </section>
        </div>

        <!-- Artists -->
        <section class="mt-10">
          <h2 class="text-base font-semibold tracking-tight text-ink">{t("En çok dinlediğin sanatçılar")}</h2>
          <div class="mt-3.5 grid grid-cols-3 gap-x-5 gap-y-6 @2xl:grid-cols-6">
            {#each activity.topArtists as top (top.name)}
              <button
                type="button"
                disabled={!top.uri}
                onclick={() => openArtist(top.uri, top.name)}
                class="spox-cover-card min-w-0 text-start disabled:cursor-default"
              >
                {@render cover(top.imageUrl, 176, "aspect-square w-full rounded-2xl")}
                <span dir="auto" class="mt-2.5 block truncate text-[13px] font-semibold text-ink">{top.name}</span>
                <span dir="auto" class="block truncate text-[11.5px] text-mid">{t("{0} kez, {1}", top.plays, duration(top.minutes))}</span>
              </button>
            {/each}
          </div>
        </section>
      </div>
    {/if}

    <!-- Everything, day by day. Outside the container above, which would hold back the menus. -->
    {#if activity.items.length > 0}
      <section class="mt-11">
        <h2 class="text-base font-semibold tracking-tight text-ink">{t("Geçmiş")}</h2>
        {#each historyDays as day (day.name)}
          <h3 class="mt-4 mb-1 text-xs font-medium text-mid">{day.name}</h3>
          <div class="-mx-2.5">
            {#each day.items as entry, idx (entry.track.uri + ":" + entry.playedAt + ":" + idx)}
              {@const isPlayingThis = spotifyStore.playback?.track?.uri === entry.track.uri}
              {@const liked = spotifyStore.isTrackLiked(entry.track.id)}
              <div class="group flex items-center gap-3 rounded-xl px-2.5 py-1.5 transition-colors hover:bg-white/[0.05]">
                <button
                  type="button"
                  onclick={() => void spotifyStore.playTrack(entry.track, undefined, 0, songsOf(day.items))}
                  oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track: entry.track })}
                  class="flex min-w-0 flex-1 items-center gap-3 text-start"
                >
                  <span class="w-10 shrink-0 text-[11.5px] tabular-nums text-muted">
                    {CLOCK.format(entry.playedAt * 1000)}
                  </span>
                  {@render cover(entry.track.albumImageUrl, 40, "h-10 w-10 rounded-lg")}
                  <span class="min-w-0 flex-1">
                    <span dir="auto" class="block truncate text-[13px] font-medium {isPlayingThis ? 'text-accent' : 'text-ink'}">
                      {entry.track.name}
                    </span>
                    <span dir="auto" class="block truncate text-[11.5px] text-mid">{entry.track.artists.join(", ")}</span>
                  </span>
                </button>

                <div class="flex shrink-0 items-center gap-1">
                  {#if entry.track.artistUris?.[0]}
                    <button
                      type="button"
                      onclick={() => openArtist(entry.track.artistUris?.[0], entry.track.artists[0] ?? t("Sanatçı"))}
                      class="hidden rounded-lg px-2 py-1 text-[11px] text-mid opacity-0 transition-opacity group-hover:opacity-100 hover:bg-white/[0.07] hover:text-white focus-visible:opacity-100 sm:inline-block"
                    >
                      {t("Sanatçı")}
                    </button>
                  {/if}
                  {#if entry.track.albumUri}
                    <button
                      type="button"
                      onclick={() =>
                        tabsStore.openAlbumTab({ uri: entry.track.albumUri!, name: entry.track.albumName || t("Albüm") })}
                      class="hidden rounded-lg px-2 py-1 text-[11px] text-mid opacity-0 transition-opacity group-hover:opacity-100 hover:bg-white/[0.07] hover:text-white focus-visible:opacity-100 md:inline-block"
                    >
                      {t("Albüm")}
                    </button>
                  {/if}
                  <button
                    type="button"
                    onclick={() => void spotifyStore.enqueueTracks([entry.track])}
                    class="flex h-7 w-7 items-center justify-center rounded-lg text-muted opacity-0 transition-all group-hover:opacity-100 hover:bg-white/[0.07] hover:text-white focus-visible:opacity-100"
                    title={t("Sıraya ekle")}
                    aria-label={t("Sıraya ekle")}
                  >
                    <Icon name="queue" size={13} />
                  </button>
                  <AddToPlaylistMenu
                    tracks={[entry.track]}
                    position="up"
                    triggerClass="opacity-0 group-hover:opacity-100 focus-visible:opacity-100"
                  />
                  <button
                    type="button"
                    onclick={() => void spotifyStore.toggleLikeTrack(entry.track)}
                    class="flex h-7 w-7 items-center justify-center rounded-lg transition-colors {liked
                      ? 'text-accent'
                      : 'text-muted opacity-0 group-hover:opacity-100 hover:text-white focus-visible:opacity-100'}"
                    title={liked ? t("Beğenilenlerden çıkar") : t("Beğen")}
                    aria-label={t("Beğen")}
                  >
                    <Icon name={liked ? "heart-filled" : "heart"} size={14} />
                  </button>
                </div>
              </div>
            {/each}
          </div>
        {/each}
        {#if activity.items.length > rowsShown}
          <button type="button" onclick={() => (rowsShown += ROWS_AT_ONCE)} class="{BUTTON} mt-4">{t("Daha fazla göster")}</button>
        {/if}
      </section>
    {/if}
  {/if}
</div>
