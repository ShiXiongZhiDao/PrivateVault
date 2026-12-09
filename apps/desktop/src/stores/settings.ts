import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { api } from "../services/tauri";
import type { AppSettings, Language, Theme } from "../types/models";

export const useSettingsStore = defineStore("settings", () => {
  const settings = ref<AppSettings>({
    theme: "system", language: "system", openFolderAfter: true, filenameMode: "original",
    startupPage: "manager", lastVaultId: null, autoCheckUpdates: true,
  });
  const loaded = ref(false);

  const resolvedTheme = computed<"light" | "dark">(() => {
    if (settings.value.theme !== "system") return settings.value.theme;
    return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  });

  const resolvedLanguage = computed<"zh" | "en">(() => {
    if (settings.value.language !== "system") return settings.value.language;
    return navigator.language.toLowerCase().startsWith("zh") ? "zh" : "en";
  });

  function setTheme(theme: Theme) { settings.value.theme = theme; }
  function setLanguage(language: Language) { settings.value.language = language; }

  /** ADR-0024：主题切换单一入口（内存 + 后端 ThemeSetting 持久化）；后端失败静默（保持内存值，本次会话仍生效）。 */
  function applyThemeSetting(theme: Theme) {
    setTheme(theme);
    void api.updateSettings({ ...settings.value, theme }).catch(() => undefined);
  }

  /** ADR-0040：自动检查更新是全局偏好；从 Manager 设置页也能改，后端失败静默。 */
  function applyAutoCheckSetting(autoCheckUpdates: boolean) {
    settings.value.autoCheckUpdates = autoCheckUpdates;
    void api.updateSettings({ ...settings.value, autoCheckUpdates }).catch(() => undefined);
  }

  return {
    settings, loaded, resolvedTheme, resolvedLanguage, setTheme, setLanguage,
    applyThemeSetting, applyAutoCheckSetting,
  };
});
