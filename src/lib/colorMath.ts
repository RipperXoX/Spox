/** Hue 0 to 360, everything else 0 to 100. */
export function hexToHsv(hex: string): [number, number, number] {
  const [r, g, b] = [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255);
  const max = Math.max(r, g, b);
  const d = max - Math.min(r, g, b);
  let h = 0;
  if (d !== 0) {
    if (max === r) h = ((g - b) / d + (g < b ? 6 : 0)) * 60;
    else if (max === g) h = ((b - r) / d + 2) * 60;
    else h = ((r - g) / d + 4) * 60;
  }
  return [Math.round(h), Math.round(max === 0 ? 0 : (d / max) * 100), Math.round(max * 100)];
}

const toHex = (channels: number[]) =>
  "#" +
  channels
    .map((n) => Math.round(Math.max(0, Math.min(1, n)) * 255).toString(16).padStart(2, "0"))
    .join("");

export function hsvToHex(h: number, s: number, v: number): string {
  const channel = (n: number) => {
    const k = (n + h / 60) % 6;
    return (v / 100) * (1 - (s / 100) * Math.max(0, Math.min(k, 4 - k, 1)));
  };
  return toHex([channel(5), channel(3), channel(1)]);
}

export function hslToHex(h: number, s: number, l: number): string {
  const part = (s / 100) * Math.min(l / 100, 1 - l / 100);
  const channel = (n: number) => {
    const k = (n + h / 30) % 12;
    return l / 100 - part * Math.max(-1, Math.min(k - 3, 9 - k, 1));
  };
  return toHex([channel(0), channel(8), channel(4)]);
}

/** Hue, saturation and lightness. */
export function hexToHsl(hex: string): [number, number, number] {
  const [h, s, v] = hexToHsv(hex);
  const l = (v / 100) * (1 - s / 200);
  const low = Math.min(l, 1 - l);
  return [h, low === 0 ? 0 : ((v / 100 - l) / low) * 100, l * 100];
}

export const isHex = (value: unknown): value is string =>
  typeof value === "string" && /^#[0-9a-f]{6}$/i.test(value);
