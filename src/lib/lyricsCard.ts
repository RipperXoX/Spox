/** Draws a few lines of a song as a picture to share. */

import { clipped, FONT, loadCover, shade } from "./cardCanvas";
import { t } from "./i18n";
import type { TrackItem } from "./ipc/commands";

/** A quote, not the whole text. */
export const MOST_LINES = 5;

export type CardShape = "post" | "square" | "story";
/** The cover on top, a sheet on the blurred cover, or only the words. */
export type CardLook = "cover" | "sheet" | "plain";

export interface CardDesign {
  look: CardLook;
  shape: CardShape;
  colour: string;
  /** The background is the blurred cover instead of the colour. */
  blurred: boolean;
}

export const RATIOS: Record<CardShape, number> = { post: 1080 / 1350, square: 1, story: 1080 / 1920 };
const WIDTH = 1080;
const EDGE = 88;
const LARGEST = 96;
const SMALLEST = 38;
const INK = "#ffffff";
const SOFT = "rgba(255, 255, 255, 0.74)";

interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Breaks a line of the song where it does not fit. */
function wrap(ctx: CanvasRenderingContext2D, text: string, max: number): string[] {
  const rows: string[] = [];
  let row = "";
  for (const word of text.split(/\s+/)) {
    const longer = row ? `${row} ${word}` : word;
    if (row && ctx.measureText(longer).width > max) {
      rows.push(row);
      row = word;
    } else {
      row = longer;
    }
  }
  if (row) rows.push(row);
  return rows;
}

/** The largest size at which everything fits, with the rows of each line. */
function fit(ctx: CanvasRenderingContext2D, lines: string[], width: number, height: number) {
  for (let size = LARGEST; ; size -= 4) {
    ctx.font = `750 ${size}px ${FONT}`;
    const rows = lines.map((line) => wrap(ctx, line, width));
    const step = size * 1.18;
    const gap = size * 0.4;
    const total = rows.flat().length * step + (rows.length - 1) * gap;
    const wide = rows.flat().some((row) => ctx.measureText(row).width > width);
    if ((total <= height && !wide) || size <= SMALLEST) return { rows, size, step, gap, total };
  }
}

/** `at` tells where the words are in a box that is higher than they need: 0 is the top, 1 the bottom. */
function words(ctx: CanvasRenderingContext2D, lines: string[], box: Box, at: number) {
  const text = fit(ctx, lines, box.width, box.height);
  ctx.fillStyle = INK;
  ctx.font = `750 ${text.size}px ${FONT}`;
  let y = box.top + (box.height - text.total) * at + text.size * 0.94;
  for (const rows of text.rows) {
    for (const row of rows) {
      ctx.fillText(row, box.left, y);
      y += text.step;
    }
    y += text.gap;
  }
}

/** How much of the colour can stay for white text to be readable on it. */
function lightOf(hex: string): number {
  const part = (at: number) => (parseInt(hex.slice(at, at + 2), 16) / 255) ** 2.2;
  const bright = 0.2126 * part(1) + 0.7152 * part(3) + 0.0722 * part(5);
  return Math.min(0.94, (0.16 / Math.max(bright, 0.001)) ** (1 / 2.2));
}

/** The colour as it is on the card. */
export function onCard(hex: string, light = 1): string {
  return shade(hex, lightOf(hex) * light);
}

function faded(rgb: string, opacity: number): string {
  return rgb.replace("rgb(", "rgba(").replace(")", `, ${opacity})`);
}

function paintBack(ctx: CanvasRenderingContext2D, height: number, design: CardDesign, cover: HTMLImageElement | null) {
  const fill = ctx.createLinearGradient(0, 0, WIDTH * 0.5, height);
  fill.addColorStop(0, onCard(design.colour));
  fill.addColorStop(1, onCard(design.colour, 0.5));
  ctx.fillStyle = fill;
  ctx.fillRect(0, 0, WIDTH, height);
  if (!design.blurred || !cover) return;
  // Made tiny and large again step by step, which blurs it on every system.
  let from: CanvasImageSource = cover;
  for (const size of [48, 10, 60, 240]) {
    const step = document.createElement("canvas");
    step.width = step.height = size;
    const small = step.getContext("2d");
    if (!small) return;
    small.imageSmoothingQuality = "high";
    small.drawImage(from, 0, 0, size, size);
    from = step;
  }
  const side = Math.max(WIDTH, height) * 1.2;
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(from, (WIDTH - side) / 2, (height - side) / 2, side, side);
  const dark = ctx.createLinearGradient(0, 0, 0, height);
  dark.addColorStop(0, "rgba(0, 0, 0, 0.42)");
  dark.addColorStop(1, "rgba(0, 0, 0, 0.62)");
  ctx.fillStyle = dark;
  ctx.fillRect(0, 0, WIDTH, height);
}

function picture(ctx: CanvasRenderingContext2D, cover: HTMLImageElement | null, box: Box, corner: number) {
  ctx.save();
  ctx.beginPath();
  ctx.roundRect(box.left, box.top, box.width, box.height, corner);
  ctx.clip();
  ctx.fillStyle = "rgba(255, 255, 255, 0.14)";
  ctx.fillRect(box.left, box.top, box.width, box.height);
  if (cover) ctx.drawImage(cover, box.left, box.top, box.width, box.height);
  ctx.restore();
}

/** The small cover with the song and the artist next to it. */
function song(ctx: CanvasRenderingContext2D, track: TrackItem, cover: HTMLImageElement | null, box: Box) {
  const size = box.height;
  picture(ctx, cover, { ...box, width: size }, size * 0.17);
  const left = box.left + size + 28;
  const room = box.width - size - 28;
  ctx.fillStyle = INK;
  ctx.font = `700 ${Math.round(size * 0.33)}px ${FONT}`;
  ctx.fillText(clipped(ctx, track.name, room), left, box.top + size * 0.45);
  ctx.fillStyle = SOFT;
  ctx.font = `500 ${Math.round(size * 0.26)}px ${FONT}`;
  ctx.fillText(clipped(ctx, track.artists.join(", "), room), left, box.top + size * 0.82);
}

function mark(ctx: CanvasRenderingContext2D, right: number, y: number) {
  ctx.save();
  ctx.textAlign = "right";
  ctx.fillStyle = SOFT;
  ctx.font = `700 30px ${FONT}`;
  ctx.fillText("Spox", right, y);
  ctx.restore();
}

/** The cover fills the top and runs into the colour with the words on it. */
function drawCover(
  ctx: CanvasRenderingContext2D,
  height: number,
  track: TrackItem,
  lines: string[],
  design: CardDesign,
  cover: HTMLImageElement | null
) {
  const ground = onCard(design.colour, 0.62);
  ctx.fillStyle = ground;
  ctx.fillRect(0, 0, WIDTH, height);
  if (cover) ctx.drawImage(cover, 0, 0, WIDTH, WIDTH);
  const starts = design.shape === "square" ? 0.08 : 0.34;
  const fade = ctx.createLinearGradient(0, WIDTH * starts, 0, WIDTH);
  fade.addColorStop(0, faded(ground, 0));
  fade.addColorStop(0.5, faded(ground, 0.72));
  fade.addColorStop(1, faded(ground, 1));
  ctx.fillStyle = fade;
  ctx.fillRect(0, WIDTH * starts, WIDTH, WIDTH * (1 - starts) + 1);

  const bottom = height - (design.shape === "story" ? 250 : EDGE);
  const row = { left: EDGE, top: bottom - 104, width: WIDTH - 2 * EDGE - 110, height: 104 };
  const top = design.shape === "square" ? 300 : design.shape === "post" ? 560 : 800;
  words(ctx, lines, { left: EDGE, top, width: WIDTH - 2 * EDGE, height: row.top - 56 - top }, 1);
  song(ctx, track, cover, row);
  mark(ctx, WIDTH - EDGE, bottom - 40);
}

/** A sheet with round corners that is as high as the words need. */
function drawSheet(
  ctx: CanvasRenderingContext2D,
  height: number,
  track: TrackItem,
  lines: string[],
  design: CardDesign,
  cover: HTMLImageElement | null
) {
  paintBack(ctx, height, design, cover);
  const [side, inner, head, foot] = [76, 68, 112, 74];
  const width = WIDTH - 2 * side;
  const most = height - 2 * (design.shape === "story" ? 250 : side);
  const around = 2 * inner + head + 60 + foot;
  const text = fit(ctx, lines, width - 2 * inner, most - around);
  const high = Math.min(most, Math.max(text.total + around, 560));
  const top = (height - high) / 2;

  ctx.save();
  ctx.shadowColor = "rgba(0, 0, 0, 0.45)";
  ctx.shadowBlur = 90;
  ctx.shadowOffsetY = 30;
  const fill = ctx.createLinearGradient(0, top, 0, top + high);
  // On its own colour the sheet has to be lighter than what is around it.
  fill.addColorStop(0, design.blurred ? onCard(design.colour) : "rgba(255, 255, 255, 0.17)");
  fill.addColorStop(1, design.blurred ? onCard(design.colour, 0.78) : "rgba(255, 255, 255, 0.09)");
  if (!design.blurred) ctx.shadowColor = "transparent";
  ctx.fillStyle = fill;
  ctx.beginPath();
  ctx.roundRect(side, top, width, high, 60);
  ctx.fill();
  ctx.restore();

  const left = side + inner;
  const room = width - 2 * inner;
  song(ctx, track, cover, { left, top: top + inner, width: room, height: head });
  const start = top + inner + head + 60;
  words(ctx, lines, { left, top: start, width: room, height: top + high - inner - foot - start }, 0.4);
  mark(ctx, left + room, top + high - inner + 4);
}

function drawPlain(
  ctx: CanvasRenderingContext2D,
  height: number,
  track: TrackItem,
  lines: string[],
  design: CardDesign,
  cover: HTMLImageElement | null
) {
  paintBack(ctx, height, design, cover);
  // The apps for stories cover the top and the bottom with their own buttons.
  const margin = design.shape === "story" ? 250 : EDGE;
  const row = { left: EDGE, top: height - margin - 104, width: WIDTH - 2 * EDGE - 110, height: 104 };
  words(ctx, lines, { left: EDGE, top: margin, width: WIDTH - 2 * EDGE, height: row.top - 64 - margin }, 0.42);
  song(ctx, track, cover, row);
  mark(ctx, WIDTH - EDGE, height - margin - 40);
}

const DRAWERS = { cover: drawCover, sheet: drawSheet, plain: drawPlain };

export async function drawLyrics(track: TrackItem, lines: string[], design: CardDesign): Promise<HTMLCanvasElement> {
  const canvas = document.createElement("canvas");
  canvas.width = WIDTH;
  canvas.height = Math.round(WIDTH / RATIOS[design.shape]);
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error(t("Görsel hazırlanamadı."));
  ctx.imageSmoothingQuality = "high";
  const cover = await loadCover(track.albumImageUrl, 640);
  DRAWERS[design.look](ctx, canvas.height, track, lines, design, cover);
  return canvas;
}
