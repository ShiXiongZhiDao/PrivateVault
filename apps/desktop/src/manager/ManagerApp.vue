<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch, watchEffect } from "vue";
import { useRouter } from "vue-router";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Activity, Boxes, Check, CircleAlert, Clock3, Copy, FileKey2, FolderPlus, Grid2X2, House, Info,
  List, LockKeyhole, Monitor, Settings, ShieldCheck, Star, Trash2, X,
} from "@lucide/vue";
import CommandPalette from "./components/CommandPalette.vue";
import HomeView from "./components/HomeView.vue";
import QuickView from "./components/QuickView.vue";
import ManagerDialogs from "./components/ManagerDialogs.vue";
import ManagerDashboard from "./components/ManagerDashboard.vue";
import ManagerHome from "./components/ManagerHome.vue";
import ManagerTitleBar from "./components/ManagerTitleBar.vue";
import ManagerSidebar from "./components/ManagerSidebar.vue";
import ReaderView from "./components/ReaderView.vue";
import SettingsView from "./components/SettingsView.vue";
import TaskPanel from "./components/TaskPanel.vue";
import PvModal from "./components/PvModal.vue";
import WelcomeView from "./components/WelcomeView.vue";
import { managerLocale, useManagerI18n } from "./i18n";
import { managerApi } from "./api";
import { useManagerStore } from "./store/manager";
import { useSettingsStore } from "../stores/settings";
import { assetCategory, formatBytes, readerKind } from "./utils/assets";
import { useManagerTabs } from "./tabs";
import type { PaletteCommand } from "./menu";
import type { AppearanceSettings, Asset, AssetScope, Folder, ImportPreflight, ManagerDialogResult, ManagerDialogState, Tag } from "./types";

const store = useManagerStore();
const router = useRouter();
const settingsStore = useSettingsStore();
const t = useManagerI18n();
const view = ref<"home" | "settings" | "dashboard">("home");
const tasksOpen = ref(false);
const quickAsset = ref<Asset | null>(null);
const quickList = ref<Asset[]>([]);
const paletteOpen = ref(false);
const tabsStore = useManagerTabs();
const dialog = ref<ManagerDialogState | null>(null);
/** 容器导入的去重提示：预检发现重复时暂存本次批次，等待用户选择。 */
const pvltDuplicate = ref<{ paths: string[]; password: string; folderId: string | null; preflight: ImportPreflight } | null>(null);
/** 容器预检需要逐个解密容器，可能耗时数秒；期间导入对话框必须给出可见反馈。 */
const pvltChecking = ref(false);
let pvltRequest = 0;
const pvltDuplicateFileCount = computed(() => pvltDuplicate.value?.preflight.duplicates.reduce((total, group) => total + group.paths.length, 0) ?? 0);
const locale = computed(() => managerLocale.value === "zh" ? "zh-CN" : "en-US");
const resetNew = ref("");
const resetConfirm = ref("");
const resetError = ref("");
const initialVaultPath = ref<string | null>(null);
let switchingVault = false;
let lastActivity = Date.now();
let lastActivitySent = 0;
let autoLockTimer: number | undefined;

const novelReaderOpen = computed(() => {
  const asset = store.readerAsset;
  if (!asset) return false;
  const kind = readerKind(asset);
  return kind === "text" || kind === "epub";
});

const windowTitle = computed(() => {
  if (store.status.locked) return `${t.value("appName")} ${t.value("managerName")} — ${t.value("welcome")}`;
  if (store.readerAsset) return `${store.readerAsset.name} — ${t.value("appName")}`;
  return `${view.value === "settings" ? t.value("settings") : store.info?.vaultName ?? t.value("appName")} — ${t.value("appName")}`;
});

watchEffect(() => {
  if (!("__TAURI_INTERNALS__" in window)) return;
  void getCurrentWindow().setTitle(windowTitle.value).catch(() => undefined);
});

function activity() {
  lastActivity = Date.now();
  if (!store.isMock && Date.now() - lastActivitySent > 1000) {
    lastActivitySent = Date.now();
    void managerApi.recordActivity().catch(() => undefined);
  }
}
function navigate(scope: AssetScope) { view.value = "home"; tabsStore.push(scope); store.setScope(scope); }
watch(() => store.status.locked, (locked) => {
  if (locked) {
    tabsStore.reset();
    quickAsset.value = null;
    paletteOpen.value = false;
    // 退出/锁定后队列面板必须收起：任务已被清空，留着空壳只会挡住安全门。
    tasksOpen.value = false;
    previousActive.value = 0;
    // 普通锁定（自动/手动/任务）后回到当前保险箱解锁界面；「切换保险箱」显示列表。
    initialVaultPath.value = switchingVault ? null : store.lastVaultPath;
  } else tabsStore.ensure(store.scope);
});
function quickStep(delta: number) {
  if (!quickAsset.value) return;
  const index = quickList.value.findIndex((asset) => asset.id === quickAsset.value?.id);
  if (index < 0) return;
  const next = quickList.value[Math.max(0, Math.min(quickList.value.length - 1, index + delta))];
  if (next) quickAsset.value = next;
}
const quickIndex = computed(() => quickAsset.value ? quickList.value.findIndex((asset) => asset.id === quickAsset.value?.id) : -1);
const quickCanPrev = computed(() => quickIndex.value > 0);
const quickCanNext = computed(() => quickIndex.value >= 0 && quickIndex.value < quickList.value.length - 1);
const paletteCommands = computed<PaletteCommand[]>(() => [
  { id: "home", label: t.value("homePage"), icon: House, run: () => navigate({ kind: "home" }) },
  { id: "all", label: t.value("allAssets"), icon: Boxes, run: () => navigate({ kind: "all" }) },
  { id: "dashboard", label: t.value("dashboard"), icon: Activity, run: () => { view.value = "dashboard"; } },
  { id: "recent", label: t.value("recent"), icon: Clock3, run: () => navigate({ kind: "recent" }) },
  { id: "favorites", label: t.value("favorites"), icon: Star, run: () => navigate({ kind: "favorites" }) },
  { id: "trash", label: t.value("trash"), icon: Trash2, run: () => navigate({ kind: "trash" }) },
  { id: "grid", label: t.value("gridView"), icon: Grid2X2, run: () => store.setViewMode("grid") },
  { id: "list", label: t.value("listView"), icon: List, run: () => store.setViewMode("list") },
  { id: "new-folder", label: t.value("newFolder"), icon: FolderPlus, run: () => openDialog({ kind: "folder", mode: "create", parentId: store.scope.kind === "folder" ? store.scope.id ?? null : null }) },
  { id: "import-pvlt", label: t.value("importPvlt"), icon: FileKey2, run: () => openDialog({ kind: "importPvlt" }) },
  { id: "settings", label: t.value("settings"), icon: Settings, run: () => { view.value = "settings"; } },
  { id: "tasks", label: t.value("tasks"), icon: Activity, run: () => { tasksOpen.value = !tasksOpen.value; } },  { id: "theme", label: t.value("theme"), hint: t.value("appearanceHint"), icon: Monitor, run: () => {
    const order = ["system", "light", "dark"] as const;
    appearance({ theme: order[(order.indexOf(settingsStore.settings.theme as (typeof order)[number]) + 1) % order.length] });
  } },
  { id: "lock", label: t.value("lock"), icon: LockKeyhole, run: () => { if (store.activeTasks.length) assetDialog("lock", []); else void store.lock(); } },
]);
/** ADR-0035：任务开始即自动浮现队列面板，不再让用户手动找入口、干等着以为坏了。
 *  仅在「从无活动任务变为有」时打开，避免用户主动关闭后又被反复弹开。 */
const previousActive = ref(0);
watch(() => store.activeTasks.length, (count) => {
  if (count > 0 && previousActive.value === 0) tasksOpen.value = true;
  previousActive.value = count;
});
function onGlobalKey(event: KeyboardEvent) {
  if (!(event.ctrlKey || event.metaKey)) return;
  const key = event.key.toLocaleLowerCase();
  if (key === "k") {
    event.preventDefault();
    paletteOpen.value = !paletteOpen.value;
    return;
  }
  if (store.status.locked) return;
  if (key === "t" && !event.shiftKey) {
    event.preventDefault();
    openTab(store.scope);
  } else if (key === "w" && !event.shiftKey) {
    event.preventDefault();
    closeActiveTab();
  } else if (event.key === "Tab") {
    event.preventDefault();
    cycleTab(event.shiftKey ? -1 : 1);
  }
}
function openTab(scope: AssetScope) {
  const tab = tabsStore.newTab(scope);
  view.value = "home";
  store.setScope(tab.history[tab.index]);
}
function closeActiveTab() {
  const active = tabsStore.activeTab.value;
  if (!active) return;
  view.value = "home";
  const next = tabsStore.close(active.id);
  if (next) store.setScope(next.history[next.index]);
  else {
    const tab = tabsStore.newTab({ kind: "all" });
    store.setScope(tab.history[tab.index]);
  }
}
function cycleTab(delta: number) {
  const tabs = tabsStore.tabs.value;
  if (tabs.length < 2) return;
  const index = tabs.findIndex((tab) => tab.id === tabsStore.activeTab.value?.id);
  const active = tabsStore.activate(tabs[(index + delta + tabs.length) % tabs.length].id);
  view.value = "home";
  if (active) store.setScope(active.history[active.index]);
}
function openQuickView(asset: Asset, list?: Asset[]) {
  if (assetCategory(asset) === "video") {
    void store.openReader(asset);
    return;
  }
  quickAsset.value = asset;
  quickList.value = list && list.length ? [...list] : store.assets.length ? [...store.assets] : [asset];
}
function backToMain() {
  if (store.status.locked) { tasksOpen.value = false; router.push("/"); return; }
  // 离开保险箱即收起队列面板，避免在安全门/单文件页残留空面板。
  tasksOpen.value = false;
  previousActive.value = 0;
  if (store.activeTasks.length) assetDialog("lock", []);
  else void store.lock();
  router.push("/");
}
async function switchVault() {
  if (store.status.locked) return;
  if (store.activeTasks.length) { assetDialog("lock", []); return; }
  switchingVault = true;
  await store.lock();
  switchingVault = false;
  initialVaultPath.value = null;
}
function openAssetFrom(payload: { asset: Asset; list: Asset[] }) {
  openQuickView(payload.asset, payload.list);
}
function openDialog(state: ManagerDialogState) { dialog.value = state; }
function folderAction(action: "rename" | "move" | "delete", folder: Folder) {
  openDialog({ kind: "folder", mode: action, folderId: folder.id, parentId: folder.parentId });
}
function tagAction(action: "rename" | "delete", tag: Tag) { openDialog({ kind: "tag", mode: action, tagId: tag.id }); }
function assetDialog(kind: "move" | "tags" | "delete" | "restore" | "purge" | "exportPvlt" | "exportPlain" | "lock", ids: string[]) {
  if (kind === "lock") { openDialog({ kind: "assetBatch", action: "lock", ids: [] }); return; }
  const groups = kind === "restore" || kind === "purge" ? ids : undefined;
  openDialog({ kind: "assetBatch", action: kind, ids, groups });
}
function openReader(asset: Parameters<typeof store.openReader>[0]) { void store.openReader(asset); }
function appearance(patch: Partial<AppearanceSettings>) {
  // ADR-0024：主题切换改走单一权威（settings store.applyThemeSetting：内存 + 后端 ThemeSetting，App.vue applyTheme 写 data-theme）；
  // 皮肤（doorSkin）仍走 manager store（内存 + dataset.skin + localStorage 同步）。
  if (patch.theme) settingsStore.applyThemeSetting(patch.theme);
  if (patch.doorSkin) store.setAppearance({ doorSkin: patch.doorSkin });
}

async function confirmDialog(result: ManagerDialogResult) {
  try {
    if (result.kind === "folder") {
      if (result.mode === "create") await store.createFolder(result.name, result.parentId);
      else if (result.mode === "rename") await store.renameFolder(result.folderId ?? "", result.name);
      else if (result.mode === "move") await store.moveFolder(result.folderId ?? "", result.parentId);
      else await store.deleteFolder(result.folderId ?? "");
    } else if (result.kind === "tag") {
      if (result.mode === "create") await store.createTag(result.name);
      else if (result.mode === "rename") await store.renameTag(result.tagId ?? "", result.name);
      else await store.deleteTag(result.tagId ?? "");
    } else if (result.kind === "importPvlt") {
      await startPvltImport(result.paths, result.password, result.folderId);
    } else if (result.action === "move") await store.moveAssets(result.ids, result.folderId ?? "");
    else if (result.action === "tags") {
      if (result.remove) await store.removeTags(result.ids, result.tagIds ?? []);
      else await store.assignTags(result.ids, result.tagIds ?? []);
    } else if (result.action === "delete") await store.softDeleteAssets(result.ids);
    else if (result.action === "restore") await store.restoreTrash(result.groups ?? result.ids);
    else if (result.action === "purge") await store.purgeTrash(result.groups ?? result.ids);
    else if (result.action === "exportPvlt") await store.exportPvlt(result.ids, result.password ?? "", result.destDir ?? "");
    else if (result.action === "exportPlain") await store.exportPlain(result.ids, result.destDir ?? "");
    else if (result.action === "lock") await store.lock();
  } catch { /* The store exposes the safe category/code and keeps the vault usable. */ }
  finally { dialog.value = null; }
}

/** ADR-0036 决策 4 修订：容器导入先预检明文哈希，有重复时给出与「导入文件」一致的提示。 */
async function startPvltImport(paths: string[], password: string, folderId: string | null) {
  // 预检要逐个解密容器，容器大时可能好几秒。期间对话框保持打开并显示「正在检查重复文件」，
  // 否则用户看到的是一动不动、也不报错的窗口，会以为程序卡死。
  const request = ++pvltRequest;
  pvltChecking.value = true;
  let preflight: ImportPreflight | null = null;
  try {
    preflight = await managerApi.preflightImportPvlt(paths, password);
  } catch {
    // 预检是建议性的：单个容器打不开时引擎会略过它，整批仍可导入。
    // 但整批都无法预检（取消、会话失效等）要让用户知道，不能静默。
    if (request === pvltRequest) store.notify(t.value("preflightFailed"), "info");
  } finally {
    if (request === pvltRequest) pvltChecking.value = false;
  }
  if (request !== pvltRequest) return;
  if (preflight?.duplicates.length) {
    pvltDuplicate.value = { paths, password, folderId, preflight };
    return;
  }
  await store.importPvltBatch(paths, password, folderId);
}

function confirmPvltImport(skipDuplicates: boolean) {
  const batch = pvltDuplicate.value;
  pvltDuplicate.value = null;
  if (batch) void store.importPvltBatch(batch.paths, batch.password, batch.folderId, skipDuplicates);
}

/** 关闭对话框。预检还在跑时递增请求号，丢弃其结果，避免用户取消后仍触发导入。 */
function closeDialog() {
  if (pvltChecking.value) {
    pvltRequest += 1;
    pvltChecking.value = false;
  }
  dialog.value = null;
}

async function submitPasswordReset() {
  if (!resetNew.value || resetNew.value !== resetConfirm.value) {
    resetError.value = t.value("confirmPassword");
    return;
  }
  try {
    await store.resetPassword(resetNew.value);
    resetNew.value = "";
    resetConfirm.value = "";
    resetError.value = "";
  } catch {
    /* The store exposes the safe category/code. */
  }
}
function cancelPasswordReset() {
  resetNew.value = "";
  resetConfirm.value = "";
  resetError.value = "";
  void store.lock();
}
async function copyRecovery() {
  try {
    await navigator.clipboard.writeText(store.pendingRecoveryCode);
    store.notify(t.value("copied"), "success");
  } catch {
    /* Clipboard may be unavailable; the code is visible for manual copying. */
  }
}

function beforeUnload(event: BeforeUnloadEvent) {
  if (store.activeTasks.length) { event.preventDefault(); event.returnValue = ""; }
}
function pageHide() {
  if (!store.status.locked) void store.lock();
}
async function checkAutoLock() {
  if (store.status.locked || store.mustResetPassword || !store.vaultSettings.autoLockMinutes) return;
  if (!store.isMock) {
    try {
      if (await managerApi.getVideoPlayerActive()) {
        lastActivity = Date.now();
        return;
      }
    } catch { return; /* Backend auto-lock remains authoritative. */ }
  }
  if (Date.now() - lastActivity >= store.vaultSettings.autoLockMinutes * 60_000) void store.lock();
}

onMounted(async () => {
  await store.initialize();
  await store.connectEvents();
  await store.loadVaultRegistry();
  if (store.status.locked) {
    // 启动直达：上次保险箱存在则直接进入其解锁界面（同 vault_id 多路径时取最近使用的）。
    const lastVaultId = settingsStore.settings.lastVaultId;
    const matches = lastVaultId ? store.registry.filter((entry) => entry.vaultId === lastVaultId) : [];
    const last = [...matches].sort((a, b) => b.lastUsedAt - a.lastUsedAt)[0];
    initialVaultPath.value = last?.path ?? null;
  }
  window.addEventListener("pointerdown", activity, { passive: true });
  window.addEventListener("keydown", activity);
  window.addEventListener("keydown", onGlobalKey);
  window.addEventListener("play", activity, true);
  window.addEventListener("timeupdate", activity, true);
  window.addEventListener("pv-media-activity", activity);
  window.addEventListener("scroll", activity, true);
  window.addEventListener("beforeunload", beforeUnload);
  window.addEventListener("pagehide", pageHide);
  autoLockTimer = window.setInterval(() => void checkAutoLock(), 15_000);
});
onBeforeUnmount(() => {
  window.clearInterval(autoLockTimer);
  window.removeEventListener("pointerdown", activity);
  window.removeEventListener("keydown", activity);
  window.removeEventListener("keydown", onGlobalKey);
  window.removeEventListener("play", activity, true);
  window.removeEventListener("timeupdate", activity, true);
  window.removeEventListener("pv-media-activity", activity);
  window.removeEventListener("scroll", activity, true);
  window.removeEventListener("beforeunload", beforeUnload);
  window.removeEventListener("pagehide", pageHide);
  store.dispose();
  if (!store.status.locked) void store.lock();
});
</script>

<template>
  <div class="manager-app" :class="{ 'is-locked': store.status.locked, 'pv-unlock-enter': !store.status.locked && store.appearance.unlockEnterAnimation }">
    <a class="pv-skip-link" href="#manager-main">{{ t("skipContent") }}</a>
    <div class="pv-app-body">
      <ManagerSidebar v-if="!store.status.locked && !store.readerFullscreen && !novelReaderOpen" :dashboard-active="view === 'dashboard'" :settings-active="view === 'settings'" :scopes-active="view === 'home'" :vault-name="store.info?.vaultName ?? t('appName')" :info="store.info" :folders="store.folders" :tags="store.tags" :scope="store.scope" :settings="store.vaultSettings" :appearance="store.appearance" @navigate="navigate" @settings="view = 'settings'" @lock="store.activeTasks.length ? assetDialog('lock', []) : store.lock()" @new-folder="openDialog({ kind: 'folder', mode: 'create', parentId: $event })" @new-tag="openDialog({ kind: 'tag', mode: 'create' })" @folder-action="folderAction" @tag-action="tagAction" @appearance="appearance" @dashboard="view = 'dashboard'" @switch-vault="switchVault" @back-to-app="backToMain" />
      <div class="pv-main-col">
        <ManagerTitleBar v-if="!store.readerFullscreen" :show-tabs="view === 'home' && store.scope.kind !== 'home'" @palette="paletteOpen = true" />
        <WelcomeView v-if="store.status.locked" :status="store.status" :init-error="store.initError" :is-mock="store.isMock" :registry="store.registry" :initial-vault-path="initialVaultPath" @appearance="appearance" @single-file="store.isMock ? store.notify(t('singleFileBody'), 'info') : router.push('/')" />
        <ReaderView v-else-if="store.readerAsset" :asset="store.readerAsset" @close="store.closeReader()" />
        <SettingsView v-else-if="view === 'settings'" />
        <ManagerDashboard v-else-if="view === 'dashboard'" @quick-view="openAssetFrom" />
        <ManagerHome v-else-if="store.scope.kind === 'home'" @navigate="navigate" @new-folder="openDialog({ kind: 'folder', mode: 'create', parentId: $event })" @open-asset="openAssetFrom" />
        <HomeView v-else @tasks="tasksOpen = !tasksOpen" @navigate="navigate" @new-folder="openDialog({ kind: 'folder', mode: 'create', parentId: $event })" @new-tag="openDialog({ kind: 'tag', mode: 'create' })" @import-pvlt="openDialog({ kind: 'importPvlt' })" @asset-dialog="assetDialog" @open-reader="openReader" @folder-action="folderAction" @quick-view="openQuickView" />
      </div>
    </div>
    <div v-if="store.pendingRecoveryCode && !store.status.locked" class="pv-modal-overlay" role="presentation">
      <section class="pv-modal" role="dialog" aria-modal="true" aria-labelledby="recovery-setup-title">
        <header class="pv-modal-head"><span class="pv-modal-icon"><ShieldCheck :size="18" /></span><div class="pv-modal-heading"><h2 id="recovery-setup-title">{{ t("recoverySetupTitle") }}</h2><p>{{ t("recoverySetupBody") }}</p></div></header>
        <div class="pv-modal-body">
          <p class="pv-recovery-code">{{ store.pendingRecoveryCode }}</p>
          <p class="pv-alert pv-alert-warning"><Info :size="17" /><span>{{ t("recoveryClipboardWarning") }}</span></p>
        </div>
        <footer class="pv-modal-actions">
          <button class="pv-button" type="button" @click="copyRecovery"><Copy :size="15" />{{ t("copy") }}</button>
          <button class="pv-button" type="button" :disabled="Boolean(store.busy)" @click="store.skipRecoverySetup()">{{ t("skip") }}</button>
          <button class="pv-button pv-button-primary" type="button" :disabled="store.busy === 'recovery'" @click="store.confirmRecoverySetup()"><Check :size="15" />{{ t("savedRecovery") }}</button>
        </footer>
      </section>
    </div>
    <div v-if="store.mustResetPassword && !store.status.locked" class="pv-modal-overlay" role="presentation">
      <form class="pv-modal" role="dialog" aria-modal="true" aria-labelledby="reset-password-title" @submit.prevent="submitPasswordReset">
        <header class="pv-modal-head"><span class="pv-modal-icon"><LockKeyhole :size="18" /></span><div class="pv-modal-heading"><h2 id="reset-password-title">{{ t("resetPasswordTitle") }}</h2><p>{{ t("resetPasswordBody") }}</p></div></header>
        <div class="pv-modal-body">
          <label class="pv-field"><span>{{ t("newPassword") }}</span><input v-model="resetNew" type="password" autocomplete="new-password" required autofocus /></label>
          <label class="pv-field"><span>{{ t("confirmPassword") }}</span><input v-model="resetConfirm" type="password" autocomplete="new-password" required /></label>
          <p v-if="resetNew && resetNew.length < 8" class="pv-alert pv-alert-warning"><Info :size="17" /><span>{{ t("weakPasswordWarning") }}</span></p>
          <p v-if="resetError" class="pv-field-error" role="alert">{{ resetError }}</p>
        </div>
        <footer class="pv-modal-actions">
          <button class="pv-button" type="button" @click="cancelPasswordReset">{{ t("cancel") }}</button>
          <button class="pv-button pv-button-primary" type="submit" :disabled="store.busy === 'password'"><Check :size="15" />{{ t("resetPassword") }}</button>
        </footer>
      </form>
    </div>
    <TaskPanel v-if="!store.status.locked" :open="tasksOpen" :tasks="store.tasks" :busy="Boolean(store.busy)" @close="tasksOpen = false" @cancel="store.cancelTask($event)" />
    <!-- ADR-0036 决策 4 修订：容器导入的去重提示，与「导入文件」同一套三选一语义 -->
    <PvModal :open="Boolean(pvltDuplicate) && !store.status.locked" :title="t('duplicateTitle')" :description="t('pvltDuplicateBody', { groups: pvltDuplicate?.preflight.duplicates.length ?? 0, files: pvltDuplicateFileCount })" @close="pvltDuplicate = null">
      <ul class="pv-duplicate-list">
        <li v-for="group in pvltDuplicate?.preflight.duplicates ?? []" :key="group.hash"><strong>{{ group.name }}</strong><span>{{ formatBytes(group.size, locale) }} · {{ group.paths.length }} ×</span><small>{{ group.existingAssetIds.length ? t("duplicateExisting") : t("duplicateBatch") }}</small></li>
      </ul>
      <template #footer><button class="pv-button" type="button" @click="pvltDuplicate = null">{{ t("cancel") }}</button><button class="pv-button" type="button" @click="confirmPvltImport(false)">{{ t("importAll") }}</button><button class="pv-button pv-button-primary" type="button" @click="confirmPvltImport(true)">{{ t("skipDuplicates") }}</button></template>
    </PvModal>
    <ManagerDialogs :state="dialog" :folders="store.folders" :tags="store.tags" :busy="Boolean(store.busy)" :checking="pvltChecking" @close="closeDialog" @confirm="confirmDialog" />
    <QuickView v-if="quickAsset && !store.status.locked" :asset="quickAsset" :can-prev="quickCanPrev" :can-next="quickCanNext" @close="quickAsset = null" @prev="quickStep(-1)" @next="quickStep(1)" />
    <CommandPalette v-if="paletteOpen && !store.status.locked" :commands="paletteCommands" @close="paletteOpen = false" />
    <div v-if="store.toast" class="pv-toast" :data-tone="store.toast.tone" role="status"><Check v-if="store.toast.tone === 'success'" :size="17" /><CircleAlert v-else-if="store.toast.tone === 'error'" :size="17" /><Info v-else :size="17" /><span>{{ store.toast.message }}</span><button class="pv-icon-button" type="button" :aria-label="t('close')" @click="store.toast = null"><X :size="15" /></button></div>
  </div>
</template>

<style src="./skin-tokens.css"></style>
<style scoped src="./styles.css"></style>
