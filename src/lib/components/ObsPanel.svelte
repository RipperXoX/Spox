<script lang="ts">
  import { language, percent, t } from "../i18n";
  import { onDestroy, onMount, untrack, type Snippet } from "svelte";
  import {
    getLyrics,
    getObsOverlayStatus,
    isTauriRuntime,
    setObsOverlayEnabled,
    setObsWidgetOptions,
    type LyricLine,
    type ObsOverlayStatus,
  } from "../ipc/commands";
  import { errorMessage } from "../errorMessage";
  import { IS_WINDOWS } from "../platform";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import ColorPicker from "./ColorPicker.svelte";
  import Icon from "./Icon.svelte";
  import ObsSetup from "./ObsSetup.svelte";
  import Segmented from "./Segmented.svelte";
  import SettingRow from "./SettingRow.svelte";
  import Toggle from "./Toggle.svelte";

  /** Spox serves the card itself. In a browser, where there is no Spox, the page is put in whole. */
  const CARD_URL = !isTauriRuntime()
    ? undefined
    : IS_WINDOWS
      ? "http://spox-card.localhost/"
      : "spox-card://localhost/";

  const LAYOUTS = [
    { value: "card", label: t("Kart") },
    { value: "compact", label: t("Şerit") },
    { value: "vertical", label: t("Dikey") },
    { value: "vinyl", label: t("Plak") },
    { value: "lyrics", label: t("Sözler") },
  ];
  const THEMES = [
    { value: "dark", label: t("Koyu") },
    { value: "light", label: t("Açık") },
    { value: "glass", label: t("Cam") },
    { value: "cover", label: t("Kapak rengi") },
    { value: "neon", label: t("Neon") },
    { value: "accent", label: t("Düz renk") },
    { value: "retro", label: t("Retro") },
    { value: "none", label: t("Arka plansız") },
  ];
  const CORNERS = [
    { value: "sharp", label: t("Keskin") },
    { value: "soft", label: t("Yumuşak") },
    { value: "round", label: t("Yuvarlak") },
  ];
  const FONTS = [
    { value: "default", label: t("Sade") },
    { value: "modern", label: t("Modern") },
    { value: "serif", label: t("Klasik") },
    { value: "mono", label: t("Daktilo") },
    { value: "hand", label: t("El yazısı") },
    { value: "poster", label: t("Afiş") },
  ];
  const COLOUR_SOURCES = [
    { value: "own", label: t("Kendim seçeyim") },
    { value: "cover", label: t("Kapaktan al") },
  ];
  const INKS = [
    { value: "auto", label: t("Temaya uygun") },
    { value: "own", label: t("Kendim seçeyim") },
  ];
  const TEXT_ALIGNS = [
    { value: "auto", label: t("Otomatik") },
    { value: "left", label: t("Sol") },
    { value: "center", label: t("Orta") },
    { value: "right", label: t("Sağ") },
  ];
  const SIDES = [
    { value: "left", label: t("Solda") },
    { value: "right", label: t("Sağda") },
  ];
  const CLOCKS = [
    { value: "both", label: t("Geçen ve toplam") },
    { value: "left", label: t("Kalan") },
  ];
  const ANIMATIONS = [
    { value: "rise", label: t("Yüksel") },
    { value: "slide", label: t("Yandan kay") },
    { value: "pop", label: t("Büyü") },
    { value: "fade", label: t("Belir") },
    { value: "none", label: t("Yok") },
  ];
  const STAYS = [
    { value: "0", label: t("Hep") },
    ...["5", "10", "20", "30"].map((s) => ({ value: s, label: t("{0} sn", s) })),
  ];
  const PLACES = [
    { valign: "top", align: "left", label: t("Sol üst") },
    { valign: "top", align: "center", label: t("Orta üst") },
    { valign: "top", align: "right", label: t("Sağ üst") },
    { valign: "middle", align: "left", label: t("Sol orta") },
    { valign: "middle", align: "center", label: t("Tam orta") },
    { valign: "middle", align: "right", label: t("Sağ orta") },
    { valign: "bottom", align: "left", label: t("Sol alt") },
    { valign: "bottom", align: "center", label: t("Orta alt") },
    { valign: "bottom", align: "right", label: t("Sağ alt") },
  ];
  const PARTS = [
    { key: "cover", label: t("Kapak") },
    { key: "bar", label: t("İlerleme çubuğu") },
    { key: "time", label: t("Süre") },
    { key: "album", label: t("Albüm adı") },
    { key: "label", label: t("\"Şu an çalıyor\" yazısı") },
    { key: "eq", label: t("Hareketli çubuklar") },
  ] as const;
  /** The lyrics layout has room for these only. */
  const LYRICS_PARTS = ["cover", "eq"];
  const TABS = [
    { value: "setup", label: t("OBS'e ekle") },
    { value: "look", label: t("Görünüm#kart") },
    { value: "place", label: t("Boyut ve yer") },
    { value: "content", label: t("İçerik") },
    { value: "motion", label: t("Hareket") },
  ];

  // The names are those the widget page reads (src-tauri/src/extras/obs_widget.html).
  const LOOK = {
    theme: "dark",
    accentFrom: "own",
    ink: "auto",
    font: "default",
    corners: "soft",
    opacity: "100",
    shadow: "1",
    edge: "1",
  };
  const DEFAULTS = {
    ...LOOK,
    style: "card",
    cover: "1",
    bar: "1",
    time: "1",
    album: "0",
    label: "0",
    eq: "1",
    text: "auto",
    side: "left",
    clock: "both",
    accent: appState.accentColor.slice(1),
    size: "100",
    wide: "100",
    align: "left",
    valign: "top",
    margin: "24",
    scroll: "1",
    anim: "rise",
    show: "0",
    hidePaused: "0",
  };
  type Options = typeof DEFAULTS;

  /** Only colours, letters and edges, so every one goes with every layout and every content. */
  const PRESETS: { label: string; look: Partial<typeof LOOK> }[] = [
    { label: t("Sade"), look: {} },
    { label: t("Cam"), look: { theme: "glass", corners: "round" } },
    { label: t("Kapağın rengi"), look: { theme: "cover", accentFrom: "cover" } },
    { label: t("Yarı saydam"), look: { accentFrom: "cover", opacity: "55", edge: "0", shadow: "0" } },
    { label: t("Neon"), look: { theme: "neon", font: "modern" } },
    { label: t("Retro"), look: { theme: "retro", corners: "sharp" } },
    { label: t("Afiş"), look: { theme: "cover", font: "poster", corners: "sharp", edge: "0" } },
    { label: t("Not kâğıdı"), look: { theme: "light", font: "hand", corners: "sharp", edge: "0" } },
    { label: t("Arka plansız"), look: { theme: "none" } },
  ];

  const SCREEN = { width: 1920, height: 1080 };

  let status = $state<ObsOverlayStatus | null>(null);
  let options = $state<Options>({ ...DEFAULTS });
  let busy = $state(false);
  let tab = $state("look");
  let beforeReset = $state.raw<Options | null>(null);
  let stageWidth = $state(0);
  let page = $state("");
  let frame = $state<HTMLIFrameElement | null>(null);
  let frameReady = $state(false);
  let size = $state({ width: 380, height: 116 });
  let saveTimer: ReturnType<typeof setTimeout> | null = null;

  const query = $derived(new URLSearchParams({ ...options, lang: language }).toString());
  const link = $derived(`${status?.baseUrl ?? "http://127.0.0.1:17492"}/obs`);
  const SAMPLE_LINES: LyricLine[] = [
    { timeMs: 70_000, text: t("Şarkının sözleri burada görünür") },
    { timeMs: 76_000, text: t("Sıradaki satır da hemen altında") },
  ];
  let lines = $state.raw<LyricLine[]>(SAMPLE_LINES);
  const track = $derived(spotifyStore.playback?.track ?? null);

  const box = $derived(status?.shownIn ?? null);
  // A box only as big as the card leaves no choice of size or place.
  const boxReady = $derived(Boolean(box && !box.outdated && box.fit >= 99 && Math.min(box.width, box.height) >= 480));
  const lyrics = $derived(options.style === "lyrics");
  const onScreen = $derived(tab === "place");
  const shown = $derived(onScreen ? (boxReady && box ? box : SCREEN) : size);
  const scale = $derived(
    onScreen
      ? Math.min(stageWidth / shown.width, 380 / shown.height)
      : Math.min(1, Math.max(0, stageWidth - 24) / shown.width, 300 / shown.height)
  );

  onMount(() => {
    void getObsOverlayStatus().then((next) => {
      status = next;
      const saved = Object.fromEntries(new URLSearchParams(next.options));
      options = { ...DEFAULTS, ...saved };
      if (!boxReady) tab = "setup";
    });
    if (!CARD_URL) {
      void import("../../../src-tauri/src/extras/obs_widget.html?raw").then((file) => (page = file.default));
    }
    const onMessage = (event: MessageEvent) => {
      if (!frame || event.source !== frame.contentWindow) return;
      const widget = event.data?.obsWidget;
      if (widget?.ready) frameReady = true;
      else if (widget?.width) size = { width: widget.width, height: widget.height };
    };
    window.addEventListener("message", onMessage);
    // Tells whether OBS has the card and how big its box is.
    const timer = setInterval(() => {
      if (document.hidden || !status?.enabled || busy) return;
      void getObsOverlayStatus().then((next) => {
        if (!busy) status = next;
      });
    }, 2000);
    return () => {
      window.removeEventListener("message", onMessage);
      clearInterval(timer);
    };
  });

  onDestroy(() => {
    if (saveTimer) save();
  });

  function save() {
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = null;
    void setObsWidgetOptions(query).catch((err) =>
      spotifyStore.showToast(t("Kart ayarı kaydedilemedi: {0}", errorMessage(err)))
    );
  }

  function change(next: Partial<Options>) {
    Object.assign(options, next);
    beforeReset = null;
    saveSoon();
  }

  const set = (key: keyof Options, value: string) => change({ [key]: value });

  function reset() {
    const before = beforeReset;
    beforeReset = before ? null : $state.snapshot(options);
    Object.assign(options, before ?? DEFAULTS);
    saveSoon();
  }

  function saveSoon() {
    // Dragging in the colour field changes it many times a second.
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(save, 250);
  }

  function tellFrame(message: object) {
    // The page runs without an origin of its own, so there is none to name here.
    frame?.contentWindow?.postMessage(message, "*");
  }

  $effect(() => {
    if (frameReady) tellFrame({ options: query });
  });

  $effect(() => {
    if (frameReady) tellFrame({ screen: onScreen });
  });

  $effect(() => {
    if (!frameReady) return;
    const song = track
      ? {
          title: track.name,
          artist: track.artists.join(", "),
          album: track.albumName,
          coverUrl: track.albumImageUrl,
          durationMs: track.durationMs,
          progressMs: untrack(() => spotifyStore.playback?.progressMs ?? 0),
        }
      : {
          title: t("Şarkı adı"),
          artist: t("Sanatçı"),
          album: t("Albüm adı"),
          coverUrl: null,
          durationMs: 200_000,
          progressMs: 72_000,
        };
    // Shown as playing, or there would be nothing to see with "hide when paused".
    tellFrame({ song: { ...song, isPlaying: true }, lines: $state.snapshot(lines) });
  });

  // The card itself asks the server in Rust. The preview has none, so it gets the lines from here.
  $effect(() => {
    const song = track;
    if (options.style !== "lyrics" || !status?.enabled) return;
    if (!song) {
      lines = SAMPLE_LINES;
      return;
    }
    void getLyrics({
      trackId: song.id,
      trackName: song.name,
      artistName: song.artists[0] ?? "",
      albumName: song.albumName,
      durationMs: song.durationMs,
    })
      .then((found) => {
        if (song.uri === track?.uri) lines = found.synced;
      })
      .catch(() => {});
  });

  async function toggle() {
    if (busy) return;
    busy = true;
    frameReady = false;
    try {
      const next = !(status?.enabled ?? false);
      if (next) await setObsWidgetOptions(query);
      status = await setObsOverlayEnabled(next);
      if (next) tab = boxReady ? "look" : "setup";
    } catch (err) {
      spotifyStore.showToast(t("Yayın kartı açılamadı: {0}", errorMessage(err)));
    } finally {
      busy = false;
    }
  }
</script>

{#snippet field(label: string, control: Snippet, hint?: string)}
  <div class="flex flex-wrap items-center justify-between gap-x-6 gap-y-1.5">
    <div class="min-w-0">
      <div class="text-[12px] text-dim">{label}</div>
      {#if hint}<div class="text-[11px] leading-snug text-muted">{hint}</div>{/if}
    </div>
    {@render control()}
  </div>
{/snippet}

{#snippet choice(key: keyof Options, label: string, choices: { value: string; label: string }[], hint?: string)}
  {#snippet control()}
    <Segmented {label} value={options[key]} options={choices} onSelect={(value) => set(key, value)} />
  {/snippet}
  {@render field(label, control, hint)}
{/snippet}

{#snippet slider(key: keyof Options, label: string, min: number, max: number, step: number, text: (value: string) => string, hint?: string)}
  {#snippet control()}
    <div class="flex items-center gap-3">
      <input
        type="range"
        {min}
        {max}
        {step}
        value={Number(options[key])}
        style="--progress: {((Number(options[key]) - min) / (max - min)) * 100}%;"
        oninput={(e) => set(key, e.currentTarget.value)}
        aria-label={label}
        aria-valuetext={text(options[key])}
        class="spox-slider w-52"
      />
      <span class="w-12 text-end text-[12px] font-medium text-ink tabular-nums">{text(options[key])}</span>
    </div>
  {/snippet}
  {@render field(label, control, hint)}
{/snippet}

{#snippet toggleRow(key: keyof Options, label: string, hint?: string)}
  {#snippet control()}
    <Toggle checked={options[key] === "1"} {label} onToggle={() => set(key, options[key] === "1" ? "0" : "1")} />
  {/snippet}
  {@render field(label, control, hint)}
{/snippet}

<SettingRow title={t("Yayında göster (OBS)")} hint={t("Yayınına eklenebilen, saydam arka planlı şarkı kartı.")}>
  <Toggle
    checked={Boolean(status?.enabled)}
    label={t("Yayında göster (OBS)")}
    disabled={busy}
    onToggle={() => void toggle()}
  />
  {#snippet more()}
    {#if status?.enabled}
      <div class="spox-view-enter mt-3.5 space-y-4">
        <div
          class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 rounded-xl px-3.5 py-2.5 text-[12px] leading-snug {box &&
          (box.outdated || box.fit < 99)
            ? 'bg-amber-400/10 text-amber-200'
            : 'bg-white/[0.04] text-dim'}"
          role="status"
        >
          <div class="flex min-w-0 flex-1 basis-64 items-center gap-2.5">
            <span
              class="h-2 w-2 shrink-0 rounded-full {!box
                ? 'bg-muted'
                : box.outdated || box.fit < 99
                  ? 'bg-amber-300'
                  : 'bg-emerald-400'}"
            ></span>
            {#if !box}
              {t("Kart şu an OBS'te açık değil.")}
            {:else if box.outdated}
              {t("OBS'teki kart eski sürümde kalmış, bir kez yenilenmesi gerekiyor.")}
            {:else if box.fit < 99}
              {t(
                "OBS'teki kutu çok küçük ({0} × {1}). Kart sığmak için {2} yerine {3} boyutunda görünüyor.",
                box.width,
                box.height,
                percent(options.size),
                percent(Math.round((Number(options.size) * box.fit) / 100))
              )}
            {:else}
              {t("Kart OBS'te görünüyor ({0} × {1}).", box.width, box.height)}
            {/if}
          </div>
          {#if !boxReady && tab !== "setup"}
            <button
              type="button"
              onclick={() => (tab = "setup")}
              class="shrink-0 font-semibold text-ink underline-offset-2 hover:underline"
            >
              {box ? t("Nasıl düzeltirim?") : t("Nasıl eklerim?")}
            </button>
          {/if}
        </div>

        <div
          bind:clientWidth={stageWidth}
          class="spox-obs-stage flex items-center justify-center overflow-hidden rounded-xl {onScreen ? '' : 'min-h-36 py-3'}"
        >
          <!-- A frame that starts without a size may stay unpainted. -->
          {#if (CARD_URL || page) && stageWidth > 0}
            <div
              class="overflow-hidden"
              style="width: {shown.width * scale}px; height: {shown.height * scale}px; transition: none;"
            >
              <iframe
                bind:this={frame}
                title={t("Yayın kartının önizlemesi")}
                src={CARD_URL}
                srcdoc={CARD_URL ? undefined : page}
                sandbox="allow-scripts"
                class="block border-0"
                style="width: {shown.width}px; height: {shown.height}px; transform: scale({scale}); transform-origin: 0 0; transition: none; color-scheme: light;"
              ></iframe>
            </div>
          {/if}
        </div>

        <Segmented label={t("Kart ayarları")} value={tab} options={TABS} onSelect={(next) => (tab = next)} />

        {#if tab === "setup"}
          <ObsSetup {link} {box} ready={boxReady} />
        {:else if tab === "look"}
          <div class="space-y-3.5">
            {@render choice("style", t("Düzen"), LAYOUTS)}
            <div>
              <div class="mb-1.5 text-[12px] text-dim">{t("Hazır görünümler")}</div>
              <div class="flex flex-wrap gap-1.5">
                {#each PRESETS as preset (preset.label)}
                  {@const look = { ...LOOK, ...preset.look }}
                  {@const active = Object.entries(look).every(([key, value]) => options[key as keyof Options] === value)}
                  <button
                    type="button"
                    aria-pressed={active}
                    onclick={() => change(look)}
                    class="rounded-full px-3 py-1 text-[11.5px] font-medium transition-colors {active
                      ? 'bg-ink text-inverse'
                      : 'bg-white/[0.06] text-dim hover:bg-white/[0.1] hover:text-white'}"
                  >
                    {preset.label}
                  </button>
                {/each}
              </div>
            </div>
            {@render choice("theme", t("Tema"), THEMES)}
            {@render choice("accentFrom", t("Vurgu rengi"), COLOUR_SOURCES, t("Çubuk, etiket ve renkli temalar bu renkte olur."))}
            {#snippet colour()}
              <ColorPicker value={`#${options.accent}`} onChange={(hex) => set("accent", hex.slice(1))} />
            {/snippet}
            {#if options.accentFrom === "own"}
              {@render field(t("Renk"), colour)}
            {/if}
            {#snippet inkChoice()}
              <Segmented
                label={t("Yazı rengi")}
                value={options.ink === "auto" ? "auto" : "own"}
                options={INKS}
                onSelect={(value) => set("ink", value === "auto" ? "auto" : "ffffff")}
              />
            {/snippet}
            {@render field(t("Yazı rengi"), inkChoice)}
            {#if options.ink !== "auto"}
              {#snippet ink()}
                <ColorPicker value={`#${options.ink}`} onChange={(hex) => set("ink", hex.slice(1))} />
              {/snippet}
              {@render field(t("Renk"), ink)}
            {/if}
            {@render choice("font", t("Yazı tipi"), FONTS)}
            {@render choice("corners", t("Köşeler"), CORNERS)}
            {#if options.theme !== "none"}
              {@render slider("opacity", t("Arka planın doluluğu"), 0, 100, 5, percent)}
              {@render toggleRow("edge", t("Kenar çizgisi"))}
              {@render toggleRow("shadow", t("Gölge"))}
            {/if}
          </div>
        {:else if tab === "place"}
          <div class="space-y-3.5">
            {@render slider("size", t("Boyut"), 50, 300, 5, percent)}
            {@render slider("wide", t("Kartın eni"), 70, 180, 5, percent, t("Uzun şarkı adları için genişlet."))}
            {#snippet places()}
              <div class="grid grid-cols-3 gap-1 rounded-xl bg-white/[0.05] p-1.5" role="group" aria-label={t("Ekrandaki yeri")}>
                {#each PLACES as place (place.label)}
                  {@const active = options.align === place.align && options.valign === place.valign}
                  <button
                    type="button"
                    title={place.label}
                    aria-label={place.label}
                    aria-pressed={active}
                    onclick={() => change({ align: place.align, valign: place.valign })}
                    class="h-6 w-11 rounded-md transition-colors {active
                      ? 'bg-accent'
                      : 'bg-white/[0.08] hover:bg-white/[0.18]'}"
                  ></button>
                {/each}
              </div>
            {/snippet}
            {@render field(t("Ekrandaki yeri"), places)}
            {@render slider("margin", t("Kenardan uzaklık"), 10, 200, 2, (value) => `${value} px`)}
            {#if box && !boxReady && !box.outdated}
              <div class="text-[11.5px] leading-snug text-amber-200">
                {t("Boyut ve yer, OBS'teki kaynak ekran boyutunda olunca tam çalışır.")}
              </div>
            {/if}
          </div>
        {:else if tab === "content"}
          <div class="space-y-3.5">
            <div>
              <div class="mb-1.5 text-[12px] text-dim">{t("Kartta neler görünsün?")}</div>
              <div class="flex flex-wrap gap-1.5">
                {#each PARTS.filter((part) => !lyrics || LYRICS_PARTS.includes(part.key)) as item (item.key)}
                  {@const on = options[item.key] === "1"}
                  <button
                    type="button"
                    aria-pressed={on}
                    onclick={() => set(item.key, on ? "0" : "1")}
                    class="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[11.5px] font-medium transition-colors {on
                      ? 'bg-white/[0.1] text-ink'
                      : 'bg-white/[0.04] text-muted hover:text-ink'}"
                  >
                    <Icon name={on ? "check" : "plus"} size={11} />
                    {item.label}
                  </button>
                {/each}
              </div>
              {#if lyrics}
                <div class="mt-1.5 text-[11px] leading-snug text-muted">
                  {t("Sözü olmayan şarkılarda sözlerin yerinde şarkının adı ve sanatçısı görünür.")}
                </div>
              {/if}
            </div>
            {#if options.cover === "1" && options.style !== "vertical"}
              {@render choice("side", t("Kapağın yeri"), SIDES)}
            {/if}
            {@render choice("text", t("Yazıların hizası"), TEXT_ALIGNS)}
            {#if options.time === "1" && !lyrics}
              {@render choice("clock", t("Süre nasıl yazılsın?"), CLOCKS)}
            {/if}
          </div>
        {:else}
          <div class="space-y-3.5">
            {@render choice("anim", t("Giriş hareketi"), ANIMATIONS)}
            {#if !lyrics}
              {@render choice("show", t("Şarkı başlayınca ne kadar görünsün?"), STAYS, t("Süre dolunca kart gizlenir, yeni şarkıda geri gelir."))}
            {/if}
            {@render toggleRow("hidePaused", t("Duraklatınca gizle"))}
            {@render toggleRow("scroll", t("Uzun adları kaydır"))}
          </div>
        {/if}

        {#if tab !== "setup"}
          <button
            type="button"
            onclick={reset}
            class="text-[11.5px] font-medium text-mid transition-colors hover:text-ink"
          >
            {beforeReset ? t("Geri al") : t("Kartı ilk hâline döndür")}
          </button>
        {/if}
      </div>
    {/if}
  {/snippet}
</SettingRow>
