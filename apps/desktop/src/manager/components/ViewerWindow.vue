<script setup lang="ts">
/**
 * ADR-0028：查看器独立窗口页（路由 `#/viewer/<assetId>`）。
 *
 * 每个查看器窗口是独立 WebView，持有自己的 Pinia 实例；这里把资产与票据写入该实例的
 * reader 字段（ReaderView / NovelReader 依赖它们），主窗口的状态不受影响。
 * 与 QuickView 的 preview 模式不同，查看器窗口是完整阅读器：保留目录、搜索、全屏，
 * 只禁用上一份/下一份资产步进。
 */
import { onBeforeUnmount, onMounted, ref } from "vue";
import { useRoute } from "vue-router";
import { CircleAlert, LoaderCircle } from "@lucide/vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import ReaderView from "./ReaderView.vue";
import { isTauriAvailable, errorMessage, managerApi } from "../api";
import { setManagerLanguage, useManagerI18n } from "../i18n";
import { useManagerStore } from "../store/manager";
import { readerKind } from "../utils/assets";
import type { Asset } from "../types";

const t = useManagerI18n();
const store = useManagerStore();
const route = useRoute();
const assetId = ref("");
const asset = ref<Asset | null>(null);
const loading = ref(true);
const error = ref("");
let lastActivityAt = 0;
let label = "";
let closing = false;
let unlisteners: Array<() => void> = [];

async function load() {
  if (!isTauriAvailable()) { error.value = t.value("tauriUnavailable"); loading.value = false; return; }
  assetId.value = String(route.params.assetId ?? "");
  if (!assetId.value) { error.value = t.value("viewerLoadFailed"); loading.value = false; return; }
  try {
    const detail = await managerApi.getAssetDetail(assetId.value);
    asset.value = detail;
    if (readerKind(detail) === "unsupported") { loading.value = false; return; }
    const opened = await managerApi.openViewerAssetReader(assetId.value);
    store.readerAsset = detail;
    store.readerTicket = opened;
    store.readerProgress = opened.progress ?? "";
    loading.value = false;
    await getCurrentWindow().setTitle(detail.name).catch(() => undefined);
    // 把票据登记到 Rust 侧窗口注册表：Rust 主动销毁窗口时会释放它。
    if (label) await managerApi.registerViewerTicket(label, opened.token).catch(() => undefined);
  } catch (cause) {
    // 会话已锁定或窗口打开失败：在窗内显示错误，不弹回主窗。
    error.value = errorMessage(cause);
    loading.value = false;
  }
}

function activity() {
  if (Date.now() - lastActivityAt < 1000) return;
  lastActivityAt = Date.now();
  void managerApi.recordActivity().catch(() => undefined);
}

async function persist() {
  // 进度为空时不写（后端也会跳过未变化的写入）。
  if (!store.readerAsset || !store.readerTicket || !store.readerProgress) return;
  await store.persistReaderProgress();
}

async function closeWindow() {
  if (closing) return;
  closing = true;
  await persist();
  if (label) { try { await managerApi.closeViewerWindow(label); return; } catch { /* fall through */ } }
  await getCurrentWindow().close().catch(() => undefined);
}

function onVisibilityChange() {
  if (document.visibilityState === "hidden") void persist();
}

// Windows 下窗口仅失焦（仍可见）时 visibilityState 不变，需额外监听窗口 blur。
function onBlur() {
  void persist();
}

onMounted(async () => {
  label = getCurrentWindow().label ?? "";
  document.documentElement.classList.add("is-viewer-window");
  setManagerLanguage(store.appearance.language);
  window.addEventListener("pointerdown", activity, { passive: true });
  window.addEventListener("keydown", activity);
  window.addEventListener("wheel", activity, { passive: true });
  window.addEventListener("blur", onBlur);
  document.addEventListener("visibilitychange", onVisibilityChange);
  // 原生标题栏关闭 / Alt+F4：先保存进度再关闭，避免丢失最近 30 秒。
  if (isTauriAvailable()) {
    // ADR-0028：先登记就绪——Rust 侧的加载看门狗据此区分「正常窗口」与「空壳窗口」。
    // 空壳窗口没有这段前端逻辑，只能由 Rust 在关闭请求时自行销毁。
    if (label) await managerApi.markViewerReady(label).catch(() => undefined);
    const unlisten = await getCurrentWindow().onCloseRequested(async (event) => {
      if (closing) return;
      event.preventDefault();
      await closeWindow();
    });
    unlisteners.push(unlisten);
    // 锁定事件触达所有窗口（ADR-0028 第 9 条）：会话已失效，直接关闭本窗口，不再保存。
    unlisteners.push(await listen("vault://locked", () => {
      closing = true;
      void getCurrentWindow().close().catch(() => undefined);
    }));
  }
  await load();
});

onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", activity);
  window.removeEventListener("keydown", activity);
  window.removeEventListener("wheel", activity);
  window.removeEventListener("blur", onBlur);
  document.removeEventListener("visibilitychange", onVisibilityChange);
  unlisteners.forEach((unlisten) => unlisten());
  unlisteners = [];
  const token = store.readerTicket?.token;
  store.readerTicket = null;
  if (token) void managerApi.closeAssetReader(token).catch(() => undefined);
});
</script>

<template>
  <div class="manager-app pv-viewer-window">
    <div v-if="loading" class="pv-viewer-state" role="status"><LoaderCircle :size="26" class="pv-spin" />{{ t("loading") }}</div>
    <div v-else-if="error" class="pv-viewer-state is-error" role="alert"><CircleAlert :size="30" /><p>{{ error }}</p><button class="pv-button" type="button" @click="closeWindow">{{ t("close") }}</button></div>
    <template v-else-if="asset">
      <div v-if="readerKind(asset) === 'unsupported'" class="pv-viewer-state is-error" role="alert"><CircleAlert :size="32" /><p>{{ t("unsupportedBody") }}</p><button class="pv-button" type="button" @click="closeWindow">{{ t("close") }}</button></div>
      <ReaderView v-else :asset="asset" viewer @close="closeWindow" />
    </template>
  </div>
</template>

<!-- ADR-0028：查看器窗口不加载 ManagerApp；与 ManagerApp 一样以 scoped 方式引入阅读器样式，保证 `:deep()` 选择器语义一致。 -->
<style scoped src="../styles.css"></style>
<style scoped>
/* 阅读器样式均挂在 .manager-app 下（故外层复用该类），但查看器窗口可缩到 480×360，需解除 700px 下限并改为纵向布局。 */
.pv-viewer-window { min-height: 0; display: flex; flex-direction: column; height: 100dvh; overflow: hidden; background: var(--bg-3); }
.pv-viewer-window :deep(.pv-main) { flex: 1; min-height: 0; }
.pv-viewer-state { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 14px; padding: 32px; color: var(--text); text-align: center; }
.pv-viewer-state p { margin: 0; max-width: 42ch; line-height: 1.6; color: color-mix(in srgb, var(--text) 72%, transparent); }
/* 查看器窗口带系统原生标题栏，外壳不应再有 10px 圆角，也不叠加 manager-shell 的壁纸晕染层。 */
:global(.is-viewer-shell) { border-radius: 0; }
</style>
<!-- 全局样式给 html/body/#app 设了 min-width: 820px；查看器窗口最小 480×360，需解除该下限。 -->
<!-- 注意：`:global(...)::before/::after` 写在 scoped 块里会被 Vue 错误编译成 `.is-viewer-shell { display: none }`（伪元素丢失），
     必须放在非 scoped 块里。 -->
<style>
html.is-viewer-window, html.is-viewer-window body, html.is-viewer-window #app {
  min-width: 0;
  min-height: 0;
}

.is-viewer-shell::before,
.is-viewer-shell::after {
  display: none;
}
</style>
