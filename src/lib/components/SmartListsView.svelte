<script lang="ts">
  import { t } from "../i18n";
  import { onMount } from "svelte";
  import {
    deleteSmartList,
    getSmartLists,
    getSmartListTracks,
    linkSmartList,
    saveSmartList,
    unlinkSmartList,
    type SmartList,
  } from "../ipc/lists";
  import type { TrackItem } from "../ipc/commands";
  import { BUTTON, DANGER, PRIMARY } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import { periodsOf, SMART_RULES, smartListName } from "../smartLists";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";
  import Segmented from "./Segmented.svelte";
  import Toggle from "./Toggle.svelte";
  import TrackList from "./TrackList.svelte";

  let lists = $state.raw<SmartList[]>([]);
  let openId = $state<string | null>(null);
  /// The list while its rule is being changed.
  let draft = $state<SmartList | null>(null);
  let tracks = $state.raw<TrackItem[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let confirmDelete = $state(false);

  const saved = $derived(lists.find((list) => list.id === openId) ?? null);
  const shown = $derived(draft ?? saved);
  const isNew = $derived(draft !== null && !saved);
  const playlist = $derived(spotifyStore.playlists.find((p) => p.id === saved?.playlistId));

  onMount(() => {
    void getSmartLists().then((found) => {
      lists = found;
      openId = found[0]?.id ?? null;
      if (!openId) loading = false;
    });
  });

  let asked = 0;
  async function load(list: SmartList) {
    const mine = ++asked;
    error = null;
    try {
      const found = await getSmartListTracks(list);
      if (mine === asked) tracks = found;
    } catch (err) {
      if (mine === asked) error = errorMessage(err);
    } finally {
      if (mine === asked) loading = false;
    }
  }

  // Another rule shows its songs at once. A new song on air means that the history has grown.
  let lastRule = "";
  $effect(() => {
    if (!shown) return;
    void spotifyStore.playback?.track?.uri;
    const { id, rule, period, likedOnly, limit } = shown;
    const now = [id, rule, period, likedOnly, limit].join();
    const sameRule = now === lastRule;
    lastRule = now;
    if (!sameRule) loading = true;
    const list = $state.snapshot(shown);
    // The song before gets its last seconds first.
    const wait = setTimeout(() => void load(list), sameRule ? 2_000 : 0);
    return () => clearTimeout(wait);
  });

  function open(id: string) {
    openId = id;
    draft = null;
    confirmDelete = false;
    tracks = [];
  }

  function create() {
    openId = null;
    confirmDelete = false;
    draft = { id: crypto.randomUUID(), name: "", rule: "mostPlayed", period: "days30", likedOnly: false, limit: 50 };
  }

  function setRule(rule: SmartList["rule"]) {
    if (!draft) return;
    const periods = periodsOf(rule);
    const period = periods.some((p) => p.value === draft?.period) ? draft.period : periods[1].value;
    draft = { ...draft, rule, period };
  }

  async function attempt(action: () => Promise<void>) {
    busy = true;
    try {
      await action();
    } catch (err) {
      spotifyStore.showToast(errorMessage(err));
    } finally {
      busy = false;
    }
  }

  const save = () =>
    attempt(async () => {
      if (!draft) return;
      const list = $state.snapshot(draft);
      lists = await saveSmartList(list);
      openId = list.id;
      draft = null;
    });

  const remove = () =>
    attempt(async () => {
      if (!saved) return;
      if (!confirmDelete) {
        confirmDelete = true;
        return;
      }
      lists = await deleteSmartList(saved.id);
      open(lists[0]?.id ?? "");
    });

  const link = () =>
    attempt(async () => {
      if (!saved) return;
      const made = await linkSmartList(saved.id, smartListName(saved));
      lists = made.lists;
      spotifyStore.addPlaylistToList(made.playlist);
      spotifyStore.showToast(t("\"{0}\" Spotify listelerine eklendi", made.playlist.name));
    });

  const unlink = () =>
    attempt(async () => {
      if (saved) lists = await unlinkSmartList(saved.id);
    });

  function playAll() {
    if (tracks.length > 0) void spotifyStore.playTrack(tracks[0], undefined, 0, tracks);
  }
</script>

<div class="flex min-h-0 flex-1 flex-col">
  <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
    <div>
      <h1 class="text-2xl font-bold tracking-tight text-[#eceef2]">{t("Akıllı Listeler")}</h1>
      <p class="mt-0.5 text-xs text-[#7d828e]">
        {t("Bu bilgisayardaki dinleme geçmişine göre kendiliğinden güncellenir.")}
      </p>
    </div>
    <button type="button" onclick={create} class="{BUTTON} inline-flex items-center gap-1.5">
      <Icon name="plus" size={13} />
      <span>{t("Yeni kural")}</span>
    </button>
  </div>

  {#if lists.length > 0 || draft}
    <div class="mb-4 flex flex-wrap gap-1.5">
      {#each lists as list (list.id)}
        {@const active = list.id === openId}
        <button
          type="button"
          aria-pressed={active}
          onclick={() => open(list.id)}
          class="rounded-xl px-3 py-1.5 text-xs font-medium transition-colors {active
            ? 'bg-[#38d9e8]/18 text-[#5eead4] ring-1 ring-[#38d9e8]/40'
            : 'bg-white/[0.04] text-[#989da8] hover:bg-white/[0.08] hover:text-white'}"
        >
          {smartListName(list)}
        </button>
      {/each}
    </div>
  {/if}

  {#if shown}
    {#if draft}
      <div class="mb-4 space-y-3 rounded-2xl bg-white/[0.03] p-4 text-[12.5px]">
        <input
          type="text"
          maxlength="100"
          bind:value={draft.name}
          aria-label={t("Listenin adı")}
          placeholder={smartListName({ ...draft, name: "" })}
          class="w-full rounded-xl bg-[#131418] px-3 py-2 text-[13px] text-[#eceef2] placeholder-[#656a75] ring-1 ring-white/[0.06] outline-none focus:ring-white/[0.16]"
        />
        <div class="flex flex-wrap items-center gap-x-4 gap-y-3">
          <Segmented label={t("Kural")} value={draft.rule} options={SMART_RULES} onSelect={setRule} />
          <Segmented
            label={t("Süre")}
            value={draft.period}
            options={periodsOf(draft.rule)}
            onSelect={(period) => draft && (draft = { ...draft, period })}
          />
          <Segmented
            label={t("En çok kaç şarkı?")}
            value={draft.limit}
            options={[25, 50, 100, 200].map((value) => ({ value, label: t("{0} şarkı", value) }))}
            onSelect={(limit) => draft && (draft = { ...draft, limit })}
          />
          {#if draft.rule !== "forgotten"}
            <div class="flex items-center gap-2.5 text-[#b7bcc6]">
              <Toggle
                checked={draft.likedOnly}
                label={t("Yalnızca beğendiklerim")}
                onToggle={() => draft && (draft = { ...draft, likedOnly: !draft.likedOnly })}
              />
              <span>{t("Yalnızca beğendiklerim")}</span>
            </div>
          {/if}
        </div>
        <div class="flex justify-end gap-2">
          <button type="button" onclick={() => (isNew ? open(lists[0]?.id ?? "") : (draft = null))} class={BUTTON}>
            {t("Vazgeç")}
          </button>
          <button type="button" disabled={busy} onclick={() => void save()} class={PRIMARY}>{t("Kaydet")}</button>
        </div>
      </div>
    {:else if saved}
      <div class="mb-3 flex flex-wrap items-center gap-2">
        <button type="button" disabled={tracks.length === 0} onclick={playAll} class="{PRIMARY} inline-flex items-center gap-1.5">
          <Icon name="play" size={12} />
          <span>{t("Çal")}</span>
        </button>
        <button type="button" onclick={() => (draft = { ...saved })} class={BUTTON}>{t("Kuralı değiştir")}</button>
        {#if !saved.playlistId}
          <button type="button" disabled={busy} onclick={() => void link()} class={BUTTON}>
            {busy ? t("Yazılıyor...") : t("Spotify'a da yaz")}
          </button>
        {/if}
        <button
          type="button"
          disabled={busy}
          onclick={() => void remove()}
          onblur={() => (confirmDelete = false)}
          class={confirmDelete ? DANGER : BUTTON}
        >
          {confirmDelete ? t("Silmeyi onayla") : t("Sil")}
        </button>
        {#if saved.playlistId}
          <p class="basis-full text-[11.5px] text-[#787d89]">
            {#if playlist || spotifyStore.playlists.length === 0}
              {t("Spotify'daki \"{0}\" listesine saatte bir yazılır. O listeye elle eklediğin şarkılar çıkar.", playlist?.name ?? smartListName(saved))}
            {:else}
              {t("Yazıldığı liste artık kitaplığında yok.")}
            {/if}
            <button
              type="button"
              disabled={busy}
              onclick={() => void unlink()}
              class="font-medium text-[#8e939f] underline-offset-2 hover:text-[#eceef2] hover:underline"
            >
              {t("Yazmayı bırak")}
            </button>
          </p>
        {/if}
      </div>
    {/if}

    <TrackList
      {tracks}
      playAsShown
      emptyText={loading
        ? t("Şarkılar seçiliyor...")
        : t("Bu kurala uyan şarkı henüz yok. Spox'ta dinledikçe burası dolar.")}
      errorText={error}
      onRetry={() => shown && void load($state.snapshot(shown))}
    />
  {:else if !loading}
    <p class="py-10 text-center text-[12.5px] text-[#8e939f]">
      {t("Bir kural ekle, listeyi dinleme geçmişin doldursun.")}
    </p>
  {/if}
</div>
