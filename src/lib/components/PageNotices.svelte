<script lang="ts">
  import { t } from "../i18n";
  import type { UpdateInfo } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import ConnectionBanner from "./ConnectionBanner.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    isOffline: boolean;
    update: UpdateInfo | null;
    installing: boolean;
    onInstall: () => void;
  }

  let { isOffline, update, installing, onInstall }: Props = $props();

  /** The user closed the note about this version. */
  let dismissed = $state<string | null>(null);

  async function signInAgain() {
    await spotifyStore.logout();
    await spotifyStore.login();
  }
</script>

{#if isOffline}
  <div class="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-xl bg-amber-500/10 px-3.5 py-2 text-xs text-amber-200 ring-1 ring-amber-400/20">
    <span>{t("Çevrimdışısın. İndirilenler dahil bütün Spotify şarkıları çalmak için internet ister.")}</span>
    <button
      type="button"
      onclick={() => tabsStore.openTab({ id: "downloads", title: t("İndirilenler"), kind: "downloads" })}
      class="shrink-0 rounded-lg bg-amber-400/20 px-2.5 py-1 text-[11px] font-medium text-amber-100 transition-colors hover:bg-amber-400/30"
    >
      {t("İndirilenleri Aç")}
    </button>
  </div>
{/if}

{#if !isOffline}
  <ConnectionBanner />
{/if}

{#if update && update.version !== dismissed}
  <div class="mb-4 flex items-center justify-between gap-3 rounded-xl bg-track px-3.5 py-2.5 text-xs text-ink ring-1 ring-white/[0.08]">
    <span>
      {t("Yeni Spox sürümü hazır:")} <strong class="font-medium">v{update.version}</strong>
    </span>
    <div class="flex shrink-0 items-center gap-1.5">
      <button
        type="button"
        disabled={installing}
        onclick={onInstall}
        class="rounded-lg bg-ink px-3 py-1 text-[11px] font-medium text-inverse transition-colors hover:bg-white disabled:opacity-50"
      >
        {installing ? t("İndiriliyor...") : t("Şimdi Güncelle")}
      </button>
      <button
        type="button"
        disabled={installing}
        onclick={() => (dismissed = update.version)}
        class="flex h-6 w-6 items-center justify-center rounded-lg text-mid hover:bg-white/10 hover:text-white"
        aria-label={t("Kapat")}
      >
        <Icon name="close" size={12} />
      </button>
    </div>
  </div>
{/if}

{#if spotifyStore.isAuthenticated && spotifyStore.authStatus?.usingCustomClientId}
  <div class="mb-4 flex items-center justify-between gap-3 rounded-xl bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-200 ring-1 ring-amber-400/20">
    <span>
      {t("Özel geliştirici Client ID ile giriş yapıldığı için yerel ses motoru parça çalamıyor. Varsayılan girişe geçmek için tıkla:")}
    </span>
    <button
      type="button"
      onclick={signInAgain}
      class="shrink-0 rounded-lg bg-ink px-3 py-1 text-[11px] font-medium text-inverse hover:bg-white"
    >
      {t("Tek Tıkla Düzelt")}
    </button>
  </div>
{/if}

{#if spotifyStore.isAuthenticated && spotifyStore.errorMessage}
  <div class="mb-4 flex items-center justify-between gap-3 rounded-xl bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-200 ring-1 ring-amber-400/20">
    <span>{spotifyStore.errorMessage.replace(/^Error: /, "")}</span>
    <div class="flex shrink-0 items-center gap-1.5">
      <button
        type="button"
        onclick={() => {
          if (spotifyStore.errorMessage !== spotifyStore.engineHelp) {
            void spotifyStore.loadAuthenticatedData(true);
            return;
          }
          spotifyStore.errorMessage = null;
          if (spotifyStore.soloist?.supported) {
            appState.soloistSetup = spotifyStore.soloistExpired ? "update" : "setup";
          } else {
            tabsStore.openTab({ id: "settings", title: t("Ayarlar"), kind: "settings" });
          }
        }}
        class="shrink-0 rounded-lg bg-white/10 px-2.5 py-1 text-[11px] text-white hover:bg-white/15"
      >
        {spotifyStore.errorMessage === spotifyStore.engineHelp ? t("Motoru Kur") : t("Tekrar Dene")}
      </button>
      <button
        type="button"
        onclick={() => (spotifyStore.errorMessage = null)}
        class="flex h-6 w-6 items-center justify-center rounded-lg text-amber-200/70 hover:bg-white/10 hover:text-white"
        aria-label={t("Kapat")}
      >
        <Icon name="close" size={12} />
      </button>
    </div>
  </div>
{/if}
