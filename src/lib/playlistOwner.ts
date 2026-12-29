import { spotifyStore } from "./stores/spotify.svelte";

/** Spotify names the owner by id or by display name. */
export function isOwnPlaylist(ownerName?: string): boolean {
  const user = spotifyStore.user;
  if (!ownerName || !user) return false;
  return ownerName === user.id || ownerName === user.displayName;
}

/** The name to show. An id that is only letters and numbers tells the user nothing. */
export function ownerLabel(ownerName?: string): string {
  const user = spotifyStore.user;
  const name = ownerName === user?.id ? user?.displayName : ownerName;
  return name && !/^[a-z0-9]{20,}$/i.test(name) ? name : "";
}
