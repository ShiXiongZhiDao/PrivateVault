<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { RouterView, useRoute, useRouter } from "vue-router";
import AppSidebar from "./components/AppSidebar.vue";
import AppTitleBar from "./components/AppTitleBar.vue";
import TempCleanupDialog from "./components/TempCleanupDialog.vue";
import { i18n } from "./i18n";
import { api } from "./services/tauri";
import { useSettingsStore } from "./stores/settings";
import { useTaskStore } from "./stores/tasks";
import { useUpdaterStore } from "./stores/updater";
import type { JournalEntry, TaskCompletion, TaskFailure, TaskProgress } from "./types/models";

const settings = useSettingsStore();
const tasks = useTaskStore();
const updater = useUpdaterStore();
const router = useRouter();
const route = useRoute();
/** 首帧门禁：设置与启动页面判定完成前不渲染路由，避免先闪单文件工具页再跳保险箱（ADR-0022）。 */
const bootstrapped = ref(false);
const isManager = computed(() => route.name === "manager");
const isViewer = computed(() => route.name === "viewer");
const pending = ref<JournalEntry[]>([]);
const unlisteners: Array<() => void> = [];
let media: MediaQueryList | undefined;

function applyTheme() {
  document.documentElement.dataset.theme = settings.resolvedTheme;
}
function applyLanguage() {
  i18n.global.locale.value = settings.resolvedLanguage;
  document.documentElement.lang = settings.resolvedLanguage === "zh" ? "zh-CN" : "en";
  // ADR-0042：托盘菜单文案跟随生效语言；浏览器 mock 模式没有托盘。
  if ("__TAURI_INTERNALS__" in window) {
    void api.setTrayLanguage(settings.resolvedLanguage).catch(() => {});
  }
}

watch(() => settings.resolvedTheme, applyTheme);
watch(() => settings.resolvedLanguage, applyLanguage);

async function openContainer(path: string) {
  if (!path) return;
  if (tasks.active) {
    await router.replace({ name: "progress" });
    return;
  }
  await router.replace({ name: "decrypt", query: { path } });
}

/** 绑定后端事件；通道不可用时降级（不阻断启动，只是收不到进度推送）。 */
async function bind<T>(name: string, handler: (event: { payload: T }) => void) {
  try {
    unlisteners.push(await listen<T>(name, handler));
  } catch { /* event channel unavailable: keep startup usable */ }
}

onMounted(async () => {
  if (!("__TAURI_INTERNALS__" in window)) {
    settings.loaded = true;
    applyTheme();
    applyLanguage();
    bootstrapped.value = true;
    return;
  }
  // 首帧门禁的兜底：无论启动流程哪一步抛错，finally 都会放行渲染，
  // 避免 bootstrapped 永假导致永久空白（事件通道不可用时按降级继续）。
  try {
    // 懒加载路由在首个 onMounted 时可能尚未解析；先等路由就绪再判断是否为查看器窗口。
    await router.isReady();
    // ADR-0028：查看器窗口只承载阅读器，不初始化主应用的任务/启动跳转逻辑。
    if (isViewer.value) {
      try { settings.settings = await api.getSettings(); } catch { /* defaults remain usable */ }
      settings.loaded = true;
      applyTheme();
      applyLanguage();
      return;
    }
    await bind<TaskProgress>("task://progress", (event) => tasks.acceptProgress(event.payload));
    await bind<TaskCompletion>("task://completed", (event) => tasks.acceptCompletion(event.payload));
    await bind<TaskFailure>("task://failed", (event) => tasks.acceptFailure(event.payload));
    await bind<TaskCompletion>("task://cancelled", (event) => {
      tasks.acceptCompletion(event.payload);
      if (tasks.status) tasks.status.state = "cancelled";
    });
    await bind<string[]>("app://open-files", (event) => {
      if (event.payload[0]) void openContainer(event.payload[0]);
    });

    const savedTask = tasks.savedTaskId();
    if (savedTask) {
      try {
        const status = await api.status(savedTask);
        if (status) {
          tasks.restore(status);
          await router.replace({ name: "progress" });
        } else {
          tasks.reset();
        }
      } catch {
        tasks.reset();
      }
    }

    try { settings.settings = await api.getSettings(); } catch { /* defaults remain usable */ }
    settings.loaded = true;
    applyTheme();
    applyLanguage();
    // ADR-0040：静默检查只发一次版本清单请求；用户可在设置里关闭。
    if (settings.settings.autoCheckUpdates) updater.scheduleAutoCheck();

    try {
      const startupPaths = await api.takeStartupPaths();
      if (startupPaths[0]) await openContainer(startupPaths[0]);
    } catch { /* no startup file */ }

    // 启动直达：设置「启动页面 = 保险箱」时直接进入 manager（不覆盖任务恢复/启动文件跳转）。
    try {
      if (settings.settings.startupPage === "manager" && route.name === "home") {
        await router.replace({ name: "manager" });
      }
    } catch { /* defaults remain usable */ }

    media = window.matchMedia("(prefers-color-scheme: dark)");
    media.addEventListener("change", applyTheme);

    try { pending.value = await api.pendingTempFiles(); } catch { /* no startup prompt on read failure */ }
  } finally {
    // 启动跳转（任务恢复 / 启动文件 / 启动页面）全部落定后才放行首帧渲染。
    bootstrapped.value = true;
  }
});

onUnmounted(() => {
  unlisteners.forEach((unlisten) => unlisten());
  media?.removeEventListener("change", applyTheme);
});

async function clean() {
  const remaining = await api.cleanupTempFiles(pending.value);
  pending.value = remaining;
}
</script>

<template>
  <div v-if="!bootstrapped" class="app-boot" aria-busy="true"></div>
  <div v-else-if="isViewer" class="manager-shell is-viewer-shell"><RouterView /></div>
  <div v-else-if="isManager" class="manager-shell"><RouterView /></div>
  <div v-else class="app-shell">
    <AppTitleBar />
    <AppSidebar />
    <div class="content"><RouterView /></div>
    <TempCleanupDialog v-if="pending.length" :entries="pending" @clean="clean" @later="pending = []" />
  </div>
</template>
