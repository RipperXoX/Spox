/** Songs and artists that are never played by themselves. */

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { isTauriRuntime } from "./commands";

export interface BlockedItem {
  /** Of a song or an artist. */
  uri: string;
  name: string;
  imageUrl: string | null;
}

export async function getBlocked(): Promise<BlockedItem[]> {
  return isTauriRuntime() ? invoke("get_blocked") : [];
}

export async function setBlocked(item: BlockedItem, blocked: boolean): Promise<void> {
  if (isTauriRuntime()) await invoke("set_blocked", { ...item, blocked });
}

export async function listenBlocked(onChange: (items: BlockedItem[]) => void): Promise<UnlistenFn> {
  return isTauriRuntime() ? listen<BlockedItem[]>("spox://blocked", (e) => onChange(e.payload)) : () => {};
}

/** With the name of the song that was passed over. */
export async function listenBlockedSkips(onSkip: (name: string) => void): Promise<UnlistenFn> {
  return isTauriRuntime() ? listen<string>("spox://blocked-skipped", (e) => onSkip(e.payload)) : () => {};
}
