<script lang="ts">
  export type IconName =
    | "home"
    | "heart"
    | "search"
    | "settings"
    | "plus"
    | "close"
    | "pin"
    | "split"
    | "leaf"
    | "play"
    | "pause"
    | "prev"
    | "next"
    | "volume"
    | "device"
    | "command"
    | "check"
    | "chevron-down"
    | "chevron-left"
    | "chevron-right"
    | "refresh"
    | "logout"
    | "music"
    | "swap"
    | "arrange"
    | "grip"
    | "sparkles"
    | "copy"
    | "mini"
    | "maximize"
    | "podcast"
    | "folder"
    | "folder-plus"
    | "queue"
    | "win-min"
    | "win-max"
    | "win-restore"
    | "shuffle"
    | "repeat"
    | "repeat-one"
    | "volume-mute"
    | "heart-filled"
    | "more"
    | "link"
    | "list-plus"
    | "lyrics"
    | "info"
    | "waves"
    | "disc"
    | "activity"
    | "user"
    | "users"
    | "bell"
    | "download"
    | "image"
    | "block"
    | "alarm"
    | "eye-off";

  interface Props {
    name: IconName;
    size?: number;
    class?: string;
  }

  let { name, size = 15, class: className = "" }: Props = $props();

  /** They say where something is, so they turn around in Arabic. */
  const sided = $derived(name === "chevron-left" || name === "chevron-right" || name === "list-plus" || name === "queue");
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.7"
  stroke-linecap="round"
  stroke-linejoin="round"
  class="{sided ? 'spox-sided' : ''} {className}"
  aria-hidden="true"
>
  {#if name === "home"}
    <path d="M3 10.5 12 3l9 7.5" />
    <path d="M5.5 9.5V20a1 1 0 0 0 1 1h11a1 1 0 0 0 1-1V9.5" />
  {:else if name === "heart"}
    <path d="M12 20.5s-7.5-4.8-9.2-9.1C1.7 8.4 3.5 5 6.9 5c1.9 0 3.4 1 5.1 2.8C13.7 6 15.2 5 17.1 5c3.4 0 5.2 3.4 4.1 6.4-1.7 4.3-9.2 9.1-9.2 9.1Z" />
  {:else if name === "search"}
    <circle cx="11" cy="11" r="7" />
    <path d="m20 20-3.8-3.8" />
  {:else if name === "settings"}
    <circle cx="12" cy="12" r="3" />
    <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51h.01a1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z" />
  {:else if name === "plus"}
    <path d="M12 5v14M5 12h14" />
  {:else if name === "close"}
    <path d="M18 6 6 18M6 6l12 12" />
  {:else if name === "pin"}
    <path d="M12 17v5M9 4h6l-1 6 3 3H7l3-3-1-6Z" />
  {:else if name === "split"}
    <rect x="3" y="4" width="18" height="16" rx="2.5" />
    <path d="M12 4v16" />
  {:else if name === "leaf"}
    <path d="M19 5c-7 0-12 4-13 11 4 2 10 0 12-5 1-2.5 1-4.5 1-6Z" />
    <path d="M6 16c-1.5 1.5-2 3-2 3" />
  {:else if name === "play"}
    <path d="M7.5 5.5 18.5 12l-11 6.5V5.5Z" fill="currentColor" stroke="none" />
  {:else if name === "pause"}
    <rect x="6.5" y="5" width="4" height="14" rx="1" fill="currentColor" stroke="none" />
    <rect x="13.5" y="5" width="4" height="14" rx="1" fill="currentColor" stroke="none" />
  {:else if name === "prev"}
    <path d="M6 6v12" />
    <path d="M18 6.5 9.5 12l8.5 5.5V6.5Z" fill="currentColor" stroke="none" />
  {:else if name === "next"}
    <path d="M18 6v12" />
    <path d="M6 6.5 14.5 12 6 17.5V6.5Z" fill="currentColor" stroke="none" />
  {:else if name === "volume"}
    <path d="M11 5 6 9H3v6h3l5 4V5Z" />
    <path d="M15.5 8.5a5 5 0 0 1 0 7" />
    <path d="M18.5 6a8.5 8.5 0 0 1 0 12" />
  {:else if name === "device"}
    <rect x="3" y="4" width="14" height="10" rx="2" />
    <path d="M7 18h6" />
    <rect x="14" y="10" width="7" height="10" rx="1.5" fill="none" />
  {:else if name === "command"}
    <path d="M18 3a3 3 0 0 0-3 3v12a3 3 0 0 0 3 3 3 3 0 0 0 3-3 3 3 0 0 0-3-3H6a3 3 0 0 0-3 3 3 3 0 0 0 3 3 3 3 0 0 0 3-3V6a3 3 0 0 0-3-3 3 3 0 0 0-3 3 3 3 0 0 0 3 3h12a3 3 0 0 0 3-3 3 3 0 0 0-3-3Z" />
  {:else if name === "check"}
    <path d="m5 12.5 4.5 4.5L19 7.5" />
  {:else if name === "chevron-down"}
    <path d="m6 9 6 6 6-6" />
  {:else if name === "bell"}
    <path d="M18 8a6 6 0 0 0-12 0c0 7-3 9-3 9h18s-3-2-3-9" />
    <path d="M13.73 21a2 2 0 0 1-3.46 0" />
  {:else if name === "chevron-left"}
    <path d="m15 18-6-6 6-6" />
  {:else if name === "chevron-right"}
    <path d="m9 18 6-6-6-6" />
  {:else if name === "refresh"}
    <path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.93 1 6.74 2.74L21 8" />
    <path d="M21 3v5h-5" />
  {:else if name === "logout"}
    <path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4" />
    <path d="M16 17l5-5-5-5" />
    <path d="M21 12H9" />
  {:else if name === "music"}
    <path d="M9 18V5l12-2v13" />
    <circle cx="6" cy="18" r="3" />
    <circle cx="18" cy="16" r="3" />
  {:else if name === "swap"}
    <path d="M7 16V4m0 0L3.5 7.5M7 4l3.5 3.5" />
    <path d="M17 8v12m0 0 3.5-3.5M17 20l-3.5-3.5" />
  {:else if name === "arrange"}
    <rect x="3.5" y="4.5" width="17" height="15" rx="2.5" />
    <path d="M9 4.5v15M9 14h11.5" />
  {:else if name === "grip"}
    {#each [6, 12, 18] as y (y)}
      <circle cx="9" cy={y} r="1.4" fill="currentColor" stroke="none" />
      <circle cx="15" cy={y} r="1.4" fill="currentColor" stroke="none" />
    {/each}
  {:else if name === "sparkles"}
    <path d="M11 4.5 12.8 9.2 17.5 11l-4.7 1.8L11 17.5l-1.8-4.7L4.5 11l4.7-1.8z" />
    <path d="M18.5 15.5v4M16.5 17.5h4" />
  {:else if name === "copy"}
    <rect x="9" y="9" width="11" height="11" rx="2" />
    <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" />
  {:else if name === "mini"}
    <rect x="3" y="4" width="18" height="16" rx="2.5" />
    <rect x="12" y="12" width="7" height="5" rx="1" />
  {:else if name === "maximize"}
    <path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7" />
  {:else if name === "podcast"}
    <circle cx="12" cy="11" r="2" />
    <path d="M8.5 14.5a5 5 0 1 1 7 0" />
    <path d="M5.5 17.5a9 9 0 1 1 13 0" />
    <path d="M12 13v8" />
  {:else if name === "queue"}
    <path d="M4 6h16M4 12h11M4 18h7" />
    <path d="m16 14 5 3-5 3v-6Z" fill="currentColor" stroke="none" />
  {:else if name === "win-min"}
    <path d="M5 12h14" />
  {:else if name === "win-max"}
    <rect x="5" y="5" width="14" height="14" rx="2" />
  {:else if name === "win-restore"}
    <rect x="4.5" y="7.5" width="11.5" height="11.5" rx="1.8" />
    <path d="M8 7.5V6a1.8 1.8 0 0 1 1.8-1.8H18A1.8 1.8 0 0 1 19.8 6v8.2A1.8 1.8 0 0 1 18 16h-2" />
  {:else if name === "shuffle"}
    <path d="M16 3h5v5M4 20 21 3M21 16v5h-5M15 15l6 6M4 4l5 5" />
  {:else if name === "repeat"}
    <path d="m17 2 4 4-4 4" />
    <path d="M3 11V9a4 4 0 0 1 4-4h14" />
    <path d="m7 22-4-4 4-4" />
    <path d="M21 13v2a4 4 0 0 1-4 4H3" />
  {:else if name === "repeat-one"}
    <path d="m17 2 4 4-4 4" />
    <path d="M3 11V9a4 4 0 0 1 4-4h14" />
    <path d="m7 22-4-4 4-4" />
    <path d="M21 13v2a4 4 0 0 1-4 4H3" />
    <path d="M11 10h1v4" />
  {:else if name === "volume-mute"}
    <path d="M11 5 6 9H3v6h3l5 4V5Z" />
    <path d="m22 9-6 6M16 9l6 6" />
  {:else if name === "heart-filled"}
    <path d="M12 20.5s-7.5-4.8-9.2-9.1C1.7 8.4 3.5 5 6.9 5c1.9 0 3.4 1 5.1 2.8C13.7 6 15.2 5 17.1 5c3.4 0 5.2 3.4 4.1 6.4-1.7 4.3-9.2 9.1-9.2 9.1Z" fill="currentColor" stroke="none" />
  {:else if name === "more"}
    <circle cx="5" cy="12" r="1.5" fill="currentColor" stroke="none" />
    <circle cx="12" cy="12" r="1.5" fill="currentColor" stroke="none" />
    <circle cx="19" cy="12" r="1.5" fill="currentColor" stroke="none" />
  {:else if name === "link"}
    <path d="M10 13a5 5 0 0 0 7.5.5l2.5-2.5a5 5 0 0 0-7.1-7.1l-1.4 1.4" />
    <path d="M14 11a5 5 0 0 0-7.5-.5L4 13a5 5 0 0 0 7.1 7.1l1.4-1.4" />
  {:else if name === "list-plus"}
    <path d="M4 6h12M4 12h12M4 18h8M18 14v6M15 17h6" />
  {:else if name === "lyrics"}
    <path d="M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3Z" />
    <path d="M19 10v1a7 7 0 0 1-14 0v-1" />
    <path d="M12 18v3M8.5 21h7" />
  {:else if name === "info"}
    <circle cx="12" cy="12" r="9" />
    <path d="M12 16v-4M12 8h.01" />
  {:else if name === "waves"}
    <path d="M2 12c2-3 4-3 6 0s4 3 6 0 4-3 6 0" />
    <path d="M2 16.5c2-2 4-2 6 0s4 2 6 0 4-2 6 0" />
    <path d="M2 7.5c2-2 4-2 6 0s4 2 6 0 4-2 6 0" />
  {:else if name === "disc"}
    <circle cx="12" cy="12" r="9" />
    <circle cx="12" cy="12" r="2.5" />
  {:else if name === "activity"}
    <circle cx="12" cy="12" r="9" />
    <path d="M12 7v5l3.2 2" />
  {:else if name === "user"}
    <circle cx="12" cy="8" r="4" />
    <path d="M4 20a8 8 0 0 1 16 0" />
  {:else if name === "users"}
    <circle cx="9" cy="8" r="3.5" />
    <path d="M3 20a6.5 6.5 0 0 1 12 0" />
    <circle cx="17" cy="9" r="2.5" />
    <path d="M16.5 14.5a5 5 0 0 1 4.5 5.5" />
  {:else if name === "download"}
    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
    <polyline points="7 10 12 15 17 10" />
    <line x1="12" y1="15" x2="12" y2="3" />
  {:else if name === "folder"}
    <path d="M3 7a2 2 0 0 1 2-2h4l2 2.5h8a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
  {:else if name === "folder-plus"}
    <path d="M3 7a2 2 0 0 1 2-2h4l2 2.5h8a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />
    <path d="M12 10.8v5M9.5 13.3h5" />
  {:else if name === "image"}
    <rect x="3" y="4" width="18" height="16" rx="2.5" />
    <circle cx="8.5" cy="9.5" r="1.5" />
    <path d="m4 18 5.5-5.5 3.5 3.5 3-3 4.5 4.5" />
  {:else if name === "block"}
    <circle cx="12" cy="12" r="8.5" />
    <path d="m6 6 12 12" />
  {:else if name === "alarm"}
    <circle cx="12" cy="13" r="7.5" />
    <path d="M12 9v4l2.5 2M5 3.5 2.5 6M19 3.5 21.5 6" />
  {:else if name === "eye-off"}
    <path d="M10 5.3A9.6 9.6 0 0 1 12 5c5.5 0 9 5 9.5 7a13 13 0 0 1-2.6 3.9M6.4 6.9A13.3 13.3 0 0 0 2.5 12c.5 2 4 7 9.5 7a9.7 9.7 0 0 0 4.9-1.4M9.9 9.9a3 3 0 0 0 4.2 4.2M4 4l16 16" />
  {/if}
</svg>
