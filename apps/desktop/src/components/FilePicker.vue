<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { FileText, Check } from "@lucide/vue";
import { api, isDesktop } from "../services/tauri";
import { formatSize } from "../utils/format";
import type { FileInfo } from "../types/models";

const props = defineProps<{ path: string; info: FileInfo | null; disabled?: boolean }>();
const emit = defineEmits<{ select: [path: string, info: FileInfo]; selectMany: [paths: string[]] }>();
const { t } = useI18n();
const busy = ref(false);
const error = ref("");

async function choose() {
  if (!isDesktop()) return void (error.value = t("errors.desktop_only"));
  busy.value = true;
  error.value = "";
  try {
    // ADR-0035：一次多选由父组件去重与准入校验；单选路径保留原有精确回调。
    const paths = await api.selectInputFiles();
    if (!paths.length) return;
    if (paths.length > 1) {
      emit("selectMany", paths);
      return;
    }
    const info = await api.getFileInfo(paths[0]);
    if (!info.isFile) {
      error.value = t("errors.not_file");
      return;
    }
    emit("select", paths[0], info);
  } catch {
    error.value = t("errors.io_error");
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="file-picker">
    <button class="dropzone" type="button" :disabled="busy || props.disabled" @click="choose">
      <FileText :size="27" />
      <span><strong>{{ t("encrypt.drop") }}</strong><small>{{ t("encrypt.dropHint") }}</small></span>
      <em>{{ busy ? t("common.loading") : t("common.chooseFile") }}</em>
    </button>
    <div v-if="props.info" class="selected-file">
      <FileText :size="20" /><span><strong>{{ props.info.name }}</strong><small>{{ formatSize(props.info.size) }}</small></span><Check :size="18" />
    </div>
    <p v-if="error" class="error">{{ error }}</p>
  </div>
</template>

<style scoped>
.file-picker { display: grid; gap: 10px; }
.dropzone { width: 100%; min-height: 92px; border: 1px dashed var(--gold); border-radius: 11px; background: var(--bg); display: flex; align-items: center; gap: 14px; padding: 16px 18px; text-align: left; cursor: pointer; }
.dropzone > svg { color: var(--gold-strong); }
.dropzone > span { display: grid; gap: 5px; flex: 1; }
.dropzone strong { font-size: 13px; }
.dropzone small { color: var(--muted); font-size: 11px; }
.dropzone em { font-style: normal; border: 1px solid var(--line); background: var(--surface); border-radius: 7px; padding: 7px 12px; font-size: 11px; }
.selected-file { display: flex; align-items: center; gap: 12px; padding: 11px 14px; border-radius: 9px; background: var(--surface-2); font-size: 12px; }
.selected-file > span { display: grid; gap: 3px; flex: 1; min-width: 0; overflow-wrap: anywhere; }
.selected-file small { color: var(--muted); font-size: 10px; }
.selected-file > svg:last-child { color: var(--gold-strong); }
.error { margin: 0; color: var(--danger); font-size: 11px; }
</style>
