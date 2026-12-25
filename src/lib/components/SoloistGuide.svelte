<script lang="ts">
  import { onMount } from "svelte";
  import {
    downloadSoloist,
    installSoloist,
    listenSoloist,
    openExternalUrl,
    saveSoloistKey,
    startSoloist,
    stopSoloist,
  } from "../ipc/commands";
  import { IS_MAC } from "../platform";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    /** Installs a newer version over the one that is there. */
    update?: boolean;
    onReady: () => void | Promise<void>;
  }

  let { update = false, onReady }: Props = $props();

  const DOWNLOAD_URL = "https://developer.spotify.com/documentation/soloist/reference/downloads-and-updates";
  const TERMS_URL = "https://www.spotify.com/legal/end-user-agreement/";
  const KEY_URL = "https://developer.spotify.com/dashboard/soloist";

  const status = $derived(spotifyStore.soloist);
  const daysBefore = spotifyStore.soloist?.expiresInDays ?? 0;
  const newer = $derived((status?.expiresInDays ?? 0) > daysBefore);
  const step = $derived(!status?.installed || (update && !newer) ? 1 : !status.keySaved ? 2 : 3);

  const hasKeyStep = $derived(!update || !status?.keySaved);

  let key = $state("");
  let busy = $state(false);
  let percent = $state<number | null>(null);
  let manual = $state(false);
  let waiting = $state(false);
  // Not reactive: while the guide closes, Svelte still hands out the previous value of a state.
  let startedHere = false;
  let error = $state<string | null>(null);

  async function attempt(action: () => Promise<void>) {
    if (busy) return;
    busy = true;
    error = null;
    try {
      await action();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
    if (step === 3 && !error && !waiting) await waitForSignIn();
  }

  const download = () =>
    attempt(async () => {
      percent = 0;
      try {
        spotifyStore.soloist = await downloadSoloist();
      } finally {
        percent = null;
      }
      if (update && newer) spotifyStore.onSoloistUpdated();
      if (step === 1) error = "Spotify'da daha yeni bir sürüm yok.";
    });

  const install = (asked: boolean) =>
    attempt(async () => {
      spotifyStore.soloist = await installSoloist();
      if (update && newer) spotifyStore.onSoloistUpdated();
      if (asked && step === 1) {
        error = update
          ? "İndirilenler klasöründe daha yeni bir sürüm yok."
          : "İndirilenler klasöründe Soloist bulunamadı. İndirme bitti mi?";
      }
    });

  const saveKey = () =>
    attempt(async () => {
      spotifyStore.soloist = await saveSoloistKey(key);
      key = "";
    });

  async function waitForSignIn() {
    waiting = true;
    startedHere = true;
    error = null;
    try {
      const started = await startSoloist(spotifyStore.muted ? 0 : spotifyStore.lastVolume);
      if (started.loggedIn) signedIn();
    } catch (e) {
      waiting = false;
      error = String(e);
    }
  }

  function signedIn() {
    if (!waiting) return;
    waiting = false;
    startedHere = false;
    void onReady();
  }

  onMount(() => {
    let closed = false;
    let unlisten = () => {};
    void listenSoloist((message) => {
      if (message.type === "download") percent = message.percent ?? null;
      if (!waiting) return;
      if (message.type === "auth_state" && message.logged_in) signedIn();
      if (message.type === "stopped") {
        waiting = false;
        error = message.error ?? null;
      }
    }).then((stop) => {
      if (closed) return stop();
      unlisten = stop;
      if (step === 3) void waitForSignIn();
    });

    // The user downloads the archive in the browser and comes back: nothing left to do here.
    const onFocus = () => {
      if (step === 1 && manual) void install(false);
    };
    window.addEventListener("focus", onFocus);
    return () => {
      closed = true;
      unlisten();
      window.removeEventListener("focus", onFocus);
      if (startedHere && spotifyStore.audioEngineMode !== "soloist") void stopSoloist();
    };
  });
</script>

{#snippet heading(number: number, title: string, shown = number)}
  <div class="flex items-center gap-2.5">
    <span
      class="flex h-5 w-5 shrink-0 items-center justify-center rounded-full text-[11px] font-semibold {step > number
        ? 'bg-[#38d9e8]/18 text-[#5eead4]'
        : step === number
          ? 'bg-[#38d9e8] text-[#111214]'
          : 'bg-white/[0.07] text-[#8b909c]'}"
    >
      {#if step > number}<Icon name="check" size={11} />{:else}{shown}{/if}
    </span>
    <span class="text-[12.5px] font-medium {step >= number ? 'text-[#eceef2]' : 'text-[#8b909c]'}">{title}</span>
  </div>
{/snippet}

{#snippet problem(number: number)}
  <div role="status">
    {#if error && step === number}<span class="text-amber-300/90">{error}</span>{/if}
  </div>
{/snippet}

<div class="space-y-4 rounded-xl bg-[#111214] p-4 text-left text-[11.5px] leading-relaxed text-[#989da8] ring-1 ring-white/[0.06]">
  <p>
    {update
      ? "Spotify her Soloist sürümünü 90 gün çalıştırır. Yenisini kurunca anahtarın ve hesabın korunur."
      : "Soloist, Spotify'ın kendi oynatıcısıdır. Spox onu doğrudan Spotify'dan indirip kurar, sana iki kısa adım kalır."}
  </p>

  <section class="space-y-2.5">
    {@render heading(1, update ? "Yeni sürümü indir" : "Soloist'i indir")}
    {#if step === 1}
      <div class="space-y-2.5 pl-[30px]">
        <div class="flex flex-wrap items-center gap-3">
          <button
            type="button"
            disabled={busy}
            onclick={() => void download()}
            class="inline-flex items-center gap-1.5 rounded-lg bg-[#38d9e8] px-3 py-1.5 text-[11.5px] font-semibold text-[#111214] transition-colors hover:bg-[#5eead4] disabled:opacity-60"
          >
            <Icon name="download" size={12} />
            {percent === null ? (busy ? "Kuruluyor..." : "İndir ve kur") : percent < 100 ? `İndiriliyor %${percent}` : "Kuruluyor..."}
          </button>
          {#if !manual}
            <button
              type="button"
              onclick={() => (manual = true)}
              class="text-[11.5px] text-[#8b909c] underline-offset-2 hover:text-[#d5d8e0] hover:underline"
            >
              Kendim indireyim
            </button>
          {/if}
        </div>
        <p>
          Yaklaşık 11 MB. Soloist'i kullanınca Spotify'ın
          <button
            type="button"
            onclick={() => void openExternalUrl(TERMS_URL).catch(() => {})}
            class="text-[#d5d8e0] underline underline-offset-2 hover:text-[#5eead4]">kullanım koşullarını</button
          >
          kabul etmiş olursun.
        </p>
        {#if manual}
          <p>
            Açılan sayfada <strong class="font-medium text-[#d5d8e0]">{IS_MAC ? "Apple Silicon Mac" : "Windows"}</strong>
            için olan {IS_MAC ? "tar.gz" : "zip"} dosyasını indir. Dosyayı açma. İndirme bitince Spox'a dön, kendiliğinden
            kurulur. {IS_MAC ? "Mac, İndirilenler klasörü için izin sorarsa izin ver." : ""}
          </p>
          <div class="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onclick={() => void openExternalUrl(DOWNLOAD_URL).catch(() => {})}
              class="inline-flex items-center gap-1.5 rounded-lg bg-white/[0.07] px-3 py-1.5 text-[11.5px] font-medium text-[#d5d8e0] transition-colors hover:bg-white/[0.12]"
            >
              <Icon name="link" size={12} />
              İndirme sayfasını aç
            </button>
            <button
              type="button"
              disabled={busy}
              onclick={() => void install(true)}
              class="rounded-lg bg-white/[0.07] px-3 py-1.5 text-[11.5px] font-medium text-[#d5d8e0] transition-colors hover:bg-white/[0.12] disabled:opacity-50"
            >
              İndirdim, kur
            </button>
          </div>
        {/if}
        {@render problem(1)}
      </div>
    {/if}
  </section>

  {#if hasKeyStep}
    <section class="space-y-2.5">
      {@render heading(2, "API anahtarını oluştur ve yapıştır")}
      {#if step === 2}
        <div class="space-y-2.5 pl-[30px]">
          <p>
            Açılan sayfada anahtarını oluştur ve kopyala. Bu anahtar, DRM modunun Client ID'sinden farklıdır ve
            gizlidir, kimseyle paylaşma. Spox anahtarı saklamaz, doğrudan Soloist'e verir.
          </p>
          <button
            type="button"
            onclick={() => void openExternalUrl(KEY_URL).catch(() => {})}
            class="inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[11.5px] font-semibold transition-colors {key.trim()
              ? 'bg-white/[0.07] text-[#d5d8e0] hover:bg-white/[0.12]'
              : 'bg-[#38d9e8] text-[#111214] hover:bg-[#5eead4]'}"
          >
            <Icon name="link" size={12} />
            Anahtar sayfasını aç
          </button>
          <form
            class="flex items-center gap-2"
            onsubmit={(e) => {
              e.preventDefault();
              void saveKey();
            }}
          >
            <input
              type="password"
              bind:value={key}
              aria-label="Soloist API anahtarı"
              placeholder="Soloist API anahtarı"
              autocomplete="off"
              class="min-w-0 flex-1 rounded-lg bg-[#181a1e] px-2.5 py-1.5 font-mono text-[11.5px] text-[#eceef2] ring-1 ring-white/[0.08] placeholder:text-[#5c616d] focus:ring-[#38d9e8]/50 focus:outline-none"
            />
            <button
              type="submit"
              disabled={busy || !key.trim()}
              class="shrink-0 rounded-lg bg-[#38d9e8] px-3 py-1.5 text-[11.5px] font-semibold text-[#111214] transition-colors hover:bg-[#5eead4] disabled:opacity-40"
            >
              {busy ? "Kaydediliyor..." : "Kaydet"}
            </button>
          </form>
          {@render problem(2)}
        </div>
      {/if}
    </section>
  {/if}

  <section class="space-y-2.5">
    {@render heading(3, "Spotify hesabına bağla", hasKeyStep ? 3 : 2)}
    {#if step === 3}
      <div class="space-y-2.5 pl-[30px]">
        <p>
          Telefonunda veya bilgisayarında <strong class="font-medium text-[#d5d8e0]">resmi Spotify uygulamasını</strong>
          aç. Bir şarkı çal, cihaz simgesine bas ve listeden
          <strong class="font-medium text-[#d5d8e0]">Spox Soloist</strong>'i seç. Bunu yalnızca bir kez yaparsın.
        </p>
        <p>
          Listede yoksa iki cihazın da aynı ağda olduğuna bak. {IS_MAC ? "Mac yerel ağ" : "Windows ağ"} izni sorarsa izin ver.
        </p>
        {#if waiting}
          <div role="status" class="text-[#5eead4]">Seçmeni bekliyor...</div>
        {:else}
          <button
            type="button"
            onclick={() => void waitForSignIn()}
            class="rounded-lg bg-[#38d9e8] px-3 py-1.5 text-[11.5px] font-semibold text-[#111214] transition-colors hover:bg-[#5eead4]"
          >
            Yeniden dene
          </button>
          {@render problem(3)}
        {/if}
      </div>
    {/if}
  </section>
</div>
