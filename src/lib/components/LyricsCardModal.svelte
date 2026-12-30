<script lang="ts">
  import { t } from "../i18n";
  import { onMount, untrack } from "svelte";
  import { shareCard } from "../cardCanvas";
  import { cachedCoverUrl, type TrackItem } from "../ipc/commands";
  import { drawLyrics, MOST_LINES, onCard, RATIOS, type CardLook, type CardShape } from "../lyricsCard";
  import { appState } from "../stores/app.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    track: TrackItem;
    lines: string[];
    /** The line that is sung now. */
    startAt: number;
    onClose: () => void;
  }

  let { track, lines, startAt, onClose }: Props = $props();

  const LOOKS: { value: CardLook; label: string }[] = [
    { value: "cover", label: t("Kapaklı") },
    { value: "sheet", label: t("Kart") },
    { value: "plain", label: t("Sade") },
  ];
  const SHAPES: { value: CardShape; label: string }[] = [
    { value: "post", label: t("Gönderi") },
    { value: "square", label: t("Kare") },
    { value: "story", label: t("Hikâye") },
  ];
  const HEADING = "text-[12px] font-semibold text-soft";

  const first = untrack(() => Math.max(0, Math.min(startAt, lines.length - 1)));
  let from = $state(first);
  let to = $state(untrack(() => Math.min(first + 2, lines.length - 1)));
  let look = $state<CardLook>("cover");
  let shape = $state<CardShape>("post");
  /// Null takes the colour of the cover, with the blurred cover behind it.
  let picked = $state<string | null>(null);
  let busy = $state<"copy" | "save" | null>(null);
  let drawn = $state.raw<Partial<Record<CardLook, HTMLCanvasElement>>>({});
  let listEl = $state<HTMLDivElement | null>(null);
  let drawing = 0;

  const hex = (value: number) => Math.round(value).toString(16).padStart(2, "0");
  const own = $derived.by(() => {
    const tint = appState.coverTint;
    return tint ? `#${hex(tint.r)}${hex(tint.g)}${hex(tint.b)}` : "#4b5563";
  });
  const COLOURS = ["#b45309", "#be123c", "#a21caf", "#4f46e5", "#0369a1", "#0f766e", "#4d7c0f", "#3f3f46"];
  const count = $derived(to - from + 1);

  $effect(() => {
    const chosen = lines.slice(from, to + 1);
    const design = { shape, colour: picked ?? own, blurred: picked === null };
    const number = ++drawing;
    void Promise.all(LOOKS.map(({ value }) => drawLyrics(track, chosen, { ...design, look: value })))
      .then(([cover, sheet, plain]) => {
        if (number === drawing) drawn = { cover, sheet, plain };
      })
      .catch(() => {});
  });

  onMount(() => {
    listEl?.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: "center" });
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      onClose();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

  /** Shows a finished card. A canvas can only be in one place, so this one is a copy. */
  function show(node: HTMLCanvasElement, card: HTMLCanvasElement | undefined) {
    const update = (next: HTMLCanvasElement | undefined) => {
      if (!next) return;
      const scale = Math.min(1, (node.clientWidth * devicePixelRatio) / next.width || 1);
      node.width = Math.round(next.width * scale);
      node.height = Math.round(next.height * scale);
      const ctx = node.getContext("2d");
      if (!ctx) return;
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(next, 0, 0, node.width, node.height);
    };
    update(card);
    return { update };
  }

  /** The lines stay next to each other. A click far away starts anew. */
  function pick(at: number) {
    if (at >= from && at <= to) {
      if (from === to) return;
      if (at === from) from += 1;
      else if (at === to) to -= 1;
      else [from, to] = [at, at];
      return;
    }
    const [low, high] = [Math.min(from, at), Math.max(to, at)];
    [from, to] = high - low < MOST_LINES ? [low, high] : [at, at];
  }

  async function share(how: "copy" | "save") {
    const card = drawn[look];
    if (!card || busy) return;
    busy = how;
    await shareCard(card, how === "copy" ? null : `Spox ${track.name}`);
    busy = null;
  }
</script>

{#snippet dot(colour: string, label: string, active: boolean, choose: () => void, cover = false)}
  <button
    type="button"
    aria-pressed={active}
    aria-label={label}
    title={label}
    onclick={choose}
    class="relative h-8 w-8 shrink-0 overflow-hidden rounded-full ring-offset-2 ring-offset-transparent transition-transform duration-150 hover:scale-110 {active
      ? 'scale-110 ring-2 ring-ink'
      : 'ring-1 ring-white/15'}"
    style="background: {colour}"
  >
    {#if cover && track.albumImageUrl}
      <img src={cachedCoverUrl(track.albumImageUrl, 32)} alt="" class="h-full w-full object-cover" />
    {/if}
    {#if active}
      <span class="absolute inset-0 flex items-center justify-center bg-black/25" style="color: #fff">
        <Icon name="check" size={13} />
      </span>
    {/if}
  </button>
{/snippet}

<div
  class="fixed inset-0 z-[60] flex items-center justify-center bg-black/65 p-4 backdrop-blur-[3px]"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget) onClose();
  }}
>
  <div
    role="dialog"
    aria-modal="true"
    aria-labelledby="lyrics-card-title"
    class="spox-pop-enter flex h-[min(94vh,740px)] w-full max-w-[940px] overflow-hidden rounded-3xl bg-raised shadow-[0_32px_80px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08] backdrop-blur-3xl"
  >
    <!-- The stage: the card on the light of its own colour. -->
    <div
      class="relative flex min-w-0 flex-[1.05] items-center justify-center p-7 transition-colors duration-500 max-md:p-4"
      style="background: radial-gradient(circle at 50% 38%, {onCard(picked ?? own, 0.72)}, {onCard(picked ?? own, 0.24)} 78%)"
    >
      <div class="flex h-full w-full items-center justify-center" style="container-type: size">
        <canvas
          use:show={drawn[look]}
          aria-label={t("Kartın önizlemesi")}
          class="rounded-[18px] shadow-[0_24px_60px_rgba(0,0,0,0.5)] ring-1 ring-white/10 transition-opacity duration-200 {drawn[look]
            ? 'opacity-100'
            : 'opacity-0'}"
          style="width: min(100cqw, {100 * RATIOS[shape]}cqh); aspect-ratio: {RATIOS[shape]}"
        ></canvas>
      </div>
    </div>

    <div class="flex min-h-0 min-w-0 flex-1 flex-col">
      <div class="flex shrink-0 items-center justify-between px-6 pt-5 pb-1 max-md:px-4">
        <h2 id="lyrics-card-title" class="text-[17px] font-semibold tracking-tight text-ink">{t("Söz Kartı")}</h2>
        <button
          type="button"
          onclick={onClose}
          class="-me-2 flex h-8 w-8 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
          aria-label={t("Kapat")}
        >
          <Icon name="close" size={14} />
        </button>
      </div>

      <div class="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto px-6 pt-2 pb-5 max-md:gap-4 max-md:px-4">
        <div class="flex min-h-[132px] flex-1 flex-col">
          <div class="mb-2 flex items-baseline justify-between">
            <h3 class={HEADING}>{t("Satırlar")}</h3>
            <span class="text-[11.5px] tabular-nums text-mid">{count}/{MOST_LINES}</span>
          </div>
          <div
            bind:this={listEl}
            class="no-scrollbar spox-lines-mask -mx-3 min-h-0 flex-1 overflow-y-auto py-3"
          >
            {#each lines as line, i (i)}
              {@const chosen = i >= from && i <= to}
              <button
                type="button"
                aria-pressed={chosen}
                onclick={() => pick(i)}
                class="block w-full px-3 py-[7px] text-start text-[14px] leading-snug transition-colors duration-150 {chosen
                  ? 'bg-white/[0.1] font-semibold text-ink'
                  : 'rounded-xl font-medium text-mid hover:text-ink'} {chosen && i === from ? 'rounded-t-xl' : ''} {chosen && i === to
                  ? 'rounded-b-xl'
                  : ''}"
              >
                {line}
              </button>
            {/each}
          </div>
        </div>

        <div class="shrink-0">
          <h3 class="{HEADING} mb-2.5">{t("Görünüm")}</h3>
          <div class="grid grid-cols-3 gap-3" role="group" aria-label={t("Görünüm")}>
            {#each LOOKS as { value, label } (value)}
              {@const active = look === value}
              <button
                type="button"
                aria-pressed={active}
                onclick={() => (look = value)}
                class="group flex flex-col items-center gap-1.5 outline-none"
              >
                <span
                  class="flex h-[82px] w-full items-center justify-center rounded-xl transition-colors {active
                    ? 'bg-white/[0.12] ring-2 ring-ink'
                    : 'bg-white/[0.05] group-hover:bg-white/[0.09] group-focus-visible:ring-2 group-focus-visible:ring-accent'}"
                >
                  <canvas
                    use:show={drawn[value]}
                    class="h-[66px] rounded-md"
                    style="aspect-ratio: {RATIOS[shape]}"
                  ></canvas>
                </span>
                <span class="text-[11.5px] font-medium {active ? 'text-ink' : 'text-mid'}">{label}</span>
              </button>
            {/each}
          </div>
        </div>

        <div class="shrink-0">
          <h3 class="{HEADING} mb-2.5">{t("Renk")}</h3>
          <div class="flex flex-wrap gap-2.5" role="group" aria-label={t("Renk")}>
            {@render dot(onCard(own), t("Kapağın rengi"), picked === null, () => (picked = null), true)}
            {#each COLOURS as colour (colour)}
              {@render dot(onCard(colour), t("Renk {0}", colour), picked === colour, () => (picked = colour))}
            {/each}
          </div>
        </div>

        <div class="shrink-0">
          <h3 class="{HEADING} mb-2.5">{t("Boyut")}</h3>
          <div class="grid grid-cols-3 gap-1 rounded-2xl bg-white/[0.05] p-1" role="group" aria-label={t("Boyut")}>
            {#each SHAPES as { value, label } (value)}
              {@const active = shape === value}
              <button
                type="button"
                aria-pressed={active}
                onclick={() => (shape = value)}
                class="flex h-9 items-center justify-center gap-2 rounded-xl text-[12px] font-medium transition-colors {active
                  ? 'bg-white/[0.13] text-ink'
                  : 'text-mid hover:text-ink'}"
              >
                <span
                  class="h-4 rounded-[3px] border-[1.5px] border-current max-lg:hidden"
                  style="aspect-ratio: {RATIOS[value]}"
                ></span>
                {label}
              </button>
            {/each}
          </div>
        </div>
      </div>

      <div class="flex shrink-0 gap-2.5 border-t border-white/[0.07] px-6 py-4 max-md:px-4">
        <button
          type="button"
          disabled={busy !== null}
          onclick={() => void share("save")}
          class="flex h-10 items-center justify-center gap-2 rounded-xl bg-white/[0.08] px-4 text-[13px] font-medium text-ink transition-colors hover:bg-white/[0.13] disabled:opacity-50"
        >
          <Icon name="download" size={15} />
          {t("Kaydet")}
        </button>
        <button
          type="button"
          disabled={busy !== null}
          onclick={() => void share("copy")}
          class="flex h-10 flex-1 items-center justify-center gap-2 rounded-xl bg-accent text-[13px] font-semibold text-inverse transition-opacity hover:opacity-90 disabled:opacity-50"
        >
          <Icon name="copy" size={15} />
          {t("Kopyala")}
        </button>
      </div>
    </div>
  </div>
</div>
