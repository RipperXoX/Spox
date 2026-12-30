<script lang="ts">
  import { t } from "../i18n";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";

  const KEY = "spox:tour";
  const WIDTH = 320;
  const GAP = 14;

  // Read before anything writes settings: only someone who starts Spox for the first time has none.
  const isNew =
    localStorage.getItem("spox:ui-settings:v1") === null && localStorage.getItem("spox:last-version") === null;
  if (isNew && localStorage.getItem(KEY) === null) localStorage.setItem(KEY, "waiting");

  /** `at` is the `data-tour` of what the step is about. Without it the text is in the middle. */
  const STEPS: { at?: string; title: string; text: string }[] = [
    {
      title: t("Spox'a hoş geldin"),
      text: t("Nerede ne var, kısaca göstereyim. Bir dakika bile sürmez."),
    },
    {
      at: "search",
      title: t("Her şeyi buradan bul"),
      text: t("Şarkı, sanatçı, liste ve kişi ara. Kopyaladığın bir Spotify bağlantısını da buraya yapıştırabilirsin."),
    },
    {
      at: "sidebar",
      title: t("Listelerin burada"),
      text: t("Sürükleyerek sırala, klasörlere ayır, sık açtıklarını sabitle."),
    },
    {
      title: t("Sağ tık her yerde çalışır"),
      text: t("Bir şarkıya, sanatçıya ya da listeye sağ tıkla: sıraya ekle, radyosunu başlat, indir ya da bir daha çalmamasını söyle."),
    },
    {
      at: "player",
      title: t("Oynatıcı"),
      text: t("Sözler, çalma sırası, cihazlar ve uyku zamanlayıcısı bu çubukta. F11 tam ekranı açar."),
    },
    {
      at: "friends",
      title: t("Arkadaşlarınla dinle"),
      text: t("Kim ne dinliyor gör, dinlediğine eşlik et ya da Jam başlatıp sırayı birlikte doldurun."),
    },
    {
      at: "settings",
      title: t("Kendine göre ayarla"),
      text: t("Renkler, ses, Discord, OBS kartı ve kısayollar ayarlarda. Bu turu da oradan yeniden açabilirsin."),
    },
  ];

  let step = $state(0);
  let spot = $state.raw<DOMRect | null>(null);
  let height = $state(160);
  let nextEl = $state<HTMLButtonElement | null>(null);

  const current = $derived(STEPS[step]);

  $effect(() => {
    if (appState.welcomeOpen || !spotifyStore.isAuthenticated || localStorage.getItem(KEY) !== "waiting") return;
    // The page is still filling up right after signing in.
    const id = setTimeout(() => {
      if (!appState.soloistSetup) appState.tourOpen = true;
    }, 1200);
    return () => clearTimeout(id);
  });

  $effect(() => {
    if (!appState.tourOpen) return;
    localStorage.setItem(KEY, "seen");
    step = appState.tourStart;
    appState.tourStart = 0;
  });

  $effect(() => {
    if (!appState.tourOpen) return;
    const at = current.at;
    const look = () => {
      const rect = at ? document.querySelector(`[data-tour="${at}"]`)?.getBoundingClientRect() : null;
      spot = rect && rect.width > 0 ? rect : null;
    };
    look();
    nextEl?.focus();
    window.addEventListener("resize", look);
    return () => window.removeEventListener("resize", look);
  });

  $effect(() => {
    if (!appState.tourOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
      else if (e.key === "ArrowRight") go(1);
      else if (e.key === "ArrowLeft") go(-1);
      else return;
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

  function close() {
    appState.tourOpen = false;
  }

  function go(by: number) {
    const next = step + by;
    if (next >= STEPS.length) close();
    else step = Math.max(0, next);
  }

  /** Below what it is about, else above it, else beside it. */
  const place = $derived.by(() => {
    const [w, h] = [window.innerWidth, window.innerHeight];
    if (!spot) return { left: (w - WIDTH) / 2, top: (h - height) / 2 };
    const within = (value: number, max: number) => Math.max(GAP, Math.min(value, max - GAP));
    const left = within(spot.left + spot.width / 2 - WIDTH / 2, w - WIDTH);
    if (spot.bottom + GAP + height + GAP < h) return { left, top: spot.bottom + GAP };
    if (spot.top - GAP - height > GAP) return { left, top: spot.top - GAP - height };
    const right = spot.right + GAP;
    return {
      left: right + WIDTH + GAP < w ? right : within(spot.left - GAP - WIDTH, w - WIDTH),
      top: within(spot.top + spot.height / 2 - height / 2, h - height),
    };
  });
</script>

{#if appState.tourOpen}
  <div class="fixed inset-0 z-[85] {spot ? '' : 'bg-black/65'}">
    {#if spot}
      <div
        class="pointer-events-none absolute rounded-2xl ring-2 ring-white/60 {appState.calm
          ? ''
          : 'transition-all duration-300 ease-out motion-reduce:transition-none'}"
        style="left: {spot.left - 5}px; top: {spot.top - 5}px; width: {spot.width + 10}px; height: {spot.height +
          10}px; box-shadow: 0 0 0 200vmax rgba(0, 0, 0, 0.65);"
      ></div>
    {/if}
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="tour-title"
      aria-describedby="tour-text"
      bind:offsetHeight={height}
      style="left: {place.left}px; top: {place.top}px; width: {WIDTH}px"
      class="absolute rounded-2xl bg-raised p-5 shadow-[0_24px_60px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.1] {appState.calm
        ? ''
        : 'transition-all duration-300 ease-out motion-reduce:transition-none'}"
    >
      <h2 id="tour-title" class="text-[15px] font-semibold text-ink">{current.title}</h2>
      <p id="tour-text" class="mt-1.5 text-[12.5px] leading-relaxed text-dim">{current.text}</p>
      <div class="mt-4 flex items-center justify-between gap-3">
        <span class="text-[11.5px] text-muted tabular-nums">{step + 1} / {STEPS.length}</span>
        <div class="flex gap-2">
          {#if step === 0}
            <button type="button" class={BUTTON} onclick={close}>{t("Geç")}</button>
          {:else}
            <button type="button" class={BUTTON} onclick={() => go(-1)}>{t("Geri")}</button>
          {/if}
          <button type="button" bind:this={nextEl} class={PRIMARY} onclick={() => go(1)}>
            {step === STEPS.length - 1 ? t("Bitir") : step === 0 ? t("Başla") : t("İleri")}
          </button>
        </div>
      </div>
    </div>
  </div>
{/if}
