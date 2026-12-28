<script lang="ts">
  import { t } from "../i18n";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

  async function handleLogin() {
    await spotifyStore.login();
  }
</script>

<div class="spox-page-scroll min-h-0 flex-1 overflow-y-auto">
  <div class="mx-auto flex min-h-full w-full max-w-md flex-col items-center justify-center px-4 py-6 text-center">
    <div class="mb-4 flex h-12 w-12 items-center justify-center rounded-2xl bg-[#22242a] text-[#eceef2] ring-1 ring-white/[0.06]">
      <Icon name="music" size={22} />
    </div>

    <h1 class="text-xl font-medium tracking-tight text-[#eceef2]">{t("Spox'a Hoş Geldin")}</h1>
    <p class="mt-1.5 text-[13px] leading-relaxed text-[#8f949f]">
      {t("Düşük güç tüketen, sade ve hızlı Spotify masaüstü deneyimi.")}
    </p>

    <div class="mt-5 w-full divide-y divide-white/[0.06] rounded-xl bg-[#151619] text-left ring-1 ring-white/[0.06]">
      <div class="flex items-start gap-2.5 px-3.5 py-2.5">
        <Icon name="device" size={14} class="mt-0.5 shrink-0 text-[#989da8]" />
        <div class="text-[11.5px] leading-relaxed text-[#9a9fa8]">
          <span class="font-medium text-[#d8dce3]">{t("Spotify Premium gerekir:")}</span> {t("Resmi Spotify kapalıyken Spox içinden doğrudan müzik çalabilmek için Spotify Premium hesabı gereklidir.")}
        </div>
      </div>
      <div class="flex items-start gap-2.5 px-3.5 py-2.5">
        <Icon name="leaf" size={14} class="mt-0.5 shrink-0 text-[#989da8]" />
        <div class="text-[11.5px] leading-relaxed text-[#9a9fa8]">
          <span class="font-medium text-[#d8dce3]">{t("Kurulumsuz tek tık giriş:")}</span> {t("Ekstra Client ID veya geliştirici ayarı gerekmez; tarayıcıdan onaylayıp hemen dinlemeye başlayabilirsin.")}
        </div>
      </div>
    </div>

    {#if spotifyStore.errorMessage}
      <div class="mt-4 w-full rounded-xl bg-red-500/10 px-3.5 py-2.5 text-left text-xs text-red-300 ring-1 ring-red-400/20">
        {spotifyStore.errorMessage}
      </div>
    {/if}

    <button
      type="button"
      onclick={handleLogin}
      disabled={spotifyStore.loginBusy}
      class="mt-5 flex w-full items-center justify-center gap-2.5 rounded-xl bg-[#eceef2] px-4 py-2.5 text-[13px] font-medium text-[#111214] transition-colors hover:bg-white active:scale-[0.99] disabled:cursor-not-allowed disabled:opacity-55"
    >
      {#if spotifyStore.loginBusy}
        <span>{t("Tarayıcıda onay bekleniyor...")}</span>
      {:else}
        <span>{t("Spotify ile Giriş Yap")}</span>
      {/if}
    </button>

    <p class="mt-2.5 text-[11px] text-[#656a75]">
      {t("Oturum bilgilerin yalnızca bilgisayarının sistem anahtarlığında saklanır.")}
    </p>
  </div>
</div>
