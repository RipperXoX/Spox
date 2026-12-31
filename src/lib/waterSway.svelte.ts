import { getCurrentWindow } from "@tauri-apps/api/window";
import { isTauriRuntime } from "./ipc/commands";
import { carried } from "./partDrag.svelte";
import { look } from "./stores/look.svelte";

/** A spring that swings on for a while: how fast, in radians per second, and how soon it rests. */
interface Spring {
  at: number;
  speed: number;
  pull: number;
  damping: number;
}

const MOST_TILT_DEG = 26;
const MOST_LIFT_PX = 16;
/** A window that is maximised or put away jumps. That is no push. */
const MOST_PUSH_PX = 70;
const STEP_S = 1 / 120;

const spring = (pull: number, damping: number): Spring => ({ at: 0, speed: 0, pull, damping });

function swing(s: Spring, seconds: number) {
  s.speed += (-s.pull * s.pull * s.at - 2 * s.damping * s.pull * s.speed) * seconds;
  s.at += s.speed * seconds;
}

const atRest = (s: Spring) => Math.abs(s.at) < 0.4 && Math.abs(s.speed) < 3;
const limited = (value: number, most: number) => most * Math.tanh(value / most);

/** Water in a glass that is carried: it stays behind, runs up the side, and swings until it is calm. */
export class WaterSway {
  /** Degrees. Above zero the water stands higher at the left. */
  tilt = $state(0);
  /** Pixels the surface is above its level. */
  lift = $state(0);
  /** How much higher the waves are than on calm water. */
  chop = $state(1);

  private side = spring(7.5, 0.11);
  private up = spring(12, 0.16);
  private frame = 0;
  private last = 0;

  private get off(): boolean {
    return !look.waterSways || look.still;
  }

  /** The glass was moved by this many pixels. */
  push(dx: number, dy: number) {
    if (this.off || !(Math.abs(dx) + Math.abs(dy) > 0)) return;
    const held = (value: number) => Math.max(-MOST_PUSH_PX, Math.min(MOST_PUSH_PX, value));
    this.side.at += held(dx) * 0.55;
    this.up.at += held(dy) * 0.3 + Math.abs(held(dx)) * 0.04;
    if (this.frame) return;
    this.last = performance.now();
    this.frame = requestAnimationFrame(this.run);
  }

  private run = (now: number) => {
    // A window in the background gets no frames, and must not catch up on all of them.
    let left = Math.min(0.05, Math.max(0, (now - this.last) / 1000));
    this.last = now;
    for (; left > 0; left -= STEP_S) {
      const seconds = Math.min(STEP_S, left);
      swing(this.side, seconds);
      swing(this.up, seconds);
    }
    if (this.off || (atRest(this.side) && atRest(this.up))) {
      this.stop();
      return;
    }
    this.tilt = limited(this.side.at * 0.5, MOST_TILT_DEG);
    this.lift = limited(this.up.at, MOST_LIFT_PX);
    this.chop = 1 + Math.min(1.4, (Math.abs(this.side.speed) + Math.abs(this.up.speed)) / 260);
    this.frame = requestAnimationFrame(this.run);
  };

  private stop() {
    cancelAnimationFrame(this.frame);
    this.frame = 0;
    for (const s of [this.side, this.up]) s.at = s.speed = 0;
    this.tilt = this.lift = 0;
    this.chop = 1;
  }

  /** Follows the window and the player in the user's hand. Call it while a component is set up. */
  follow() {
    $effect(() => {
      if (!look.waterSways || !isTauriRuntime()) return;
      let before: { x: number; y: number } | null = null;
      const listening = getCurrentWindow().onMoved(({ payload: { x, y } }) => {
        const scale = window.devicePixelRatio || 1;
        if (before) this.push((x - before.x) / scale, (y - before.y) / scale);
        before = { x, y };
      });
      return () => void listening.then((unlisten) => unlisten());
    });

    let hand: { x: number; y: number } | null = null;
    $effect(() => {
      const now = carried.part === "player" ? { x: carried.x, y: carried.y } : null;
      if (now && hand) this.push(now.x - hand.x, now.y - hand.y);
      hand = now;
    });

    $effect(() => () => this.stop());
  }
}
