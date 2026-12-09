import type { DoorSkin } from "./types";

/** 外观偏好持久化键：theme/language/doorSkin 同存一个对象（ADR-0023），皮肤字段 doorSkin 已扩展为全应用皮肤（ADR-0024）。 */
export const APPEARANCE_KEY = "privatevault.manager.appearance";
export const DOOR_SKINS: DoorSkin[] = ["skin-00", "skin-01", "skin-02", "skin-03"];
export const DEFAULT_DOOR_SKIN: DoorSkin = "skin-01";

/**
 * 从 localStorage 读取并校验皮肤（与 ADR-0023 相同的校验规则：theme/language 合法且 doorSkin 在四款内才采纳，损坏回退默认 skin-01）。
 * main.ts（入口同步写 data-skin）与 manager store（loadAppearance）共用此函数，保证校验单一来源。
 */
export function loadDoorSkin(): DoorSkin {
  try {
    const saved = JSON.parse(localStorage.getItem(APPEARANCE_KEY) ?? "null") as Partial<{ theme?: string; language?: string; doorSkin?: string }> | null;
    if (saved && ["system", "light", "dark"].includes(saved.theme ?? "") && ["system", "en", "zh"].includes(saved.language ?? "")) {
      return DOOR_SKINS.includes(saved.doorSkin as DoorSkin) ? (saved.doorSkin as DoorSkin) : DEFAULT_DOOR_SKIN;
    }
  } catch {
    /* 存储不可用时回退默认，非敏感偏好仍可用（与 manager store 一致的容错语义）。 */
  }
  return DEFAULT_DOOR_SKIN;
}
