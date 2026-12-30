<script lang="ts">
  import type { Snippet } from "svelte";
  import { onward, t } from "../i18n";
  import Icon from "./Icon.svelte";

  /** A row of small buttons that can be moved with the wheel, the arrows, or by dragging it. */
  let { label, children }: { label: string; children: Snippet } = $props();

  const DRAG_START_PX = 5;

  let row = $state<HTMLElement | null>(null);
  let content = $state<HTMLElement | null>(null);
  let before = $state(false);
  let after = $state(false);
  let dragged = false;

  function look() {
    if (!row) return;
    // It counts below zero where the row begins at the right.
    const from = row.scrollLeft * onward;
    before = from > 1;
    after = from + row.clientWidth < row.scrollWidth - 1;
  }

  $effect(() => {
    if (!row || !content) return;
    const sizes = new ResizeObserver(look);
    sizes.observe(row);
    sizes.observe(content);
    return () => sizes.disconnect();
  });

  function step(direction: -1 | 1) {
    row?.scrollBy({ left: direction * onward * row.clientWidth * 0.7, behavior: "smooth" });
  }

  function onWheel(e: WheelEvent) {
    if (!row || (!before && !after) || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
    e.preventDefault();
    row.scrollLeft += e.deltaY * onward;
  }

  function onPointerDown(press: PointerEvent) {
    dragged = false;
    if (press.button !== 0 || press.pointerType === "touch" || !row) return;
    const from = row.scrollLeft;
    const onMove = (e: PointerEvent) => {
      const way = e.clientX - press.clientX;
      if (Math.abs(way) >= DRAG_START_PX) dragged = true;
      if (dragged && row) row.scrollLeft = from - way;
    };
    const end = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      window.removeEventListener("blur", end);
      // After the click that may follow.
      setTimeout(() => (dragged = false));
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    window.addEventListener("blur", end);
  }

  /// Letting go after dragging does not press the button under the pointer.
  function onClick(e: MouseEvent) {
    if (!dragged) return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<div class="relative shrink-0">
  <div
    bind:this={row}
    role="group"
    aria-label={label}
    onscroll={look}
    onwheel={onWheel}
    onpointerdown={onPointerDown}
    onclickcapture={onClick}
    ondragstart={(e) => e.preventDefault()}
    class="spox-chip-row no-scrollbar overflow-x-auto select-none"
    class:before
    class:after
  >
    <div bind:this={content} class="flex w-max gap-2">{@render children()}</div>
  </div>
  {#if before}
    <button type="button" class="arrow start-0" onclick={() => step(-1)} aria-label={t("Sola kaydır")}>
      <Icon name="chevron-left" size={14} />
    </button>
  {/if}
  {#if after}
    <button type="button" class="arrow end-0" onclick={() => step(1)} aria-label={t("Sağa kaydır")}>
      <Icon name="chevron-right" size={14} />
    </button>
  {/if}
</div>

<style>
  .spox-chip-row {
    --left: 0px;
    --right: 0px;
    mask-image: linear-gradient(
      to right,
      transparent calc(var(--left) * 0.55),
      black var(--left),
      black calc(100% - var(--right)),
      transparent calc(100% - var(--right) * 0.55)
    );
  }

  .before {
    --left: 60px;
  }

  .after {
    --right: 60px;
  }

  :global([dir="rtl"]) .before {
    --left: 0px;
    --right: 60px;
  }

  :global([dir="rtl"]) .after {
    --left: 60px;
  }

  :global([dir="rtl"]) .after:not(.before) {
    --right: 0px;
  }

  .arrow {
    position: absolute;
    top: 50%;
    display: flex;
    height: 28px;
    width: 28px;
    translate: 0 -50%;
    align-items: center;
    justify-content: center;
    border-radius: 9999px;
    background: rgba(255, 255, 255, 0.1);
    color: #fff;
    transition: background-color 150ms;
  }

  .arrow:hover {
    background: rgba(255, 255, 255, 0.2);
  }
</style>
