<script lang="ts">
  import { untrack } from "svelte";
  import { cubicOut, quintInOut } from "svelte/easing";
  import { fade, fly } from "svelte/transition";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { language, onward, setLanguage, systemLanguage, t } from "../i18n";
  import { HELLO, LANGUAGES, type Language } from "../i18n/languages";
  import { isTauriRuntime } from "../ipc/commands";
  import { IS_MAC } from "../platform";
  import { appState, SHOWN_THEMES } from "../stores/app.svelte";
  import { look, PRESETS } from "../stores/look.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";
  import LookSketch from "./LookSketch.svelte";
  import SignIn from "./SignIn.svelte";
  import Dawn from "./Dawn.svelte";

  const KEY = "spox:welcome";

  // Read before anything writes settings: only someone who starts Spox for the first time has none.
  const isNew =
    localStorage.getItem("spox:ui-settings:v1") === null && localStorage.getItem("spox:last-version") === null;
  if (isNew && localStorage.getItem(KEY) === null) localStorage.setItem(KEY, "waiting");
  // Another language loads the page again, and the welcome goes on after that.
  if (localStorage.getItem(KEY) === "waiting") appState.welcomeOpen = true;

  const HELLO_MS = 1900;
  const spoken = [language, ...(Object.keys(HELLO) as Language[]).filter((code) => code !== language)];

  const STEPS = ["hello", "theme", "layout", "account", "engine", "ready"] as const;

  let step = $state(0);
  let direction = $state<1 | -1>(1);
  let greeting = $state(0);
  /// The language under the pointer greets as well.
  let pointed = $state<Language | null>(null);
  /// Soloist is being set up from here.
  let settingUp = $state(false);
  let dialog = $state<HTMLElement | null>(null);

  const still = $derived(look.still);
  const page = $derived(STEPS[step]);
  const hello = $derived(pointed ?? spoken[greeting]);
  const soloistReady = $derived(spotifyStore.audioEngineMode === "soloist" && spotifyStore.officialReady);

  /** Nothing to ask here: the account is there already, or there is only one engine. */
  function isSkipped(name: (typeof STEPS)[number]): boolean {
    if (name === "account") return spotifyStore.isAuthenticated;
    return name === "engine" && !spotifyStore.soloist?.supported;
  }
  const ms = (value: number) => (still ? 0 : value);

  $effect(() => {
    if (!appState.welcomeOpen) return;
    untrack(() => {
      step = 0;
      direction = 1;
      greeting = 0;
    });
    dialog?.focus();
    void spotifyStore.refreshSoloist();
  });

  $effect(() => {
    if (!appState.welcomeOpen || page !== "hello" || still || pointed) return;
    const id = setInterval(() => (greeting = (greeting + 1) % spoken.length), HELLO_MS);
    return () => clearInterval(id);
  });

  // The browser asks for the account, and the page goes on by itself when that is done.
  $effect(() => {
    if (appState.welcomeOpen && page === "account" && spotifyStore.isAuthenticated) untrack(() => go(1));
  });

  function go(by: 1 | -1) {
    let next = step + by;
    while (STEPS[next] && isSkipped(STEPS[next])) next += by;
    direction = by;
    step = Math.max(0, Math.min(STEPS.length - 1, next));
  }

  // The guide for Soloist lies over this page. Once Soloist plays, there is nothing left to choose.
  $effect(() => {
    if (!settingUp || appState.soloistSetup) return;
    settingUp = false;
    if (soloistReady) untrack(() => go(1));
  });

  async function useSoloist() {
    if (soloistReady) return go(1);
    appState.soloistSetup = spotifyStore.soloistExpired ? "update" : "setup";
    settingUp = true;
  }

  async function useSpox() {
    if (spotifyStore.audioEngineMode !== "native") await spotifyStore.setAudioEngineMode("native");
    go(1);
  }

  function leave(tour: boolean) {
    localStorage.setItem(KEY, "seen");
    // The tour would come by itself. Someone who goes in without it has been asked.
    if (page === "ready") localStorage.setItem("spox:tour", "seen");
    appState.welcomeOpen = false;
    if (!tour) return;
    // It starts with a welcome of its own.
    appState.tourStart = 1;
    setTimeout(() => (appState.tourOpen = true), ms(700));
  }

  $effect(() => {
    if (!appState.welcomeOpen || appState.soloistSetup) return;
    const onKey = (e: KeyboardEvent) => {
      const onField = (e.target as HTMLElement | null)?.closest("select, input");
      if (e.key === "ArrowRight" && !onField && ["hello", "theme", "layout"].includes(page)) go(onward);
      else if (e.key === "ArrowLeft" && !onField && step > 0) go(onward === 1 ? -1 : 1);
      else return;
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });
</script>

{#snippet head(title: string, text: string)}
  <h1 class="text-center text-[34px] leading-tight font-semibold tracking-[-0.03em] text-ink">{title}</h1>
  <p class="mx-auto mt-2 max-w-md text-center text-[14px] leading-relaxed text-mid">{text}</p>
{/snippet}

{#if appState.welcomeOpen}
  <div
    bind:this={dialog}
    role="dialog"
    aria-modal="true"
    aria-label={t("Spox'a hoş geldin")}
    tabindex="-1"
    out:fly={{ y: -window.innerHeight, duration: ms(780), opacity: 1, easing: quintInOut }}
    class="fixed inset-0 z-[90] flex flex-col overflow-hidden bg-page text-ink outline-none"
  >
    <Dawn rise={step} {still} />

    <div data-tauri-drag-region class="relative flex h-12 shrink-0 items-center justify-end">
      {#if page !== "ready" && !appState.soloistSetup}
        <button
          type="button"
          onclick={() => leave(false)}
          class="me-2 rounded-lg px-3 py-1.5 text-[12.5px] text-mid transition-colors hover:bg-white/[0.06] hover:text-ink"
        >
          {t("Geç")}
        </button>
      {/if}
      {#if isTauriRuntime() && !IS_MAC}
        <button
          type="button"
          onclick={() => void getCurrentWindow().minimize()}
          class="flex h-full w-11 items-center justify-center text-mid transition-colors hover:bg-white/[0.06] hover:text-ink"
          aria-label={t("Simge durumuna küçült")}
        >
          <Icon name="win-min" size={13} />
        </button>
        <button
          type="button"
          onclick={() => void getCurrentWindow().close()}
          class="flex h-full w-11 items-center justify-center text-mid transition-colors hover:bg-[#c42b1c] hover:text-white"
          aria-label={t("Kapat")}
        >
          <Icon name="close" size={14} />
        </button>
      {/if}
    </div>

    <div class="no-scrollbar relative grid min-h-0 flex-1 overflow-x-hidden overflow-y-auto px-8">
      {#key page}
        <div
          in:fly={{ x: direction * onward * 70, duration: ms(560), delay: ms(120), easing: cubicOut }}
          out:fly={{ x: -direction * onward * 70, duration: ms(220) }}
          class="col-start-1 row-start-1 mx-auto flex w-full max-w-[820px] flex-col justify-center py-4"
        >
          {#if page === "hello"}
            <img src="/spox-icon.png" alt="" class="logo mx-auto h-20 w-20 rounded-[22px] shadow-[0_20px_60px_rgba(0,0,0,0.35)]" class:still />
            <h1 class="mt-7 grid h-20 place-items-center text-[58px] leading-none font-semibold tracking-[-0.04em] text-ink">
              {#key hello}
                <span
                  lang={hello}
                  class="col-start-1 row-start-1 leading-tight"
                  in:fly={{ y: 26, duration: ms(520), delay: ms(140), easing: cubicOut }}
                  out:fly={{ y: -26, duration: ms(260) }}
                >
                  {HELLO[hello]}
                </span>
              {/key}
            </h1>
            <p class="mt-2 text-center text-[15px] text-mid">{t("Müziğin burada, düzeni sana ait.")}</p>
            <div class="mx-auto mt-9 flex max-w-[560px] flex-wrap justify-center gap-1" role="group" aria-label={t("Dil")}>
              {#each Object.entries(LANGUAGES) as [code, { label }] (code)}
                {@const on = code === language}
                <button
                  type="button"
                  lang={code}
                  aria-pressed={on}
                  onpointerenter={() => (pointed = code as Language)}
                  onpointerleave={() => (pointed = null)}
                  onclick={() => setLanguage(code === systemLanguage ? "auto" : (code as Language))}
                  class="rounded-full px-3.5 py-1.5 text-[13px] transition-colors {on
                    ? 'bg-ink font-semibold text-inverse'
                    : 'text-mid hover:bg-white/[0.08] hover:text-ink'}"
                >
                  {label}
                </button>
              {/each}
            </div>
          {:else if page === "theme"}
            {@render head(t("Rengini seç"), t("Tıkladığın an her yer o renge döner."))}
            <div class="mt-9 grid grid-cols-[repeat(auto-fit,minmax(104px,1fr))] gap-3">
              {#each SHOWN_THEMES as theme, i (theme.id)}
                {@const on = appState.theme === theme.id}
                <button
                  type="button"
                  aria-pressed={on}
                  onclick={(e) => appState.setTheme(theme.id, { x: e.clientX, y: e.clientY })}
                  in:fade={{ duration: ms(300), delay: ms(160 + i * 35) }}
                  class="group text-start"
                >
                  <span
                    class="flex h-[68px] items-end gap-1.5 rounded-2xl p-2.5 ring-inset transition-transform duration-300 group-hover:-translate-y-1 group-active:scale-95 {on
                      ? 'ring-2 ring-accent'
                      : 'ring-1 ring-black/10'}"
                    style="background: linear-gradient(135deg, {theme.colors[3]}, {theme.colors[0]});"
                  >
                    <span class="h-3.5 w-3.5 rounded-full" style="background: {theme.accent};"></span>
                    <span class="mb-1 h-1.5 flex-1 rounded-full opacity-25" style="background: {'light' in theme ? '#181a20' : '#fff'};"></span>
                  </span>
                  <span dir="auto" class="mt-1.5 block truncate text-[12.5px] {on ? 'font-semibold text-ink' : 'text-mid'}">{theme.label}</span>
                </button>
              {/each}
            </div>
          {:else if page === "layout"}
            {@render head(t("Düzenini seç"), t("Sonra her parçayı tutup istediğin yere taşıyabilirsin."))}
            <div class="mt-9 flex flex-wrap justify-center gap-4">
              {#each PRESETS as preset, i (preset.id)}
                {@const on = look.isPreset(preset)}
                <button
                  type="button"
                  aria-pressed={on}
                  onclick={() => look.use(preset)}
                  in:fly={{ y: 24, duration: ms(420), delay: ms(160 + i * 60), easing: cubicOut }}
                  class="group w-[clamp(150px,30vh,232px)] text-start"
                >
                  <span
                    class="block aspect-[8/5] overflow-hidden rounded-2xl bg-panel p-1 ring-inset transition-transform duration-300 group-hover:-translate-y-1 group-active:scale-[0.98] {on
                      ? 'text-[var(--spox-accent)] ring-2 ring-accent'
                      : 'text-mid ring-1 ring-white/[0.09]'}"
                  >
                    <LookSketch name="preset-{preset.id}" />
                  </span>
                  <span dir="auto" class="mt-2 block text-center text-[13px] {on ? 'font-semibold text-ink' : 'text-mid'}">{preset.label}</span>
                </button>
              {/each}
            </div>
          {:else if page === "account"}
            <SignIn title={t("Hesabını bağla")} />
          {:else if page === "engine"}
            {@render head(t("Müziğini ne çalsın?"), t("Sonra Ayarlar > Gelişmiş'ten değiştirebilirsin."))}
            <div class="mx-auto mt-9 grid w-full max-w-[680px] gap-4 sm:grid-cols-[1.25fr_1fr]">
              <div class="flex flex-col rounded-3xl bg-white/[0.07] p-6 ring-1 ring-accent/45">
                <div class="flex items-center justify-between gap-3">
                  <h2 class="text-[19px] font-semibold tracking-tight text-ink">Soloist</h2>
                  <span class="rounded-full bg-accent/18 px-2.5 py-1 text-[11.5px] font-medium text-accent-soft">{t("Önerilen")}</span>
                </div>
                <p class="mt-2 text-[13.5px] leading-relaxed text-soft">
                  {t("Spotify'ın kendi oynatıcısı. Yeni hesaplarda da çalar, kayıpsız sesi destekler.")}
                </p>
                <p class="mt-2 mb-6 text-[12.5px] leading-relaxed text-mid">
                  {t("Bir kez kurulur: indir, kendi anahtarını yapıştır, hesabını seç.")}
                </p>
                <button
                  type="button"
                  onclick={() => void useSoloist()}
                  class="mt-auto w-full rounded-2xl bg-ink py-3 text-[13.5px] font-semibold text-inverse transition-opacity hover:opacity-90"
                >
                  {soloistReady ? t("Soloist hazır") : t("Soloist'i kur")}
                </button>
              </div>
              <div class="flex flex-col rounded-3xl bg-white/[0.035] p-6">
                <h2 class="text-[19px] font-semibold tracking-tight text-ink">{t("Spox motoru")}</h2>
                <p class="mt-2 text-[13.5px] leading-relaxed text-soft">
                  {t("Kurulum istemez. Ekolayzer ve yumuşak geçiş yalnızca bunda var.")}
                </p>
                <p class="mt-2 mb-6 text-[12.5px] leading-relaxed text-mid">{t("Yeni açılmış hesaplarda çalmayabilir.")}</p>
                <button
                  type="button"
                  onclick={() => void useSpox()}
                  class="mt-auto w-full rounded-2xl bg-white/[0.08] py-3 text-[13.5px] font-medium text-ink transition-colors hover:bg-white/[0.14]"
                >
                  {t("Bununla başla")}
                </button>
              </div>
            </div>
          {:else}
            <span class="mx-auto flex h-20 w-20 items-center justify-center rounded-full bg-accent text-inverse" in:fly={{ y: 20, duration: ms(500), delay: ms(200) }}>
              <Icon name="check" size={34} />
            </span>
            <div class="mt-7">
              {@render head(
                spotifyStore.user?.displayName ? t("Hazırsın, {0}", spotifyStore.user.displayName) : t("Hazırsın"),
                t("Renkleri ve düzeni Ayarlar'dan her zaman değiştirebilirsin.")
              )}
            </div>
            <div class="mt-9 flex flex-wrap justify-center gap-3">
              <button
                type="button"
                onclick={() => leave(false)}
                class="rounded-2xl bg-ink px-7 py-3 text-[14px] font-semibold text-inverse transition-transform hover:scale-[1.03] active:scale-95"
              >
                {t("Dinlemeye başla")}
              </button>
              {#if spotifyStore.isAuthenticated}
                <button
                  type="button"
                  onclick={() => leave(true)}
                  class="rounded-2xl bg-white/[0.08] px-6 py-3 text-[14px] font-medium text-ink transition-colors hover:bg-white/[0.13]"
                >
                  {t("Önce etrafı göster")}
                </button>
              {/if}
            </div>
          {/if}
        </div>
      {/key}
    </div>

    <div class="relative mx-auto flex h-24 w-full max-w-[820px] shrink-0 items-center justify-between px-8">
      <button
        type="button"
        onclick={() => go(-1)}
        disabled={step === 0}
        class="rounded-xl bg-white/[0.08] px-5 py-2.5 text-[13.5px] font-medium text-soft transition-colors hover:text-ink disabled:invisible"
      >
        {t("Geri")}
      </button>
      <div class="absolute left-1/2 flex -translate-x-1/2 items-center gap-1.5" role="img" aria-label="{step + 1} / {STEPS.length}">
        {#each STEPS as name, i (name)}
          {#if i === step || !isSkipped(name)}<span class="h-1.5 rounded-full transition-all duration-500 {i === step ? 'w-7 bg-ink' : 'w-1.5 bg-ink/25'}"></span>{/if}
        {/each}
      </div>
      <span class="flex min-w-24 justify-end">
        {#if page === "account" || page === "engine"}
          <button type="button" onclick={() => go(1)} class="rounded-xl bg-white/[0.08] px-5 py-2.5 text-[13.5px] font-medium text-soft transition-colors hover:text-ink">
            {t("Sonra")}
          </button>
        {:else if page !== "ready"}
          <button
            type="button"
            onclick={() => go(1)}
            class="rounded-xl bg-ink px-6 py-2.5 text-[13.5px] font-semibold text-inverse transition-transform hover:scale-[1.03] active:scale-95"
          >
            {step === 0 ? t("Başla") : t("Devam")}
          </button>
        {/if}
      </span>
    </div>
  </div>
{/if}

<style>
  .logo {
    animation: arrive 900ms cubic-bezier(0.2, 1.2, 0.3, 1) backwards;
  }

  @keyframes arrive {
    from {
      opacity: 0;
      transform: scale(0.5) rotate(-14deg);
    }
  }

  .still {
    animation: none;
  }
</style>
