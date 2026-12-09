import { computed, ref } from "vue";
import { defineStore } from "pinia";
import { ManagerCommandError, errorMessage, managerApi, managerMockMode, resolvePlayerColors } from "../api";
import { errorCategoryKey, managerLocale, setManagerLanguage, useManagerI18n } from "../i18n";
import { APPEARANCE_KEY, DEFAULT_DOOR_SKIN, loadDoorSkin } from "../appearance";
import type {
  AppearanceSettings, Asset, AssetDetail, AssetPage, AssetScope, AssetSort, Folder, ManagerTask,
  ManagerTaskEvent, ManagerTaskType, ProgressChangedEvent, ReaderTicket, RegistryEntry, Tag, VaultInfo, VaultSettings, VaultStatus,
} from "../types";
import { ROOT_FOLDER_ID } from "../types";
import { assetCategory, readerKind, unsupportedKey } from "../utils/assets";

const DEFAULT_SETTINGS: VaultSettings = { autoLockMinutes: 10, defaultSort: 1, viewMode: 0 };
const THUMBNAIL_CACHE_LIMIT = 100;

function loadAppearance(): AppearanceSettings {
  try {
    const saved = JSON.parse(localStorage.getItem(APPEARANCE_KEY) ?? "null") as Partial<AppearanceSettings> | null;
    if (saved && ["system", "light", "dark"].includes(saved.theme ?? "") && ["system", "en", "zh"].includes(saved.language ?? "")) {
      return {
        theme: saved.theme as AppearanceSettings["theme"],
        language: saved.language as AppearanceSettings["language"],
        // 皮肤校验单一来源：manager/appearance.ts loadDoorSkin（main.ts 与 store 共用）
        doorSkin: loadDoorSkin(),
        // ADR-0025：解锁入场动画开关，非法/缺失回退默认开启
        unlockEnterAnimation: typeof saved.unlockEnterAnimation === "boolean" ? saved.unlockEnterAnimation : true,
      };
    }
  } catch { /* Non-sensitive defaults remain usable when storage is unavailable. */ }
  return { theme: "system", language: "system", doorSkin: DEFAULT_DOOR_SKIN, unlockEnterAnimation: true };
}

function sortFromSettings(settings: VaultSettings): AssetSort {
  const fields: AssetSort["field"][] = ["name", "importedAt", "size", "type"];
  return { field: fields[settings.defaultSort] ?? "name", direction: "asc" };
}

function viewFromSettings(settings: VaultSettings): "grid" | "list" {
  return settings.viewMode === 1 ? "list" : "grid";
}

export const useManagerStore = defineStore("privatevault-manager", () => {
  const t = useManagerI18n();
  const status = ref<VaultStatus>({ locked: true, path: null, formatVersion: 1 });
  const info = ref<VaultInfo | null>(null);
  const registry = ref<RegistryEntry[]>([]);
  const vaultSettings = ref<VaultSettings>({ ...DEFAULT_SETTINGS });
  const folders = ref<Folder[]>([]);
  const tags = ref<Tag[]>([]);
  const assets = ref<Asset[]>([]);
  const total = ref(0);
  const snapshotGeneration = ref(0);
  const page = ref(0);
  const pageSize = ref(48);
  const scope = ref<AssetScope>({ kind: "home" });
  const query = ref("");
  const sort = ref<AssetSort>({ field: "name", direction: "asc" });
  const viewMode = ref<"grid" | "list">("grid");
  const selectedIds = ref<string[]>([]);
  const sessionHistory = ref<Array<{ asset: Asset; at: number }>>([]);
  const sessionOpens = ref<Record<string, { asset: Asset; count: number }>>({});
  const selectionAnchor = ref<string | null>(null);
  /** ADR-0033：最近导入 5 条（ManagerHome 首页区域），解锁预热时预取，组件优先读此字段 */
  const recentAssets = ref<Asset[]>([]);
  /** ADR-0033：预热快照已写入标记——loadHome 据此短路，避免解锁后重复请求 */
  const warmReady = ref(false);
  const activeAssetId = ref<string | null>(null);
  const detail = ref<AssetDetail | null>(null);
  const loading = ref(false);
  const initializing = ref(false);
  const initialized = ref(false);
  const initError = ref("");
  const error = ref("");
  const busy = ref<string | null>(null);
  /** 最近一次解锁的保险箱路径：普通锁定后回到其解锁界面（切换保险箱除外）。 */
  const lastVaultPath = ref<string | null>(null);
  const mustResetPassword = ref(false);
  const pendingRecoveryCode = ref("");
  const toast = ref<{ message: string; tone: "info" | "success" | "error" } | null>(null);
  const tasks = ref<ManagerTask[]>([]);
  const readerAsset = ref<Asset | null>(null);
  const readerTicket = ref<ReaderTicket | null>(null);
  const readerUnsupported = ref<string | null>(null);
  const readerProgress = ref("");
  const readerFullscreen = ref(false);
  const progressSavedAt = ref(0);
  const thumbnails = ref<Record<string, string>>({});
  const thumbnailTokens = ref<Record<string, string>>({});
  const thumbnailInFlight = new Set<string>();
  /** 缩略图加载失败次数：1 次重开票据，2 次重建记录，超过即回退图标，避免坏记录反复触发视频解码。 */
  const thumbnailFailures = new Map<string, number>();
  const knownTrashGroups = ref<string[]>([]);
  const appearance = ref<AppearanceSettings>(loadAppearance());
  /** 延迟解锁（ADR-0023）：校验通过后暂不切换锁定态，等待金库门动画播完再真正解锁。 */
  const unlockPending = ref<{ path: string; formatVersion: number; mustResetPassword: boolean } | null>(null);
  const activeTasks = computed(() => tasks.value.filter((task) => ["pending", "running", "cancelling"].includes(task.state)));
  const selectedAssets = computed(() => assets.value.filter((asset) => selectedIds.value.includes(asset.id)));
  const currentPageCount = computed(() => Math.max(1, Math.ceil(total.value / pageSize.value)));
  const isMock = managerMockMode;
  let assetRequest = 0;
  let sessionGeneration = 0;
  /** ADR-0033：预热令牌——openVault 成功时递增；abortUnlock / lock / clearSensitive 递增作废 */
  let warmToken = 0;
  let readerRequest = 0;
  let toastTimer: number | undefined;
  const pollTimers = new Map<string, number>();
  let eventUnsubscribe: (() => void) | undefined;

  function notify(message: string, tone: "info" | "success" | "error" = "info") {
    toast.value = { message, tone };
    window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => { toast.value = null; }, 4200);
  }

  function sessionIsCurrent(generation: number): boolean {
    return generation === sessionGeneration && !status.value.locked;
  }

  async function closeReaderTicket(ticket: ReaderTicket | null): Promise<void> {
    if (!ticket) return;
    try { await managerApi.closeAssetReader(ticket.token); } catch { /* Lock/expiry may already invalidate the ticket. */ }
  }

  function applyAppearance() {
    // ADR-0024：data-theme 以 settings store / 后端 ThemeSetting 为唯一权威（App.vue applyTheme 写入），此处不再写 dataset.theme。
    document.documentElement.dataset.skin = appearance.value.doorSkin;
    setManagerLanguage(appearance.value.language);
    try { localStorage.setItem(APPEARANCE_KEY, JSON.stringify(appearance.value)); } catch { /* Optional preference persistence. */ }
  }

  function setAppearance(patch: Partial<AppearanceSettings>) {
    appearance.value = { ...appearance.value, ...patch };
    applyAppearance();
  }

  async function perform<T>(key: string, action: () => Promise<T>, success?: string): Promise<T> {
    busy.value = key;
    error.value = "";
    try {
      const result = await action();
      if (success) notify(t.value(success), "success");
      return result;
    } catch (cause) {
      error.value = errorMessage(cause);
      notify(error.value, "error");
      throw cause;
    } finally {
      busy.value = null;
    }
  }

  async function initialize() {
    if (initialized.value || initializing.value) return;
    initializing.value = true;
    applyAppearance();
    try {
      status.value = await managerApi.getVaultStatus();
      initialized.value = true;
      if (!status.value.locked) await loadHome();
    } catch (cause) {
      initError.value = errorMessage(cause);
    } finally {
      initializing.value = false;
    }
  }

  /** 加载保险箱注册表（解锁前可读），按最后使用时间倒序。 */
  async function loadVaultRegistry() {
    try {
      const entries = await managerApi.listVaults();
      registry.value = [...entries].sort((a, b) => b.lastUsedAt - a.lastUsedAt);
    } catch (cause) {
      error.value = errorMessage(cause);
    }
  }

  /** 将已有 .pvmvault 目录加入注册表。 */
  async function registerVault(path: string): Promise<RegistryEntry | null> {
    try {
      const entry = await managerApi.registerVault(path);
      await loadVaultRegistry();
      return entry;
    } catch (cause) {
      error.value = errorMessage(cause);
      throw cause;
    }
  }

  /** 从注册表移除条目（不删保险箱）。 */
  async function unregisterVault(path: string) {
    await perform("registry", async () => {
      await managerApi.unregisterVault(path);
      await loadVaultRegistry();
    });
  }

  /** 删除保险箱（密码/恢复码验证 + 物理删除，不可恢复）。 */
  async function deleteVault(path: string, password?: string, recoveryCode?: string) {
    await perform("delete", async () => {
      await managerApi.deleteVault(path, password, recoveryCode);
      await loadVaultRegistry();
      if (status.value.path === path) {
        status.value = { locked: true, path: null, formatVersion: 1 };
        lastVaultPath.value = null;
      }
    });
  }

  /** 重命名保险箱（解锁态）。 */
  async function renameVault(newName: string) {
    await perform("rename", async () => {
      info.value = await managerApi.renameVault(newName);
      status.value = await managerApi.getVaultStatus();
      lastVaultPath.value = status.value.path;
      await loadVaultRegistry();
    }, "vaultRenamed");
  }

  /** ADR-0033：解锁前预热首页数据（后端已通过密码校验、UI 仍在门页动画期间）。
   *  预热用独立 warmToken 校验，绕过 status.locked 守卫；任何取消/锁定都会作废结果。
   *  只拉 info/settings/folders/tags + 最近导入 5 条，不含缩略图与资产分页（首页不消费）。 */
  async function warmHome() {
    if (!status.value.locked) return; /* 只在「已校验、仍锁定」窗口内发起预热 */
    const token = ++warmToken;
    /* 归属校验只看 token：token 仅在 openVault 成功（新一次解锁）与取消/锁定时递增，
       因此 confirmUnlock 之后（locked 已变 false）仍应采用本次预热结果，避免慢请求被白白丢弃。 */
    const isCurrent = () => token === warmToken;
    try {
      const [nextInfo, nextSettings, nextFolders, nextTags, recentPage] = await Promise.all([
        managerApi.getVaultInfo(), managerApi.getVaultSettings(), managerApi.listFolders(), managerApi.listTags(),
        managerApi.listAssets({ query: "", filter: {}, sort: { field: "importedAt", direction: "desc" }, offset: 0, limit: 5 }),
      ]);
      if (!isCurrent()) return;
      info.value = nextInfo;
      vaultSettings.value = nextSettings;
      folders.value = nextFolders;
      tags.value = nextTags;
      recentAssets.value = recentPage.assets;
      warmReady.value = true;
    } catch {
      /* 预热是纯优化：失败静默丢弃，解锁后 loadHome() 照常加载并在解锁态报错 */
    }
  }

  async function loadHome() {
    if (status.value.locked) return;
    const generation = sessionGeneration;
    /* ADR-0033：预热已备好有效快照时短路，不再重复请求；资产列表仍交给 loadAssets 统一处理
       （home scope 下它会清空列表，非 home 下正常加载） */
    if (warmReady.value && info.value) {
      warmReady.value = false;
      sort.value = sortFromSettings(vaultSettings.value);
      viewMode.value = viewFromSettings(vaultSettings.value);
      await loadAssets();
      return;
    }
    const [nextInfo, nextSettings, nextFolders, nextTags] = await Promise.all([
      managerApi.getVaultInfo(), managerApi.getVaultSettings(), managerApi.listFolders(), managerApi.listTags(),
    ]);
    if (!sessionIsCurrent(generation)) return;
    info.value = nextInfo;
    vaultSettings.value = nextSettings;
    folders.value = nextFolders;
    tags.value = nextTags;
    sort.value = sortFromSettings(nextSettings);
    viewMode.value = viewFromSettings(nextSettings);
    await loadAssets();
  }

  function filterForScope() {
    const current = scope.value;
    if (current.kind === "recent") return { recent: true };
    if (current.kind === "favorites") return { favoriteOnly: true };
    if (current.kind === "category") return { category: current.category };
    if (current.kind === "folder") return { folderId: current.id };
    if (current.kind === "tag") return { tagIds: current.id ? [current.id] : [] };
    if (current.kind === "trash") return { trash: true };
    if (current.kind === "all") return query.value.trim() ? {} : { folderId: ROOT_FOLDER_ID };
    return {};
  }

  async function loadAssets() {
    if (status.value.locked) return;
    if (scope.value.kind === "home") {
      assets.value = [];
      total.value = 0;
      loading.value = false;
      return;
    }
    const requestId = ++assetRequest;
    loading.value = true;
    error.value = "";
    try {
      const result: AssetPage = await managerApi.listAssets({
        query: query.value,
        filter: filterForScope(),
        sort: sort.value,
        offset: page.value * pageSize.value,
        limit: pageSize.value,
      });
      if (requestId !== assetRequest) return;
      assets.value = result.assets;
      total.value = result.total;
      snapshotGeneration.value = result.snapshotGeneration;
      if (page.value > 0 && !result.assets.length) {
        page.value = Math.max(0, page.value - 1);
        return loadAssets();
      }
      selectedIds.value = selectedIds.value.filter((id) => result.assets.some((asset) => asset.id === id));
      if (activeAssetId.value && !result.assets.some((asset) => asset.id === activeAssetId.value)) clearDetail();
      // 资产已不在当前集合（删除/移入回收站）时丢弃其缩略图失败计数，避免表无限增长。
      for (const id of thumbnailFailures.keys()) {
        if (!result.assets.some((asset) => asset.id === id)) thumbnailFailures.delete(id);
      }
      void ensureThumbnails(result.assets.slice(0, 24).map((asset) => asset.id));
    } catch (cause) {
      if (requestId === assetRequest) error.value = errorMessage(cause);
    } finally {
      if (requestId === assetRequest) loading.value = false;
    }
  }

  function setScope(next: AssetScope) {
    scope.value = next;
    page.value = 0;
    selectedIds.value = [];
    selectionAnchor.value = null;
    clearDetail();
    void loadAssets();
  }

  function setQuery(value: string) {
    query.value = value;
    page.value = 0;
    selectedIds.value = [];
    window.clearTimeout(queryTimer);
    queryTimer = window.setTimeout(() => void loadAssets(), 240);
  }
  let queryTimer: number | undefined;

  function setSort(next: AssetSort) {
    sort.value = next;
    page.value = 0;
    void loadAssets();
  }

  function setPage(next: number) {
    page.value = Math.max(0, Math.min(currentPageCount.value - 1, next));
    selectedIds.value = [];
    void loadAssets();
  }

  function setViewMode(mode: "grid" | "list") {
    viewMode.value = mode;
  }

  function clearFilters() {
    query.value = "";
    setScope({ kind: "all" });
  }

  function clearDetail() {
    activeAssetId.value = null;
    detail.value = null;
  }

  async function selectAsset(id: string, additive = false, range = false) {
    if (range && selectionAnchor.value) {
      const anchor = assets.value.findIndex((asset) => asset.id === selectionAnchor.value);
      const current = assets.value.findIndex((asset) => asset.id === id);
      if (anchor >= 0 && current >= 0) {
        const [start, end] = anchor < current ? [anchor, current] : [current, anchor];
        selectedIds.value = [...new Set([...selectedIds.value, ...assets.value.slice(start, end + 1).map((asset) => asset.id)])];
      }
    } else if (additive) {
      selectedIds.value = selectedIds.value.includes(id) ? selectedIds.value.filter((selected) => selected !== id) : [...selectedIds.value, id];
      selectionAnchor.value = id;
    } else {
      selectedIds.value = [id];
      selectionAnchor.value = id;
    }
    await refreshDetail(id);
  }

  async function refreshDetail(id: string) {
    activeAssetId.value = id;
    try { detail.value = await managerApi.getAssetDetail(id); } catch (cause) { error.value = errorMessage(cause); }
  }

  async function focusAsset(id: string) {
    selectionAnchor.value = id;
    await refreshDetail(id);
  }

  /** 全选当前页的资产；`selectedAssets` 只包含页内资产，跨页全选会让字节统计失真。 */
  function selectAll() {
    selectedIds.value = assets.value.map((asset) => asset.id);
    if (assets.value[0]) activeAssetId.value = assets.value[0].id;
  }

  async function updateMetadata(assetId: string, metadata: { name?: string; favorite?: boolean }) {
    await perform("metadata", async () => {
      const updated = await managerApi.updateAssetMetadata(assetId, metadata);
      const index = assets.value.findIndex((asset) => asset.id === assetId);
      if (index >= 0) assets.value[index] = { ...assets.value[index], ...updated };
      if (detail.value?.id === assetId) detail.value = { ...detail.value, ...updated };
      await loadAssets();
    });
  }

  async function createFolder(name: string, parentId: string | null) {
    await perform("folder", async () => { await managerApi.createFolder(name, parentId); folders.value = await managerApi.listFolders(); }, "newFolder");
  }
  async function renameFolder(folderId: string, name: string) {
    await perform("folder", async () => { await managerApi.renameFolder(folderId, name); folders.value = await managerApi.listFolders(); });
  }
  async function moveFolder(folderId: string, parentId: string | null) {
    await perform("folder", async () => { await managerApi.moveFolder(folderId, parentId); folders.value = await managerApi.listFolders(); });
  }
  async function deleteFolder(folderId: string) {
    await perform("folder", async () => {
      const group = await managerApi.deleteFolder(folderId);
      if (group) knownTrashGroups.value = [...new Set([...knownTrashGroups.value, group])];
      folders.value = await managerApi.listFolders();
      if (scope.value.kind === "folder" && scope.value.id === folderId) setScope({ kind: "all" });
      await loadAssets();
    });
  }
  async function createTag(name: string) {
    await perform("tag", async () => { await managerApi.createTag(name); tags.value = await managerApi.listTags(); }, "newTag");
  }
  async function renameTag(tagId: string, name: string) {
    await perform("tag", async () => { await managerApi.renameTag(tagId, name); tags.value = await managerApi.listTags(); });
  }
  async function deleteTag(tagId: string) {
    await perform("tag", async () => { await managerApi.deleteTag(tagId); tags.value = await managerApi.listTags(); await loadAssets(); });
  }
  async function moveAssets(ids: string[], folderId: string) {
    await perform("batch", async () => { await managerApi.moveAssets(ids, folderId); selectedIds.value = []; clearDetail(); await loadAssets(); });
  }
  async function assignTags(ids: string[], tagIds: string[]) {
    await perform("batch", async () => { await managerApi.assignTags(ids, tagIds); await loadAssets(); if (activeAssetId.value) detail.value = await managerApi.getAssetDetail(activeAssetId.value); });
  }
  async function removeTags(ids: string[], tagIds: string[]) {
    await perform("batch", async () => { await managerApi.removeTags(ids, tagIds); await loadAssets(); if (activeAssetId.value) detail.value = await managerApi.getAssetDetail(activeAssetId.value); });
  }
  async function softDeleteAssets(ids: string[]) {
    await perform("batch", async () => {
      const group = await managerApi.softDeleteAssets(ids);
      if (group) knownTrashGroups.value = [...new Set([...knownTrashGroups.value, group])];
      selectedIds.value = [];
      clearDetail();
      await loadAssets();
    });
  }
  async function restoreTrash(groups: string[]) {
    await perform("trash", async () => { await managerApi.restoreTrash(groups); knownTrashGroups.value = knownTrashGroups.value.filter((group) => !groups.includes(group)); await loadAssets(); folders.value = await managerApi.listFolders(); });
  }
  async function purgeTrash(groups: string[]) {
    await perform("trash", async () => { await managerApi.purgeTrash(groups); knownTrashGroups.value = knownTrashGroups.value.filter((group) => !groups.includes(group)); await loadAssets(); folders.value = await managerApi.listFolders(); });
  }

  function normalizeTask(value: Partial<ManagerTask>, fallbackId: string, fallbackType: ManagerTaskType, fallbackLabel: string): ManagerTask {
    return {
      taskId: value.taskId ?? fallbackId,
      type: value.type ?? fallbackType,
      state: value.state ?? "running",
      label: value.label ?? fallbackLabel,
      progress: value.progress ?? { filesTotal: 0, filesDone: 0, bytesTotal: 0, bytesDone: 0 },
      error: value.error,
      report: value.report,
      verification: value.verification,
      createdAt: value.createdAt ?? Date.now(),
    };
  }

  async function refreshTask(taskId: string) {
    try {
      const result = await managerApi.getTaskStatus(taskId);
      const existing = tasks.value.find((task) => task.taskId === taskId);
      if (result) {
        const normalized = normalizeTask(result, taskId, existing?.type ?? "import", existing?.label ?? t.value("tasks"));
        const justCompleted = normalized.state === "completed" && existing?.state !== "completed";
        const index = tasks.value.findIndex((task) => task.taskId === taskId);
        if (index >= 0) tasks.value[index] = normalized; else tasks.value.unshift(normalized);
        if (justCompleted && normalized.report) {
          // 导入/导出都回报「处理数 + 跳过数」：导出被跳过通常意味着目标已存在同名文件，
          // 只显示成功会让用户误判成「导出失败」。
          // import 与 importPvlt 同属导入侧（容器导入也是导入），不能落到导出的文案。
          const isImport = normalized.type === "import" || normalized.type === "importPvlt";
          const summary = isImport
            ? t.value("importSummary", { imported: normalized.report.processed, skipped: normalized.report.skipped.length })
            : t.value("exportSummary", { exported: normalized.report.processed, skipped: normalized.report.skipped.length });
          notify(summary, normalized.report.skipped.length ? "info" : "success");
          // 跳过原因的提示也分开：导出的「目标已存在」不适用于导入侧（导入跳过是重复或读取失败）。
          if (normalized.report.skipped.length && !isImport) notify(t.value("exportSkippedHint"), "info");
        }
        if (["completed", "failed", "cancelled"].includes(normalized.state)) {
          const timer = pollTimers.get(taskId);
          if (timer) window.clearInterval(timer);
          pollTimers.delete(taskId);
          if (normalized.state === "completed") void loadAssets();
        }
      }
    } catch { /* The unified panel keeps the last safe task state on transport failure. */ }
  }

  function trackTask(taskId: string, type: ManagerTaskType, label: string) {
    const existing = tasks.value.find((task) => task.taskId === taskId);
    if (existing) {
      existing.type = type;
      existing.label = label;
    } else {
      tasks.value.unshift(normalizeTask({ taskId, type, state: "running", label }, taskId, type, label));
      tasks.value = tasks.value.slice(0, 40);
    }
    if (pollTimers.has(taskId)) return;
    void refreshTask(taskId);
    pollTimers.set(taskId, window.setInterval(() => void refreshTask(taskId), 700));
  }

  async function importFiles(paths: string[], folderId: string | null, skipDuplicates = false) {
    const taskId = await perform("import", () => managerApi.importFiles(paths, folderId, { commitFiles: 4096, commitBytes: 1024 ** 3, skipDuplicates }));
    trackTask(taskId, "import", t.value("importFiles"));
  }
  /** ADR-0036：导入容器（单容器即长度 1 的批次），整批共用一个密码。 */
  async function importPvltBatch(paths: string[], password: string, folderId: string | null, skipDuplicates = false) {
    const taskId = await perform("import", () => managerApi.importPvltBatch(paths, password, folderId, skipDuplicates));
    trackTask(taskId, "importPvlt", t.value("importPvlt"));
  }
  async function exportPvlt(ids: string[], password: string, destDir: string) {
    const taskId = await perform("export", () => managerApi.exportAssetsPvlt(ids, password, destDir));
    trackTask(taskId, "exportPvlt", t.value("exportPvlt"));
  }
  async function exportPlain(ids: string[], destDir: string) {
    const taskId = await perform("export", () => managerApi.exportAssetsPlain(ids, destDir));
    trackTask(taskId, "exportPlain", t.value("exportPlain"));
  }
  async function cancelTask(taskId: string) {
    await perform("task", async () => { await managerApi.cancelTask(taskId); await refreshTask(taskId); });
  }

  /** 按资产类别生成缩略图（视频走首帧截取，其余走通用生成）。 */
  async function generateThumbnailFor(asset: Asset) {
    if (assetCategory(asset) === "video") await managerApi.generateVideoThumbnail(asset.id);
    else await managerApi.generateThumbnail(asset.id);
  }

  async function ensureThumbnails(ids: string[]) {
    const generation = sessionGeneration;
    if (!sessionIsCurrent(generation)) return;
    const wanted = ids.filter((id) => assets.value.some((asset) => asset.id === id && ["image", "video", "comic", "novel"].includes(assetCategory(asset))));
    for (const id of wanted.slice(0, THUMBNAIL_CACHE_LIMIT)) {
      if (!sessionIsCurrent(generation)) return;
      if (thumbnails.value[id] || thumbnailTokens.value[id] || thumbnailInFlight.has(id)) continue;
      // 计数器 3 是「已放弃」哨兵：该记录两次失败后保持类别图标，避免每次翻页都触发视频解码。
      if ((thumbnailFailures.get(id) ?? 0) >= 3) continue;
      const asset = assets.value.find((item) => item.id === id);
      if (!asset) continue;
      thumbnailInFlight.add(id);
      const isCurrent = () => sessionIsCurrent(generation) && thumbnailInFlight.has(id);
      let ticket: ReaderTicket | null = null;
      try {
        ticket = await managerApi.openAssetReader(id);
        if (!isCurrent()) continue;
        if (!ticket.hasThumbnail && ["image", "video", "comic", "novel"].includes(assetCategory(asset))) {
          await closeReaderTicket(ticket);
          ticket = null;
          if (!isCurrent()) continue;
          await generateThumbnailFor(asset);
          if (!isCurrent()) continue;
          ticket = await managerApi.openAssetReader(id);
          if (!isCurrent()) continue;
        }
        if (ticket.hasThumbnail && ticket.thumbUrl) {
          // 严格上限：插入新 token 前，若已达容量则按插入序驱逐最旧的、不在当前视口内的 token，
          // 保证缓存不超过上限且可见卡片的缩略图不被驱逐
          const tokenIds = Object.keys(thumbnailTokens.value);
          if (tokenIds.length >= THUMBNAIL_CACHE_LIMIT) {
            const victim = tokenIds.find((tid) => !wanted.includes(tid)) ?? tokenIds[0];
            if (victim) await releaseThumbnail(victim);
          }
          thumbnails.value[id] = ticket.thumbUrl;
          thumbnailTokens.value[id] = ticket.token;
          thumbnailFailures.delete(id);
          ticket = null;
        }
      } catch { /* A missing thumbnail must not block browsing metadata. */ }
      finally {
        if (generation === sessionGeneration) thumbnailInFlight.delete(id);
        await closeReaderTicket(ticket);
      }
    }
  }

  async function releaseThumbnail(id: string) {
    const token = thumbnailTokens.value[id];
    delete thumbnailTokens.value[id];
    delete thumbnails.value[id];
    if (token) { try { await managerApi.closeAssetReader(token); } catch { /* Session may already be invalidated. */ } }
  }

  /**
   * 缩略图 URL 加载失败（media 返回 GONE/404/422）：
   * 第 1 次换新票据（旧 token 可能已失效）；第 2 次重建首帧（记录本身损坏或缺失）；
   * 第 3 次放弃并回退类别图标。计数器 3 同时是「不再重试」的哨兵，避免滚动时反复解码视频。
   * 注意：失败途中 `thumbnails[id]` 已被清空，img 会卸载，不会对同一坏 URL 再次触发 @error。
   */
  async function handleThumbnailError(id: string) {
    const failures = thumbnailFailures.get(id) ?? 0;
    const asset = assets.value.find((item) => item.id === id);
    if (!asset) return;
    if (failures >= 2) {
      thumbnailFailures.set(id, 3);
      await releaseThumbnail(id);
      // 同时清掉资产自带的 thumbnailUrl 回退：它很可能就是刚刚失败的同一个 URL，
      // 留着会让 img 立刻再次 @error 并无限循环。
      const asset = assets.value.find((item) => item.id === id);
      if (asset?.thumbnailUrl) asset.thumbnailUrl = null;
      return;
    }
    thumbnailFailures.set(id, failures + 1);
    const generation = sessionGeneration;
    await releaseThumbnail(id);
    thumbnailInFlight.delete(id);
    if (failures === 1) {
      try { await generateThumbnailFor(asset); } catch { /* 生成失败也要再试一次读取，前端不做无限重试。 */ }
    }
    if (!sessionIsCurrent(generation)) return;
    void ensureThumbnails([id]);
  }

  async function openReader(asset: Asset) {
    if (status.value.locked) return;
    recordAssetOpen(asset);
    const generation = sessionGeneration;
    const requestId = ++readerRequest;
    await closeReaderState();
    if (!sessionIsCurrent(generation) || requestId !== readerRequest) return;
    if (assetCategory(asset) === "video") {
      if (isMock) {
        notify(t.value("mockMedia"), "info");
        return;
      }
      busy.value = "video";
      try {
        // ADR-0024：启动时把当前皮肤配色传给 Rust 原生播放器（已打开的播放器不推送刷新）。
        const { panelBg, accent, trackBg } = resolvePlayerColors();
        await managerApi.openVideoPlayer(asset.id, managerLocale.value === "zh" ? "zh" : "en", panelBg, accent, trackBg);
      } catch (cause) {
        if (!sessionIsCurrent(generation) || requestId !== readerRequest) return;
        error.value = errorMessage(cause);
        notify(error.value, "error");
      } finally {
        if (sessionIsCurrent(generation) && requestId === readerRequest) busy.value = null;
      }
      return;
    }
    readerAsset.value = asset;
    const unsupported = unsupportedKey(asset);
    if (unsupported) {
      readerUnsupported.value = unsupported;
      if (requestId === readerRequest) busy.value = null;
      return;
    }
    busy.value = "reader";
    let ticket: ReaderTicket | null = null;
    try {
      ticket = await managerApi.openAssetReader(asset.id);
      if (!sessionIsCurrent(generation) || requestId !== readerRequest) return;
      readerTicket.value = ticket;
      readerProgress.value = ticket.progress ?? "";
      readerUnsupported.value = null;
      ticket = null;
    } catch (cause) {
      if (!sessionIsCurrent(generation) || requestId !== readerRequest) return;
      error.value = errorMessage(cause);
      notify(error.value, "error");
      readerAsset.value = null;
    } finally {
      await closeReaderTicket(ticket);
      if (sessionIsCurrent(generation) && requestId === readerRequest) busy.value = null;
    }
  }

  function setReaderFullscreen(value: boolean) {
    readerFullscreen.value = value;
  }

  /**
   * ADR-0028：在独立查看器窗口中打开资产。同一资产在主窗口阅读器中打开时先关闭它；
   * 后端负责按资产去重、4 个上限与窗口创建。
   */
  async function openInViewerWindow(asset: Asset) {
    if (status.value.locked) return;
    if (readerAsset.value?.id === asset.id) {
      await closeReader();
    }
    try {
      const result = await managerApi.openViewerWindow(asset.id);
      recordAssetOpen(asset);
      if (!result.created) notify(t.value("viewerFocused"), "info");
    } catch (cause) {
      // 查看器专属文案：`limit` = 已达 4 窗上限；`unsupported` 在此路径只可能来自
      // 捕获排除失败（ADR-0028：失败即销毁窗口、按隐私错误提示；类型不支持在菜单层已过滤）。
      const category = cause instanceof ManagerCommandError ? cause.detail.category : "";
      const key = category === "limit" ? "viewerLimit"
        : category === "unsupported" ? "viewerLoadFailed"
          : category ? errorCategoryKey(category) : "errorTitle";
      notify(t.value(key), "error");
    }
  }

  /** ADR-0028：主窗口阅读器的 30 秒周期保存由 ReaderView / NovelReader 自身定时器负责。 */
  function updateReaderProgress(progress: string) {
    if (new TextEncoder().encode(progress).length > 4_096) return;
    readerProgress.value = progress;
  }

  async function persistReaderProgress() {
    if (!readerAsset.value || !readerTicket.value || !readerProgress.value) return;
    const generation = sessionGeneration;
    const assetId = readerAsset.value.id;
    const ticketToken = readerTicket.value.token;
    try {
      await managerApi.saveReadingProgress(assetId, readerProgress.value);
      if (sessionIsCurrent(generation) && readerAsset.value?.id === assetId && readerTicket.value?.token === ticketToken) {
        progressSavedAt.value = Date.now();
      }
    } catch { /* Progress is retried on close; media must still be invalidated. */ }
  }

  async function closeReaderState() {
    const ticket = readerTicket.value;
    const asset = readerAsset.value;
    const progress = readerProgress.value;
    readerTicket.value = null;
    readerAsset.value = null;
    readerProgress.value = "";
    readerUnsupported.value = null;
    readerFullscreen.value = false;
    if (ticket && asset && progress) {
      try { await managerApi.saveReadingProgress(asset.id, progress); } catch { /* Lock/expiry invalidates the session anyway. */ }
    }
    await closeReaderTicket(ticket);
  }

  async function closeReader() {
    readerRequest += 1;
    if (busy.value === "reader") busy.value = null;
    await closeReaderState();
  }

  async function stepReader(direction: -1 | 1) {
    const current = readerAsset.value;
    const currentTicket = readerTicket.value;
    if (!current || !currentTicket) return;
    const sequence = assets.value.filter((asset) => readerKind(asset) === readerKind(current));
    const index = sequence.findIndex((asset) => asset.id === current.id);
    if (index < 0) return;
    const next = sequence[index + direction];
    if (!next) return;
    const generation = sessionGeneration;
    const requestId = ++readerRequest;
    const previousProgress = readerProgress.value;
    let ticket: ReaderTicket | null = null;
    try {
      ticket = await managerApi.openAssetReader(next.id);
      if (!sessionIsCurrent(generation) || requestId !== readerRequest) { await closeReaderTicket(ticket); ticket = null; return; }
      if (previousProgress) {
        try { await managerApi.saveReadingProgress(current.id, previousProgress); } catch { /* Progress is retried on close. */ }
      }
      // Swap in place so the reader component (and its image/fullscreen state) stays mounted.
      readerAsset.value = next;
      readerTicket.value = ticket;
      readerProgress.value = ticket.progress ?? "";
      readerUnsupported.value = unsupportedKey(next);
      ticket = null;
      recordAssetOpen(next);
      await closeReaderTicket(currentTicket);
    } catch (cause) {
      if (!sessionIsCurrent(generation) || requestId !== readerRequest) return;
      error.value = errorMessage(cause);
      notify(error.value, "error");
    } finally {
      await closeReaderTicket(ticket);
    }
  }

  async function saveSettings(settings: VaultSettings) {
    await perform("settings", async () => {
      vaultSettings.value = await managerApi.updateVaultSettings(settings);
      sort.value = sortFromSettings(vaultSettings.value);
      viewMode.value = viewFromSettings(vaultSettings.value);
    }, "save");
  }

  async function changePassword(oldPassword: string, newPassword: string) {
    await perform("password", () => managerApi.changeVaultPassword(oldPassword, newPassword), "passwordChanged");
  }

  async function verifyVault(mode: "structure" | "manifest" | "full") {
    const taskId = await perform("verify", () => managerApi.verifyVault(mode));
    trackTask(taskId, "verify", t.value("verifyVault"));
  }

  async function createBackup(destination: string) {
    const taskId = await perform("backup", () => managerApi.createBackup(destination));
    trackTask(taskId, "backup", t.value("backup"));
  }

  async function verifyBackup(path: string, password?: string, recoveryCode?: string) {
    const taskId = await perform("verify", () => managerApi.verifyBackup(path, password, recoveryCode));
    trackTask(taskId, "verify", t.value("verifyBackup"));
  }

  async function restoreBackup(path: string, password: string | null, destParent: string, name: string, fullVerify = true, recoveryCode?: string) {
    const taskId = await perform("restore", () => managerApi.restoreBackup(path, password, destParent, name, fullVerify, recoveryCode));
    trackTask(taskId, "restore", t.value("restoreBackup"));
  }

  function clearSensitive() {
    assetRequest += 1;
    sessionGeneration += 1;
    warmToken += 1; /* ADR-0033：锁定/清空时作废任何在途预热 */
    warmReady.value = false;
    recentAssets.value = [];
    readerRequest += 1;
    sessionHistory.value = [];
    sessionOpens.value = {};
    window.clearInterval(queryTimer);
    pollTimers.forEach((timer) => window.clearInterval(timer));
    pollTimers.clear();
    info.value = null;
    vaultSettings.value = { ...DEFAULT_SETTINGS };
    folders.value = [];
    tags.value = [];
    assets.value = [];
    total.value = 0;
    snapshotGeneration.value = 0;
    page.value = 0;
    query.value = "";
    selectedIds.value = [];
    selectionAnchor.value = null;
    clearDetail();
    tasks.value = [];
    readerAsset.value = null;
    readerTicket.value = null;
    readerProgress.value = "";
    readerUnsupported.value = null;
    readerFullscreen.value = false;
    progressSavedAt.value = 0;
    thumbnails.value = {};
    thumbnailTokens.value = {};
    thumbnailInFlight.clear();
    thumbnailFailures.clear();
    knownTrashGroups.value = [];
    mustResetPassword.value = false;
    pendingRecoveryCode.value = "";
    error.value = "";
  }

  function recordAssetOpen(asset: Asset) {
    sessionHistory.value = [{ asset, at: Date.now() }, ...sessionHistory.value.filter((entry) => entry.asset.id !== asset.id)].slice(0, 100);
    const current = sessionOpens.value[asset.id];
    sessionOpens.value = { ...sessionOpens.value, [asset.id]: { asset, count: (current?.count ?? 0) + 1 } };
  }

  async function lock() {
    if (status.value.locked) { clearSensitive(); return; }
    lastVaultPath.value = status.value.path;
    sessionGeneration += 1;
    readerRequest += 1;
    busy.value = "lock";
    let lockFailure = "";
    try {
      await persistReaderProgress();
      const tokens = [readerTicket.value?.token, ...Object.values(thumbnailTokens.value)].filter((token): token is string => Boolean(token));
      await managerApi.lockVault();
      await Promise.all(tokens.map(async (token) => { try { await managerApi.closeAssetReader(token); } catch { /* Invalidated by lock. */ } }));
    } catch (cause) {
      lockFailure = errorMessage(cause);
    } finally {
      clearSensitive();
      status.value = { ...status.value, locked: true };
      busy.value = null;
    }
    if (lockFailure) notify(lockFailure, "error");
  }

  async function createVault(parentDir: string, name: string, password: string) {
    await perform("create", async () => {
      const result = await managerApi.createVault(parentDir, name, password);
      status.value = await managerApi.getVaultStatus();
      lastVaultPath.value = status.value.path;
      info.value = result;
      await loadVaultRegistry();
      await loadHome();
      try {
        pendingRecoveryCode.value = await managerApi.beginRecoverySetup(password);
      } catch {
        pendingRecoveryCode.value = "";
        notify(t.value("recoveryNotEnabled"), "error");
      }
    });
  }

  async function openVault(path: string, password?: string, recoveryCode?: string, register = true) {
    await perform("open", async () => {
      info.value = await managerApi.openVault(path, password, recoveryCode, register);
      // 延迟解锁：后端已通过校验，等门动画播完再由 confirmUnlock 切换锁定态（ADR-0023）。
      unlockPending.value = { path, formatVersion: info.value.formatVersion, mustResetPassword: Boolean(recoveryCode) };
      // ADR-0033：门动画期间预热首页数据，播完切换时几乎零等待
      void warmHome();
    });
  }

  async function openPreviousGeneration(path: string, password: string, register = true) {
    await perform("open", async () => {
      info.value = await managerApi.openVaultPreviousGeneration(path, password, register);
      unlockPending.value = { path, formatVersion: info.value.formatVersion, mustResetPassword: false };
      void warmHome();
    });
  }

  /** 门动画播完，真正解锁并进入库页面（ADR-0023 延迟解锁）。 */
  function confirmUnlock() {
    const pending = unlockPending.value;
    if (!pending) return;
    unlockPending.value = null;
    status.value = { locked: false, path: pending.path, formatVersion: pending.formatVersion };
    lastVaultPath.value = pending.path;
    mustResetPassword.value = pending.mustResetPassword;
    if (!pending.mustResetPassword) void loadHome();
  }

  /** 动画期间取消/回退：后端锁回，保持锁定态。 */
  async function abortUnlock() {
    if (!unlockPending.value) return;
    warmToken += 1; /* ADR-0033：作废在途预热 */
    unlockPending.value = null;
    /* ADR-0033：预热可能已写入快照，必须一并清空，否则下次解锁会沿用上一保险箱的数据 */
    info.value = null;
    vaultSettings.value = { ...DEFAULT_SETTINGS };
    folders.value = [];
    tags.value = [];
    recentAssets.value = [];
    warmReady.value = false;
    status.value = { locked: true, path: null, formatVersion: 1 };
    try { await managerApi.lockVault(); } catch { /* 锁回失败时保持锁定态即可，不阻塞回退。 */ }
  }

  async function resetPassword(newPassword: string) {
    await perform("password", async () => {
      await managerApi.resetVaultPassword(newPassword);
      mustResetPassword.value = false;
      await loadHome();
    }, "passwordReset");
  }

  async function confirmRecoverySetup() {
    try {
      await perform("recovery", async () => {
        await managerApi.commitRecoverySetup();
        pendingRecoveryCode.value = "";
      }, "recoveryEnabled");
    } catch {
      pendingRecoveryCode.value = "";
      notify(t.value("recoveryNotEnabled"), "error");
    }
  }

  async function skipRecoverySetup() {
    try {
      await managerApi.cancelRecoverySetup();
    } catch {
      // Pending code is memory-only; failure leaves no committed slot.
    }
    pendingRecoveryCode.value = "";
  }

  function taskTypeFromBackend(value: Partial<ManagerTask> & { taskType?: string }): ManagerTaskType | undefined {
    const type = value.taskType;
    if (!type) return undefined;
    return ({
      import: "import", "import-pvlt": "importPvlt", export: "exportPlain", "export-pvlt": "exportPvlt",
      "export-plain": "exportPlain", backup: "backup", restore: "restore", verify: "verify", "verify-backup": "verify",
    } satisfies Record<string, ManagerTaskType>)[type];
  }

  function acceptTaskEvent(event: ManagerTaskEvent) {
    if (status.value.locked) return;
    if (event.event === "vault://changed") { void loadAssets(); return; }
    if (event.event === "vault://locked") { void lock(); return; }
    if (event.event === "vault://progress") {
      // ADR-0028：查看器窗口保存进度后只更新该资产的进度字段，不重载整个列表。
      const payload = event.payload as Partial<ProgressChangedEvent> | null;
      const assetId = payload?.assetId;
      if (typeof assetId === "string" && typeof payload?.progress === "string") {
        const progressAt = payload.progress ? Date.now() / 1000 : 0;
        const asset = assets.value.find((item) => item.id === assetId);
        if (asset) {
          asset.progress = payload.progress;
          asset.progressAt = progressAt;
        }
        // 详情面板可能显示另一个条目，命中时同步，避免 Inspector 展示旧进度。
        if (detail.value?.id === assetId) {
          detail.value.progress = payload.progress;
          detail.value.progressAt = progressAt;
        }
        if (readerAsset.value?.id === assetId && !readerTicket.value) readerProgress.value = payload.progress;
      }
      return;
    }
    const payload = event.payload as Partial<ManagerTask> & { status?: Partial<ManagerTask>; task_id?: string; taskType?: string };
    const value = (payload.status ?? payload) as Partial<ManagerTask> & { taskType?: string };
    const taskId = value.taskId ?? payload.task_id ?? "";
    if (!taskId) return;
    const existing = tasks.value.find((task) => task.taskId === taskId);
    const eventType = taskTypeFromBackend({ ...value, taskType: value.taskType ?? payload.taskType });
    const normalized = normalizeTask(value, taskId, existing?.type ?? eventType ?? "import", existing?.label ?? t.value("tasks"));
    const index = tasks.value.findIndex((task) => task.taskId === taskId);
    if (index >= 0) tasks.value[index] = normalized; else tasks.value.unshift(normalized);
    if (["completed", "failed", "cancelled"].includes(normalized.state)) void loadAssets();
  }

  async function connectEvents() {
    eventUnsubscribe = await managerApi.subscribeEvents(acceptTaskEvent);
  }

  function dispose() {
    window.clearTimeout(toastTimer);
    window.clearInterval(queryTimer);
    pollTimers.forEach((timer) => window.clearInterval(timer));
    pollTimers.clear();
    eventUnsubscribe?.();
  }

  return {
    status, info, vaultSettings, folders, tags, assets, total, snapshotGeneration, page, pageSize, scope, query, sort,
    viewMode, selectedIds, activeAssetId, detail, loading, initializing, initialized, initError, error, busy, toast,
    tasks, activeTasks, selectedAssets, currentPageCount, readerAsset, readerTicket, readerUnsupported, readerProgress, readerFullscreen,
    progressSavedAt, thumbnails, knownTrashGroups, appearance, sessionHistory, sessionOpens, recordAssetOpen, isMock, initialize, loadHome, loadAssets, recentAssets,
    registry, loadVaultRegistry, registerVault, unregisterVault, deleteVault, renameVault, lastVaultPath,
    setScope, setQuery, setSort, setPage, setViewMode, clearFilters, selectAsset, focusAsset, selectAll, clearDetail, updateMetadata,
    createFolder, renameFolder, moveFolder, deleteFolder, createTag, renameTag, deleteTag, moveAssets, assignTags,
    removeTags, softDeleteAssets, restoreTrash, purgeTrash, importFiles, importPvltBatch, exportPvlt, exportPlain, cancelTask,
    ensureThumbnails, handleThumbnailError, openReader, openInViewerWindow, updateReaderProgress, persistReaderProgress, closeReader, stepReader, saveSettings, setAppearance, setReaderFullscreen,
    applyAppearance, lock, createVault, openVault, confirmUnlock, abortUnlock, connectEvents, acceptTaskEvent, dispose, notify, perform,
    changePassword, resetPassword, openPreviousGeneration, mustResetPassword, pendingRecoveryCode, confirmRecoverySetup, skipRecoverySetup,
    verifyVault, createBackup, verifyBackup, restoreBackup,
  };
});
