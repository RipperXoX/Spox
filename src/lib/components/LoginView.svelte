<script lang="ts">
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

  let showAdvanced = $state(false);
  let customClientId = $state(spotifyStore.authStatus?.customClientId ?? "");
  let copied = $state(false);

  const redirectUri = $derived(
    spotifyStore.authStatus?.redirectUri ?? "http://127.0.0.1:8898/login"
  );

  $effect(() => {
    if (!customClientId && spotifyStore.authStatus?.customClientId) {
      customClientId = spotifyStore.authStatus.customClientId;
    }
  });

  async function copyRedirectUri() {
    try {
      await navigator.clipboard.writeText(redirectUri);
      copied = true;
      setTimeout(() => (copied = false), 1600);
    } catch {
      copied = false;
    }
  }

  async function handleOneClickLogin() {
    await spotifyStore.login(showAdvanced ? customClientId.trim() || undefined : undefined);
  }
</script>

<div class="mx-auto flex h-full w-full max-w-sm flex-col items-center justify-center px-4 text-center">
  <div class="mb-5 flex h-12 w-12 items-center justify-center rounded-2xl bg-[#22242a] text-[#eceef2] ring-1 ring-white/[0.06]">
    <Icon name="music" size={22} />
  </div>

  <h1 class="text-xl font-medium tracking-tight text-[#eceef2]">Spox'a Hoş Geldin</h1>
  <p class="mt-2 text-[13px] leading-relaxed text-[#8f949f]">
    Düşük güç tüketen, sade ve hızlı Spotify masaüstü deneyimi. Hesabını bağlayıp hemen dinlemeye başla.
  </p>

  {#if spotifyStore.errorMessage}
    <div class="mt-5 w-full rounded-xl bg-red-500/10 px-3.5 py-2.5 text-left text-xs text-red-300 ring-1 ring-red-400/20">
      {spotifyStore.errorMessage}
    </div>
  {/if}

  <button
    type="button"
    onclick={handleOneClickLogin}
    disabled={spotifyStore.loginBusy}
    class="mt-6 flex w-full items-center justify-center gap-2.5 rounded-xl bg-[#eceef2] px-4 py-2.5 text-[13px] font-medium text-[#111214] transition-colors hover:bg-white active:scale-[0.99] disabled:cursor-not-allowed disabled:opacity-55"
  >
    {#if spotifyStore.loginBusy}
      <span>Tarayıcıda onay bekleniyor...</span>
    {:else}
      <span>Spotify ile Giriş Yap</span>
    {/if}
  </button>

  <p class="mt-3 text-[11px] text-[#656a75]">
    Tek tıkla tarayıcıdan bağlanır; oturum bilgilerin yalnızca cihazının anahtarlığında saklanır.
  </p>

  <div class="mt-8 w-full">
    <button
      type="button"
      onclick={() => (showAdvanced = !showAdvanced)}
      class="inline-flex items-center gap-1 text-[11px] text-[#6d727e] transition-colors hover:text-[#a8adb8]"
    >
      <span>Gelişmiş: Özel Client ID kullan</span>
      <Icon
        name="chevron-down"
        size={13}
        class="transition-transform duration-150 {showAdvanced ? 'rotate-180' : ''}"
      />
    </button>

    {#if showAdvanced}
      <div class="mt-3 space-y-3 rounded-xl bg-[#151619] p-3.5 text-left ring-1 ring-white/[0.06]">
        <label class="block space-y-1.5">
          <span class="text-[11px] text-[#989da8]">Özel Spotify Client ID (isteğe bağlı)</span>
          <input
            type="text"
            bind:value={customClientId}
            placeholder="Boş bırakırsan yerleşik giriş kullanılır"
            class="w-full rounded-lg bg-[#111214] px-3 py-2 text-xs text-[#eceef2] placeholder-[#555a64] ring-1 ring-white/[0.07] outline-none focus:ring-white/20"
          />
        </label>

        <div class="space-y-1">
          <span class="text-[11px] text-[#7a7f8a]">Redirect URI</span>
          <div class="flex items-center gap-2 rounded-lg bg-[#111214] px-2.5 py-1.5 ring-1 ring-white/[0.06]">
            <code class="flex-1 truncate text-[11px] text-[#a5aab5]">{redirectUri}</code>
            <button
              type="button"
              onclick={copyRedirectUri}
              class="inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] text-[#b4b8c2] hover:bg-white/[0.06] hover:text-white"
            >
              <Icon name={copied ? "check" : "copy"} size={12} />
              <span>{copied ? "Kopyalandı" : "Kopyala"}</span>
            </button>
          </div>
        </div>
      </div>
    {/if}
  </div>
</div>
