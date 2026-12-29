<script lang="ts">
  import { t } from "../i18n";
  import { tick, untrack } from "svelte";
  import { BUTTON, DANGER, PRIMARY } from "../buttonStyles";
  import { errorMessage } from "../errorMessage";
  import { blends, MOST_MEMBERS } from "../stores/blends.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    playlistId: string;
    name: string;
    ownerName: string | undefined;
  }

  let { playlistId, name, ownerName }: Props = $props();

  let busy = $state(false);
  let leaving = $state(false);
  let newName = $state<string | null>(null);
  let nameEl = $state<HTMLInputElement | null>(null);

  $effect(() => {
    const [id, owner] = [playlistId, ownerName];
    // Reads what it also writes, so it must not run again by itself.
    untrack(() => void blends.look(id, owner));
  });

  const blend = $derived(blends.of(playlistId));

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

  function askName() {
    newName = name;
    void tick().then(() => nameEl?.select());
  }

  const rename = () =>
    attempt(async () => {
      const wanted = newName?.trim();
      if (wanted && wanted !== name) await blends.rename(playlistId, wanted);
      newName = null;
    });
</script>

{#if blend}
  <section
    aria-label="Blend"
    class="mb-4 flex shrink-0 flex-wrap items-center gap-x-4 gap-y-3 rounded-2xl bg-white/[0.05] px-4 py-3"
  >
    <span class="flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-accent/15 text-accent-soft">
      <Icon name="users" size={17} />
    </span>
    <div class="min-w-0 flex-1 basis-36">
      <div class="text-[13.5px] font-semibold text-ink">
        {blend.taste?.title ?? t("{0} kişilik Blend", blend.members.length)}
      </div>
      <div class="mt-0.5 text-xs leading-snug text-dim">
        {blend.taste?.detail || t("Her gün yenilenir")}
      </div>
    </div>
    {#if newName !== null}
      <form
        class="flex min-w-0 flex-wrap items-center gap-1.5"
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
            if (e.key === "Escape") newName = null;
          }}
          class="w-52 rounded-xl bg-panel px-3 py-1.5 text-xs text-ink ring-1 ring-white/[0.1] outline-none focus:ring-white/25"
        />
        <button type="submit" disabled={busy || !newName.trim()} class={PRIMARY}>{t("Kaydet")}</button>
        <button type="button" class={BUTTON} onclick={() => (newName = null)}>{t("Vazgeç")}</button>
      </form>
    {:else if leaving}
      <div class="flex flex-wrap items-center gap-1.5">
        <span class="mr-1 text-xs text-soft">{t("Blend'den ayrılmak istiyor musun?")}</span>
        <button type="button" disabled={busy} class={DANGER} onclick={() => attempt(() => blends.leave(playlistId))}>
          {t("Ayrıl")}
        </button>
        <button type="button" class={BUTTON} onclick={() => (leaving = false)}>{t("Vazgeç")}</button>
      </div>
    {:else}
      <div class="flex flex-wrap items-center gap-1.5">
        {#if blend.inviteLink && blend.members.length < MOST_MEMBERS}
          <button
            type="button"
            class={PRIMARY}
            onclick={() => void spotifyStore.copyShareLink(blend.inviteLink!, t("Blend daveti"))}
          >
            {t("Davet et")}
          </button>
        {/if}
        <button type="button" class={BUTTON} onclick={askName}>{t("Adını değiştir")}</button>
        <button type="button" class={BUTTON} onclick={() => (leaving = true)}>{t("Ayrıl")}</button>
      </div>
    {/if}
  </section>
{/if}
