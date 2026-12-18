<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { tabsStore } from "../stores/tabs.svelte";
  import { appState } from "../stores/app.svelte";
  import { isTauriRuntime } from "../ipc/commands";
  import Icon from "./Icon.svelte";

  let draggingId = $state<string | null>(null);
  let dragOverId = $state<string | null>(null);
  let isMaximized = $state(false);

  onMount(() => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    void win.isMaximized().then((m) => (isMaximized = m));
    let unlisten: (() => void) | null = null;
    void win
      .onResized(() => {
        void win.isMaximized().then((m) => (isMaximized = m));
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => unlisten?.();
  });

  function addQuickTab() {
    tabsStore.openTab({
      id: "search",
      title: "Keşfet & Ara",
      kind: "search",
    });
  }

  function handleDragStart(id: string, e: DragEvent) {
    draggingId = id;
    if (e.dataTransfer) {
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setData("text/plain", id);
    }
  }

  function handleDragOver(id: string, e: DragEvent) {
    e.preventDefault();
    if (draggingId && draggingId !== id) {
      dragOverId = id;
    }
  }

  function handleDrop(targetId: string, e: DragEvent) {
    e.preventDefault();
    if (draggingId) {
      tabsStore.reorderTab(draggingId, targetId);
    }
    draggingId = null;
    dragOverId = null;
  }

  function handleDragEnd() {
    draggingId = null;
    dragOverId = null;
  }

  async function minimizeWin() {
    if (isTauriRuntime()) await getCurrentWindow().minimize();
  }

  async function toggleMaximizeWin() {
    if (isTauriRuntime()) {
      const win = getCurrentWindow();
      await win.toggleMaximize();
      isMaximized = await win.isMaximized();
    }
  }

  async function closeWin() {
    if (isTauriRuntime()) await getCurrentWindow().close();
  }
</script>

<header class="flex h-11 shrink-0 items-center bg-[#111214] pl-3">
  <div
    data-tauri-drag-region
    ondblclick={toggleMaximizeWin}
    role="presentation"
    class="mr-2 flex h-full items-center gap-2 pl-0.5 text-[13px] font-medium tracking-tight text-[#d8dce3]"
  >
    <span class="pointer-events-none flex h-5 w-5 items-center justify-center rounded-md bg-white/[0.07] text-[#eceef2]">
      <Icon name="music" size={12} />
    </span>
    <span class="pointer-events-none">Spox</span>
  </div>

  <div class="flex min-w-0 items-center gap-1 overflow-x-auto py-1">
    {#each tabsStore.tabs as tab (tab.id)}
      {@const isActive = tabsStore.activeTabId === tab.id}
      {@const isSplit = tabsStore.splitTabId === tab.id}
      <div
        role="tab"
        tabindex="0"
        draggable="true"
        aria-selected={isActive}
        onclick={() => tabsStore.setActive(tab.id)}
        onkeydown={(e) => e.key === "Enter" && tabsStore.setActive(tab.id)}
        ondblclick={() => tabsStore.togglePin(tab.id)}
        oncontextmenu={(e) => {
          e.preventDefault();
          tabsStore.toggleSplit(tab.id);
        }}
        ondragstart={(e) => handleDragStart(tab.id, e)}
        ondragover={(e) => handleDragOver(tab.id, e)}
        ondrop={(e) => handleDrop(tab.id, e)}
        ondragend={handleDragEnd}
        class="group flex h-7 max-w-44 shrink-0 cursor-pointer items-center gap-1.5 rounded-lg px-2.5 text-[12px] transition-colors {isActive
          ? 'bg-[#1f2127] text-[#eceef2]'
          : isSplit
            ? 'bg-white/[0.05] text-[#c7cbd4]'
            : 'text-[#878c98] hover:bg-white/[0.04] hover:text-[#d0d4dc]'} {dragOverId === tab.id
          ? 'ring-1 ring-white/25'
          : ''} {draggingId === tab.id ? 'opacity-50' : ''}"
        title="Sürükle: Sırala • Çift tık: Sabitle • Sağ tık: Yan panelde aç"
      >
        {#if tab.pinned}
          <Icon name="pin" size={11} class="shrink-0 text-[#727783]" />
        {/if}
        <span class="truncate">{tab.title}</span>
        {#if !tab.pinned}
          <button
            type="button"
            onclick={(e) => {
              e.stopPropagation();
              tabsStore.closeTab(tab.id);
            }}
            class="ml-0.5 flex h-4 w-4 items-center justify-center rounded text-[#6f7480] opacity-0 transition-opacity hover:bg-white/10 hover:text-[#eceef2] group-hover:opacity-100"
            aria-label="Sekmeyi kapat"
          >
            <Icon name="close" size={11} />
          </button>
        {/if}
      </div>
    {/each}

    <button
      type="button"
      onclick={addQuickTab}
      class="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-[#757a86] transition-colors hover:bg-white/[0.05] hover:text-[#d8dce3]"
      title="Yeni sekme (Ctrl+T)"
      aria-label="Yeni sekme"
    >
      <Icon name="plus" size={14} />
    </button>
  </div>

  <!-- Draggable empty window chrome area -->
  <div
    data-tauri-drag-region
    ondblclick={toggleMaximizeWin}
    role="presentation"
    class="h-full min-w-8 flex-1"
  ></div>

  <div class="flex shrink-0 items-center gap-1 pr-2">
    <button
      type="button"
      onclick={() => tabsStore.toggleSplit()}
      class="flex h-7 items-center gap-1.5 rounded-lg px-2 text-[12px] transition-colors {tabsStore.splitTabId
        ? 'bg-white/[0.09] text-[#eceef2]'
        : 'text-[#838894] hover:bg-white/[0.045] hover:text-[#d0d4dc]'}"
      title="Yan yana görünüm (Ctrl+\)"
    >
      <Icon name="split" size={14} />
      <span class="hidden md:inline">Böl</span>
    </button>

    <button
      type="button"
      onclick={() => appState.toggleEcoMode()}
      class="flex h-7 items-center gap-1.5 rounded-lg px-2 text-[12px] transition-colors {appState.ecoMode
        ? 'bg-[#252822] text-[#b8d4a3]'
        : 'text-[#838894] hover:bg-white/[0.045] hover:text-[#d0d4dc]'}"
      title="Eco / Güç Tasarrufu Modu"
    >
      <Icon name="leaf" size={14} />
      <span class="hidden md:inline">Eco</span>
    </button>

    <button
      type="button"
      onclick={() => appState.toggleCommandPalette()}
      class="flex h-7 items-center gap-1.5 rounded-lg bg-white/[0.04] px-2 text-[11px] text-[#8b909c] transition-colors hover:bg-white/[0.08] hover:text-[#eceef2]"
      title="Komut Paleti (Ctrl+K)"
    >
      <Icon name="command" size={12} />
      <span class="hidden sm:inline">Ctrl K</span>
    </button>
  </div>

  <!-- Integrated native window controls -->
  <div class="flex h-full shrink-0 items-stretch border-l border-white/[0.05]">
    <button
      type="button"
      onclick={minimizeWin}
      class="flex w-11 items-center justify-center text-[#878c98] transition-colors hover:bg-white/[0.06] hover:text-[#eceef2]"
      title="Simge durumuna küçült"
      aria-label="Küçült"
    >
      <Icon name="win-min" size={13} />
    </button>
    <button
      type="button"
      onclick={toggleMaximizeWin}
      class="flex w-11 items-center justify-center text-[#878c98] transition-colors hover:bg-white/[0.06] hover:text-[#eceef2]"
      title={isMaximized ? "Önceki boyut" : "Ekranı kapla"}
      aria-label={isMaximized ? "Önceki boyut" : "Ekranı kapla"}
    >
      <Icon name={isMaximized ? "win-restore" : "win-max"} size={12} />
    </button>
    <button
      type="button"
      onclick={closeWin}
      class="flex w-11 items-center justify-center text-[#878c98] transition-colors hover:bg-[#c42b1c] hover:text-white"
      title="Kapat (Eco Tray açıksa tepsiye iner)"
      aria-label="Kapat"
    >
      <Icon name="close" size={14} />
    </button>
  </div>
</header>
