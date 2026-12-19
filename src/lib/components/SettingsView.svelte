<script lang="ts">
  import { onMount } from "svelte";
  import {
    getResourceUsage,
    type ResourceUsage,
    type SystemHealth,
    type UpdateInfo,
  } from "../ipc/commands";
  import {
    ACCENT_PRESETS,
    appState,
    THEME_OPTIONS,
    UI_SCALE_PRESETS,
    type LayoutProfile,
  } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import EqualizerPanel from "./EqualizerPanel.svelte";
  import GlobalShortcutsPanel from "./GlobalShortcutsPanel.svelte";
  import Icon from "./Icon.svelte";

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

  const layouts: { id: LayoutProfile; label: string }[] = [
    { id: "classic", label: "Klasik" },
    { id: "compact", label: "Kompakt" },
    { id: "zen", label: "Zen" },
  ];

  // Live RAM & Power Monitor — polls every 3s ONLY while Settings is mounted (0% CPU when closed).
  onMount(() => {
    let disposed = false;
    const poll = () => {
      if (document.hidden || disposed) return;
      void getResourceUsage().then((res) => {
        if (!disposed) usage = res;
      });
    };
    poll();
    const id = setInterval(poll, 3000);
    return () => {
      disposed = true;
      clearInterval(id);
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

<div class="no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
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
        <span class="rounded-full bg-[#38d9e8]/15 px-2.5 py-0.5 text-[11px] font-medium text-[#5eead4] ring-1 ring-[#38d9e8]/30">
          {usage?.powerLabel ?? "Ölçülüyor..."}
        </span>
      </div>

      <div class="grid grid-cols-3 gap-2.5">
        <div class="rounded-xl bg-white/[0.03] p-3 ring-1 ring-white/[0.04]">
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

        <div class="rounded-xl bg-white/[0.03] p-3 ring-1 ring-white/[0.04]">
          <div class="text-[11px] text-[#7d828e]">Arayüz (WebView2)</div>
          <div class="mt-1 text-lg font-semibold tabular-nums text-[#eceef2]">
            {usage ? `${usage.uiRamMb.toFixed(1)} MB` : "—"}
          </div>
          <div class="mt-0.5 text-[10.5px] text-[#6d727e]">Pencere kapanınca sıfırlanır</div>
        </div>
      </div>

      <!-- Visual comparison bar vs official Spotify (~480 MB) -->
      <div class="mt-3.5">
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

        <div class="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">Ana Tema</div>
            <div class="text-[11.5px] text-[#787d89]">
              Koyu, Gece (AMOLED), Okyanus, Orman veya Açık görünüm.
            </div>
          </div>
          <div class="flex flex-wrap justify-end gap-1 rounded-xl bg-[#111214] p-1">
            {#each THEME_OPTIONS as t (t.id)}
              {@const active = appState.theme === t.id}
              <button
                type="button"
                onclick={(e) => appState.setTheme(t.id, { x: e.clientX, y: e.clientY })}
                class="inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-[11.5px] font-medium transition-colors {active
                  ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/45'
                  : 'text-[#7c818d] hover:text-[#d5d8e0]'}"
              >
                <span
                  class="h-2.5 w-2.5 rounded-full ring-1 ring-white/20"
                  style="background-color: {t.swatch};"
                ></span>
                <span>{t.label}</span>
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
          <div class="flex flex-wrap items-center gap-1.5">
            {#each ACCENT_PRESETS as preset (preset.id)}
              {@const active = appState.accentColor.toLowerCase() === preset.hex.toLowerCase()}
              <button
                type="button"
                onclick={() => appState.setAccentColor(preset.hex)}
                class="flex h-6 w-6 items-center justify-center rounded-full transition-transform hover:scale-110 {active
                  ? 'ring-2 ring-white ring-offset-2 ring-offset-[#15161a]'
                  : 'ring-1 ring-white/15'}"
                style="background-color: {preset.hex};"
                title={preset.label}
                aria-label={preset.label}
              ></button>
            {/each}
            <label
              class="ml-1 inline-flex cursor-pointer items-center gap-1.5 rounded-lg bg-white/[0.06] px-2.5 py-1 text-[11px] font-medium text-[#d5d8e0] ring-1 ring-white/[0.08] transition-colors hover:bg-white/[0.11]"
              title="İstediğin özel rengi seç"
            >
              <input
                type="color"
                value={appState.accentColor}
                oninput={(e) => appState.setAccentColor((e.currentTarget as HTMLInputElement).value)}
                class="h-4 w-4 cursor-pointer rounded border-0 bg-transparent p-0"
              />
              <span>Özel</span>
            </label>
          </div>
        </div>

        <div class="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">Arayüz Ölçeği (Zoom)</div>
            <div class="text-[11.5px] text-[#787d89]">
              Tüm yazı, simge ve panelleri ölçekler (Ctrl + / Ctrl - / Ctrl 0).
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
            <div class="text-[13px] font-medium text-[#eceef2]">Eco Tray Mode (Tepside Uyutma)</div>
            <div class="text-[11.5px] text-[#787d89]">
              Pencere kapatıldığında WebView kapatılır; müzik arka planda ~15 MB RAM ile çalar.
            </div>
          </div>
          {@render toggleSwitch(ecoTrayEnabled, onToggleEcoTray, "Eco Tray Mode")}
        </div>

        <div class="flex items-center justify-between gap-4 px-4 py-3.5">
          <div>
            <div class="text-[13px] font-medium text-[#eceef2]">Eco / Güç Tasarrufu Modu</div>
            <div class="text-[11.5px] text-[#787d89]">
              Animasyonları ve arka plan yoklamasını azaltır.
            </div>
          </div>
          {@render toggleSwitch(appState.ecoMode, () => appState.toggleEcoMode(), "Eco Modu")}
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
              <div class="text-[13px] font-medium text-[#eceef2]">Ses Kalitesi (Akış Bitrate)</div>
              <div class="text-[11.5px] text-[#787d89]">
                Yerel ses motorunun akış kalitesi (değiştirince motor anında yenilenir).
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
                {spotifyStore.localEngine?.running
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
  </div>
</div>
