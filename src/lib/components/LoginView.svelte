<script lang="ts">
  import { spotifyStore } from "../stores/spotify.svelte";

  let clientIdInput = $state(spotifyStore.authStatus?.clientId ?? "");
  let copied = $state(false);

  const redirectUri = $derived(
    spotifyStore.authStatus?.redirectUri ?? "http://127.0.0.1:8888/callback"
  );

  $effect(() => {
    if (!clientIdInput && spotifyStore.authStatus?.clientId) {
      clientIdInput = spotifyStore.authStatus.clientId;
    }
  });

  async function copyRedirectUri() {
    try {
      await navigator.clipboard.writeText(redirectUri);
      copied = true;
      setTimeout(() => (copied = false), 1800);
    } catch {
      copied = false;
    }
  }

  async function handleLogin(e: SubmitEvent) {
    e.preventDefault();
    await spotifyStore.login(clientIdInput.trim() || undefined);
  }
</script>

<div class="mx-auto flex w-full max-w-xl flex-col gap-5 py-6">
  <div>
    <p class="text-xs font-medium uppercase tracking-widest text-emerald-400">
      Spotify OAuth 2.0 (PKCE) • Şifresiz Güvenli Giriş
    </p>
    <h1 class="mt-1.5 text-2xl font-semibold text-white">Spox'u Spotify Hesabına Bağla</h1>
    <p class="mt-1.5 text-xs leading-relaxed text-zinc-400">
      Token'lar yalnızca işletim sisteminin şifreli anahtarlığında (Windows Credential Manager) saklanır.
      Kendi Spotify Developer Client ID'n ile hız limitine takılmadan özgürce kullanabilirsin.
    </p>
  </div>

  <div class="rounded-xl border border-white/10 bg-white/[0.03] p-4 text-xs text-zinc-300">
    <div class="mb-2 font-medium text-white">1 Dakikalık Kurulum:</div>
    <ol class="list-decimal space-y-1.5 pl-4 text-zinc-400">
      <li>
        <span class="text-zinc-200">developer.spotify.com/dashboard</span> adresinde yeni bir uygulama oluştur.
      </li>
      <li>
        <span class="text-zinc-200">Redirect URI</span> alanına aşağıdaki adresi birebir ekle:
      </li>
    </ol>

    <div class="mt-2.5 flex items-center gap-2 rounded-lg border border-white/10 bg-black/40 px-3 py-2">
      <code class="flex-1 truncate text-emerald-300">{redirectUri}</code>
      <button
        type="button"
        onclick={copyRedirectUri}
        class="rounded-md bg-white/10 px-2.5 py-1 text-[11px] font-medium text-white hover:bg-white/15"
      >
        {copied ? "Kopyalandı ✓" : "Kopyala"}
      </button>
    </div>
  </div>

  <form onsubmit={handleLogin} class="flex flex-col gap-3 rounded-xl border border-white/10 bg-white/[0.03] p-4">
    <label class="flex flex-col gap-1.5">
      <span class="text-xs font-medium text-zinc-200">Spotify Client ID</span>
      <input
        type="text"
        bind:value={clientIdInput}
        placeholder="Örn: 4c7f9b2a1e8d4f3a..."
        class="rounded-lg border border-white/12 bg-[#0b0c10] px-3 py-2 text-sm text-white placeholder-zinc-600 outline-none focus:border-emerald-400/70"
      />
    </label>

    {#if spotifyStore.errorMessage}
      <div class="rounded-lg border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-300">
        {spotifyStore.errorMessage}
      </div>
    {/if}

    <button
      type="submit"
      disabled={spotifyStore.loginBusy || !clientIdInput.trim()}
      class="mt-1 flex items-center justify-center gap-2 rounded-lg bg-emerald-400 px-4 py-2.5 text-sm font-semibold text-black transition-colors hover:bg-emerald-300 disabled:cursor-not-allowed disabled:opacity-50"
    >
      {#if spotifyStore.loginBusy}
        Tarayıcıda Spotify onayı bekleniyor...
      {:else}
        Spotify ile Giriş Yap
      {/if}
    </button>
  </form>
</div>
