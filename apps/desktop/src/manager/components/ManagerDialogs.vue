<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Check, Download, FileKey2, FolderInput, Info, LoaderCircle, Tag, Trash2, Upload } from "@lucide/vue";
import PvModal from "./PvModal.vue";
import SelectMenu from "../../components/ui/SelectMenu.vue";
import { managerApi } from "../api";
import { useManagerI18n } from "../i18n";
import { useManagerStore } from "../store/manager";
import { compareFolders, descendantIds } from "../utils/folders";
import type { Folder, ManagerDialogResult, ManagerDialogState, Tag as VaultTag } from "../types";

const props = defineProps<{ state: ManagerDialogState | null; folders: Folder[]; tags: VaultTag[]; busy: boolean; checking?: boolean }>();
const emit = defineEmits<{ close: []; confirm: [result: ManagerDialogResult] }>();
const store = useManagerStore();
const t = useManagerI18n();
const name = ref("");
const parentId = ref<string | null>(null);
const selectedTags = ref<string[]>([]);
const removeMode = ref(false);
const destDir = ref("");
const password = ref("");
const acknowledged = ref(false);
/** ADR-0036：容器批量导入的路径列表；单容器也存一项。 */
const paths = ref<string[]>([]);
const localError = ref("");

const folder = computed(() => {
  const state = props.state;
  return state?.kind === "folder" ? props.folders.find((item) => item.id === state.folderId) : undefined;
});
const tag = computed(() => {
  const state = props.state;
  return state?.kind === "tag" ? props.tags.find((item) => item.id === state.tagId) : undefined;
});
const title = computed(() => {
  const state = props.state;
  if (!state) return "";
  if (state.kind === "folder") return t.value(state.mode === "create" ? "newFolder" : state.mode === "rename" ? "renameFolder" : state.mode === "move" ? "moveFolder" : "deleteFolderTitle");
  if (state.kind === "tag") return t.value(state.mode === "create" ? "newTag" : state.mode === "rename" ? "renameTag" : "deleteTagTitle");
  if (state.kind === "importPvlt") return t.value("importPvlt");
  return t.value(({ move: "moveAssetsTitle", tags: "assignTagsTitle", delete: "moveToTrashTitle", restore: "restore", purge: "purgeTitle", exportPvlt: "exportPvlt", exportPlain: "exportPlainTitle", lock: "lockConfirmTitle" })[state.action]);
});
const description = computed(() => {
  const state = props.state;
  if (!state) return "";
  if (state.kind === "folder") return state.mode === "delete" ? t.value("deleteFolderBody") : "";
  if (state.kind === "tag") return state.mode === "delete" ? t.value("deleteTagBody") : "";
  if (state.kind === "importPvlt") return t.value("importPassword");
  return t.value(({ move: "", tags: "", delete: "moveToTrashBody", restore: "", purge: "purgeBody", exportPvlt: "exportPassword", exportPlain: "exportPlainBody", lock: "lockConfirmBody" })[state.action]);
});
const tone = computed(() => props.state?.kind === "assetBatch" && ["delete", "purge", "exportPlain"].includes(props.state.action) ? "danger" : props.state?.kind === "assetBatch" && props.state.action === "lock" ? "warning" : "info");
const invalidFolderIds = computed(() => {
  const ids = new Set<string>();
  if (!folder.value) return ids;
  ids.add(folder.value.id);
  for (const id of descendantIds(props.folders, folder.value.id)) ids.add(id);
  return ids;
});
function treeSelectOptions(exclude: Set<string>) {
  const options: Array<{ value: string | null; label: string }> = [{ value: null, label: t.value("rootFolder") }];
  const live = props.folders.filter((item) => !item.deleted && !exclude.has(item.id));
  const ids = new Set(live.map((item) => item.id));
  const visit = (parentId: string | null, depth: number) => {
    const items = live
      .filter((item) => (parentId === null ? !ids.has(item.parentId) : item.parentId === parentId))
      .sort(compareFolders);
    for (const item of items) {
      options.push({ value: item.id, label: `${"\u00a0\u00a0".repeat(depth)}${item.name}` });
      visit(item.id, depth + 1);
    }
  };
  visit(null, 0);
  return options;
}
const folderSelectOptions = computed(() => treeSelectOptions(invalidFolderIds.value));
const folderSelectOptionsRequired = computed(() => [{ value: null, label: t.value("rootFolder"), disabled: true }, ...props.folders.map((item) => ({ value: item.id, label: item.name }))]);
const folderSelectOptionsAll = computed(() => [{ value: null, label: t.value("rootFolder") }, ...props.folders.map((item) => ({ value: item.id, label: item.name }))]);
const itemCount = computed(() => props.state?.kind === "assetBatch" ? props.state.action === "restore" || props.state.action === "purge" ? props.state.groups?.length ?? props.state.ids.length : props.state.ids.length : 0);

/** 对话框打开时的默认父文件夹：importPvlt 取当前浏览目录，folder 类沿用既有语义。 */
function defaultParentId(state: ManagerDialogState | null): string | null {
  if (state?.kind === "folder") return state.parentId ?? folder.value?.parentId ?? null;
  if (state?.kind === "importPvlt") return store.scope.kind === "folder" ? store.scope.id ?? null : null;
  return null;
}

watch(() => props.state, (state) => {
  name.value = folder.value?.name ?? tag.value?.name ?? "";
  parentId.value = defaultParentId(state);
  selectedTags.value = [];
  removeMode.value = false;
  password.value = "";
  acknowledged.value = false;
  localError.value = "";
  destDir.value = "";
  paths.value = store.isMock ? ["D:\\Demo\\archive.pvlt"] : [];
}, { immediate: true });

function close() {
  password.value = "";
  emit("close");
}
async function chooseDestination() {
  try {
    const result = await managerApi.choosePath(props.state?.kind === "importPvlt" ? "pvlt" : "directory");
    if (result) {
      const values = Array.isArray(result) ? result : [result];
      if (props.state?.kind === "importPvlt") {
        // 追加而非替换：用户可以分多次挑选，重复项按路径去重。
        const known = new Set(paths.value);
        for (const value of values) if (value) known.add(value);
        paths.value = [...known];
      } else destDir.value = values[0] ?? "";
    }
  } catch { localError.value = t.value("tauriUnavailable"); }
}
function submit() {
  localError.value = "";
  const state = props.state;
  if (!state) return;
  if (state.kind === "folder") {
    if (state.mode !== "delete" && !name.value.trim()) { localError.value = t.value("folderName"); return; }
    if (state.mode === "create" || state.mode === "rename") {
      const live = props.folders.filter((item) => !item.deleted);
      const ids = new Set(live.map((item) => item.id));
      const parent = parentId.value && ids.has(parentId.value) ? parentId.value : null;
      const wanted = name.value.trim().toLocaleLowerCase();
      const clash = live.some((item) => item.id !== state.folderId && (ids.has(item.parentId) ? item.parentId : null) === parent && item.name.trim().toLocaleLowerCase() === wanted);
      if (clash) { localError.value = t.value("folderNameTaken"); return; }
    }
    emit("confirm", { kind: "folder", mode: state.mode, folderId: state.folderId, name: name.value.trim(), parentId: parentId.value });
    return;
  }
  if (state.kind === "tag") {
    if (state.mode !== "delete" && !name.value.trim()) { localError.value = t.value("tagName"); return; }
    emit("confirm", { kind: "tag", mode: state.mode, tagId: state.tagId, name: name.value.trim() });
    return;
  }
  if (state.kind === "importPvlt") {
    if (!paths.value.length || !password.value) { localError.value = t.value("noSelection"); return; }
    emit("confirm", { kind: "importPvlt", paths: paths.value, password: password.value, folderId: parentId.value });
    return;
  }
  if (!state.ids.length && state.action !== "lock") { localError.value = t.value("noSelection"); return; }
  if (state.action === "move" && !parentId.value) { localError.value = t.value("noDestination"); return; }
  if (state.action === "tags" && !selectedTags.value.length) { localError.value = t.value("tags"); return; }
  if (state.action === "exportPvlt" && (!password.value || !destDir.value.trim())) { localError.value = t.value("noDestination"); return; }
  if (state.action === "exportPlain" && (!acknowledged.value || !destDir.value.trim())) { localError.value = t.value("exportAck"); return; }
  emit("confirm", { kind: "assetBatch", action: state.action, ids: state.ids, groups: state.groups, folderId: parentId.value ?? undefined, tagIds: selectedTags.value, remove: removeMode.value, destDir: destDir.value.trim(), password: password.value, acknowledged: acknowledged.value });
}
</script>

<template>
  <PvModal :open="Boolean(state)" :title="title" :description="description" :tone="tone" @close="close">
    <form v-if="state" class="pv-dialog-form" @submit.prevent="submit">
      <template v-if="state.kind === 'folder'">
        <label v-if="state.mode !== 'delete'" class="pv-field"><span>{{ t("folderName") }}</span><input v-model="name" autocomplete="off" maxlength="1024" required autofocus /></label>
        <label v-if="state.mode === 'create' || state.mode === 'move'" class="pv-field"><span>{{ t("parentFolder") }}</span><SelectMenu :model-value="parentId" :options="folderSelectOptions" :aria-label="t('parentFolder')" @update:model-value="parentId = $event as string | null" /></label>
        <p v-if="state.mode === 'delete'" class="pv-dialog-summary"><strong>{{ folder?.name }}</strong> · {{ t("deleteFolderBody") }}</p>
      </template>
      <template v-else-if="state.kind === 'tag'">
        <label v-if="state.mode !== 'delete'" class="pv-field"><span>{{ t("tagName") }}</span><input v-model="name" autocomplete="off" maxlength="1024" required autofocus /></label>
        <p v-if="state.mode === 'delete'" class="pv-dialog-summary"><strong>{{ tag?.name }}</strong> · {{ t("deleteTagBody") }}</p>
      </template>
      <template v-else-if="state.kind === 'importPvlt'">
        <label class="pv-field"><span>{{ t("vaultPath") }}</span><span class="pv-input-group"><input :value="paths.join('; ')" readonly :placeholder="t('importPvltPaths')" /><button class="pv-button" type="button" :disabled="checking" @click="chooseDestination"><FolderInput :size="15" />{{ t("choose") }}</button></span></label>
        <p v-if="paths.length" class="pv-field-note">{{ t("importPvltCount", { count: paths.length }) }}</p>
        <p v-if="checking" class="pv-field-note pv-checking-row" role="status"><LoaderCircle :size="14" class="pv-spin" />{{ t("checkingFiles") }}</p>
        <label class="pv-field"><span>{{ t("importPassword") }}</span><input v-model="password" type="password" autocomplete="off" required :disabled="checking" /></label>
        <label class="pv-field"><span>{{ t("parentFolder") }}</span><SelectMenu :model-value="parentId" :options="folderSelectOptionsAll" :aria-label="t('parentFolder')" :disabled="checking" @update:model-value="parentId = $event as string | null" /></label>
      </template>
      <template v-else>
        <p class="pv-dialog-summary">{{ t("selected", { count: itemCount }) }}</p>
        <label v-if="state.action === 'move'" class="pv-field"><span>{{ t("parentFolder") }}</span><SelectMenu :model-value="parentId" :options="folderSelectOptionsRequired" :aria-label="t('parentFolder')" @update:model-value="parentId = $event as string | null" /></label>
        <fieldset v-if="state.action === 'tags'" class="pv-tag-picker"><legend>{{ t("tags") }}</legend><label v-for="item in tags" :key="item.id"><input v-model="selectedTags" type="checkbox" :value="item.id" /><Tag :size="14" />{{ item.name }}</label></fieldset>
        <label v-if="state.action === 'exportPvlt' || state.action === 'exportPlain'" class="pv-field"><span>{{ t("destination") }}</span><span class="pv-input-group"><input v-model="destDir" :placeholder="t('locationPlaceholder')" autocomplete="off" required /><button class="pv-button" type="button" @click="chooseDestination"><FolderInput :size="15" />{{ t("choose") }}</button></span></label>
        <label v-if="state.action === 'exportPvlt'" class="pv-field"><span>{{ t("exportPassword") }}</span><input v-model="password" type="password" autocomplete="new-password" required /></label>
        <label v-if="state.action === 'exportPlain'" class="pv-check-row"><input v-model="acknowledged" type="checkbox" required /><span>{{ t("exportAck") }}</span></label>
        <div v-if="state.action === 'purge' || state.action === 'exportPlain' || state.action === 'lock'" class="pv-alert" :class="state.action === 'purge' || state.action === 'exportPlain' ? 'pv-alert-danger' : 'pv-alert-warning'"><Info :size="18" /><span>{{ description }}</span></div>
      </template>
      <p v-if="localError" class="pv-field-error" role="alert">{{ localError }}</p>
      <footer class="pv-modal-actions">
        <button v-if="state.kind === 'assetBatch' && state.action === 'tags'" class="pv-button" type="button" @click="removeMode = !removeMode">{{ removeMode ? t("batchTags") : t("removeTags") }}</button>
        <button class="pv-button" type="button" @click="close">{{ t("cancel") }}</button>
        <button class="pv-button" :class="state.kind === 'assetBatch' && ['delete', 'purge'].includes(state.action) ? 'pv-button-danger' : 'pv-button-primary'" type="submit" :disabled="busy || checking">
          <LoaderCircle v-if="checking" :size="15" class="pv-spin" />
          <Check v-else-if="state.kind === 'assetBatch' && ['restore', 'lock'].includes(state.action)" :size="15" />
          <Trash2 v-else-if="state.kind === 'assetBatch' && ['delete', 'purge'].includes(state.action)" :size="15" />
          <Download v-else-if="state.kind === 'assetBatch' && state.action.startsWith('export')" :size="15" />
          <Upload v-else-if="state.kind === 'importPvlt'" :size="15" />
          <FileKey2 v-else-if="state.kind === 'assetBatch' && state.action === 'exportPvlt'" :size="15" />
          {{ checking ? t("checkingFiles") : busy ? t("loading") : state.kind === "assetBatch" && state.action === "tags" ? removeMode ? t("removeTags") : t("batchTags") : title }}
        </button>
      </footer>
    </form>
  </PvModal>
</template>
