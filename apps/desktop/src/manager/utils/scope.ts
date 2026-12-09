import type { AssetScope, Folder, Tag } from "../types";
import { categoryLabelKey } from "./categories";

export function scopeTitleFor(
  scope: AssetScope,
  sources: { folders: Folder[]; tags: Tag[] },
  t: (key: string) => string,
): string {
  if (scope.kind === "home") return t("homePage");
  if (scope.kind === "folder") return sources.folders.find((folder) => folder.id === scope.id)?.name ?? t("folders");
  if (scope.kind === "tag") return sources.tags.find((tag) => tag.id === scope.id)?.name ?? t("tags");
  if (scope.kind === "category") return t(categoryLabelKey(scope.category));
  return t(scope.kind === "recent" ? "recent" : scope.kind === "favorites" ? "favorites" : scope.kind === "trash" ? "trash" : "allAssets");
}