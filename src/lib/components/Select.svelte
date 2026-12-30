<script lang="ts" generics="T extends string">
  import { tick } from "svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    value: T | undefined;
    options: readonly { value: T; label: string; lang?: string }[];
    label: string;
    class?: string;
    onSelect: (value: T) => void;
  }

  let { value, options, label, class: className = "", onSelect }: Props = $props();

  const MOST = 280;

  let open = $state(false);
  let above = $state(false);
  let root = $state<HTMLElement | null>(null);
  let button = $state<HTMLButtonElement | null>(null);
  let list = $state<HTMLElement | null>(null);

  const chosen = $derived(options.find((option) => option.value === value));

  async function show() {
    const rect = button?.getBoundingClientRect();
    const wanted = Math.min(MOST, options.length * 34 + 12);
    above = !!rect && innerHeight - rect.bottom < wanted + 16 && rect.top > innerHeight - rect.bottom;
    open = true;
    await tick();
    const item = list?.querySelector<HTMLElement>("[aria-selected=true]") ?? list?.querySelector("button");
    item?.focus({ preventScroll: true });
    if (list && item) list.scrollTop = item.offsetTop - list.clientHeight / 2;
  }

  function hide() {
    open = false;
    button?.focus({ preventScroll: true });
  }

  function onKey(e: KeyboardEvent) {
    if (!open) {
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      void show();
    } else if (e.key === "Escape") hide();
    else if (e.key === "Tab") return void (open = false);
    else {
      const items = [...(list?.querySelectorAll("button") ?? [])];
      const at = items.indexOf(document.activeElement as HTMLButtonElement);
      if (e.key === "ArrowDown") items[Math.min(items.length - 1, at + 1)]?.focus();
      else if (e.key === "ArrowUp") items[Math.max(0, at - 1)]?.focus();
      else if (e.key === "Home") items[0]?.focus();
      else if (e.key === "End") items.at(-1)?.focus();
      else return;
    }
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<svelte:window
  onpointerdown={(e) => {
    if (open && !root?.contains(e.target as Node)) open = false;
  }}
/>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div bind:this={root} class="relative {className}" onkeydown={onKey}>
  <button
    type="button"
    bind:this={button}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-label="{label}: {chosen?.label ?? ''}"
    onclick={() => (open ? hide() : void show())}
    class="flex w-full items-center justify-between gap-3 rounded-xl bg-white/[0.06] px-3.5 py-2 text-[12.5px] font-medium text-ink transition-colors hover:bg-white/[0.1]"
  >
    <span dir="auto" class="truncate">{chosen?.label ?? ""}</span>
    <Icon name="chevron-down" size={13} class="shrink-0 text-mid transition-transform duration-200 {open ? 'rotate-180' : ''}" />
  </button>
  {#if open}
    <div
      bind:this={list}
      role="listbox"
      aria-label={label}
      style="max-height: {MOST}px"
      class="spox-pop-enter no-scrollbar absolute end-0 z-50 w-max max-w-80 min-w-full overflow-y-auto rounded-2xl bg-raised p-1.5 shadow-[0_18px_50px_rgba(0,0,0,0.45)] ring-1 ring-white/[0.08] {above
        ? 'bottom-full mb-2'
        : 'top-full mt-2'}"
    >
      {#each options as option (option.value)}
        {@const on = option.value === value}
        <button
          type="button"
          role="option"
          aria-selected={on}
          lang={option.lang}
          tabindex="-1"
          onclick={() => {
            hide();
            if (!on) onSelect(option.value);
          }}
          class="flex h-[34px] w-full items-center justify-between gap-6 rounded-[10px] px-3 text-start text-[12.5px] transition-colors outline-none hover:bg-white/[0.08] focus-visible:bg-white/[0.08] {on
            ? 'font-semibold text-ink'
            : 'text-soft'}"
        >
          <span dir="auto" class="truncate">{option.label}</span>
          {#if on}<Icon name="check" size={13} class="shrink-0 text-accent-soft" />{/if}
        </button>
      {/each}
    </div>
  {/if}
</div>
