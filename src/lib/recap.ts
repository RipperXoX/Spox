import { locale, t } from "./i18n";
import type { Recap, RecapSpan } from "./ipc/recap";

/** Noon, so that no change of the clocks moves it to another day. */
const dateOf = (day: string) => new Date(`${day}T12:00`);

/** "21-27 Aralık 2026", "Aralık 2026" or "2026". */
export function recapRange(span: RecapSpan, { firstDay, lastDay }: Recap): string {
  const [first, last] = [dateOf(firstDay), dateOf(lastDay)];
  if (span === "year") return String(first.getFullYear());
  if (span === "month") return first.toLocaleDateString(locale, { month: "long", year: "numeric" });
  return new Intl.DateTimeFormat(locale, { day: "numeric", month: "long", year: "numeric" }).formatRange(first, last);
}

export function listenedTime(minutes: number): string {
  const hours = Math.floor(minutes / 60);
  if (hours === 0) return t("{0} dk", minutes);
  return minutes % 60 > 0 ? t("{0} sa {1} dk", hours, minutes % 60) : t("{0} sa", hours);
}

export const hourText = (hour: number) => `${String(hour).padStart(2, "0")}:00`;

/** The hour with the most music, or -1 without any. */
export function busiestHour({ byHour }: Recap): number {
  const most = Math.max(...byHour);
  return most > 0 ? byHour.indexOf(most) : -1;
}
