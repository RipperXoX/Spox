<script lang="ts">
  import { t } from "../i18n";
  import { appState, type LayoutProfile } from "../stores/app.svelte";
  import { spotifyStore } from "../stores/spotify.svelte";
  import { END, look } from "../stores/look.svelte";
  import { tabsStore } from "../stores/tabs.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import SidebarPlaylists from "./SidebarPlaylists.svelte";

  let { onCreatePlaylist }: { onCreatePlaylist: () => void } = $props();

  const NAV_ICONS = {
    home: "home",
    foryou: "sparkles",
    library: "disc",
    liked: "heart",
    search: "search",
    downloads: "download",
    activity: "activity",
    podcasts: "podcast",
  } as const satisfies Record<string, IconName>;

  const layouts: { id: LayoutProfile; label: string }[] = [
    { id: "classic", label: t("Klasik") },
    { id: "compact", label: t("Kompakt") },
    { id: "zen", label: "Zen" },
  ];

  function startResize(e: MouseEvent) {
    e.preventDefault();
    const startX = e.clientX;
    const startW = appState.sidebarWidth;
    const onMove = (ev: MouseEvent) => appState.setSidebarWidth(startW + (ev.clientX - startX) * (look.sidebar === "left" ? 1 : -1));
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }
</script>

<div class="flex min-h-0 shrink-0 {look.sidebar === END ? 'flex-row-reverse' : ''}">
<aside
  data-tour="sidebar"
  data-part="sidebar"
  style={appState.layout === "compact" ? "" : `width: ${appState.sidebarWidth}px;`}
  class="flex shrink-0 flex-col rounded-2xl bg-panel p-2.5 {appState.layout === 'compact'
    ? 'w-[68px] items-center'
    : ''}"
>
  <!-- In a low window the pages scroll, so that the playlists keep some room. -->
  <nav
    class="flex w-full flex-col gap-0.5 {appState.layout === 'compact'
      ? 'no-scrollbar min-h-0 overflow-x-hidden overflow-y-auto'
      : 'shrink-0'}"
  >
    {#each [
      { id: "home", title: t("Ana Sayfa"), kind: "home" as const },
      ...(look.views.home === "simple" ? [{ id: "foryou", title: t("Sana Özel"), kind: "foryou" as const }] : []),
      { id: "library", title: t("Kitaplığın"), kind: "library" as const },
      { id: "liked", title: t("Beğenilenler"), kind: "liked" as const },
      { id: "search", title: t("Keşfet & Ara"), kind: "search" as const },
    ] as item (item.id)}
      {@const active = tabsStore.activeTabId === item.id}
      <button
        type="button"
        onclick={() => tabsStore.openTab({ id: item.id, title: item.title, kind: item.kind })}
        class="flex items-center gap-2.5 rounded-xl px-2.5 py-1.5 text-start text-[12.5px] transition-colors {active
          ? 'bg-white/[0.08] text-ink'
          : 'text-mid hover:bg-white/[0.04] hover:text-soft'} {appState.layout === 'compact'
          ? 'justify-center px-0'
          : ''}"
        title={item.title}
      >
        <Icon name={NAV_ICONS[item.kind]} size={15} class="shrink-0" />
        {#if appState.layout !== "compact"}
          <span dir="auto" class="truncate">{item.title}</span>
        {/if}
      </button>
    {/each}

    {#if appState.layout !== "compact"}
      <div class="mt-1 grid grid-cols-3 gap-1 rounded-xl bg-white/[0.025] p-1">
        {#each [
          { id: "downloads", title: t("İndirilenler"), kind: "downloads" as const },
          { id: "activity", title: t("Etkinlik"), kind: "activity" as const },
          { id: "podcasts", title: t("Podcastler"), kind: "podcasts" as const },
        ] as item (item.id)}
          {@const active = tabsStore.activeTabId === item.id}
          <button
            type="button"
            onclick={() => tabsStore.openTab({ id: item.id, title: item.title, kind: item.kind })}
            class="flex h-7 items-center justify-center rounded-lg transition-colors {active
              ? 'bg-white/[0.1] text-ink'
              : 'text-mid hover:bg-white/[0.05] hover:text-soft'}"
            title={item.title}
            aria-label={item.title}
          >
            <Icon name={NAV_ICONS[item.kind]} size={14} />
          </button>
        {/each}
      </div>
    {:else}
      {#each [
        { id: "downloads", title: t("İndirilenler"), kind: "downloads" as const },
        { id: "activity", title: t("Etkinlik"), kind: "activity" as const },
        { id: "podcasts", title: t("Podcastler"), kind: "podcasts" as const },
      ] as item (item.id)}
        {@const active = tabsStore.activeTabId === item.id}
        <button
          type="button"
          onclick={() => tabsStore.openTab({ id: item.id, title: item.title, kind: item.kind })}
          class="flex items-center justify-center rounded-xl px-0 py-1.5 transition-colors {active
            ? 'bg-white/[0.08] text-ink'
            : 'text-mid hover:bg-white/[0.04] hover:text-soft'}"
          title={item.title}
        >
          <Icon name={NAV_ICONS[item.kind]} size={15} class="shrink-0" />
        </button>
      {/each}
    {/if}
  </nav>

  {#if spotifyStore.isAuthenticated}
    <!-- Made anew, so that the rows do not stretch from one width to the other. -->
    {#key appState.layout === "compact"}
      <SidebarPlaylists compact={appState.layout === "compact"} {onCreatePlaylist} />
    {/key}
  {/if}

  {#if spotifyStore.isAuthenticated && appState.layout === "compact"}
    <button
      type="button"
      onclick={() => appState.setLayout("classic")}
      class="mt-2 flex h-8 w-10 shrink-0 items-center justify-center rounded-xl bg-page text-mid transition-colors hover:bg-raised hover:text-ink"
      title={t("Klasik kenar çubuğuna genişlet")}
      aria-label={t("Klasik kenar çubuğuna genişlet")}
    >
      <Icon name="chevron-right" size={14} />
    </button>
  {/if}

  {#if appState.layout !== "compact"}
    <div class="mt-auto shrink-0 pt-2">
      <div class="grid grid-cols-3 gap-0.5 rounded-xl bg-page p-0.5">
        {#each layouts as item (item.id)}
          <button
            type="button"
            onclick={() => appState.setLayout(item.id)}
            class="rounded-lg py-1 text-[11px] transition-colors {appState.layout === item.id
              ? 'bg-raised text-ink'
              : 'text-muted hover:text-soft'}"
          >
            {item.label}
          </button>
        {/each}
      </div>
    </div>
  {/if}
</aside>

{#if appState.layout !== "compact"}
  <button
    type="button"
    onmousedown={startResize}
    class="spox-gap w-2 shrink-0 cursor-col-resize bg-transparent transition-colors hover:bg-white/[0.06]"
    title={t("Kenar çubuğunu boyutlandır")}
    aria-label={t("Kenar çubuğunu boyutlandır")}
  ></button>
{:else}
  <div class="spox-gap w-2 shrink-0"></div>
{/if}
</div>
