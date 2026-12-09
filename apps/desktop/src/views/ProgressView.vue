<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { CheckCircle2, XCircle, Ban, FolderOpen, ArrowLeft, RotateCcw, Copy, Check } from "@lucide/vue";
import { api } from "../services/tauri";
import { useTaskStore } from "../stores/tasks";
import { useSettingsStore } from "../stores/settings";
import { formatDuration, formatSize } from "../utils/format";

const router = useRouter();
const { t, te } = useI18n();
const tasks = useTaskStore();
const settings = useSettingsStore();
const cancelBusy = ref(false);
const diagnosticCopied = ref(false);
/** ADR-0035：超过 3 秒无进度事件时提示「仍在处理」，避免用户以为卡死。 */
const STALL_MS = 3000;
const lastTickAt = ref(Date.now());
const stalled = ref(false);
let stallTimer: number | undefined;

const percent = computed(() => {
  const status = tasks.status;
  if (!status || !status.totalBytes) return 0;
  return Math.min(100, Math.round(status.processedBytes / status.totalBytes * 100));
});
/** 终态口径只在此处定义一次，避免标题与渲染分支各判一套（ADR-0035 决策 7/13）。 */
const outcome = computed<"completed" | "failed" | "cancelled" | null>(() => {
  if (tasks.failure) return "failed";
  if (tasks.status?.state === "cancelled") return "cancelled";
  if (tasks.outputPath || tasks.status?.state === "completed") return "completed";
  return null;
});
const finished = computed(() => outcome.value !== null);
/** ADR-0035：批量任务（filesTotal > 1）单独展示「第 i/N 个」与逐文件明细。 */
const isBatch = computed(() => (tasks.status?.filesTotal ?? 1) > 1);
const batchSummary = computed(() => {
  const outcomes = tasks.status?.outcomes ?? [];
  return {
    success: outcomes.filter((item) => item.status === "success").length,
    skipped: outcomes.filter((item) => item.status === "skipped").length,
    failed: outcomes.filter((item) => item.status === "failed").length,
  };
});
const title = computed(() => {
  if (outcome.value === "failed") return t("progress.failed");
  if (outcome.value === "cancelled") return t("progress.cancelled");
  if (outcome.value === "completed") return t("progress.completed");
  if (tasks.status?.state === "cancelling") return t("progress.cancelling");
  // ADR-0035：先显示所处阶段，再显示具体动作，而不是只有一个不动的百分比。
  const status = tasks.status;
  if (!status) return t("progress.preparing");
  const files = isBatch.value ? t("progress.batchPosition", { done: status.filesDone, total: status.filesTotal }) : "";
  const stage = status.stage;
  if (stage === "encrypting") return `${t("progress.encrypting")}${files}`;
  if (stage === "decrypting") return `${t("progress.decrypting")}${files}`;
  if (stage === "verifying") return t("progress.verifying");
  if (stage === "publishing") return t("progress.publishing");
  return files || t("progress.preparing");
});

function restartStallTimer() {
  lastTickAt.value = Date.now();
  stalled.value = false;
  if (stallTimer !== undefined) window.clearInterval(stallTimer);
  stallTimer = window.setInterval(() => {
    stalled.value = !finished.value && Date.now() - lastTickAt.value >= STALL_MS;
  }, 1000);
}

watch(() => tasks.status, restartStallTimer);
watch(() => tasks.active, (active) => {
  if (!active) {
    stalled.value = false;
    if (stallTimer !== undefined) window.clearInterval(stallTimer);
    stallTimer = undefined;
  }
});

async function cancel() {
  if (!tasks.taskId) return;
  cancelBusy.value = true;
  try { await api.cancel(tasks.taskId); } finally { cancelBusy.value = false; }
}

async function copyDiagnostics() {
  if (!tasks.failure) return;
  try {
    await navigator.clipboard.writeText(`Private Vault: ${tasks.failure.errorCategory} #${tasks.failure.errorCode}`);
    diagnosticCopied.value = true;
    window.setTimeout(() => { diagnosticCopied.value = false; }, 1200);
  } catch { /* The category and code remain visible for manual copying. */ }
}

async function openFolder() {
  try { await api.openOutput(); } catch { /* UI keeps the path visible */ }
}

onMounted(() => {
  if (!tasks.active && !tasks.status && !tasks.outputPath && !tasks.failure) void router.replace({ name: "home" });
  if (tasks.outputPath && settings.settings.openFolderAfter) void openFolder();
  restartStallTimer();
});

onUnmounted(() => {
  if (stallTimer !== undefined) window.clearInterval(stallTimer);
  stallTimer = undefined;
});
</script>

<template>
  <main class="progress-page">
    <section class="card" :class="{ failed: outcome === 'failed', cancelled: outcome === 'cancelled' }">
      <span class="status-icon"><CheckCircle2 v-if="outcome === 'completed'" :size="42" /><XCircle v-else-if="outcome === 'failed'" :size="42" /><Ban v-else-if="outcome === 'cancelled'" :size="42" /><span v-else class="spinner"></span></span>
      <p class="eyebrow">{{ t(`nav.${tasks.taskType || 'encrypt'}`) }}</p>
      <h1>{{ title }}</h1>
      <template v-if="!finished">
        <div class="bar"><span :style="{ width: `${percent}%` }"></span></div>
        <strong class="percent">{{ percent }}%</strong>
        <!-- ADR-0035：批量任务显示「第 i/N 个」与当前文件名 -->
        <div v-if="isBatch" class="batch-line">
          <span>{{ t("progress.batchPosition", { done: tasks.status?.filesDone ?? 0, total: tasks.status?.filesTotal ?? 0 }) }}</span>
          <code v-if="tasks.status?.currentFile">{{ tasks.status.currentFile }}</code>
        </div>
        <div class="metrics"><span>{{ t("progress.processed") }}<b>{{ formatSize(tasks.status?.processedBytes || 0) }} / {{ formatSize(tasks.status?.totalBytes || 0) }}</b></span><span>{{ t("progress.speed") }}<b>{{ formatSize(tasks.status?.bytesPerSecond || 0) }}/s</b></span><span>{{ t("progress.eta") }}<b>{{ formatDuration(tasks.status?.etaSeconds ?? null) }}</b></span></div>
        <!-- ADR-0035：长时间无进度事件时明确告知仍在处理，避免「以为坏了」 -->
        <p v-if="stalled" class="stalled" role="status">{{ t("progress.stillWorking") }}</p>
        <button class="cancel" :disabled="cancelBusy || tasks.status?.state === 'cancelling'" @click="cancel">{{ t("progress.cancelTask") }}</button>
      </template>
      <template v-else>
        <p v-if="outcome === 'failed'" class="error">{{ te(`errors.${tasks.failure?.errorCategory}`) ? t(`errors.${tasks.failure?.errorCategory}`) : t("errors.unknown") }} <small>#{{ tasks.failure?.errorCode }}</small></p>
        <button v-if="outcome === 'failed'" class="diagnostic" type="button" @click="copyDiagnostics"><Check v-if="diagnosticCopied" :size="14" /><Copy v-else :size="14" />{{ diagnosticCopied ? t("progress.diagnosticCopied") : t("progress.copyDiagnostic") }}</button>
        <p v-if="outcome === 'cancelled'" class="muted">{{ t("errors.cancelled") }}</p>
        <!-- ADR-0035：批量结果汇总与逐文件三态，不弹模态框打断 -->
        <template v-if="isBatch">
          <p class="batch-summary">{{ t("progress.batchSummary", { success: batchSummary.success, skipped: batchSummary.skipped, failed: batchSummary.failed }) }}</p>
          <ul class="outcomes"><li v-for="(item, index) in tasks.status?.outcomes ?? []" :key="`${item.name}-${index}`" :data-status="item.status"><span class="dot"></span><span class="name">{{ item.name }}</span><span class="state">{{ t(`progress.outcome.${item.status}`) }}</span><small v-if="item.reason">{{ item.reason }}</small></li></ul>
        </template>
        <div v-if="tasks.outputPath" class="output"><span>{{ isBatch ? t("progress.outputDirectory") : t("progress.outputPath") }}</span><strong>{{ tasks.outputPath }}</strong></div>
        <p v-else-if="outcome === 'completed'" class="muted">{{ t("progress.noOutput") }}</p>
        <div class="actions"><button class="secondary" @click="router.push({ name: 'home' })"><ArrowLeft :size="16" />{{ t("common.back") }}</button><button v-if="tasks.outputPath" class="primary" @click="openFolder"><FolderOpen :size="16" />{{ t("common.openFolder") }}</button><button v-else class="primary" @click="tasks.reset(); router.push({ name: tasks.taskType || 'home' })"><RotateCcw :size="16" />{{ t("common.retry") }}</button></div>
      </template>
    </section>
  </main>
</template>

<style scoped>
.progress-page { min-height: 100vh; display: grid; place-items: center; padding: 48px; }
.card { width: min(620px, 100%); background: var(--surface); border: 1px solid var(--line); border-radius: 18px; padding: 42px; text-align: center; }
.status-icon { width: 70px; height: 70px; margin: 0 auto 22px; border-radius: 50%; background: var(--gold-soft); color: var(--gold-strong); display: grid; place-items: center; }
.failed .status-icon, .cancelled .status-icon { background: color-mix(in srgb, var(--danger) 12%, transparent); color: var(--danger); }
.eyebrow { margin: 0 0 8px; color: var(--gold-strong); font-size: 11px; font-weight: 700; letter-spacing: .16em; text-transform: uppercase; }
h1 { margin: 0; font-size: 30px; }
.bar { height: 7px; border-radius: 7px; background: var(--surface-2); overflow: hidden; margin: 30px 0 10px; }
.bar span { display: block; height: 100%; background: var(--gold); transition: width .2s ease; }
.percent { font-size: 13px; }
.metrics { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; margin: 24px 0; color: var(--muted); font-size: 10px; }
.metrics span { display: grid; gap: 6px; }
.metrics b { color: var(--ink); font-size: 12px; }
.cancel, .secondary, .primary { min-height: 40px; border-radius: 8px; padding: 0 16px; display: inline-flex; align-items: center; justify-content: center; gap: 8px; font-size: 12px; cursor: pointer; }
.cancel, .secondary { border: 1px solid var(--line); background: transparent; color: var(--ink); }
.primary { border: 1px solid var(--cta-border); background: var(--cta-bg); color: var(--cta-fg); box-shadow: var(--cta-shadow); }
.cancel:disabled { opacity: .45; cursor: not-allowed; }
.output { display: grid; gap: 8px; margin: 24px 0; padding: 14px; border-radius: 8px; background: var(--bg); text-align: left; }
.output span { color: var(--muted); font-size: 10px; }
.output strong { font-size: 12px; overflow-wrap: anywhere; }
.actions { display: flex; justify-content: center; gap: 10px; margin-top: 26px; }
.error { color: var(--danger); font-size: 13px; }
.error small { color: var(--muted); }
.diagnostic { margin-top: 12px; min-height: 34px; border: 1px solid var(--line); border-radius: 7px; background: transparent; color: var(--muted); display: inline-flex; align-items: center; gap: 7px; padding: 0 12px; font-size: 11px; cursor: pointer; }
.muted { color: var(--muted); font-size: 12px; line-height: 1.7; }
.batch-line { display: flex; align-items: center; justify-content: center; gap: 10px; margin: 0 0 6px; color: var(--muted); font-size: 11px; }
.batch-line code { max-width: 60%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--ink); font-size: 11px; }
.stalled { margin: 4px 0 14px; color: var(--gold-strong); font-size: 11px; }
.batch-summary { margin: 18px 0 0; color: var(--ink); font-size: 12px; }
.outcomes { list-style: none; margin: 12px 0 0; padding: 10px 12px; max-height: 220px; overflow: auto; border: 1px solid var(--line); border-radius: 9px; background: var(--bg); text-align: left; display: grid; gap: 8px; }
.outcomes li { display: flex; align-items: center; gap: 8px; font-size: 11px; }
.outcomes .dot { width: 7px; height: 7px; border-radius: 50%; flex: 0 0 auto; background: var(--muted); }
.outcomes li[data-status="success"] .dot { background: var(--gold); }
.outcomes li[data-status="skipped"] .dot { background: var(--muted); }
.outcomes li[data-status="failed"] .dot { background: var(--danger); }
.outcomes .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.outcomes .state { color: var(--muted); }
.outcomes small { color: var(--danger); font-size: 10px; }
.spinner { width: 28px; height: 28px; border: 3px solid var(--line); border-top-color: var(--gold); border-radius: 50%; animation: spin 1s linear infinite; }
@keyframes spin { to { transform: rotate(360deg); } }
@media (prefers-reduced-motion: reduce) { .spinner { animation-duration: 2s; } .bar span { transition: none; } }
</style>
