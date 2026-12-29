<script lang="ts">
  import { t } from "../i18n";
  import { itemMenu } from "../itemMenu.svelte";
  import { cachedCoverUrl } from "../ipc/commands";
  import { getRecap, saveRecapImage, type Recap, type RecapSpan } from "../ipc/recap";
  import { showDownloadedFile } from "../ipc/lists";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import { busiestHour, hourText, listenedTime, recapRange } from "../recap";
  import { drawRecap, pngOf } from "../recapCard";
  import { appState } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon from "./Icon.svelte";
  import Segmented from "./Segmented.svelte";

  const SPANS = [
    { value: "week", label: t("Hafta") },
    { value: "month", label: t("Ay") },
    { value: "year", label: t("Yıl") },
  ] as const;

  let span = $state<RecapSpan>("month");
  let back = $state(0);
  let recap = $state.raw<Recap | null>(null);
  let shownSpan = $state<RecapSpan>("month");
  let error = $state<string | null>(null);
  let busy = $state(false);
  let pointedHour = $state<number | null>(null);

  let asked = 0;
  $effect(() => {
    const what = { span, back };
    // A new song on air means that the last one is in the history.
    void spotifyStore.playback?.track?.uri;
    const mine = ++asked;
    getRecap(what.span, what.back)
      .then((found) => {
        if (mine !== asked) return;
        recap = found;
        shownSpan = what.span;
        error = null;
      })
      .catch((err) => {
        if (mine === asked) error = errorMessage(err);
      });
  });

  const mostSeconds = $derived(Math.max(1, ...(recap?.byHour ?? [])));
  const shownHour = $derived(pointedHour ?? (recap ? busiestHour(recap) : -1));

  async function share(copy: boolean) {
    if (!recap) return;
    busy = true;
    try {
      const png = await pngOf(await drawRecap(recap, shownSpan, appState.accentColor));
      if (copy) {
        await navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
        spotifyStore.showToast(t("Kart kopyalandı, istediğin yere yapıştır"));
        return;
      }
      const data = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result).split(",")[1]);
        reader.onerror = () => reject(reader.error);
        reader.readAsDataURL(png);
      });
      const path = await saveRecapImage(`Spox ${recapRange(shownSpan, recap)}`, data);
      spotifyStore.showToast(t("Kart İndirilenler klasörüne kaydedildi"), {
        label: t("Göster"),
        run: () => void showDownloadedFile(path).catch((err) => spotifyStore.showToast(errorMessage(err))),
      });
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
    } finally {
      busy = false;
    }
  }
</script>

{#snippet picture(url: string | null | undefined, shape: string)}
  {#if url}
    <img src={cachedCoverUrl(url, 44)} alt="" loading="lazy" decoding="async" class="h-11 w-11 shrink-0 object-cover {shape}" />
  {:else}
    <span class="flex h-11 w-11 shrink-0 items-center justify-center bg-white/[0.05] text-faint {shape}">
      <Icon name="music" size={15} />
    </span>
  {/if}
{/snippet}

<div class="spox-page-scroll no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
  <div class="flex flex-wrap items-center justify-between gap-3">
    <h1 class="text-2xl font-bold tracking-tight text-ink">{t("Spox Özeti")}</h1>
    <Segmented
      label={t("Dönem")}
      value={span}
      options={SPANS}
      onSelect={(next) => {
        span = next;
        back = 0;
      }}
    />
  </div>

  <div class="mt-4 flex items-center gap-1 text-[13px] text-dim">
    <button
      type="button"
      disabled={!recap?.hasEarlier}
      onclick={() => (back += 1)}
      class="flex h-7 w-7 items-center justify-center rounded-full transition-colors hover:bg-white/[0.06] hover:text-white disabled:opacity-30"
      title={t("Önceki dönem")}
      aria-label={t("Önceki dönem")}
    >
      <Icon name="chevron-left" size={14} />
    </button>
    <span class="min-w-24 text-center" aria-live="polite">{recap ? recapRange(shownSpan, recap) : ""}</span>
    <button
      type="button"
      disabled={back === 0}
      onclick={() => (back -= 1)}
      class="flex h-7 w-7 items-center justify-center rounded-full transition-colors hover:bg-white/[0.06] hover:text-white disabled:opacity-30"
      title={t("Sonraki dönem")}
      aria-label={t("Sonraki dönem")}
    >
      <Icon name="chevron-right" size={14} />
    </button>
  </div>

  {#if error}
    <p class="py-10 text-center text-[12.5px] text-mid">{error}</p>
  {:else if recap && recap.plays === 0}
    <p class="py-14 text-center text-[12.5px] text-mid">
      {t("Bu dönemde Spox'ta dinlediğin bir şarkı yok.")}
    </p>
  {:else if recap}
    <p class="spox-profile-name mt-3 font-extrabold text-ink">{listenedTime(recap.minutes)}</p>
    <p class="mt-1.5 text-[13px] text-dim">
      {t("{0} çalma, {1} farklı şarkı, {2} sanatçı", recap.plays, recap.songs, recap.artists)}
    </p>
    <p class="mt-1 text-[13px] text-dim">
      {t("{0} gün müzik dinledin, en uzun serin {1} gün.", recap.activeDays, recap.longestStreak)}
    </p>
    <div class="mt-4 flex flex-wrap gap-2">
      <button type="button" disabled={busy} onclick={() => void share(false)} class={PRIMARY}>
        {busy ? t("Hazırlanıyor...") : t("Kartı kaydet")}
      </button>
      <button type="button" disabled={busy} onclick={() => void share(true)} class={BUTTON}>{t("Kartı kopyala")}</button>
    </div>

    <div class="@container mt-9">
      <div class="grid grid-cols-1 gap-x-12 gap-y-9 @2xl:grid-cols-2">
        <section class="min-w-0">
          <h2 class="mb-2 text-base font-semibold tracking-tight text-ink">{t("En çok dinlediğin şarkılar")}</h2>
          <ol>
            {#each recap.topTracks as { track, plays } (track.uri)}
              <li>
                <button
                  type="button"
                  onclick={() => void spotifyStore.playTrack(track)}
                  oncontextmenu={(e) => itemMenu.show(e, { kind: "track", track })}
                  title={t("Çal")}
                  class="-mx-2 flex w-[calc(100%+1rem)] items-center gap-3 rounded-xl px-2 py-1.5 text-left transition-colors hover:bg-white/[0.05]"
                >
                  {@render picture(track.albumImageUrl, "rounded-lg")}
                  <span class="min-w-0 flex-1">
                    <span class="block truncate text-[13px] text-ink">{track.name}</span>
                    <span class="block truncate text-[11.5px] text-mid">{track.artists.join(", ")}</span>
                  </span>
                  <span class="shrink-0 text-[11.5px] tabular-nums text-mid">{t("{0} kez", plays)}</span>
                </button>
              </li>
            {/each}
          </ol>
        </section>

        <section class="min-w-0">
          <h2 class="mb-2 text-base font-semibold tracking-tight text-ink">{t("En çok dinlediğin sanatçılar")}</h2>
          <ol>
            {#each recap.topArtists as artist (artist.name)}
              <li>
                <button
                  type="button"
                  disabled={!artist.uri}
                  onclick={() => artist.uri && tabsStore.openArtistTab({ uri: artist.uri, name: artist.name })}
                  oncontextmenu={(e) => artist.uri && itemMenu.show(e, { kind: "artist", uri: artist.uri, name: artist.name })}
                  class="-mx-2 flex w-[calc(100%+1rem)] items-center gap-3 rounded-xl px-2 py-1.5 text-left transition-colors enabled:hover:bg-white/[0.05]"
                >
                  {@render picture(artist.imageUrl, "rounded-full")}
                  <span class="min-w-0 flex-1 truncate text-[13px] text-ink">{artist.name}</span>
                  <span class="shrink-0 text-[11.5px] tabular-nums text-mid">{listenedTime(artist.minutes)}</span>
                </button>
              </li>
            {/each}
          </ol>
        </section>
      </div>

      <section class="mt-9">
        <h2 class="text-base font-semibold tracking-tight text-ink">{t("Günün saatleri")}</h2>
        <p class="mt-0.5 h-5 text-xs text-mid" aria-live="polite">
          {#if shownHour >= 0}
            {pointedHour === null ? t("En çok: ") : ""}{hourText(shownHour)}, {listenedTime(
              Math.round(recap.byHour[shownHour] / 60)
            )}
          {/if}
        </p>
        <div
          class="mt-3 flex h-32 border-b border-white/[0.06]"
          role="group"
          aria-label={t("Günün saatlerine göre dinleme süresi")}
          onpointerleave={() => (pointedHour = null)}
        >
          {#each recap.byHour as seconds, hour (hour)}
            <button
              type="button"
              aria-label="{hourText(hour)}: {listenedTime(Math.round(seconds / 60))}"
              onpointerenter={() => (pointedHour = hour)}
              onfocus={() => (pointedHour = hour)}
              onblur={() => (pointedHour = null)}
              class="group flex h-full min-w-0 flex-1 cursor-default items-end justify-center px-px outline-none"
            >
              <span
                class="block w-full max-w-5 rounded-t-[4px] bg-accent transition-[height,opacity] duration-300 group-focus-visible:ring-2 group-focus-visible:ring-white/60 {pointedHour ===
                  null || pointedHour === hour
                  ? ''
                  : 'opacity-40'}"
                style="height: {seconds > 0 ? Math.max(3, (seconds / mostSeconds) * 100) : 0}%"
              ></span>
            </button>
          {/each}
        </div>
        <div class="mt-1.5 grid grid-cols-4 text-[10.5px] tabular-nums text-muted">
          {#each [0, 6, 12, 18] as hour (hour)}<span>{hourText(hour)}</span>{/each}
        </div>
      </section>
    </div>
  {/if}
</div>
