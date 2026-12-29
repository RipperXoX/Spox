import type { TrackItem } from "./ipc/commands";

/** `existing`, followed by the songs of `incoming` that are not in it yet. */
export function withoutRepeats(existing: TrackItem[], incoming: TrackItem[]): TrackItem[] {
  const seen = new Set(existing.map((t) => t.id || t.uri));
  const merged = [...existing];
  for (const item of incoming) {
    const key = item.id || item.uri;
    if (!seen.has(key)) {
      seen.add(key);
      merged.push(item);
    }
  }
  return merged;
}
