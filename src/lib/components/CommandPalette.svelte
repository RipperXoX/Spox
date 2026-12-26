<script lang="ts">
  import { tick } from "svelte";
  import { appState } from "../stores/app.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import { toggleMiniPlayer } from "../ipc/commands";
  import { MOD_KEY } from "../platform";
  import Icon from "./Icon.svelte";

  let query = $state("");
  let selectedIndex = $state(0);
  let inputEl = $state<HTMLInputElement | null>(null);

  const actions = [
    { id: "classic", label: "Yerleşim: Klasik", hint: "Görünüm", run: () => appState.setLayout("classic") },
    { id: "compact", label: "Yerleşim: Kompakt", hint: "Görünüm", run: () => appState.setLayout("compact") },
    { id: "zen", label: "Yerleşim: Odak (Zen)", hint: "Görünüm", run: () => appState.setLayout("zen") },
    { id: "theme", label: "Tema Değiştir (Koyu / Açık)", hint: "Görünüm", run: () => appState.toggleTheme() },
    { id: "eco", label: "Eco / Güç Tasarrufu Modunu Değiştir", hint: "Güç", run: () => appState.toggleEcoMode() },
    { id: "pos", label: "Oynatıcı Çubuğunu Üste / Alta Taşı", hint: "Yerleşim", run: () => appState.togglePlayerPosition() },
    { id: "split", label: "Sağ Paneli Aç / Kapat (Albüm Bilgisi & Sıra)", hint: "Panel", run: () => tabsStore.toggleSplit() },
    { id: "lyrics", label: "Şarkı Sözleri (Büyük Ekran)", hint: "Görünüm", run: () => tabsStore.toggleLyricsMain() },
    { id: "zoom-in", label: `Arayüzü Büyüt (${MOD_KEY} +)`, hint: "Ölçek", run: () => appState.nudgeUiScale(0.05) },
    { id: "zoom-out", label: `Arayüzü Küçült (${MOD_KEY} -)`, hint: "Ölçek", run: () => appState.nudgeUiScale(-0.05) },
    { id: "zoom-reset", label: `Arayüz Ölçeğini Sıfırla (${MOD_KEY} 0)`, hint: "Ölçek", run: () => appState.resetUiScale() },
    { id: "mini", label: "Mini Oynatıcıyı Aç / Kapat", hint: "Pencere", run: () => void toggleMiniPlayer() },
    {
      id: "search",
      label: "Keşfet & Ara Sayfasına Git",
      hint: "Gezinme",
      run: () => tabsStore.openTab({ id: "search", title: "Keşfet & Ara", kind: "search" }),
    },
    {
      id: "link",
      label: "Spotify Bağlantısı Aç / Ekle",
      hint: "Gezinme",
      run: () => (appState.linkModal = { link: "" }),
    },
    {
      id: "people",
      label: "Kişi / Profil Ara",
      hint: "Gezinme",
      run: () => {
        appState.searchPeopleFirst = true;
        tabsStore.openTab({ id: "search", title: "Keşfet & Ara", kind: "search" });
      },
    },
    {
      id: "podcasts",
      label: "Podcastler Sayfasını Aç",
      hint: "Gezinme",
      run: () => tabsStore.openTab({ id: "podcasts", title: "Podcastler", kind: "podcasts" }),
    },
    {
      id: "settings",
      label: "Ayarları Aç",
      hint: "Sistem",
      run: () => tabsStore.openTab({ id: "settings", title: "Ayarlar", kind: "settings" }),
    },
  ];

  const filtered = $derived(
    actions.filter((a) => a.label.toLowerCase().includes(query.trim().toLowerCase()))
  );

  $effect(() => {
    if (selectedIndex >= filtered.length) {
      selectedIndex = 0;
    }
  });

  // Autofocus input & bind window keyboard controls when opened; always reset query on close.
  $effect(() => {
    if (!appState.commandPaletteOpen) {
      query = "";
      selectedIndex = 0;
      return;
    }
    void tick().then(() => {
      inputEl?.focus();
    });
    const onKey = (e: KeyboardEvent) => handleKeyDown(e);
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  function close() {
    query = "";
    selectedIndex = 0;
    appState.commandPaletteOpen = false;
  }

  function execute(run: () => void) {
    run();
    close();
  }

  function handleKeyDown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      close();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      selectedIndex = filtered.length ? (selectedIndex + 1) % filtered.length : 0;
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      selectedIndex = filtered.length ? (selectedIndex - 1 + filtered.length) % filtered.length : 0;
    } else if (e.key === "Enter" && filtered[selectedIndex]) {
      e.preventDefault();
      execute(filtered[selectedIndex].run);
    }
  }
</script>

{#if appState.commandPaletteOpen}
  <div
    class="fixed inset-0 z-50 flex items-start justify-center bg-black/50 pt-24 backdrop-blur-[2px]"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    onclick={(e) => {
      if (e.target === e.currentTarget) close();
    }}
    onkeydown={(e) => e.key === "Escape" && close()}
  >
    <div
      class="w-full max-w-md overflow-hidden rounded-2xl bg-[#1d1f24] shadow-[0_24px_60px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
    >
      <div class="flex items-center gap-2.5 border-b border-white/[0.06] px-4 py-3">
        <Icon name="search" size={15} class="text-[#787d89]" />
        <input
          bind:this={inputEl}
          type="text"
          bind:value={query}
          placeholder="Komut veya sayfa ara..."
          class="w-full bg-transparent text-[13px] text-[#eceef2] placeholder-[#686d78] outline-none"
        />
      </div>

      <ul class="max-h-72 overflow-y-auto p-1.5">
        {#each filtered as action, idx (action.id)}
          <li>
            <button
              type="button"
              onmouseenter={() => (selectedIndex = idx)}
              onclick={() => execute(action.run)}
              class="flex w-full items-center justify-between rounded-xl px-3 py-2 text-left text-[13px] transition-colors {selectedIndex ===
              idx
                ? 'bg-white/[0.08] text-[#eceef2]'
                : 'text-[#b6bac4]'}"
            >
              <span>{action.label}</span>
              <span class="text-[11px] text-[#6d727e]">{action.hint}</span>
            </button>
          </li>
        {:else}
          <li class="px-3 py-6 text-center text-xs text-[#6d727e]">Eşleşen komut bulunamadı.</li>
        {/each}
      </ul>
    </div>
  </div>
{/if}
