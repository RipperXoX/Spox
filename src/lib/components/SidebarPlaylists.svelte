<script lang="ts">
  import { t } from "../i18n";
  import { tick } from "svelte";
  import { flip } from "svelte/animate";
  import { fly, scale } from "svelte/transition";
  import { toCoverImage } from "../coverImage";
  import { errorMessage } from "../errorMessage";
  import { followDrag } from "../followDrag";
  import {
    removeFolderFromSpotify,
    saveFolderToSpotify,
    type PlaylistSummary,
    type TrackItem,
  } from "../ipc/commands";
  import {
    moveNextTo,
    PLAYLIST_SORTS,
    shownOrder,
    sidebarRows,
    type PlaylistFolder,
    type PlaylistLayout,
    type SidebarRow,
  } from "../playlistOrder";
  import { portal } from "../portal";
  import { appState } from "../stores/app.svelte";
  import { downloadsStore } from "../stores/downloads.svelte";
  import { playlistEdits } from "../stores/playlistEdits.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon from "./Icon.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";
  import PlayingBars from "./PlayingBars.svelte";

  interface Props {
    compact: boolean;
    onCreatePlaylist: () => void;
  }

  let { compact, onCreatePlaylist }: Props = $props();

  /** A playlist held this long over another one makes a folder of the two. */
  const COMBINE_AFTER_MS = 350;
  const FOLDER_GONE = t("Boş kalan klasör silindi");

  // Set heights, so the row under the pointer is known while the rows still move.
  const rowHeight = $derived(compact ? 44 : 36);
  /** The compact sidebar has the name of a folder below it. */
  const folderHeight = $derived(compact ? 60 : 36);
  const rowGap = $derived(compact ? 8 : 2);
  /** Room for the ring around the first and the last cover. */
  const listPadding = $derived(compact ? 4 : 0);

  const motionMs = $derived(
    appState.calm || matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 220
  );

  let listEl = $state<HTMLElement | null>(null);

  // --- Dragging ---------------------------------------------------------------------------------

  interface Drag {
    row: SidebarRow;
    /** What the order was, to see on dropping whether anything changed. */
    startOrder: string[];
    startFolder: string | null;
    order: string[];
    folderId: string | null;
    /** The folder the playlist would be dropped into, or the playlist it makes a folder with. */
    into: string | null;
    /** The playlist under the pointer, before it was held there long enough. */
    over: { id: string; after: boolean } | null;
  }

  /** Stays the same object until something about it changes. */
  let drag = $state.raw<Drag | null>(null);
  // Kept apart from the drag: the list must not be drawn again for each step of the mouse, which
  // would also start its animations over and over.
  let pointer = $state.raw({ x: 0, y: 0 });
  let justDragged = false;
  /** Rows that were just dropped. They are where they belong, so they must not slide there. */
  let dropped = $state.raw<string[]>([]);

  /** The compact covers are so narrow that what is carried would hide the one below it. */
  const ghostX = $derived(
    compact && listEl
      ? Math.max(pointer.x + 12, listEl.getBoundingClientRect().right + 10)
      : pointer.x + 12
  );

  const dragId = $derived(drag?.row.id ?? null);
  const dragOrder = $derived(drag?.order ?? null);
  const dragFolderId = $derived(drag?.folderId ?? null);

  const layout = $derived.by<PlaylistLayout>(() => {
    const saved = appState.playlistLayout;
    if (!dragId || !dragOrder) return saved;
    const { [dragId]: _, ...folderOf } = saved.folderOf;
    if (dragFolderId) folderOf[dragId] = dragFolderId;
    return {
      ...saved,
      sort: "manual",
      order: dragOrder,
      folderOf,
      // A folder is carried closed.
      folders: saved.folders.map((f) => (f.id === dragId ? { ...f, open: false } : f)),
    };
  });
  const rows = $derived(sidebarRows(spotifyStore.playlists, layout));

  function heightOf(row: SidebarRow) {
    return row.kind === "folder" ? folderHeight : rowHeight;
  }

  /** The row at this height of the list, and how far down in it that is, from 0 to 1. */
  function rowAt(y: number): { index: number; part: number } {
    let top = 0;
    for (const [index, row] of rows.entries()) {
      const pitch = heightOf(row) + rowGap;
      if (y < top + pitch) return { index, part: Math.max(0, (y - top) / pitch) };
      top += pitch;
    }
    return { index: rows.length, part: 0 };
  }

  /** A folder goes between the other rows, never into a folder. An open one counts as one block. */
  function placeFolder(current: Drag, y: number): Drag {
    const id = current.row.id;
    let top = 0;
    let over: { id: string; middle: number } | null = null;
    for (let i = 0; i < rows.length && top <= y; ) {
      const start = top;
      const block = rows[i].id;
      do {
        top += heightOf(rows[i]) + rowGap;
        i += 1;
      } while (i < rows.length && isInFolder(rows[i]));
      over = { id: block, middle: (start + top) / 2 };
    }
    if (!over || over.id === id) return current;
    // Past the middle, or two blocks of different height would keep changing places.
    return { ...current, order: moveNextTo(current.order, id, over.id, y > over.middle) };
  }

  function isInFolder(row: SidebarRow) {
    return row.kind === "playlist" && row.folderId !== null;
  }

  function place(before: Drag): Drag {
    if (!listEl) return before;
    const y = pointer.y - listEl.getBoundingClientRect().top + listEl.scrollTop - listPadding;
    const next =
      before.row.kind === "folder" ? placeFolder(before, y) : placePlaylist({ ...before, over: null }, y);
    const sameOrder = next.order.every((id, index) => id === before.order[index]);
    if (
      sameOrder &&
      next.folderId === before.folderId &&
      next.into === before.into &&
      next.over?.id === before.over?.id &&
      next.over?.after === before.over?.after
    ) {
      return before;
    }
    return sameOrder ? { ...next, order: before.order } : next;
  }

  function placePlaylist(current: Drag, y: number): Drag {
    const id = current.row.id;
    const { index, part } = rowAt(y);
    const over = rows[index];

    if (!over) {
      const lastOnTop = [...rows].reverse().find((r) => r.kind === "folder" || !r.folderId);
      const order = lastOnTop ? moveNextTo(current.order, id, lastOnTop.id, true) : current.order;
      return { ...current, order, folderId: null, into: null };
    }
    if (over.id === id) return { ...current, into: null };

    if (over.kind === "playlist" && !over.folderId) {
      if (part >= 0.25 && part <= 0.75) {
        const into = current.into === over.id ? over.id : null;
        return { ...current, into, over: { id: over.id, after: part > 0.5 } };
      }
      const order = moveNextTo(current.order, id, over.id, part > 0.75);
      return { ...current, order, folderId: null, into: null };
    }

    if (over.kind === "folder") {
      if (part >= 0.25 && part <= 0.75) {
        return { ...current, into: current.folderId === over.id ? null : over.id };
      }
      if (part > 0.75 && over.folder.open) {
        const first = over.playlists.find((p) => p.id !== id);
        const order = first ? moveNextTo(current.order, id, first.id, false) : current.order;
        return { ...current, order, folderId: over.id, into: null };
      }
      return {
        ...current,
        order: moveNextTo(current.order, id, over.id, part > 0.75),
        folderId: null,
        into: null,
      };
    }

    const from = rows.findIndex((r) => r.id === id);
    return {
      ...current,
      order: moveNextTo(current.order, id, over.id, from < index),
      folderId: over.folderId,
      into: null,
    };
  }

  function combine(done: Drag, targetId: string) {
    const undo = appState.rememberPlaylistFolders();
    const folder = appState.combinePlaylists(done.row.id, targetId, done.startOrder);
    spotifyStore.showToast(t("Klasör oluşturuldu"), {
      label: t("Geri al"),
      run: () => {
        menu = null;
        undo();
      },
    });
    void tick().then(() => {
      const row = listEl?.querySelector<HTMLElement>(`[data-row="${folder.id}"]`);
      if (!listEl || !row) return;
      row.scrollIntoView({ block: "nearest" });
      // Its name can be typed right away. Next to the list, so the new folder stays in sight.
      const box = listEl.getBoundingClientRect();
      folderName = folder.name;
      menu = {
        x: box.right + 12,
        y: box.top + row.offsetTop - listEl.scrollTop,
        kind: "name",
        folderId: folder.id,
      };
    });
  }

  function drop(done: Drag) {
    const { row, into, over } = done;
    if (into) {
      if (appState.playlistFolders.some((f) => f.id === into)) moveToFolder(row.id, into);
      else combine(done, into);
      return;
    }
    if (over) {
      // Let go before it became a folder, so it only goes next to the other one.
      done = { ...done, order: moveNextTo(done.order, row.id, over.id, over.after), folderId: null };
    }
    const moved =
      done.folderId !== done.startFolder || done.order.join() !== done.startOrder.join();
    if (!moved) return;
    const before = appState.playlistSort;
    const undo = appState.rememberPlaylistFolders();
    const folderGone = row.kind === "playlist" && appState.setPlaylistFolder(row.id, done.folderId);
    appState.setPlaylistOrder(done.order);
    if (folderGone) spotifyStore.showToast(FOLDER_GONE, { label: t("Geri al"), run: undo });
    else if (appState.playlistSort !== before) spotifyStore.showToast(t("Liste sıralaması: Elle"));
  }

  function onRowPointerDown(e: PointerEvent, row: SidebarRow) {
    // A finger scrolls the list.
    if (e.button !== 0 || e.pointerType === "touch" || drag) return;
    let combineTimer: ReturnType<typeof setTimeout> | undefined;

    followDrag(e, {
      list: () => listEl,
      start: () => {
        const order = shownOrder(spotifyStore.playlists, appState.playlistLayout);
        const folderId = row.kind === "playlist" ? row.folderId : null;
        drag = {
          row,
          startOrder: order,
          startFolder: folderId,
          order,
          folderId,
          into: null,
          over: null,
        };
      },
      move: (at) => {
        pointer = at;
        if (!drag) return;
        const heldOver = drag.over?.id;
        drag = place(drag);
        const id = drag.over?.id;
        if (id === heldOver) return;
        clearTimeout(combineTimer);
        if (!id) return;
        combineTimer = setTimeout(() => {
          if (drag?.over?.id === id) drag = { ...drag, into: id };
        }, COMBINE_AFTER_MS);
      },
      end: (keep) => {
        clearTimeout(combineTimer);
        const done = drag;
        if (!done) return;
        if (keep) {
          dropped = done.into ? [done.row.id, done.into] : [done.row.id];
          setTimeout(() => (dropped = []), motionMs);
          drop(done);
        }
        drag = null;
        // The click that follows a drag must not open the playlist.
        justDragged = true;
        setTimeout(() => (justDragged = false));
      },
    });
  }

  // --- Songs dropped on a playlist ----------------------------------------------------------------

  let songOverId = $state<string | null>(null);

  function onSongDrop(e: DragEvent, playlist: PlaylistSummary) {
    e.preventDefault();
    songOverId = null;
    const raw = e.dataTransfer?.getData("application/x-spox-track");
    if (!raw) return;
    try {
      const tracks = (JSON.parse(raw) as TrackItem[]).filter((track) => track?.uri);
      void playlistEdits.addSongs(playlist.id, playlist.name, tracks);
    } catch {
      // Not one of our songs.
    }
  }

  // --- Menu -------------------------------------------------------------------------------------

  type Menu = { x: number; y: number } & (
    | { kind: "playlist"; playlist: PlaylistSummary }
    | { kind: "folder"; folderId: string }
    | { kind: "add" }
    /** Without a folder it makes a new one, for the playlist if there is one. */
    | { kind: "name"; folderId?: string; playlistId?: string }
  );

  let menu = $state.raw<Menu | null>(null);
  let menuWidth = $state(0);
  let menuHeight = $state(0);
  let folderName = $state("");

  function openMenu(e: MouseEvent, row: SidebarRow) {
    e.preventDefault();
    // The menu key of the keyboard has no place of its own.
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const at = { x: e.clientX || box.right, y: e.clientY || box.top };
    menu =
      row.kind === "folder"
        ? { ...at, kind: "folder", folderId: row.id }
        : { ...at, kind: "playlist", playlist: row.playlist };
  }

  function openMenuBelow(e: MouseEvent, kind: "add" | "name") {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    folderName = "";
    menu = { x: compact ? box.right + 8 : box.left, y: compact ? box.top : box.bottom + 6, kind };
  }

  function askName(target: { folderId?: string; playlistId?: string }) {
    if (!menu) return;
    folderName = appState.playlistFolders.find((f) => f.id === target.folderId)?.name ?? "";
    menu = { x: menu.x, y: menu.y, kind: "name", ...target };
  }

  function saveName(e: SubmitEvent) {
    e.preventDefault();
    const name = folderName.trim();
    if (menu?.kind !== "name" || !name) return;
    if (menu.folderId) {
      appState.renamePlaylistFolder(menu.folderId, name);
    } else {
      const folder = appState.createPlaylistFolder(name);
      if (menu.playlistId) appState.setPlaylistFolder(menu.playlistId, folder.id);
      spotifyStore.showToast(t("\"{0}\" klasörü oluşturuldu", name));
    }
    menu = null;
  }

  function moveToFolder(playlistId: string, folderId: string | null) {
    const undo = appState.rememberPlaylistFolders();
    const folderGone = appState.setPlaylistFolder(playlistId, folderId);
    const folder = appState.playlistFolders.find((f) => f.id === folderId);
    if (folderGone) spotifyStore.showToast(FOLDER_GONE, { label: t("Geri al"), run: undo });
    else spotifyStore.showToast(folder ? t("\"{0}\" klasörüne taşındı", folder.name) : t("Klasörden çıkarıldı"));
    menu = null;
  }

  function removeFolder(folderId: string) {
    const name = appState.playlistFolders.find((f) => f.id === folderId)?.name ?? "";
    const undo = appState.removePlaylistFolder(folderId);
    spotifyStore.showToast(t("\"{0}\" klasörü silindi, listelerin duruyor", name), {
      label: t("Geri al"),
      run: undo,
    });
    menu = null;
  }

  /** Sharp at 40 px on any screen. The settings hold it, so it has to stay small. */
  const FOLDER_COVER_PX = 160;
  let coverInput = $state<HTMLInputElement | null>(null);
  /// The playlists of the folder in the order on screen.
  const inFolderNow = (folderId: string) =>
    shownOrder(spotifyStore.playlists, appState.playlistLayout).filter((id) => appState.playlistFolderOf[id] === folderId);

  async function saveToSpotify(folderId: string) {
    menu = null;
    const folder = appState.playlistFolders.find((f) => f.id === folderId);
    if (!folder) return;
    const ids = inFolderNow(folderId);
    try {
      await saveFolderToSpotify(appState.spotifyIdOfFolder(folderId), folder.name, ids);
      appState.folderSavedToSpotify(folderId, ids);
      spotifyStore.showToast(t("“{0}” klasörü Spotify'a kaydedildi", folder.name));
    } catch (err) {
      spotifyStore.showToast(t("Klasör Spotify'a kaydedilemedi: {0}", errorMessage(err)));
    }
  }

  async function removeFromSpotify(folderId: string) {
    menu = null;
    try {
      await removeFolderFromSpotify(appState.spotifyIdOfFolder(folderId));
      appState.folderGoneFromSpotify(folderId);
      spotifyStore.showToast(t("Klasör artık yalnızca Spox'ta. Listelerin yerinde duruyor."));
    } catch (err) {
      spotifyStore.showToast(t("Klasör Spotify'dan kaldırılamadı: {0}", errorMessage(err)));
    }
  }

  let coverFolderId: string | null = null;

  function pickCover(folderId: string) {
    coverFolderId = folderId;
    menu = null;
    coverInput?.click();
  }

  async function onCoverPicked(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    const folderId = coverFolderId;
    input.value = "";
    if (!file || !folderId) return;
    try {
      appState.setPlaylistFolderCover(folderId, await toCoverImage(file, FOLDER_COVER_PX));
      spotifyStore.showToast(t("Klasör kapağı ayarlandı"));
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
    }
  }

  function togglePinFolder(folderId: string, name: string) {
    const pinned = appState.togglePinPlaylist(folderId);
    spotifyStore.showToast(pinned ? t("\"{0}\" sabitlendi", name) : t("\"{0}\" sabitlemesi kaldırıldı", name));
    menu = null;
  }

  function togglePin(playlist: PlaylistSummary) {
    const pinned = appState.togglePinPlaylist(playlist.id);
    spotifyStore.showToast(
      pinned ? t("\"{0}\" sabitlendi", playlist.name) : t("\"{0}\" sabitlemesi kaldırıldı", playlist.name)
    );
    menu = null;
  }

  function nextSort() {
    const at = PLAYLIST_SORTS.findIndex((s) => s.id === appState.playlistSort);
    const next = PLAYLIST_SORTS[(at + 1) % PLAYLIST_SORTS.length];
    appState.setPlaylistSort(next.id);
    spotifyStore.showToast(t("Liste sıralaması: {0}", next.label));
  }

  // --- Small helpers ------------------------------------------------------------------------------

  function focusAndSelect(node: HTMLInputElement) {
    node.focus();
    node.select();
  }

  function open(e: MouseEvent, row: SidebarRow) {
    if (justDragged) return;
    if (row.kind === "folder") appState.togglePlaylistFolder(row.id);
    else tabsStore.openPlaylistTab(row.playlist, { background: e.ctrlKey || e.metaKey });
  }

  const ICON_BUTTON =
    "flex h-5 w-5 items-center justify-center rounded-md text-mid hover:bg-white/[0.08] hover:text-white";
  const MENU_ITEM =
    "flex w-full items-center gap-2.5 rounded-xl px-2.5 py-2 text-start text-soft transition-colors hover:bg-white/[0.07]";
</script>

{#snippet folderCover(folder: PlaylistFolder, playlists: PlaylistSummary[], big: boolean)}
  <span
    class="relative flex shrink-0 items-center justify-center overflow-hidden bg-white/[0.1] {big
      ? 'h-10 w-10 rounded-[10px]'
      : 'h-6 w-6 rounded-md'} {folder.open ? 'text-accent-soft' : 'text-mid'}"
  >
    {#if folder.cover}
      <img src={folder.cover} alt="" class="h-full w-full object-cover" />
    {:else if big && playlists.length > 0 && !folder.open}
      <span class="grid grid-cols-2 gap-[3px]">
        {#each playlists.slice(0, 4) as playlist (playlist.id)}
          <PlaylistCover
            playlistId={playlist.id} imageUrl={playlist.imageUrl}
            mosaicUrls={playlist.mosaicUrls}
            alt=""
            sizeClass="h-4 w-4"
            roundedClass="rounded-[4px]"
            iconSize={8}
          />
        {/each}
      </span>
    {:else}
      <Icon name={folder.blends ? "heart-filled" : "folder"} size={big ? 17 : folder.blends ? 11 : 13} />
    {/if}
  </span>
{/snippet}

{#snippet rowContent(row: SidebarRow)}
  {#if row.kind === "folder"}
    {@render folderCover(row.folder, row.playlists, compact)}
    {#if !compact}
      <span dir="auto" class="min-w-0 flex-1 truncate font-semibold text-soft">{row.folder.name}</span>
      {#if appState.isPlaylistPinned(row.id)}
        <span class="shrink-0 text-mid" title={t("Sabitlenmiş klasör")}><Icon name="pin" size={11} /></span>
      {/if}
      {#if !row.folder.open && row.playlists.some((playlist) => spotifyStore.isFrom(playlist.uri))}
        <PlayingBars class="text-ok" />
      {/if}
      <span class="shrink-0 text-[10.5px] text-faint">{row.playlists.length}</span>
      <span class="shrink-0 text-faint transition-transform duration-200 {row.folder.open ? 'rotate-90 rtl:-rotate-90' : ''}">
        <Icon name="chevron-right" size={11} />
      </span>
    {/if}
  {:else}
    <PlaylistCover
      playlistId={row.playlist.id} imageUrl={row.playlist.imageUrl}
      mosaicUrls={row.playlist.mosaicUrls}
      alt={row.playlist.name}
      sizeClass={compact ? "h-10 w-10" : "h-6 w-6"}
      roundedClass={compact ? "rounded-[10px]" : "rounded-md"}
      iconSize={compact ? 16 : 11}
    />
    {#if !compact}
      {@const playing = spotifyStore.isFrom(row.playlist.uri)}
      <span dir="auto" class="min-w-0 flex-1 truncate {playing ? 'font-medium text-ok' : ''}">{row.playlist.name}</span>
      {#if playing}
        <PlayingBars class="text-ok" />
      {/if}
      {#if appState.isPlaylistPinned(row.id)}
        <span class="shrink-0 text-mid" title={t("Sabitlenmiş liste")}><Icon name="pin" size={11} /></span>
      {/if}
      {#if downloadsStore.isPlaylistFullyDownloaded(row.id)}
        <span
          class="flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-accent/15 text-accent-soft"
          title={t("Tamamı indirildi")}
        >
          <Icon name="check" size={9} />
        </span>
      {/if}
    {/if}
  {/if}
{/snippet}

{#if compact}
  <div class="my-2.5 h-px w-8 shrink-0 bg-white/[0.07]"></div>
  <button
    type="button"
    onclick={(e) => openMenuBelow(e, "add")}
    class="mb-2 flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-white/[0.04] text-mid transition-colors hover:bg-white/[0.09] hover:text-white"
    title={t("Liste veya klasör ekle, sırala")}
    aria-label={t("Liste veya klasör ekle, sırala")}
  >
    <Icon name="plus" size={14} />
  </button>
{:else}
  <div class="mt-2.5 mb-1.5 flex shrink-0 items-center justify-between gap-1 px-2.5 text-[11px] font-medium text-faint">
    <span dir="auto" class="truncate">{t("Listelerin ({0})", spotifyStore.playlists.length)}</span>
    <div class="flex shrink-0 items-center gap-0.5">
      <button
        type="button"
        onclick={nextSort}
        class="flex h-5 items-center justify-center rounded-md px-1 text-[10px] text-mid hover:bg-white/[0.08] hover:text-white"
        title={t("Sıralamayı değiştir (Son çalınan üstte / Elle / A-Z / Parça sayısı)")}
      >
        {PLAYLIST_SORTS.find((s) => s.id === appState.playlistSort)?.short}
      </button>
      <button
        type="button"
        onclick={() => (appState.linkModal = { link: "" })}
        class={ICON_BUTTON}
        title={t("Spotify bağlantısıyla ekle")}
        aria-label={t("Spotify bağlantısıyla ekle")}
      >
        <Icon name="link" size={12} />
      </button>
      <button
        type="button"
        onclick={(e) => openMenuBelow(e, "name")}
        class={ICON_BUTTON}
        title={t("Yeni klasör oluştur")}
        aria-label={t("Yeni klasör oluştur")}
      >
        <Icon name="folder-plus" size={13} />
      </button>
      <button
        type="button"
        onclick={onCreatePlaylist}
        class={ICON_BUTTON}
        title={t("Yeni çalma listesi oluştur")}
        aria-label={t("Yeni çalma listesi oluştur")}
      >
        <Icon name="plus" size={12} />
      </button>
    </div>
  </div>
{/if}

<div
  bind:this={listEl}
  role="list"
  ondragstart={(e) => e.preventDefault()}
  style="gap: {rowGap}px; padding-block: {listPadding}px;"
  class="no-scrollbar relative flex w-full flex-1 flex-col overflow-x-hidden overflow-y-auto {compact
    ? 'min-h-36'
    : 'min-h-0'} {drag
    ? 'cursor-grabbing'
    : ''}"
>
  {#each rows as row (row.id)}
    {@const isDragged = dragId === row.id}
    {@const isTarget = drag?.into === row.id || songOverId === row.id}
    {@const active = row.kind === "playlist" && tabsStore.activeTabId === `playlist:${row.id}`}
    {@const inFolder = row.kind === "playlist" && row.folderId !== null}
    {@const openFolder = row.kind === "folder" && row.folder.open && row.playlists.length > 0}
    <div
      role="listitem"
      data-row={row.id}
      animate:flip={{ duration: dropped.includes(row.id) ? 0 : motionMs }}
      in:fly={{ y: -8, duration: inFolder ? motionMs : 0 }}
      style="height: {heightOf(row)}px;"
      class="relative flex w-full shrink-0 flex-col items-center justify-start"
    >
      {#if compact && (inFolder || openFolder)}
        <!-- One background behind an open folder and what is in it. -->
        <span
          class="absolute inset-x-0 -top-1 -bottom-1 bg-white/[0.05] {openFolder ? 'rounded-t-2xl' : ''} {row.kind ===
            'playlist' && row.last
            ? 'rounded-b-2xl'
            : ''}"
        ></span>
      {/if}
      <button
        type="button"
        onpointerdown={(e) => onRowPointerDown(e, row)}
        onclick={(e) => open(e, row)}
        onauxclick={(e) => {
          if (e.button !== 1 || row.kind !== "playlist") return;
          e.preventDefault();
          tabsStore.openPlaylistTab(row.playlist, { background: true });
        }}
        oncontextmenu={(e) => openMenu(e, row)}
        ondragover={(e) => {
          if (row.kind !== "playlist" || !e.dataTransfer?.types.includes("application/x-spox-track")) return;
          e.preventDefault();
          songOverId = row.id;
        }}
        ondragleave={() => {
          if (songOverId === row.id) songOverId = null;
        }}
        ondrop={(e) => {
          if (row.kind === "playlist") onSongDrop(e, row.playlist);
        }}
        aria-expanded={row.kind === "folder" ? row.folder.open : undefined}
        aria-label={row.kind === "folder" ? t("{0} klasörü", row.folder.name) : row.playlist.name}
        title={drag
          ? undefined
          : row.kind === "folder"
          ? t("{0} ({1} liste) • Seçenekler için sağ tıkla", row.folder.name, row.playlists.length)
          : t("{0} ({1} parça) • Taşımak için sürükle, seçenekler için sağ tıkla", row.playlist.name, row.playlist.trackCount)}
        class="relative transition {isDragged ? 'opacity-35' : ''} {compact
          ? `shrink-0 rounded-xl p-0.5 ${drag ? '' : 'hover:scale-[1.04]'} ${
              isTarget || active ? 'ring-2 ring-accent' : 'ring-1 ring-white/[0.05] hover:ring-white/[0.15]'
            }`
          : `flex h-full w-full items-center gap-2.5 rounded-xl px-2 text-start text-[12.5px] ${inFolder ? 'ps-6' : ''} ${
              isTarget
                ? 'bg-accent/18 text-accent-soft ring-1 ring-inset ring-accent/55'
                : active
                  ? 'bg-white/[0.08] text-ink'
                  : 'text-mid hover:bg-white/[0.04] hover:text-soft'
            }`}"
      >
        {@render rowContent(row)}
        {#if compact && row.kind === "playlist" && spotifyStore.isFrom(row.playlist.uri)}
          <span
            class="absolute -end-0.5 -bottom-0.5 flex h-4.5 w-4.5 items-center justify-center rounded-md bg-raised text-ok ring-1 ring-white/[0.12]"
          >
            <PlayingBars class="scale-75" />
          </span>
        {/if}
        {#if compact && row.kind === "folder"}
          <!-- Tells a folder with a picture of its own from a playlist. -->
          <span
            class="absolute -end-0.5 -bottom-0.5 flex h-4 w-4 items-center justify-center rounded-full bg-raised ring-1 ring-white/[0.12] {row
              .folder.open
              ? 'text-accent-soft'
              : 'text-dim'}"
          >
            <Icon name={row.folder.open ? "chevron-down" : "folder"} size={9} />
          </span>
        {/if}
      </button>
      {#if compact && row.kind === "folder"}
        <span
          aria-hidden="true"
          dir="auto" class="pointer-events-none relative w-full truncate px-0.5 pt-1 text-center text-[10px] leading-3 font-semibold {isTarget ||
          row.folder.open
            ? 'text-accent-soft'
            : 'text-soft'}"
        >
          {row.folder.name}
        </span>
      {/if}
    </div>
  {/each}
</div>

{#if drag}
  <div
    use:portal
    style="transform: translate3d({ghostX}px, {pointer.y - 18}px, 0);"
    class="pointer-events-none fixed top-0 start-0 z-[60]"
  >
    <div
      in:scale={{ start: 0.92, duration: motionMs / 2 }}
      class="flex max-w-72 items-center gap-2.5 rounded-xl bg-raised p-1.5 pe-3 text-[12.5px] text-ink shadow-[0_12px_32px_rgba(0,0,0,0.5)] ring-1 ring-white/[0.12]"
    >
      {#if drag.row.kind === "folder"}
        {@render folderCover(drag.row.folder, drag.row.playlists, false)}
        <span dir="auto" class="truncate">{drag.row.folder.name}</span>
      {:else}
        <PlaylistCover
          playlistId={drag.row.playlist.id} imageUrl={drag.row.playlist.imageUrl}
          mosaicUrls={drag.row.playlist.mosaicUrls}
          alt=""
          sizeClass="h-6 w-6"
          roundedClass="rounded-md"
          iconSize={11}
        />
        <span dir="auto" class="truncate">{drag.row.playlist.name}</span>
        {#if drag.into && drag.into === drag.over?.id}
          <span class="flex shrink-0 items-center gap-1 text-[11px] text-accent-soft">
            <Icon name="folder-plus" size={13} />
            {t("Klasör yap")}
          </span>
        {/if}
      {/if}
    </div>
  </div>
{/if}

<input bind:this={coverInput} type="file" accept="image/*" onchange={onCoverPicked} class="hidden" />

<svelte:window
  onkeydown={(e) => {
    if (e.key === "Escape" && menu) menu = null;
  }}
/>

{#if menu}
  <div
    use:portal
    role="presentation"
    class="fixed inset-0 z-50"
    onpointerdown={(e) => {
      if (e.target === e.currentTarget) menu = null;
    }}
    oncontextmenu={(e) => {
      e.preventDefault();
      if (e.target === e.currentTarget) menu = null;
    }}
  >
    <div
      role="menu"
      tabindex="-1"
      bind:offsetWidth={menuWidth}
      bind:offsetHeight={menuHeight}
      in:scale={{ start: 0.96, duration: motionMs / 2 }}
      style="left: {Math.max(8, Math.min(menu.x, window.innerWidth - menuWidth - 8))}px; top: {Math.max(
        8,
        Math.min(menu.y, window.innerHeight - menuHeight - 8)
      )}px;"
      class="fixed w-60 rounded-2xl bg-raised p-1.5 text-[12.5px] shadow-[0_18px_48px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
    >
      {#if menu.kind === "name"}
        {@const renaming = menu.folderId !== undefined}
        <form onsubmit={saveName} class="p-1">
          <label class="block px-1 pb-1.5 text-[11px] font-medium text-muted" for="spox-folder-name">
            {renaming ? t("Klasörün adı") : t("Yeni klasör")}
          </label>
          <input
            id="spox-folder-name"
            type="text"
            maxlength="60"
            autocomplete="off"
            placeholder={t("Örneğin: Spor")}
            bind:value={folderName}
            use:focusAndSelect
            class="w-full rounded-lg bg-page px-2.5 py-1.5 text-ink placeholder-faint outline-none ring-1 ring-white/[0.06] focus:ring-accent/45"
          />
          <button
            type="submit"
            disabled={!folderName.trim()}
            class="mt-1.5 w-full rounded-lg bg-accent/18 py-1.5 font-medium text-accent-soft transition-opacity disabled:opacity-40"
          >
            {renaming ? t("Kaydet") : t("Oluştur")}
          </button>
        </form>
      {:else if menu.kind === "add"}
        <button
          type="button"
          role="menuitem"
          class={MENU_ITEM}
          onclick={() => {
            menu = null;
            onCreatePlaylist();
          }}
        >
          <Icon name="plus" size={13} />
          <span>{t("Yeni çalma listesi")}</span>
        </button>
        <button type="button" role="menuitem" class={MENU_ITEM} onclick={() => askName({})}>
          <Icon name="folder-plus" size={13} />
          <span>{t("Yeni klasör")}</span>
        </button>
        <button
          type="button"
          role="menuitem"
          class={MENU_ITEM}
          onclick={() => {
            menu = null;
            appState.linkModal = { link: "" };
          }}
        >
          <Icon name="link" size={13} />
          <span>{t("Spotify bağlantısıyla ekle")}</span>
        </button>
        <div class="mt-1 border-t border-white/[0.06] px-2.5 pt-2 pb-1 text-[11px] text-muted">{t("Sıralama")}</div>
        {#each PLAYLIST_SORTS as sort (sort.id)}
          <button
            type="button"
            role="menuitemradio"
            aria-checked={appState.playlistSort === sort.id}
            class="{MENU_ITEM} justify-between !py-1.5"
            onclick={() => {
              appState.setPlaylistSort(sort.id);
              menu = null;
            }}
          >
            <span>{sort.label}</span>
            {#if appState.playlistSort === sort.id}
              <Icon name="check" size={12} class="text-accent-soft" />
            {/if}
          </button>
        {/each}
      {:else if menu.kind === "folder"}
        {@const folderId = menu.folderId}
        {@const inSpotify = appState.playlistFolders.find((f) => f.id === folderId)?.spotifyName}
        {@const forBlends = appState.playlistFolders.find((f) => f.id === folderId)?.blends}
        {@const hasCover = Boolean(appState.playlistFolders.find((f) => f.id === folderId)?.cover)}
        {@const name = appState.playlistFolders.find((f) => f.id === folderId)?.name ?? ""}
        <div dir="auto" class="truncate border-b border-white/[0.06] px-2.5 py-2 text-xs font-medium text-ink">
          {name}
        </div>
        {#if forBlends}
          <button
            type="button"
            role="menuitem"
            class="{MENU_ITEM} mt-1"
            onclick={() => {
              menu = null;
              appState.blendModal = true;
            }}
          >
            <Icon name="heart-filled" size={13} />
            <span>{t("Blend Oluştur")}</span>
          </button>
        {/if}
        <button
          type="button"
          role="menuitem"
          class="{MENU_ITEM} mt-1"
          onclick={() => togglePinFolder(folderId, name)}
        >
          <Icon name="pin" size={13} />
          <span>{appState.isPlaylistPinned(folderId) ? t("Sabitlemeyi kaldır") : t("Üste sabitle")}</span>
        </button>
        <button type="button" role="menuitem" class={MENU_ITEM} onclick={() => askName({ folderId })}>
          <Icon name="folder" size={13} />
          <span>{t("Yeniden adlandır")}</span>
        </button>
        <button type="button" role="menuitem" class={MENU_ITEM} onclick={() => pickCover(folderId)}>
          <Icon name="image" size={13} />
          <span>{hasCover ? t("Kapak fotoğrafını değiştir") : t("Kapak fotoğrafı seç")}</span>
        </button>
        {#if hasCover}
          <button
            type="button"
            role="menuitem"
            class={MENU_ITEM}
            onclick={() => {
              appState.setPlaylistFolderCover(folderId, undefined);
              menu = null;
            }}
          >
            <Icon name="refresh" size={13} />
            <span>{t("Kapak fotoğrafını kaldır")}</span>
          </button>
        {/if}
        {@const inside = inFolderNow(folderId)}
        {#if inside.length > 0 && (inSpotify === undefined || appState.folderDiffersInSpotify(folderId, inside))}
          <button type="button" role="menuitem" class={MENU_ITEM} onclick={() => void saveToSpotify(folderId)}>
            <Icon name="command" size={13} />
            <span>{inSpotify === undefined ? t("Spotify'a da kaydet") : t("Spotify'da da güncelle")}</span>
          </button>
        {/if}
        {#if inSpotify !== undefined}
          <button type="button" role="menuitem" class={MENU_ITEM} onclick={() => void removeFromSpotify(folderId)}>
            <Icon name="logout" size={13} />
            <span>{t("Spotify'dan kaldır (Spox'ta kalır)")}</span>
          </button>
        {/if}
        <button type="button" role="menuitem" class={MENU_ITEM} onclick={() => removeFolder(folderId)}>
          <Icon name="close" size={13} />
          <span>{t("Klasörü sil (listeler kalır)")}</span>
        </button>
      {:else}
        {@const playlist = menu.playlist}
        {@const current = appState.playlistFolderOf[playlist.id]}
        <div dir="auto" class="truncate border-b border-white/[0.06] px-2.5 py-2 text-xs font-medium text-ink">
          {playlist.name}
        </div>
        <button type="button" role="menuitem" class="{MENU_ITEM} mt-1" onclick={() => togglePin(playlist)}>
          <Icon name="pin" size={13} />
          <span>{appState.isPlaylistPinned(playlist.id) ? t("Sabitlemeyi kaldır") : t("Üste sabitle")}</span>
        </button>
        <button
          type="button"
          role="menuitem"
          class={MENU_ITEM}
          onclick={() => {
            void spotifyStore.enqueuePlaylist(playlist.id, playlist.uri);
            menu = null;
          }}
        >
          <Icon name="queue" size={13} />
          <span>{t("Sıraya ekle")}</span>
        </button>
        {#if current}
          <button type="button" role="menuitem" class={MENU_ITEM} onclick={() => moveToFolder(playlist.id, null)}>
            <Icon name="close" size={13} />
            <span>{t("Klasörden çıkar")}</span>
          </button>
        {/if}
        <div class="mt-1 border-t border-white/[0.06] px-2.5 pt-2 pb-1 text-[11px] text-muted">{t("Klasöre taşı")}</div>
        <div class="max-h-44 overflow-y-auto">
          {#each appState.playlistFolders as folder (folder.id)}
            <button
              type="button"
              role="menuitem"
              disabled={current === folder.id}
              class="{MENU_ITEM} !py-1.5 disabled:text-accent-soft"
              onclick={() => moveToFolder(playlist.id, folder.id)}
            >
              <Icon name="folder" size={13} class="shrink-0" />
              <span dir="auto" class="min-w-0 flex-1 truncate">{folder.name}</span>
              {#if current === folder.id}<Icon name="check" size={12} />{/if}
            </button>
          {/each}
        </div>
        <button type="button" role="menuitem" class="{MENU_ITEM} !py-1.5" onclick={() => askName({ playlistId: playlist.id })}>
          <Icon name="folder-plus" size={13} />
          <span>{t("Yeni klasör…")}</span>
        </button>
      {/if}
    </div>
  </div>
{/if}
