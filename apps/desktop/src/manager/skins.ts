import type { DoorSkin } from "./types";

/**
 * 皮肤选项（ADR-0023 门皮，ADR-0024 起为全应用皮肤）：WelcomeView 外观菜单、Manager 设置页与主应用设置页共用，保证数据同源。
 * 四款：简洁初版 / 至尊黑金 / 土豪金 / 龙纹鎏金。
 */
export function doorSkinOptions(t: (key: string) => string): { value: DoorSkin; label: string }[] {
  return [
    { value: "skin-00", label: t("vaultSkin00") },
    { value: "skin-01", label: t("vaultSkin01") },
    { value: "skin-02", label: t("vaultSkin02") },
    { value: "skin-03", label: t("vaultSkin03") },
  ];
}
