import { reactive } from "vue";

export type AssetDropTarget = { kind: "folder" | "tag"; id: string };
export type FolderDropTarget = { kind: "folder"; id: string };
export type DragSession<T> = { active: boolean; ids: string[]; over: T | null; hoverLibrary: boolean };

export const assetDrag = reactive<DragSession<AssetDropTarget>>({ active: false, ids: [], over: null, hoverLibrary: false });

export const folderDrag = reactive<DragSession<FolderDropTarget>>({ active: false, ids: [], over: null, hoverLibrary: false });

export function folderDropOver(id: string): boolean {
  if (assetDrag.active && assetDrag.over?.kind === "folder" && assetDrag.over.id === id) return true;
  return folderDrag.active && folderDrag.over?.kind === "folder" && folderDrag.over.id === id;
}

export function dropTargetAt(x: number, y: number): { target: AssetDropTarget | null; hoverLibrary: boolean } {
  const hit = document.elementFromPoint(x, y) as HTMLElement | null;
  const row = hit?.closest<HTMLElement>("[data-drop-kind]");
  const kind = row?.dataset.dropKind;
  const target: AssetDropTarget | null = row?.dataset.dropId ? { kind: kind === "tag" ? "tag" : "folder", id: row.dataset.dropId } : null;
  return { target, hoverLibrary: Boolean(hit?.closest("[data-rail-library]")) };
}