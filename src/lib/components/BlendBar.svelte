<script lang="ts">
  import { t } from "../i18n";
  import { tick, untrack } from "svelte";
  import { slide } from "svelte/transition";
  import { BUTTON, DANGER, PRIMARY } from "../buttonStyles";
  import { findSong, percentOf, songOf, verdictOf } from "../blendTaste";
  import { errorMessage } from "../errorMessage";
  import type { BlendMember } from "../ipc/blend";
  import { cachedCoverUrl, type TrackItem } from "../ipc/commands";
  import { appState } from "../stores/app.svelte";
  import { blends, MOST_MEMBERS } from "../stores/blends.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Faces from "./Faces.svelte";
  import Icon from "./Icon.svelte";
  import PlaylistCover from "./PlaylistCover.svelte";

  interface Props {
    playlistId: string;
    name: string;
    ownerName: string | undefined;
    tracks: TrackItem[];
    coverUrl: string | null;
    /** Opens the dialog for a picture. */
    onPickCover: () => void;
  }

  let { playlistId, name, ownerName, tracks, coverUrl, onPickCover }: Props = $props();

  const RING = 2 * Math.PI * 43;

  let busy = $state(false);
  let editing = $state(false);
  let leaving = $state(false);
  let newName = $state("");
  let nameEl = $state<HTMLInputElement | null>(null);
  /// The ring fills up once the numbers are there.
  let filled = $state(false);

  $effect(() => {
    const [id, owner] = [playlistId, ownerName];
    // Reads what it also writes, so it must not run again by itself.
    untrack(() => void blends.look(id, owner).then(() => {
      if (id === playlistId && !still) blends.tellOnce(id, name);
    }));
  });

  const blend = $derived(blends.of(playlistId));
  const still = $derived(appState.calm || matchMedia("(prefers-reduced-motion: reduce)").matches);
  const pair = $derived(blend?.members.length === 2 ? blend.members : null);
  const percent = $derived(percentOf(blend?.taste));
  const song = $derived(songOf(blend?.taste));
  const songTrack = $derived(findSong(tracks, song));
  const songCover = $derived(songTrack?.albumImageUrl ?? blend?.taste?.songImage);

  $effect(() => {
    if (percent === null) return;
    const frame = requestAnimationFrame(() => (filled = true));
    return () => cancelAnimationFrame(frame);
  });

  async function attempt(action: () => Promise<void>) {
    if (busy) return;
    busy = true;
    try {
      await action();
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
    } finally {
      busy = false;
    }
  }

  function edit() {
    editing = !editing;
    leaving = false;
    newName = name;
    if (editing) void tick().then(() => nameEl?.select());
  }

  const rename = () =>
    attempt(async () => {
      const wanted = newName.trim();
      if (wanted && wanted !== name) await blends.rename(playlistId, wanted);
      editing = false;
    });
</script>

{#snippet face(person: BlendMember, size: number)}
  <button
    type="button"
    onclick={() => tabsStore.openUserProfileTab({ id: person.uri, name: person.name })}
    class="rounded-full outline-none transition-transform duration-150 hover:scale-105 focus-visible:ring-2 focus-visible:ring-accent"
    title={person.name}
    aria-label={t("{0} profilini aç", person.name)}
  >
    <Faces people={[person]} {size} />
  </button>
{/snippet}

{#snippet match()}
  <button
    type="button"
    onclick={() => (blends.story = { playlistId, name })}
    title={t("Hikâyeyi izle")}
    aria-label={t("Hikâyeyi izle")}
    class="group relative h-[100px] w-[100px] shrink-0 rounded-full bg-page backdrop-blur-md transition-transform duration-200 outline-none hover:scale-105 focus-visible:ring-2 focus-visible:ring-accent"
  >
    <svg viewBox="0 0 100 100" class="h-full w-full -rotate-90" aria-hidden="true">
      <defs>
        <linearGradient id="spox-blend-ring" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stop-color="rgb(var(--spox-accent-rgb, 56, 217, 232))" />
          <stop offset="1" stop-color="#f472b6" />
        </linearGradient>
      </defs>
      <circle cx="50" cy="50" r="43" fill="none" stroke="currentColor" stroke-width="7" class="text-white/[0.1]" />
      {#if percent !== null}
        <circle
          cx="50"
          cy="50"
          r="43"
          fill="none"
          stroke="url(#spox-blend-ring)"
          stroke-width="7"
          stroke-linecap="round"
          stroke-dasharray={RING}
          stroke-dashoffset={filled || still ? RING * (1 - percent / 100) : RING}
          class={still ? "" : "transition-[stroke-dashoffset] duration-1000 ease-out"}
        />
      {/if}
    </svg>
    <span class="absolute inset-0 flex flex-col items-center justify-center transition-opacity duration-150 group-hover:opacity-0">
      {#if percent !== null}
        <span class="text-[22px] leading-none font-bold tracking-tight text-ink tabular-nums">{t("%{0}", percent)}</span>
        <span class="mt-1 text-[10.5px] font-medium text-dim">{t("uyum")}</span>
      {:else}
        <Icon name="heart-filled" size={26} class="text-accent-soft" />
      {/if}
    </span>
    <span
      class="absolute inset-0 flex items-center justify-center text-ink opacity-0 transition-opacity duration-150 group-hover:opacity-100"
    >
      <Icon name="play" size={28} />
    </span>
  </button>
{/snippet}

{#if blend}
  <section aria-label="Blend" class="spox-blend mb-4 shrink-0 rounded-3xl p-5">
    <div class="flex flex-wrap items-center gap-x-6 gap-y-5">
      {#if pair}
        <div class="flex items-center">
          {@render face(pair[0], 80)}
          <span class="z-10 -mx-3">{@render match()}</span>
          {@render face(pair[1], 80)}
        </div>
      {:else}
        <div class="flex items-center gap-4">
          {@render match()}
          <div class="flex max-w-44 flex-wrap gap-1.5">
            {#each blend.members as person (person.uri)}{@render face(person, 38)}{/each}
          </div>
        </div>
      {/if}

      <div class="min-w-36 flex-1 basis-36">
        <h2 class="text-[17px] leading-snug font-semibold tracking-tight text-ink">
          {verdictOf(blend.taste) || t("{0} kişilik Blend", blend.members.length)}
        </h2>
        {#if song}
          <button
            type="button"
            disabled={!songTrack}
            onclick={() => songTrack && void spotifyStore.playTrack(songTrack, `spotify:playlist:${playlistId}`)}
            title={songTrack ? t("{0} şarkısını çal", song) : undefined}
            class="group -ms-1.5 mt-1.5 flex max-w-full items-center gap-2.5 rounded-xl p-1.5 pe-3 text-start transition-colors enabled:hover:bg-white/[0.08]"
          >
            <span
              class="relative flex h-10 w-10 shrink-0 items-center justify-center overflow-hidden rounded-lg bg-accent/20 text-accent-soft"
            >
              {#if songCover}
                <img src={cachedCoverUrl(songCover, 40)} alt="" class="h-full w-full object-cover" />
                <span
                  class="absolute inset-0 flex items-center justify-center bg-black/50 opacity-0 transition-opacity {songTrack ? 'group-hover:opacity-100' : ''}"
                  style="color: #fff"
                >
                  <Icon name="play" size={14} />
                </span>
              {:else}
                <Icon name="music" size={15} />
              {/if}
            </span>
            <span class="min-w-0">
              <span dir="auto" class="block truncate text-[11.5px] text-dim">{t("Sizi buluşturan şarkı")}</span>
              <span dir="auto" class="block truncate text-[13px] font-semibold text-ink">{song}</span>
            </span>
          </button>
        {:else}
          <p class="mt-1 text-[12.5px] leading-snug text-dim">{blend.taste?.detail || t("Her gün yenilenir")}</p>
        {/if}
      </div>

      <div class="flex shrink-0 flex-wrap items-center gap-2">
        <button
          type="button"
          class="{PRIMARY} inline-flex items-center gap-1.5"
          onclick={() => (blends.story = { playlistId, name })}
        >
          <Icon name="play" size={11} />
          {t("Hikâyeyi izle")}
        </button>
        {#if blend.inviteLink && blend.members.length < MOST_MEMBERS}
          <button
            type="button"
            class={BUTTON}
            onclick={() => void spotifyStore.copyShareLink(blend.inviteLink!, t("Blend daveti"))}
          >
            {t("Davet et")}
          </button>
        {/if}
        <button type="button" class={BUTTON} aria-expanded={editing} onclick={edit}>
          {editing ? t("Gizle") : t("Düzenle")}
        </button>
      </div>
    </div>

    {#if editing}
      <div transition:slide={{ duration: still ? 0 : 200 }}>
        <div class="mt-5 flex flex-wrap items-center gap-x-4 gap-y-3 border-t border-white/[0.08] pt-4">
          <button
            type="button"
            onclick={onPickCover}
            class="group relative h-14 w-14 shrink-0 overflow-hidden rounded-xl outline-none focus-visible:ring-2 focus-visible:ring-accent"
            title={t("Kapak fotoğrafını değiştir")}
            aria-label={t("Kapak fotoğrafını değiştir")}
          >
            <PlaylistCover imageUrl={coverUrl} alt="" sizeClass="h-14 w-14" roundedClass="rounded-xl" />
            <span
              class="absolute inset-0 flex items-center justify-center bg-black/45 opacity-70 transition-opacity group-hover:opacity-100"
              style="color: #fff"
            >
              <Icon name="image" size={16} />
            </span>
          </button>
          <form
            class="flex min-w-56 flex-1 flex-wrap items-center gap-2"
            onsubmit={(e) => {
              e.preventDefault();
              void rename();
            }}
          >
            <input
              bind:this={nameEl}
              bind:value={newName}
              maxlength="100"
              aria-label={t("Blend'in yeni adı")}
              onkeydown={(e) => {
                if (e.key === "Escape") editing = false;
              }}
              class="h-8 min-w-40 flex-1 rounded-xl bg-black/20 px-3 text-[13px] text-ink ring-1 ring-white/[0.1] outline-none focus:ring-white/30"
            />
            <button type="submit" disabled={busy || !newName.trim()} class={PRIMARY}>{t("Kaydet")}</button>
          </form>
          <div class="flex flex-wrap items-center gap-2">
            {#if blends.coverOf(playlistId)}
              <button type="button" class={BUTTON} onclick={() => blends.setCover(playlistId, null)}>
                {t("Spotify kapağına dön")}
              </button>
            {/if}
            {#if leaving}
              <button type="button" disabled={busy} class={DANGER} onclick={() => attempt(() => blends.leave(playlistId))}>
                {t("Ayrılmayı onayla")}
              </button>
              <button type="button" class={BUTTON} onclick={() => (leaving = false)}>{t("Vazgeç")}</button>
            {:else}
              <button type="button" class={DANGER} onclick={() => (leaving = true)}>{t("Blend'den ayrıl")}</button>
            {/if}
          </div>
          <p class="w-full text-[11.5px] leading-relaxed text-mid">
            {t("Yeni ad herkeste görünür. Kapağı Spotify hazırladığı için seçtiğin fotoğraf yalnızca bu bilgisayardaki Spox'ta görünür.")}
          </p>
        </div>
      </div>
    {/if}
  </section>
{/if}
