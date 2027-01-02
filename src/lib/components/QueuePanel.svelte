<script lang="ts">
  import { locale, onward, t } from "../i18n";
  import { itemMenu } from "../itemMenu.svelte";
  import { tick, untrack } from "svelte";
  import { flip } from "svelte/animate";
  import { scale } from "svelte/transition";
  import {
    cachedCoverUrl,
    clearQueue,
    getQueue,
    moveQueueTrack,
    removeQueueTrack,
    type TrackItem as Song,
  } from "../ipc/commands";
  import { errorMessage } from "../errorMessage";
  import { followDrag } from "../followDrag";
  import { portal } from "../portal";
  import { moveInQueue, withKeys } from "../queueOrder";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { appState } from "../stores/app.svelte";
  import { look } from "../stores/look.svelte";
  import { jamStore } from "../stores/jam.svelte";
  import Faces from "./Faces.svelte";
  import AddToPlaylistMenu from "./AddToPlaylistMenu.svelte";
  import Icon from "./Icon.svelte";
  import SongRequests from "./SongRequests.svelte";

  /** In a low and wide place the songs stand in one line. */
  let { strip = false }: { strip?: boolean } = $props();

  /// In a Jam it goes with the song who added it, also when the song is moved.
  type TrackItem = Song & { addedBy?: string | null };

  let loading = $state(false);
  let remoteQueue = $state.raw<TrackItem[]>([]);
  /// How many songs at the top the user added.
  let queued = $state(0);
  let queueReqSeq = 0;
  const MAX_SHOWN = 20;
  /// Starting a song changes both the song and the queue. One look is enough for both.
  const SETTLE_MS = 300;

  const ecoQueueLimited = $derived(appState.ecoMode && appState.ecoLimitQueue5);
  const ecoHideCovers = $derived(appState.ecoMode && appState.ecoHideRowCovers);

  // If Spotify Web API queue is rate-limited or lags behind librespot, gracefully derive upcoming
  // tracks from the active playback context (playlist / liked songs) even when viewing Lyrics!
  const fullQueue = $derived.by(() => {
    if (remoteQueue.length > 0) return remoteQueue;
    if (spotifyStore.audioEngineMode !== "native" && spotifyStore.officialQueue.length > 0) {
      return spotifyStore.officialQueue.slice(0, MAX_SHOWN);
    }
    const currentUri = spotifyStore.playback?.track?.uri;
    const ctx = spotifyStore.lastContextUri;
    let pool: TrackItem[] = [];

    if (ctx?.startsWith("spotify:playlist:")) {
      const pid = ctx.split(":").pop();
      if (pid) pool = spotifyStore.playlistTracks[pid] ?? [];
    } else if (ctx?.includes(":collection")) {
      pool = spotifyStore.likedTracks;
    }

    if (!currentUri || spotifyStore.shuffle) return [];
    const idx = pool.findIndex((t) => t.uri === currentUri);
    return idx >= 0 ? pool.slice(idx + 1, idx + 1 + MAX_SHOWN) : [];
  });

  const displayQueue = $derived(ecoQueueLimited ? fullQueue.slice(0, 5) : fullQueue);

  async function refresh(byHand = false) {
    if (!spotifyStore.isAuthenticated) return;
    const seq = ++queueReqSeq;
    loading = byHand;
    try {
      const res = await getQueue(spotifyStore.playback?.track?.uri ?? null);
      if (seq === queueReqSeq) {
        remoteQueue = res.queue.map((song, i) => ({ ...song, addedBy: res.addedBy?.[i] }));
        queued = res.queued;
      }
    } catch {
      if (seq === queueReqSeq) {
        remoteQueue = [];
        queued = 0;
      }
    } finally {
      if (seq === queueReqSeq) {
        loading = false;
      }
    }
  }

  /// Shows the change at once and then what the device really made of it.
  async function changeQueue(next: TrackItem[], nextQueued: number, send: () => Promise<void>) {
    queueReqSeq += 1;
    remoteQueue = next;
    queued = nextQueued;
    try {
      await send();
    } catch (err) {
      spotifyStore.showToast(t("Sıra değiştirilemedi: {0}", errorMessage(err)));
    }
    await refresh();
  }

  function handleMove(from: number, to: number) {
    if (to < 0 || to >= displayQueue.length || from === to || from >= remoteQueue.length) return;
    const { uri } = remoteQueue[from];
    const next = moveInQueue(remoteQueue, queued, from, to);
    void changeQueue(next.songs, next.queued, () => moveQueueTrack(uri, from, to));
  }

  // --- Moving songs -------------------------------------------------------------------------------

  // Set heights, so the place under the pointer is known while the rows still move.
  const songHeight = $derived(look.views.queue === "times" ? 36 : 44);
  let listHeight = $state(0);
  /// Not even a small cover with its name below it fits, so the name goes next to it.
  const beside = $derived(strip && listHeight > 0 && listHeight < 88);
  const BESIDE_WIDTH = 176;
  /// Covers side by side, in one line or in several. Without covers there is only the list.
  const tiled = $derived(!ecoHideCovers && (strip || look.views.queue === "covers"));
  /// The covers stand in one line that goes on to the side.
  const inLine = $derived(strip && tiled);
  const times = $derived(!tiled && look.views.queue === "times");
  const TILE_GAP = 12;
  const TILE_TEXT = 38;
  let listWidth = $state(0);
  const columns = $derived(Math.max(2, Math.floor((listWidth + TILE_GAP) / (92 + TILE_GAP))));
  const tileWidth = $derived(
    beside ? Math.max(28, Math.min(44, listHeight - 1)) : strip ? Math.max(46, listHeight - TILE_TEXT - 4) : (listWidth - (columns - 1) * TILE_GAP) / columns
  );
  const LABEL_HEIGHT = 24;
  const ROW_GAP = 2;
  const motionMs = $derived(
    appState.calm || matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 220
  );

  interface Drag {
    /** The queue as it was when the song was picked up. A new song may start meanwhile. */
    songs: TrackItem[];
    queued: number;
    from: number;
    to: number;
  }

  let listEl = $state<HTMLElement | null>(null);
  let drag = $state.raw<Drag | null>(null);
  let pointer = $state.raw({ x: 0, y: 0 });
  let ghostWidth = $state(0);
  let justDragged = false;
  /// The row that was just dropped is where it belongs, so it must not slide there.
  let dropped = $state<string | null>(null);

  type Row = { key: string; label: string } | { key: string; label?: undefined; song: TrackItem; index: number };

  const shown = $derived.by(() => {
    const base = { songs: withKeys(drag?.songs ?? displayQueue), queued: drag?.queued ?? queued };
    return drag ? moveInQueue(base.songs, base.queued, drag.from, drag.to) : base;
  });
  const dragKey = $derived(drag ? shown.songs[drag.to].key : null);
  const rows = $derived.by(() => {
    const list: Row[] = shown.songs.map(({ key, song }, index) => ({ key, song, index }));
    if (shown.queued > 0 && !tiled) {
      if (shown.queued < list.length) list.splice(shown.queued, 0, { key: "rest", label: t("Listeden devam") });
      list.unshift({ key: "added", label: jamStore.current ? t("Eklenenler") : t("Senin eklediklerin") });
    }
    return list;
  });

  function heightOf(row: Row) {
    return row.label === undefined ? songHeight : LABEL_HEIGHT;
  }

  /// The place in the queue of the cover under the pointer.
  function tileAt(x: number, y: number): number {
    const box = listEl!.getBoundingClientRect();
    const across = onward === 1 ? x - box.left + listEl!.scrollLeft : box.right - x - listEl!.scrollLeft;
    const column = Math.max(0, Math.floor(across / ((beside ? BESIDE_WIDTH : tileWidth) + TILE_GAP)));
    const row = inLine ? 0 : Math.floor((y - box.top + listEl!.scrollTop) / (tileWidth + TILE_TEXT + TILE_GAP));
    const place = inLine ? column : Math.max(0, row) * columns + Math.min(columns - 1, column);
    return Math.min(shown.songs.length - 1, place);
  }

  /// When each song will begin, if none is skipped.
  const starts = $derived.by(() => {
    if (!times) return [];
    const { track, progressMs } = spotifyStore.playback ?? {};
    let at = Date.now() + (track ? track.durationMs - (progressMs ?? 0) : 0);
    return shown.songs.map(({ song }) => {
      const start = new Date(at).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
      at += song.durationMs;
      return start;
    });
  });

  function onWheel(e: WheelEvent) {
    if (!inLine || !listEl || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    e.preventDefault();
    listEl.scrollLeft += e.deltaY * onward;
  }

  /// The place in the queue at this height of the list. Over a label the song stays where it is.
  function placeAt(y: number, current: number): number {
    let bottom = 0;
    for (const row of rows) {
      bottom += heightOf(row) + ROW_GAP;
      if (y < bottom) return row.label === undefined ? row.index : current;
    }
    return shown.songs.length - 1;
  }

  function onRowPointerDown(e: PointerEvent, from: number) {
    // A finger scrolls the list.
    if (e.button !== 0 || e.pointerType === "touch" || drag || remoteQueue.length === 0) return;
    followDrag(e, {
      list: () => listEl,
      start: () => (drag = { songs: displayQueue, queued: Math.min(queued, displayQueue.length), from, to: from }),
      move: (at) => {
        pointer = at;
        if (!drag || !listEl) return;
        const to = tiled
          ? tileAt(at.x, at.y)
          : placeAt(at.y - listEl.getBoundingClientRect().top + listEl.scrollTop, drag.to);
        if (to !== drag.to) drag = { ...drag, to };
      },
      end: (keep) => {
        const done = drag;
        if (done && keep) {
          dropped = dragKey;
          setTimeout(() => (dropped = null), motionMs);
          drop(done);
        }
        drag = null;
        // The click that follows a drag must not play the song.
        justDragged = true;
        setTimeout(() => (justDragged = false));
      },
    });
  }

  function drop({ songs, from, to }: Drag) {
    const { uri } = songs[from];
    // Songs may have been played since, and all others moved up.
    const at = remoteQueue
      .map((song, index) => ({ uri: song.uri, index }))
      .filter((song) => song.uri === uri)
      .sort((a, b) => Math.abs(a.index - from) - Math.abs(b.index - from))[0]?.index;
    if (at !== undefined) handleMove(at, Math.max(0, Math.min(displayQueue.length - 1, at + to - from)));
  }

  function onRowKeyDown(e: KeyboardEvent, index: number) {
    const back = e.key === "ArrowUp" || e.key === (onward === 1 ? "ArrowLeft" : "ArrowRight");
    if (!e.altKey || !e.key.startsWith("Arrow")) return;
    e.preventDefault();
    e.stopPropagation();
    const row = e.currentTarget as HTMLElement;
    handleMove(index, back ? index - 1 : index + 1);
    // Moving the row in the page takes the focus away.
    void tick().then(() => row.focus());
  }

  function handleRemove(idx: number) {
    const track = remoteQueue[idx];
    void changeQueue(
      remoteQueue.filter((_, i) => i !== idx),
      idx < queued ? queued - 1 : queued,
      () => removeQueueTrack(track.uri, idx).then(() => spotifyStore.leftQueue(track.uri))
    );
  }

  function handleClear() {
    void changeQueue(remoteQueue.slice(queued), 0, () => clearQueue().then(() => spotifyStore.leftQueue()));
  }

  /// Goes on from this song with the same queue. Only when the device does not take that, the song
  /// is started anew with the list it is in.
  async function play(track: TrackItem, idx: number) {
    if (remoteQueue[idx]?.uri === track.uri) {
      const [before, beforeQueued] = [remoteQueue, queued];
      queueReqSeq += 1;
      const added = remoteQueue.slice(0, Math.min(idx, queued));
      remoteQueue = [...added, ...remoteQueue.slice(idx + 1)];
      queued = added.length + Math.max(0, beforeQueued - idx - 1);
      if (await spotifyStore.playFromQueue(track, idx)) return;
      [remoteQueue, queued] = [before, beforeQueued];
    }
    const ctx = spotifyStore.lastContextUri ?? undefined;
    const id = ctx?.split(":").pop() ?? "";
    const inContext =
      idx >= queued &&
      (track.albumUri === ctx ||
        (ctx?.includes(":collection")
          ? spotifyStore.isTrackLiked(track.id)
          : spotifyStore.playlistTracks[id]?.some((t) => t.uri === track.uri)));
    void spotifyStore.playTrack(track, inContext ? ctx : undefined);
  }

  // The playback is read every few seconds. Only another song may ask for the queue again.
  const playingUri = $derived(spotifyStore.playback?.track?.uri ?? null);
  /// After a start the last song is on screen before the device plays it and knows what comes next.
  const isPlaying = $derived(spotifyStore.playback?.isPlaying ?? false);
  /// A device that has just started may need a moment, so an empty answer is asked for again.
  const EMPTY_RETRIES_MS = [2_000, 6_000];

  $effect(() => {
    void spotifyStore.queueVersion;
    const uri = playingUri;
    const retries = isPlaying ? EMPTY_RETRIES_MS : [];
    if (!spotifyStore.isAuthenticated) return;
    untrack(() => {
      // The first song of the queue has started, so it leaves the list at once.
      if (uri && remoteQueue[0]?.uri === uri) {
        remoteQueue = remoteQueue.slice(1);
        queued = Math.max(0, queued - 1);
      }
    });
    const timers = [
      setTimeout(() => void refresh(), SETTLE_MS),
      ...retries.map((ms) => setTimeout(() => remoteQueue.length === 0 && !drag && void refresh(), ms)),
    ];
    return () => timers.forEach(clearTimeout);
  });
</script>

{#snippet songRow(track: TrackItem, idx: number, held: boolean)}
  {@const adder = jamStore.personOf(track.addedBy)}
  <div
    role="presentation"
    oncontextmenu={(e) =>
      itemMenu.show(e, { kind: "track", track }, {
        play: () => void play(track, idx),
        remove:
          remoteQueue.length > 0 ? { label: t("Sıradan Kaldır"), run: () => void handleRemove(idx) } : undefined,
      })}
    class="group flex h-full w-full items-center gap-2 rounded-xl px-2 transition {drag
      ? ''
      : 'hover:bg-white/[0.05]'} {held ? 'bg-white/[0.05] opacity-35' : ''}"
  >
    <button
      type="button"
      onpointerdown={(e) => onRowPointerDown(e, idx)}
      onkeydown={(e) => onRowKeyDown(e, idx)}
      onclick={() => {
        if (!justDragged) void play(track, idx);
      }}
      title={drag || remoteQueue.length === 0 ? undefined : t("Taşımak için sürükle ya da Alt + ↑ / ↓ kullan")}
      class="flex h-full min-w-0 flex-1 items-center gap-2.5 text-start {drag ? 'cursor-grabbing' : ''}"
    >
      {#if times}
        <span class="w-11 shrink-0 text-end text-[11px] tabular-nums text-muted">{starts[idx]}</span>
        <span class="relative flex h-full w-2 shrink-0 items-center justify-center">
          <span class="absolute inset-y-0 w-px bg-white/[0.12]"></span>
          <span class="relative h-2 w-2 rounded-full {idx < shown.queued ? 'bg-accent' : 'bg-mid'}"></span>
        </span>
      {:else if !ecoHideCovers}
        {#if track.albumImageUrl}
          <img
            src={cachedCoverUrl(track.albumImageUrl, 32)}
            alt={track.albumName}
            loading="lazy"
            decoding="async"
            class="h-8 w-8 shrink-0 rounded-lg object-cover"
          />
        {:else}
          <div class="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-white/[0.05] text-faint">
            <Icon name="music" size={12} />
          </div>
        {/if}
      {:else}
        <span class="w-4 shrink-0 text-center text-[10.5px] tabular-nums text-faint">
          {idx + 1}
        </span>
      {/if}
      <div class="min-w-0 {times ? 'flex items-baseline gap-2' : ''}">
        <div dir="auto" class="truncate text-ink {times ? 'max-w-[70%] shrink-0 text-[12.5px]' : 'text-xs'}">{track.name}</div>
        <div dir="auto" class="truncate text-[11px] text-muted">{track.artists.join(", ")}</div>
      </div>
    </button>

    {#if adder}
      <span
        class="shrink-0 {drag ? '' : 'group-focus-within:hidden group-hover:hidden'}"
        title={adder.isMe ? t("Sen ekledin") : t("{0} ekledi", adder.name)}
      >
        <Faces people={[adder]} size={22} />
      </span>
    {/if}

    <div
      class="shrink-0 items-center gap-0.5 {drag ? 'hidden' : 'hidden group-hover:flex group-focus-within:flex'}"
    >
      <AddToPlaylistMenu tracks={[track]} position="up" />
      <button
        type="button"
        onclick={() => void spotifyStore.toggleLikeTrack(track)}
        class="flex h-6 w-6 items-center justify-center rounded transition-colors {spotifyStore.isTrackLiked(track.id)
          ? 'text-accent'
          : 'text-mid hover:text-white'}"
        title={t("Beğen")}
        aria-label={t("Beğen")}
      >
        <Icon name={spotifyStore.isTrackLiked(track.id) ? "heart-filled" : "heart"} size={12} />
      </button>
      {#if remoteQueue.length > 0}
        <button
          type="button"
          onclick={() => handleRemove(idx)}
          class="flex h-5 w-5 items-center justify-center rounded text-mid hover:bg-white/[0.09] hover:text-red-300"
          title={t("Sıradan kaldır")}
          aria-label={t("Sıradan kaldır")}
        >
          <Icon name="close" size={10} />
        </button>
      {/if}
    </div>
  </div>
{/snippet}

{#snippet songTile(track: TrackItem, idx: number, held: boolean)}
  <div
    role="presentation"
    oncontextmenu={(e) =>
      itemMenu.show(e, { kind: "track", track }, {
        play: () => void play(track, idx),
        remove:
          remoteQueue.length > 0 ? { label: t("Sıradan Kaldır"), run: () => void handleRemove(idx) } : undefined,
      })}
    class="group relative transition-opacity {held ? 'opacity-30' : ''}"
  >
    <button
      type="button"
      onpointerdown={(e) => onRowPointerDown(e, idx)}
      onkeydown={(e) => onRowKeyDown(e, idx)}
      onclick={() => {
        if (!justDragged) void play(track, idx);
      }}
      class="w-full text-start {beside ? 'flex items-center gap-2.5' : 'block'} {drag ? 'cursor-grabbing' : ''}"
    >
      <span
        class="relative flex shrink-0 items-center justify-center overflow-hidden rounded-xl bg-white/[0.05] text-faint"
        style="height: {tileWidth}px;{beside ? ` width: ${tileWidth}px;` : ''}"
      >
        {#if track.albumImageUrl}
          <img
            src={cachedCoverUrl(track.albumImageUrl, 160)}
            alt=""
            loading="lazy"
            decoding="async"
            class="h-full w-full object-cover transition-transform duration-300 {drag ? '' : 'group-hover:scale-105'}"
          />
        {:else}
          <Icon name="music" size={20} />
        {/if}
        {#if !drag}
          <span
            class="absolute inset-0 flex items-center justify-center bg-black/45 opacity-0 transition-opacity group-hover:opacity-100"
            style="color: #fff"
          >
            <Icon name="play" size={18} />
          </span>
        {/if}
        {#if idx < shown.queued}
          <span class="absolute start-1.5 bottom-1.5 h-2 w-2 rounded-full bg-accent ring-2 ring-black/40"></span>
        {/if}
      </span>
      <span class={beside ? "min-w-0 flex-1" : "mt-1.5 block"}>
        <span dir="auto" class="block truncate text-xs text-ink">{track.name}</span>
        <span dir="auto" class="block truncate text-[11px] text-muted">{track.artists.join(", ")}</span>
      </span>
    </button>
    {#if remoteQueue.length > 0 && !drag}
      <button
        type="button"
        onclick={() => handleRemove(idx)}
        class="absolute end-1.5 top-1.5 flex h-6 w-6 items-center justify-center rounded-full bg-black/60 opacity-0 transition-opacity group-hover:opacity-100 hover:bg-black/80 focus-visible:opacity-100"
        style="color: #fff"
        title={t("Sıradan kaldır")}
        aria-label={t("Sıradan kaldır")}
      >
        <Icon name="close" size={10} />
      </button>
    {/if}
  </div>
{/snippet}

<div class="flex min-h-0 flex-1 flex-col">
  {#if spotifyStore.playback?.track && !strip}
    {@const cur = spotifyStore.playback.track}
    <div class="mb-3">
      <div class="mb-1.5 text-[11px] font-medium text-muted">{t("Şimdi Çalıyor")}</div>
      <div class="flex items-center gap-2.5 rounded-xl bg-white/[0.05] p-2">
        {#if cur.albumImageUrl}
          <img src={cachedCoverUrl(cur.albumImageUrl, 36)} alt={cur.albumName} class="h-9 w-9 rounded-lg object-cover" />
        {:else}
          <div class="flex h-9 w-9 items-center justify-center rounded-lg bg-white/[0.06] text-muted">
            <Icon name="music" size={14} />
          </div>
        {/if}
        <div class="min-w-0">
          <div dir="auto" class="truncate text-xs font-medium text-ok">{cur.name}</div>
          <div dir="auto" class="truncate text-[11px] text-mid">{cur.artists.join(", ")}</div>
        </div>
      </div>
    </div>
  {/if}

  <div class="mb-1.5 flex shrink-0 items-center justify-between">
    <div class="flex min-w-0 items-center gap-1.5">
      <span class="truncate text-[11px] font-medium text-muted">
        {t("Sıradakiler ({0})", displayQueue.length)}
      </span>
      {#if ecoQueueLimited}
        <span class="rounded bg-accent/12 px-1.5 py-0.5 text-[9.5px] font-medium text-accent">
          Eco • 5
        </span>
      {/if}
    </div>
    <div class="flex shrink-0 items-center gap-2">
      {#if queued > 0}
        <button
          type="button"
          onclick={handleClear}
          class="text-[11px] text-muted hover:text-red-300"
          title={t("Sıraya eklediğin şarkıları çıkar")}
        >
          {t("Temizle")}
        </button>
      {/if}
      <button
        type="button"
        onclick={() => void refresh(true)}
        disabled={loading}
        class="text-[11px] text-muted hover:text-ink disabled:opacity-50"
      >
        {loading ? "..." : t("Yenile")}
      </button>
    </div>
  </div>

  <SongRequests />

  {#if displayQueue.length === 0}
    <div class="flex flex-1 items-center justify-center text-center text-xs text-muted">
      {t("Sırada parça görünmüyor.")}
    </div>
  {:else}
    <div
      bind:this={listEl}
      bind:clientWidth={listWidth}
      bind:clientHeight={listHeight}
      role="list"
      ondragstart={(e) => e.preventDefault()}
      onwheel={onWheel}
      style={inLine
        ? `gap: ${TILE_GAP}px;`
        : tiled
          ? `gap: ${TILE_GAP}px; grid-template-columns: repeat(${columns}, minmax(0, 1fr));`
          : `gap: ${ROW_GAP}px;`}
      class="no-scrollbar relative min-h-0 flex-1 {inLine
        ? 'spox-scroll-x-mask flex overflow-x-auto overflow-y-hidden pe-8'
        : tiled
          ? 'grid content-start overflow-x-hidden overflow-y-auto'
          : 'spox-page-scroll flex flex-col overflow-x-hidden overflow-y-auto'} {drag
        ? 'cursor-grabbing'
        : ''}"
    >
      {#each rows as row (row.key)}
        <div
          role="listitem"
          animate:flip={{ duration: dropped === row.key ? 0 : motionMs }}
          style={tiled
            ? `height: ${beside ? tileWidth : tileWidth + TILE_TEXT}px;${inLine ? ` width: ${beside ? BESIDE_WIDTH : tileWidth}px;` : ""}`
            : `height: ${heightOf(row)}px;`}
          class="min-w-0 shrink-0"
        >
          {#if row.label !== undefined}
            <div class="px-2 pt-1.5 text-[10.5px] font-medium text-muted">{row.label}</div>
          {:else if tiled}
            {@render songTile(row.song, row.index, dragKey === row.key)}
          {:else}
            {@render songRow(row.song, row.index, dragKey === row.key)}
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</div>

{#if drag}
  {@const track = drag.songs[drag.from]}
  <div
    use:portal
    bind:offsetWidth={ghostWidth}
    style="transform: translate3d({Math.min(pointer.x + 12, window.innerWidth - ghostWidth - 8)}px, {pointer.y - 22}px, 0);"
    class="pointer-events-none fixed top-0 start-0 z-[60]"
  >
    <div
      in:scale={{ start: 0.92, duration: motionMs / 2 }}
      class="flex max-w-64 items-center gap-2.5 rounded-xl bg-raised p-1.5 pe-3 shadow-[0_12px_32px_rgba(0,0,0,0.5)] ring-1 ring-white/[0.12]"
    >
      {#if track.albumImageUrl && !ecoHideCovers}
        <img src={cachedCoverUrl(track.albumImageUrl, 32)} alt="" class="h-8 w-8 shrink-0 rounded-lg object-cover" />
      {/if}
      <div class="min-w-0">
        <div dir="auto" class="truncate text-xs text-ink">{track.name}</div>
        <div dir="auto" class="truncate text-[11px] text-muted">{track.artists.join(", ")}</div>
      </div>
    </div>
  </div>
{/if}
