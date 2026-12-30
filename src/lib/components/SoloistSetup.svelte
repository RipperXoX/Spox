<script lang="ts">
  import { errorMessage } from "../errorMessage";
  import { fromEngine, t } from "../i18n";
  import { onMount, untrack } from "svelte";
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
  import { appState } from "../stores/app.svelte";
  import { look } from "../stores/look.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Dawn from "./Dawn.svelte";
  import Icon from "./Icon.svelte";

  const PRIMARY =
    "inline-flex items-center justify-center gap-2 rounded-xl bg-accent px-5 py-2.5 text-[13px] font-semibold text-inverse transition-colors hover:bg-accent-soft disabled:opacity-50";
  const SECONDARY =
    "inline-flex items-center justify-center gap-2 rounded-xl bg-white/[0.07] px-5 py-2.5 text-[13px] font-medium text-soft transition-colors hover:bg-white/[0.12] disabled:opacity-50";

  interface Props {
    /** Installs a newer version over the one that is there. */
    update?: boolean;
    onClose: () => void;
  }

  let { update = false, onClose }: Props = $props();

  const DOWNLOAD_URL = "https://developer.spotify.com/documentation/soloist/reference/downloads-and-updates";
  const TERMS_URL = "https://www.spotify.com/legal/end-user-agreement/";
  const KEY_URL = "https://developer.spotify.com/dashboard/soloist";

  const status = $derived(spotifyStore.soloist);
  const daysBefore = spotifyStore.soloist?.expiresInDays ?? 0;
  const newer = $derived((status?.expiresInDays ?? 0) > daysBefore);
  const step = $derived(!status?.installed || (update && !newer) ? 1 : !status.keySaved ? 2 : 3);

  // Fixed at the start: saving the key must not take its step off the page.
  const hasKeyStep = untrack(() => !update || !spotifyStore.soloist?.keySaved);
  const steps = $derived([
    { number: 1, title: update ? t("Yeni sürümü indir") : t("Soloist'i indir"), hint: t("Tek tık, yaklaşık 11 MB") },
    ...(hasKeyStep ? [{ number: 2, title: t("API anahtarını yapıştır"), hint: t("Spotify'ın sayfasından alınır") }] : []),
    { number: 3, title: t("Spotify hesabına bağla"), hint: t("Resmi uygulamadan bir kez seçilir") },
  ]);
  const place = $derived(steps.findIndex((s) => s.number === step) + 1);

  let done = $state(false);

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
      error = errorMessage(e);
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
      if (step === 1) error = t("Spotify'da daha yeni bir sürüm yok.");
    });

  const install = (asked: boolean) =>
    attempt(async () => {
      spotifyStore.soloist = await installSoloist();
      if (update && newer) spotifyStore.onSoloistUpdated();
      if (asked && step === 1) {
        error = update
          ? t("İndirilenler klasöründe daha yeni bir sürüm yok.")
          : t("İndirilenler klasöründe Soloist bulunamadı. İndirme bitti mi?");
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
      error = errorMessage(e);
    }
  }

  function signedIn() {
    if (!waiting) return;
    waiting = false;
    startedHere = false;
    void useSoloist();
  }

  async function useSoloist() {
    await spotifyStore.setAudioEngineMode("soloist");
    if (!spotifyStore.officialReady) {
      error = spotifyStore.officialError ?? t("Soloist bağlanamadı. Yeniden dene.");
      return;
    }
    spotifyStore.errorMessage = null;
    done = true;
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
        error = message.error ? fromEngine(message.error) : null;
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
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      closed = true;
      unlisten();
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("keydown", onKey);
      if (startedHere && spotifyStore.audioEngineMode !== "soloist") void stopSoloist();
    };
  });
</script>

{#snippet problem()}
  <div role="status">
    {#if error}
      <p class="rounded-xl bg-amber-500/10 px-4 py-3 text-[12.5px] text-amber-200 ring-1 ring-amber-400/20">{error}</p>
    {/if}
  </div>
{/snippet}

{#snippet todo(number: number, text: string)}
  <li class="flex items-center gap-3">
    <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-white/[0.07] text-[11.5px] font-semibold text-soft">
      {number}
    </span>
    <span>{text}</span>
  </li>
{/snippet}

<!-- Below the title bar, so that the window can still be moved and closed. -->
<div
  class="spox-view-enter fixed inset-x-0 top-12 bottom-0 {appState.welcomeOpen ? 'z-[92]' : 'z-40'} bg-page"
  role="dialog"
  aria-modal="true"
  aria-labelledby="soloist-setup-title"
>
  {#if appState.welcomeOpen}<Dawn rise={3} still={look.still} />{/if}
  <div class="relative h-full overflow-y-auto">
    <div class="mx-auto flex min-h-full w-full max-w-5xl flex-col px-8 py-8">
      <div class="flex items-start justify-between gap-6">
        <div>
          <h1 id="soloist-setup-title" class="text-2xl font-bold tracking-tight text-ink">
            {update ? t("Soloist'i yenile") : t("Soloist kurulumu")}
          </h1>
          <p class="mt-1.5 max-w-2xl text-[13px] leading-relaxed text-mid">
            {update
              ? t("Spotify her Soloist sürümünü 90 gün çalıştırır. Yenisini kurunca anahtarın ve hesabın korunur.")
              : t("Soloist, Spotify'ın kendi oynatıcısıdır. Spotify, Spox'un motoruna izin vermediğinde şarkıları o çalar. Spotify Premium gerekir.")}
          </p>
        </div>
        <button type="button" onclick={onClose} class="{SECONDARY} shrink-0">
          <Icon name="close" size={13} />
          {t("Kapat")}
        </button>
      </div>

      <div class="mt-8 grid flex-1 items-start gap-6 md:grid-cols-[260px_minmax(0,1fr)]">
        <ol class="flex flex-col gap-1.5">
          {#each steps as item, i (item.number)}
            {@const past = done || step > item.number}
            {@const current = !done && step === item.number}
            <li
              aria-current={current ? "step" : undefined}
              class="flex items-center gap-3 rounded-2xl px-3.5 py-3 {current ? 'bg-white/[0.07]' : ''}"
            >
              <span
                class="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-[13px] font-semibold {past
                  ? 'bg-accent/18 text-accent-soft'
                  : current
                    ? 'bg-accent text-inverse'
                    : 'bg-white/[0.07] text-mid'}"
              >
                {#if past}<Icon name="check" size={14} />{:else}{i + 1}{/if}
              </span>
              <span class="min-w-0">
                <span class="block text-[13px] font-medium {past || current ? 'text-ink' : 'text-mid'}">
                  {item.title}
                </span>
                <span class="block text-[11.5px] text-muted">{past ? t("Tamam") : item.hint}</span>
              </span>
            </li>
          {/each}
        </ol>

        <div class="rounded-3xl bg-panel p-8 ring-1 ring-white/[0.06]">
          {#key done ? 0 : step}
            <div class="spox-view-enter space-y-6 text-[13.5px] leading-relaxed text-dim">
              {#if done}
                <div class="flex flex-col items-center py-8 text-center">
                  <span class="flex h-16 w-16 items-center justify-center rounded-full bg-accent/18 text-accent-soft">
                    <Icon name="check" size={30} />
                  </span>
                  <h2 class="mt-5 text-xl font-semibold text-ink">{t("Soloist hazır")}</h2>
                  <p class="mt-1.5">{t("Şarkılar artık onunla çalıyor. Spox açılınca o da kendiliğinden başlar.")}</p>
                  <button type="button" onclick={onClose} class="{PRIMARY} mt-6">{t("Dinlemeye başla")}</button>
                </div>
              {:else}
                <div>
                  <div class="text-[12px] font-medium text-accent-soft">{t("Adım {0} / {1}", place, steps.length)}</div>
                  <h2 class="mt-1 text-xl font-semibold text-ink">{steps[place - 1]?.title}</h2>
                </div>

                {#if step === 1}
                  <p>{t("Düğmeye bas, Spox Soloist'i doğrudan Spotify'dan indirip kurar. Senden bir şey istemez.")}</p>
                  <div class="flex flex-wrap items-center gap-3">
                    <button type="button" disabled={busy} onclick={() => void download()} class={PRIMARY}>
                      <Icon name="download" size={15} />
                      {percent !== null && percent < 100 ? t("İndiriliyor %{0}", percent) : busy ? t("Kuruluyor...") : t("İndir ve kur")}
                    </button>
                    {#if !manual}
                      <button type="button" onclick={() => (manual = true)} class={SECONDARY}>{t("Kendim indireyim")}</button>
                    {/if}
                  </div>
                  {#if busy}
                    <div class="h-2 overflow-hidden rounded-full bg-white/[0.08]">
                      <div
                        class="h-full rounded-full bg-accent transition-all duration-300 ease-out"
                        style="width: {percent ?? 100}%;"
                      ></div>
                    </div>
                  {/if}
                  {#if manual}
                    <div class="space-y-4 rounded-2xl bg-page p-5">
                      <ol class="space-y-3">
                        {@render todo(1, t("İndirme sayfasını aç"))}
                        {@render todo(2, t("{0} için olan {1} dosyasını indir, dosyayı açma", IS_MAC ? "Apple Silicon Mac" : "Windows", IS_MAC ? "tar.gz" : "zip"))}
                        {@render todo(3, t("Spox'a dön, kendiliğinden kurulur"))}
                      </ol>
                      {#if IS_MAC}<p>{t("Mac, İndirilenler klasörü için izin sorarsa izin ver.")}</p>{/if}
                      <div class="flex flex-wrap gap-3">
                        <button
                          type="button"
                          onclick={() => void openExternalUrl(DOWNLOAD_URL).catch(() => {})}
                          class={SECONDARY}
                        >
                          <Icon name="link" size={14} />
                          {t("İndirme sayfasını aç")}
                        </button>
                        <button type="button" disabled={busy} onclick={() => void install(true)} class={SECONDARY}>
                          {t("İndirdim, kur")}
                        </button>
                      </div>
                    </div>
                  {/if}
                  {@render problem()}
                  <p class="text-[12px] text-muted">
                    {t("Soloist'i kullanınca Spotify'ın")}
                    <button
                      type="button"
                      onclick={() => void openExternalUrl(TERMS_URL).catch(() => {})}
                      class="text-soft underline underline-offset-2 hover:text-accent-soft">{t("kullanım koşullarını")}</button
                    >
                    {t("kabul etmiş olursun.")}
                  </p>
                {:else if step === 2}
                  <ol class="space-y-3">
                    {@render todo(1, t("Anahtar sayfasını aç ve Spotify hesabınla giriş yap"))}
                    {@render todo(2, t("Sayfada yeni bir anahtar oluştur ve kopyala"))}
                    {@render todo(3, t("Spox'a dön, aşağıya yapıştır ve kaydet"))}
                  </ol>
                  <button
                    type="button"
                    onclick={() => void openExternalUrl(KEY_URL).catch(() => {})}
                    class={key.trim() ? SECONDARY : PRIMARY}
                  >
                    <Icon name="link" size={15} />
                    {t("Anahtar sayfasını aç")}
                  </button>
                  <form
                    class="flex items-center gap-3"
                    onsubmit={(e) => {
                      e.preventDefault();
                      void saveKey();
                    }}
                  >
                    <input
                      type="password"
                      bind:value={key}
                      aria-label={t("Soloist API anahtarı")}
                      placeholder={t("Anahtarı buraya yapıştır")}
                      autocomplete="off"
                      class="min-w-0 flex-1 rounded-xl bg-page px-4 py-2.5 font-mono text-[13px] text-ink ring-1 ring-white/[0.08] placeholder:text-faint focus:ring-accent/50 focus:outline-none"
                    />
                    <button type="submit" disabled={busy || !key.trim()} class="{PRIMARY} shrink-0">
                      {busy ? t("Kaydediliyor...") : t("Kaydet")}
                    </button>
                  </form>
                  {@render problem()}
                  <p class="text-[12px] text-muted">
                    {t("Anahtar gizlidir, kimseyle paylaşma. Spox onu saklamaz, doğrudan Soloist'e verir. Uyumlu motorun Client ID'si burada işe yaramaz.")}
                  </p>
                {:else}
                  <div class="grid items-center gap-8 lg:grid-cols-[minmax(0,1fr)_240px]">
                    <ol class="space-y-3">
                      {@render todo(1, t("Telefonunda veya bilgisayarında resmi Spotify uygulamasını aç"))}
                      {@render todo(2, t("Bir şarkı çal ve cihaz simgesine bas"))}
                      {@render todo(3, t("Listeden Spox Soloist'i seç"))}
                    </ol>
                    <!-- What the list in Spotify's app looks like. -->
                    <div class="rounded-2xl bg-page p-3 text-[12.5px]" aria-hidden="true">
                      <div class="px-2.5 pb-2 text-[11.5px] text-muted">{t("Spotify'da cihaz seç")}</div>
                      <div class="flex items-center gap-2.5 rounded-xl px-2.5 py-2.5 text-mid">
                        <Icon name="device" size={16} />
                        {t("Bu telefon")}
                      </div>
                      <div
                        class="flex items-center gap-2.5 rounded-xl bg-accent/18 px-2.5 py-2.5 font-medium text-accent-soft ring-1 ring-accent/30"
                      >
                        <Icon name="volume" size={16} />
                        Spox Soloist
                      </div>
                    </div>
                  </div>
                  {#if waiting}
                    <div role="status" class="flex items-center gap-3 rounded-2xl bg-white/[0.05] px-4 py-3.5 text-accent-soft">
                      <Icon name="refresh" size={15} class="animate-spin" />
                      {t("Seçmeni bekliyor, seçince burası kendiliğinden ilerler.")}
                    </div>
                  {:else}
                    {@render problem()}
                    <button type="button" onclick={() => void waitForSignIn()} class={PRIMARY}>{t("Yeniden dene")}</button>
                  {/if}
                  <p class="text-[12px] text-muted">
                    {t("Listede yoksa iki cihazın da aynı ağda olduğuna bak. {0} izni sorarsa izin ver. Bunu yalnızca bir kez yaparsın.", IS_MAC ? t("Mac yerel ağ") : t("Windows ağ"))}
                  </p>
                {/if}
              {/if}
            </div>
          {/key}
        </div>
      </div>
    </div>
  </div>
</div>
