import type { Folder } from "../types";

export function compareFolders(left: Folder, right: Folder): number {
  return left.sortOrder - right.sortOrder || left.name.localeCompare(right.name);
}

export function rootsOf(folders: Folder[]): Folder[] {
  const ids = new Set(folders.map((folder) => folder.id));
  return folders.filter((folder) => !ids.has(folder.parentId)).sort(compareFolders);
}

export function childrenOf(folders: Folder[], parentId: string): Folder[] {
  return folders.filter((folder) => folder.parentId === parentId).sort(compareFolders);
}

export function descendantIds(folders: Folder[], id: string): Set<string> {
  const result = new Set<string>();
  const visit = (parentId: string) => {
    for (const folder of folders) {
      if (folder.parentId === parentId && !result.has(folder.id)) {
        result.add(folder.id);
        visit(folder.id);
      }
    }
  };
  visit(id);
  return result;
}