import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isTauriRuntime } from "./ipc/commands";

/** Nobody can see this window: it is minimized, or behind others. Nothing has to move then. */
export const sight = $state({ hidden: false });

/** Call it once for each window. */
export function followSight() {
  if (!isTauriRuntime()) return;
  const own = getCurrentWindow().label;
  void listen<{ window: string; hidden: boolean }>("spox://sight", ({ payload }) => {
    if (payload.window !== own) return;
    sight.hidden = payload.hidden;
    document.documentElement.classList.toggle("is-out-of-sight", payload.hidden);
  });
}
