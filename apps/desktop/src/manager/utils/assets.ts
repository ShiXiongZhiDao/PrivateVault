import type { Asset, AssetCategory } from "../types";

export type ReaderKind = "image" | "text" | "pdf" | "video" | "audio" | "cbz" | "epub" | "unsupported" | "other";

export function extensionOf(name: string): string {
  return name.split(".").pop()?.toLocaleLowerCase() ?? "";
}

export function assetCategory(asset: Pick<Asset, "name" | "mime">): AssetCategory {
  const extension = extensionOf(asset.name);
  if (["jpg", "jpeg", "png", "webp", "gif", "bmp"].includes(extension)) return "image";
  if (["mp4", "m4v", "webm", "mkv", "mov", "avi", "wmv"].includes(extension) || asset.mime.startsWith("video/")) return "video";
  if (extension === "cbz") return "comic";
  if (extension === "epub") return "novel";
  if (["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt"].includes(extension)) return "document";
  if (["mp3", "aac", "flac", "wav", "ogg", "m4a"].includes(extension) || asset.mime.startsWith("audio/")) return "audio";
  if (["zip", "rar", "7z", "tar", "gz"].includes(extension)) return "archive";
  return "other";
}

export function readerKind(asset: Pick<Asset, "name" | "mime">): ReaderKind {
  const extension = extensionOf(asset.name);
  if (["cbr", "rar", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "svg"].includes(extension)) return "unsupported";
  if (["jpg", "jpeg", "png", "gif", "webp", "avif", "bmp", "tif", "tiff"].includes(extension) || asset.mime.startsWith("image/")) return "image";
  if (["txt", "md", "log", "csv"].includes(extension) || asset.mime.startsWith("text/")) return "text";
  if (extension === "pdf" || asset.mime === "application/pdf") return "pdf";
  if (extension === "cbz") return "cbz";
  if (extension === "epub") return "epub";
  if (["mp4", "webm", "mov", "avi", "mkv", "m4v", "hevc", "h265"].includes(extension) || asset.mime.startsWith("video/")) return "video";
  if (asset.mime.startsWith("audio/")) return "audio";
  return "other";
}

export function unsupportedKey(asset: Pick<Asset, "name" | "mime">): string | null {
  const extension = extensionOf(asset.name);
  if (["cbr", "rar"].includes(extension)) return "unsupportedComicArchive";
  if (["doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp"].includes(extension)) return "unsupportedOffice";
  if (extension === "svg") return "unsupportedSvg";
  return null;
}

const intlLocale = (locale: string): string => locale.toLowerCase().startsWith("zh") ? "zh-CN" : "en-US";

export function formatBytes(value: number, locale = "en"): string {
  if (!Number.isFinite(value) || value <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const index = Math.min(units.length - 1, Math.floor(Math.log(value) / Math.log(1024)));
  const amount = value / 1024 ** index;
  return `${new Intl.NumberFormat(intlLocale(locale), { maximumFractionDigits: index > 2 ? 1 : 0 }).format(amount)} ${units[index]}`;
}

export function formatDate(timestamp: number, locale = "en", includeTime = true): string {
  const milliseconds = timestamp < 100_000_000_000 ? timestamp * 1000 : timestamp;
  if (!milliseconds) return "—";
  return new Intl.DateTimeFormat(intlLocale(locale), {
    year: "numeric", month: "short", day: "numeric", ...(includeTime ? { hour: "2-digit", minute: "2-digit" } : {}),
  }).format(new Date(milliseconds));
}

export function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "00:00";
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const remainder = Math.floor(seconds % 60);
  return hours ? `${hours}:${String(minutes).padStart(2, "0")}:${String(remainder).padStart(2, "0")}` : `${String(minutes).padStart(2, "0")}:${String(remainder).padStart(2, "0")}`;
}

export function documentResourceUrl(streamUrl: string, path: string): string {
  return streamUrl.replace(/\/stream(?=\?|$)/, `/doc/${encodeURIComponent(path)}`);
}

export function downloadPercent(progress: { bytesDownloaded: number; bytesTotal: number } | null | undefined): number {
  if (!progress?.bytesTotal) return 0;
  return Math.max(0, Math.min(100, Math.round(progress.bytesDownloaded / progress.bytesTotal * 100)));
}

export function taskPercent(task: { progress: { filesTotal: number; filesDone: number; bytesTotal: number; bytesDone: number } }): number {
  if (task.progress.bytesTotal) return Math.max(0, Math.min(100, Math.round(task.progress.bytesDone / task.progress.bytesTotal * 100)));
  if (task.progress.filesTotal) return Math.max(0, Math.min(100, Math.round(task.progress.filesDone / task.progress.filesTotal * 100)));
  return 0;
}

export function unique<T>(values: T[]): T[] {
  return [...new Set(values)];
}
