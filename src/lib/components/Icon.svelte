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
    | "refresh"
    | "logout"
    | "music"
    | "swap"
    | "copy"
    | "mini"
    | "maximize"
    | "podcast"
    | "queue"
    | "win-min"
    | "win-max"
    | "win-restore";

  interface Props {
    name: IconName;
    size?: number;
    class?: string;
  }

  let { name, size = 15, class: className = "" }: Props = $props();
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
  class={className}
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
    <rect x="14" y="10" width="7" height="10" rx="1.5" fill="#1a1c20" />
  {:else if name === "command"}
    <path d="M18 3a3 3 0 0 0-3 3v12a3 3 0 0 0 3 3 3 3 0 0 0 3-3 3 3 0 0 0-3-3H6a3 3 0 0 0-3 3 3 3 0 0 0 3 3 3 3 0 0 0 3-3V6a3 3 0 0 0-3-3 3 3 0 0 0-3 3 3 3 0 0 0 3 3h12a3 3 0 0 0 3-3 3 3 0 0 0-3-3Z" />
  {:else if name === "check"}
    <path d="m5 12.5 4.5 4.5L19 7.5" />
  {:else if name === "chevron-down"}
    <path d="m6 9 6 6 6-6" />
  {:else if name === "refresh"}
    <path d="M20 11a8 8 0 1 0 2 5.3" />
    <path d="M20 4v7h-7" />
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
  {/if}
</svg>
