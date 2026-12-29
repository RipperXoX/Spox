/** Music to wake up with. */

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { isTauriRuntime } from "./commands";

export interface Alarm {
  on: boolean;
  hour: number;
  minute: number;
  /** 0 is Monday. Without any it rings once. */
  days: number[];
  /** Of the playlist or the liked songs. */
  uri: string;
  name: string;
  volume: number;
  /** Starts quietly and gets louder. */
  gentle: boolean;
}

export interface AlarmView {
  alarm: Alarm | null;
  /** In milliseconds. */
  nextAt: number | null;
}

export async function getAlarm(): Promise<AlarmView> {
  return isTauriRuntime() ? invoke("get_alarm") : { alarm: null, nextAt: null };
}

export function setAlarm(alarm: Alarm): Promise<AlarmView> {
  return invoke("set_alarm", { alarm });
}

export function snoozeAlarm(minutes: number): Promise<AlarmView> {
  return invoke("snooze_alarm", { minutes });
}

/** The alarm that rings now. It is given once. */
export async function takeRingingAlarm(): Promise<Alarm | null> {
  return isTauriRuntime() ? invoke("take_ringing_alarm") : null;
}

/** Without this the engine starts the music by itself. */
export async function alarmAnswered(): Promise<void> {
  if (isTauriRuntime()) await invoke("alarm_answered");
}

export async function listenAlarm(onRing: () => void): Promise<UnlistenFn> {
  return isTauriRuntime() ? listen("spox://alarm", onRing) : () => {};
}

export async function listenAlarmChanges(onChange: (view: AlarmView) => void): Promise<UnlistenFn> {
  return isTauriRuntime() ? listen<AlarmView>("spox://alarm-changed", (e) => onChange(e.payload)) : () => {};
}
