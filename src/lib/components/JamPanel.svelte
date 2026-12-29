<script lang="ts">
  import { onMount } from "svelte";
  import { fly, slide } from "svelte/transition";
  import { flip } from "svelte/animate";
  import { t } from "../i18n";
  import { cachedCoverUrl, type TrackItem } from "../ipc/commands";
  import { BUTTON, DANGER, PRIMARY } from "../buttonStyles";
  import { getQrCode, type JamMember } from "../ipc/together";
  import type { JamAct } from "../jamActs";
  import { withKeys } from "../queueOrder";
  import { appState } from "../stores/app.svelte";
  import { discordStore } from "../stores/discord.svelte";
  import { jamStore } from "../stores/jam.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Faces from "./Faces.svelte";
  import Icon from "./Icon.svelte";
  import JoinRequests from "./JoinRequests.svelte";
  import Toggle from "./Toggle.svelte";

  type View = "queue" | "acts" | "people";

  let view = $state<View>("queue");
  let asking = $state(false);
  /// Null until the user decides. Without guests there is nothing else to do here.
  let invites = $state<boolean | null>(null);
  let qr = $state.raw<{ link: string; size: number; path: string } | null>(null);
  let now = $state(Date.now());

  const jam = $derived(jamStore.current);
  const link = $derived(jam?.link ?? null);
  const music = $derived(jamStore.music);
  const alone = $derived((jam?.members.length ?? 0) < 2);
  const inviting = $derived(Boolean(link) && (invites ?? alone));
  const motionMs = $derived(
    appState.calm || matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 200
  );

  // A player that is right here knows of a new song first.
  const inPlayer = $derived(Boolean(jam?.isHost || jam?.playsHere) && spotifyStore.playsHere);
  const isPlaying = $derived(inPlayer ? Boolean(spotifyStore.playback?.isPlaying) : Boolean(music?.isPlaying));
  const playing = $derived(
    (inPlayer ? spotifyStore.playback?.track : null) ?? music?.track ?? null
  );
  const adder = $derived(
    playing && music?.track?.uri === playing.uri ? jamStore.personOf(music.trackAddedBy) : null
  );
  const songs = $derived(
    withKeys((music?.queue ?? []).map((song, i) => ({ uri: song.uri, song, by: jamStore.personOf(music?.addedBy[i]) })))
  );
  const queued = $derived(music?.queued ?? 0);

  onMount(() => {
    const timer = setInterval(() => (now = Date.now()), 20_000);
    return () => clearInterval(timer);
  });

  const playingUri = $derived(playing?.uri);
  $effect(() => {
    void playingUri;
    void spotifyStore.queueVersion;
    const timer = setTimeout(() => void jamStore.listen(), 500);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const wanted = inviting ? link : null;
    if (!wanted || qr?.link === wanted) return;
    getQrCode(wanted)
      .then((code) => (qr = { link: wanted, ...code }))
      .catch(() => {});
  });

  async function copyLink() {
    if (!link) return;
    try {
      await navigator.clipboard.writeText(link);
      spotifyStore.showToast(t("Jam bağlantısı kopyalandı"));
    } catch {
      spotifyStore.showToast(t("Bağlantı kopyalanamadı"));
    }
  }

  function leave() {
    // For everybody else it would be over as well.
    if (jam?.isHost && !asking) asking = true;
    else void jamStore.leave();
  }

  function nameOf(who: JamMember | null): string {
    return who ? (who.isMe ? t("Sen") : who.name) : t("Bir konuk");
  }

  function addedBy(who: JamMember): string {
    return who.isMe ? t("Sen ekledin") : t("{0} ekledi", who.name);
  }

  function said(act: JamAct): string {
    const mine = act.who?.isMe ?? false;
    switch (act.kind) {
      case "joined":
        return t("Jam'e katıldı");
      case "left":
        return t("Jam'den ayrıldı");
      case "added":
        return mine ? t("sıraya ekledin") : t("sıraya ekledi");
      case "started":
        return t("bu şarkıyı başlattı");
      case "paused":
        return mine ? t("müziği duraklattın") : t("müziği duraklattı");
      case "resumed":
        return mine ? t("müziği devam ettirdin") : t("müziği devam ettirdi");
      case "skipped":
        return mine ? t("bu şarkıyı geçtin") : t("bu şarkıyı geçti");
      case "back":
        return mine ? t("geri sardın") : t("geri sardı");
      case "jumped":
        return t("şarkının başka yerine geçti");
      case "sorted":
        return t("sırayı değiştirdi");
      case "removed":
        return mine ? t("sıradan çıkardın") : t("sıradan çıkardı");
      case "mode":
        return t("çalma düzenini değiştirdi");
    }
  }

  function ago(at: number): string {
    const minutes = Math.floor((now - at) / 60_000);
    if (minutes < 1) return t("şimdi");
    if (minutes < 60) return t("{0} dk", minutes);
    return t("{0} sa", Math.floor(minutes / 60));
  }
</script>

{#snippet control(name: "prev" | "next" | "play" | "pause", label: string, action: "toggle" | "next" | "prev")}
  <button
    type="button"
    disabled={jamStore.busy}
    onclick={() => void jamStore.tell(action)}
    class="flex h-8 w-8 items-center justify-center rounded-lg text-soft transition-colors hover:bg-white/[0.1] hover:text-white disabled:opacity-50"
    title={label}
    aria-label={label}
  >
    <Icon {name} size={14} />
  </button>
{/snippet}

{#snippet cover(song: TrackItem, size: number)}
  {#if song.albumImageUrl}
    <img
      src={cachedCoverUrl(song.albumImageUrl, size)}
      alt=""
      loading="lazy"
      decoding="async"
      class="shrink-0 rounded-lg object-cover"
      style="width: {size}px; height: {size}px;"
    />
  {:else}
    <span
      class="flex shrink-0 items-center justify-center rounded-lg bg-white/[0.06] text-mid"
      style="width: {size}px; height: {size}px;"
    >
      <Icon name="music" size={14} />
    </span>
  {/if}
{/snippet}

{#snippet label(text: string)}
  <div class="px-2 pt-2 pb-1 text-[11px] font-medium text-mid">{text}</div>
{/snippet}

{#snippet empty(text: string)}
  <p class="px-6 pt-8 text-center text-[12px] leading-relaxed text-mid">{text}</p>
{/snippet}

{#if jam}
  <div class="flex min-h-0 flex-1 flex-col">
    <!-- All of it scrolls: an open invitation leaves no room for the queue below. -->
    <div class="no-scrollbar min-h-0 flex-1 overflow-x-hidden overflow-y-auto pb-2">
      <JoinRequests />
      <div class="shrink-0 rounded-2xl bg-accent/10 p-3.5">
        <div class="flex flex-wrap items-center gap-x-3 gap-y-2.5">
          <Faces people={jam.members} size={34} most={3} />
          <div class="min-w-20 flex-1">
            <h3 class="truncate text-[14px] font-semibold text-ink">{jamStore.title}</h3>
            <div class="truncate text-[11.5px] text-dim">{t("{0} kişi", jam.members.length)}</div>
          </div>
          {#if link}
            <button
              type="button"
              aria-expanded={inviting}
              onclick={() => (invites = !inviting)}
              class="{inviting ? BUTTON : PRIMARY} shrink-0"
            >
              {inviting ? t("Gizle") : t("Davet Et")}
            </button>
          {/if}
        </div>

        {#if inviting}
          <div transition:slide={{ duration: motionMs }} class="flex flex-wrap items-center gap-x-3.5 gap-y-2.5 pt-3.5">
            <!-- Light all around, or a camera does not find it. -->
            <div class="h-28 w-28 shrink-0 rounded-xl p-2.5" style="background: #fff">
              {#if qr}
                <svg
                  viewBox="0 0 {qr.size} {qr.size}"
                  shape-rendering="crispEdges"
                  role="img"
                  aria-label={t("Jam'e katılma QR kodu")}
                >
                  <path d={qr.path} fill="#000" />
                </svg>
              {/if}
            </div>
            <div class="min-w-28 flex-1">
              <p class="text-[11.5px] leading-relaxed text-soft">
                {t("Telefonun kamerasıyla okutun ya da bağlantıyı gönder.")}
              </p>
              <button type="button" class="{BUTTON} mt-2.5" onclick={() => void copyLink()}>
                {t("Bağlantıyı Kopyala")}
              </button>
            </div>
            <div class="flex w-full items-center gap-3 border-t border-white/[0.08] pt-3">
              <p class="min-w-0 flex-1 text-[11.5px] leading-relaxed text-soft">
                {discordStore.shows.jam
                  ? t("Jam Discord profilinde görünüyor. Arkadaşların oradan katılabilir.")
                  : t("Discord'daki arkadaşların profilinden katılabilsin.")}
              </p>
              {#if !discordStore.shows.jam}
                <button type="button" class="{BUTTON} shrink-0" onclick={() => void discordStore.toggle("jam")}>
                  {t("Discord'da Aç")}
                </button>
              {/if}
            </div>
          </div>
        {/if}
      </div>

      {#if playing}
        <div class="mt-3 flex shrink-0 items-center gap-3 px-1">
          {@render cover(playing, 48)}
          <div class="min-w-0 flex-1">
            <div class="truncate text-[13px] font-medium text-ink" title={playing.name}>{playing.name}</div>
            <div class="truncate text-[11.5px] text-dim">{playing.artists.join(", ")}</div>
          </div>
          {#if !jam.isHost && !jam.songsOnly}
            <div class="-mr-1 flex shrink-0">
              {@render control("prev", t("Önceki"), "prev")}
              {@render control(
                isPlaying ? "pause" : "play",
                isPlaying ? t("Duraklat") : t("Oynat"),
                "toggle"
              )}
              {@render control("next", t("Sonraki"), "next")}
            </div>
          {/if}
        </div>
        {#if !jam.isHost}
          <p class="mt-2 px-1 text-[11.5px] leading-relaxed text-mid">
            {jam.playsHere
              ? t("Sende de çalıyor. Duraklatırsan yalnızca sende durur.")
              : t("Müzik Jam'i başlatanın cihazından çalıyor.")}
          </p>
        {/if}
        {#if adder}
          <div class="mt-2 flex shrink-0 items-center gap-1.5 px-1 text-[11.5px] text-dim">
            <Faces people={[adder]} size={18} />
            <span class="truncate">{addedBy(adder)}</span>
          </div>
        {/if}
      {/if}

      <div class="sticky top-0 z-10 bg-panel pt-3.5 pb-1.5">
        <div role="tablist" aria-label="Jam" class="flex gap-1 rounded-xl bg-white/[0.05] p-1">
          {#each [["queue", t("Sıra")], ["acts", t("Olanlar")], ["people", t("Kişiler")]] as [id, name] (id)}
            <button
              type="button"
              role="tab"
              aria-selected={view === id}
              onclick={() => (view = id as View)}
              class="h-7 min-w-0 flex-1 truncate rounded-lg px-1.5 text-[12px] font-medium transition-colors {view === id
                ? 'bg-white/[0.12] text-ink'
                : 'text-dim hover:text-white'}"
            >
              {name}
            </button>
          {/each}
        </div>
      </div>

      <div role="tabpanel">
        {#if view === "queue"}
          {#each songs as { key, song: { song, by } }, i (key)}
            <div animate:flip={{ duration: motionMs }}>
              {#if i === 0 && queued > 0}
                {@render label(t("Eklenenler"))}
              {:else if i === queued}
                {@render label(t("Listeden devam"))}
              {/if}
              <div class="flex items-center gap-2.5 rounded-xl px-2 py-1.5">
                {@render cover(song, 36)}
                <div class="min-w-0 flex-1">
                  <div class="truncate text-[12.5px] text-ink" title={song.name}>{song.name}</div>
                  <div class="truncate text-[11.5px] text-mid">
                    {by ? addedBy(by) : song.artists.join(", ")}
                  </div>
                </div>
                {#if by}<Faces people={[by]} size={24} />{/if}
                {#if jam.isHost || !jam.songsOnly}
                  <button
                    type="button"
                    onclick={() => void jamStore.removeSong(i)}
                    class="-mr-1 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-mid transition-colors hover:bg-white/[0.09] hover:text-red-300"
                    title={t("Sıradan kaldır")}
                    aria-label={t("{0} şarkısını sıradan kaldır", song.name)}
                  >
                    <Icon name="close" size={11} />
                  </button>
                {/if}
              </div>
            </div>
          {:else}
            {@render empty(t("Sırada şarkı yok. Herhangi bir şarkıda \"Sıraya ekle\"yi kullan."))}
          {/each}
        {:else if view === "acts"}
          {#each jamStore.acts as act (act.key)}
            <div
              animate:flip={{ duration: motionMs }}
              in:fly={{ y: -8, duration: motionMs }}
              class="flex items-start gap-2.5 px-2 py-2"
            >
              <Faces people={act.who ? [act.who] : []} size={28} />
              <div class="min-w-0 flex-1">
                <div class="text-[12.5px] leading-snug text-dim">
                  <span class="font-semibold text-ink">{nameOf(act.who)}</span>
                  {said(act)}
                </div>
                {#if act.song}
                  <div class="mt-0.5 truncate text-[11.5px] text-soft" title={act.song}>{act.song}</div>
                {/if}
              </div>
              <span class="shrink-0 pt-px text-[11px] text-mid">{ago(act.at)}</span>
            </div>
          {:else}
            {@render empty(t("Biri katılınca, şarkı ekleyince ya da geçince burada görünür."))}
          {/each}
        {:else}
          <ul>
            {#each jam.members as member (member.id)}
              <li class="flex items-center gap-2.5 px-2 py-1.5">
                <Faces people={[member]} size={32} />
                <div class="min-w-0 flex-1">
                  <div class="truncate text-[12.5px] text-ink">{member.name}</div>
                  {#if member.isHost || member.isMe}
                    <div class="truncate text-[11.5px] text-mid">
                      {[member.isMe ? t("Sen") : "", member.isHost ? t("Jam'i başlattı") : ""].filter(Boolean).join(" · ")}
                    </div>
                  {/if}
                </div>
                {#if jam.isHost && !member.isMe}
                  <button
                    type="button"
                    disabled={jamStore.busy}
                    onclick={() => void jamStore.remove(member)}
                    class="h-7 shrink-0 rounded-lg px-2 text-[11.5px] text-dim transition-colors hover:bg-white/[0.1] hover:text-white disabled:opacity-50"
                    aria-label={t("{0} kişisini Jam'den çıkar", member.name)}
                  >
                    {t("Çıkar")}
                  </button>
                {/if}
              </li>
            {/each}
          </ul>
          {#if jam.isHost}
            <div class="mt-2 flex items-center justify-between gap-3 rounded-xl bg-white/[0.05] px-3 py-2.5 text-[12px] text-soft">
              <span>{t("Katılanlar yalnızca şarkı ekleyebilsin")}</span>
              <Toggle
                checked={jam.songsOnly}
                disabled={jamStore.busy}
                label={t("Katılanlar yalnızca şarkı ekleyebilsin")}
                onToggle={() => void jamStore.allowSongsOnly(!jam.songsOnly)}
              />
            </div>
          {:else if jam.songsOnly}
            <p class="px-2 pt-2 text-[11.5px] leading-relaxed text-dim">
              {t("Bu Jam'de yalnızca şarkı ekleyebilirsin.")}
            </p>
          {/if}
        {/if}
      </div>
    </div>

    <div class="flex shrink-0 items-center gap-2 border-t border-white/[0.06] pt-3">
      <button type="button" disabled={jamStore.busy} class="{DANGER} min-w-0 flex-1 truncate" onclick={leave}>
        {asking ? t("Herkes için bitsin mi?") : jam.isHost ? t("Jam'i Bitir") : t("Jam'den Ayrıl")}
      </button>
      {#if asking}
        <button type="button" class="{BUTTON} shrink-0" onclick={() => (asking = false)}>{t("Vazgeç")}</button>
      {/if}
    </div>
  </div>
{/if}
