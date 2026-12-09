export type TaskId = string;
export type TaskType = "encrypt" | "decrypt" | "verify";
export type TaskState = "pending" | "running" | "cancelling" | "completed" | "failed" | "cancelled";
export type ProgressStage = "authenticating" | "encrypting" | "decrypting" | "verifying" | "publishing";
export type Theme = "system" | "light" | "dark";
export type Language = "system" | "zh" | "en";
export type FilenameMode = "original" | "random";

export interface SafeError {
  category: string;
  code: number;
}

export interface KdfParams {
  memoryKib: number;
  iterations: number;
  parallelism: number;
}

export interface StructureReport {
  formatVersion: number;
  algorithmSuiteId: number;
  kdfId: number;
  kdfParams: KdfParams;
  headerLength: number;
  metadataCiphertextLength: number;
  chunkSize: number;
  chunkCount: number;
  totalPlaintextLength: number;
  containerLength: number;
}

export interface PreflightInfo {
  sessionId: string;
  restoreFilename: string;
  originalFileLength: number;
  kdfParams: KdfParams;
}

export interface TaskStatus {
  taskId: string;
  taskType: TaskType;
  state: TaskState;
  stage: ProgressStage | null;
  processedBytes: number;
  totalBytes: number;
  bytesPerSecond: number;
  etaSeconds: number | null;
  errorCategory: string | null;
  errorCode: number | null;
  outputPath: string | null;
  /** ADR-0035：批量任务文件计数；单文件任务为 1。 */
  filesTotal: number;
  filesDone: number;
  currentFile: string | null;
  /** ADR-0035：逐文件结果（成功 / 跳过 / 失败 + 原因）。 */
  outcomes: FileOutcome[];
}

export interface FileOutcome {
  name: string;
  status: "success" | "skipped" | "failed";
  reason: string | null;
}

export interface TaskProgress {
  status: TaskStatus;
}

export interface TaskCompletion {
  taskId: string;
  taskType: TaskType;
  outputPath: string | null;
}

export interface TaskFailure {
  taskId: string;
  taskType: TaskType;
  errorCategory: string;
  errorCode: number;
}

export type StartupPage = "manager" | "home";

export interface AppSettings {
  theme: Theme;
  language: Language;
  openFolderAfter: boolean;
  filenameMode: FilenameMode;
  startupPage: StartupPage;
  lastVaultId: string | null;
  /** ADR-0040：启动后是否自动检查更新；旧 settings.json 缺字段时由后端回退为 true。 */
  autoCheckUpdates: boolean;
}

export interface FileInfo {
  name: string;
  size: number;
  isFile: boolean;
}

export interface JournalEntry {
  task_id: string;
  path: string;
}

export type TextEncoding = "utf-8" | "utf-16le" | "utf-16be" | "gb18030";

export interface ReaderTicket {
  token: string;
  streamUrl: string;
  thumbUrl: string | null;
  mime: string;
  size: number;
  hasThumbnail: boolean;
  progress: string;
}

export interface TextPreview {
  text: string;
  encoding: TextEncoding;
  truncated: boolean;
}
