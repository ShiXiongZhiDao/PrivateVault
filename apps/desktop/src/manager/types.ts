export type HexId = string;
export const ROOT_FOLDER_ID = "00000000000000000000000000000000";
export type ThemeMode = "system" | "light" | "dark";
export type LanguageMode = "system" | "en" | "zh";
/** 皮肤（Skin）：原为门皮（锁定态金库之门视觉主题，ADR-0023），ADR-0024 起扩展为全应用皮肤（字段名沿用 doorSkin）；共四款：简洁初版 + 三款奢华稿。 */
export type DoorSkin = "skin-00" | "skin-01" | "skin-02" | "skin-03";
export type ViewMode = "grid" | "list";
export type AssetCategory = "image" | "video" | "comic" | "novel" | "document" | "audio" | "archive" | "other";
export type SortField = "name" | "importedAt" | "size" | "type";
export type SortDirection = "asc" | "desc";
export type TextEncoding = "utf-8" | "utf-16le" | "utf-16be" | "gb18030";

export interface SafeError {
  category: string;
  code: number;
}

export interface VaultStatus {
  locked: boolean;
  path: string | null;
  formatVersion: number;
}

/** 保险箱注册表条目（明文索引，解锁前可读）。 */
export interface RegistryEntry {
  vaultId: string;
  name: string;
  path: string;
  createdAt: number;
  lastUsedAt: number;
}

export interface VaultInfo {
  vaultName: string;
  assetCount: number;
  folderCount: number;
  tagCount: number;
  totalBytes: number;
  formatVersion: number;
  manifestGeneration: number;
}

export interface VaultSettings {
  autoLockMinutes: number;
  defaultSort: number;
  viewMode: number;
}

export interface Folder {
  id: HexId;
  parentId: HexId;
  name: string;
  sortOrder: number;
  deleted: boolean;
  deletedAt: number;
  trashGroup: HexId;
}

export interface Tag {
  id: HexId;
  name: string;
}

export interface Asset {
  id: HexId;
  name: string;
  size: number;
  mime: string;
  folderId: HexId;
  tagIds: HexId[];
  favorite: boolean;
  importedAt: number;
  objectId: HexId;
  thumbId?: HexId | null;
  deleted: boolean;
  deletedAt: number;
  trashGroup: HexId;
  progress?: string;
  progressAt?: number;
  thumbnailUrl?: string | null;
  integrity?: "verified" | "pending" | "failed";
}

export interface AssetDetail extends Asset {
  originalName?: string;
  createdAt?: number;
}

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

export interface DocumentEntry {
  name: string;
  compressedSize: number;
  uncompressedSize: number;
}

export interface DocumentInfo {
  kind: "cbz" | "epub";
  entries: DocumentEntry[];
  cover: DocumentEntry | null;
}

export interface BackupHeader {
  vaultId: string;
  createdAt: number;
  entryCount: number;
  totalFileBytes: number;
}

export interface BackupEntry {
  path: string;
  fileLen: number;
  sha256: string;
}

export interface BackupSummary {
  header: BackupHeader;
  entries: BackupEntry[];
}

export interface VerificationReport {
  mode: "structure" | "manifest" | "full";
  checkedObjects: number;
  checkedThumbnails: number;
  issues: Array<{ kind: string; id: string }>;
}

export interface AssetFilter {
  folderId?: HexId | null;
  tagIds?: HexId[];
  favoriteOnly?: boolean;
  taggedOnly?: boolean;
  recent?: boolean;
  trash?: boolean;
  category?: AssetCategory;
}

export interface AssetSort {
  field: SortField;
  direction: SortDirection;
}

export interface ListAssetsParams {
  query: string;
  filter: AssetFilter;
  sort: AssetSort;
  offset: number;
  limit: number;
}

export interface AssetPage {
  assets: Asset[];
  total: number;
  snapshotGeneration: number;
}

export type ScopeKind = "home" | "all" | "recent" | "favorites" | "category" | "folder" | "tag" | "trash";

export interface AssetScope {
  kind: ScopeKind;
  id?: HexId;
  category?: AssetCategory;
}

export interface ImportOptions {
  commitFiles: number;
  commitBytes: number;
  skipDuplicates?: boolean;
}

export interface DuplicateGroup {
  hash: string;
  name: string;
  size: number;
  paths: string[];
  existingAssetIds: HexId[];
}

export interface ImportPreflight {
  filesTotal: number;
  bytesTotal: number;
  duplicates: DuplicateGroup[];
}

export type ManagerTaskType = "import" | "importPvlt" | "exportPvlt" | "exportPlain" | "verify" | "backup" | "restore";
export type ManagerTaskState = "pending" | "running" | "cancelling" | "completed" | "failed" | "cancelled";

export interface TaskProgress {
  filesTotal: number;
  filesDone: number;
  bytesTotal: number;
  bytesDone: number;
  currentFile?: string | null;
  bytesPerSecond?: number;
  etaSeconds?: number | null;
}

export interface FileTaskReport {
  processed: number;
  bytes: number;
  cancelled: boolean;
  skipped: Array<{ path: string; reason: string }>;
}

export interface ManagerTask {
  taskId: string;
  type: ManagerTaskType;
  state: ManagerTaskState;
  label: string;
  progress: TaskProgress;
  error?: SafeError;
  report?: FileTaskReport;
  verification?: VerificationReport;
  createdAt: number;
}

export interface ManagerTaskEvent {
  event: "manager://task" | "vault://changed" | "vault://locked" | "vault://progress";
  payload: unknown;
}

/** ADR-0028：查看器窗口保存进度后的广播载荷。 */
export interface ProgressChangedEvent {
  assetId: string;
  progress: string;
}


export interface AppearanceSettings {
  theme: ThemeMode;
  language: LanguageMode;
  doorSkin: DoorSkin;
  /** ADR-0025：解锁入场动画开关（金晕+淡入，默认开启，reduced-motion 自动降级）。 */
  unlockEnterAnimation: boolean;
}

export type ManagerDialogState =
  | { kind: "folder"; mode: "create" | "rename" | "move" | "delete"; folderId?: string; parentId?: string | null }
  | { kind: "tag"; mode: "create" | "rename" | "delete"; tagId?: string }
  | { kind: "assetBatch"; action: "move" | "tags" | "delete" | "restore" | "purge" | "exportPvlt" | "exportPlain" | "lock"; ids: string[]; groups?: string[] }
  | { kind: "importPvlt" };

export type ManagerDialogResult =
  | { kind: "folder"; mode: "create" | "rename" | "move" | "delete"; folderId?: string; name: string; parentId: string | null }
  | { kind: "tag"; mode: "create" | "rename" | "delete"; tagId?: string; name: string }
  | { kind: "assetBatch"; action: "move" | "tags" | "delete" | "restore" | "purge" | "exportPvlt" | "exportPlain" | "lock"; ids: string[]; groups?: string[]; folderId?: string; tagIds?: string[]; remove?: boolean; destDir?: string; password?: string; acknowledged?: boolean }
  | { kind: "importPvlt"; paths: string[]; password: string; folderId: string | null };
