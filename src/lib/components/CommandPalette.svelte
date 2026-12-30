<script lang="ts">
  import { t } from "../i18n";
  import { tick } from "svelte";
  import { appState } from "../stores/app.svelte";
  import { jamStore } from "../stores/jam.svelte";
  import { look } from "../stores/look.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import { toggleMiniPlayer } from "../ipc/commands";
  import { keysOf, type ShortcutId } from "../shortcuts";
  import Icon from "./Icon.svelte";
  import KeyCaps from "./KeyCaps.svelte";

  let query = $state("");
  let selectedIndex = $state(0);
  let inputEl = $state<HTMLInputElement | null>(null);

  const actions: { id: string; label: string; hint: string; keys?: ShortcutId; run: () => void }[] = [
    { id: "classic", label: t("Yerleşim: Klasik"), hint: t("Görünüm"), run: () => appState.setLayout("classic") },
    { id: "compact", label: t("Yerleşim: Kompakt"), hint: t("Görünüm"), run: () => appState.setLayout("compact") },
    { id: "zen", label: t("Yerleşim: Odak (Zen)"), hint: t("Görünüm"), run: () => appState.setLayout("zen") },
    { id: "arrange", label: t("Parçaların Yerini Değiştir"), hint: t("Görünüm"), run: () => (look.arranging = true) },
    { id: "theme", label: t("Tema Değiştir (Koyu / Açık)"), hint: t("Görünüm"), run: () => appState.toggleTheme() },
    { id: "eco", label: t("Eco / Güç Tasarrufu Modunu Değiştir"), hint: t("Güç"), run: () => appState.toggleEcoMode() },
    { id: "pos", label: t("Oynatıcı Çubuğunu Üste / Alta Taşı"), hint: t("Yerleşim"), run: () => appState.togglePlayerPosition() },
    { id: "split", label: t("Sağ Paneli Aç / Kapat (Albüm Bilgisi & Sıra)"), hint: "Panel", keys: "panel", run: () => look.toggleSide() },
    { id: "lyrics", label: t("Şarkı Sözleri (Büyük Ekran)"), hint: t("Görünüm"), keys: "lyrics", run: () => tabsStore.toggleLyricsMain() },
    { id: "zoom-in", label: t("Arayüzü Büyüt"), hint: t("Ölçek"), keys: "zoomIn", run: () => appState.nudgeUiScale(0.05) },
    { id: "zoom-out", label: t("Arayüzü Küçült"), hint: t("Ölçek"), keys: "zoomOut", run: () => appState.nudgeUiScale(-0.05) },
    { id: "zoom-reset", label: t("Arayüz Ölçeğini Sıfırla"), hint: t("Ölçek"), keys: "zoomReset", run: () => appState.resetUiScale() },
    { id: "mini", label: t("Mini Oynatıcıyı Aç / Kapat"), hint: t("Pencere"), keys: "mini", run: () => void toggleMiniPlayer() },
    {
      id: "search",
      label: t("Keşfet & Ara Sayfasına Git"),
      hint: t("Gezinme"),
      run: () => tabsStore.openTab({ id: "search", title: t("Keşfet & Ara"), kind: "search" }),
    },
    {
      id: "link",
      label: t("Spotify Bağlantısı Aç / Ekle"),
      hint: t("Gezinme"),
      run: () => (appState.linkModal = { link: "" }),
    },
    { id: "alarm", label: t("Müzikle Uyan"), hint: t("Oynatıcı"), run: () => (appState.alarmModal = true) },
    { id: "tour", label: t("Tanıtım turu"), hint: t("Yardım"), run: () => (appState.tourOpen = true) },
    {
      id: "blend",
      label: t("Blend Oluştur"),
      hint: t("Arkadaşlarla"),
      run: () => (appState.blendModal = true),
    },
    {
      id: "jam-start",
      label: t("Jam Başlat"),
      hint: t("Arkadaşlarla"),
      run: () => {
        if (jamStore.current) jamStore.show();
        else void jamStore.start();
      },
    },
    {
      id: "jam",
      label: t("Bağlantıyla Jam'e katıl"),
      hint: t("Arkadaşlarla"),
      run: () => (appState.linkModal = { link: "" }),
    },
    {
      id: "people",
      label: t("Kişi / Profil Ara"),
      hint: t("Gezinme"),
      run: () => {
        appState.searchPeopleFirst = true;
        tabsStore.openTab({ id: "search", title: t("Keşfet & Ara"), kind: "search" });
      },
    },
    {
      id: "smart",
      label: t("Akıllı Listeler"),
      hint: t("Sayfa"),
      run: () => tabsStore.openTab({ id: "smart", title: t("Akıllı Listeler"), kind: "smart" }),
    },
    {
      id: "recap",
      label: t("Spox Özeti"),
      hint: t("Sayfa"),
      run: () => tabsStore.openTab({ id: "recap", title: t("Spox Özeti"), kind: "recap" }),
    },
    {
      id: "podcasts",
      label: t("Podcastler Sayfasını Aç"),
      hint: t("Gezinme"),
      keys: "podcasts",
      run: () => tabsStore.openTab({ id: "podcasts", title: t("Podcastler"), kind: "podcasts" }),
    },
    {
      id: "settings",
      label: t("Ayarları Aç"),
      hint: t("Sistem"),
      keys: "settings",
      run: () => tabsStore.openTab({ id: "settings", title: t("Ayarlar"), kind: "settings" }),
    },
    {
      id: "shortcuts",
      label: t("Klavye Kısayolları"),
      hint: t("Sistem"),
      keys: "shortcuts",
      run: () => {
        appState.settingsSection = "keys";
        tabsStore.openTab({ id: "settings", title: t("Ayarlar"), kind: "settings" });
      },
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
      class="w-full max-w-md overflow-hidden rounded-2xl bg-raised shadow-[0_24px_60px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
    >
      <div class="flex items-center gap-2.5 border-b border-white/[0.06] px-4 py-3">
        <Icon name="search" size={15} class="text-muted" />
        <input
          bind:this={inputEl}
          type="text"
          bind:value={query}
          placeholder={t("Komut veya sayfa ara...")}
          class="w-full bg-transparent text-[13px] text-ink placeholder-faint outline-none"
        />
      </div>

      <ul class="max-h-72 overflow-y-auto p-1.5">
        {#each filtered as action, idx (action.id)}
          <li>
            <button
              type="button"
              onmouseenter={() => (selectedIndex = idx)}
              onclick={() => execute(action.run)}
              class="flex w-full items-center justify-between rounded-xl px-3 py-2 text-start text-[13px] transition-colors {selectedIndex ===
              idx
                ? 'bg-white/[0.08] text-ink'
                : 'text-dim'}"
            >
              <span>{action.label}</span>
              {#if action.keys && keysOf(action.keys)[0]}
                <KeyCaps combo={keysOf(action.keys)[0]} />
              {:else}
                <span class="text-[11px] text-faint">{action.hint}</span>
              {/if}
            </button>
          </li>
        {:else}
          <li class="px-3 py-6 text-center text-xs text-faint">{t("Eşleşen komut bulunamadı.")}</li>
        {/each}
      </ul>
    </div>
  </div>
{/if}
