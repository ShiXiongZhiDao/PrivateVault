<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";
import { Ban, CheckCircle2, Clock3, Download, FileKey2, LoaderCircle, Upload, X, XCircle } from "@lucide/vue";
import { managerLocale, useManagerI18n } from "../i18n";
import { formatBytes, taskPercent } from "../utils/assets";
import type { ManagerTask, ManagerTaskType } from "../types";

const props = defineProps<{ open: boolean; tasks: ManagerTask[]; busy: boolean }>();
const emit = defineEmits<{ close: []; cancel: [taskId: string] }>();
const t = useManagerI18n();
const icons = { import: Upload, importPvlt: FileKey2, exportPvlt: Download, exportPlain: Download, verify: CheckCircle2, backup: FileKey2, restore: FileKey2 } satisfies Record<ManagerTaskType, unknown>;
const stateKeys = { pending: "taskQueued", running: "taskRunning", cancelling: "taskCancelling", completed: "taskCompleted", failed: "taskFailed", cancelled: "taskCancelled" };
const statusIcon = computed(() => ({ pending: Clock3, running: LoaderCircle, cancelling: LoaderCircle, completed: CheckCircle2, failed: XCircle, cancelled: Ban }));

/** ADR-0036 决策 3：跳过/失败要能在任务面板里看到原因，不能只报一个总数。 */
function skipLabel(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}
function skipReason(reason: string): string {
  return reason === "duplicate" ? t.value("skipReasonDuplicate") : reason;
}

/** ADR-0035：任务推进时间戳；超过 3 秒无变化时卡片提示「仍在处理」。 */
const STALL_MS = 3000;
const lastTick = ref(Date.now());
let timer: number | undefined;
function restart() {
  lastTick.value = Date.now();
  if (timer !== undefined) window.clearInterval(timer);
  timer = window.setInterval(() => { lastTick.value = Date.now(); }, 1000);
}
function stalled(task: ManagerTask): boolean {
  const active = ["pending", "running", "cancelling"].includes(task.state);
  return active && Date.now() - lastTick.value >= STALL_MS;
}
watch(() => props.tasks, restart, { deep: true, immediate: true });
watch(() => props.open, (open) => { if (open) restart(); });
onUnmounted(() => { if (timer !== undefined) window.clearInterval(timer); });
</script>

<template>
  <aside v-if="open" class="pv-task-panel" :aria-label="t('tasks')" @keydown.esc="emit('close')">
    <header class="pv-task-head"><div><h2>{{ t("tasks") }}</h2><p>{{ t("noTasksBody") }}</p></div><button class="pv-icon-button" type="button" :aria-label="t('closeTasks')" @click="emit('close')"><X :size="18" /></button></header>
    <div v-if="!tasks.length" class="pv-task-empty"><Clock3 :size="30" /><h3>{{ t("noTasks") }}</h3><p>{{ t("noTasksBody") }}</p></div>
    <div v-else class="pv-task-list">
      <article v-for="task in tasks" :key="task.taskId" class="pv-task-card" :data-state="task.state">
        <div class="pv-task-title"><span class="pv-task-icon"><component :is="icons[task.type]" :size="17" /></span><div><strong>{{ task.label }}</strong><small>{{ t("filesProgress", { done: task.progress.filesDone, total: task.progress.filesTotal }) }}</small></div><span class="pv-badge" :class="`pv-badge-${task.state}`"><component :is="statusIcon[task.state]" :size="13" />{{ t(stateKeys[task.state]) }}</span></div>
        <div class="pv-progress" role="progressbar" :aria-label="task.label" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="taskPercent(task)"><span :style="{ width: `${taskPercent(task)}%` }" /></div>
        <div class="pv-task-meta"><span>{{ taskPercent(task) }}% · {{ formatBytes(task.progress.bytesDone, managerLocale) }} / {{ formatBytes(task.progress.bytesTotal, managerLocale) }}</span><button v-if="['pending', 'running'].includes(task.state)" class="pv-button pv-button-ghost pv-button-sm" type="button" :disabled="busy" @click="emit('cancel', task.taskId)"><Ban :size="13" />{{ t("cancelTask") }}</button></div>
        <p v-if="task.progress.currentFile" class="pv-task-file"><span>{{ t("currentFile") }}</span><code>{{ task.progress.currentFile }}</code></p>
        <p v-if="stalled(task)" class="pv-task-stalled" role="status">{{ t("stillWorking") }}</p>
        <p v-if="task.error" class="pv-task-error" role="alert">{{ task.error.category }} · {{ task.error.code }}</p>
        <p v-if="task.report && (task.type === 'import' || task.type === 'importPvlt')" class="pv-task-report">{{ t("importSummary", { imported: task.report.processed, skipped: task.report.skipped.length }) }}</p>
        <ul v-if="(task.type === 'import' || task.type === 'importPvlt') && task.report?.skipped.length" class="pv-task-skipped" role="list">
          <li v-for="(item, index) in task.report?.skipped ?? []" :key="`${item.path}-${index}`"><code>{{ skipLabel(item.path) }}</code><span>{{ skipReason(item.reason) }}</span></li>
        </ul>
        <p v-if="task.verification" class="pv-task-report">{{ task.verification.issues.length ? t("verificationIssues", { count: task.verification.issues.length }) : t("verificationComplete") }}</p>
      </article>
    </div>
  </aside>
</template>
