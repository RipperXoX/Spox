<script lang="ts">
  import { onDestroy, onMount, untrack, type Snippet } from "svelte";
  import {
    getObsOverlayStatus,
    openExternalUrl,
    setObsOverlayEnabled,
    setObsWidgetOptions,
    type ObsOverlayStatus,
  } from "../ipc/commands";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import ColorPicker from "./ColorPicker.svelte";
  import Icon from "./Icon.svelte";
  import Segmented from "./Segmented.svelte";
  import SettingRow from "./SettingRow.svelte";
  import Toggle from "./Toggle.svelte";

  const LAYOUTS = [
    { value: "card", label: "Kart" },
    { value: "compact", label: "Şerit" },
    { value: "vertical", label: "Dikey" },
    { value: "vinyl", label: "Plak" },
  ];
  const THEMES = [
    { value: "dark", label: "Koyu" },
    { value: "light", label: "Açık" },
    { value: "glass", label: "Cam" },
    { value: "cover", label: "Kapak rengi" },
    { value: "neon", label: "Neon" },
    { value: "accent", label: "Düz renk" },
    { value: "retro", label: "Retro" },
    { value: "none", label: "Arka plansız" },
  ];
  const percent = (...values: string[]) => values.map((value) => ({ value, label: `%${value}` }));
  const SIZES = percent("75", "100", "125", "150");
  const OPACITIES = percent("40", "60", "80", "100");
  const CORNERS = [
    { value: "sharp", label: "Keskin" },
    { value: "soft", label: "Yumuşak" },
    { value: "round", label: "Yuvarlak" },
  ];
  const ALIGNS = [
    { value: "left", label: "Sol" },
    { value: "center", label: "Orta" },
    { value: "right", label: "Sağ" },
  ];
  const SWITCHES = [
    { key: "cover", label: "Kapak" },
    { key: "bar", label: "İlerleme çubuğu" },
    { key: "time", label: "Süre" },
    { key: "album", label: "Albüm adı" },
    { key: "eq", label: "Hareketli çubuklar" },
    { key: "scroll", label: "Uzun adları kaydır" },
    { key: "hidePaused", label: "Duraklatınca gizle" },
  ] as const;

  // The names are those the widget page reads (src-tauri/src/extras/obs_widget.html).
  const DEFAULTS = {
    style: "card",
    theme: "dark",
    accent: appState.accentColor.slice(1),
    size: "100",
    opacity: "100",
    corners: "soft",
    align: "left",
    cover: "1",
    bar: "1",
    time: "1",
    album: "0",
    eq: "1",
    scroll: "1",
    hidePaused: "0",
  };
  type Options = typeof DEFAULTS;

  let status = $state<ObsOverlayStatus | null>(null);
  let options = $state<Options>({ ...DEFAULTS });
  let busy = $state(false);
  let copied = $state(false);
  let details = $state(false);
  let page = $state("");
  let frame = $state<HTMLIFrameElement | null>(null);
  let frameReady = $state(false);
  let size = $state({ width: 380, height: 116 });
  let saveTimer: ReturnType<typeof setTimeout> | null = null;

  const query = $derived(new URLSearchParams(options).toString());
  const link = $derived(`${status?.baseUrl ?? "http://127.0.0.1:17492"}/obs`);
  const track = $derived(spotifyStore.playback?.track ?? null);

  onMount(() => {
    void getObsOverlayStatus().then((next) => {
      status = next;
      const saved = Object.fromEntries(new URLSearchParams(next.options));
      options = { ...DEFAULTS, ...saved };
    });
    void import("../../../src-tauri/src/extras/obs_widget.html?raw").then((file) => (page = file.default));
    const onMessage = (event: MessageEvent) => {
      if (!frame || event.source !== frame.contentWindow) return;
      const widget = event.data?.obsWidget;
      if (widget?.ready) frameReady = true;
      else if (widget?.width) size = { width: widget.width, height: widget.height };
    };
    window.addEventListener("message", onMessage);
    return () => window.removeEventListener("message", onMessage);
  });

  onDestroy(() => {
    if (saveTimer) save();
  });

  function save() {
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = null;
    void setObsWidgetOptions(query).catch((err) =>
      spotifyStore.showToast(`Kart ayarı kaydedilemedi: ${errorMessage(err)}`)
    );
  }

  function set(key: keyof Options, value: string) {
    options[key] = value;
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
          title: "Şarkı adı",
          artist: "Sanatçı",
          album: "Albüm adı",
          coverUrl: null,
          durationMs: 200_000,
          progressMs: 72_000,
        };
    // Shown as playing, or there would be nothing to see with "hide when paused".
    tellFrame({ song: { ...song, isPlaying: true } });
  });

  async function toggle() {
    if (busy) return;
    busy = true;
    frameReady = false;
    try {
      const next = !(status?.enabled ?? false);
      if (next) await setObsWidgetOptions(query);
      status = await setObsOverlayEnabled(next);
    } catch (err) {
      spotifyStore.showToast(`Yayın kartı açılamadı: ${errorMessage(err)}`);
    } finally {
      busy = false;
    }
  }

  async function copyLink() {
    try {
      await navigator.clipboard.writeText(link);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      spotifyStore.showToast("Bağlantı kopyalanamadı");
    }
  }
</script>

{#snippet field(label: string, control: Snippet)}
  <div class="flex flex-wrap items-center justify-between gap-x-6 gap-y-1.5">
    <span class="text-[12px] text-[#b7bcc6]">{label}</span>
    {@render control()}
  </div>
{/snippet}

{#snippet choice(key: keyof Options, label: string, choices: { value: string; label: string }[])}
  {#snippet control()}
    <Segmented {label} value={options[key]} options={choices} onSelect={(value) => set(key, value)} />
  {/snippet}
  {@render field(label, control)}
{/snippet}

<SettingRow title="Yayında göster (OBS)" hint="Yayınına eklenebilen, saydam arka planlı şarkı kartı.">
  <Toggle
    checked={Boolean(status?.enabled)}
    label="Yayında göster (OBS)"
    disabled={busy}
    onToggle={() => void toggle()}
  />
  {#snippet more()}
    {#if status?.enabled}
      <div class="spox-view-enter mt-3.5 space-y-3">
        <div class="spox-obs-stage no-scrollbar flex min-h-36 items-center overflow-x-auto rounded-xl p-3">
          {#if page}
            <iframe
              bind:this={frame}
              title="Yayın kartının önizlemesi"
              srcdoc={page}
              sandbox="allow-scripts"
              class="mx-auto block shrink-0 border-0"
              style="width: {size.width}px; height: {size.height}px; color-scheme: light;"
            ></iframe>
          {/if}
        </div>

        {@render choice("style", "Düzen", LAYOUTS)}
        {@render choice("theme", "Tema", THEMES)}
        {#snippet colour()}
          <ColorPicker value={`#${options.accent}`} onChange={(hex) => set("accent", hex.slice(1))} />
        {/snippet}
        {@render field("Renk", colour)}
        {@render choice("size", "Boyut", SIZES)}

        <div class="flex flex-wrap gap-1.5 pt-0.5">
          {#each SWITCHES as item (item.key)}
            {@const on = options[item.key] === "1"}
            <button
              type="button"
              aria-pressed={on}
              onclick={() => set(item.key, on ? "0" : "1")}
              class="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[11.5px] font-medium transition-colors {on
                ? 'bg-white/[0.1] text-[#eceef2]'
                : 'bg-white/[0.04] text-[#7d828e] hover:text-[#eceef2]'}"
            >
              <Icon name={on ? "check" : "plus"} size={11} />
              {item.label}
            </button>
          {/each}
        </div>

        <button
          type="button"
          aria-expanded={details}
          onclick={() => (details = !details)}
          class="inline-flex items-center gap-1 text-[11.5px] font-medium text-[#8e939f] transition-colors hover:text-[#eceef2]"
        >
          Köşe, hiza ve saydamlık
          <Icon name="chevron-down" size={12} class="transition-transform {details ? 'rotate-180' : ''}" />
        </button>
        {#if details}
          <div class="spox-view-enter space-y-3">
            {@render choice("corners", "Köşeler", CORNERS)}
            {@render choice("align", "OBS kutusundaki yeri", ALIGNS)}
            {#if options.theme !== "none"}
              {@render choice("opacity", "Arka plan", OPACITIES)}
            {/if}
          </div>
        {/if}

        <div class="flex items-center gap-1.5 pt-1">
          <input
            type="text"
            readonly
            value={link}
            onclick={(e) => e.currentTarget.select()}
            class="h-8 min-w-0 flex-1 rounded-lg bg-white/[0.05] px-2.5 font-mono text-[11px] text-[#c5c9d2] outline-none"
            aria-label="OBS bağlantısı"
          />
          <button type="button" onclick={() => void copyLink()} class={PRIMARY}>
            {copied ? "Kopyalandı" : "Kopyala"}
          </button>
          <button type="button" onclick={() => void openExternalUrl(link)} class={BUTTON}>
            Tarayıcıda aç
          </button>
        </div>
        <div class="text-[11px] leading-snug text-[#787d89]">
          OBS'te Kaynaklar (+) → Tarayıcı'yı seç, bağlantıyı yapıştır ve boyutu {size.width} × {size.height} yap.
          Burada değiştirdiklerin yayına kendiliğinden yansır.
        </div>
      </div>
    {/if}
  {/snippet}
</SettingRow>
