/** Songs that viewers buy with channel points on Kick. */

import { invoke } from "@tauri-apps/api/core";
import { isTauriRuntime } from "./commands";

export interface KickSettings {
  enabled: boolean;
  /** Straight into the queue, without asking. */
  auto: boolean;
  /** Channel points for a song. */
  cost: number;
}

export interface KickView {
  /** Whose account it is. */
  name: string | null;
  settings: KickSettings;
  error: string | null;
}

export async function getKick(): Promise<KickView> {
  if (isTauriRuntime()) return invoke("get_kick");
  return { name: null, settings: { enabled: false, auto: false, cost: 500 }, error: null };
}

/** Opens Kick in the browser and resolves once the user has allowed it there. */
export function connectKick(clientId: string, clientSecret: string): Promise<KickView> {
  return invoke("connect_kick", { clientId, clientSecret });
}

export function cancelKick(): Promise<void> {
  return invoke("cancel_kick");
}

export function setKick({ enabled, auto, cost }: KickSettings): Promise<KickView> {
  return invoke("set_kick", { enabled, auto, cost });
}

export function disconnectKick(): Promise<KickView> {
  return invoke("disconnect_kick");
}
