<script module lang="ts">
  type Section = "general" | "look" | "layout" | "sound" | "stream" | "keys" | "saving" | "advanced";

  let memSection: Section = "general";
</script>

<script lang="ts">
  import { fromEngine, locale, percent, t } from "../i18n";
  import { fileSize } from "../format";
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
    openSpotifySettings,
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
    DEFAULT_THEME_COLOR,
    SHOWN_THEMES,
    type ThemeMode,
    UI_SCALE_PRESETS,
  } from "../stores/app.svelte";
  import { errorMessage } from "../errorMessage";
  import { discordStore } from "../stores/discord.svelte";
  import { privateSession } from "../stores/privateSession.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { BUTTON, DANGER, PRIMARY } from "../buttonStyles";
  import ClientIdGuide from "./ClientIdGuide.svelte";
  import BackupSetting from "./BackupSetting.svelte";
  import ColorPad from "./ColorPad.svelte";
  import ColorPicker from "./ColorPicker.svelte";
  import AlarmSetting from "./AlarmSetting.svelte";
  import BlockedSetting from "./BlockedSetting.svelte";
  import EqualizerPanel from "./EqualizerPanel.svelte";
  import GameSetting from "./GameSetting.svelte";
  import Icon from "./Icon.svelte";
  import KickPanel from "./KickPanel.svelte";
  import LanguageSetting from "./LanguageSetting.svelte";
  import LookSetting from "./LookSetting.svelte";
  import LastfmPanel from "./LastfmPanel.svelte";
  import ObsPanel from "./ObsPanel.svelte";
  import Segmented from "./Segmented.svelte";
  import SoloistSound from "./SoloistSound.svelte";
  import SettingRow from "./SettingRow.svelte";
  import TerminalSetting from "./TerminalSetting.svelte";
  import ShortcutsPanel from "./ShortcutsPanel.svelte";
  import Toggle from "./Toggle.svelte";
  import TwitchPanel from "./TwitchPanel.svelte";
  import { IS_MAC, WEB_SDK_SUPPORTED } from "../platform";
  import { keyCaps, keysOf } from "../shortcuts";

  interface Props {
    health: SystemHealth | null;
    ecoTrayEnabled: boolean;
    audioQualityKbps: number;
    audioQualityBusy: boolean;
    availableUpdate: UpdateInfo | null;
    checkingUpdate: boolean;
    installingUpdate: boolean;
    onToggleEcoTray: () => void;
    onSetAudioQuality: (kbps: number) => void;
    onCheckForUpdate: () => void;
    onInstallUpdate: () => void;
  }

  let {
    health,
    ecoTrayEnabled,
    audioQualityKbps,
    audioQualityBusy,
    availableUpdate,
    checkingUpdate,
    installingUpdate,
    onToggleEcoTray,
    onSetAudioQuality,
    onCheckForUpdate,
    onInstallUpdate,
  }: Props = $props();

  const SECTIONS: { id: Section; label: string }[] = [
    { id: "general", label: t("Genel") },
    { id: "look", label: t("Görünüm") },
    { id: "layout", label: t("Düzen") },
    { id: "sound", label: t("Ses") },
    { id: "stream", label: t("Yayın") },
    { id: "keys", label: t("Kısayollar") },
    { id: "saving", label: t("Tasarruf") },
    { id: "advanced", label: t("Gelişmiş") },
  ];
  const QUALITIES = [
    { value: 96, label: t("Düşük") },
    { value: 160, label: t("Normal") },
    { value: 320, label: t("Yüksek") },
  ];
  const CROSSFADES = [0, 3, 5, 8, 12].map((s) => ({ value: s, label: s ? t("{0} sn", s) : t("Kapalı") }));
  const CLEAN_INTERVALS = [0, 3, 5, 10, 15].map((m) => ({ value: m, label: m ? t("{0} dk", m) : t("Kapalı") }));
  const ECO_OPTIONS: { title: string; hint?: string; on: () => boolean; toggle: () => void }[] = [
    {
      title: t("Pile geçince kendiliğinden aç"),
      on: () => appState.ecoAutoBattery,
      toggle: () => appState.toggleEcoAutoBattery(),
    },
    {
      title: t("Sözleri ve şarkı bilgisini yükleme"),
      on: () => appState.ecoMinimalPanels,
      toggle: () => appState.toggleEcoMinimalPanels(),
    },
    {
      title: t("Sırada yalnızca 5 şarkı göster"),
      on: () => appState.ecoLimitQueue5,
      toggle: () => appState.toggleEcoLimitQueue5(),
    },
    {
      title: t("Listelerdeki küçük kapakları gizle"),
      on: () => appState.ecoHideRowCovers,
      toggle: () => appState.toggleEcoHideRowCovers(),
    },
    {
      title: t("Kenar çubuğunu gizle"),
      on: () => appState.ecoAutoZen,
      toggle: () => appState.toggleEcoAutoZen(),
    },
    {
      title: t("Pencere gizlenince belleği temizle"),
      on: () => appState.ecoTrimMemory,
      toggle: () => appState.toggleEcoTrimMemory(),
    },
    {
      title: t("Ses kalitesini Normal'e düşür"),
      hint: t("İndirilmiş şarkın varsa düşmez, çünkü onlar yalnızca indirildikleri kalitede çalar."),
      on: () => appState.ecoLowerBitrate,
      toggle: () => appState.toggleEcoLowerBitrate(),
    },
    {
      title: t("Discord'da göstermeyi durdur"),
      on: () => appState.ecoPauseDiscord,
      toggle: () => appState.toggleEcoPauseDiscord(),
    },
  ];
  // An engine that cannot play is the reason to be here, so its settings come first.
  const engineFailed = untrack(() =>
    Boolean(
      fromEngine(spotifyStore.localEngine?.lastError ?? "") ||
        (spotifyStore.audioEngineMode !== "native" && spotifyStore.officialError)
    )
  );
  let section = $state<Section>(engineFailed ? "advanced" : memSection);

  $effect(() => {
    const wanted = SECTIONS.find((s) => s.id === appState.settingsSection);
    if (!wanted) return;
    section = memSection = wanted.id;
    appState.settingsSection = null;
  });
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
        applied ? t("Ses çıkışı: {0}", applied) : t("Ses çıkışı: Sistem Varsayılanı")
      );
      await spotifyStore.restartSoloist();
    } catch (err) {
      spotifyStore.showToast(t("Ses çıkışı değiştirilemedi: {0}", errorMessage(err)));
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
          ? t("Spox bilgisayar açıldığında otomatik başlatılacak")
          : t("Otomatik başlatma kapatıldı")
      );
    } catch (err) {
      spotifyStore.showToast(t("Başlangıç ayarı güncellenemedi: {0}", errorMessage(err)));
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
        spotifyStore.showToast(t("Bellek sıkıştırıldı (~{0} MB serbest bırakıldı)", saved));
      } else {
        spotifyStore.showToast(t("Bellek sıkıştırıldı"));
      }
    } finally {
      trimmingMemory = false;
    }
  }

  function formatTime(ts: number): string {
    return new Date(ts).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
  }

  async function refreshDiagLogs() {
    diagLogs = await getDiagnosticLogs();
  }

  async function copyDiagLogs() {
    await refreshDiagLogs();
    const text = diagLogs.length > 0 ? diagLogs.join("\n") : t("Henüz hata kaydı yok.");
    try {
      await navigator.clipboard.writeText(text);
      spotifyStore.showToast(t("Hata logu panoya kopyalandı"));
    } catch {
      spotifyStore.showToast(t("Log kopyalanamadı"));
    }
  }

  let showClientIdEditor = $state(false);
  let clientIdGuideEl = $state<HTMLElement | null>(null);
  let websdkLoginBusy = $state(false);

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

  async function useSoloistEngine() {
    if (!soloistInstalled) return void (appState.soloistSetup = "setup");
    if (spotifyStore.soloistExpired) return void (appState.soloistSetup = "update");
    await spotifyStore.setAudioEngineMode("soloist");
    if (spotifyStore.audioEngineMode === "soloist" && !spotifyStore.officialReady) {
      appState.soloistSetup = "setup";
    }
  }

  async function deleteSoloist() {
    confirmRemoveSoloist = false;
    try {
      if (spotifyStore.audioEngineMode === "soloist") await spotifyStore.setAudioEngineMode("native");
      spotifyStore.soloist = await removeSoloist();
      spotifyStore.showToast(t("Soloist kaldırıldı"));
    } catch (e) {
      spotifyStore.showToast(errorMessage(e));
    }
  }

  async function showSpotifySettings() {
    try {
      await openSpotifySettings();
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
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
    const list: { value: EngineMode; label: string }[] = [];
    if (spotifyStore.soloist?.supported) list.push({ value: "soloist", label: "Soloist" });
    list.push({ value: "native", label: "Spox" });
    if (WEB_SDK_SUPPORTED) list.push({ value: "web-sdk", label: t("Uyumlu") });
    return list;
  });
  const engineState = $derived(
    spotifyStore.audioEngineMode === "native"
      ? null
      : spotifyStore.officialReady
        ? t("Hazır")
        : spotifyStore.officialBusy
          ? t("Bağlanıyor...")
          : spotifyStore.officialError
            ? t("Bağlı değil")
            : t("Çalınca başlar")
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
      spotifyStore.showToast(t("Web SDK kimliği bağlandı"));
      await spotifyStore.setAudioEngineMode("web-sdk");
    } catch (e) {
      spotifyStore.showToast(t("Web SDK giriş hatası: {0}", errorMessage(e)));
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
      spotifyStore.showToast(t("Web SDK kimliği kaldırıldı"));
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

</script>

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <div class="mx-auto w-full max-w-2xl pb-8">
    <h1 class="text-2xl font-bold tracking-tight text-ink">{t("Ayarlar")}</h1>

    <div class="mt-4 mb-3 flex flex-wrap gap-1.5" role="tablist" aria-label={t("Ayar bölümleri")}>
      {#each SECTIONS as item (item.id)}
        {@const active = section === item.id}
        <button
          type="button"
          role="tab"
          aria-selected={active}
          onclick={() => (section = memSection = item.id)}
          class="rounded-full px-3.5 py-1.5 text-[12px] font-medium transition-colors {active
            ? 'bg-ink text-inverse'
            : 'bg-white/[0.06] text-dim hover:bg-white/[0.1] hover:text-white'}"
        >
          {item.label}
        </button>
      {/each}
    </div>

    <div class="divide-y divide-white/[0.06]">
      {#if section === "general"}
        <SettingRow title={t("Bilgisayarla birlikte başlat")}>
          <Toggle
            checked={autostartEnabled}
            label={t("Bilgisayarla birlikte başlat")}
            onToggle={() => void handleToggleAutostart()}
          />
        </SettingRow>
        <SettingRow
          title={t("Pencereyi kapatınca çalmaya devam et")}
          hint={t("Arayüz bellekten silinir, müzik sistem tepsisinden sürer.")}
        >
          <Toggle
            checked={ecoTrayEnabled}
            label={t("Pencereyi kapatınca çalmaya devam et")}
            onToggle={onToggleEcoTray}
          />
        </SettingRow>
        <SettingRow title={t("Discord'da göster")} hint={t("Çalan şarkı Discord profilinde görünür.")}>
          <Toggle
            checked={discordStore.shows.song}
            label={t("Discord'da göster")}
            onToggle={() => void discordStore.toggle("song")}
          />
        </SettingRow>
        <SettingRow
          title={t("Discord'dan Jam'e katılma")}
          hint={t("Yalnızca Jam açıkken: Jam ve çalan şarkısı profilinde görünür, arkadaşların oradan katılabilir.")}
        >
          <Toggle
            checked={discordStore.shows.jam}
            label={t("Discord'dan Jam'e katılma")}
            onToggle={() => void discordStore.toggle("jam")}
          />
        </SettingRow>

        <LastfmPanel />
        {#if !IS_MAC}<GameSetting />{/if}

        <SettingRow
          title={t("Güncellemeler")}
          badge={health ? `v${health.version}` : null}
          hint={availableUpdate
            ? t("Yeni sürüm hazır: v{0}", availableUpdate.version)
            : t("Yeni sürümler kendiliğinden denetlenir.")}
        >
          <button type="button" onclick={() => (appState.releaseNotesOpen = true)} class={BUTTON}>
            {t("Sürüm notları")}
          </button>
          <button type="button" onclick={() => (appState.welcomeOpen = true)} class={BUTTON}>{t("Karşılama")}</button>
          <button type="button" onclick={() => (appState.tourOpen = true)} class={BUTTON}>{t("Tanıtım turu")}</button>
          {#if availableUpdate}
            <button type="button" disabled={installingUpdate} onclick={onInstallUpdate} class={PRIMARY}>
              {installingUpdate ? t("Kuruluyor...") : t("Güncelle")}
            </button>
          {:else}
            <button type="button" disabled={checkingUpdate} onclick={onCheckForUpdate} class={BUTTON}>
              {checkingUpdate ? t("Denetleniyor...") : t("Şimdi denetle")}
            </button>
          {/if}
        </SettingRow>

        {#if spotifyStore.isAuthenticated}
          <SettingRow
            title={spotifyStore.user?.displayName ?? t("Hesap")}
            hint={t("Spotify {0} bağlı", spotifyStore.user?.product ?? t("hesabı"))}
          >
            <button type="button" onclick={() => spotifyStore.logout()} class={DANGER}>{t("Çıkış yap")}</button>
          </SettingRow>
          <SettingRow
            title={t("Gizli oturum")}
            hint={privateSession.possible
              ? t("Açıkken Spox'ta çaldıkların arkadaşlarına ve Discord'a gösterilmez. Spox kapanınca biter.")
              : t("Gizli oturum yalnızca Spox motoruyla çalışır.")}
          >
            <Toggle
              checked={privateSession.on}
              label={t("Gizli oturum")}
              onToggle={() => void privateSession.toggle()}
            />
          </SettingRow>
          <SettingRow
            title={t("Spotify gizlilik ayarları")}
            hint={t("Dinleme etkinliği ve profilinde görünenler yalnızca Spotify uygulamasından değişir.")}
          >
            <button type="button" onclick={() => void showSpotifySettings()} class={BUTTON}>{t("Spotify'da aç")}</button>
          </SettingRow>
          <AlarmSetting />
          <BlockedSetting />
          <BackupSetting />
        {/if}
      {:else if section === "look"}
        <LanguageSetting />
        <SettingRow title={t("Tema")}>
          {#snippet more()}
            <div class="mt-3 grid grid-cols-[repeat(auto-fill,minmax(92px,1fr))] gap-x-3 gap-y-3.5">
              {#each [...SHOWN_THEMES, appState.customTheme] as theme (theme.id)}
                {@const active = appState.theme === theme.id}
                <button
                  type="button"
                  aria-pressed={active}
                  onclick={(e) => appState.setTheme(theme.id as ThemeMode, { x: e.clientX, y: e.clientY })}
                  class="group text-start"
                >
                  <span
                    class="flex h-14 w-full gap-1 overflow-hidden rounded-xl p-1.5 ring-inset {active
                      ? 'ring-2 ring-accent'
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
                        style="background-color: {'light' in theme && theme.light ? '#181a20' : '#fff'};"
                      ></span>
                    </span>
                  </span>
                  <span
                    dir="auto" class="mt-1.5 block truncate text-[11.5px] font-medium {active
                      ? 'text-ink'
                      : 'text-mid group-hover:text-ink'}"
                  >
                    {theme.label}
                  </span>
                </button>
              {/each}
            </div>
            {#if appState.theme === "custom"}
              <div class="spox-view-enter mt-4 max-w-72">
                <p class="mb-3 text-[11.5px] leading-relaxed text-mid">
                  {t("Bir renk seç, bütün uygulama ona göre boyanır. Açık bir renk açık tema yapar.")}
                </p>
                <ColorPad
                  value={appState.customThemeColor}
                  fallback={DEFAULT_THEME_COLOR}
                  onChange={(hex) => appState.setCustomThemeColor(hex)}
                />
              </div>
            {/if}
          {/snippet}
        </SettingRow>
        <SettingRow title={t("Vurgu rengi")} hint={t("Oynat düğmesi, çubuklar ve anahtarlar bu renkte olur.")}>
          <ColorPicker value={appState.accentColor} onChange={(hex) => appState.setAccentColor(hex)} />
        </SettingRow>
        <SettingRow title={t("Yazı ve arayüz boyutu")} hint={t("Klavyeyle de değişir, tuşları Kısayollar bölümünde.")}>
          <Segmented
            label={t("Yazı ve arayüz boyutu")}
            value={UI_SCALE_PRESETS.find((scale) => Math.abs(appState.uiScale - scale) < 0.02) ?? 0}
            options={UI_SCALE_PRESETS.map((scale) => ({ value: scale, label: percent(Math.round(scale * 100)) }))}
            onSelect={(scale) => appState.setUiScale(scale)}
          />
        </SettingRow>
        <SettingRow
          title={t("Büyük pencerede büyüt")}
          hint={t("2K ve 4K ekranlarda pencere büyüdükçe yazılar ve düğmeler de büyür.")}
        >
          <Toggle
            checked={appState.uiGrows}
            label={t("Büyük pencerede büyüt")}
            onToggle={() => appState.toggleUiGrows()}
          />
        </SettingRow>
        <SettingRow title={t("Kapak rengini ana ekrana yansıt")}>
          <Toggle
            checked={appState.ambientTintEnabled}
            label={t("Kapak rengini ana ekrana yansıt")}
            onToggle={() => appState.toggleAmbientTint()}
          />
        </SettingRow>
        <SettingRow title={t("Kapak rengini sözlere yansıt")}>
          <Toggle
            checked={appState.lyricsVisualizerEnabled}
            label={t("Kapak rengini sözlere yansıt")}
            onToggle={() => appState.toggleLyricsVisualizer()}
          />
        </SettingRow>
        <SettingRow
          title={t("Sözü olmayan şarkılarda dalga animasyonu")}
          hint={t("Sakin şarkılarda yavaş, hareketli şarkılarda daha canlı akar. Eco modunda kapalıdır.")}
        >
          <Toggle
            checked={appState.songWavesEnabled}
            label={t("Sözü olmayan şarkılarda dalga animasyonu")}
            onToggle={() => appState.toggleSongWaves()}
          />
        </SettingRow>
        <SettingRow title={t("Tam ekran arka planı")} hint={t("{0}Eco modunda hep sadedir.", keysOf("fsBackground")[0] ? t("Tam ekrandayken {0} ile de değişir. ", keyCaps(keysOf("fsBackground")[0]).join("+")) : "")}>
          <Segmented
            label={t("Tam ekran arka planı")}
            value={appState.fullscreenBackground}
            options={FULLSCREEN_BACKGROUNDS}
            onSelect={(kind) => appState.setFullscreenBackground(kind)}
          />
        </SettingRow>
      {:else if section === "layout"}
        <LookSetting />
      {:else if section === "sound"}
        {@const withSoloist = spotifyStore.audioEngineMode === "soloist"}
        {#if withSoloist}<SoloistSound />{/if}
        <SettingRow
          title={withSoloist ? t("İndirme kalitesi") : t("Ses kalitesi")}
          hint={t("Kaliteyi değiştirirsen indirdiklerini yeniden indirmen gerekir.")}
        >
          <Segmented
            label={t("Ses kalitesi")}
            value={audioQualityKbps}
            options={QUALITIES}
            disabled={audioQualityBusy}
            onSelect={onSetAudioQuality}
          />
        </SettingRow>
        <SettingRow title={t("Ses çıkışı")} hint={withSoloist && IS_MAC
            ? t("Soloist her zaman sistemin varsayılan aygıtından çalar.")
            : t("Yalnızca Spox'un sesi seçtiğin aygıta gider.")}>
          <div class="relative">
            <button
              type="button"
              disabled={audioOutputBusy}
              onclick={() => (audioOutputMenuOpen = !audioOutputMenuOpen)}
              class="inline-flex max-w-64 items-center gap-2 rounded-xl bg-white/[0.08] px-3 py-1.5 text-xs text-ink transition-colors hover:bg-white/[0.1] disabled:opacity-50"
            >
              <span dir="auto" class="truncate">{selectedAudioOutput || t("Sistem varsayılanı")}</span>
              <Icon name="chevron-down" size={12} class="shrink-0 text-muted" />
            </button>
            {#if audioOutputMenuOpen}
              <div
                class="fixed inset-0 z-40"
                role="presentation"
                onclick={() => (audioOutputMenuOpen = false)}
              ></div>
              <div
                class="no-scrollbar absolute top-10 end-0 z-50 max-h-60 w-72 overflow-y-auto rounded-2xl bg-raised p-1.5 text-xs shadow-[0_18px_48px_rgba(0,0,0,0.65)] ring-1 ring-white/[0.08]"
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
                    class="flex w-full items-center justify-between gap-2 rounded-xl px-2.5 py-2 text-start transition-colors hover:bg-white/[0.08] {active
                      ? 'font-medium text-ink'
                      : 'text-dim'}"
                  >
                    <span dir="auto" class="truncate">{device || t("Sistem varsayılanı")}</span>
                    {#if active}
                      <Icon name="check" size={13} class="shrink-0 text-accent-soft" />
                    {/if}
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        </SettingRow>
        <SettingRow title={t("Şarkılar arası yumuşak geçiş")}>
          <Segmented
            label={t("Şarkılar arası yumuşak geçiş")}
            value={appState.crossfadeSeconds}
            options={CROSSFADES}
            onSelect={(seconds) => appState.setCrossfadeSeconds(seconds)}
          />
        </SettingRow>
        {#if withSoloist}
          <p class="py-3 text-[11.5px] leading-snug text-mid">
            {t("Yumuşak geçiş ve ekolayzer yalnızca Spox motorunda çalışır. Şu an şarkıları Soloist çalıyor.")}
          </p>
        {/if}
        <EqualizerPanel />
      {:else if section === "stream"}
        <ObsPanel />
        <TwitchPanel />
        <KickPanel />
      {:else if section === "keys"}
        <ShortcutsPanel />
      {:else if section === "saving"}
        <SettingRow title={t("Tasarruf modu")} hint={t("Efektleri kapatır, daha az bellek ve pil harcar.")}>
          <Toggle checked={appState.ecoMode} label={t("Tasarruf modu")} onToggle={() => appState.toggleEcoMode()} />
          {#snippet more()}
            <button
              type="button"
              aria-expanded={ecoDetails}
              onclick={() => (ecoDetails = !ecoDetails)}
              class="mt-2 inline-flex items-center gap-1 text-[11.5px] font-medium text-mid transition-colors hover:text-ink"
            >
              {t("Tasarruf modunda neler değişsin?")}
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
                      <div class="text-[12px] text-soft">{option.title}</div>
                      {#if option.hint}
                        <div class="text-[11px] leading-snug text-muted">{option.hint}</div>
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
          title={t("Bellek kullanımı")}
          badge={fromEngine(usage?.powerLabel ?? "")}
          hint={!usage
            ? t("Ölçülüyor...")
            : IS_MAC
              ? t("Çekirdek {0} MB", Math.round(usage.coreRamMb))
              : t("Şu an {0} MB. Pencere kapalıyken {1} MB.", Math.round(usage.totalRamMb), Math.round(usage.coreRamMb))}
        >
          <button type="button" onclick={() => void handleTrimMemory()} disabled={trimmingMemory} class={BUTTON}>
            {trimmingMemory ? t("Temizleniyor...") : t("Şimdi temizle")}
          </button>
        </SettingRow>
        <SettingRow
          title={t("Belleği kendiliğinden temizle")}
          hint={appState.lastMemoryCleanAt
            ? t("Son temizlik: {0}", formatTime(appState.lastMemoryCleanAt))
            : t("Kullanılmayan bellek belirli aralıklarla bırakılır.")}
        >
          <Segmented
            label={t("Belleği kendiliğinden temizle")}
            value={appState.autoMemoryCleanMinutes}
            options={CLEAN_INTERVALS}
            onSelect={(minutes) => appState.setAutoMemoryCleanMinutes(minutes)}
          />
        </SettingRow>
        <SettingRow
          title={t("Önbellek")}
          hint={t("Kapaklar ve listeler diskte {0} yer kaplıyor.", fileSize( (spotifyStore.cacheStats?.dbSizeBytes ?? 0) + (spotifyStore.cacheStats?.coverSizeBytes ?? 0) ))}
        >
          <button type="button" onclick={() => spotifyStore.purgeCache()} class={BUTTON}>{t("Temizle")}</button>
        </SettingRow>
      {:else}
        {#if spotifyStore.isAuthenticated}
          {#if WEB_SDK_SUPPORTED || spotifyStore.soloist?.supported}
            <SettingRow
              title={t("Şarkıları çalan motor")}
              badge={engineState}
              hint={t("Soloist önerilir, yeni hesaplarda da çalar. Spox motoru kurulum istemez ama daha çok eski hesaplarda çalar.")}
              error={spotifyStore.audioEngineMode !== "native" ? spotifyStore.officialError : null}
            >
              <Segmented
                label={t("Şarkıları çalan motor")}
                value={spotifyStore.audioEngineMode}
                options={engines}
                onSelect={(mode) => void selectEngine(mode)}
              />
            </SettingRow>
          {/if}

          <SettingRow
            title={t("Spox motoru")}
            badge={spotifyStore.localEngine?.running ? t("Çalışıyor") : t("Kapalı")}
            hint={spotifyStore.audioEngineMode !== "native"
              ? t("Şarkıları başka bir motor çalıyor. Listeler ve arama için bu da açık kalmalı.")
              : t("Ses gelmiyorsa yeniden başlat. Spotify Premium gerekir.")}
            error={fromEngine(spotifyStore.localEngine?.lastError ?? "")}
          >
            {#if spotifyStore.localEngine?.running}
              <button
                type="button"
                disabled={spotifyStore.localEngineBusy}
                onclick={() => spotifyStore.stopLocalAudio()}
                class={BUTTON}
              >
                {t("Durdur")}
              </button>
              <button
                type="button"
                disabled={spotifyStore.localEngineBusy}
                onclick={() => spotifyStore.restartLocalAudio()}
                class={BUTTON}
              >
                {t("Yeniden başlat")}
              </button>
            {:else}
              <button
                type="button"
                disabled={spotifyStore.localEngineBusy}
                onclick={() => spotifyStore.startLocalAudio()}
                class={PRIMARY}
              >
                {t("Başlat")}
              </button>
            {/if}
          </SettingRow>

          {#if spotifyStore.soloist?.supported}
            <SettingRow
              title="Soloist"
              badge={!soloistInstalled
                ? t("Kurulu değil")
                : soloistDays === null
                  ? t("Kurulu")
                  : spotifyStore.soloistExpired
                    ? t("Süresi doldu")
                    : t("{0} gün geçerli", soloistDays)}
              hint={confirmRemoveSoloist
                ? t("Soloist ve kaydettiğin anahtar bu bilgisayardan silinsin mi?")
                : t("Spotify'ın kendi küçük oynatıcısı. Premium ve sana ait bir API anahtarı gerekir.")}
            >
              {#if confirmRemoveSoloist}
                <button type="button" onclick={() => (confirmRemoveSoloist = false)} class={BUTTON}>
                  {t("Vazgeç")}
                </button>
                <button type="button" onclick={() => void deleteSoloist()} class={DANGER}>{t("Sil")}</button>
              {:else}
                {#if soloistInstalled}
                  <button type="button" onclick={() => (confirmRemoveSoloist = true)} class={BUTTON}>
                    {t("Kaldır")}
                  </button>
                {/if}
                <button
                  type="button"
                  onclick={() => (appState.soloistSetup = soloistInstalled ? "update" : "setup")}
                  class={BUTTON}
                >
                  {soloistInstalled ? t("Yenisini kur") : t("Adım adım kur")}
                </button>
                {#if soloistSignedOut}
                  <button type="button" onclick={() => (appState.soloistSetup = "setup")} class={PRIMARY}>
                    {t("Hesabı bağla")}
                  </button>
                {/if}
              {/if}
            </SettingRow>
          {/if}

          {#if WEB_SDK_SUPPORTED}
            {@const clientId = spotifyStore.authStatus?.websdkClientId}
            <SettingRow
              title={t("Uyumlu motorun kimliği")}
              badge={clientId ? `${clientId.slice(0, 6)}…${clientId.slice(-5)}` : t("Bağlı değil")}
              hint={t("Yalnızca Uyumlu motoru kullanacaksan gerekir (Client ID).")}
            >
              <button type="button" onclick={() => (showClientIdEditor = !showClientIdEditor)} class={BUTTON}>
                {showClientIdEditor ? t("Kapat") : clientId ? t("Değiştir") : t("Adım adım bağla")}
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

        {#if !IS_MAC}<TerminalSetting />{/if}
        <SettingRow title={t("Hata kayıtları")} hint={t("Bir sorun bildirirken kopyalayıp gönderebilirsin.")}>
          <button type="button" onclick={() => void copyDiagLogs()} class={BUTTON}>{t("Kopyala")}</button>
          <button
            type="button"
            onclick={() => {
              diagOpen = !diagOpen;
              if (diagOpen) void refreshDiagLogs();
            }}
            class={BUTTON}
          >
            {diagOpen ? t("Gizle") : t("Göster")}
          </button>
          {#snippet more()}
            {#if diagOpen}
              <div class="mt-3 max-h-52 overflow-auto rounded-xl bg-white/[0.04] p-3 font-mono text-[11px] leading-relaxed text-dim">
                {#each diagLogs as line, i (i)}
                  <div class="break-all {line.includes('[ERROR]') ? 'text-amber-300' : ''}">{line}</div>
                {:else}
                  <div class="text-muted">{t("Kayıtlı hata yok.")}</div>
                {/each}
              </div>
              {#if diagLogs.length > 0}
                <button
                  type="button"
                  onclick={async () => {
                    await clearDiagnosticLogs();
                    diagLogs = [];
                  }}
                  class="mt-2 text-[11.5px] font-medium text-mid transition-colors hover:text-ink"
                >
                  {t("Kayıtları sil")}
                </button>
              {/if}
            {/if}
          {/snippet}
        </SettingRow>
      {/if}
    </div>
  </div>
</div>
