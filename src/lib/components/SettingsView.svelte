<script module lang="ts">
  type Section = "general" | "look" | "sound" | "saving" | "advanced";

  let memSection: Section = "general";
</script>

<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import {
    clearDiagnosticLogs,
    clearWebsdkClient,
    removeSoloist,
    getAudioOutputDevice,
    getAutostartEnabled,
    getDiagnosticLogs,
    getResourceUsage,
    listAudioOutputDevices,
    loginWebsdkClient,
    setAudioOutputDevice,
    setAutostartEnabled,
    trimMemory,
    type ResourceUsage,
    type SystemHealth,
    type UpdateInfo,
  } from "../ipc/commands";
  import {
    appState,
    FULLSCREEN_BACKGROUNDS,
    THEMES,
    UI_SCALE_PRESETS,
    type LayoutProfile,
  } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { BUTTON, DANGER, PRIMARY } from "../buttonStyles";
  import ClientIdGuide from "./ClientIdGuide.svelte";
  import SoloistGuide from "./SoloistGuide.svelte";
  import ColorPicker from "./ColorPicker.svelte";
  import EqualizerPanel from "./EqualizerPanel.svelte";
  import GlobalShortcutsPanel from "./GlobalShortcutsPanel.svelte";
  import Icon from "./Icon.svelte";
  import ObsPanel from "./ObsPanel.svelte";
  import Segmented from "./Segmented.svelte";
  import SettingRow from "./SettingRow.svelte";
  import Toggle from "./Toggle.svelte";
  import { FULLSCREEN_KEY, IS_MAC, MOD_KEY, WEB_SDK_SUPPORTED } from "../platform";

  interface Props {
    health: SystemHealth | null;
    ecoTrayEnabled: boolean;
    discordRpcEnabled: boolean;
    audioQualityKbps: number;
    audioQualityBusy: boolean;
    availableUpdate: UpdateInfo | null;
    checkingUpdate: boolean;
    installingUpdate: boolean;
    onToggleEcoTray: () => void;
    onToggleDiscordRpc: () => void;
    onSetAudioQuality: (kbps: number) => void;
    onCheckForUpdate: () => void;
    onInstallUpdate: () => void;
  }

  let {
    health,
    ecoTrayEnabled,
    discordRpcEnabled,
    audioQualityKbps,
    audioQualityBusy,
    availableUpdate,
    checkingUpdate,
    installingUpdate,
    onToggleEcoTray,
    onToggleDiscordRpc,
    onSetAudioQuality,
    onCheckForUpdate,
    onInstallUpdate,
  }: Props = $props();

  const SECTIONS: { id: Section; label: string }[] = [
    { id: "general", label: "Genel" },
    { id: "look", label: "Görünüm" },
    { id: "sound", label: "Ses" },
    { id: "saving", label: "Tasarruf" },
    { id: "advanced", label: "Gelişmiş" },
  ];
  const LAYOUTS: { value: LayoutProfile; label: string }[] = [
    { value: "classic", label: "Klasik" },
    { value: "compact", label: "Kompakt" },
    { value: "zen", label: "Zen" },
  ];
  const QUALITIES = [
    { value: 96, label: "Düşük" },
    { value: 160, label: "Normal" },
    { value: 320, label: "Yüksek" },
  ];
  const CROSSFADES = [0, 3, 5, 8, 12].map((s) => ({ value: s, label: s ? `${s} sn` : "Kapalı" }));
  const CLEAN_INTERVALS = [0, 3, 5, 10, 15].map((m) => ({ value: m, label: m ? `${m} dk` : "Kapalı" }));
  const ECO_OPTIONS: { title: string; hint?: string; on: () => boolean; toggle: () => void }[] = [
    {
      title: "Pile geçince kendiliğinden aç",
      on: () => appState.ecoAutoBattery,
      toggle: () => appState.toggleEcoAutoBattery(),
    },
    {
      title: "Sözleri ve şarkı bilgisini yükleme",
      on: () => appState.ecoMinimalPanels,
      toggle: () => appState.toggleEcoMinimalPanels(),
    },
    {
      title: "Sırada yalnızca 5 şarkı göster",
      on: () => appState.ecoLimitQueue5,
      toggle: () => appState.toggleEcoLimitQueue5(),
    },
    {
      title: "Listelerdeki küçük kapakları gizle",
      on: () => appState.ecoHideRowCovers,
      toggle: () => appState.toggleEcoHideRowCovers(),
    },
    {
      title: "Kenar çubuğunu gizle",
      on: () => appState.ecoAutoZen,
      toggle: () => appState.toggleEcoAutoZen(),
    },
    {
      title: "Pencere gizlenince belleği temizle",
      on: () => appState.ecoTrimMemory,
      toggle: () => appState.toggleEcoTrimMemory(),
    },
    {
      title: "Ses kalitesini Normal'e düşür",
      hint: "İndirilmiş şarkın varsa düşmez, çünkü onlar yalnızca indikleri kalitede çalar.",
      on: () => appState.ecoLowerBitrate,
      toggle: () => appState.toggleEcoLowerBitrate(),
    },
    {
      title: "Discord'da göstermeyi durdur",
      on: () => appState.ecoPauseDiscord,
      toggle: () => appState.toggleEcoPauseDiscord(),
    },
  ];
  // An engine that cannot play is the reason to be here, so its settings come first.
  const engineFailed = untrack(() =>
    Boolean(
      spotifyStore.localEngine?.lastError ||
        (spotifyStore.audioEngineMode !== "native" && spotifyStore.officialError)
    )
  );
  let section = $state<Section>(engineFailed ? "advanced" : memSection);
  let ecoDetails = $state(false);

  let usage = $state<ResourceUsage | null>(null);
  let diagLogs = $state<string[]>([]);
  let diagOpen = $state(false);
  let trimmingMemory = $state(false);
  let autostartEnabled = $state(false);
  let autostartBusy = $state(false);
  let audioOutputDevices = $state<string[]>([]);
  let selectedAudioOutput = $state<string>("");
  let audioOutputBusy = $state(false);
  let audioOutputMenuOpen = $state(false);

  async function handleSelectAudioOutput(nextVal: string) {
    if (audioOutputBusy) return;
    audioOutputBusy = true;
    selectedAudioOutput = nextVal;
    try {
      const applied = await setAudioOutputDevice(nextVal || null);
      selectedAudioOutput = applied ?? "";
      spotifyStore.showToast(
        applied ? `Ses çıkışı: ${applied}` : "Ses çıkışı: Sistem Varsayılanı"
      );
    } catch (err) {
      spotifyStore.showToast(`Ses çıkışı değiştirilemedi: ${String(err)}`);
    } finally {
      audioOutputBusy = false;
    }
  }

  async function handleToggleAutostart() {
    if (autostartBusy) return;
    autostartBusy = true;
    try {
      const next = !autostartEnabled;
      autostartEnabled = await setAutostartEnabled(next);
      spotifyStore.showToast(
        autostartEnabled
          ? "Spox bilgisayar açıldığında otomatik başlatılacak"
          : "Otomatik başlatma kapatıldı"
      );
    } catch (err) {
      spotifyStore.showToast(`Başlangıç ayarı güncellenemedi: ${String(err)}`);
    } finally {
      autostartBusy = false;
    }
  }

  async function handleTrimMemory() {
    if (trimmingMemory) return;
    trimmingMemory = true;
    const beforeMb = usage?.totalRamMb ?? null;
    try {
      spotifyStore.pruneInactiveMemory(new Set(), false);
      await trimMemory();
      appState.markMemoryCleaned();
      await new Promise((r) => setTimeout(r, 180));
      const next = await getResourceUsage();
      usage = next;
      if (beforeMb !== null && beforeMb > next.totalRamMb + 1) {
        const saved = Math.round(beforeMb - next.totalRamMb);
        spotifyStore.showToast(`Bellek sıkıştırıldı (~${saved} MB serbest bırakıldı)`);
      } else {
        spotifyStore.showToast("Bellek sıkıştırıldı");
      }
    } finally {
      trimmingMemory = false;
    }
  }

  function formatTime(ts: number): string {
    return new Date(ts).toLocaleTimeString("tr-TR", { hour: "2-digit", minute: "2-digit" });
  }

  async function refreshDiagLogs() {
    diagLogs = await getDiagnosticLogs();
  }

  async function copyDiagLogs() {
    await refreshDiagLogs();
    const text = diagLogs.length > 0 ? diagLogs.join("\n") : "Henüz hata kaydı yok.";
    try {
      await navigator.clipboard.writeText(text);
      spotifyStore.showToast("Hata logu panoya kopyalandı");
    } catch {
      spotifyStore.showToast("Log kopyalanamadı");
    }
  }

  let showClientIdEditor = $state(false);
  let clientIdGuideEl = $state<HTMLElement | null>(null);
  let websdkLoginBusy = $state(false);

  let soloistGuide = $state<"setup" | "update" | null>(null);
  let soloistGuideEl = $state<HTMLElement | null>(null);
  let confirmRemoveSoloist = $state(false);
  const soloistDays = $derived(spotifyStore.soloist?.expiresInDays ?? null);
  const soloistInstalled = $derived(
    Boolean(spotifyStore.soloist?.installed && spotifyStore.soloist.keySaved)
  );

  const soloistSignedOut = $derived(
    soloistInstalled &&
      !spotifyStore.soloistExpired &&
      spotifyStore.audioEngineMode === "soloist" &&
      !spotifyStore.officialReady &&
      !spotifyStore.officialBusy &&
      spotifyStore.officialError !== null
  );

  onMount(() => void spotifyStore.refreshSoloist());

  async function openSoloistGuide(kind: "setup" | "update") {
    soloistGuide = kind;
    await tick();
    soloistGuideEl?.scrollIntoView({ behavior: "smooth", block: "center" });
  }

  async function useSoloistEngine() {
    if (!soloistInstalled) return openSoloistGuide("setup");
    if (spotifyStore.soloistExpired) return openSoloistGuide("update");
    await spotifyStore.setAudioEngineMode("soloist");
    if (spotifyStore.audioEngineMode === "soloist" && !spotifyStore.officialReady) {
      await openSoloistGuide("setup");
    }
  }

  async function onSoloistReady() {
    soloistGuide = null;
    await spotifyStore.setAudioEngineMode("soloist");
    if (!spotifyStore.officialReady) return;
    spotifyStore.errorMessage = null;
    spotifyStore.showToast("Soloist hazır, şarkılar artık onunla çalıyor");
  }

  async function deleteSoloist() {
    confirmRemoveSoloist = false;
    soloistGuide = null;
    try {
      if (spotifyStore.audioEngineMode === "soloist") await spotifyStore.setAudioEngineMode("native");
      spotifyStore.soloist = await removeSoloist();
      spotifyStore.showToast("Soloist kaldırıldı");
    } catch (e) {
      spotifyStore.showToast(String(e));
    }
  }

  async function useDrmEngine() {
    await spotifyStore.setAudioEngineMode("web-sdk");
    if (!spotifyStore.officialError || spotifyStore.authStatus?.websdkClientId) return;
    showClientIdEditor = true;
    await tick();
    clientIdGuideEl?.scrollIntoView({ behavior: "smooth", block: "center" });
  }

  type EngineMode = typeof spotifyStore.audioEngineMode;
  const engines = $derived.by(() => {
    const list: { value: EngineMode; label: string }[] = [{ value: "native", label: "Spox" }];
    if (spotifyStore.soloist?.supported) list.push({ value: "soloist", label: "Soloist" });
    if (WEB_SDK_SUPPORTED) list.push({ value: "web-sdk", label: "Uyumlu" });
    return list;
  });
  const engineState = $derived(
    spotifyStore.audioEngineMode === "native"
      ? null
      : spotifyStore.officialReady
        ? "Hazır"
        : spotifyStore.officialBusy
          ? "Bağlanıyor..."
          : spotifyStore.officialError
            ? "Bağlı değil"
            : "Çalınca başlar"
  );

  function selectEngine(mode: EngineMode) {
    if (mode === "soloist") return useSoloistEngine();
    if (mode === "web-sdk") return useDrmEngine();
    return spotifyStore.setAudioEngineMode("native");
  }

  async function connectClientId(clientId: string) {
    websdkLoginBusy = true;
    try {
      const nextStatus = await loginWebsdkClient(clientId);
      spotifyStore.authStatus = nextStatus;
      showClientIdEditor = false;
      spotifyStore.showToast("Web SDK kimliği bağlandı");
      await spotifyStore.setAudioEngineMode("web-sdk");
    } catch (e) {
      spotifyStore.showToast(`Web SDK giriş hatası: ${String(e)}`);
    } finally {
      websdkLoginBusy = false;
    }
  }

  async function resetToDefaultClientId() {
    websdkLoginBusy = true;
    try {
      const nextStatus = await clearWebsdkClient();
      spotifyStore.authStatus = nextStatus;
      showClientIdEditor = false;
      await spotifyStore.setAudioEngineMode("native");
      spotifyStore.showToast("Web SDK kimliği kaldırıldı");
    } finally {
      websdkLoginBusy = false;
    }
  }

  onMount(() => {
    void getAutostartEnabled().then((enabled) => (autostartEnabled = enabled));
    void Promise.all([listAudioOutputDevices(), getAudioOutputDevice()]).then(([devices, current]) => {
      audioOutputDevices = devices;
      selectedAudioOutput = current ?? "";
    });
  });

  // Memory is measured only while its row can be seen.
  $effect(() => {
    if (section !== "saving") return;
    let disposed = false;
    const measure = () => {
      if (document.hidden) return;
      void getResourceUsage().then((result) => {
        if (!disposed) usage = result;
      });
    };
    measure();
    const timer = setInterval(measure, 3000);
    document.addEventListener("visibilitychange", measure);
    return () => {
      disposed = true;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", measure);
    };
  });

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }
</script>

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <div class="mx-auto w-full max-w-2xl pb-8">
    <h1 class="text-2xl font-bold tracking-tight text-[#eceef2]">Ayarlar</h1>

    <div class="mt-4 mb-3 flex flex-wrap gap-1.5" role="tablist" aria-label="Ayar bölümleri">
      {#each SECTIONS as item (item.id)}
        {@const active = section === item.id}
        <button
          type="button"
          role="tab"
          aria-selected={active}
          onclick={() => (section = memSection = item.id)}
          class="rounded-full px-3.5 py-1.5 text-[12px] font-medium transition-colors {active
            ? 'bg-[#eceef2] text-[#111214]'
            : 'bg-white/[0.06] text-[#b7bcc6] hover:bg-white/[0.1] hover:text-white'}"
        >
          {item.label}
        </button>
      {/each}
    </div>

    <div class="divide-y divide-white/[0.06]">
      {#if section === "general"}
        <SettingRow title="Bilgisayarla birlikte başlat">
          <Toggle
            checked={autostartEnabled}
            label="Bilgisayarla birlikte başlat"
            onToggle={() => void handleToggleAutostart()}
          />
        </SettingRow>
        <SettingRow
          title="Pencereyi kapatınca çalmaya devam et"
          hint="Arayüz bellekten silinir, müzik sistem tepsisinden sürer."
        >
          <Toggle
            checked={ecoTrayEnabled}
            label="Pencereyi kapatınca çalmaya devam et"
            onToggle={onToggleEcoTray}
          />
        </SettingRow>
        <SettingRow title="Discord'da göster" hint="Çalan şarkı Discord profilinde görünür.">
          <Toggle checked={discordRpcEnabled} label="Discord'da göster" onToggle={onToggleDiscordRpc} />
        </SettingRow>

        <ObsPanel />

        <GlobalShortcutsPanel />

        <SettingRow
          title="Güncellemeler"
          badge={health ? `v${health.version}` : null}
          hint={availableUpdate
            ? `Yeni sürüm hazır: v${availableUpdate.version}`
            : "Yeni sürümler kendiliğinden denetlenir."}
        >
          {#if availableUpdate}
            <button type="button" disabled={installingUpdate} onclick={onInstallUpdate} class={PRIMARY}>
              {installingUpdate ? "Kuruluyor..." : "Güncelle"}
            </button>
          {:else}
            <button type="button" disabled={checkingUpdate} onclick={onCheckForUpdate} class={BUTTON}>
              {checkingUpdate ? "Denetleniyor..." : "Şimdi denetle"}
            </button>
          {/if}
        </SettingRow>

        {#if spotifyStore.isAuthenticated}
          <SettingRow
            title={spotifyStore.user?.displayName ?? "Hesap"}
            hint={`Spotify ${spotifyStore.user?.product ?? "hesabı"} bağlı`}
          >
            <button type="button" onclick={() => spotifyStore.logout()} class={DANGER}>Çıkış yap</button>
          </SettingRow>
        {/if}
      {:else if section === "look"}
        <SettingRow title="Tema">
          {#snippet more()}
            <div class="mt-3 grid grid-cols-[repeat(auto-fill,minmax(92px,1fr))] gap-x-3 gap-y-3.5">
              {#each THEMES as theme (theme.id)}
                {@const active = appState.theme === theme.id}
                <button
                  type="button"
                  aria-pressed={active}
                  onclick={(e) => appState.setTheme(theme.id, { x: e.clientX, y: e.clientY })}
                  class="group text-left"
                >
                  <span
                    class="flex h-14 w-full gap-1 overflow-hidden rounded-xl p-1.5 ring-inset {active
                      ? 'ring-2 ring-[#38d9e8]'
                      : 'ring-1 ring-white/[0.1]'}"
                    style="background-color: {theme.colors[0]};"
                  >
                    <span class="w-1/4 rounded-md" style="background-color: {theme.colors[1]};"></span>
                    <span
                      class="flex flex-1 flex-col justify-end gap-1 rounded-md p-1.5"
                      style="background-color: {theme.colors[3]};"
                    >
                      <span class="h-1 w-3/4 rounded-full" style="background-color: {theme.accent};"></span>
                      <span
                        class="h-1 w-1/2 rounded-full opacity-35"
                        style="background-color: {'light' in theme ? '#181a20' : '#fff'};"
                      ></span>
                    </span>
                  </span>
                  <span
                    class="mt-1.5 block truncate text-[11.5px] font-medium {active
                      ? 'text-[#eceef2]'
                      : 'text-[#8e939f] group-hover:text-[#eceef2]'}"
                  >
                    {theme.label}
                  </span>
                </button>
              {/each}
            </div>
          {/snippet}
        </SettingRow>
        <SettingRow title="Vurgu rengi" hint="Oynat düğmesi, çubuklar ve anahtarlar bu renkte olur.">
          <ColorPicker value={appState.accentColor} onChange={(hex) => appState.setAccentColor(hex)} />
        </SettingRow>
        <SettingRow title="Yerleşim" hint="Kompakt kenar çubuğunu daraltır, Zen gizler.">
          <Segmented
            label="Yerleşim"
            value={appState.layout}
            options={LAYOUTS}
            onSelect={(layout) => appState.setLayout(layout)}
          />
        </SettingRow>
        <SettingRow title="Yazı ve arayüz boyutu" hint={`Kısayol: ${MOD_KEY} + ve ${MOD_KEY} -`}>
          <Segmented
            label="Yazı ve arayüz boyutu"
            value={UI_SCALE_PRESETS.find((scale) => Math.abs(appState.uiScale - scale) < 0.02) ?? 0}
            options={UI_SCALE_PRESETS.map((scale) => ({ value: scale, label: `%${Math.round(scale * 100)}` }))}
            onSelect={(scale) => appState.setUiScale(scale)}
          />
        </SettingRow>
        <SettingRow title="Kapak rengini ana ekrana yansıt">
          <Toggle
            checked={appState.ambientTintEnabled}
            label="Kapak rengini ana ekrana yansıt"
            onToggle={() => appState.toggleAmbientTint()}
          />
        </SettingRow>
        <SettingRow title="Kapak rengini sözlere yansıt">
          <Toggle
            checked={appState.lyricsVisualizerEnabled}
            label="Kapak rengini sözlere yansıt"
            onToggle={() => appState.toggleLyricsVisualizer()}
          />
        </SettingRow>
        <SettingRow title="Tam ekran arka planı" hint={`${FULLSCREEN_KEY} ekranında B tuşuyla da değişir. Eco modunda hep sadedir.`}>
          <Segmented
            label="Tam ekran arka planı"
            value={appState.fullscreenBackground}
            options={FULLSCREEN_BACKGROUNDS}
            onSelect={(kind) => appState.setFullscreenBackground(kind)}
          />
        </SettingRow>
      {:else if section === "sound"}
        <SettingRow title="Ses kalitesi" hint="Kaliteyi değiştirirsen indirdiklerini yeniden indirmen gerekir.">
          <Segmented
            label="Ses kalitesi"
            value={audioQualityKbps}
            options={QUALITIES}
            disabled={audioQualityBusy}
            onSelect={onSetAudioQuality}
          />
        </SettingRow>
        <SettingRow title="Ses çıkışı" hint="Yalnızca Spox'un sesi seçtiğin aygıta gider.">
          <div class="relative">
            <button
              type="button"
              disabled={audioOutputBusy}
              onclick={() => (audioOutputMenuOpen = !audioOutputMenuOpen)}
              class="inline-flex max-w-64 items-center gap-2 rounded-xl bg-white/[0.08] px-3 py-1.5 text-xs text-[#eceef2] transition-colors hover:bg-white/[0.1] disabled:opacity-50"
            >
              <span class="truncate">{selectedAudioOutput || "Sistem varsayılanı"}</span>
              <Icon name="chevron-down" size={12} class="shrink-0 text-[#7d828e]" />
            </button>
            {#if audioOutputMenuOpen}
              <div
                class="fixed inset-0 z-40"
                role="presentation"
                onclick={() => (audioOutputMenuOpen = false)}
              ></div>
              <div
                class="no-scrollbar absolute top-10 right-0 z-50 max-h-60 w-72 overflow-y-auto rounded-2xl bg-[#1e2026] p-1.5 text-xs shadow-[0_18px_48px_rgba(0,0,0,0.65)] ring-1 ring-white/[0.08]"
                role="menu"
              >
                {#each ["", ...audioOutputDevices] as device (device)}
                  {@const active = selectedAudioOutput === device}
                  <button
                    type="button"
                    role="menuitemradio"
                    aria-checked={active}
                    onclick={() => {
                      audioOutputMenuOpen = false;
                      void handleSelectAudioOutput(device);
                    }}
                    class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-white/[0.08] {active
                      ? 'font-medium text-[#eceef2]'
                      : 'text-[#b7bcc6]'}"
                  >
                    <span class="truncate">{device || "Sistem varsayılanı"}</span>
                    {#if active}
                      <Icon name="check" size={13} class="shrink-0 text-[#5eead4]" />
                    {/if}
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        </SettingRow>
        <SettingRow title="Şarkılar arası yumuşak geçiş">
          <Segmented
            label="Şarkılar arası yumuşak geçiş"
            value={appState.crossfadeSeconds}
            options={CROSSFADES}
            onSelect={(seconds) => appState.setCrossfadeSeconds(seconds)}
          />
        </SettingRow>
        <EqualizerPanel />
      {:else if section === "saving"}
        <SettingRow title="Tasarruf modu" hint="Efektleri kapatır, daha az bellek ve pil harcar.">
          <Toggle checked={appState.ecoMode} label="Tasarruf modu" onToggle={() => appState.toggleEcoMode()} />
          {#snippet more()}
            <button
              type="button"
              aria-expanded={ecoDetails}
              onclick={() => (ecoDetails = !ecoDetails)}
              class="mt-2 inline-flex items-center gap-1 text-[11.5px] font-medium text-[#8e939f] transition-colors hover:text-[#eceef2]"
            >
              Tasarruf modunda neler değişsin?
              <Icon
                name="chevron-down"
                size={12}
                class="transition-transform {ecoDetails ? 'rotate-180' : ''}"
              />
            </button>
            {#if ecoDetails}
              <div class="spox-view-enter mt-2 space-y-3">
                {#each ECO_OPTIONS as option (option.title)}
                  <div class="flex items-center justify-between gap-6">
                    <div class="min-w-0">
                      <div class="text-[12px] text-[#d8dce3]">{option.title}</div>
                      {#if option.hint}
                        <div class="text-[11px] leading-snug text-[#787d89]">{option.hint}</div>
                      {/if}
                    </div>
                    <Toggle checked={option.on()} label={option.title} onToggle={option.toggle} />
                  </div>
                {/each}
              </div>
            {/if}
          {/snippet}
        </SettingRow>
        <!-- macOS does not tell which WebKit processes belong to Spox, so only the core is shown. -->
        <SettingRow
          title="Bellek kullanımı"
          badge={usage?.powerLabel}
          hint={!usage
            ? "Ölçülüyor..."
            : IS_MAC
              ? `Çekirdek ${Math.round(usage.coreRamMb)} MB`
              : `Şu an ${Math.round(usage.totalRamMb)} MB. Pencere kapalıyken ${Math.round(usage.coreRamMb)} MB.`}
        >
          <button type="button" onclick={() => void handleTrimMemory()} disabled={trimmingMemory} class={BUTTON}>
            {trimmingMemory ? "Temizleniyor..." : "Şimdi temizle"}
          </button>
        </SettingRow>
        <SettingRow
          title="Belleği kendiliğinden temizle"
          hint={appState.lastMemoryCleanAt
            ? `Son temizlik: ${formatTime(appState.lastMemoryCleanAt)}`
            : "Kullanılmayan bellek belirli aralıklarla bırakılır."}
        >
          <Segmented
            label="Belleği kendiliğinden temizle"
            value={appState.autoMemoryCleanMinutes}
            options={CLEAN_INTERVALS}
            onSelect={(minutes) => appState.setAutoMemoryCleanMinutes(minutes)}
          />
        </SettingRow>
        <SettingRow
          title="Önbellek"
          hint={`Kapaklar ve listeler diskte ${formatBytes(
            (spotifyStore.cacheStats?.dbSizeBytes ?? 0) + (spotifyStore.cacheStats?.coverSizeBytes ?? 0)
          )} yer kaplıyor.`}
        >
          <button type="button" onclick={() => spotifyStore.purgeCache()} class={BUTTON}>Temizle</button>
        </SettingRow>
      {:else}
        {#if spotifyStore.isAuthenticated}
          {#if WEB_SDK_SUPPORTED || spotifyStore.soloist?.supported}
            <SettingRow
              title="Şarkıları çalan motor"
              badge={engineState}
              hint="Çoğu hesapta Spox yeterli. Spotify şarkı anahtarlarını vermezse diğerlerini dene."
              error={spotifyStore.audioEngineMode !== "native" ? spotifyStore.officialError : null}
            >
              <Segmented
                label="Şarkıları çalan motor"
                value={spotifyStore.audioEngineMode}
                options={engines}
                onSelect={(mode) => void selectEngine(mode)}
              />
            </SettingRow>
          {/if}

          <SettingRow
            title="Spox motoru"
            badge={spotifyStore.localEngine?.running ? "Çalışıyor" : "Kapalı"}
            hint={spotifyStore.audioEngineMode !== "native"
              ? "Şarkıları başka bir motor çalıyor. Listeler ve arama için bu da açık kalmalı."
              : "Ses gelmiyorsa yeniden başlat. Spotify Premium gerekir."}
            error={spotifyStore.localEngine?.lastError}
          >
            {#if spotifyStore.localEngine?.running}
              <button
                type="button"
                disabled={spotifyStore.localEngineBusy}
                onclick={() => spotifyStore.stopLocalAudio()}
                class={BUTTON}
              >
                Durdur
              </button>
              <button
                type="button"
                disabled={spotifyStore.localEngineBusy}
                onclick={() => spotifyStore.restartLocalAudio()}
                class={BUTTON}
              >
                Yeniden başlat
              </button>
            {:else}
              <button
                type="button"
                disabled={spotifyStore.localEngineBusy}
                onclick={() => spotifyStore.startLocalAudio()}
                class={PRIMARY}
              >
                Başlat
              </button>
            {/if}
          </SettingRow>

          {#if spotifyStore.soloist?.supported}
            <SettingRow
              title="Soloist"
              badge={!soloistInstalled
                ? "Kurulu değil"
                : soloistDays === null
                  ? "Kurulu"
                  : spotifyStore.soloistExpired
                    ? "Süresi doldu"
                    : `${soloistDays} gün geçerli`}
              hint={confirmRemoveSoloist
                ? "Soloist ve kaydettiğin anahtar bu bilgisayardan silinsin mi?"
                : "Spotify'ın kendi küçük oynatıcısı. Premium ve sana ait bir API anahtarı gerekir."}
            >
              {#if confirmRemoveSoloist}
                <button type="button" onclick={() => (confirmRemoveSoloist = false)} class={BUTTON}>
                  Vazgeç
                </button>
                <button type="button" onclick={() => void deleteSoloist()} class={DANGER}>Sil</button>
              {:else}
                {#if soloistInstalled && !soloistGuide}
                  <button type="button" onclick={() => (confirmRemoveSoloist = true)} class={BUTTON}>
                    Kaldır
                  </button>
                {/if}
                <button
                  type="button"
                  onclick={() =>
                    soloistGuide
                      ? (soloistGuide = null)
                      : void openSoloistGuide(soloistInstalled ? "update" : "setup")}
                  class={BUTTON}
                >
                  {soloistGuide ? "Kapat" : soloistInstalled ? "Yenisini kur" : "Adım adım kur"}
                </button>
                {#if soloistSignedOut && !soloistGuide}
                  <button type="button" onclick={() => void openSoloistGuide("setup")} class={PRIMARY}>
                    Hesabı bağla
                  </button>
                {/if}
              {/if}
              {#snippet more()}
                {#if soloistGuide}
                  <div class="spox-view-enter mt-3" bind:this={soloistGuideEl}>
                    <SoloistGuide update={soloistGuide === "update"} onReady={onSoloistReady} />
                  </div>
                {/if}
              {/snippet}
            </SettingRow>
          {/if}

          {#if WEB_SDK_SUPPORTED}
            {@const clientId = spotifyStore.authStatus?.websdkClientId}
            <SettingRow
              title="Uyumlu motorun kimliği"
              badge={clientId ? `${clientId.slice(0, 6)}…${clientId.slice(-5)}` : "Bağlı değil"}
              hint="Yalnızca Uyumlu motoru kullanacaksan gerekir (Client ID)."
            >
              <button type="button" onclick={() => (showClientIdEditor = !showClientIdEditor)} class={BUTTON}>
                {showClientIdEditor ? "Kapat" : clientId ? "Değiştir" : "Adım adım bağla"}
              </button>
              {#snippet more()}
                {#if showClientIdEditor || (spotifyStore.audioEngineMode === "web-sdk" && spotifyStore.officialError?.includes("Client ID"))}
                  <div class="spox-view-enter mt-3" bind:this={clientIdGuideEl}>
                    <ClientIdGuide
                      redirectUri={spotifyStore.authStatus?.redirectUri ?? "http://127.0.0.1:8898/login"}
                      connectedId={clientId}
                      busy={websdkLoginBusy}
                      onConnect={connectClientId}
                      onRemove={resetToDefaultClientId}
                    />
                  </div>
                {/if}
              {/snippet}
            </SettingRow>
          {/if}
        {/if}

        <SettingRow title="Hata kayıtları" hint="Bir sorun bildirirken kopyalayıp gönderebilirsin.">
          <button type="button" onclick={() => void copyDiagLogs()} class={BUTTON}>Kopyala</button>
          <button
            type="button"
            onclick={() => {
              diagOpen = !diagOpen;
              if (diagOpen) void refreshDiagLogs();
            }}
            class={BUTTON}
          >
            {diagOpen ? "Gizle" : "Göster"}
          </button>
          {#snippet more()}
            {#if diagOpen}
              <div class="mt-3 max-h-52 overflow-auto rounded-xl bg-white/[0.04] p-3 font-mono text-[11px] leading-relaxed text-[#b7bcc6]">
                {#each diagLogs as line, i (i)}
                  <div class="break-all {line.includes('[ERROR]') ? 'text-amber-300' : ''}">{line}</div>
                {:else}
                  <div class="text-[#787d89]">Kayıtlı hata yok.</div>
                {/each}
              </div>
              {#if diagLogs.length > 0}
                <button
                  type="button"
                  onclick={async () => {
                    await clearDiagnosticLogs();
                    diagLogs = [];
                  }}
                  class="mt-2 text-[11.5px] font-medium text-[#8e939f] transition-colors hover:text-[#eceef2]"
                >
                  Kayıtları sil
                </button>
              {/if}
            {/if}
          {/snippet}
        </SettingRow>
      {/if}
    </div>
  </div>
</div>
