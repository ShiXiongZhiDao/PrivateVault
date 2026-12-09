<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { Check, Copy, Download, FileKey2, FolderInput, GripHorizontal, GripVertical, Info, Maximize2, Pencil, Star, Tag, Trash2, X } from "@lucide/vue";
import { managerApi } from "../api";
import { managerLocale, useManagerI18n } from "../i18n";
import { assetCategory, formatBytes, formatDate, readerKind } from "../utils/assets";
import { categoryLabelKey } from "../utils/categories";
import type { AssetDetail, Folder, Tag as VaultTag } from "../types";

const props = defineProps<{ asset: AssetDetail | null; previewUrl?: string | null; folders: Folder[]; tags: VaultTag[]; busy: boolean }>();
const emit = defineEmits<{
  close: []; open: []; favorite: []; rename: [name: string]; delete: []; "export-pvlt": []; "export-plain": [];
  move: []; tags: []; "tag-scope": [id: string]; "resize-start": [event: PointerEvent]; "resize-reset": []; "preview-error": [];
}>();
const t = useManagerI18n();
const storeLocale = computed(() => managerLocale.value);
const editing = ref(false);
const name = ref("");
const copied = ref("");
const folderName = computed(() => props.folders.find((folder) => folder.id === props.asset?.folderId)?.name ?? "—");
const category = computed(() => props.asset ? assetCategory(props.asset) : "other");
const categoryKey = computed(() => categoryLabelKey(category.value));
const textSnippet = ref("");
let textToken: string | null = null;

/**
 * 预览卡片高度可调：不同内容（竖图、文字片段、宽幅截图）需要的展示高度差别很大，
 * 固定 170px 会把内容压成一条。拖拽手柄调整，结束后写入本地偏好。
 */
const PREVIEW_HEIGHT_KEY = "pv.manager.previewHeight";
const PREVIEW_HEIGHT_DEFAULT = 170;
const PREVIEW_HEIGHT_MIN = 90;
const PREVIEW_HEIGHT_MAX = 520;
const previewHeight = ref(PREVIEW_HEIGHT_DEFAULT);
try {
  const saved = Number(localStorage.getItem(PREVIEW_HEIGHT_KEY));
  if (Number.isFinite(saved) && saved > 0) previewHeight.value = Math.min(PREVIEW_HEIGHT_MAX, Math.max(PREVIEW_HEIGHT_MIN, Math.round(saved)));
} catch { /* Preview height preference is optional. */ }
let previewResize: { startY: number; startHeight: number } | null = null;
function startPreviewResize(event: PointerEvent) {
  event.preventDefault();
  previewResize = { startY: event.clientY, startHeight: previewHeight.value };
  document.body.style.cursor = "row-resize";
  document.body.style.userSelect = "none";
  window.addEventListener("pointermove", onPreviewResize);
  window.addEventListener("pointerup", stopPreviewResize, { once: true });
}
function onPreviewResize(event: PointerEvent) {
  if (!previewResize) return;
  previewHeight.value = Math.min(PREVIEW_HEIGHT_MAX, Math.max(PREVIEW_HEIGHT_MIN, Math.round(previewResize.startHeight + event.clientY - previewResize.startY)));
}
function stopPreviewResize() {
  previewResize = null;
  document.body.style.cursor = "";
  document.body.style.userSelect = "";
  window.removeEventListener("pointermove", onPreviewResize);
  try { localStorage.setItem(PREVIEW_HEIGHT_KEY, String(previewHeight.value)); } catch { /* Preference persistence is optional. */ }
}
function resetPreviewHeight() {
  previewHeight.value = PREVIEW_HEIGHT_DEFAULT;
  try { localStorage.removeItem(PREVIEW_HEIGHT_KEY); } catch { /* Preference persistence is optional. */ }
}
onBeforeUnmount(() => {
  stopPreviewResize();
});

function closeTextTicket() {
  if (textToken) void managerApi.closeAssetReader(textToken).catch(() => undefined);
  textToken = null;
}
async function loadTextSnippet(asset: AssetDetail | null) {
  const id = asset?.id;
  closeTextTicket();
  textSnippet.value = "";
  if (!asset || readerKind(asset) !== "text") return;
  try {
    const ticket = await managerApi.openAssetReader(asset.id);
    textToken = ticket.token;
    const preview = await managerApi.readTextPreview(ticket.token);
    if (props.asset?.id === id) textSnippet.value = preview.text.slice(0, 480).trim();
  } catch { /* Text preview is optional. */ }
  finally { closeTextTicket(); }
}

watch(() => props.asset?.id, () => {
  editing.value = false;
  name.value = props.asset?.name ?? "";
  copied.value = "";
  void loadTextSnippet(props.asset);
}, { immediate: true });
onBeforeUnmount(closeTextTicket);

async function copy(value: string, key: string) {
  try { await navigator.clipboard.writeText(value); copied.value = key; window.setTimeout(() => { copied.value = ""; }, 1600); } catch { /* Clipboard permission can be denied by the WebView. */ }
}
function saveName() {
  const next = name.value.trim();
  if (next && next !== props.asset?.name) emit("rename", next);
  editing.value = false;
}
</script>

<template>
  <aside class="pv-inspector" :aria-label="t('details')">
    <span class="pv-inspector-resizer" role="separator" aria-orientation="vertical" :aria-label="t('resizePanel')" @pointerdown="emit('resize-start', $event)" @dblclick="emit('resize-reset')"><GripVertical :size="10" /></span>
    <header class="pv-inspector-head"><h2><Info :size="17" />{{ t("details") }}</h2><button class="pv-icon-button" type="button" :aria-label="t('close')" @click="emit('close')"><X :size="17" /></button></header>
    <div v-if="asset" class="pv-inspector-content">
      <div class="pv-inspector-preview" :style="{ height: `${previewHeight}px` }" @dblclick="emit('open')">
        <img v-if="previewUrl" :src="previewUrl" :alt="asset.name" draggable="false" @error="emit('preview-error')" />
        <pre v-else-if="textSnippet" class="pv-inspector-text-preview">{{ textSnippet }}</pre>
        <Info v-else :size="30" />
        <button v-if="previewUrl || textSnippet" class="pv-inspector-preview-expand" type="button" :aria-label="t('open')" :title="t('open')" @click="emit('open')" @dblclick.stop><Maximize2 :size="14" /></button>
        <span class="pv-inspector-preview-resizer" role="separator" aria-orientation="horizontal" :aria-label="t('resizePreview')" :title="t('resizePreview')" @pointerdown.stop="startPreviewResize" @dblclick.stop="resetPreviewHeight"><GripHorizontal :size="12" /></span>
      </div>
      <div class="pv-detail-name">
        <template v-if="editing"><form @submit.prevent="saveName"><input v-model="name" autocomplete="off" maxlength="1024" autofocus required /><button class="pv-button pv-button-primary pv-button-sm" type="submit" :disabled="busy"><Check :size="14" /></button></form></template>
        <template v-else><h3>{{ asset.name }}</h3><button class="pv-icon-button" type="button" :aria-label="t('editName')" @click="editing = true; name = asset.name"><Pencil :size="15" /></button></template>
      </div>
      <span class="pv-badge pv-badge-info">{{ t(categoryKey) }}</span>
      <dl class="pv-detail-list">
        <div><dt>{{ t("fileSize") }}</dt><dd>{{ formatBytes(asset.size, storeLocale) }}</dd></div>
        <div><dt>{{ t("fileType") }}</dt><dd>{{ asset.mime }}</dd></div>
        <div><dt>{{ t("importedAt") }}</dt><dd>{{ formatDate(asset.importedAt, storeLocale) }}</dd></div>
        <div><dt>{{ t("folders") }}</dt><dd>{{ folderName }}</dd></div>
        <div><dt>{{ t("integrity") }}</dt><dd><span class="pv-status-text"><i class="pv-status-dot" :data-state="asset.integrity ?? 'pending'" />{{ t(asset.integrity ?? "pending") }}</span></dd></div>
      </dl>
      <section class="pv-detail-section"><h4><Star :size="15" />{{ t("favorite") }}</h4><button class="pv-button pv-button-sm" type="button" :disabled="busy" :aria-pressed="asset.favorite" @click="emit('favorite')"><Star :size="14" :fill="asset.favorite ? 'currentColor' : 'none'" />{{ asset.favorite ? t("unfavorite") : t("favorite") }}</button></section>
      <section class="pv-detail-section"><h4><Tag :size="15" />{{ t("tags") }}</h4><div class="pv-chip-row"><button v-for="tag in tags.filter((item) => asset?.tagIds.includes(item.id))" :key="tag.id" class="pv-chip" type="button" @click="emit('tag-scope', tag.id)">{{ tag.name }}</button><button class="pv-button pv-button-sm" type="button" @click="emit('tags')">{{ t("batchTags") }}</button></div></section>
      <section class="pv-detail-section"><h4>{{ t("assetId") }}</h4><div class="pv-id-row"><code>{{ asset.id }}</code><button class="pv-icon-button" type="button" :aria-label="t('copyDiagnostic')" @click="copy(asset.id, 'id')"><Check v-if="copied === 'id'" :size="14" /><Copy v-else :size="14" /></button></div><h4>{{ t("objectId") }}</h4><div class="pv-id-row"><code>{{ asset.objectId }}</code><button class="pv-icon-button" type="button" :aria-label="t('copyDiagnostic')" @click="copy(asset.objectId, 'object')"><Check v-if="copied === 'object'" :size="14" /><Copy v-else :size="14" /></button></div></section>
      <div class="pv-detail-actions">
        <button class="pv-button pv-button-primary" type="button" @click="emit('open')"><Info :size="16" />{{ t("open") }}</button>
        <button class="pv-button" type="button" @click="emit('move')"><FolderInput :size="16" />{{ t("batchMove") }}</button>
        <button class="pv-button" type="button" @click="emit('export-pvlt')"><FileKey2 :size="16" />{{ t("exportPvlt") }}</button>
        <button class="pv-button" type="button" @click="emit('export-plain')"><Download :size="16" />{{ t("exportPlaintext") }}</button>
        <button class="pv-button pv-button-danger-soft" type="button" @click="emit('delete')"><Trash2 :size="16" />{{ t("delete") }}</button>
      </div>
    </div>
    <div v-else class="pv-inspector-empty"><Info :size="28" /><p>{{ t("selectAssetDetails") }}</p></div>
  </aside>
</template>
