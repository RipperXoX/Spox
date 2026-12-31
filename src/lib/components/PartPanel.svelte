<script lang="ts">
  import { t } from "../i18n";
  import { carryPart } from "../partDrag.svelte";
  import { look, PART_NAMES, type PanelId } from "../stores/look.svelte";
  import FriendActivityPanel from "./FriendActivityPanel.svelte";
  import Icon from "./Icon.svelte";
  import LyricsView from "./LyricsView.svelte";
  import JamMenu from "./JamMenu.svelte";
  import PrivateButton from "./PrivateButton.svelte";
  import NowPlayingInfoPanel from "./NowPlayingInfoPanel.svelte";
  import PartMenu from "./PartMenu.svelte";
  import QueuePanel from "./QueuePanel.svelte";

  interface Props {
    id: PanelId;
    /** Low and wide: what is inside goes on to the side. */
    strip?: boolean;
    floating?: boolean;
  }

  let { id, strip = false, floating = false }: Props = $props();
</script>

{#if id === "lyrics"}
  <!-- Nothing but the lyrics. What moves and closes them comes with their own tools. -->
  <section data-part={id} class="spox-page spox-panel-enter flex min-h-0 min-w-0 flex-1 overflow-hidden rounded-2xl {floating ? 'bg-raised' : 'bg-card'}">
    <LyricsView panel />
  </section>
{:else}
  <section
    data-part={id}
    class="spox-page spox-panel-enter flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-2xl {floating
      ? 'bg-raised'
      : 'bg-panel'} {strip ? 'px-4 pt-2 pb-3' : 'px-5 pt-3 pb-5 @max-[250px]/part:px-3 @max-[250px]/part:pb-3'}"
  >
    <div class="mb-2 flex h-8 shrink-0 items-center gap-1">
      <div
        role="presentation"
        onpointerdown={(e) => carryPart(e, id)}
        title={t("Taşımak için sürükle")}
        class="group -ms-2 flex h-full min-w-0 flex-1 cursor-grab items-center gap-1 active:cursor-grabbing"
      >
        <Icon name="grip" size={13} class="shrink-0 text-faint opacity-50 transition-opacity group-hover:opacity-100" />
        <h2 dir="auto" class="truncate text-[13px] font-semibold text-ink">{PART_NAMES[id]}</h2>
      </div>
      {#if id === "friends"}<JamMenu /><span class="flex @max-[250px]/part:hidden"><PrivateButton size={24} /></span>{/if}
      <PartMenu part={id} />
      <button
        type="button"
        onclick={() => look.hide(id)}
        class="-me-1.5 flex h-7 w-7 items-center justify-center rounded-lg text-muted transition-colors hover:bg-white/[0.07] hover:text-white"
        aria-label={t("Kapat")}
        title={t("Kapat")}
      >
        <Icon name="close" size={13} />
      </button>
    </div>
    {#if id === "queue"}
      <QueuePanel {strip} />
    {:else if id === "friends"}
      <FriendActivityPanel {strip} />
    {:else}
      <NowPlayingInfoPanel {strip} />
    {/if}
  </section>
{/if}
