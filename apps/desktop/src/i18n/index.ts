import { createI18n } from "vue-i18n";
import zh from "./locales/zh-CN";
import en from "./locales/en-US";

export const i18n = createI18n({
  legacy: false,
  locale: "zh",
  fallbackLocale: "en",
  messages: { zh, en },
});
