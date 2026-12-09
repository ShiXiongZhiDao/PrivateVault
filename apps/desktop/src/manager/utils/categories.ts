import { Archive, AudioLines, BookOpen, FileText, Film, HardDrive, Image, type LucideIcon } from "@lucide/vue";
import type { AssetCategory } from "../types";

export const categoryOrder: AssetCategory[] = ["image", "video", "comic", "novel", "document", "audio", "archive", "other"];

export const categoryLabelKeys: Record<AssetCategory, string> = {
  image: "images",
  video: "videos",
  comic: "comics",
  novel: "novels",
  document: "documents",
  audio: "audio",
  archive: "archives",
  other: "other",
};

export const categoryIcons: Record<AssetCategory, LucideIcon> = {
  image: Image,
  video: Film,
  comic: BookOpen,
  novel: FileText,
  document: FileText,
  audio: AudioLines,
  archive: Archive,
  other: HardDrive,
};

export function categoryLabelKey(category: AssetCategory | undefined): string {
  return categoryLabelKeys[category ?? "other"];
}