<script lang="ts">
  import { locale, t } from "../i18n";
  import { onMount } from "svelte";
  import {
    exportPlaylist,
    findPlaylistClutter,
    getPlaylistSnapshots,
    restorePlaylistSnapshot,
    showDownloadedFile,
    type Findings,
    type FoundSong,
    type ListedSong,
    type PlaylistSnapshot,
  } from "../ipc/lists";
  import { BUTTON, PRIMARY } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import { playlistEdits } from "../stores/playlistEdits.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";
  import Segmented from "./Segmented.svelte";

  interface Props {
    playlistId: string;
    name: string;
    /** Someone else's list can only be copied. */
    canEdit: boolean;
    /** The list is gone from Spotify, only its copies are left. */
    gone?: boolean;
    page?: "clean" | "copies";
    onClose: () => void;
  }

  let { playlistId, name, canEdit, gone = false, page: firstPage = "copies", onClose }: Props = $props();

  // svelte-ignore state_referenced_locally
  let page = $state<"clean" | "copies">(canEdit ? firstPage : "copies");
  let findings = $state.raw<Findings | null>(null);
  let snapshots = $state.raw<PlaylistSnapshot[] | null>(null);
  let picked = $state<Record<number, boolean>>({});
  let opened = $state<number | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const songs = $derived(
    findings ? [...findings.unplayable, ...findings.repeats.flat(), ...findings.versions.flat()] : []
  );
  const chosen = $derived(
    [...new Map(songs.filter((s) => picked[s.at]).map((s) => [s.at, s])).values()].sort(
      (a, b) => a.at - b.at
    )
  );
  const clean = $derived(findings !== null && songs.length === 0);

  onMount(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  $effect(() => {
    if (page === "clean" && !findings) void look();
    if (page === "copies" && !snapshots) void loadCopies();
  });

  async function attempt(action: () => Promise<void>) {
    busy = true;
    error = null;
    try {
      await action();
    } catch (err) {
      error = errorMessage(err);
    } finally {
      busy = false;
    }
  }

  const look = () =>
    attempt(async () => {
      const found = await findPlaylistClutter(playlistId);
      const next: Record<number, boolean> = {};
      // What can go without a loss is chosen. Another version may well be wanted.
      for (const song of found.unplayable) next[song.at] = true;
      for (const group of found.repeats) for (const song of group.slice(1)) next[song.at] = true;
      picked = next;
      findings = found;
    });

  const loadCopies = () =>
    attempt(async () => {
      snapshots ??= await getPlaylistSnapshots(playlistId, name, false);
      if (!gone) snapshots = await getPlaylistSnapshots(playlistId, name, true);
    });

  const remove = () =>
    attempt(async () => {
      const going = chosen.map(({ uri, at }) => ({ uri, at }));
      await playlistEdits.takeOut(playlistId, going);
      onClose();
    });

  const restore = (snapshot: PlaylistSnapshot) =>
    attempt(async () => {
      playlistEdits.restored(await restorePlaylistSnapshot(snapshot.id));
      onClose();
    });

  const save = (csv: boolean) =>
    attempt(async () => {
      const path = await exportPlaylist(playlistId, name, csv);
      spotifyStore.showToast(t("İndirilenler klasörüne kaydedildi"), {
        label: t("Göster"),
        run: () => void showDownloadedFile(path).catch((err) => spotifyStore.showToast(errorMessage(err))),
      });
    });

  function when(seconds: number): string {
    return new Date(seconds * 1000).toLocaleString(locale, {
      day: "numeric",
      month: "long",
      hour: "2-digit",
      minute: "2-digit",
    });
  }

  function changes(snapshot: PlaylistSnapshot): string {
    if (snapshot.first) return t("İlk yedek");
    if (snapshot.moved) return t("Sıra değişti");
    const parts = [];
    if (snapshot.added.length) parts.push(t("{0} eklendi", snapshot.added.length));
    if (snapshot.removed.length) parts.push(t("{0} çıkarıldı", snapshot.removed.length));
    return parts.join(", ") || t("Ad veya kapak değişti");
  }

  const length = (ms: number) =>
    `${Math.floor(ms / 60_000)}:${String(Math.floor(ms / 1000) % 60).padStart(2, "0")}`;
</script>

{#snippet found(song: FoundSong)}
  <label class="flex cursor-pointer items-center gap-3 rounded-lg px-2 py-1.5 transition-colors hover:bg-white/[0.04]">
    <input type="checkbox" class="h-3.5 w-3.5 accent-accent" bind:checked={picked[song.at]} />
    <span dir="auto" class="min-w-0 flex-1 truncate">
      <span class="text-ink">{song.name || t("Adı bilinmeyen şarkı")}</span>
      {#if song.artists.length}<span class="text-mid"> · {song.artists.join(", ")}</span>{/if}
    </span>
    <span dir="auto" class="hidden max-w-40 shrink-0 truncate text-[11.5px] text-muted sm:block">{song.album}</span>
    <span class="shrink-0 text-[11.5px] tabular-nums text-muted">
      {t("{0}. sıra{1}", song.at + 1, song.durationMs ? ` · ${length(song.durationMs)}` : "")}
    </span>
  </label>
{/snippet}

{#snippet groups(title: string, hint: string, list: FoundSong[][])}
  {#if list.length > 0}
    <section>
      <h3 class="text-[13px] font-semibold text-ink">{title}</h3>
      <p class="mt-0.5 mb-2 text-[11.5px] text-muted">{hint}</p>
      <div class="space-y-1.5">
        {#each list as group (group[0].at)}
          <div class="rounded-xl bg-white/[0.03] p-1">
            {#each group as song (song.at)}{@render found(song)}{/each}
          </div>
        {/each}
      </div>
    </section>
  {/if}
{/snippet}

{#snippet names(sign: string, colour: string, list: ListedSong[])}
  {#each list.slice(0, 100) as song, i (i)}
    <div dir="auto" class="truncate">
      <span class="inline-block w-4 font-semibold {colour}">{sign}</span>
      <span class="text-soft">{song.name || song.uri}</span>
      <span class="text-muted"> · {song.artists.join(", ")}</span>
    </div>
  {/each}
  {#if list.length > 100}
    <div class="text-muted">{t("ve {0} şarkı daha", list.length - 100)}</div>
  {/if}
{/snippet}

<div
  class="fixed inset-0 z-40 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[2px]"
  role="presentation"
  onclick={(e) => {
    if (e.target === e.currentTarget) onClose();
  }}
>
  <div
    role="dialog"
    aria-modal="true"
    aria-labelledby="playlist-care-title"
    class="spox-pop-enter flex max-h-[min(44rem,88vh)] w-full max-w-2xl flex-col rounded-2xl bg-raised shadow-[0_24px_60px_rgba(0,0,0,0.6)] ring-1 ring-white/[0.08]"
  >
    <header class="flex items-center gap-4 px-5 pt-5 pb-4">
      <h2 id="playlist-care-title" dir="auto" class="min-w-0 flex-1 truncate text-[15px] font-semibold text-ink">
        {name}
      </h2>
      {#if canEdit && !gone}
        <Segmented
          label={t("Ne yapılsın?")}
          value={page}
          options={[
            { value: "copies", label: t("Yedekler") },
            { value: "clean", label: t("Temizlik") },
          ]}
          onSelect={(next) => (page = next)}
        />
      {/if}
      <button
        type="button"
        onclick={onClose}
        aria-label={t("Kapat")}
        class="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-mid transition-colors hover:bg-white/[0.08] hover:text-white"
      >
        <Icon name="close" size={14} />
      </button>
    </header>

    <div class="min-h-40 flex-1 space-y-5 overflow-y-auto px-5 pb-5 text-[12.5px]">
      {#if error}
        <p class="rounded-xl bg-red-500/12 px-3 py-2 text-red-200">{error}</p>
      {/if}

      {#if page === "clean"}
        {#if findings === null}
          {#if busy}<p class="py-10 text-center text-mid">{t("Şarkılar karşılaştırılıyor...")}</p>{/if}
        {:else if clean}
          <p class="py-10 text-center text-mid">
            {t("{0} şarkıya bakıldı. Tekrar eden veya çalınamayan şarkı yok.", findings.checked)}
          </p>
        {:else}
          {@render groups(
            t("Çalınamayanlar"),
            t("Spotify'dan kaldırılmış veya bulunduğun ülkede kapalı."),
            findings.unplayable.map((song) => [song])
          )}
          {@render groups(t("Aynı şarkılar"), t("İlki kalır, tekrarları seçili gelir."), findings.repeats)}
          {@render groups(
            t("Aynı şarkının başka sürümleri"),
            t("Canlı kayıt, remix veya yenilenmiş sürüm. Bunları kendin seç."),
            findings.versions
          )}
        {/if}
      {:else if snapshots === null}
        {#if busy}<p class="py-10 text-center text-mid">{t("Liste okunuyor...")}</p>{/if}
      {:else}
        {#if snapshots.length === 0}
          <p class="py-10 text-center text-mid">{t("Bu listenin henüz yedeği yok.")}</p>
        {/if}
        <ol class="space-y-1">
          {#each snapshots as snapshot, i (snapshot.id)}
            {@const open = opened === snapshot.id}
            {@const details = snapshot.added.length + snapshot.removed.length > 0}
            <li class="rounded-xl transition-colors {open ? 'bg-white/[0.04]' : ''}">
              <div class="flex items-center gap-3 px-2.5 py-2">
                <button
                  type="button"
                  disabled={!details}
                  aria-expanded={details ? open : undefined}
                  onclick={() => (opened = open ? null : snapshot.id)}
                  class="flex min-w-0 flex-1 items-center gap-2.5 text-start"
                >
                  <Icon
                    name="chevron-right"
                    size={12}
                    class="shrink-0 text-muted transition-transform {open ? 'rotate-90 rtl:-rotate-90' : ''} {details
                      ? ''
                      : 'invisible'}"
                  />
                  <span class="min-w-0">
                    <span dir="auto" class="block truncate text-ink">
                      {when(snapshot.takenAt)}{i === 0 && !gone ? t(" (şimdiki hali)") : ""}
                    </span>
                    <span class="block text-[11.5px] text-mid">
                      {t("{0} şarkı · {1}", snapshot.count, changes(snapshot))}
                    </span>
                  </span>
                </button>
                {#if i > 0 || gone}
                  <button type="button" disabled={busy} onclick={() => void restore(snapshot)} class={BUTTON}>
                    {t("Yeni liste yap")}
                  </button>
                {/if}
              </div>
              {#if open}
                <div class="space-y-0.5 px-8 pb-3 text-[12px]">
                  {@render names("+", "text-emerald-400", snapshot.added)}
                  {@render names("−", "text-red-300", snapshot.removed)}
                </div>
              {/if}
            </li>
          {/each}
        </ol>
      {/if}
    </div>

    <footer class="flex items-center gap-2 border-t border-white/[0.06] px-5 py-3.5">
      {#if page === "clean"}
        <span class="flex-1 text-[11.5px] text-muted">{t("Çıkardıklarını hemen ardından geri alabilirsin.")}</span>
        <button
          type="button"
          disabled={busy || chosen.length === 0}
          onclick={() => void remove()}
          class={PRIMARY}
        >
          {chosen.length > 0 ? t("{0} şarkıyı çıkar", chosen.length) : t("Çıkar")}
        </button>
      {:else}
        <span class="flex-1 text-[11.5px] text-muted">
          {t("Eski bir hal yeni bir liste olarak gelir, şimdiki listen değişmez.")}
        </span>
        {#if !gone}
          <button type="button" disabled={busy} onclick={() => void save(false)} class={BUTTON}>
            {t("JSON kaydet")}
          </button>
          <button type="button" disabled={busy} onclick={() => void save(true)} class={BUTTON}>
            {t("CSV kaydet")}
          </button>
        {/if}
      {/if}
    </footer>
  </div>
</div>
