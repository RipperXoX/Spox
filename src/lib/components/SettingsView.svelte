<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    clearDiagnosticLogs,
    clearWebsdkClient,
    removeSoloist,
    getAudioOutputDevice,
    getAutostartEnabled,
    getDiagnosticLogs,
    getObsOverlayStatus,
    getResourceUsage,
    listAudioOutputDevices,
    loginWebsdkClient,
    openExternalUrl,
    setAudioOutputDevice,
    setAutostartEnabled,
    setObsOverlayEnabled,
    trimMemory,
    type ObsOverlayStatus,
    type ResourceUsage,
    type SystemHealth,
    type UpdateInfo,
  } from "../ipc/commands";
  import {
    appState,
    THEME_OPTIONS,
    UI_SCALE_PRESETS,
    type LayoutProfile,
  } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import ClientIdGuide from "./ClientIdGuide.svelte";
  import SoloistGuide from "./SoloistGuide.svelte";
  import ColorPicker from "./ColorPicker.svelte";
  import EqualizerPanel from "./EqualizerPanel.svelte";
  import GlobalShortcutsPanel from "./GlobalShortcutsPanel.svelte";
  import Icon from "./Icon.svelte";
  import { IS_MAC, MOD_KEY, WEB_SDK_SUPPORTED } from "../platform";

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

  let usage = $state<ResourceUsage | null>(null);
  let obsStatus = $state<ObsOverlayStatus | null>(null);
  let obsBusy = $state(false);
  let obsStyle = $state<"card" | "compact" | "minimal">("card");
  let obsHidePaused = $state(false);
  let obsCopied = $state(false);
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

  function formatLastCleanTime(ts: number | null): string {
    if (!ts) return "Henüz çalışmadı";
    return new Date(ts).toLocaleTimeString("tr-TR", {
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  async function refreshDiagLogs() {
    diagLogs = await getDiagnosticLogs();
  }

  async function copyDiagLogs() {
    const text = diagLogs.length > 0 ? diagLogs.join("\n") : "Henüz hata kaydı yok.";
    try {
      await navigator.clipboard.writeText(text);
      spotifyStore.showToast("Hata logu panoya kopyalandı");
    } catch {
      spotifyStore.showToast("Log kopyalanamadı");
    }
  }

  const obsWidgetUrl = $derived.by(() => {
    const base = obsStatus?.baseUrl ?? "http://127.0.0.1:17492";
    const accentHex = appState.accentColor.replace("#", "");
    const params = new URLSearchParams();
    params.set("style", obsStyle);
    params.set("accent", accentHex);
    if (obsHidePaused) params.set("hidePaused", "1");
    return `${base}/obs?${params.toString()}`;
  });

  async function handleToggleObs() {
    if (obsBusy) return;
    obsBusy = true;
    try {
      const next = !(obsStatus?.enabled ?? false);
      obsStatus = await setObsOverlayEnabled(next);
      spotifyStore.showToast(
        obsStatus.enabled ? "OBS Yayın Widget'ı başlatıldı" : "OBS Yayın Widget'ı kapatıldı"
      );
    } catch (err) {
      spotifyStore.showToast(`OBS sunucusu başlatılamadı: ${String(err)}`);
    } finally {
      obsBusy = false;
    }
  }

  async function copyObsUrl() {
    try {
      await navigator.clipboard.writeText(obsWidgetUrl);
      obsCopied = true;
      spotifyStore.showToast("OBS Tarayıcı Kaynağı bağlantısı kopyalandı");
      setTimeout(() => {
        obsCopied = false;
      }, 2000);
    } catch {
      spotifyStore.showToast("Bağlantı kopyalanamadı");
    }
  }

  const layouts: { id: LayoutProfile; label: string }[] = [
    { id: "classic", label: "Klasik" },
    { id: "compact", label: "Kompakt" },
    { id: "zen", label: "Zen" },
  ];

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

  // Live RAM & Power Monitor — polls every 3s ONLY while Settings is visible (0% CPU when hidden).
  onMount(() => {
    let disposed = false;
    let timerId: ReturnType<typeof setInterval> | null = null;
    void getObsOverlayStatus().then((st) => {
      if (!disposed) obsStatus = st;
    });
    void getAutostartEnabled().then((enabled) => {
      if (!disposed) autostartEnabled = enabled;
    });
    void Promise.all([listAudioOutputDevices(), getAudioOutputDevice()]).then(([devs, cur]) => {
      if (!disposed) {
        audioOutputDevices = devs;
        selectedAudioOutput = cur ?? "";
      }
    });
    const poll = () => {
      if (document.hidden || disposed) return;
      void getResourceUsage().then((res) => {
        if (!disposed) usage = res;
      });
    };
    const startTimer = () => {
      if (timerId) clearInterval(timerId);
      poll();
      timerId = setInterval(poll, 3000);
    };
    const onVis = () => {
      if (document.hidden) {
        if (timerId) {
          clearInterval(timerId);
          timerId = null;
        }
      } else {
        startTimer();
      }
    };
    startTimer();
    document.addEventListener("visibilitychange", onVis);
    return () => {
      disposed = true;
      if (timerId) clearInterval(timerId);
      document.removeEventListener("visibilitychange", onVis);
    };
  });

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  }

  const spoxVsSpotifyPct = $derived.by(() => {
    const total = usage?.totalRamMb ?? 140;
    return Math.min(100, Math.max(8, Math.round((total / 480) * 100)));
  });
</script>

{#snippet toggleSwitch(checked: boolean, onClick: () => void, label: string)}
  <button
    type="button"
    role="switch"
    aria-checked={checked}
    aria-label={label}
    onclick={onClick}
    class="inline-flex shrink-0 items-center gap-2.5 rounded-full px-1 py-0.5 transition-colors"
  >
    <span
      class="text-[11.5px] font-medium transition-colors {checked
        ? 'text-[#5eead4]'
        : 'text-[#6d727e]'}"
    >
      {checked ? "Açık" : "Kapalı"}
    </span>
    <span
      class="relative inline-flex h-6 w-11 items-center rounded-full transition-colors duration-200 {checked
        ? 'bg-[#38d9e8]'
        : 'bg-white/[0.12]'}"
    >
      <span
        class="inline-block h-4.5 w-4.5 rounded-full bg-white shadow-sm transition-transform duration-200 {checked
          ? 'translate-x-[22px]'
          : 'translate-x-[3px]'}"
      ></span>
    </span>
  </button>
{/snippet}

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <div class="mx-auto w-full max-w-2xl space-y-6 pb-8">
    <div>
      <h1 class="text-xl font-semibold tracking-tight text-[#eceef2]">Ayarlar</h1>
      <p class="mt-0.5 text-xs text-[#7d828e]">
        Canlı kaynak monitörü, görünüm, ses kalitesi ve uygulama tercihleri.
      </p>
    </div>

    <!-- Live System & Memory Monitor Card -->
    <div class="rounded-2xl bg-[#15161a] p-4 ring-1 ring-white/[0.06]">
      <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <span class="h-2 w-2 rounded-full bg-[#38d9e8]"></span>
          <span class="text-xs font-semibold tracking-tight text-[#eceef2]">
            Spox Canlı Kaynak & Güç Monitörü
          </span>
        </div>
        <div class="flex items-center gap-2">
          <button
            type="button"
            onclick={() => void handleTrimMemory()}
            disabled={trimmingMemory}
            class="inline-flex items-center gap-1.5 rounded-full bg-white/[0.06] px-2.5 py-0.5 text-[11px] font-medium text-[#c5c9d2] transition-colors hover:bg-white/[0.11] hover:text-white disabled:opacity-50"
            title="Kullanılmayan arayüz ve çekirdek belleğini sisteme geri bırak"
          >
            <Icon name="leaf" size={11} />
            <span>{trimmingMemory ? "Temizleniyor..." : "Belleği Temizle"}</span>
          </button>
          <span class="rounded-full bg-[#38d9e8]/15 px-2.5 py-0.5 text-[11px] font-medium text-[#5eead4] ring-1 ring-[#38d9e8]/30">
            {usage?.powerLabel ?? "Ölçülüyor..."}
          </span>
        </div>
      </div>

      <!-- macOS does not tell which WebKit processes belong to Spox, so only the core is shown. -->
      <div class="grid gap-2.5 {IS_MAC ? 'grid-cols-1' : 'grid-cols-3'}">
        <div class="rounded-xl bg-white/[0.03] p-3 ring-1 ring-white/[0.04] {IS_MAC ? 'hidden' : ''}">
          <div class="text-[11px] text-[#7d828e]">Toplam RAM (Pencere Açık)</div>
          <div class="mt-1 text-lg font-semibold tabular-nums text-[#5eead4]">
            {usage ? `${usage.totalRamMb.toFixed(1)} MB` : "—"}
          </div>
          <div class="mt-0.5 text-[10.5px] text-[#6d727e]">
            {usage ? `${usage.processCount} süreç` : ""}
          </div>
        </div>

        <div class="rounded-xl bg-white/[0.03] p-3 ring-1 ring-white/[0.04]">
          <div class="text-[11px] text-[#7d828e]">Rust Çekirdek (Tepsi)</div>
          <div class="mt-1 text-lg font-semibold tabular-nums text-[#eceef2]">
            {usage ? `${usage.coreRamMb.toFixed(1)} MB` : "—"}
          </div>
          <div class="mt-0.5 text-[10.5px] text-[#6d727e]">Eco Tray'de sadece bu kalır</div>
        </div>

        <div class="rounded-xl bg-white/[0.03] p-3 ring-1 ring-white/[0.04] {IS_MAC ? 'hidden' : ''}">
          <div class="text-[11px] text-[#7d828e]">Arayüz (WebView2)</div>
          <div class="mt-1 text-lg font-semibold tabular-nums text-[#eceef2]">
            {usage ? `${usage.uiRamMb.toFixed(1)} MB` : "—"}
          </div>
          <div class="mt-0.5 text-[10.5px] text-[#6d727e]">Pencere kapanınca sıfırlanır</div>
        </div>
      </div>

      <!-- Visual comparison bar vs official Spotify (~480 MB) -->
      <div class="mt-3.5 {IS_MAC ? 'hidden' : ''}">
        <div class="mb-1 flex items-center justify-between text-[11px] text-[#7d828e]">
          <span>Spox ({usage ? `${Math.round(usage.totalRamMb)} MB` : "—"})</span>
          <span>Resmi Spotify (~480 MB)</span>
        </div>
        <div class="h-2 w-full overflow-hidden rounded-full bg-white/[0.07]">
          <div
            style="width: {spoxVsSpotifyPct}%;"
            class="h-full rounded-full bg-gradient-to-r from-[#38d9e8] to-[#5eead4] transition-all duration-500"
          ></div>
        </div>
      </div>

      <!-- Periodic automatic memory cleanup selector -->
      <div class="mt-3.5 flex flex-wrap items-center justify-between gap-2 border-t border-white/[0.06] pt-3">
        <div>
          <div class="text-[12px] font-medium text-[#e0e3ea]">Otomatik Bellek Temizliği</div>
          <div class="text-[10.5px] text-[#727783]">
            Belirli aralıklarla ve başka pencereye geçince kullanılmayan RAM'i bırakır • Son: {formatLastCleanTime(appState.lastMemoryCleanAt)}
          </div>
        </div>
        <div class="flex items-center gap-1">
          {#each [0, 3, 5, 10, 15] as mins (mins)}
            {@const active = appState.autoMemoryCleanMinutes === mins}
            <button
              type="button"
              onclick={() => appState.setAutoMemoryCleanMinutes(mins)}
              class="rounded-lg px-2 py-1 text-[11px] font-medium tabular-nums transition-colors {active
                ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/35'
                : 'bg-white/[0.04] text-[#8e939f] hover:bg-white/[0.08] hover:text-white'}"
            >
              {mins === 0 ? "Kapalı" : `${mins} dk`}
            </button>
          {/each}
        </div>
      </div>
    </div>

    <!-- Section 1: Görünüm -->
    <div class="space-y-2">
      <div class="px-1 text-[11px] font-semibold uppercase tracking-wider text-[#6f7480]">
        Görünüm & Ölçek
      </div>
      <div class="divide-y divide-white/[0.06] rounded-2xl bg-[#15161a] ring-1 ring-white/[0.06]">
        <div class="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">Yerleşim Profili</div>
            <div class="text-[11.5px] text-[#787d89]">Kenar çubuğu ve içerik yoğunluğunu seç.</div>
          </div>
          <div class="flex gap-1 rounded-xl bg-[#111214] p-1">
            {#each layouts as item (item.id)}
              {@const active = appState.layout === item.id}
              <button
                type="button"
                onclick={() => appState.setLayout(item.id)}
                class="rounded-lg px-3 py-1 text-[11.5px] font-medium transition-colors {active
                  ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/45'
                  : 'text-[#7c818d] hover:text-[#d5d8e0]'}"
              >
                {item.label}
              </button>
            {/each}
          </div>
        </div>

        <div class="space-y-3 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">Ana Tema</div>
            <div class="text-[11.5px] text-[#787d89]">
              Koyu, Gece (AMOLED), Okyanus, Orman veya Açık görünüm.
            </div>
          </div>
          <div class="grid grid-cols-5 gap-2">
            {#each THEME_OPTIONS as t (t.id)}
              {@const active = appState.theme === t.id}
              <button
                type="button"
                onclick={(e) => appState.setTheme(t.id, { x: e.clientX, y: e.clientY })}
                class="group flex flex-col items-start gap-1.5 rounded-xl p-2 text-left transition-all {active
                  ? 'bg-[#38d9e8]/15 ring-1 ring-[#38d9e8]/55'
                  : 'bg-white/[0.03] ring-1 ring-white/[0.06] hover:bg-white/[0.06]'}"
              >
                <div
                  class="flex h-8 w-full items-end gap-1 rounded-lg p-1.5 ring-1 ring-white/10"
                  style="background-color: {t.swatch};"
                >
                  <span
                    class="h-full w-2.5 rounded-sm opacity-45"
                    style="background-color: {t.id === 'light' ? '#94a3b8' : '#ffffff'};"
                  ></span>
                  <span
                    class="h-1.5 flex-1 rounded-full"
                    style="background-color: {appState.accentColor};"
                  ></span>
                </div>
                <span
                  class="w-full truncate text-[11px] font-medium {active
                    ? 'text-[#5eead4]'
                    : 'text-[#b7bcc6]'}"
                >
                  {t.label}
                </span>
              </button>
            {/each}
          </div>
        </div>

        <div class="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">Özel Vurgu Rengi</div>
            <div class="text-[11.5px] text-[#787d89]">
              Çubuklar, aktif anahtarlar ve vurgular için hazır renk seç veya özel renk belirle.
            </div>
          </div>
          <ColorPicker
            value={appState.accentColor}
            onChange={(hex) => appState.setAccentColor(hex)}
          />
        </div>

        <div class="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">Arayüz Ölçeği (Zoom)</div>
            <div class="text-[11.5px] text-[#787d89]">
              Tüm yazı, simge ve panelleri ölçekler ({MOD_KEY} + / {MOD_KEY} - / {MOD_KEY} 0).
            </div>
          </div>
          <div class="flex flex-wrap justify-end gap-1 rounded-xl bg-[#111214] p-1">
            {#each UI_SCALE_PRESETS as scale (scale)}
              {@const activeScale = Math.abs(appState.uiScale - scale) < 0.02}
              <button
                type="button"
                onclick={() => appState.setUiScale(scale)}
                class="rounded-lg px-2.5 py-1 text-[11px] font-medium tabular-nums transition-colors {activeScale
                  ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/45'
                  : 'text-[#7c818d] hover:text-[#d5d8e0]'}"
              >
                %{Math.round(scale * 100)}
              </button>
            {/each}
          </div>
        </div>

        <div class="flex items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">Sözler Albüm Rengi Teması</div>
            <div class="text-[11.5px] text-[#787d89]">
              Şarkı sözleri ekranında çalan albüm kapağıyla uyumlu sabit tema arka planı gösterir.
            </div>
          </div>
          {@render toggleSwitch(
            appState.lyricsVisualizerEnabled,
            () => appState.toggleLyricsVisualizer(),
            "Sözler Albüm Rengi Teması"
          )}
        </div>

        <div class="flex items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">Yumuşak Kapak Tonu</div>
            <div class="text-[11.5px] text-[#787d89]">
              Çalan albüm kapağından ana ekrana hafif üst ton üretir (Eco'da kapalı).
            </div>
          </div>
          {@render toggleSwitch(
            appState.ambientTintEnabled,
            () => appState.toggleAmbientTint(),
            "Yumuşak Kapak Tonu"
          )}
        </div>
      </div>
    </div>

    <!-- Section 2: Performans & Entegrasyonlar -->
    <div class="space-y-2">
      <div class="px-1 text-[11px] font-semibold uppercase tracking-wider text-[#6f7480]">
        Performans & Entegrasyonlar
      </div>
      <div class="divide-y divide-white/[0.06] rounded-2xl bg-[#15161a] ring-1 ring-white/[0.06]">
        <div class="flex items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">Bilgisayarla Birlikte Başlat</div>
            <div class="text-[11.5px] text-[#787d89]">
              Bilgisayar açıldığında Spox otomatik olarak başlar.
            </div>
          </div>
          {@render toggleSwitch(
            autostartEnabled,
            () => void handleToggleAutostart(),
            "Bilgisayarla Birlikte Başlat"
          )}
        </div>

        <div class="flex items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">Eco Tray Mode (Tepside Uyutma)</div>
            <div class="text-[11.5px] text-[#787d89]">
              Pencere kapatıldığında WebView kapatılır; müzik arka planda ~15 MB RAM ile çalar.
            </div>
          </div>
          {@render toggleSwitch(ecoTrayEnabled, onToggleEcoTray, "Eco Tray Mode")}
        </div>

        <div class="px-4 py-3.5">
          <div class="flex items-center justify-between gap-4">
            <div>
              <div class="flex items-center gap-2">
                <span class="text-[13px] font-medium text-[#eceef2]">Eco / Güç ve Bellek Tasarrufu</span>
                {#if appState.ecoMode}
                  <span class="rounded-full bg-[#38d9e8]/15 px-2 py-0.5 text-[10px] font-medium text-[#5eead4]">
                    Aktif
                  </span>
                {/if}
              </div>
              <div class="mt-0.5 text-[11.5px] text-[#787d89]">
                GPU efektlerini, arka plan yükünü ve seçtiğin RAM kurallarını tek tuşla devreye alır.
              </div>
            </div>
            {@render toggleSwitch(appState.ecoMode, () => appState.toggleEcoMode(), "Eco Modu")}
          </div>

          <div class="mt-3.5 space-y-3 rounded-xl bg-[#111214] p-3 ring-1 ring-white/[0.05]">
            <div>
              <div class="mb-2 px-1 text-[10.5px] font-semibold uppercase tracking-wider text-[#6d727e]">
                Bellek & Arayüz Tasarrufu
              </div>
              <div class="divide-y divide-white/[0.05]">
                <div class="flex items-center justify-between gap-3 py-2 first:pt-0.5">
                  <div class="min-w-0">
                    <div class="text-[12px] font-medium text-[#e0e3ea]">
                      Sade Eco (Sözler & Albüm Bilgisini Duraklat)
                    </div>
                    <div class="text-[11px] text-[#727783]">
                      Eco açıkken sadece Sıra panelini yükler; söz ve albüm verisi çekmez.
                    </div>
                  </div>
                  {@render toggleSwitch(
                    appState.ecoMinimalPanels,
                    () => appState.toggleEcoMinimalPanels(),
                    "Sade Eco"
                  )}
                </div>

                <div class="flex items-center justify-between gap-3 py-2">
                  <div class="min-w-0">
                    <div class="text-[12px] font-medium text-[#e0e3ea]">Sırayı 5 Parça ile Sınırla</div>
                    <div class="text-[11px] text-[#727783]">
                      Sıra listesinde en fazla 5 parça tutarak DOM ve bellek yükünü azaltır.
                    </div>
                  </div>
                  {@render toggleSwitch(
                    appState.ecoLimitQueue5,
                    () => appState.toggleEcoLimitQueue5(),
                    "Sırayı 5 Parça ile Sınırla"
                  )}
                </div>

                <div class="flex items-center justify-between gap-3 py-2">
                  <div class="min-w-0">
                    <div class="text-[12px] font-medium text-[#e0e3ea]">Liste ve Sıra Kapaklarını Gizle</div>
                    <div class="text-[11px] text-[#727783]">
                      Satırlardaki küçük kapakları çizmez (~35–60 MB RAM tasarrufu).
                    </div>
                  </div>
                  {@render toggleSwitch(
                    appState.ecoHideRowCovers,
                    () => appState.toggleEcoHideRowCovers(),
                    "Liste ve Sıra Kapaklarını Gizle"
                  )}
                </div>

                <div class="flex items-center justify-between gap-3 py-2">
                  <div class="min-w-0">
                    <div class="text-[12px] font-medium text-[#e0e3ea]">Otomatik Zen Görünümüne Geç</div>
                    <div class="text-[11px] text-[#727783]">
                      Eco açılınca kenar çubuğunu gizler, kapanınca önceki yerleşime döner.
                    </div>
                  </div>
                  {@render toggleSwitch(
                    appState.ecoAutoZen,
                    () => appState.toggleEcoAutoZen(),
                    "Otomatik Zen Görünümü"
                  )}
                </div>

                <div class="flex items-center justify-between gap-3 py-2 last:pb-0.5">
                  <div class="min-w-0">
                    <div class="text-[12px] font-medium text-[#e0e3ea]">Belleği Otomatik Sıkıştır</div>
                    <div class="text-[11px] text-[#727783]">
                      Eco açıldığında ve pencere gizlendiğinde kullanılmayan RAM'i serbest bırakır.
                    </div>
                  </div>
                  {@render toggleSwitch(
                    appState.ecoTrimMemory,
                    () => appState.toggleEcoTrimMemory(),
                    "Belleği Otomatik Sıkıştır"
                  )}
                </div>
              </div>
            </div>

            <div class="border-t border-white/[0.06] pt-2.5">
              <div class="mb-2 px-1 text-[10.5px] font-semibold uppercase tracking-wider text-[#6d727e]">
                Güç & Ağ Tasarrufu
              </div>
              <div class="divide-y divide-white/[0.05]">
                <div class="flex items-center justify-between gap-3 py-2 first:pt-0.5">
                  <div class="min-w-0">
                    <div class="text-[12px] font-medium text-[#e0e3ea]">Pilde Otomatik Aç</div>
                    <div class="text-[11px] text-[#727783]">
                      Dizüstü bataryaya geçtiğinde Eco Modunu kendiliğinden etkinleştirir.
                    </div>
                  </div>
                  {@render toggleSwitch(
                    appState.ecoAutoBattery,
                    () => appState.toggleEcoAutoBattery(),
                    "Pilde Otomatik Aç"
                  )}
                </div>

                <div class="flex items-center justify-between gap-3 py-2">
                  <div class="min-w-0">
                    <div class="text-[12px] font-medium text-[#e0e3ea]">Ses Kalitesini 160k'ya Düşür</div>
                    <div class="text-[11px] text-[#727783]">
                      Eco açıkken ağ yükünü azaltır. İndirilmiş parçan varsa kalite düşmez, çünkü
                      indirilenler yalnızca indikleri kalitede diskten çalabilir.
                    </div>
                  </div>
                  {@render toggleSwitch(
                    appState.ecoLowerBitrate,
                    () => appState.toggleEcoLowerBitrate(),
                    "Ses Kalitesini 160k'ya Düşür"
                  )}
                </div>

                <div class="flex items-center justify-between gap-3 py-2 last:pb-0.5">
                  <div class="min-w-0">
                    <div class="text-[12px] font-medium text-[#e0e3ea]">Discord RPC'yi Duraklat</div>
                    <div class="text-[11px] text-[#727783]">
                      Eco açıkken Discord durum güncellemesini geçici olarak durdurur.
                    </div>
                  </div>
                  {@render toggleSwitch(
                    appState.ecoPauseDiscord,
                    () => appState.toggleEcoPauseDiscord(),
                    "Discord RPC'yi Duraklat"
                  )}
                </div>
              </div>
            </div>
          </div>
        </div>

        <div class="flex items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">Discord Rich Presence</div>
            <div class="text-[11.5px] text-[#787d89]">
              Discord profilinde "Spox dinliyor" kartı, albüm kapağı ve canlı süre barı gösterir.
            </div>
          </div>
          {@render toggleSwitch(discordRpcEnabled, onToggleDiscordRpc, "Discord Rich Presence")}
        </div>

        <div class="px-4 py-3.5">
          <div class="flex items-center justify-between gap-4">
            <div>
              <div class="flex items-center gap-2">
                <span class="text-[13px] font-medium text-[#eceef2]">OBS Yayın Widget'ı (Browser Source)</span>
                {#if obsStatus?.enabled}
                  <span class="rounded-full bg-[#38d9e8]/15 px-2 py-0.5 text-[10px] font-medium text-[#5eead4]">
                    Aktif • :{obsStatus.port}
                  </span>
                {/if}
              </div>
              <div class="mt-0.5 text-[11.5px] text-[#787d89]">
                Eklentisiz, şeffaf arka planlı canlı şarkı kartı. OBS'te Tarayıcı (Browser) kaynağı olarak ekle.
              </div>
            </div>
            {@render toggleSwitch(Boolean(obsStatus?.enabled), () => void handleToggleObs(), "OBS Yayın Widget'ı")}
          </div>

          {#if obsStatus?.enabled}
            <div class="spox-view-enter mt-3 space-y-2.5 rounded-xl bg-[#111214] p-3 ring-1 ring-white/[0.06]">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div class="flex gap-1 rounded-lg bg-[#191b1f] p-0.5">
                  {#each [
                    { id: "card", label: "Modern Kart" },
                    { id: "compact", label: "Kompakt Şerit" },
                    { id: "minimal", label: "Minimal" },
                  ] as st (st.id)}
                    <button
                      type="button"
                      onclick={() => (obsStyle = st.id as "card" | "compact" | "minimal")}
                      class="rounded-md px-2.5 py-1 text-[11px] font-medium transition-colors {obsStyle === st.id
                        ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/45'
                        : 'text-[#7c818d] hover:text-[#d5d8e0]'}"
                    >
                      {st.label}
                    </button>
                  {/each}
                </div>

                <label class="flex cursor-pointer items-center gap-1.5 text-[11px] text-[#a2a7b2]">
                  <input
                    type="checkbox"
                    bind:checked={obsHidePaused}
                    class="h-3.5 w-3.5 accent-[#38d9e8]"
                  />
                  <span>Duraklatınca gizle</span>
                </label>
              </div>

              <div class="flex items-center gap-1.5">
                <input
                  type="text"
                  readonly
                  value={obsWidgetUrl}
                  onclick={(e) => (e.currentTarget as HTMLInputElement).select()}
                  class="h-8 min-w-0 flex-1 rounded-lg bg-[#191b1f] px-2.5 font-mono text-[11px] text-[#c5c9d2] ring-1 ring-white/[0.06] outline-none"
                  aria-label="OBS Tarayıcı Kaynağı URL"
                />
                <button
                  type="button"
                  onclick={() => void copyObsUrl()}
                  class="flex h-8 shrink-0 items-center gap-1.5 rounded-lg bg-[#38d9e8] px-3 text-[11.5px] font-semibold text-[#111214] transition-opacity hover:opacity-90"
                >
                  <Icon name={obsCopied ? "check" : "copy"} size={12} />
                  <span>{obsCopied ? "Kopyalandı" : "Kopyala"}</span>
                </button>
                <button
                  type="button"
                  onclick={() => void openExternalUrl(obsWidgetUrl)}
                  class="flex h-8 shrink-0 items-center gap-1 rounded-lg bg-white/[0.07] px-2.5 text-[11.5px] font-medium text-[#d5d8e0] transition-colors hover:bg-white/[0.12] hover:text-white"
                  title="Tarayıcıda canlı önizle"
                >
                  <span>Önizle</span>
                </button>
              </div>

              <div class="text-[10.5px] text-[#6d727e]">
                OBS → Kaynaklar (+) → Tarayıcı (Browser) → URL'yi yapıştır • Önerilen boyut:
                {obsStyle === "compact" ? "340 × 84" : obsStyle === "minimal" ? "380 × 94" : "380 × 120"}
              </div>
            </div>
          {/if}
        </div>

        <div class="flex items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">
              Yerel Önbellek (SQLite + 250 MB LRU Kapak)
            </div>
            <div class="text-[11.5px] text-[#787d89]">
              {spotifyStore.cacheStats?.cachedEntries ?? 0} kayıt ({formatBytes(
                spotifyStore.cacheStats?.dbSizeBytes ?? 0
              )}) • {spotifyStore.cacheStats?.coverCount ?? 0} kapak ({formatBytes(
                spotifyStore.cacheStats?.coverSizeBytes ?? 0
              )})
            </div>
          </div>
          <button
            type="button"
            onclick={() => spotifyStore.purgeCache()}
            class="rounded-xl bg-white/[0.07] px-3.5 py-1.5 text-xs font-medium text-[#d5d8e0] transition-colors hover:bg-white/[0.12] hover:text-white"
          >
            Temizle
          </button>
        </div>

        <div class="flex items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">
              Uygulama Güncellemeleri (v{health?.version ?? "0.1.3"})
            </div>
            <div class="text-[11.5px] text-[#787d89]">
              {availableUpdate
                ? `Yeni sürüm mevcut: v${availableUpdate.version}`
                : "Yeni sürümler GitHub Releases üzerinden otomatik denetlenir."}
            </div>
          </div>
          {#if availableUpdate}
            <button
              type="button"
              disabled={installingUpdate}
              onclick={onInstallUpdate}
              class="rounded-xl bg-[#38d9e8] px-3.5 py-1.5 text-xs font-semibold text-[#111214] transition-colors hover:bg-[#5eead4] disabled:opacity-50"
            >
              {installingUpdate ? "Kuruluyor..." : `v${availableUpdate.version} Kur`}
            </button>
          {:else}
            <button
              type="button"
              disabled={checkingUpdate}
              onclick={onCheckForUpdate}
              class="rounded-xl bg-white/[0.07] px-3.5 py-1.5 text-xs font-medium text-[#d5d8e0] transition-colors hover:bg-white/[0.12] hover:text-white disabled:opacity-50"
            >
              {checkingUpdate ? "Denetleniyor..." : "Denetle"}
            </button>
          {/if}
        </div>
      </div>
    </div>

    <EqualizerPanel />
    <GlobalShortcutsPanel />

    <!-- Section 3: Ses & Hesap -->
    {#if spotifyStore.isAuthenticated}
      <div class="space-y-2">
        <div class="px-1 text-[11px] font-semibold uppercase tracking-wider text-[#6f7480]">
          Ses Motoru & Hesap
        </div>
        <div class="divide-y divide-white/[0.06] rounded-2xl bg-[#15161a] ring-1 ring-white/[0.06]">
          <div class="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5">
            <div>
              <div class="text-[13px] font-medium text-[#eceef2]">Ses Çıkış Cihazı (Yerel Motor)</div>
              <div class="text-[11.5px] text-[#787d89]">
                Sistem varsayılanını değiştirmeden Spox sesini belirli kulaklık veya hoparlöre yönlendir.
              </div>
            </div>
            <div class="relative">
              <button
                type="button"
                disabled={audioOutputBusy}
                onclick={() => (audioOutputMenuOpen = !audioOutputMenuOpen)}
                class="inline-flex max-w-64 items-center gap-2 rounded-xl bg-[#111214] px-3 py-1.5 text-xs text-[#eceef2] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.06] hover:ring-white/[0.15] disabled:opacity-50"
              >
                <Icon name="volume" size={13} class="shrink-0 text-[#5eead4]" />
                <span class="truncate">{selectedAudioOutput || "Sistem Varsayılanı"}</span>
                <Icon name="chevron-down" size={12} class="shrink-0 text-[#7c818d]" />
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
                  <button
                    type="button"
                    onclick={() => {
                      audioOutputMenuOpen = false;
                      void handleSelectAudioOutput("");
                    }}
                    class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-white/[0.07] {!selectedAudioOutput
                      ? 'bg-[#38d9e8]/12 font-medium text-[#5eead4]'
                      : 'text-[#d8dce3]'}"
                  >
                    <span class="truncate">Sistem Varsayılanı</span>
                    {#if !selectedAudioOutput}
                      <Icon name="check" size={13} class="shrink-0 text-[#5eead4]" />
                    {/if}
                  </button>
                  {#each audioOutputDevices as dev (dev)}
                    {@const active = selectedAudioOutput === dev}
                    <button
                      type="button"
                      onclick={() => {
                        audioOutputMenuOpen = false;
                        void handleSelectAudioOutput(dev);
                      }}
                      class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-left transition-colors hover:bg-white/[0.07] {active
                        ? 'bg-[#38d9e8]/12 font-medium text-[#5eead4]'
                        : 'text-[#d8dce3]'}"
                    >
                      <span class="truncate">{dev}</span>
                      {#if active}
                        <Icon name="check" size={13} class="shrink-0 text-[#5eead4]" />
                      {/if}
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
          </div>

          <div class="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5">
            <div>
              <div class="text-[13px] font-medium text-[#eceef2]">Parçalar Arası Yumuşak Geçiş (Crossfade)</div>
              <div class="text-[11.5px] text-[#787d89]">
                Parça bitmeden önce sesi yumuşakça düşürerek sonraki parçaya geçer (Gapless her zaman açık).
              </div>
            </div>
            <div class="flex gap-1 rounded-xl bg-[#111214] p-1">
              {#each [0, 3, 5, 8, 12] as sec (sec)}
                {@const active = appState.crossfadeSeconds === sec}
                <button
                  type="button"
                  onclick={() => appState.setCrossfadeSeconds(sec)}
                  class="rounded-lg px-2.5 py-1 text-[11px] font-medium tabular-nums transition-colors {active
                    ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/45'
                    : 'text-[#7c818d] hover:text-[#d5d8e0]'}"
                >
                  {sec === 0 ? "Kapalı" : `${sec} sn`}
                </button>
              {/each}
            </div>
          </div>

          {#if WEB_SDK_SUPPORTED || spotifyStore.soloist?.supported}
          <div class="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5">
            <div>
              <div class="flex items-center gap-2">
                <span class="text-[13px] font-medium text-[#eceef2]">Ses Motoru Modu</span>
                {#if spotifyStore.audioEngineMode === "web-sdk"}
                  <span class="rounded-full bg-[#38d9e8]/15 px-2 py-0.5 text-[10.5px] font-medium text-[#5eead4]">
                    {spotifyStore.officialReady ? "Resmi DRM Hazır" : spotifyStore.officialBusy ? "Bağlanıyor..." : "Çalınca yüklenir"}
                  </span>
                {:else if spotifyStore.audioEngineMode === "soloist"}
                  <span class="rounded-full bg-[#38d9e8]/15 px-2 py-0.5 text-[10.5px] font-medium text-[#5eead4]">
                    {spotifyStore.officialReady
                      ? "Soloist hazır"
                      : spotifyStore.officialBusy
                        ? "Bağlanıyor..."
                        : spotifyStore.officialError
                          ? "Bağlı değil"
                          : "Çalınca başlar"}
                  </span>
                {/if}
              </div>
              <div class="mt-0.5 text-[11.5px] text-[#787d89]">
                {WEB_SDK_SUPPORTED
                  ? "Spotify bazı hesaplarda yerel motora ses anahtarı vermediğinde Uyumlu (Resmi DRM) mod otomatik devreye girer."
                  : "Spotify bazı hesaplarda yerel motora ses anahtarı vermez. O zaman Soloist'i seç."}
              </div>
              {#if spotifyStore.officialError && spotifyStore.audioEngineMode !== "native"}
                <div class="mt-1 text-[11px] text-amber-300/90">{spotifyStore.officialError}</div>
              {/if}
            </div>
            <div class="flex gap-1 rounded-xl bg-[#111214] p-1">
              <button
                type="button"
                onclick={() => void spotifyStore.setAudioEngineMode("native")}
                class="rounded-lg px-2.5 py-1 text-[11px] font-medium transition-colors {spotifyStore.audioEngineMode === 'native'
                  ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/45'
                  : 'text-[#7c818d] hover:text-[#d5d8e0]'}"
              >
                Yerel (librespot)
              </button>
              {#if spotifyStore.soloist?.supported}
                <button
                  type="button"
                  onclick={() => void useSoloistEngine()}
                  class="rounded-lg px-2.5 py-1 text-[11px] font-medium transition-colors {spotifyStore.audioEngineMode === 'soloist'
                    ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/45'
                    : 'text-[#7c818d] hover:text-[#d5d8e0]'}"
                >
                  Soloist
                </button>
              {/if}
              {#if WEB_SDK_SUPPORTED}
                <button
                  type="button"
                  onclick={() => void useDrmEngine()}
                  class="rounded-lg px-2.5 py-1 text-[11px] font-medium transition-colors {spotifyStore.audioEngineMode === 'web-sdk'
                    ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/45'
                    : 'text-[#7c818d] hover:text-[#d5d8e0]'}"
                >
                  Uyumlu (Resmi DRM)
                </button>
              {/if}
            </div>
          </div>
          {/if}

          <div class="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5">
            <div>
              <div class="text-[13px] font-medium text-[#eceef2]">Ses Kalitesi (Akış Bitrate)</div>
              <div class="text-[11.5px] text-[#787d89]">
                Yerel ses motorunun akış kalitesi (değiştirince motor anında yenilenir). Başka kalitede
                indirdiklerini yeniden indirmen gerekir.
              </div>
            </div>
            <div class="flex gap-1 rounded-xl bg-[#111214] p-1">
              {#each [
                { kbps: 96, label: "Düşük (96k)" },
                { kbps: 160, label: "Normal (160k)" },
                { kbps: 320, label: "Yüksek (320k)" },
              ] as q (q.kbps)}
                {@const active = audioQualityKbps === q.kbps}
                <button
                  type="button"
                  disabled={audioQualityBusy}
                  onclick={() => onSetAudioQuality(q.kbps)}
                  class="rounded-lg px-2.5 py-1 text-[11px] font-medium transition-colors disabled:opacity-50 {active
                    ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/45'
                    : 'text-[#7c818d] hover:text-[#d5d8e0]'}"
                >
                  {q.label}
                </button>
              {/each}
            </div>
          </div>

          <div class="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5">
            <div>
              <div class="flex items-center gap-2">
                <span class="text-[13px] font-medium text-[#eceef2]">Yerel Ses Motoru (librespot)</span>
                <span
                  class="rounded-full px-2 py-0.5 text-[10.5px] font-medium {spotifyStore.localEngine?.running
                    ? 'bg-[#38d9e8]/15 text-[#5eead4]'
                    : 'bg-white/[0.06] text-[#7c818d]'}"
                >
                  {spotifyStore.localEngine?.running ? "Çalışıyor" : "Kapalı"}
                </span>
              </div>
              <div class="mt-0.5 text-[11.5px] text-[#787d89]">
                {spotifyStore.audioEngineMode !== "native"
                  ? `Ses şu an ${spotifyStore.audioEngineMode === "soloist" ? "Soloist" : "Web SDK"} ile çalar; bu motor listeler/arama için 429'suz açık kalmalıdır.`
                  : spotifyStore.localEngine?.running
                    ? "Resmi Spotify kapalıyken doğrudan çalar."
                    : "Spotify Premium gerektirir."}
              </div>
              {#if spotifyStore.localEngine?.lastError}
                <div class="mt-1 text-[11px] text-amber-300/90">
                  {spotifyStore.localEngine.lastError}
                </div>
              {/if}
            </div>
            <div class="flex gap-1.5">
              {#if spotifyStore.localEngine?.running}
                <button
                  type="button"
                  disabled={spotifyStore.localEngineBusy}
                  onclick={() => spotifyStore.restartLocalAudio()}
                  class="rounded-xl bg-white/[0.07] px-3 py-1.5 text-xs font-medium text-[#d5d8e0] hover:bg-white/[0.12] disabled:opacity-50"
                  title="Kulaklık/hoparlör değiştirdiysen ses çıkışını yenile"
                >
                  Yeniden Başlat
                </button>
                <button
                  type="button"
                  disabled={spotifyStore.localEngineBusy}
                  onclick={() => spotifyStore.stopLocalAudio()}
                  class="rounded-xl bg-white/[0.07] px-3 py-1.5 text-xs font-medium text-[#d5d8e0] hover:bg-white/[0.12] disabled:opacity-50"
                >
                  Durdur
                </button>
              {:else}
                <button
                  type="button"
                  disabled={spotifyStore.localEngineBusy}
                  onclick={() => spotifyStore.startLocalAudio()}
                  class="rounded-xl bg-[#38d9e8] px-3.5 py-1.5 text-xs font-semibold text-[#111214] hover:bg-[#5eead4]"
                >
                  Başlat
                </button>
              {/if}
            </div>
          </div>

          {#if spotifyStore.soloist?.supported}
            <div class="px-4 py-3.5">
              <div class="flex flex-wrap items-center justify-between gap-4">
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2">
                    <span class="text-[13px] font-medium text-[#eceef2]">Soloist</span>
                    <span
                      class="rounded-full px-2 py-0.5 text-[10.5px] font-medium {!soloistInstalled
                        ? 'bg-white/[0.06] text-[#7c818d]'
                        : soloistDays !== null && soloistDays <= 7
                          ? 'bg-amber-400/15 text-amber-300'
                          : 'bg-[#38d9e8]/15 text-[#5eead4]'}"
                    >
                      {!soloistInstalled
                        ? "Kurulu değil"
                        : soloistDays === null
                          ? "Kurulu"
                          : spotifyStore.soloistExpired
                            ? "Süresi doldu"
                            : `${soloistDays} gün geçerli`}
                    </span>
                  </div>
                  <div class="mt-0.5 text-[11.5px] text-[#787d89]">
                    {confirmRemoveSoloist
                      ? "Soloist ve kaydettiğin anahtar bu bilgisayardan silinsin mi?"
                      : `Spotify'ın kendi küçük oynatıcısı${WEB_SDK_SUPPORTED ? ", Resmi DRM'den daha az bellek kullanır" : ""}. Spotify Premium ve sana ait bir API anahtarı gerekir.`}
                  </div>
                </div>
                <div class="flex items-center gap-1.5">
                  {#if confirmRemoveSoloist}
                    <button
                      type="button"
                      onclick={() => (confirmRemoveSoloist = false)}
                      class="rounded-xl bg-white/[0.07] px-3 py-1.5 text-xs font-medium text-[#d5d8e0] hover:bg-white/[0.12]"
                    >
                      Vazgeç
                    </button>
                    <button
                      type="button"
                      onclick={() => void deleteSoloist()}
                      class="rounded-xl bg-red-500/15 px-3 py-1.5 text-xs font-medium text-red-300 ring-1 ring-red-400/25 hover:bg-red-500/25"
                    >
                      Sil
                    </button>
                  {:else}
                    {#if soloistInstalled && !soloistGuide}
                      <button
                        type="button"
                        onclick={() => (confirmRemoveSoloist = true)}
                        class="rounded-xl bg-white/[0.07] px-3 py-1.5 text-xs font-medium text-[#d5d8e0] hover:bg-white/[0.12]"
                      >
                        Kaldır
                      </button>
                    {/if}
                    <button
                      type="button"
                      onclick={() =>
                        soloistGuide
                          ? (soloistGuide = null)
                          : void openSoloistGuide(soloistInstalled ? "update" : "setup")}
                      class="rounded-xl bg-white/[0.07] px-3 py-1.5 text-xs font-medium text-[#d5d8e0] hover:bg-white/[0.12]"
                    >
                      {soloistGuide ? "Kapat" : soloistInstalled ? "Yenisini kur" : "Adım adım kur"}
                    </button>
                    {#if soloistSignedOut && !soloistGuide}
                      <button
                        type="button"
                        onclick={() => void openSoloistGuide("setup")}
                        class="rounded-xl bg-[#38d9e8] px-3 py-1.5 text-xs font-semibold text-[#111214] hover:bg-[#5eead4]"
                      >
                        Hesabı bağla
                      </button>
                    {/if}
                  {/if}
                </div>
              </div>

              {#if soloistGuide}
                <div class="spox-view-enter mt-3" bind:this={soloistGuideEl}>
                  <SoloistGuide update={soloistGuide === "update"} onReady={onSoloistReady} />
                </div>
              {/if}
            </div>
          {/if}

          {#if WEB_SDK_SUPPORTED}
          <div class="px-4 py-3.5">
            <div class="flex flex-wrap items-center justify-between gap-4">
              <div>
                <div class="flex items-center gap-2">
                  <span class="text-[13px] font-medium text-[#eceef2]">İstemci Kimliği (Client ID)</span>
                  <span class="rounded-full bg-[#38d9e8]/15 px-2 py-0.5 text-[10.5px] font-medium text-[#5eead4]">
                    {spotifyStore.authStatus?.websdkClientId ? "Web SDK Bağlı" : "Yerleşik Masaüstü"}
                  </span>
                </div>
                <div class="mt-0.5 text-[11.5px] text-[#787d89]">
                  Yalnızca Uyumlu (Resmi DRM) motoru için gerekir. Spox'un geri kalanı kendi kimliğiyle çalışır.
                </div>
              </div>
              <div class="flex items-center gap-2">
                <div class="rounded-lg bg-[#111214] px-2.5 py-1.5 font-mono text-[11px] text-[#9a9fa8] ring-1 ring-white/[0.06]">
                  {spotifyStore.authStatus?.websdkClientId
                    ? `${spotifyStore.authStatus.websdkClientId.slice(0, 6)}…${spotifyStore.authStatus.websdkClientId.slice(-5)}`
                    : "65b708…a87bd"}
                </div>
                <button
                  type="button"
                  onclick={() => (showClientIdEditor = !showClientIdEditor)}
                  class="rounded-xl bg-white/[0.07] px-3 py-1.5 text-xs font-medium text-[#d5d8e0] hover:bg-white/[0.12]"
                >
                  {showClientIdEditor ? "Kapat" : spotifyStore.authStatus?.websdkClientId ? "Değiştir" : "Adım adım bağla"}
                </button>
              </div>
            </div>

            {#if showClientIdEditor || (spotifyStore.audioEngineMode === "web-sdk" && spotifyStore.officialError?.includes("Client ID"))}
              <div class="spox-view-enter mt-3" bind:this={clientIdGuideEl}>
                <ClientIdGuide
                  redirectUri={spotifyStore.authStatus?.redirectUri ?? "http://127.0.0.1:8898/login"}
                  connectedId={spotifyStore.authStatus?.websdkClientId}
                  busy={websdkLoginBusy}
                  onConnect={connectClientId}
                  onRemove={resetToDefaultClientId}
                />
              </div>
            {/if}
          </div>
          {/if}

          <div class="flex items-center justify-between gap-4 px-4 py-3.5">
            <div>
              <div class="text-[13px] font-medium text-[#eceef2]">{spotifyStore.user?.displayName}</div>
              <div class="text-[11.5px] text-[#787d89]">
                Spotify {spotifyStore.user?.product ?? "hesabı"} bağlı
              </div>
            </div>
            <button
              type="button"
              onclick={() => spotifyStore.logout()}
              class="inline-flex items-center gap-1.5 rounded-xl bg-red-500/15 px-3.5 py-1.5 text-xs font-medium text-red-300 ring-1 ring-red-400/25 transition-colors hover:bg-red-500/25"
            >
              <Icon name="logout" size={13} />
              <span>Çıkış Yap</span>
            </button>
          </div>
        </div>
      </div>
    {/if}

    <!-- Section 4: Hata & Teşhis Logu -->
    <div class="space-y-2">
      <div class="px-1 text-[11px] font-semibold uppercase tracking-wider text-[#6f7480]">
        Hata & Teşhis Logu
      </div>
      <div class="rounded-2xl bg-[#15161a] p-4 ring-1 ring-white/[0.06]">
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div>
            <div class="flex items-center gap-2">
              <span class="text-[13px] font-medium text-[#eceef2]">Ses Motoru Hata Kayıtları</span>
              <span class="rounded-full bg-white/[0.06] px-2 py-0.5 text-[10.5px] text-[#989da8]">
                {diagLogs.length} kayıt
              </span>
            </div>
            <div class="mt-0.5 text-[11.5px] text-[#787d89]">
              Çalma sorunlarını tespit etmek için son librespot uyarı ve hatalarını listeler.
            </div>
          </div>
          <div class="flex items-center gap-1.5">
            <button
              type="button"
              onclick={() => {
                diagOpen = !diagOpen;
                if (diagOpen) void refreshDiagLogs();
              }}
              class="rounded-xl bg-white/[0.07] px-3 py-1.5 text-xs font-medium text-[#d5d8e0] transition-colors hover:bg-white/[0.12] hover:text-white"
            >
              {diagOpen ? "Gizle" : "Logları Göster"}
            </button>
            <button
              type="button"
              onclick={() => void copyDiagLogs()}
              class="rounded-xl bg-[#38d9e8]/18 px-3 py-1.5 text-xs font-medium text-[#5eead4] ring-1 ring-[#38d9e8]/45 transition-colors hover:bg-[#38d9e8]/28"
            >
              Kopyala
            </button>
            {#if diagLogs.length > 0}
              <button
                type="button"
                onclick={async () => {
                  await clearDiagnosticLogs();
                  diagLogs = [];
                }}
                class="rounded-xl bg-white/[0.05] px-2.5 py-1.5 text-xs text-[#8e939f] hover:bg-white/[0.1] hover:text-white"
              >
                Temizle
              </button>
            {/if}
          </div>
        </div>

        {#if diagOpen}
          <div class="mt-3 max-h-52 overflow-auto rounded-xl bg-[#111214] p-3 font-mono text-[11px] leading-relaxed text-[#b7bcc6] ring-1 ring-white/[0.06]">
            {#if diagLogs.length === 0}
              <div class="text-[#6d727e]">Henüz kayıtlı hata veya uyarı yok.</div>
            {:else}
              {#each diagLogs as line, i (i)}
                <div class="break-all {line.includes('[ERROR]') ? 'text-amber-300' : 'text-[#989da8]'}">
                  {line}
                </div>
              {/each}
            {/if}
          </div>
        {/if}
      </div>
    </div>
  </div>
</div>
