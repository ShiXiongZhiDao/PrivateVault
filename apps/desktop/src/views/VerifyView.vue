<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { useI18n } from "vue-i18n";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ArrowLeft, FileCheck2, ShieldCheck, ArrowRight } from "@lucide/vue";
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
const report = ref<StructureReport | null>(null);
const pendingKdf = ref<KdfParams | null>(null);
const busy = ref(false);
const error = ref("");
const selectionGeneration = ref(0);
let unlisten: (() => void) | undefined;

function message(cause: unknown): string {
  if (cause instanceof VaultCommandError) {
    if (cause.detail.code === 7_001) return t("errors.kdf_changed");
    return te(`errors.${cause.detail.category}`) ? t(`errors.${cause.detail.category}`) : t("errors.unknown");
  }
  return t("errors.unknown");
}

async function selectFile(selected: string) {
  if (busy.value) return;
  const generation = ++selectionGeneration.value;
  path.value = selected;
  info.value = null;
  report.value = null;
  pendingKdf.value = null;
  clear();
  error.value = "";
  try {
    const selectedInfo = await api.getFileInfo(selected);
    if (generation !== selectionGeneration.value) return;
    if (!selectedInfo.isFile) return void (error.value = t("errors.not_file"));
    if (!selected.toLowerCase().endsWith(".pvault")) return void (error.value = t("errors.not_container"));
    info.value = selectedInfo;
  } catch (cause) {
    if (generation === selectionGeneration.value) error.value = message(cause);
  }
}

async function choose() {
  if (busy.value) return;
  if (!isDesktop()) return void (error.value = t("errors.desktop_only"));
  try {
    const selected = await api.selectInputFile();
    if (selected) await selectFile(selected);
  } catch {
    error.value = t("errors.io_error");
  }
}

async function inspect() {
  if (!path.value || busy.value) return void (error.value = t("verify.missingInput"));
  const generation = selectionGeneration.value;
  const selected = path.value;
  busy.value = true;
  error.value = "";
  try {
    const inspected = await api.inspect(selected);
    if (generation === selectionGeneration.value) report.value = inspected;
  } catch (cause) {
    if (generation === selectionGeneration.value) error.value = message(cause);
  } finally {
    busy.value = false;
  }
}

async function launch(confirmedKdf: KdfParams | null) {
  if (!path.value) return void (error.value = t("verify.missingInput"));
  if (!password.value) return void (error.value = t("verify.emptyPassword"));
  const selected = path.value;
  busy.value = true;
  error.value = "";
  tasks.begin("verify");
  try {
    const id = await api.verify(selected, password.value, confirmedKdf ?? undefined);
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

async function start() {
  if (!path.value) return void (error.value = t("verify.missingInput"));
  if (!password.value) return void (error.value = t("verify.emptyPassword"));
  if (busy.value) return;
  const generation = selectionGeneration.value;
  const selected = path.value;
  busy.value = true;
  error.value = "";
  try {
    const inspected = await api.inspect(selected);
    if (generation !== selectionGeneration.value || selected !== path.value) return;
    report.value = inspected;
    if (isAboveDefaultKdf(inspected.kdfParams)) {
      pendingKdf.value = inspected.kdfParams;
      return;
    }
    await launch(null);
  } catch (cause) {
    if (generation === selectionGeneration.value) error.value = message(cause);
  } finally {
    busy.value = false;
  }
}

async function confirmKdf() {
  const confirmed = pendingKdf.value;
  pendingKdf.value = null;
  if (confirmed) await launch(confirmed);
}

watch(() => route.query.path, (value) => {
  const selected = typeof value === "string" ? value : "";
  if (selected) void selectFile(selected);
  else {
    selectionGeneration.value++;
    path.value = "";
    info.value = null;
    report.value = null;
    pendingKdf.value = null;
    clear();
    error.value = "";
  }
}, { immediate: true });

onMounted(() => {
  if (!("__TAURI_INTERNALS__" in window)) return;
  void getCurrentWebview().onDragDropEvent((event) => {
    if (event.payload.type !== "drop" || busy.value) return;
    if (event.payload.paths.length !== 1) return void (error.value = t("errors.multiple_files"));
    void selectFile(event.payload.paths[0]);
  }).then((unlistenFn) => { unlisten = unlistenFn; });
});
onUnmounted(() => { unlisten?.(); clear(); });
</script>

<template>
  <main class="page">
    <header class="form-heading"><button class="back" aria-label="Back" @click="router.push({ name: 'home' })"><ArrowLeft :size="18" /></button><div><p class="eyebrow">{{ t("verify.eyebrow") }}</p><h1>{{ t("verify.title") }}</h1></div></header>
    <div class="layout">
      <form class="panel" @submit.prevent="start">
        <section class="section">
          <div class="section-title"><span>1</span><div><h2>{{ t("verify.structure") }}</h2><p>{{ t("verify.structureDesc") }}</p></div></div>
          <button class="dropzone" type="button" :disabled="busy" @click="choose"><FileCheck2 :size="27" /><span><strong>{{ info?.name || t("decrypt.select") }}</strong><small>{{ info ? formatSize(info.size) : t("decrypt.dropHint") }}</small></span><em>{{ t("common.browse") }}</em></button>
          <button class="action" type="button" :disabled="!path || busy" @click="inspect"><ShieldCheck :size="17" />{{ busy ? t("common.loading") : t("verify.inspect") }}</button>
          <div v-if="report" class="report"><strong>{{ t("decrypt.structureOk") }}</strong><span>{{ report.chunkCount }} chunks · {{ formatSize(report.totalPlaintextLength) }}</span><small>{{ t("verify.structureOnlyHint") }}</small></div>
        </section>
        <section class="section">
          <div class="section-title"><span>2</span><div><h2>{{ t("verify.full") }}</h2><p>{{ t("verify.fullDesc") }}</p></div></div>
          <PasswordField v-model="password" :label="t('common.password')" autocomplete="current-password" :disabled="busy" />
          <p v-if="error" class="error" role="alert">{{ error }}</p>
        </section>
        <div class="form-actions"><span><ShieldCheck :size="16" />{{ t("encrypt.local") }}</span><button class="submit" type="submit" :disabled="!path || !password || busy">{{ busy ? t("common.loading") : t("verify.start") }}<ArrowRight :size="17" /></button></div>
      </form>
    </div>
    <KdfConfirmDialog v-if="pendingKdf" :params="pendingKdf" action="verify" @confirm="confirmKdf" @cancel="pendingKdf = null" />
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
.action { min-height: 38px; border: 1px solid var(--line); background: transparent; color: var(--ink); border-radius: 8px; display: flex; align-items: center; justify-content: center; gap: 8px; font-size: 11px; cursor: pointer; }
.action:disabled { opacity: .45; cursor: not-allowed; }
.report { display: grid; gap: 5px; padding: 12px 14px; border-radius: 8px; background: var(--gold-soft); font-size: 11px; }
.report span { color: var(--muted); }
.report small { color: var(--muted); }
.error { margin: 0; color: var(--danger); font-size: 11px; }
.form-actions { display: flex; align-items: center; justify-content: space-between; padding: 20px 28px; }
.form-actions > span { display: flex; align-items: center; gap: 7px; color: var(--muted); font-size: 10px; }
.submit { min-height: 42px; border: 1px solid var(--cta-border); border-radius: 9px; background: var(--cta-bg); color: var(--cta-fg); box-shadow: var(--cta-shadow); display: flex; align-items: center; gap: 14px; padding: 0 20px; font-size: 12px; font-weight: 650; cursor: pointer; }
.submit:disabled { opacity: .45; cursor: not-allowed; }
.submit svg { color: var(--cta-fg); }
</style>
