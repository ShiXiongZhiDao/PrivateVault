<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ArrowLeft, Folder, Sparkles, ShieldCheck, ArrowRight, Copy, Check, TriangleAlert } from "@lucide/vue";
import FilePicker from "../components/FilePicker.vue";
import PasswordField from "../components/PasswordField.vue";
import VaultMark from "../components/VaultMark.vue";
import { formatSize } from "../utils/format";
import { api, isDesktop, VaultCommandError } from "../services/tauri";
import { usePassword } from "../composables/usePassword";
import { useSettingsStore } from "../stores/settings";
import { useTaskStore } from "../stores/tasks";
import type { FileInfo, FilenameMode } from "../types/models";

const route = useRoute();
const router = useRouter();
const { t, te } = useI18n();
const settings = useSettingsStore();
const tasks = useTaskStore();
const { password, confirm, generated, strength, generate, clear } = usePassword();
const inputPath = ref("");
const info = ref<FileInfo | null>(null);
/** ADR-0035：批量选择列表（唯一数据源）；单文件也走同一列表，避免两套状态分叉。 */
const batch = ref<Array<{ path: string; info: FileInfo }>>([]);
const notice = ref("");
const outputDir = ref("");
const mode = ref<FilenameMode>(settings.settings.filenameMode);
const busy = ref(false);
const error = ref("");
const copied = ref(false);
const checkingConflict = ref(false);
const conflict = ref(false);
const conflictNames = ref<string[]>([]);
const targetCheckFailed = ref(false);
const conflictGeneration = ref(0);
const lengths = [16, 20, 24, 32];
let unlisten: (() => void) | undefined;

const previewName = computed(() => info.value ? `${info.value.name}.pvault` : "");
const strengthKey = computed(() => ["weak", "weak", "medium", "strong", "strong"][strength.value]);
const canSubmit = computed(() => batch.value.length > 0 && !!outputDir.value && !!password.value
  && password.value === confirm.value && !busy.value && !checkingConflict.value
  && !conflict.value && !targetCheckFailed.value);

/** ADR-0035：规范化绝对路径并忽略大小写，用于批内去重（Windows 语义）。 */
function canonical(path: string): string {
  return path
    .replace(/\//g, "\\")
    .replace(/\\{2,}/g, "\\")
    .replace(/\\.\\/g, "\\")
    .replace(/\\+$/, "")
    .toLowerCase();
}

/** 计算某个原文件在输出目录中的目标路径；随机模式无法预判，返回空串。 */
function outputTargetOf(name: string): string {
  if (!outputDir.value || mode.value !== "original") return "";
  const base = outputDir.value.replace(/[\\/]+$/, "");
  const separator = outputDir.value.includes("\\") && !outputDir.value.includes("/") ? "\\" : "/";
  return `${base}${separator}${name}.pvault`;
}

/** 列表头部即当前选中文件。 */
function syncHead() {
  inputPath.value = batch.value[0]?.path ?? "";
  info.value = batch.value[0]?.info ?? null;
}

/** 加入若干文件，跳过重复项与不合格项并提示。 */
function addFiles(entries: Array<{ path: string; info: FileInfo }>) {
  if (!entries.length) return;
  const known = new Set(batch.value.map((item) => canonical(item.path)));
  let duplicates = 0;
  let rejected = 0;
  for (const entry of entries) {
    if (entry.path.toLowerCase().endsWith(".pvault")) { rejected += 1; continue; }
    const key = canonical(entry.path);
    if (known.has(key)) { duplicates += 1; continue; }
    known.add(key);
    batch.value.push(entry);
  }
  syncHead();
  notice.value = duplicates ? t("errors.duplicateAdd", { count: duplicates }) : "";
  error.value = rejected ? t("errors.not_encryptable", { count: rejected }) : "";
}

function removeAt(index: number) {
  batch.value.splice(index, 1);
  syncHead();
  notice.value = "";
  error.value = "";
}

/** 多选：逐个读取文件信息后加入列表（同一批内重复项会被去重提示）。 */
async function selectFiles(paths: string[]) {
  if (busy.value || !paths.length) return;
  const loaded: Array<{ path: string; info: FileInfo }> = [];
  let unreadable = 0;
  for (const path of paths) {
    try {
      const fileInfo = await api.getFileInfo(path);
      if (fileInfo.isFile) loaded.push({ path, info: fileInfo });
      else unreadable += 1;
    } catch {
      unreadable += 1;
    }
  }
  addFiles(loaded);
  if (unreadable) error.value = t("errors.unreadable", { count: unreadable });
}

/** 完整替换选择（路由传入单文件、或重新选择时使用）。 */
async function selectFile(path: string, fileInfo?: FileInfo) {
  if (busy.value) return;
  batch.value = [];
  if (fileInfo) addFiles([{ path, info: fileInfo }]);
  else await selectFiles([path]);
}

function message(cause: unknown): string {
  if (cause instanceof VaultCommandError) {
    if (cause.detail.code === 4_001) return t("errors.target_exists");
    return te(`errors.${cause.detail.category}`) ? t(`errors.${cause.detail.category}`) : t("errors.unknown");
  }
  return t("errors.unknown");
}

async function chooseOutput() {
  if (!isDesktop()) return void (error.value = t("errors.desktop_only"));
  try {
    const path = await api.selectOutputDirectory();
    if (path) {
      outputDir.value = path;
      error.value = "";
    }
  } catch {
    error.value = t("errors.io_error");
  }
}

async function copyPassword() {
  if (!generated.value) return;
  try {
    await navigator.clipboard.writeText(password.value);
    copied.value = true;
    window.setTimeout(() => { copied.value = false; }, 1200);
  } catch {
    error.value = t("errors.clipboard_error");
  }
}

async function submit() {
  error.value = "";
  notice.value = "";
  if (!batch.value.length) return void (error.value = t("encrypt.missingInput"));
  if (!outputDir.value) return void (error.value = t("encrypt.missingOutput"));
  if (!password.value) return void (error.value = t("encrypt.emptyPassword"));
  if (password.value !== confirm.value) return void (error.value = t("encrypt.mismatch"));
  if (mode.value === "original") {
    try {
      const existing: string[] = [];
      for (const item of batch.value) {
        const target = outputTargetOf(item.info.name);
        if (target && await api.targetExists(target)) existing.push(item.info.name);
      }
      if (existing.length) {
        conflict.value = true;
        conflictNames.value = existing;
        return void (error.value = t("errors.target_exists_batch", { count: existing.length }));
      }
    } catch {
      return void (error.value = t("errors.io_error"));
    }
  }
  busy.value = true;
  tasks.begin("encrypt");
  try {
    const id = batch.value.length === 1
      ? await api.encrypt(batch.value[0].path, outputDir.value, mode.value, password.value)
      : await api.encryptBatch(batch.value.map((item) => ({ inputPath: item.path, size: item.info.size })), outputDir.value, mode.value, password.value);
    tasks.bindTask(id);
    clear();
    await router.push({ name: "progress" });
  } catch (cause) {
    tasks.reset();
    error.value = message(cause);
    if (cause instanceof VaultCommandError && cause.detail.code === 4_001) conflict.value = true;
  } finally {
    busy.value = false;
  }
}

watch(() => settings.loaded, (loaded) => {
  if (loaded) mode.value = settings.settings.filenameMode;
}, { immediate: true });

/** 冲突预检：仅单文件模式做实时提示；批量在提交时统一检查，避免 N 次往返。 */
watch([outputDir, mode, inputPath], async () => {
  const generation = ++conflictGeneration.value;
  conflict.value = false;
  conflictNames.value = [];
  targetCheckFailed.value = false;
  checkingConflict.value = false;
  if (batch.value.length !== 1) return;
  const target = outputTargetOf(info.value?.name ?? "");
  if (!target) return;
  checkingConflict.value = true;
  try {
    const exists = await api.targetExists(target);
    if (generation === conflictGeneration.value) conflict.value = exists;
  } catch {
    if (generation === conflictGeneration.value) targetCheckFailed.value = true;
  } finally {
    if (generation === conflictGeneration.value) checkingConflict.value = false;
  }
});

watch(() => route.query.path, (value) => {
  const selected = typeof value === "string" ? value : "";
  if (selected) void selectFile(selected);
  else {
    batch.value = [];
    syncHead();
    error.value = "";
    notice.value = "";
  }
}, { immediate: true });

onMounted(() => {
  if (!("__TAURI_INTERNALS__" in window)) return;
  void getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type !== "drop" || busy.value) return;
    const dropped = event.payload.paths.filter((path) => !path.toLowerCase().endsWith(".pvault"));
    const containers = event.payload.paths.length - dropped.length;
    if (containers && !dropped.length) {
      return void router.push({ name: "decrypt", query: { path: event.payload.paths[0] } });
    }
    if (!dropped.length) return;
    void selectFiles(dropped);
    if (containers) error.value = t("errors.not_encryptable", { count: containers });
  }).then((unlistenFn) => { unlisten = unlistenFn; });
});
onUnmounted(() => { unlisten?.(); clear(); });
</script>

<template>
  <main class="encrypt-page">
    <header class="form-heading"><button class="back" aria-label="Back" @click="router.push({ name: 'home' })"><ArrowLeft :size="18" /></button><div><p class="eyebrow">{{ t("encrypt.eyebrow") }}</p><h1>{{ t("encrypt.title") }}</h1></div></header>
    <div class="form-layout">
      <form class="vault-form" @submit.prevent="submit">
        <section class="form-section">
          <div class="section-title"><span>1</span><div><h2>{{ t("encrypt.fileSection") }}</h2><p>{{ t("encrypt.fileHint") }}</p></div></div>
          <FilePicker :path="inputPath" :info="info" :disabled="busy" @select="selectFile" @select-many="selectFiles" />
          <!-- ADR-0035：批量列表，可逐项移除；重复添加时给出提示 -->
          <ul v-if="batch.length > 1" class="batch-list">
            <li v-for="(item, index) in batch" :key="item.path">
              <span class="name" :title="item.path">{{ item.info.name }}</span>
              <small>{{ formatSize(item.info.size) }}</small>
              <button type="button" :aria-label="t('encrypt.removeFile')" :disabled="busy" @click="removeAt(index)">×</button>
            </li>
          </ul>
          <p v-if="batch.length > 1" class="field-note">{{ t("encrypt.batchHint", { count: batch.length }) }}</p>
          <p v-if="notice" class="field-note" role="status">{{ notice }}</p>
          <div class="two-columns">
            <label class="field"><span class="field-label">{{ t("encrypt.outputDir") }}</span><span class="input-wrap"><Folder :size="17" /><input v-model="outputDir" :placeholder="t('encrypt.missingOutput')" :disabled="busy" /><em @click="chooseOutput">{{ t("common.browse") }}</em></span></label>
            <div class="field"><span class="field-label">{{ t("encrypt.filenameMode") }}</span><div class="segmented"><button type="button" :class="{ selected: mode === 'original' }" @click="mode = 'original'">{{ t("encrypt.original") }}</button><button type="button" :class="{ selected: mode === 'random' }" @click="mode = 'random'">{{ t("encrypt.random") }}</button></div></div>
          </div>
          <p v-if="checkingConflict" class="field-note">{{ t("encrypt.checkingTarget") }}</p>
          <p v-else-if="conflict" class="error" role="alert">{{ t("errors.target_exists") }}</p>
          <p v-else-if="targetCheckFailed" class="error" role="alert">{{ t("errors.io_error") }}</p>
        </section>
        <section class="form-section">
          <div class="section-title"><span>2</span><div><h2>{{ t("encrypt.passwordSection") }}</h2><p>{{ t("encrypt.passwordHint") }}</p></div></div>
          <PasswordField v-model="password" :label="t('common.password')" :disabled="busy" />
          <div class="strength"><span v-for="index in 4" :key="index" :class="{ on: index <= strength }"></span><small>{{ t(`encrypt.strength.${strengthKey}`) }}</small></div>
          <PasswordField v-model="confirm" :label="t('common.confirmPassword')" :disabled="busy" />
          <div class="generator">
            <span><Sparkles :size="16" />{{ t("encrypt.generator") }}</span>
            <div class="lengths"><button v-for="length in lengths" :key="length" type="button" :disabled="busy" @click="generate(length)">{{ t("encrypt.length", { length }) }}</button></div>
            <button type="button" :disabled="!generated || busy" @click="copyPassword"><Check v-if="copied" :size="14" /><Copy v-else :size="14" />{{ copied ? t("common.copied") : t("common.copy") }}</button>
          </div>
          <p v-if="generated" class="clipboard-warning"><TriangleAlert :size="14" />{{ t("clipboard.warning") }}</p>
          <p v-if="error" class="error" role="alert">{{ error }}</p>
        </section>
        <div class="form-actions"><span><ShieldCheck :size="16" />{{ t("encrypt.local") }}</span><button class="submit" type="submit" :disabled="!canSubmit">{{ busy ? t("common.loading") : t("encrypt.start") }}<ArrowRight :size="17" /></button></div>
      </form>
      <aside class="summary">
        <p class="eyebrow">{{ t("encrypt.preview") }}</p>
        <div class="summary-file"><VaultMark /><strong>{{ mode === "random" ? "••••••••••••••••.pvault" : previewName || "—" }}</strong></div>
        <dl><div><dt>{{ t("encrypt.estimatedSize") }}</dt><dd>{{ info ? formatSize(info.size) : "—" }}</dd></div><div><dt>{{ t("encrypt.method") }}</dt><dd>{{ t("encrypt.authenticated") }}</dd></div><div><dt>{{ t("encrypt.recovery") }}</dt><dd>{{ t("encrypt.fileAndPassword") }}</dd></div></dl>
        <div class="summary-note">ⓘ {{ t("encrypt.previewHint") }}</div>
      </aside>
    </div>
  </main>
</template>

<style scoped>
.encrypt-page { max-width: 1120px; margin: 0 auto; padding: 30px 42px 42px; }
.form-heading { display: flex; gap: 14px; align-items: center; margin-bottom: 24px; }
.form-heading h1 { font-size: 30px; }
.eyebrow { margin: 0 0 10px; color: var(--gold-strong); font-size: 11px; font-weight: 700; letter-spacing: .16em; text-transform: uppercase; }
.back { width: 38px; height: 38px; border: 1px solid var(--line); border-radius: 9px; background: var(--surface); color: var(--ink); display: grid; place-items: center; cursor: pointer; }
.form-layout { display: grid; grid-template-columns: minmax(0, 1fr) 260px; gap: 24px; align-items: start; }
.vault-form { background: var(--surface); border: 1px solid var(--line); border-radius: 16px; overflow: hidden; }
.form-section { padding: 26px 28px; border-bottom: 1px solid var(--line); }
.section-title { display: flex; gap: 12px; align-items: flex-start; margin-bottom: 20px; }
.section-title > span { width: 26px; height: 26px; border-radius: 50%; background: var(--gold-soft); color: var(--gold-strong); display: grid; place-items: center; font-size: 12px; font-weight: 700; }
.section-title h2 { margin: 1px 0 0; font-size: 16px; }
.section-title p { margin: 5px 0 0; color: var(--muted); font-size: 11px; }
.two-columns { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; margin-top: 18px; }
.field { display: grid; gap: 8px; min-width: 0; }
.field-label { font-size: 11px; font-weight: 650; }
.input-wrap { min-height: 40px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); display: flex; align-items: center; gap: 8px; padding: 0 11px; }
.input-wrap > svg { color: var(--muted); }
.input-wrap input { min-width: 0; flex: 1; border: 0; outline: 0; background: transparent; color: var(--ink); font-size: 12px; }
.input-wrap em { font-style: normal; font-size: 10px; color: var(--gold-strong); cursor: pointer; }
.segmented { display: flex; padding: 3px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); min-height: 40px; }
.segmented button { flex: 1; border: 0; border-radius: 5px; background: transparent; font-size: 10px; white-space: nowrap; cursor: pointer; color: var(--ink); }
.segmented .selected { background: var(--surface); box-shadow: 0 1px 3px #00000012; font-weight: 650; }
.strength { display: flex; gap: 5px; align-items: center; margin: -1px 0 14px; }
.strength span { height: 3px; flex: 1; border-radius: 3px; background: var(--line); }
.strength span.on { background: var(--gold); }
.strength small { color: var(--gold-strong); font-size: 10px; margin-left: 6px; }
.generator { display: flex; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap; margin-top: 16px; padding: 10px 12px; border-radius: 8px; background: var(--gold-soft); font-size: 11px; }
.generator span, .generator button { display: flex; gap: 7px; align-items: center; }
.generator button { border: 0; background: transparent; color: var(--gold-strong); font-size: 11px; font-weight: 650; cursor: pointer; }
.generator button:disabled { opacity: .4; cursor: not-allowed; }
.lengths { display: flex; gap: 3px; }
.lengths button { border: 1px solid var(--line) !important; border-radius: 5px; padding: 4px 7px; background: var(--surface); }
.clipboard-warning { display: flex; gap: 7px; align-items: flex-start; margin: 10px 0 0; color: var(--muted); font-size: 10px; line-height: 1.6; }
.clipboard-warning svg { color: var(--gold-strong); flex: 0 0 auto; margin-top: 1px; }
.error { margin: 14px 0 0; color: var(--danger); font-size: 11px; }
.field-note { margin: 10px 0 0; color: var(--muted); font-size: 10px; }
.batch-list { list-style: none; margin: 12px 0 0; padding: 8px 10px; border: 1px solid var(--line); border-radius: 9px; background: var(--bg); display: grid; gap: 6px; max-height: 200px; overflow: auto; }
.batch-list li { display: flex; align-items: center; gap: 10px; font-size: 11px; }
.batch-list .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.batch-list small { color: var(--muted); font-size: 10px; }
.batch-list button { width: 22px; height: 22px; border: 1px solid var(--line); border-radius: 6px; background: transparent; color: var(--muted); cursor: pointer; line-height: 1; }
.batch-list button:disabled { opacity: .4; cursor: not-allowed; }
.form-actions { display: flex; align-items: center; justify-content: space-between; padding: 20px 28px; }
.form-actions > span { display: flex; align-items: center; gap: 7px; color: var(--muted); font-size: 10px; }
.submit { min-height: 42px; border: 1px solid var(--cta-border); border-radius: 9px; background: var(--cta-bg); color: var(--cta-fg); box-shadow: var(--cta-shadow); display: flex; align-items: center; gap: 14px; padding: 0 20px; font-size: 12px; font-weight: 650; cursor: pointer; }
.submit:disabled { opacity: .45; cursor: not-allowed; }
.submit svg { color: var(--cta-fg); }
.summary { background: var(--surface); border: 1px solid var(--line); border-radius: 14px; padding: 22px; }
.summary-file { display: grid; place-items: center; gap: 12px; padding: 20px 8px; text-align: center; }
.summary-file svg { width: 42px; height: 42px; color: var(--gold-strong); }
.summary-file strong { font-size: 12px; overflow-wrap: anywhere; }
.summary dl { margin: 0; border-top: 1px solid var(--line); }
.summary dl div { display: flex; justify-content: space-between; gap: 10px; padding: 12px 0; border-bottom: 1px solid var(--line); font-size: 10px; }
.summary dt { color: var(--muted); }
.summary dd { margin: 0; font-weight: 650; text-align: right; }
.summary-note { display: flex; gap: 8px; margin-top: 18px; color: var(--muted); font-size: 10px; line-height: 1.6; }
@media (max-width: 940px) { .form-layout { grid-template-columns: 1fr; } .summary { display: none; } }
</style>
