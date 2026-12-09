import { emit, listen } from "@tauri-apps/api/event";
import { isTauriAvailable } from "../api";

export function readStored<T>(key: string, decode: (raw: string) => T | null): T | null {
  try {
    const raw = localStorage.getItem(key);
    return raw === null ? null : decode(raw);
  } catch {
    return null;
  }
}

export function writeStored(key: string, value: unknown): void {
  try {
    localStorage.setItem(key, typeof value === "string" ? value : JSON.stringify(value));
  } catch { /* Preference persistence is optional. */ }
}

/**
 * ADR-0028：阅读偏好在多 WebviewWindow 之间不通过 `storage` 事件传播，
 * 需要显式经 Tauri 事件广播，其余已打开窗口收到后实时应用。
 */
export const PREFERENCE_EVENT = "vault://preferences";

export interface PreferenceChange {
  key: string;
  value: string;
}

export function broadcastPreference(key: string, value: string): void {
  if (!isTauriAvailable()) return;
  void emit(PREFERENCE_EVENT, { key, value }).catch(() => undefined);
}

export async function listenPreferences(
  handler: (change: PreferenceChange) => void,
): Promise<() => void> {
  if (!isTauriAvailable()) return () => undefined;
  return listen<PreferenceChange>(PREFERENCE_EVENT, (event) => {
    if (typeof event.payload?.key === "string" && typeof event.payload?.value === "string") {
      handler(event.payload);
    }
  });
}
