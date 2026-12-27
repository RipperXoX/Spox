/// Paints soft light without the rings that CSS gradients show on dark pages. The browser rounds
/// every see-through layer to 256 shades. Here all lights are added up exactly and rounded once,
/// with a little noise that hides the steps.

export type Rgb = readonly [number, number, number];

export interface Light {
  /** The middle, as a part of the width and the height. */
  x: number;
  y: number;
  /** How far it reaches, as a part of the longer side. */
  reach: number;
  color: Rgb;
  strength: number;
}

export interface Scene {
  base: Rgb;
  lights: Light[];
}

const NOISE_SIZE = 1 << 16;
let noise: Float32Array | null = null;

/// Up to one shade up or down, mostly close to none.
function noiseTable(): Float32Array {
  if (!noise) {
    noise = new Float32Array(NOISE_SIZE);
    for (let i = 0; i < NOISE_SIZE; i++) noise[i] = Math.random() - Math.random() + 0.5;
  }
  return noise;
}

export function mix(from: Rgb, to: Rgb, part: number): Rgb {
  return [
    from[0] + (to[0] - from[0]) * part,
    from[1] + (to[1] - from[1]) * part,
    from[2] + (to[2] - from[2]) * part,
  ];
}

/// Both scenes must have the same number of lights.
export function mixScenes(from: Scene, to: Scene, part: number): Scene {
  const between = (a: number, b: number) => a + (b - a) * part;
  return {
    base: mix(from.base, to.base, part),
    lights: to.lights.map((light, i) => {
      const old = from.lights[i];
      return {
        x: between(old.x, light.x),
        y: between(old.y, light.y),
        reach: between(old.reach, light.reach),
        strength: between(old.strength, light.strength),
        color: mix(old.color, light.color, part),
      };
    }),
  };
}

export function paint(canvas: HTMLCanvasElement, width: number, height: number, scene: Scene) {
  const context = canvas.getContext("2d", { alpha: false });
  if (!context || width < 1 || height < 1) return;
  if (canvas.width !== width) canvas.width = width;
  if (canvas.height !== height) canvas.height = height;

  const image = context.createImageData(width, height);
  const pixels = image.data;
  const table = noiseTable();
  const longer = Math.max(width, height);
  const lights = scene.lights.map((light) => ({
    ...light,
    x: light.x * width,
    y: light.y * height,
    scale: 1 / (light.reach * longer) ** 2,
  }));

  let at = 0;
  for (let y = 0; y < height; y++) {
    // Another start in every row, or the noise would make a pattern.
    let n = (Math.random() * NOISE_SIZE) | 0;
    for (let x = 0; x < width; x++) {
      let [r, g, b] = scene.base;
      for (let i = 0; i < lights.length; i++) {
        const light = lights[i];
        const dx = x - light.x;
        const dy = y - light.y;
        const left = 1 - (dx * dx + dy * dy) * light.scale;
        if (left <= 0) continue;
        // Flat in the middle and flat at the end, so there is no edge anywhere.
        const part = left * left * left * light.strength;
        r += (light.color[0] - r) * part;
        g += (light.color[1] - g) * part;
        b += (light.color[2] - b) * part;
      }
      pixels[at] = (r + table[n & 65535]) | 0;
      pixels[at + 1] = (g + table[(n + 21011) & 65535]) | 0;
      pixels[at + 2] = (b + table[(n + 42023) & 65535]) | 0;
      pixels[at + 3] = 255;
      at += 4;
      n++;
    }
  }
  context.putImageData(image, 0, 0);
}

/// Fine grain for pictures the browser blurs itself, as a small tile to repeat.
export function grainTile(): string {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 128;
  const context = canvas.getContext("2d");
  if (!context) return "none";
  const image = context.createImageData(128, 128);
  for (let i = 0; i < image.data.length; i += 4) {
    image.data[i] = image.data[i + 1] = image.data[i + 2] = 255;
    image.data[i + 3] = Math.floor(Math.random() * 5);
  }
  context.putImageData(image, 0, 0);
  return `url(${canvas.toDataURL()})`;
}
