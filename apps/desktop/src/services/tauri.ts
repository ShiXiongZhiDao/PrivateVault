import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import type {
  AppSettings, FileInfo, FilenameMode, JournalEntry, KdfParams, PreflightInfo, ReaderTicket, SafeError,
  StructureReport, TaskCompletion, TaskFailure, TaskId, TaskProgress, TaskStatus, TaskType, TextEncoding,
  TextPreview,
} from "../types/models";

export class VaultCommandError extends Error {
  constructor(public detail: SafeError) {
    super(detail.category);
    this.name = "VaultCommandError";
  }
}

export async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    if (typeof error === "object" && error !== null && "category" in error && "code" in error) {
      throw new VaultCommandError(error as SafeError);
    }
    throw error;
  }
}

/** 只有桌面运行时才有原生文件对话框；纯 Web 调试下返回空结果，避免未捕获的 Promise 拒绝。 */
export function isDesktop(): boolean {
  return "__TAURI_INTERNALS__" in window;
}

export const api = {
  selectInputFile: () => (isDesktop() ? call<string | null>("select_input_file") : Promise.resolve(null)),
  /** ADR-0035：多选，一次返回多个路径（可为空数组）。 */
  selectInputFiles: () => (isDesktop() ? call<string[]>("select_input_files") : Promise.resolve([])),
  selectOutputDirectory: () => (isDesktop() ? call<string | null>("select_output_directory") : Promise.resolve(null)),
  getFileInfo: (path: string) => call<FileInfo>("get_file_info", { path }),
  targetExists: (path: string) => call<boolean>("target_exists", { path }),
  inspect: (path: string) => call<StructureReport>("inspect_container", { path }),
  preflight: (path: string, password: string, confirmedKdf?: KdfParams) =>
    call<PreflightInfo>("preflight_decrypt", { path, password, confirmedKdf }),
  encrypt: (inputPath: string, outputDirectory: string, filenameMode: FilenameMode, password: string) =>
    call<TaskId>("start_encrypt", { inputPath, outputDirectory, filenameMode, password }),
  /** ADR-0035：批量加密，整批共用一个密码与输出目录/文件名模式。 */
  encryptBatch: (items: Array<{ inputPath: string; size: number }>, outputDirectory: string, filenameMode: FilenameMode, password: string) =>
    call<TaskId>("start_batch_encrypt", { items, outputDirectory, filenameMode, password }),
  decrypt: (sessionId: string, outputDirectory: string, restoreFilename?: string) =>
    call<TaskId>("start_decrypt", { sessionId, outputDirectory, restoreFilename }),
  /** ADR-0035：批量解密，整批共用一个密码与输出目录；每个容器带自己的确认参数。 */
  decryptBatch: (items: Array<{ path: string; size: number; restoreFilename?: string; confirmedKdf?: KdfParams }>, outputDirectory: string, password: string) =>
    call<TaskId>("start_batch_decrypt", { items, outputDirectory, password }),
  verify: (path: string, password: string, confirmedKdf?: KdfParams) =>
    call<TaskId>("start_verify", { path, password, confirmedKdf }),
  cancel: (taskId: TaskId) => call<boolean>("cancel_task", { taskId }),
  cancelActive: () => call<boolean>("cancel_active"),
  status: (taskId: TaskId) => call<TaskStatus | null>("get_task_status", { taskId }),
  takeStartupPaths: () => call<string[]>("take_startup_paths"),
  openOutput: () => call<void>("open_output_directory"),
  getSettings: () => call<AppSettings>("get_settings"),
  updateSettings: (settings: AppSettings) => call<AppSettings>("update_settings", { settings }),
  /** ADR-0042：开机自启以注册表为准，不写进 settings.json。 */
  getAutostartStatus: () => call<boolean>("get_autostart_status"),
  setAutostart: (enabled: boolean) => call<boolean>("set_autostart", { enabled }),
  /** ADR-0042：把生效语言推给托盘菜单。 */
  setTrayLanguage: (language: string) => call<void>("set_tray_language", { language }),
  /** 组件不直接调用 Tauri API，统一经这里（docs/ARCHITECTURE.md §8）。 */
  appVersion: () => (isDesktop() ? getVersion() : Promise.resolve("—")),
  /** ADR-0040：便携版没有安装器可执行，只能跳转下载页。 */
  isInstalledBuild: () => (isDesktop() ? call<boolean>("is_installed_build") : Promise.resolve(false)),
  openReleasePage: () => (isDesktop() ? call<void>("open_release_page") : Promise.resolve()),
  /** ADR-0041：关于页外链只接受后端白名单 key（website / github / gitee），前端拼不出任意 URL。 */
  openAboutLink: (key: "website" | "github" | "gitee") =>
    isDesktop() ? call<void>("open_about_link", { key }) : Promise.resolve(),
  discardPreflight: (sessionId: string) => call<void>("discard_preflight", { sessionId }),
  pendingTempFiles: () => call<JournalEntry[]>("list_pending_temp_files"),
  cleanupTempFiles: (entries: JournalEntry[]) => call<JournalEntry[]>("cleanup_temp_files", { entries }),
  openAssetReader: (assetId: string) => call<ReaderTicket>("open_asset_reader", { assetId }),
  closeAssetReader: (token: string) => call<void>("close_asset_reader", { token }),
  readTextPreview: (token: string, encoding?: TextEncoding) =>
    call<TextPreview>("read_text_preview", { token, encoding }),
  saveReadingProgress: (assetId: string, progress: string) =>
    call<void>("save_reading_progress", { assetId, progress }),
};

export type { TaskCompletion, TaskFailure, TaskProgress, TaskStatus, TaskType };
