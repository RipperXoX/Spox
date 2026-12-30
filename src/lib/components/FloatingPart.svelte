<script lang="ts">
  import { t } from "../i18n";
  import { look, type PanelId } from "../stores/look.svelte";
  import PartPanel from "./PartPanel.svelte";

  let { id }: { id: PanelId } = $props();

  const box = $derived(look.floats[id] ?? look.fit({ x: 80, y: 80, width: 340, height: 440 }));

  function startResize(press: PointerEvent) {
    press.preventDefault();
    const start = { ...box };
    const sized = (e: PointerEvent) => ({
      ...start,
      width: Math.min(start.width + e.clientX - press.clientX, innerWidth - start.x - 8),
      height: Math.min(start.height + e.clientY - press.clientY, innerHeight - start.y - 8),
    });
    const onMove = (e: PointerEvent) => look.setFloat(id, sized(e), false);
    const onUp = () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      look.setFloat(id, box, true);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }
</script>

<svelte:window onresize={() => look.setFloat(id, box, false)} />

<div
  class="fixed z-30 flex rounded-2xl shadow-[0_24px_70px_rgba(0,0,0,0.45)] ring-1 ring-white/[0.09]"
  style="left: {box.x}px; top: {box.y}px; width: {box.width}px; height: {box.height}px;"
>
  <PartPanel {id} floating />
  <div
    role="presentation"
    onpointerdown={startResize}
    title={t("Boyutlandır")}
    class="absolute right-0 bottom-0 h-5 w-5 cursor-nwse-resize"
  ></div>
</div>
