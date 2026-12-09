import { createApp } from "vue";
import { createPinia } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import App from "./App.vue";
import { router } from "./router";
import { i18n } from "./i18n";
import { loadDoorSkin } from "./manager/appearance";
import "./styles.css";
// ADR-0024 v5：skin-tokens.css 全局引入（原经 ManagerApp 懒加载，主应用直达路径会缺失 --pv-skin-* token 导致基底覆盖失效）。
import "./manager/skin-tokens.css";

if ("__TAURI_INTERNALS__" in window) {
  document.documentElement.classList.add("tauri-window");
  if (import.meta.env.DEV) {
    window.addEventListener("keydown", (event) => {
      if (event.key === "F12") {
        event.preventDefault();
        void invoke("open_devtools").catch(() => {});
      }
    });
  }
}

// ADR-0024：入口同步写入 data-skin（校验与 manager store 同源，见 manager/appearance.ts loadDoorSkin），
// 避免主应用直达路径首帧皮肤闪烁（FOUC）。仅同步读 localStorage + 写 html 属性，浏览器 mock 模式同样生效。
document.documentElement.dataset.skin = loadDoorSkin();

createApp(App).use(createPinia()).use(router).use(i18n).mount("#app");
