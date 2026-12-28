import { t } from "./i18n";
import type { SmartList, SmartPeriod, SmartRule } from "./ipc/lists";

export const SMART_RULES: readonly { value: SmartRule; label: string }[] = [
  { value: "forgotten", label: t("Unuttuğum beğenilenler") },
  { value: "mostPlayed", label: t("En çok dinlediklerim") },
  { value: "rediscover", label: t("Eski favorilerim") },
  { value: "new", label: t("Yeni tanıştıklarım") },
];

const LAST_DAYS: readonly { value: SmartPeriod; label: string }[] = [
  { value: "days30", label: t("30 gün") },
  { value: "days90", label: t("90 gün") },
  { value: "days180", label: t("6 ay") },
  { value: "days365", label: t("1 yıl") },
];

const PERIODS: readonly { value: SmartPeriod; label: string }[] = [
  { value: "days7", label: t("7 gün") },
  { value: "days30", label: t("30 gün") },
  { value: "thisMonth", label: t("Bu ay") },
  { value: "thisYear", label: t("Bu yıl") },
  { value: "all", label: t("Hep") },
];

/** Rules about what was not heard need a length of time, not a calendar month. */
export function periodsOf(rule: SmartRule) {
  if (rule === "forgotten" || rule === "rediscover") return LAST_DAYS;
  return rule === "new" ? PERIODS.slice(0, 4) : PERIODS;
}

const PERIOD_WORDS: Record<SmartPeriod, string> = {
  days7: t("7 gün"),
  days30: t("30 gün"),
  days90: t("90 gün"),
  days180: t("6 ay"),
  days365: t("1 yıl"),
  thisMonth: t("Bu ay"),
  thisYear: t("Bu yıl"),
  all: t("Bütün zamanlar"),
};

const SINCE: Partial<Record<SmartPeriod, string>> = {
  days30: t("30 gündür"),
  days90: t("90 gündür"),
  days180: t("6 aydır"),
  days365: t("1 yıldır"),
};

/** Its own name, or one that says the rule. */
export function smartListName({ name, rule, period }: SmartList): string {
  if (name.trim()) return name.trim();
  const calendar = period === "thisMonth" || period === "thisYear" || period === "all";
  const time = calendar ? PERIOD_WORDS[period] : t("Son {0}", PERIOD_WORDS[period]);
  if (rule === "forgotten") return t("{0} dinlemediğim beğenilenler", SINCE[period]);
  if (rule === "rediscover") return t("{0} açmadığım favorilerim", SINCE[period]);
  if (rule === "new") return t("{0} yeni tanıştıklarım", time);
  return t("{0} en çok dinlediklerim", time);
}
