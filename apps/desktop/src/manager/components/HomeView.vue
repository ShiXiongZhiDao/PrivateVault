<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import {
  AppWindow, Archive, ArrowDown, ArrowDownUp, ArrowLeft, ArrowRight, ArrowUp, AudioLines, BookOpen, Boxes, Check,
  ChevronLeft, ChevronRight, Clock3, Download, ExternalLink, Eye, File, FileKey2, FileText, Film,
  Folder, FolderInput, FolderPlus, Grid2X2, Image, Info, List, LoaderCircle, Pencil, Play, Plus,
  RotateCcw, RotateCw, Search, SlidersHorizontal, SquareCheck, Star, Tag, Trash2, Upload, X, type LucideIcon,
} from "@lucide/vue";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import ContextMenu from "./ContextMenu.vue";
import type { MenuEntry } from "../menu";
import Inspector from "./Inspector.vue";
import PvModal from "./PvModal.vue";
import { isTauriAvailable, managerApi } from "../api";
import { managerLocale, useManagerI18n } from "../i18n";
import { useManagerStore } from "../store/manager";
import { useManagerTabs } from "../tabs";
import { assetCategory, extensionOf, formatBytes, formatDate, readerKind } from "../utils/assets";
import { categoryIcons, categoryLabelKey, categoryOrder } from "../utils/categories";
import { assetDrag, dropTargetAt, folderDrag, folderDropOver, type AssetDropTarget } from "../utils/assetDrag";
import { childrenOf, descendantIds, rootsOf } from "../utils/folders";
import { createPointerDrag } from "../utils/pointerDrag";
import { readStored, writeStored } from "../utils/preferences";
import { scopeTitleFor } from "../utils/scope";
import type { Asset, AssetScope, AssetSort, Folder as VaultFolder, ImportPreflight } from "../types";

const store = useManagerStore();
const t = useManagerI18n();
const emit = defineEmits<{
  tasks: []; "new-folder": [parentId: string | null]; "new-tag": []; "import-pvlt": [];
  "asset-dialog": [kind: "move" | "tags" | "delete" | "restore" | "purge" | "exportPvlt" | "exportPlain" | "lock", ids: string[]];
  "folder-action": [action: "rename" | "move" | "delete", folder: VaultFolder];
  "open-reader": [asset: Asset];
  "quick-view": [asset: Asset];
  navigate: [scope: AssetScope];
}>();
const tabs = useManagerTabs();
const searchInput = ref<HTMLInputElement | null>(null);
const folderInput = ref<HTMLInputElement | null>(null);
const scrollArea = ref<HTMLElement | null>(null);
const thumbnailObserver = ref<IntersectionObserver | null>(null);
const observedThumbCards = new Set<HTMLElement>();
const importMenu = ref(false);
const sortMenuOpen = ref(false);
const sortWrap = ref<HTMLElement | null>(null);
const viewOptionsOpen = ref(false);
const viewOptionsWrap = ref<HTMLElement | null>(null);
const CARD_SIZE_KEY = "pv.manager.cardSize";
const CARD_SIZES = [
  { cell: 132, label: "sizeCompact" },
  { cell: 164, label: "sizeSmall" },
  { cell: 200, label: "sizeStandard" },
  { cell: 248, label: "sizeLarge" },
  { cell: 300, label: "sizeHuge" },
] as const;
const cardSizeIndex = ref(readStored(CARD_SIZE_KEY, (raw) => {
  const stored = Number(raw);
  return Number.isInteger(stored) && stored >= 0 && stored < CARD_SIZES.length ? stored : null;
}) ?? 2);
const cardCell = computed(() => CARD_SIZES[cardSizeIndex.value].cell);
const cardHeight = computed(() => Math.round(cardCell.value * 0.74));
const cardSizeLabel = computed(() => CARD_SIZES[cardSizeIndex.value].label);
function setCardSize(index: number) {
  cardSizeIndex.value = Math.max(0, Math.min(CARD_SIZES.length - 1, Math.round(index)));
  writeStored(CARD_SIZE_KEY, String(cardSizeIndex.value));
}
function resetCardSize() { setCardSize(2); }
const GRID_META_KEY = "pv.manager.gridMeta";
const gridMeta = reactive({ name: true, size: false, date: false, format: false });
const storedMeta = readStored(GRID_META_KEY, (raw) => JSON.parse(raw) as Partial<typeof gridMeta>);
if (storedMeta) {
  for (const key of ["name", "size", "date", "format"] as const) {
    if (typeof storedMeta[key] === "boolean") gridMeta[key] = storedMeta[key] as boolean;
  }
}
const META_FIELDS = [
  { key: "name", label: "name" },
  { key: "size", label: "size" },
  { key: "date", label: "dateLabel" },
  { key: "format", label: "format" },
] as const;
function toggleGridMeta(key: "name" | "size" | "date" | "format") {
  gridMeta[key] = !gridMeta[key];
  writeStored(GRID_META_KEY, gridMeta);
}
function cardMeta(asset: Asset): string {
  const parts: string[] = [];
  if (gridMeta.format && assetCategory(asset) === "video") parts.push(extensionOf(asset.name).toUpperCase() || "VIDEO");
  if (gridMeta.size) parts.push(formatBytes(asset.size, locale.value));
  if (gridMeta.date) parts.push(formatDate(asset.importedAt, locale.value, true));
  return parts.join(" · ");
}
const cardMetaById = computed(() => {
  const map = new Map<string, string>();
  for (const asset of store.assets) map.set(asset.id, cardMeta(asset));
  return map;
});
const duplicatePrompt = ref<ImportPreflight | null>(null);
const pendingImportPaths = ref<string[]>([]);
const checkingImport = ref(false);
const dragDepth = ref(0);
const dragActive = ref(false);
const inspectorOpen = ref(true);
const focusedId = ref<string | null>(null);
const viewportWidth = ref(900);
const renameTarget = ref<Asset | null>(null);
const renameName = ref("");
const marqueeRect = ref<{ left: number; top: number; width: number; height: number } | null>(null);
const menu = ref<null | { x: number; y: number; kind: "asset" | "folder" | "blank"; asset?: Asset; folder?: VaultFolder }>(null);
let marqueeOrigin: { x: number; y: number } | null = null;
let marqueeMoved = false;
let resizeObserver: ResizeObserver | undefined;
let unlistenDragDrop: (() => void) | undefined;

const locale = computed(() => managerLocale.value === "zh" ? "zh-CN" : "en-US");
const isTrash = computed(() => store.scope.kind === "trash");
const selectedBytes = computed(() => store.selectedAssets.reduce((total, asset) => total + asset.size, 0));
/** 批量栏的「全选」只在当前页还没全选时出现；清除选择由旁边的 × 负责。 */
const allSelected = computed(() => store.assets.length > 0 && store.selectedIds.length >= store.assets.length);

const LIST_COLUMN_KEY = "pv.manager.listColumns";
const LIST_COLUMN_DEFAULTS = { name: 220, items: 80, size: 100, date: 140 };
type ListColumnKey = keyof typeof LIST_COLUMN_DEFAULTS;
const listWidths = reactive<Record<ListColumnKey, number>>({ ...LIST_COLUMN_DEFAULTS });
try {
  const saved = JSON.parse(localStorage.getItem(LIST_COLUMN_KEY) ?? "null") as Partial<Record<ListColumnKey, number>> | null;
  for (const key of Object.keys(LIST_COLUMN_DEFAULTS) as ListColumnKey[]) {
    const value = Number(saved?.[key]);
    if (Number.isFinite(value)) listWidths[key] = Math.min(480, Math.max(60, value));
  }
} catch { /* Column preferences are optional. */ }
const listColumnsStyle = computed(() => ({
  "--list-cols": `${listWidths.name}px ${listWidths.items}px ${listWidths.size}px ${listWidths.date}px minmax(120px, 1fr)`,
}));
let resizeState: { key: ListColumnKey; startX: number; startWidth: number } | null = null;
let ignoreSortClick = false;
function startColumnResize(key: ListColumnKey, event: PointerEvent) {
  event.preventDefault();
  event.stopPropagation();
  ignoreSortClick = true;
  resizeState = { key, startX: event.clientX, startWidth: listWidths[key] };
  document.body.style.cursor = "col-resize";
  document.body.style.userSelect = "none";
  window.addEventListener("pointermove", onColumnResize);
  window.addEventListener("pointerup", stopColumnResize, { once: true });
}
function onColumnResize(event: PointerEvent) {
  if (!resizeState) return;
  listWidths[resizeState.key] = Math.min(480, Math.max(60, Math.round(resizeState.startWidth + event.clientX - resizeState.startX)));
}
function stopColumnResize() {
  resizeState = null;
  document.body.style.cursor = "";
  document.body.style.userSelect = "";
  window.removeEventListener("pointermove", onColumnResize);
  try { localStorage.setItem(LIST_COLUMN_KEY, JSON.stringify(listWidths)); } catch { /* Preference persistence is optional. */ }
}
function resetListColumns() {
  Object.assign(listWidths, LIST_COLUMN_DEFAULTS);
  try { localStorage.removeItem(LIST_COLUMN_KEY); } catch { /* Preference persistence is optional. */ }
}

const INSPECTOR_WIDTH_KEY = "pv.manager.inspectorWidth";
const INSPECTOR_WIDTH_DEFAULT = 280;
const INSPECTOR_WIDTH_MIN = 200;
const INSPECTOR_WIDTH_MAX = 600;
const inspectorWidth = ref(INSPECTOR_WIDTH_DEFAULT);
try {
  const saved = Number(localStorage.getItem(INSPECTOR_WIDTH_KEY));
  if (Number.isFinite(saved) && saved > 0) inspectorWidth.value = Math.min(INSPECTOR_WIDTH_MAX, Math.max(INSPECTOR_WIDTH_MIN, Math.round(saved)));
} catch { /* Panel width preference is optional. */ }
let inspectorResize: { startX: number; startWidth: number } | null = null;
function startInspectorResize(event: PointerEvent) {
  event.preventDefault();
  inspectorResize = { startX: event.clientX, startWidth: inspectorWidth.value };
  document.body.style.cursor = "col-resize";
  document.body.style.userSelect = "none";
  window.addEventListener("pointermove", onInspectorResize);
  window.addEventListener("pointerup", stopInspectorResize, { once: true });
}
function onInspectorResize(event: PointerEvent) {
  if (!inspectorResize) return;
  inspectorWidth.value = Math.min(INSPECTOR_WIDTH_MAX, Math.max(INSPECTOR_WIDTH_MIN, Math.round(inspectorResize.startWidth + inspectorResize.startX - event.clientX)));
}
function stopInspectorResize() {
  inspectorResize = null;
  document.body.style.cursor = "";
  document.body.style.userSelect = "";
  window.removeEventListener("pointermove", onInspectorResize);
  try { localStorage.setItem(INSPECTOR_WIDTH_KEY, String(inspectorWidth.value)); } catch { /* Preference persistence is optional. */ }
}
function resetInspectorWidth() {
  inspectorWidth.value = INSPECTOR_WIDTH_DEFAULT;
  try { localStorage.removeItem(INSPECTOR_WIDTH_KEY); } catch { /* Preference persistence is optional. */ }
}
const scopeTitle = computed(() => scopeTitleFor(store.scope, { folders: store.folders, tags: store.tags }, t.value));
const typeItems = categoryOrder.map((category) => ({ category, label: categoryLabelKey(category), icon: categoryIcons[category] }));
const showTypeStrip = computed(() => store.scope.kind === "all" || store.scope.kind === "category");
const sortValue = computed(() => `${store.sort.field}:${store.sort.direction}`);
const sortOptions = [
  { value: "name:asc", label: "nameAsc" }, { value: "name:desc", label: "nameDesc" },
  { value: "importedAt:desc", label: "newest" }, { value: "importedAt:asc", label: "oldest" },
  { value: "size:desc", label: "largest" }, { value: "size:asc", label: "smallest" }, { value: "type:asc", label: "typeSort" },
];
const sortMenuOptions = computed(() => sortOptions.map((option) => ({ value: option.value, label: t.value(option.label) })));
const crumbs = computed<Array<{ label: string; scope: AssetScope }>>(() => {
  const scope = store.scope;
  const root = { label: t.value("allAssets"), scope: { kind: "all" } as AssetScope };
  if (scope.kind === "folder") {
    const chain: VaultFolder[] = [];
    let current = store.folders.find((folder) => folder.id === scope.id);
    while (current) {
      chain.unshift(current);
      const parentId: string | null = current.parentId ?? null;
      current = parentId ? store.folders.find((folder) => folder.id === parentId) : undefined;
    }
    return [root, ...chain.map((folder) => ({ label: folder.name, scope: { kind: "folder" as const, id: folder.id } }))];
  }
  if (scope.kind === "all") return [root];
  return [root, { label: scopeTitle.value, scope }];
});
const childFolders = computed(() => {
  if (store.query.trim()) return [];
  if (store.scope.kind === "folder") return childrenOf(store.folders, store.scope.id ?? "");
  if (store.scope.kind === "all") return rootsOf(store.folders);
  return [];
});
const gridColumns = computed(() => Math.max(1, Math.floor((viewportWidth.value + 10) / (cardCell.value + 10))));
const hasQuery = computed(() => Boolean(store.query.trim()));
const duplicateFileCount = computed(() => duplicatePrompt.value?.duplicates.reduce((total, group) => total + group.paths.length, 0) ?? 0);
const menuItems = computed<MenuEntry[]>(() => {
  const current = menu.value;
  if (!current) return [];
  if (current.kind === "asset" && current.asset) {
    const asset = current.asset;
    const canOpenWindow = ["text", "epub", "pdf", "cbz", "image", "audio"].includes(readerKind(asset));
    return [
      { id: "open", label: t.value("open"), icon: ExternalLink },
      { id: "preview", label: t.value("preview"), icon: Eye },
      ...(canOpenWindow ? [{ id: "newWindow", label: t.value("openInNewWindow"), icon: AppWindow }] : []),
      { id: "favorite", label: asset.favorite ? t.value("unfavorite") : t.value("favorite"), icon: Star },
      { id: "rename", label: t.value("rename"), icon: Pencil },
      { id: "move", label: t.value("batchMove"), icon: FolderInput },
      { id: "tags", label: t.value("batchTags"), icon: Tag },
      { id: "exportPvlt", label: t.value("exportPvlt"), icon: FileKey2, divider: true },
      { id: "exportPlain", label: t.value("exportPlaintext"), icon: Download },
      { id: "delete", label: t.value("delete"), icon: Trash2, danger: true, divider: true },
      { id: "details", label: t.value("details"), icon: Info },
    ];
  }
  if (current.kind === "folder" && current.folder) {
    return [
      { id: "open", label: t.value("open"), icon: ExternalLink },
      { id: "newSubfolder", label: t.value("newSubfolder"), icon: FolderPlus },
      { id: "rename", label: t.value("rename"), icon: Pencil },
      { id: "move", label: t.value("batchMove"), icon: FolderInput },
      { id: "delete", label: t.value("delete"), icon: Trash2, danger: true, divider: true },
    ];
  }
  return [
    { id: "newFolder", label: t.value("newFolder"), icon: FolderPlus },
    { id: "importFiles", label: t.value("importFiles"), icon: Upload, divider: true },
    { id: "importFolder", label: t.value("folders"), icon: FolderPlus },
    { id: "importPvlt", label: t.value("importPvlt"), icon: FileKey2 },
    { id: "refresh", label: t.value("refresh"), icon: RotateCw, divider: true },
    { id: "viewGrid", label: t.value("gridView"), icon: Grid2X2 },
    { id: "viewList", label: t.value("listView"), icon: List },
  ];
});

function assetIcon(asset: Asset): LucideIcon {
  const category = assetCategory(asset);
  return ({ image: Image, video: Film, comic: BookOpen, novel: FileText, document: FileText, audio: AudioLines, archive: Archive, other: File })[category];
}
function goCrumb(scope: AssetScope) { emit("navigate", scope); }
function histBack() { const scope = tabs.go(-1); if (scope) store.setScope(scope); }
function histForward() { const scope = tabs.go(1); if (scope) store.setScope(scope); }
function goUp() {
  const scope = store.scope;
  if (scope.kind === "folder") {
    const folder = store.folders.find((item) => item.id === scope.id);
    emit("navigate", folder?.parentId ? { kind: "folder", id: folder.parentId } : { kind: "all" });
    return;
  }
  if (scope.kind !== "all") emit("navigate", { kind: "all" });
}
function refresh() { void store.loadAssets(); }
function selectCard(asset: Asset, event: MouseEvent) {
  if (performance.now() < suppressClickUntil) return;
  if (event.ctrlKey || event.metaKey || event.shiftKey) void store.selectAsset(asset.id, event.ctrlKey || event.metaKey, event.shiftKey);
  else void store.focusAsset(asset.id);
  focusedId.value = asset.id;
}
const dragPoint = reactive({ x: 0, y: 0 });
const dragSingleName = ref("");
let suppressClickUntil = 0;
const assetPointer = createPointerDrag<Asset>({
  onStart(asset) {
    if (!store.selectedIds.includes(asset.id)) void store.selectAsset(asset.id);
    focusedId.value = asset.id;
    assetDrag.ids = [...store.selectedIds];
    assetDrag.active = true;
    dragSingleName.value = asset.name;
    document.body.style.userSelect = "none";
    document.body.style.cursor = "grabbing";
  },
  onMove(_asset, event) {
    dragPoint.x = event.clientX;
    dragPoint.y = event.clientY;
    updateAssetDropTarget(event.clientX, event.clientY);
  },
  onUp(_asset, moved) {
    const target = assetDrag.over ? { ...assetDrag.over } : null;
    const ids = [...assetDrag.ids];
    finishAssetDrag();
    if (moved) suppressClickUntil = performance.now() + 300;
    if (moved && target) void applyAssetDrop(target, ids);
  },
  onCancel(_asset, moved) {
    if (moved) suppressClickUntil = performance.now() + 300;
    finishAssetDrag();
  },
});
function beginAssetDrag(asset: Asset, event: PointerEvent) {
  if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey || isTrash.value || assetDrag.active || folderDrag.active) return;
  assetPointer.begin(asset, event);
}
function updateAssetDropTarget(x: number, y: number) {
  const hit = dropTargetAt(x, y);
  assetDrag.over = hit.target;
  assetDrag.hoverLibrary = hit.hoverLibrary;
}
async function applyAssetDrop(target: AssetDropTarget, ids: string[]) {
  if (!ids.length) return;
  const assets = ids.map((id) => store.assets.find((asset) => asset.id === id)).filter((asset): asset is Asset => Boolean(asset));
  if (target.kind === "folder") {
    if (assets.length && assets.every((asset) => asset.folderId === target.id)) return;
    const folder = store.folders.find((item) => item.id === target.id);
    try {
      await store.moveAssets(ids, target.id);
      store.notify(t.value("droppedToFolder", { count: ids.length, name: folder?.name ?? "" }), "success");
    } catch { /* The store surfaces the safe error toast. */ }
    return;
  }
  if (assets.length && assets.every((asset) => asset.tagIds.includes(target.id))) return;
  const tag = store.tags.find((item) => item.id === target.id);
  try {
    await store.assignTags(ids, [target.id]);
    store.notify(t.value("taggedAssets", { count: ids.length, name: tag?.name ?? "" }), "success");
  } catch { /* The store surfaces the safe error toast. */ }
}
function finishAssetDrag() {
  assetDrag.active = false;
  assetDrag.ids = [];
  assetDrag.over = null;
  assetDrag.hoverLibrary = false;
  document.body.style.userSelect = "";
  document.body.style.cursor = "";
}
const selectedFolderIds = ref<string[]>([]);
const folderDragName = ref("");
let suppressFolderClickUntil = 0;
let folderAnchor: string | null = null;
watch(() => `${store.scope.kind}:${store.scope.id ?? ""}:${store.scope.category ?? ""}`, () => { selectedFolderIds.value = []; });
function folderSelected(id: string) { return selectedFolderIds.value.includes(id); }
function toggleFolderSelection(id: string) {
  selectedFolderIds.value = folderSelected(id) ? selectedFolderIds.value.filter((selected) => selected !== id) : [...selectedFolderIds.value, id];
  folderAnchor = id;
}
function folderCardClick(folder: VaultFolder, event: MouseEvent) {
  if (performance.now() < suppressFolderClickUntil) return;
  if (event.ctrlKey || event.metaKey) { toggleFolderSelection(folder.id); return; }
  if (event.shiftKey && folderAnchor) {
    const ids = childFolders.value.map((item) => item.id);
    const from = ids.indexOf(folderAnchor);
    const to = ids.indexOf(folder.id);
    if (from >= 0 && to >= 0) {
      const [start, end] = from < to ? [from, to] : [to, from];
      selectedFolderIds.value = [...new Set([...selectedFolderIds.value, ...ids.slice(start, end + 1)])];
      return;
    }
  }
  emit("navigate", { kind: "folder", id: folder.id });
}
const folderPointer = createPointerDrag<VaultFolder>({
  onStart(folder) {
    if (!folderSelected(folder.id)) selectedFolderIds.value = [folder.id];
    folderDrag.ids = [...selectedFolderIds.value];
    folderDrag.active = true;
    folderDragName.value = folder.name;
    document.body.style.userSelect = "none";
    document.body.style.cursor = "grabbing";
  },
  onMove(_folder, event) {
    dragPoint.x = event.clientX;
    dragPoint.y = event.clientY;
    updateFolderDropTarget(event.clientX, event.clientY);
  },
  onUp(_folder, moved) {
    const targetId = folderDrag.over ? folderDrag.over.id : null;
    const ids = [...folderDrag.ids];
    finishFolderDrag();
    if (moved) suppressFolderClickUntil = performance.now() + 300;
    if (moved && targetId) {
      selectedFolderIds.value = [];
      void applyFolderDrop(targetId, ids);
    }
  },
  onCancel(_folder, moved) {
    if (moved) suppressFolderClickUntil = performance.now() + 300;
    finishFolderDrag();
  },
});
function beginFolderDrag(folder: VaultFolder, event: PointerEvent) {
  if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey || folderDrag.active || assetDrag.active) return;
  folderPointer.begin(folder, event);
}
function updateFolderDropTarget(x: number, y: number) {
  const hit = dropTargetAt(x, y);
  folderDrag.over = hit.target?.kind === "folder" ? { kind: "folder", id: hit.target.id } : null;
  folderDrag.hoverLibrary = hit.hoverLibrary;
}
async function applyFolderDrop(targetId: string, ids: string[]) {
  if (!ids.length) return;
  const descendants = new Set<string>();
  for (const id of ids) for (const child of descendantIds(store.folders, id)) descendants.add(child);
  if (ids.includes(targetId) || descendants.has(targetId)) return;
  const movable = ids.filter((id) => store.folders.some((folder) => folder.id === id && folder.parentId !== targetId));
  if (!movable.length) return;
  const target = store.folders.find((folder) => folder.id === targetId);
  try {
    for (const id of movable) await store.moveFolder(id, targetId);
    store.notify(t.value("movedFolders", { count: movable.length, name: target?.name ?? "" }), "success");
  } catch { /* The store surfaces the safe error toast. */ }
}
function finishFolderDrag() {
  folderDrag.active = false;
  folderDrag.ids = [];
  folderDrag.over = null;
  folderDrag.hoverLibrary = false;
  document.body.style.userSelect = "";
  document.body.style.cursor = "";
}
function toggleAssetSelection(asset: Asset) {
  void store.selectAsset(asset.id, true, false);
}
function openCard(asset: Asset) { emit("open-reader", asset); }
function previewAsset(asset: Asset) {
  if (assetCategory(asset) === "video") { openCard(asset); return; }
  emit("quick-view", asset);
}
function cardKey(asset: Asset, event: KeyboardEvent) {
  const index = store.assets.findIndex((item) => item.id === asset.id);
  if (event.key === "Enter") { event.preventDefault(); openCard(asset); return; }
  if (event.key === " ") {
    event.preventDefault();
    if (event.ctrlKey || event.metaKey) void store.selectAsset(asset.id, true, event.shiftKey);
    else previewAsset(asset);
    return;
  }
  let next = index;
  if (event.key === "ArrowRight") next += 1;
  else if (event.key === "ArrowLeft") next -= 1;
  else if (event.key === "ArrowDown") next += store.viewMode === "list" ? 1 : gridColumns.value;
  else if (event.key === "ArrowUp") next -= store.viewMode === "list" ? 1 : gridColumns.value;
  else if (event.key === "Home") next = 0;
  else if (event.key === "End") next = store.assets.length - 1;
  else return;
  event.preventDefault();
  const target = store.assets[Math.max(0, Math.min(store.assets.length - 1, next))];
  if (!target) return;
  focusedId.value = target.id;
  if (event.key.startsWith("Arrow")) {
    if (event.ctrlKey || event.metaKey || event.shiftKey) void store.selectAsset(target.id, event.ctrlKey || event.metaKey, event.shiftKey);
    else void store.focusAsset(target.id);
  }
  void nextTick(() => scrollArea.value?.querySelector<HTMLElement>(`[data-asset-id="${target.id}"]`)?.focus());
}
function globalKey(event: KeyboardEvent) {
  const editable = (event.target as HTMLElement | null)?.matches?.("input,textarea,select,[contenteditable='true']") ?? false;
  if (event.key === "/" && !editable) { event.preventDefault(); searchInput.value?.focus(); }
  if (event.key === "Escape") { importMenu.value = false; sortMenuOpen.value = false; viewOptionsOpen.value = false; menu.value = null; if (!store.selectedIds.length) inspectorOpen.value = true; }
  if ((event.ctrlKey || event.metaKey) && event.key.toLocaleLowerCase() === "a" && !editable && scrollArea.value?.contains(document.activeElement)) { event.preventDefault(); store.selectAll(); }
}
function updateSize() {
  if (!scrollArea.value) return;
  viewportWidth.value = scrollArea.value.clientWidth;
}

function syncThumbnailObservers() {
  const element = scrollArea.value;
  if (!element) return;
  const cards = element.querySelectorAll<HTMLElement>("[data-asset-id]");
  const live = new Set<HTMLElement>(cards);
  for (const card of observedThumbCards) {
    if (!live.has(card)) {
      thumbnailObserver.value?.unobserve(card);
      observedThumbCards.delete(card);
    }
  }
  for (const card of cards) {
    if (!observedThumbCards.has(card)) {
      thumbnailObserver.value?.observe(card);
      observedThumbCards.add(card);
    }
  }
}

function onThumbnailIntersect(entries: IntersectionObserverEntry[]) {
  const visible = entries
    .filter((entry) => entry.isIntersecting)
    .map((entry) => (entry.target as HTMLElement).dataset.assetId)
    .filter((id): id is string => Boolean(id));
  if (visible.length > 0) void store.ensureThumbnails(visible);
}

function onViewOptionsPointerDown(event: PointerEvent) {
  if (!viewOptionsOpen.value) return;
  if (viewOptionsWrap.value?.contains(event.target as Node)) return;
  viewOptionsOpen.value = false;
}
function changeSort(value: string) {
  const [field, direction] = value.split(":") as [AssetSort["field"], AssetSort["direction"]];
  store.setSort({ field, direction });
}
/** 排序按钮点空白处收起。 */
function onSortPointerDown(event: PointerEvent) {
  if (!sortMenuOpen.value) return;
  if (sortWrap.value?.contains(event.target as Node)) return;
  sortMenuOpen.value = false;
}
function toggleSort(field: AssetSort["field"]) {
  if (ignoreSortClick) {
    ignoreSortClick = false;
    return;
  }
  store.setSort({ field, direction: store.sort.field === field && store.sort.direction === "asc" ? "desc" : "asc" });
}
function sortMark(field: AssetSort["field"]) { return store.sort.field === field; }
function currentFolderId(): string | null {
  return store.scope.kind === "folder" ? store.scope.id ?? null : null;
}
function pathsFromFiles(files: FileList | null): string[] {
  return [...(files ?? [])].map((file) => {
    const nativePath = (file as File & { path?: string }).path;
    return nativePath || file.webkitRelativePath || file.name;
  }).filter(Boolean);
}
async function requestImport(paths: string[]) {
  if (!paths.length) return;
  checkingImport.value = true;
  try {
    const preflight = await managerApi.preflightImport(paths);
    if (preflight.duplicates.length) {
      pendingImportPaths.value = paths;
      duplicatePrompt.value = preflight;
      return;
    }
  } catch { /* Preflight is advisory; the import task remains available. */ }
  finally { checkingImport.value = false; }
  await store.importFiles(paths, currentFolderId());
}
async function importNative() {
  importMenu.value = false;
  try {
    const result = await managerApi.choosePath("files");
    const paths = Array.isArray(result) ? result : result ? [result] : [];
    await requestImport(paths);
  } catch { store.notify(t.value("errorTitle"), "error"); }
}
async function importFolder() {
  importMenu.value = false;
  if (!isTauriAvailable()) { folderInput.value?.click(); return; }
  try {
    const result = await managerApi.choosePath("directory");
    const paths = Array.isArray(result) ? result : result ? [result] : [];
    await requestImport(paths);
  } catch { store.notify(t.value("errorTitle"), "error"); }
}
async function importSelected(event: Event) {
  const paths = pathsFromFiles((event.target as HTMLInputElement).files);
  (event.target as HTMLInputElement).value = "";
  await requestImport(paths);
}
async function confirmImport(skipDuplicates: boolean) {
  const paths = pendingImportPaths.value;
  pendingImportPaths.value = [];
  duplicatePrompt.value = null;
  await store.importFiles(paths, currentFolderId(), skipDuplicates);
}
function onDragEnter(event: DragEvent) {
  if (!event.dataTransfer?.types.includes("Files")) return;
  event.preventDefault();
  dragDepth.value += 1;
  dragActive.value = true;
}
function onDragOver(event: DragEvent) {
  if (!event.dataTransfer?.types.includes("Files")) return;
  event.preventDefault();
  event.dataTransfer.dropEffect = "copy";
}
function onDragLeave(event: DragEvent) {
  event.preventDefault();
  dragDepth.value = Math.max(0, dragDepth.value - 1);
  if (!dragDepth.value) dragActive.value = false;
}
function onDrop(event: DragEvent) {
  event.preventDefault();
  dragDepth.value = 0;
  dragActive.value = false;
  if (!isTauriAvailable()) void requestImport(pathsFromFiles(event.dataTransfer?.files ?? null));
}
function toggleFavorite() {
  if (store.detail) void store.updateMetadata(store.detail.id, { favorite: !store.detail.favorite });
}
function renameAsset(name: string) {
  if (store.detail) void store.updateMetadata(store.detail.id, { name });
}
function openAssetRename(asset: Asset) {
  renameTarget.value = asset;
  renameName.value = asset.name;
}
async function submitRename() {
  const target = renameTarget.value;
  const name = renameName.value.trim();
  renameTarget.value = null;
  if (!target || !name || name === target.name) return;
  await store.updateMetadata(target.id, { name });
}
function selectedGroups() {
  return [...new Set(store.selectedAssets.map((asset) => asset.trashGroup).filter(Boolean))];
}
function openAssetMenu(event: MouseEvent, asset: Asset) {
  menu.value = { x: Math.min(event.clientX, window.innerWidth - 230), y: Math.min(event.clientY, window.innerHeight - 320), kind: "asset", asset };
}
function openFolderMenu(event: MouseEvent, folder: VaultFolder) {
  menu.value = { x: Math.min(event.clientX, window.innerWidth - 230), y: Math.min(event.clientY, window.innerHeight - 240), kind: "folder", folder };
}
function openBlankMenu(event: MouseEvent) {
  const target = event.target as HTMLElement;
  if (target.closest("[data-asset-id], .mg-dir-card, button, a, input")) return;
  menu.value = { x: Math.min(event.clientX, window.innerWidth - 230), y: Math.min(event.clientY, window.innerHeight - 280), kind: "blank" };
}
function onMenuSelect(id: string) {
  const current = menu.value;
  menu.value = null;
  if (!current) return;
  if (current.kind === "asset" && current.asset) {
    const asset = current.asset;
    if (id === "open") openCard(asset);
    else if (id === "preview") previewAsset(asset);
    else if (id === "newWindow") void store.openInViewerWindow(asset);
    else if (id === "favorite") void store.updateMetadata(asset.id, { favorite: !asset.favorite });
    else if (id === "rename") openAssetRename(asset);
    else if (id === "details") { void store.selectAsset(asset.id, false, false); inspectorOpen.value = true; }
    else if (id === "move" || id === "tags" || id === "delete" || id === "exportPvlt" || id === "exportPlain") {
      emit("asset-dialog", id, [asset.id]);
    }
    return;
  }
  if (current.kind === "folder" && current.folder) {
    const folder = current.folder;
    if (id === "open") emit("navigate", { kind: "folder", id: folder.id });
    else if (id === "newSubfolder") emit("new-folder", folder.id);
    else if (id === "rename" || id === "move" || id === "delete") emit("folder-action", id, folder);
    return;
  }
  if (id === "newFolder") emit("new-folder", currentFolderId());
  else if (id === "importFiles") void importNative();
  else if (id === "importFolder") void importFolder();
  else if (id === "importPvlt") emit("import-pvlt");
  else if (id === "refresh") refresh();
  else if (id === "viewGrid") store.setViewMode("grid");
  else if (id === "viewList") store.setViewMode("list");
}
function beginMarquee(event: PointerEvent) {
  if (event.button !== 0) return;
  const target = event.target as HTMLElement;
  if (target.closest("button, a, input, [role=option], .mg-dir-card, .pv-asset-card, .mg-list-row")) return;
  const element = scrollArea.value;
  if (!element) return;
  marqueeOrigin = { x: event.clientX, y: event.clientY };
  marqueeMoved = false;
  window.addEventListener("pointermove", onMarqueeMove);
  window.addEventListener("pointerup", endMarquee, { once: true });
}
function onMarqueeMove(event: PointerEvent) {
  if (!marqueeOrigin) return;
  const dx = event.clientX - marqueeOrigin.x;
  const dy = event.clientY - marqueeOrigin.y;
  if (!marqueeMoved && Math.abs(dx) < 5 && Math.abs(dy) < 5) return;
  marqueeMoved = true;
  const element = scrollArea.value;
  if (!element) return;
  const bounds = element.getBoundingClientRect();
  const left = Math.min(marqueeOrigin.x, event.clientX);
  const top = Math.min(marqueeOrigin.y, event.clientY);
  const width = Math.abs(dx);
  const height = Math.abs(dy);
  marqueeRect.value = { left: left - bounds.left + element.scrollLeft, top: top - bounds.top + element.scrollTop, width, height };
  const within = (card: HTMLElement) => {
    const rect = card.getBoundingClientRect();
    return rect.right > left && rect.left < left + width && rect.bottom > top && rect.top < top + height;
  };
  store.selectedIds = [...element.querySelectorAll<HTMLElement>("[data-asset-id]")].filter(within).map((card) => card.dataset.assetId as string);
  selectedFolderIds.value = [...element.querySelectorAll<HTMLElement>("[data-folder-id]")].filter(within).map((card) => card.dataset.folderId as string);
}
function endMarquee() {
  marqueeOrigin = null;
  marqueeRect.value = null;
  window.removeEventListener("pointermove", onMarqueeMove);
}

watch(() => store.assets.map((asset) => asset.id).join(","), () => {
  void nextTick(syncThumbnailObservers);
  if (store.assets.length && !store.assets.some((asset) => asset.id === focusedId.value)) focusedId.value = store.assets[0].id;
  void nextTick(updateSize);
}, { immediate: true });
watch(scrollArea, (element) => {
  if (!element) return;
  thumbnailObserver.value?.disconnect();
  thumbnailObserver.value = new IntersectionObserver(onThumbnailIntersect, { root: element, rootMargin: "300px 0px" });
  observedThumbCards.clear();
  syncThumbnailObservers();
  resizeObserver?.observe(element);
  updateSize();
});
watch(() => store.viewMode, () => { selectedFolderIds.value = []; if (scrollArea.value) scrollArea.value.scrollTop = 0; void nextTick(() => { updateSize(); syncThumbnailObservers(); }); });

onMounted(() => {
  resizeObserver = new ResizeObserver(updateSize);
  if (scrollArea.value) resizeObserver.observe(scrollArea.value);
  updateSize();
  window.addEventListener("keydown", globalKey);
  document.addEventListener("pointerdown", onViewOptionsPointerDown);
  document.addEventListener("pointerdown", onSortPointerDown);
  if (isTauriAvailable()) {
    void getCurrentWebview().onDragDropEvent((event) => {
      const payload = event.payload;
      if (payload.type === "enter" || payload.type === "over") { dragActive.value = true; return; }
      if (payload.type === "leave") { dragActive.value = false; dragDepth.value = 0; return; }
      if (payload.type === "drop") { dragActive.value = false; dragDepth.value = 0; void requestImport(payload.paths); }
    }).then((unlisten) => { unlistenDragDrop = unlisten; });
  }
});
onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  thumbnailObserver.value?.disconnect();
  observedThumbCards.clear();
  unlistenDragDrop?.();
  window.removeEventListener("keydown", globalKey);
  document.removeEventListener("pointerdown", onViewOptionsPointerDown);
  document.removeEventListener("pointerdown", onSortPointerDown);
  window.removeEventListener("pointermove", onMarqueeMove);
  window.removeEventListener("pointermove", onColumnResize);
  window.removeEventListener("pointermove", onInspectorResize);
  document.body.style.cursor = "";
  document.body.style.userSelect = "";
  assetPointer.cancel();
  folderPointer.cancel();
  finishAssetDrag();
  finishFolderDrag();
});
</script>

<template>
  <main id="manager-main" class="pv-main pv-home-main" tabindex="-1" @dragenter="onDragEnter" @dragover="onDragOver" @dragleave="onDragLeave" @drop="onDrop">
    <div v-if="assetDrag.active" class="mg-drag-ghost" :style="{ transform: `translate(${dragPoint.x + 14}px, ${dragPoint.y + 12}px)` }" aria-hidden="true"><FileText :size="14" /><span class="mg-drag-ghost-label">{{ assetDrag.ids.length > 1 ? t("dragItems", { count: assetDrag.ids.length }) : dragSingleName }}</span></div>
    <div v-if="folderDrag.active" class="mg-drag-ghost" :style="{ transform: `translate(${dragPoint.x + 14}px, ${dragPoint.y + 12}px)` }" aria-hidden="true"><Folder :size="14" /><span class="mg-drag-ghost-label">{{ folderDrag.ids.length > 1 ? t("dragFolders", { count: folderDrag.ids.length }) : folderDragName }}</span></div>
    <header class="mg-toolbar">
      <div class="mg-toolbar-nav">
        <button class="mg-tool-btn" type="button" :disabled="!tabs.canBack.value" :aria-label="t('back')" :title="t('back')" @click="histBack"><ArrowLeft :size="16" /></button>
        <button class="mg-tool-btn" type="button" :disabled="!tabs.canForward.value" :aria-label="t('forwardNav')" :title="t('forwardNav')" @click="histForward"><ArrowRight :size="16" /></button>
        <button class="mg-tool-btn" type="button" :disabled="store.scope.kind === 'all'" :aria-label="t('upLevel')" :title="t('upLevel')" @click="goUp"><ArrowUp :size="16" /></button>
        <button class="mg-tool-btn" type="button" :aria-label="t('refresh')" :title="t('refresh')" @click="refresh"><RotateCw :size="15" /></button>
      </div>
      <nav class="mg-crumbs" :aria-label="t('location')">
        <template v-for="(crumb, index) in crumbs" :key="`${crumb.scope.kind}-${crumb.scope.id ?? index}`">
          <ChevronRight v-if="index" :size="13" class="mg-crumb-sep" aria-hidden="true" />
          <button class="mg-crumb" :class="{ current: index === crumbs.length - 1 }" type="button" :aria-current="index === crumbs.length - 1 ? 'page' : undefined" @click="goCrumb(crumb.scope)">{{ crumb.label }}</button>
        </template>
      </nav>
      <div class="mg-toolbar-actions">
        <div class="pv-search-box"><Search :size="15" /><label class="pv-sr-only" for="asset-search">{{ t("search") }}</label><input id="asset-search" ref="searchInput" :value="store.query" type="search" :placeholder="t('search')" autocomplete="off" @input="store.setQuery(($event.target as HTMLInputElement).value)" /><kbd>/</kbd></div>
        <div class="pv-import-wrap">
          <button class="mg-tool-btn mg-tool-primary" type="button" :aria-label="t('moreActions')" :title="t('moreActions')" :aria-expanded="importMenu" @click="importMenu = !importMenu"><Plus :size="16" /></button>
          <div v-if="importMenu" class="pv-menu" role="menu"><button type="button" role="menuitem" @click="importMenu = false; emit('new-folder', currentFolderId())"><FolderPlus :size="15" />{{ t("newFolder") }}</button><button type="button" role="menuitem" @click="importNative"><Upload :size="15" />{{ t("importFiles") }}</button><button type="button" role="menuitem" @click="importFolder"><FolderPlus :size="15" />{{ t("folders") }}</button><button type="button" role="menuitem" @click="importMenu = false; emit('import-pvlt')"><FileKey2 :size="15" />{{ t("importPvlt") }}</button></div>
        </div>
        <div ref="sortWrap" class="pv-sort-wrap">
          <button class="mg-tool-btn" type="button" :aria-label="t('sort')" :title="t('sort')" :aria-expanded="sortMenuOpen" :aria-pressed="sortMenuOpen" @click="sortMenuOpen = !sortMenuOpen"><ArrowDownUp :size="16" /></button>
          <div v-if="sortMenuOpen" class="pv-menu pv-sort-menu" role="menu" :aria-label="t('sort')">
            <button v-for="option in sortMenuOptions" :key="option.value" type="button" role="menuitemradio" :aria-checked="option.value === sortValue" :data-active="option.value === sortValue" @click="changeSort(option.value); sortMenuOpen = false"><span>{{ option.label }}</span><Check v-if="option.value === sortValue" :size="14" /></button>
          </div>
        </div>
        <div class="pv-view-options-wrap" ref="viewOptionsWrap">
          <button class="mg-tool-btn" type="button" :aria-label="t('viewOptions')" :title="t('viewOptions')" :aria-expanded="viewOptionsOpen" :aria-pressed="viewOptionsOpen" @click="viewOptionsOpen = !viewOptionsOpen"><SlidersHorizontal :size="16" /></button>
          <div v-if="viewOptionsOpen" class="pv-view-options" role="dialog" :aria-label="t('viewOptions')">
            <section class="pv-view-section">
              <h3>{{ t("layout") }}</h3>
              <div class="pv-layout-options">
                <button type="button" :class="{ active: store.viewMode === 'grid' }" :aria-pressed="store.viewMode === 'grid'" @click="store.setViewMode('grid')"><Grid2X2 :size="16" /><span>{{ t("gridView") }}</span></button>
                <button type="button" :class="{ active: store.viewMode === 'list' }" :aria-pressed="store.viewMode === 'list'" @click="store.setViewMode('list')"><List :size="16" /><span>{{ t("listView") }}</span></button>
              </div>
            </section>
            <section class="pv-view-section">
              <h3>{{ t("size") }}</h3>
              <input class="pv-size-range" type="range" min="0" :max="CARD_SIZES.length - 1" step="1" :value="cardSizeIndex" :aria-label="t('size')" :aria-valuetext="t(cardSizeLabel)" @input="setCardSize(Number(($event.target as HTMLInputElement).value))" @dblclick="resetCardSize" />
              <div class="pv-size-ticks">
                <button v-for="(size, index) in CARD_SIZES" :key="size.cell" type="button" class="pv-size-tick" :class="{ active: cardSizeIndex === index }" :aria-label="t(size.label)" :title="t(size.label)" @click="setCardSize(index)"><Image :size="12 + index * 2" /></button>
              </div>
            </section>
            <section class="pv-view-section">
              <h3>{{ t("displayLabel") }}</h3>
              <div class="pv-meta-options">
                <button v-for="item in META_FIELDS" :key="item.key" type="button" :class="{ active: gridMeta[item.key] }" :aria-pressed="gridMeta[item.key]" @click="toggleGridMeta(item.key)">{{ t(item.label) }}</button>
              </div>
            </section>
          </div>
        </div>
        <button class="mg-tool-btn" type="button" :aria-pressed="inspectorOpen" :aria-label="t('details')" :title="t('details')" @click="inspectorOpen = !inspectorOpen"><Info :size="16" /></button>
        <button class="mg-tool-btn" type="button" :aria-label="t('tasks')" :title="t('tasks')" @click="emit('tasks')"><Clock3 :size="16" /><span v-if="store.activeTasks.length" class="pv-badge pv-badge-running">{{ store.activeTasks.length }}</span></button>
      </div>
      <input ref="folderInput" class="pv-sr-only" type="file" webkitdirectory multiple tabindex="-1" @change="importSelected" />
    </header>
    <div v-if="checkingImport" class="pv-import-progress" role="status">
      <div class="pv-import-progress-head"><LoaderCircle :size="15" class="pv-spin" /><strong>{{ t("checkingFiles") }}</strong></div>
      <div class="pv-progress pv-progress-indeterminate"><span /></div>
    </div>

    <div class="pv-workspace">
      <section class="pv-asset-workspace" aria-labelledby="workspace-title">
        <h1 id="workspace-title" class="pv-sr-only">{{ scopeTitle }}</h1>
        <nav v-if="showTypeStrip" class="mg-type-strip" :aria-label="t('types')">
          <button class="mg-type-chip" :class="{ active: store.scope.kind === 'all' }" type="button" :aria-pressed="store.scope.kind === 'all'" @click="emit('navigate', { kind: 'all' })"><Boxes :size="14" /><span>{{ t('all') }}</span></button>
          <button v-for="item in typeItems" :key="item.category" class="mg-type-chip" :class="{ active: store.scope.kind === 'category' && store.scope.category === item.category }" type="button" :aria-pressed="store.scope.kind === 'category' && store.scope.category === item.category" @click="emit('navigate', { kind: 'category', category: item.category })"><component :is="item.icon" :size="14" /><span>{{ t(item.label) }}</span></button>
        </nav>

        <div v-if="store.error" class="pv-error-state" role="alert"><Info :size="22" /><div><strong>{{ t("errorTitle") }}</strong><p>{{ store.error }}</p><button class="pv-button pv-button-sm" type="button" @click="store.loadAssets()">{{ t("retry") }}</button></div></div>
        <div v-else-if="store.loading && !store.assets.length" class="pv-loading-state" role="status"><LoaderCircle :size="25" class="pv-spin" />{{ t("loading") }}</div>
        <div v-else-if="!store.assets.length && !childFolders.length" class="pv-empty-state"><span class="pv-empty-icon"><Folder v-if="!hasQuery" :size="30" /><Search v-else :size="30" /></span><h2>{{ hasQuery ? t("emptySearchTitle") : t("emptyTitle") }}</h2><p>{{ hasQuery ? t("emptySearchBody") : t("emptyBody") }}</p><button v-if="hasQuery" class="pv-button" type="button" @click="store.clearFilters()">{{ t("clearFilters") }}</button><button v-else-if="!isTrash" class="pv-button pv-button-primary" type="button" @click="importNative"><Upload :size="16" />{{ t("importFiles") }}</button></div>

        <div v-else ref="scrollArea" class="mg-scroll" :class="{ 'has-selection': store.selectedIds.length > 0, 'has-folder-selection': selectedFolderIds.length > 0 }" @scroll="updateSize" @pointerdown="beginMarquee" @contextmenu="openBlankMenu">
          <div v-if="marqueeRect" class="mg-marquee" :style="{ left: `${marqueeRect.left}px`, top: `${marqueeRect.top}px`, width: `${marqueeRect.width}px`, height: `${marqueeRect.height}px` }" />

          <template v-if="store.viewMode === 'grid'">
            <section v-if="childFolders.length" class="mg-section">
              <div class="mg-dir-grid">
                <button v-for="folder in childFolders" :key="folder.id" class="mg-dir-card" :class="{ selected: folderSelected(folder.id), 'drop-over': folderDropOver(folder.id) }" type="button" data-drop-kind="folder-card" :data-folder-id="folder.id" :data-drop-id="folder.id" @pointerdown="beginFolderDrag(folder, $event)" @click="folderCardClick(folder, $event)" @contextmenu.prevent.stop="openFolderMenu($event, folder)">
                  <span class="pv-select-mark" aria-hidden="true" @pointerdown.stop @click.stop="toggleFolderSelection(folder.id)"><Check v-if="folderSelected(folder.id)" :size="12" /></span>
                  <span class="mg-dir-icon" aria-hidden="true"><Folder :size="17" /></span>
                  <span class="mg-dir-name">{{ folder.name }}</span>
                </button>
              </div>
            </section>
            <section v-if="store.assets.length" class="mg-section">
              <div class="mg-file-grid" :style="{ '--columns': gridColumns, '--card-h': `${cardHeight}px` }">
                <article v-for="asset in store.assets" :key="asset.id" class="pv-asset-card mg-file-card" :class="{ selected: store.selectedIds.includes(asset.id) }" :data-asset-id="asset.id" role="option" :aria-selected="store.selectedIds.includes(asset.id)" :tabindex="asset.id === focusedId ? 0 : -1" @pointerdown="beginAssetDrag(asset, $event)" @click="selectCard(asset, $event)" @dblclick="openCard(asset)" @keydown="cardKey(asset, $event)" @focus="focusedId = asset.id" @contextmenu.prevent.stop="openAssetMenu($event, asset)">
                  <div class="mg-file-thumb">
                    <img v-if="store.thumbnails[asset.id] || asset.thumbnailUrl" :src="store.thumbnails[asset.id] || asset.thumbnailUrl || undefined" :alt="asset.name" loading="lazy" decoding="async" draggable="false" @error="store.handleThumbnailError(asset.id)" />
                    <component :is="assetIcon(asset)" v-else :size="30" />
                    <span v-if="assetCategory(asset) === 'video'" class="mg-file-play" aria-hidden="true"><Play :size="15" fill="currentColor" /></span>
                    <Star v-if="asset.favorite" :size="13" class="mg-file-star" fill="currentColor" :aria-label="t('favorite')" />
                    <div v-if="gridMeta.name || cardMetaById.get(asset.id)" class="mg-file-body"><strong v-if="gridMeta.name" :title="asset.name">{{ asset.name }}</strong><span v-if="cardMetaById.get(asset.id)">{{ cardMetaById.get(asset.id) }}</span></div>
                  </div>
                  <button class="pv-select-mark" type="button" tabindex="-1" aria-hidden="true" @pointerdown.stop @click.stop="toggleAssetSelection(asset)" @dblclick.stop><Check v-if="store.selectedIds.includes(asset.id)" :size="12" /></button>
                </article>
              </div>
            </section>
          </template>

          <template v-else>
            <div class="mg-list" role="listbox" :aria-label="scopeTitle" aria-multiselectable="true" :style="listColumnsStyle">
              <header class="mg-list-head">
                <button class="mg-list-col mg-col-name" type="button" @click="toggleSort('name')">{{ t("name") }}<ArrowUp v-if="sortMark('name') && store.sort.direction === 'asc'" :size="11" /><ArrowDown v-else-if="sortMark('name')" :size="11" /><span class="mg-col-resizer" role="separator" aria-orientation="vertical" :aria-label="t('resizeColumn')" @pointerdown="startColumnResize('name', $event)" @dblclick.stop="resetListColumns" /></button>
                <span class="mg-list-col mg-col-items">{{ t("items") }}<span class="mg-col-resizer" role="separator" aria-orientation="vertical" :aria-label="t('resizeColumn')" @pointerdown="startColumnResize('items', $event)" @dblclick.stop="resetListColumns" /></span>
                <button class="mg-list-col mg-col-size" type="button" @click="toggleSort('size')">{{ t("size") }}<ArrowUp v-if="sortMark('size') && store.sort.direction === 'asc'" :size="11" /><ArrowDown v-else-if="sortMark('size')" :size="11" /><span class="mg-col-resizer" role="separator" aria-orientation="vertical" :aria-label="t('resizeColumn')" @pointerdown="startColumnResize('size', $event)" @dblclick.stop="resetListColumns" /></button>
                <button class="mg-list-col mg-col-date" type="button" @click="toggleSort('importedAt')">{{ t("modified") }}<ArrowUp v-if="sortMark('importedAt') && store.sort.direction === 'asc'" :size="11" /><ArrowDown v-else-if="sortMark('importedAt')" :size="11" /><span class="mg-col-resizer" role="separator" aria-orientation="vertical" :aria-label="t('resizeColumn')" @pointerdown="startColumnResize('date', $event)" @dblclick.stop="resetListColumns" /></button>
                <span class="mg-list-col mg-col-tags">{{ t("tags") }}</span>
              </header>
              <button v-for="folder in childFolders" :key="folder.id" class="mg-list-row mg-list-folder" :class="{ selected: folderSelected(folder.id), 'drop-over': folderDropOver(folder.id) }" type="button" data-drop-kind="folder-card" :data-folder-id="folder.id" :data-drop-id="folder.id" @pointerdown="beginFolderDrag(folder, $event)" @click="folderCardClick(folder, $event)" @contextmenu.prevent.stop="openFolderMenu($event, folder)">
                <span class="pv-select-mark" aria-hidden="true" @pointerdown.stop @click.stop="toggleFolderSelection(folder.id)"><Check v-if="folderSelected(folder.id)" :size="12" /></span>
                <span class="mg-list-name"><Folder :size="15" />{{ folder.name }}</span>
                <span class="mg-list-cell">—</span>
                <span class="mg-list-cell">—</span>
                <span class="mg-list-cell">—</span>
                <span class="mg-list-cell" />
              </button>
              <div v-for="asset in store.assets" :key="asset.id" class="pv-asset-card mg-list-row" :class="{ selected: store.selectedIds.includes(asset.id) }" :data-asset-id="asset.id" role="option" :aria-selected="store.selectedIds.includes(asset.id)" :tabindex="asset.id === focusedId ? 0 : -1" @pointerdown="beginAssetDrag(asset, $event)" @click="selectCard(asset, $event)" @dblclick="openCard(asset)" @keydown="cardKey(asset, $event)" @focus="focusedId = asset.id" @contextmenu.prevent.stop="openAssetMenu($event, asset)">
                <span class="mg-list-name"><img v-if="store.thumbnails[asset.id] || asset.thumbnailUrl" class="mg-list-thumb" :src="store.thumbnails[asset.id] || asset.thumbnailUrl || undefined" alt="" loading="lazy" decoding="async" draggable="false" @error="store.handleThumbnailError(asset.id)" /><component :is="assetIcon(asset)" v-else :size="15" /><span class="mg-list-text">{{ asset.name }}</span><Star v-if="asset.favorite" :size="12" fill="currentColor" :aria-label="t('favorite')" /></span>
                <span class="mg-list-cell">—</span>
                <span class="mg-list-cell">{{ formatBytes(asset.size, locale) }}</span>
                <span class="mg-list-cell">{{ formatDate(asset.importedAt, locale, false) }}</span>
                <span class="mg-list-cell mg-list-tags"><span v-for="tag in store.tags.filter((item) => asset.tagIds.includes(item.id))" :key="tag.id" class="pv-chip">{{ tag.name }}</span></span>
              </div>
            </div>
          </template>
        </div>

        <div v-if="store.selectedIds.length" class="pv-batch-bar" role="region" :aria-label="t('selected', { count: store.selectedIds.length })"><strong>{{ t("selected", { count: store.selectedIds.length }) }} · {{ formatBytes(selectedBytes, locale) }}</strong><template v-if="isTrash"><button class="pv-button pv-button-sm" type="button" @click="emit('asset-dialog', 'restore', selectedGroups())"><RotateCcw :size="14" />{{ t("restore") }}</button><button class="pv-button pv-button-sm pv-button-danger" type="button" @click="emit('asset-dialog', 'purge', selectedGroups())"><Trash2 :size="14" />{{ t("purge") }}</button></template><template v-else><button class="pv-button pv-button-sm" type="button" @click="emit('asset-dialog', 'tags', store.selectedIds)"><Tag :size="14" />{{ t("batchTags") }}</button><button class="pv-button pv-button-sm" type="button" @click="emit('asset-dialog', 'move', store.selectedIds)"><FolderInput :size="14" />{{ t("batchMove") }}</button><button class="pv-button pv-button-sm" type="button" @click="emit('asset-dialog', 'exportPvlt', store.selectedIds)"><FileKey2 :size="14" />{{ t("exportPvlt") }}</button><button class="pv-button pv-button-sm" type="button" @click="emit('asset-dialog', 'exportPlain', store.selectedIds)"><Download :size="14" />{{ t("exportPlaintext") }}</button><button class="pv-button pv-button-sm pv-button-danger" type="button" @click="emit('asset-dialog', 'delete', store.selectedIds)"><Trash2 :size="14" />{{ t("delete") }}</button></template><button v-if="!allSelected" class="pv-button pv-button-sm" type="button" @click="store.selectAll()"><SquareCheck :size="14" />{{ t("selectAll") }}</button><button class="pv-icon-button" type="button" :aria-label="t('clearSelection')" @click="store.selectedIds = []"><X :size="16" /></button></div>
        <footer v-else class="mg-statusbar">
          <span class="mg-status-left"><i class="pv-status-dot" data-state="verified" />{{ t("localEncryption") }} · {{ t("assetsCount", { count: store.total.toLocaleString(locale) }) }}</span>
          <span class="mg-status-right">
            <button class="mg-status-btn" type="button" @click="store.selectAll()"><SquareCheck :size="12" />{{ t("selectAll") }}</button>
            <span class="mg-status-text">{{ t("showing", { start: store.total ? store.page * store.pageSize + 1 : 0, end: Math.min((store.page + 1) * store.pageSize, store.total), total: store.total.toLocaleString(locale) }) }}</span>
            <span v-if="store.currentPageCount > 1" class="mg-status-pager" :aria-label="t('pageOf', { page: store.page + 1, pages: store.currentPageCount })">
              <button class="mg-status-btn" type="button" :disabled="store.page === 0" :aria-label="t('previousPage')" @click="store.setPage(store.page - 1)"><ChevronLeft :size="13" /></button>
              <span>{{ t("pageOf", { page: store.page + 1, pages: store.currentPageCount }) }}</span>
              <button class="mg-status-btn" type="button" :disabled="store.page + 1 >= store.currentPageCount" :aria-label="t('nextPage')" @click="store.setPage(store.page + 1)"><ChevronRight :size="13" /></button>
            </span>
          </span>
        </footer>
      </section>
      <Inspector v-if="inspectorOpen" :asset="store.detail" :preview-url="store.detail ? (store.thumbnails[store.detail.id] ?? null) : null" :style="{ width: `${inspectorWidth}px` }" :folders="store.folders" :tags="store.tags" :busy="Boolean(store.busy)" @close="inspectorOpen = false" @resize-start="startInspectorResize" @resize-reset="resetInspectorWidth" @open="store.detail && emit('open-reader', store.detail)" @favorite="toggleFavorite" @rename="renameAsset" @delete="store.detail && emit('asset-dialog', 'delete', [store.detail.id])" @export-pvlt="store.detail && emit('asset-dialog', 'exportPvlt', [store.detail.id])" @export-plain="store.detail && emit('asset-dialog', 'exportPlain', [store.detail.id])" @move="store.detail && emit('asset-dialog', 'move', [store.detail.id])" @tags="store.detail && emit('asset-dialog', 'tags', [store.detail.id])" @preview-error="store.detail && store.handleThumbnailError(store.detail.id)" @tag-scope="store.setScope({ kind: 'tag', id: $event })" />
    </div>

    <ContextMenu v-if="menu" :x="menu.x" :y="menu.y" :items="menuItems" @select="onMenuSelect" @close="menu = null" />
    <div v-if="dragActive" class="pv-drop-overlay"><Upload :size="34" /><strong>{{ t("dropFiles") }}</strong><span>{{ t("dropFilesBody") }}</span></div>

    <PvModal :open="renameTarget !== null" :title="t('rename')" @close="renameTarget = null">
      <label class="mg-rename-field"><span class="pv-sr-only">{{ t("name") }}</span><input v-model="renameName" :placeholder="t('name')" @keydown.enter.prevent="submitRename" /></label>
      <template #footer><button class="pv-button" type="button" @click="renameTarget = null">{{ t("cancel") }}</button><button class="pv-button pv-button-primary" type="button" :disabled="!renameName.trim()" @click="submitRename">{{ t("save") }}</button></template>
    </PvModal>

    <PvModal :open="Boolean(duplicatePrompt)" :title="t('duplicateTitle')" :description="t('duplicateBody', { groups: duplicatePrompt?.duplicates.length ?? 0, files: duplicateFileCount })" @close="duplicatePrompt = null; pendingImportPaths = []">
      <ul class="pv-duplicate-list">
        <li v-for="group in duplicatePrompt?.duplicates ?? []" :key="group.hash"><strong>{{ group.name }}</strong><span>{{ formatBytes(group.size, locale) }} · {{ group.paths.length }} ×</span><small>{{ group.existingAssetIds.length ? t("duplicateExisting") : t("duplicateBatch") }}</small></li>
      </ul>
      <template #footer><button class="pv-button" type="button" @click="duplicatePrompt = null; pendingImportPaths = []">{{ t("cancel") }}</button><button class="pv-button" type="button" @click="confirmImport(false)">{{ t("importAll") }}</button><button class="pv-button pv-button-primary" type="button" @click="confirmImport(true)">{{ t("skipDuplicates") }}</button></template>
    </PvModal>
  </main>
</template>