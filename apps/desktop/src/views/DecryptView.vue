<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ArrowLeft, Folder, ShieldCheck, ArrowRight, FileCheck2 } from "@lucide/vue";
import PasswordField from "../components/PasswordField.vue";
import KdfConfirmDialog from "../components/KdfConfirmDialog.vue";
import { formatSize } from "../utils/format";
import { isAboveDefaultKdf } from "../utils/kdf";
import { api, isDesktop, VaultCommandError } from "../services/tauri";
import { usePassword } from "../composables/usePassword";
import { useTaskStore } from "../stores/tasks";
import type { FileInfo, KdfParams, StructureReport } from "../types/models";

const route = useRoute();
const router = useRouter();
const { t, te } = useI18n();
const tasks = useTaskStore();
const { password, clear } = usePassword();
const path = ref("");
const info = ref<FileInfo | null>(null);
/** ADR-0035：批量解密列表（唯一数据源）；单文件也走同一列表。 */
const batch = ref<Array<{ path: string; info: FileInfo; restoreName: string }>>([]);
const notice = ref("");
const report = ref<StructureReport | null>(null);
/** ADR-0035：批量模式共用一条恢复目录；逐文件恢复名取容器内 Metadata。 */
const outputDir = ref("");
const busy = ref(false);
const error = ref("");
const conflict = ref(false);
const checkingConflict = ref(false);
const pendingKdf = ref<KdfParams | null>(null);
let conflictGeneration = 0;
let unlisten: (() => void) | undefined;

const isBatch = computed(() => batch.value.length > 1);
/** 列表头部即当前选中容器；单文件模式直接操作它的恢复名。 */
const head = computed(() => batch.value[0] ?? null);
const canStart = computed(() => batch.value.length > 0 && batch.value.every((item) => item.restoreName)
  && !!outputDir.value && !conflict.value && !checkingConflict.value && !busy.value);
const targetPath = computed(() => {
  if (!head.value || !outputDir.value) return "";
  return `${outputDir.value.replace(/[\\/]+$/, "")}\\${head.value.restoreName || head.value.info.name}`;
});

/** ADR-0035：规范化路径并忽略大小写，用于批内去重。 */
function canonical(value: string): string {
  return value.replace(/\//g, "\\").replace(/\\{2,}/g, "\\").replace(/\\+$/, "").toLowerCase();
}

function syncHead() {
  path.value = head.value?.path ?? "";
  info.value = head.value?.info ?? null;
}

function message(cause: unknown): string {
  if (cause instanceof VaultCommandError) {
    if (cause.detail.code === 4_001) return t("errors.target_exists");
    if (cause.detail.code === 7_001) return t("errors.kdf_changed");
    return te(`errors.${cause.detail.category}`) ? t(`errors.${cause.detail.category}`) : t("errors.unknown");
  }
  return t("errors.unknown");
}

async function discardSession(sessionId: string) {
  try { await api.discardPreflight(sessionId); } catch { /* expiry remains the fallback */ }
}

/** 加入容器到列表：跳过重复、非 .pvault 与不可读项，并提示。 */
function addFiles(entries: Array<{ path: string; info: FileInfo }>) {
  if (!entries.length) return;
  const known = new Set(batch.value.map((item) => canonical(item.path)));
  let duplicates = 0;
  let rejected = 0;
  for (const entry of entries) {
    if (!entry.path.toLowerCase().endsWith(".pvault")) { rejected += 1; continue; }
    const key = canonical(entry.path);
    if (known.has(key)) { duplicates += 1; continue; }
    known.add(key);
    batch.value.push({ path: entry.path, info: entry.info, restoreName: entry.info.name.replace(/\.pvault$/i, "") });
  }
  syncHead();
  notice.value = duplicates ? t("errors.duplicateAdd", { count: duplicates }) : "";
  error.value = rejected ? t("errors.not_decryptable", { count: rejected }) : "";
}

function removeAt(index: number) {
  batch.value.splice(index, 1);
  syncHead();
  notice.value = "";
  error.value = "";
}

async function selectFiles(paths: string[]) {
  if (busy.value || !paths.length) return;
  const loaded: Array<{ path: string; info: FileInfo }> = [];
  let unreadable = 0;
  for (const selected of paths) {
    try {
      const selectedInfo = await api.getFileInfo(selected);
      if (selectedInfo.isFile) loaded.push({ path: selected, info: selectedInfo });
      else unreadable += 1;
    } catch {
      unreadable += 1;
    }
  }
  addFiles(loaded);
  if (unreadable) error.value = t("errors.unreadable", { count: unreadable });
}

async function selectFile(selected: string) {
  if (busy.value) return;
  batch.value = [];
  await selectFiles([selected]);
}

async function choose() {
  if (busy.value) return;
  if (!isDesktop()) return void (error.value = t("errors.desktop_only"));
  try {
    const paths = await api.selectInputFiles();
    if (paths.length) await selectFiles(paths);
  } catch {
    error.value = t("errors.io_error");
  }
}

async function inspect() {
  if (!path.value || busy.value) return void (error.value = t("decrypt.missingInput"));
  busy.value = true;
  error.value = "";
  try {
    report.value = await api.inspect(path.value);
  } catch (cause) {
    error.value = message(cause);
  } finally {
    busy.value = false;
  }
}

/** ADR-0035：弹窗展示成本最高的一档；无高于默认的容器则 null。 */
function costliest(left: KdfParams, right: KdfParams) {
  if (left.memoryKib !== right.memoryKib) return left.memoryKib > right.memoryKib ? left : right;
  return left.iterations > right.iterations ? left : right;
}

/** 一次扫描同时得到：弹窗展示用的最高成本参数，以及逐文件各自的确认参数。 */
async function scanKdf(): Promise<{ sample: KdfParams | null; perItem: Array<KdfParams | undefined> }> {
  const perItem = await Promise.all(batch.value.map(async (item) => {
    try {
      const inspected = await api.inspect(item.path);
      return isAboveDefaultKdf(inspected.kdfParams) ? inspected.kdfParams : undefined;
    } catch {
      // 单个容器结构异常交给批量任务逐项回报，不阻断整批。
      return undefined;
    }
  }));
  let sample: KdfParams | null = null;
  for (const params of perItem) {
    if (params) sample = sample ? costliest(sample, params) : params;
  }
  return { sample, perItem };
}

/** 弹窗期间暂存本次扫描的逐文件参数，确认后直接复用，避免重复 inspect。 */
const pendingPerItem = ref<Array<KdfParams | undefined>>([]);

function cancelKdf() {
  pendingKdf.value = null;
  pendingPerItem.value = [];
}

function confirmKdf() {
  const perItem = pendingPerItem.value;
  pendingKdf.value = null;
  void launch(true, perItem);
}

async function start() {
  error.value = "";
  notice.value = "";
  if (!batch.value.length) return void (error.value = t("decrypt.missingInput"));
  if (!password.value) return void (error.value = t("decrypt.emptyPassword"));
  if (!outputDir.value) return void (error.value = t("decrypt.missingOutput"));
  if (batch.value.some((item) => !item.restoreName)) return void (error.value = t("decrypt.emptyName"));
  if (checkingConflict.value) return void (error.value = t("decrypt.checkingTarget"));
  if (conflict.value) return void (error.value = t("decrypt.targetExists"));
  busy.value = true;
  error.value = "";
  try {
    // 高于默认 KDF：整批开始前弹一次确认（ADR-0035）。单文件沿用原有预检弹窗语义。
    const scan = await scanKdf();
    if (scan.sample) {
      pendingPerItem.value = scan.perItem;
      pendingKdf.value = scan.sample;
      busy.value = false;
      return;
    }
    await launch(false, scan.perItem);
  } catch (cause) {
    busy.value = false;
    error.value = message(cause);
  }
}

/**
 * 弹窗只代表「接受这批的耗时成本」；真正传给引擎的仍是逐文件自己的参数，
 * 因为引擎要求 `confirmed_kdf` 与每个容器 Header 完全一致（ADR-0035 决策 9）。
 * 仅在用户确认过弹窗后，`perItem` 才会被带入。
 */
async function launch(kdfConfirmed: boolean, perItem: Array<KdfParams | undefined>) {
  const confirmed = kdfConfirmed ? perItem : undefined;
  pendingKdf.value = null;
  pendingPerItem.value = [];
  busy.value = true;
  tasks.begin("decrypt");
  try {
    let id: string;
    if (batch.value.length === 1) {
      id = await startSingle(confirmed?.[0]);
    } else {
      const items = batch.value.map((item, index) => ({
        path: item.path,
        size: item.info.size,
        restoreFilename: item.restoreName,
        confirmedKdf: confirmed?.[index],
      }));
      id = await api.decryptBatch(items, outputDir.value, password.value);
    }
    tasks.bindTask(id);
    clear();
    await router.push({ name: "progress" });
  } catch (cause) {
    tasks.reset();
    error.value = message(cause);
  } finally {
    busy.value = false;
  }
}

/** 单容器沿用原有「预检 + 解密」两段式，避免回归单文件行为。 */
async function startSingle(confirmed?: KdfParams) {
  const item = batch.value[0];
  const result = await api.preflight(item.path, password.value, confirmed);
  try {
    return await api.decrypt(result.sessionId, outputDir.value, item.restoreName);
  } catch (cause) {
    // 解密未能启动时主动丢弃预检会话，不等 TTL 自然过期。
    await discardSession(result.sessionId);
    throw cause;
  }
}

async function chooseOutput() {
  if (!isDesktop()) return void (error.value = t("errors.desktop_only"));
  try {
    const selected = await api.selectOutputDirectory();
    if (selected) outputDir.value = selected;
  } catch {
    error.value = t("errors.io_error");
  }
}

watch([outputDir, () => head.value?.restoreName], async () => {
  const generation = ++conflictGeneration;
  conflict.value = false;
  checkingConflict.value = false;
  if (batch.value.length !== 1 || !targetPath.value) return;
  checkingConflict.value = true;
  try {
    const exists = await api.targetExists(targetPath.value);
    if (generation === conflictGeneration) conflict.value = exists;
  } catch {
    if (generation === conflictGeneration) conflict.value = true;
  } finally {
    if (generation === conflictGeneration) checkingConflict.value = false;
  }
});

watch(() => route.query.path, (value) => {
  const selected = typeof value === "string" ? value : "";
  if (selected) void selectFile(selected);
  else {
    batch.value = [];
    syncHead();
    report.value = null;
    pendingKdf.value = null;
    error.value = "";
    notice.value = "";
    clear();
  }
}, { immediate: true });

onMounted(() => {
  if (!("__TAURI_INTERNALS__" in window)) return;
  void getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type !== "drop" || busy.value) return;
    void selectFiles(event.payload.paths);
  }).then((unlistenFn) => { unlisten = unlistenFn; });
});
onUnmounted(() => {
  unlisten?.();
  clear();
});
</script>

<template>
  <main class="page">
    <header class="form-heading"><button class="back" aria-label="Back" @click="router.push({ name: 'home' })"><ArrowLeft :size="18" /></button><div><p class="eyebrow">{{ t("decrypt.eyebrow") }}</p><h1>{{ t("decrypt.title") }}</h1></div></header>
    <div class="layout">
      <form class="panel" @submit.prevent="start">
        <section class="section">
          <div class="section-title"><span>1</span><div><h2>{{ t("decrypt.select") }}</h2><p>{{ t("decrypt.dropHint") }}</p></div></div>
          <button class="dropzone" type="button" :disabled="busy" @click="choose"><FileCheck2 :size="27" /><span><strong>{{ isBatch ? t("decrypt.batchCount", { count: batch.length }) : (info?.name || t("decrypt.select")) }}</strong><small>{{ isBatch ? t("decrypt.batchHint") : (info ? formatSize(info.size) : t("decrypt.dropHint")) }}</small></span><em>{{ t("common.browse") }}</em></button>
          <!-- ADR-0035：批量列表，可逐项移除并按名称编辑恢复名 -->
          <ul v-if="isBatch" class="batch-list">
            <li v-for="(item, index) in batch" :key="item.path">
              <span class="name" :title="item.path">{{ item.info.name }}</span>
              <small>{{ formatSize(item.info.size) }}</small>
              <button type="button" :aria-label="t('encrypt.removeFile')" :disabled="busy" @click="removeAt(index)">×</button>
            </li>
          </ul>
          <p v-if="notice" class="field-note" role="status">{{ notice }}</p>
          <div v-if="!isBatch" class="inline-actions"><button type="button" :disabled="!path || busy" @click="inspect"><ShieldCheck :size="15" />{{ t("decrypt.inspect") }}</button><span v-if="report" class="ok">{{ t("decrypt.structureOk") }}</span></div>
          <p v-if="report && !isBatch" class="hint">{{ t("decrypt.structureHint") }} · {{ report.chunkCount }} chunks · {{ formatSize(report.totalPlaintextLength) }}</p>
        </section>
        <section class="section">
          <div class="section-title"><span>2</span><div><h2>{{ t("decrypt.passwordSection") }}</h2><p>{{ t("decrypt.preflightHint") }}</p></div></div>
          <PasswordField v-model="password" :label="t('common.password')" autocomplete="current-password" :disabled="busy" />
          <p v-if="isBatch" class="field-note">{{ t("decrypt.batchPasswordHint") }}</p>
        </section>
        <section class="section">
          <div class="section-title"><span>3</span><div><h2>{{ t("decrypt.outputDir") }}</h2><p>{{ t("decrypt.outputHint") }}</p></div></div>
          <label v-if="head && !isBatch" class="name-field"><span>{{ t("decrypt.restoreName") }}</span><input v-model="head.restoreName" maxlength="1024" :disabled="busy" /></label>
          <p v-else class="field-note">{{ t("decrypt.batchRestoreHint") }}</p>
          <span class="input-wrap"><Folder :size="17" /><input v-model="outputDir" :placeholder="t('decrypt.missingOutput')" :disabled="busy" /><em @click="chooseOutput">{{ t("common.browse") }}</em></span>
          <p v-if="conflict" class="error" role="alert">{{ t("decrypt.targetExists") }}</p>
          <p v-if="error" class="error" role="alert">{{ error }}</p>
        </section>
        <div class="form-actions"><span><ShieldCheck :size="16" />{{ t("encrypt.local") }}</span><button class="submit" type="submit" :disabled="!canStart">{{ busy ? t("common.loading") : t("decrypt.start") }}<ArrowRight :size="17" /></button></div>
      </form>
    </div>
    <KdfConfirmDialog v-if="pendingKdf" :params="pendingKdf" action="decrypt" @confirm="confirmKdf" @cancel="cancelKdf" />
  </main>
</template>

<style scoped>
.page { max-width: 900px; margin: 0 auto; padding: 30px 42px 42px; }
.form-heading { display: flex; gap: 14px; align-items: center; margin-bottom: 24px; }
.form-heading h1 { font-size: 30px; }
.eyebrow { margin: 0 0 10px; color: var(--gold-strong); font-size: 11px; font-weight: 700; letter-spacing: .16em; text-transform: uppercase; }
.back { width: 38px; height: 38px; border: 1px solid var(--line); border-radius: 9px; background: var(--surface); color: var(--ink); display: grid; place-items: center; cursor: pointer; }
.panel { background: var(--surface); border: 1px solid var(--line); border-radius: 16px; overflow: hidden; }
.section { padding: 24px 28px; border-bottom: 1px solid var(--line); display: grid; gap: 16px; }
.section-title { display: flex; gap: 12px; align-items: flex-start; }
.section-title > span { width: 26px; height: 26px; border-radius: 50%; background: var(--gold-soft); color: var(--gold-strong); display: grid; place-items: center; font-size: 12px; font-weight: 700; }
.section-title h2 { margin: 1px 0 0; font-size: 16px; }
.section-title p { margin: 5px 0 0; color: var(--muted); font-size: 11px; }
.dropzone { width: 100%; min-height: 84px; border: 1px dashed var(--gold); border-radius: 11px; background: var(--bg); display: flex; align-items: center; gap: 14px; padding: 16px 18px; text-align: left; cursor: pointer; color: var(--ink); }
.dropzone:disabled { opacity: .5; cursor: not-allowed; }
.dropzone > svg { color: var(--gold-strong); }
.dropzone > span { display: grid; gap: 5px; flex: 1; min-width: 0; overflow-wrap: anywhere; }
.dropzone strong { font-size: 13px; }
.dropzone small { color: var(--muted); font-size: 11px; }
.dropzone em { font-style: normal; border: 1px solid var(--line); background: var(--surface); border-radius: 7px; padding: 7px 12px; font-size: 11px; }
.inline-actions { display: flex; align-items: center; gap: 14px; }
.inline-actions button, .preflight { border: 1px solid var(--line); background: transparent; color: var(--ink); border-radius: 8px; min-height: 36px; padding: 0 12px; display: flex; align-items: center; gap: 7px; font-size: 11px; cursor: pointer; }
.inline-actions button:disabled, .preflight:disabled { opacity: .45; cursor: not-allowed; }
.ok { color: var(--gold-strong); font-size: 11px; }
.hint { margin: 0; color: var(--muted); font-size: 10px; }
.field-note { margin: 0; color: var(--muted); font-size: 10px; line-height: 1.6; }
.batch-list { list-style: none; margin: 0; padding: 8px 10px; border: 1px solid var(--line); border-radius: 9px; background: var(--bg); display: grid; gap: 6px; max-height: 200px; overflow: auto; }
.batch-list li { display: flex; align-items: center; gap: 10px; font-size: 11px; }
.batch-list .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.batch-list small { color: var(--muted); font-size: 10px; }
.batch-list button { width: 22px; height: 22px; border: 1px solid var(--line); border-radius: 6px; background: transparent; color: var(--muted); cursor: pointer; line-height: 1; }
.batch-list button:disabled { opacity: .4; cursor: not-allowed; }
.preflight-row { display: flex; gap: 8px; }
.preflight { justify-content: center; flex: 1; }
.cancel-preflight { border: 1px solid var(--line); background: transparent; color: var(--muted); border-radius: 8px; min-height: 36px; padding: 0 12px; font-size: 11px; cursor: pointer; }
.preflight-result { display: grid; gap: 6px; padding: 12px 14px; border-radius: 8px; background: var(--gold-soft); font-size: 11px; overflow-wrap: anywhere; }
.preflight-result span { color: var(--muted); }
.name-field { display: grid; gap: 8px; font-size: 11px; font-weight: 650; }
.name-field input { min-height: 40px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); color: var(--ink); padding: 0 11px; font-size: 12px; }
.name-field input:focus { outline: 0; border-color: var(--focus); box-shadow: 0 0 0 2px color-mix(in srgb, var(--focus) 20%, transparent); }
.input-wrap { min-height: 40px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); display: flex; align-items: center; gap: 8px; padding: 0 11px; }
.input-wrap > svg { color: var(--muted); }
.input-wrap input { min-width: 0; flex: 1; border: 0; outline: 0; background: transparent; color: var(--ink); font-size: 12px; }
.input-wrap em { font-style: normal; font-size: 10px; color: var(--gold-strong); cursor: pointer; }
.error { margin: 0; color: var(--danger); font-size: 11px; }
.form-actions { display: flex; align-items: center; justify-content: space-between; padding: 20px 28px; }
.form-actions > span { display: flex; align-items: center; gap: 7px; color: var(--muted); font-size: 10px; }
.submit { min-height: 42px; border: 1px solid var(--cta-border); border-radius: 9px; background: var(--cta-bg); color: var(--cta-fg); box-shadow: var(--cta-shadow); display: flex; align-items: center; gap: 14px; padding: 0 20px; font-size: 12px; font-weight: 650; cursor: pointer; }
.submit:disabled { opacity: .45; cursor: not-allowed; }
.submit svg { color: var(--cta-fg); }
</style>
