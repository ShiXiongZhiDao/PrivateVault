import { createRouter, createWebHashHistory } from "vue-router";

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: "/", name: "home", component: () => import("../views/HomeView.vue") },
    { path: "/manager", name: "manager", component: () => import("../manager/ManagerApp.vue") },
    // ADR-0028：独立查看器窗口（每个窗口一个资产，复用 ReaderView 预览模式）。
    { path: "/viewer/:assetId", name: "viewer", component: () => import("../manager/components/ViewerWindow.vue") },
    { path: "/encrypt", name: "encrypt", component: () => import("../views/EncryptView.vue") },
    { path: "/decrypt", name: "decrypt", component: () => import("../views/DecryptView.vue") },
    { path: "/verify", name: "verify", component: () => import("../views/VerifyView.vue") },
    { path: "/progress", name: "progress", component: () => import("../views/ProgressView.vue") },
    { path: "/settings", name: "settings", component: () => import("../views/SettingsView.vue") },
    { path: "/help", name: "help", component: () => import("../views/HelpView.vue") },
    { path: "/about", name: "about", component: () => import("../views/AboutView.vue") },
  ],
});
