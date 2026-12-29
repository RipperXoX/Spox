/** Who did what in a Jam. Spotify tells who comes, goes and adds songs. Of everything else it only
 *  tells that a guest did it, so with several of them nobody is named. */

import type { Jam, JamMember, JamMusic } from "./ipc/together";

export type JamActKind =
  | "joined"
  | "left"
  | "added"
  | "started"
  | "paused"
  | "resumed"
  | "skipped"
  | "back"
  | "jumped"
  | "sorted"
  | "removed"
  | "mode";

export interface JamAct {
  key: number;
  at: number;
  kind: JamActKind;
  /** Null for a guest who is not known. */
  who: JamMember | null;
  song: string | null;
}

const COMMANDS: Record<string, JamActKind> = {
  play: "started",
  // Where they are they play it as well, so all of it is handed over.
  transfer: "started",
  pause: "paused",
  resume: "resumed",
  skip_next: "skipped",
  skip_prev: "back",
  seek_to: "jumped",
  set_queue: "sorted",
  set_options: "mode",
  set_shuffling_context: "mode",
  set_repeating_context: "mode",
  set_repeating_track: "mode",
};

/** Null for what is no act of a person, and for a song that is added, which the queue tells. */
export function actOf(command: string): JamActKind | null {
  return COMMANDS[command] ?? null;
}

/** The guest who must have done it, when there is only one. */
export function onlyGuest(jam: Jam): JamMember | null {
  const guests = jam.members.filter((member) => !member.isHost);
  return guests.length === 1 ? guests[0] : null;
}

/** Who came and who went between two looks at the same Jam. */
export function comings(before: Jam, after: Jam): { joined: JamMember[]; left: JamMember[] } {
  const missing = (from: Jam, those: Jam) =>
    those.members.filter((member) => !from.members.some((other) => other.id === member.id));
  return { joined: missing(before, after), left: missing(after, before) };
}

function counted(music: JamMusic): Map<string, { by: string; song: string; count: number }> {
  const songs = new Map<string, { by: string; song: string; count: number }>();
  music.queue.slice(0, music.queued).forEach((track, i) => {
    const by = music.addedBy[i];
    if (!by) return;
    const entry = songs.get(`${by} ${track.uri}`) ?? { by, song: track.name, count: 0 };
    entry.count += 1;
    songs.set(`${by} ${track.uri}`, entry);
  });
  return songs;
}

/** The songs people added between two looks at the queue. */
export function additions(before: JamMusic, after: JamMusic): { by: string; song: string }[] {
  const known = counted(before);
  return [...counted(after)].flatMap(([key, { by, song, count }]) =>
    Array.from({ length: Math.max(0, count - (known.get(key)?.count ?? 0)) }, () => ({ by, song }))
  );
}
