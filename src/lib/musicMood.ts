import type { AudioLevels } from "./ipc/commands";

/** How lively a song is, heard from its sound: 0 is a calm instrumental, 1 a loud and driving song. */
export interface Mood {
  /** Changes over seconds. */
  hype: number;
  /** Follows the beat, softened so that nothing flashes. */
  pulse: number;
}

/** Shown while nothing can be heard, such as with a phone that plays. */
const UNHEARD: Mood = { hype: 0.3, pulse: 0 };
const UNHEARD_AFTER_MS = 2500;

const clamp = (value: number) => Math.max(0, Math.min(1, value));
/** How far a value gets to its goal in this time. */
const part = (ms: number, takesMs: number) => 1 - Math.exp(-ms / takesMs);

export class MusicMood {
  private hype = UNHEARD.hype;
  private pulse = 0;
  private bass = 0;
  private punch = 0;
  private loud = 0;
  private heardMs = 0;
  private silentMs = 0;

  /** For the next song. It starts from where the last one was, but finds its own level quickly. */
  newSong() {
    this.heardMs = 0;
  }

  hear(levels: AudioLevels, ms: number): Mood {
    if (levels.energy <= 0) {
      this.silentMs += ms;
      this.pulse += (0 - this.pulse) * part(ms, 500);
      if (this.silentMs > UNHEARD_AFTER_MS) this.hype += (UNHEARD.hype - this.hype) * part(ms, 3000);
      return { hype: this.hype, pulse: this.pulse };
    }
    this.silentMs = 0;
    this.heardMs += ms;

    // Beats are bass that stands out from the bass around it.
    const beat = Math.max(0, levels.bass - this.bass);
    this.bass += (levels.bass - this.bass) * part(ms, 450);
    const settle = this.heardMs < 5000 ? 1200 : 6000;
    this.loud += (levels.energy - this.loud) * part(ms, settle);
    this.punch += (beat - this.punch) * part(ms, settle);

    const wanted = clamp(clamp((this.loud - 0.1) / 0.45) * 0.65 + clamp(this.punch / 0.09) * 0.35);
    this.hype += (wanted - this.hype) * part(ms, 1500);
    const now = clamp(beat * 3.2);
    this.pulse += (now - this.pulse) * part(ms, now > this.pulse ? 110 : 520);
    return { hype: this.hype, pulse: this.pulse };
  }
}
