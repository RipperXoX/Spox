/** The pointer has to go this far before a press becomes a drag. */
const DRAG_START_PX = 5;
const SCROLL_EDGE_PX = 32;
const SCROLL_STEP_PX = 9;

export interface DragSteps {
  /** The list that scrolls while something is held at its upper or lower edge. */
  list: () => HTMLElement | null;
  start: () => void;
  /** Also called when the list has scrolled under a pointer that stands still. */
  move: (pointer: { x: number; y: number }) => void;
  /** `keep` is false when the user gave up, with Escape for example. Never called without `start`. */
  end: (keep: boolean) => void;
}

/** Follows a press on a row until it is let go. */
export function followDrag(press: PointerEvent, steps: DragSteps) {
  let dragging = false;
  let scrollFrame = 0;
  let pointer = { x: press.clientX, y: press.clientY };

  const scrollAtEdges = () => {
    const list = steps.list();
    if (!dragging) return;
    if (list) {
      const box = list.getBoundingClientRect();
      const before = list.scrollTop;
      if (pointer.y < box.top + SCROLL_EDGE_PX) list.scrollTop -= SCROLL_STEP_PX;
      else if (pointer.y > box.bottom - SCROLL_EDGE_PX) list.scrollTop += SCROLL_STEP_PX;
      if (list.scrollTop !== before) steps.move(pointer);
    }
    scrollFrame = requestAnimationFrame(scrollAtEdges);
  };

  const onMove = (e: PointerEvent) => {
    if (!dragging) {
      if (Math.hypot(e.clientX - press.clientX, e.clientY - press.clientY) < DRAG_START_PX) return;
      dragging = true;
      steps.start();
      scrollFrame = requestAnimationFrame(scrollAtEdges);
    }
    pointer = { x: e.clientX, y: e.clientY };
    steps.move(pointer);
  };

  const end = (keep: boolean) => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onCancel);
    window.removeEventListener("blur", onCancel);
    window.removeEventListener("keydown", onKey, true);
    cancelAnimationFrame(scrollFrame);
    if (!dragging) return;
    dragging = false;
    steps.end(keep);
  };
  const onUp = () => end(true);
  const onCancel = () => end(false);
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== "Escape" || !dragging) return;
    e.preventDefault();
    e.stopPropagation();
    end(false);
  };

  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  window.addEventListener("pointercancel", onCancel);
  window.addEventListener("blur", onCancel);
  window.addEventListener("keydown", onKey, true);
}
