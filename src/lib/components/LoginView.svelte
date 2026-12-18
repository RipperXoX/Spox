<script lang="ts">
  import { untrack } from "svelte";
  import { saveSpotifyClientId } from "../ipc/commands";
  import { spotifyStore } from "../stores/spotify.svelte";
  import ClientIdGuide from "./ClientIdGuide.svelte";
  import Icon from "./Icon.svelte";

  let showGuide = $state(false);
  let customClientId = $state(spotifyStore.authStatus?.customClientId ?? "");

  const redirectUri = $derived(
    spotifyStore.authStatus?.redirectUri ?? "http://127.0.0.1:8898/login"
  );

  const validCustomId = $derived(/^[a-f0-9]{32}$/i.test(customClientId.trim()));

  $effect(() => {
    const saved = spotifyStore.authStatus?.customClientId;
    untrack(() => {
      if (!customClientId && saved) {
        customClientId = saved;
      }
    });
  });

  async function handleLogin(useCustom: boolean) {
    if (!useCustom && spotifyStore.authStatus?.customClientId) {
      // Explicitly clear any previously persisted custom Client ID so Quick Login uses the built-in ID.
      await saveSpotifyClientId("").catch(() => {});
      await spotifyStore.refreshAuthStatus();
    }
    const idToUse = useCustom && validCustomId ? customClientId.trim() : undefined;
    await spotifyStore.login(idToUse);
  }
</script>

<div class="min-h-0 flex-1 overflow-y-auto">
  <div class="mx-auto flex min-h-full w-full max-w-md flex-col items-center justify-center px-4 py-6 text-center">
    <div class="mb-4 flex h-12 w-12 items-center justify-center rounded-2xl bg-[#22242a] text-[#eceef2] ring-1 ring-white/[0.06]">
      <Icon name="music" size={22} />
    </div>

    <h1 class="text-xl font-medium tracking-tight text-[#eceef2]">Spox'a Hoş Geldin</h1>
    <p class="mt-1.5 text-[13px] leading-relaxed text-[#8f949f]">
      Düşük güç tüketen, sade ve hızlı Spotify masaüstü deneyimi.
    </p>

    <!-- Clear, calm requirements & rate-limit info -->
    <div class="mt-5 w-full divide-y divide-white/[0.06] rounded-xl bg-[#151619] text-left ring-1 ring-white/[0.06]">
      <div class="flex items-start gap-2.5 px-3.5 py-2.5">
        <Icon name="device" size={14} class="mt-0.5 shrink-0 text-[#989da8]" />
        <div class="text-[11.5px] leading-relaxed text-[#9a9fa8]">
          <span class="font-medium text-[#d8dce3]">Spotify Premium gerekir:</span> Resmi Spotify kapalıyken Spox içinden doğrudan müzik çalabilmek için Spotify Premium hesabı gereklidir.
        </div>
      </div>
      <div class="flex items-start gap-2.5 px-3.5 py-2.5">
        <Icon name="leaf" size={14} class="mt-0.5 shrink-0 text-[#989da8]" />
        <div class="text-[11.5px] leading-relaxed text-[#9a9fa8]">
          <span class="font-medium text-[#d8dce3]">Hız limiti (429) ipucu:</span> Tek tıkla hemen giriş yapabilirsin; çalma listesi düzenleme ve beğenmede hız limitine hiç takılmamak için 30 saniyede kendi ücretsiz Client ID'ni eklemen önerilir.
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
      onclick={() => handleLogin(validCustomId)}
      disabled={spotifyStore.loginBusy}
      class="mt-5 flex w-full items-center justify-center gap-2.5 rounded-xl bg-[#eceef2] px-4 py-2.5 text-[13px] font-medium text-[#111214] transition-colors hover:bg-white active:scale-[0.99] disabled:cursor-not-allowed disabled:opacity-55"
    >
      {#if spotifyStore.loginBusy}
        <span>Tarayıcıda onay bekleniyor...</span>
      {:else if validCustomId}
        <span>Kişisel Client ID ile Giriş Yap</span>
      {:else}
        <span>Spotify ile Hızlı Giriş Yap</span>
      {/if}
    </button>

    <p class="mt-2.5 text-[11px] text-[#656a75]">
      Oturum bilgilerin yalnızca bilgisayarının sistem anahtarlığında saklanır.
    </p>

    <div class="mt-5 w-full">
      <button
        type="button"
        onclick={() => (showGuide = !showGuide)}
        class="inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 text-[11.5px] text-[#989da8] transition-colors hover:bg-white/[0.04] hover:text-[#eceef2]"
      >
        <span>30 Saniyede Sıfır Hız Limiti: Kişisel Client ID Ekle</span>
        <Icon
          name="chevron-down"
          size={13}
          class="transition-transform duration-150 {showGuide ? 'rotate-180' : ''}"
        />
      </button>

      {#if showGuide}
        <div class="mt-2.5">
          <ClientIdGuide
            value={customClientId}
            {redirectUri}
            onChange={(v) => (customClientId = v)}
            actionLabel={spotifyStore.loginBusy ? "Bağlanıyor..." : "Kaydet ve Giriş Yap"}
            actionBusy={spotifyStore.loginBusy || !validCustomId}
            onAction={() => handleLogin(true)}
          />
        </div>
      {/if}
    </div>
  </div>
</div>
