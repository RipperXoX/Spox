/** Whether a text holds something shared from Spotify. Rust reads the details (`links.rs`). */
export function hasSpotifyLink(text: string): boolean {
  return (
    /\bspotify:(track|album|artist|playlist|user|show|episode):\S/i.test(text) ||
    /\b(open|play)\.spotify\.com\/\S+\/\S/i.test(text) ||
    /\bspotify(\.app)?\.link\/\S/i.test(text)
  );
}
