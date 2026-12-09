import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { MockManagerBackend } from "./mock";
import type {
  Asset, AssetPage, BackupSummary, DocumentInfo,
  Folder, ImportOptions, ImportPreflight, ListAssetsParams, ManagerTask, ManagerTaskEvent, ManagerTaskType,
  ReaderTicket, RegistryEntry,
  SafeError, Tag, TaskProgress, TextPreview, VaultInfo, VaultSettings, VaultStatus,
} from "./types";
import { ROOT_FOLDER_ID } from "./types";

const hashQuery = window.location.hash.includes("?") ? window.location.hash.split("?")[1] : "";
export const managerMockMode = import.meta.env.DEV && new URLSearchParams(hashQuery).get("managerMock") === "1";
const mockBackend = managerMockMode ? new MockManagerBackend() : null;

export class ManagerCommandError extends Error {
  constructor(public readonly detail: SafeError) {
    super(`${detail.category} (${detail.code})`);
    this.name = "ManagerCommandError";
  }

  get diagnostic(): string {
    return `${this.detail.category} · ${this.detail.code}`;
  }
}

export function isTauriAvailable(): boolean {
  return "__TAURI_INTERNALS__" in window;
}

export function errorMessage(error: unknown): string {
  if (error instanceof ManagerCommandError) return error.diagnostic;
  if (error instanceof Error) return error.message;
  return String(error);
}

/** ADR-0024：解析当前皮肤的播放器配色（"r,g,b"），供 Rust 原生播放器渲染；失败回退默认蓝黑。 */
export function resolvePlayerColors(): { panelBg: string; accent: string; trackBg: string } {
  const fallback = { panelBg: "11,9,8", accent: "114,169,247", trackBg: "74,66,66" }; // 0x0b0908 / 0x72a9f7 / 0x4a4242
  const root = document.documentElement;
  const read = (name: string): string => {
    let value = getComputedStyle(root).getPropertyValue(name).trim();
    // var() 链递归解析（skin-00 的 --pv-skin-surface 是 var(--panel-solid)，一层即可；通用循环防多层）。
    for (let i = 0; i < 8 && value.startsWith("var("); i++) {
      const match = /^var\(\s*(--[\w-]+)\s*\)$/.exec(value);
      if (!match) break;
      value = getComputedStyle(root).getPropertyValue(match[1]).trim();
    }
    return value && !value.startsWith("var(") ? value : "";
  };
  const toRgb = (color: string): string | null => {
    // 防御性检查：skin-00 的 --panel-solid/--accent 依赖 data-theme，播放器打开时 App.vue 已写入
    if (!root.dataset.theme) return null;
    // 探针元素把任意 CSS 颜色（hsl()/hex）归一为 "rgb(r, g, b)"
    const probe = document.createElement("span");
    probe.style.cssText = `position:absolute;left:-9999px;visibility:hidden;color:${color};`;
    document.body.appendChild(probe);
    const rgb = getComputedStyle(probe).color;
    probe.remove();
    const match = /rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/.exec(rgb);
    return match ? `${match[1]},${match[2]},${match[3]}` : null;
  };
  return {
    panelBg: toRgb(read("--pv-skin-surface")) ?? fallback.panelBg,
    accent: toRgb(read("--pv-skin-accent")) ?? fallback.accent,
    // v10：进度条底轨色随皮肤（--panel-2 三稿暗色下为 surface 亮一档）
    trackBg: toRgb(read("--panel-2")) ?? fallback.trackBg,
  };
}

async function request<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  try {
    if (mockBackend) return await mockBackend.call(command, args) as T;
    if (!isTauriAvailable()) throw new ManagerCommandError({ category: "tauri_unavailable", code: 0 });
    return await invoke<T>(command, args);
  } catch (error) {
    if (error instanceof ManagerCommandError) throw error;
    if (typeof error === "object" && error !== null && "category" in error && "code" in error) {
      throw new ManagerCommandError(error as SafeError);
    }
    throw error;
  }
}

type BackendAsset = Omit<Asset, "id" | "size"> & { assetId: string; originalSize: number };
type BackendAssetPage = Omit<AssetPage, "assets"> & { assets: Array<BackendAsset | Asset> };
type BackendTask = {
  taskId: string;
  taskType: string;
  state: ManagerTask["state"];
  filesTotal: number;
  filesDone: number;
  bytesTotal: number;
  bytesDone: number;
  currentFile: string | null;
  bytesPerSecond: number;
  etaSeconds: number | null;
  errorCategory: string | null;
  errorCode: number | null;
  report?: ManagerTask["report"];
  verification?: ManagerTask["verification"];
};

function normalizeAsset(value: BackendAsset | Asset): Asset {
  if ("id" in value && "size" in value) return value;
  return { ...value, id: value.assetId, size: value.originalSize };
}

function normalizeTask(value: BackendTask | ManagerTask): ManagerTask {
  if ("type" in value) return value;
  const typeByBackend: Record<string, ManagerTaskType> = {
    import: "import", "import-pvlt": "importPvlt", export: "exportPlain", "export-pvlt": "exportPvlt",
    "export-plain": "exportPlain", backup: "backup", restore: "restore", verify: "verify", "verify-backup": "verify",
  };
  const progress: TaskProgress = {
    filesTotal: value.filesTotal,
    filesDone: value.filesDone,
    bytesTotal: value.bytesTotal,
    bytesDone: value.bytesDone,
    currentFile: value.currentFile,
    bytesPerSecond: value.bytesPerSecond,
    etaSeconds: value.etaSeconds,
  };
  return {
    taskId: value.taskId,
    type: typeByBackend[value.taskType] ?? "import",
    state: value.state,
    label: "",
    progress,
    error: value.errorCategory ? { category: value.errorCategory, code: value.errorCode ?? 0 } : undefined,
    report: value.report,
    verification: value.verification,
    createdAt: Date.now(),
  };
}

export const managerApi = {
  createVault: (parentDir: string, name: string, password: string) =>
    request<VaultInfo & { path?: string }>("create_vault", { parentDir, name, password }),
  openVault: (path: string, password?: string, recoveryCode?: string, register = true) =>
    request<VaultInfo>("open_vault", { path, password: password ?? null, recoveryCode: recoveryCode ?? null, register }),
  openVaultPreviousGeneration: (path: string, password: string, register = true) =>
    request<VaultInfo>("open_vault_previous_generation", { path, password, register }),
  resetVaultPassword: (newPassword: string) => request<void>("reset_vault_password", { newPassword }),
  getRateLimitStatus: (path?: string) => request<number>("get_rate_limit_status", { path: path ?? null }),
  getRecoveryStatus: () => request<boolean>("get_recovery_status"),
  beginRecoverySetup: (currentPassword: string) =>
    request<string>("begin_recovery_setup", { currentPassword }),
  commitRecoverySetup: () => request<void>("commit_recovery_setup"),
  cancelRecoverySetup: () => request<void>("cancel_recovery_setup"),
  lockVault: () => request<void>("lock_vault"),
  getVaultStatus: () => request<VaultStatus>("get_vault_status"),
  getVaultInfo: () => request<VaultInfo>("get_vault_info"),
  listVaults: () => request<RegistryEntry[]>("list_vaults"),
  registerVault: (path: string) => request<RegistryEntry>("register_vault", { path }),
  unregisterVault: (path: string) => request<void>("unregister_vault", { path }),
  deleteVault: (path: string, password?: string, recoveryCode?: string) =>
    request<void>("delete_vault", { path, password: password ?? null, recoveryCode: recoveryCode ?? null }),
  renameVault: (newName: string) => request<VaultInfo>("rename_vault", { newName }),
  getVaultSettings: () => request<VaultSettings>("get_vault_settings"),
  updateVaultSettings: (settings: VaultSettings) => request<VaultSettings>("update_vault_settings", { settings }),
  listAssets: async (params: ListAssetsParams) => {
    const sort = params.sort.field === "importedAt" ? "importedat" : params.sort.field;
    const page = await request<BackendAssetPage>("list_assets", { query: {
      text: params.query,
      folderId: params.filter.folderId ?? null,
      tagIds: params.filter.tagIds ?? [],
      favoriteOnly: params.filter.favoriteOnly ?? false,
      taggedOnly: params.filter.taggedOnly ?? false,
      trash: params.filter.trash ?? false,
      category: params.filter.category ?? null,
      recent: params.filter.recent ?? false,
      descending: params.sort.direction === "desc",
      sort,
      offset: params.offset,
      limit: params.limit,
    } });
    return { ...page, assets: page.assets.map(normalizeAsset) };
  },
  getAssetDetail: async (assetId: string) => normalizeAsset(await request<BackendAsset | Asset>("get_asset_detail", { assetId })),
  updateAssetMetadata: async (assetId: string, metadata: { name?: string; favorite?: boolean }) => {
    await request<void>("update_asset_metadata", { assetId, ...metadata });
    return normalizeAsset(await request<BackendAsset | Asset>("get_asset_detail", { assetId }));
  },
  moveAssets: (ids: string[], folderId: string) => request<void>("move_assets", { assetIds: ids, folderId }),
  softDeleteAssets: (ids: string[]) => request<string>("soft_delete_assets", { assetIds: ids }),
  restoreTrash: (groups: string[]) => request<void>("restore_trash", { groups }),
  purgeTrash: (groups: string[]) => request<void>("purge_trash", { groups }),
  createFolder: (name: string, parentId?: string | null) => request<string>("create_folder", { parentId: parentId ?? ROOT_FOLDER_ID, name }),
  renameFolder: (folderId: string, name: string) => request<void>("rename_folder", { folderId, name }),
  moveFolder: (folderId: string, parentId: string | null) => request<void>("move_folder", { folderId, parentId: parentId ?? ROOT_FOLDER_ID }),
  deleteFolder: (folderId: string) => request<string>("delete_folder", { folderId }),
  listFolders: () => request<Folder[]>("list_folders"),
  createTag: (name: string) => request<string>("create_tag", { name }),
  renameTag: (tagId: string, name: string) => request<void>("rename_tag", { tagId, name }),
  deleteTag: (tagId: string) => request<void>("delete_tag", { tagId }),
  listTags: () => request<Tag[]>("list_tags"),
  assignTags: (ids: string[], tagIds: string[]) => request<void>("assign_tags", { assetIds: ids, tagIds }),
  removeTags: (ids: string[], tagIds: string[]) => request<void>("remove_tags", { assetIds: ids, tagIds }),
  preflightImport: (paths: string[]) => request<ImportPreflight>("preflight_import", { paths }),
  importFiles: (paths: string[], folderId: string | null, options: ImportOptions) =>
    request<string>("import_files", { paths, folderId: folderId ?? ROOT_FOLDER_ID, options }),
  /** ADR-0036：批量导入容器，整批共用一个密码（单容器即长度 1 的批次）。 */
  importPvltBatch: (paths: string[], password: string, folderId: string | null, skipDuplicates = false) =>
    request<string>("import_pvlt_batch", { paths, password, folderId: folderId ?? ROOT_FOLDER_ID, skipDuplicates }),
  /** ADR-0036：容器预检，按明文哈希发现重复。 */
  preflightImportPvlt: (paths: string[], password: string) =>
    request<ImportPreflight>("preflight_import_pvlt", { paths, password }),
  exportAssetsPvlt: (ids: string[], password: string, destDir: string) =>
    request<string>("export_assets_pvlt", { assetIds: ids, password, destination: destDir }),
  exportAssetsPlain: (ids: string[], destDir: string) =>
    request<string>("export_assets_plain", { assetIds: ids, destination: destDir }),
  openAssetReader: (assetId: string) => request<ReaderTicket>("open_asset_reader", { assetId }),
  openViewerAssetReader: (assetId: string) => request<ReaderTicket>("open_viewer_asset_reader", { assetId }),
  /** ADR-0028：打开（或聚焦）查看器窗口；`created=false` 表示该资产已有窗口。 */
  openViewerWindow: (assetId: string) => request<{ label: string; created: boolean }>("open_viewer_window", { assetId }),
  closeViewerWindow: (label: string) => request<void>("close_viewer_window", { label }),
  registerViewerTicket: (label: string, token: string) => request<void>("register_viewer_ticket", { label, token }),
  /** ADR-0028：查看器页已进入，登记就绪；未登记就绪的窗口被 Rust 视为空壳并自行销毁。 */
  markViewerReady: (label: string) => request<void>("mark_viewer_ready", { label }),
  openVideoPlayer: (assetId: string, locale: string, panelBg: string, accent: string, trackBg: string) =>
    request<string>("open_video_player", { assetId, locale, panelBg, accent, trackBg }),
  getVideoPlayerActive: () => request<boolean>("get_video_player_active"),
  getVideoEngineVersion: () => request<string>("get_video_engine_version"),
  closeAssetReader: (token: string) => request<void>("close_asset_reader", { token }),
  generateThumbnail: (assetId: string) => request<{ assetId: string; thumbId: string; width: number; height: number; replaced: boolean }>("generate_thumbnail", { assetId }),
  generateVideoThumbnail: (assetId: string) => request<{ assetId: string; thumbId: string; width: number; height: number; replaced: boolean }>("generate_video_thumbnail", { assetId }),
  storeThumbnail: (assetId: string, jpeg: number[]) => request<void>("store_asset_thumbnail", { assetId, jpeg }),
  readTextPreview: (token: string, encoding?: string) => request<TextPreview>("read_text_preview", { token, encoding }),
  saveReadingProgress: (assetId: string, progress: string) => request<void>("save_reading_progress", { assetId, progress }),
  getAssetDocument: (assetId: string) => request<DocumentInfo>("get_asset_document", { assetId }),
  recordActivity: () => request<void>("record_activity"),
  changeVaultPassword: (oldPassword: string, newPassword: string) =>
    request<void>("change_vault_password", { oldPassword, newPassword }),
  verifyVault: (mode: "structure" | "manifest" | "full") =>
    request<string>("verify_vault", { mode }),
  createBackup: (destPath: string) => request<string>("create_backup", { destPath }),
  inspectBackup: (path: string) => request<BackupSummary>("inspect_backup", { path }),
  verifyBackup: (path: string, password?: string, recoveryCode?: string) =>
    request<string>("verify_backup", { path, password: password ?? null, recoveryCode: recoveryCode ?? null }),
  restoreBackup: (path: string, password: string | null, destParent: string, name: string, fullVerify: boolean, recoveryCode?: string) =>
    request<string>("restore_backup", { path, password, recoveryCode: recoveryCode ?? null, destParent, name, fullVerify }),
  getTaskStatus: async (taskId: string) => {
    const result = await request<BackendTask | ManagerTask | null>("get_manager_task_status", { taskId });
    return result ? normalizeTask(result) : null;
  },
  listTasks: async () => (await request<Array<BackendTask | ManagerTask>>("list_manager_tasks")).map(normalizeTask),
  cancelTask: (taskId: string) => request<boolean>("cancel_manager_task", { taskId }),
  choosePath: async (kind: "vaultFolder" | "vault" | "files" | "directory" | "pvlt"): Promise<string | string[] | null> => {
    // ADR-0036：容器也支持多选，批量导入才有入口。
    const multiple = kind === "files" || kind === "pvlt";
    if (mockBackend) return mockBackend.call("plugin:dialog|open", { directory: kind === "vaultFolder" || kind === "vault" || kind === "directory", multiple, filter: kind }) as Promise<string | null>;
    if (!isTauriAvailable()) return null;
    return invoke<string | string[] | null>("plugin:dialog|open", {
      options: {
        directory: kind === "vaultFolder" || kind === "vault" || kind === "directory",
        multiple,
        filters: kind === "pvlt"
          ? [{ name: "Private Vault container", extensions: ["pvlt", "pvault"] }]
          : undefined,
      },
    });
  },
  subscribeEvents: async (onEvent: (event: ManagerTaskEvent) => void): Promise<() => void> => {
    if (!isTauriAvailable() || managerMockMode) return () => undefined;
    const names: ManagerTaskEvent["event"][] = ["manager://task", "vault://locked", "vault://progress"];
    const unlisteners = await Promise.all(names.map((name) => listen(name, (event) => {
      const payload = name === "manager://task" ? normalizeTask(event.payload as BackendTask) : event.payload;
      onEvent({ event: name, payload });
    })));
    return () => unlisteners.forEach((unlisten) => unlisten());
  },
};
