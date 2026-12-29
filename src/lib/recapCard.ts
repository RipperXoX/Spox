/** Draws the summary as a picture to share. */

import { clipped, FONT, loadCover, shade } from "./cardCanvas";
import { t } from "./i18n";
import type { Recap, RecapSpan } from "./ipc/recap";
import { busiestHour, hourText, listenedTime, recapRange } from "./recap";

const WIDTH = 1080;
const HEIGHT = 1350;
const EDGE = 84;
const INK = "#f4f5f7";
const SOFT = "rgba(244, 245, 247, 0.66)";

export async function drawRecap(recap: Recap, span: RecapSpan, accent: string): Promise<HTMLCanvasElement> {
  const canvas = document.createElement("canvas");
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error(t("Görsel hazırlanamadı."));
  const covers = await Promise.all(recap.topTracks.map(({ track }) => loadCover(track.albumImageUrl)));

  const back = ctx.createLinearGradient(0, 0, WIDTH, HEIGHT);
  back.addColorStop(0, shade(accent, 0.42));
  back.addColorStop(0.55, shade(accent, 0.16));
  back.addColorStop(1, "#0f1013");
  ctx.fillStyle = "#0f1013";
  ctx.fillRect(0, 0, WIDTH, HEIGHT);
  ctx.fillStyle = back;
  ctx.fillRect(0, 0, WIDTH, HEIGHT);

  const write = (text: string, x: number, y: number, size: number, weight: number, colour: string, max: number) => {
    ctx.font = `${weight} ${size}px ${FONT}`;
    ctx.fillStyle = colour;
    ctx.fillText(clipped(ctx, text, max), x, y);
  };
  const right = (text: string, y: number, size: number, weight: number, colour: string) => {
    ctx.textAlign = "right";
    write(text, WIDTH - EDGE, y, size, weight, colour, WIDTH / 2);
    ctx.textAlign = "left";
  };

  const inner = WIDTH - 2 * EDGE;
  write(t("Spox Özeti"), EDGE, 118, 34, 650, INK, inner / 2);
  right(recapRange(span, recap), 118, 30, 500, SOFT);

  write(listenedTime(recap.minutes), EDGE, 262, 116, 800, INK, inner);
  const counts = t("{0} çalma, {1} farklı şarkı, {2} sanatçı", recap.plays, recap.songs, recap.artists);
  write(counts, EDGE, 318, 32, 500, SOFT, inner);

  write(t("En çok dinlenen şarkılar"), EDGE, 412, 30, 650, INK, inner);
  recap.topTracks.forEach(({ track, plays }, i) => {
    const top = 440 + i * 104;
    const cover = covers[i];
    ctx.save();
    ctx.beginPath();
    ctx.roundRect(EDGE, top, 84, 84, 14);
    ctx.clip();
    ctx.fillStyle = "rgba(255, 255, 255, 0.1)";
    ctx.fillRect(EDGE, top, 84, 84);
    if (cover) ctx.drawImage(cover, EDGE, top, 84, 84);
    ctx.restore();
    write(track.name, EDGE + 108, top + 37, 32, 650, INK, inner - 250);
    write(track.artists.join(", "), EDGE + 108, top + 72, 26, 450, SOFT, inner - 250);
    right(t("{0} kez", plays), top + 53, 26, 550, SOFT);
  });

  const lower = 1012;
  write(t("Sanatçılar"), EDGE, lower, 30, 650, INK, 400);
  recap.topArtists.forEach(({ name }, i) => {
    write(`${i + 1}`, EDGE, lower + 50 + i * 43, 28, 500, SOFT, 40);
    write(name, EDGE + 40, lower + 50 + i * 43, 28, 600, INK, 390);
  });

  const left = WIDTH / 2 + 30;
  const chart = WIDTH - EDGE - left;
  write(t("Günün saatleri"), left, lower, 30, 650, INK, chart);
  const most = Math.max(1, ...recap.byHour);
  const step = chart / 24;
  recap.byHour.forEach((seconds, hour) => {
    const height = seconds > 0 ? Math.max(4, (seconds / most) * 112) : 2;
    ctx.fillStyle = seconds > 0 ? accent : "rgba(255, 255, 255, 0.16)";
    ctx.beginPath();
    ctx.roundRect(left + hour * step + 2, lower + 140 - height, step - 4, height, [4, 4, 0, 0]);
    ctx.fill();
  });
  for (const hour of [0, 6, 12, 18]) {
    write(hourText(hour), left + hour * step + 2, lower + 170, 20, 450, SOFT, 90);
  }
  const hour = busiestHour(recap);
  const facts = [
    hour < 0 ? "" : t("En hareketli saat {0}", hourText(hour)),
    t("En uzun seri {0} gün", recap.longestStreak),
  ].filter(Boolean);
  facts.forEach((fact, i) => write(fact, left, lower + 214 + i * 36, 25, 500, SOFT, chart));

  write(t("Spox ile dinlendi"), EDGE, HEIGHT - 52, 24, 500, SOFT, inner);
  return canvas;
}
