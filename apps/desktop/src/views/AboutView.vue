<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { ShieldCheck } from "@lucide/vue";
import VaultMark from "../components/VaultMark.vue";
import { computed, ref, onMounted } from "vue";
import { managerApi } from "../manager/api";
import { api } from "../services/tauri";
import { useManagerStore } from "../manager/store/manager";
import { useTaskStore } from "../stores/tasks";
import { useUpdaterStore } from "../stores/updater";

const { t } = useI18n();
const version = ref("—");
const engineVersion = ref("—");
const updater = useUpdaterStore();
const manager = useManagerStore();
const tasks = useTaskStore();

/** 有活动任务时安装会打断任务；保险箱已解锁时先锁定再安装（ADR-0040）。 */
const tasksBlocked = computed(() => tasks.active || manager.activeTasks.length > 0);
const canInstall = computed(
  () => updater.state.status === "available" && !updater.portable && !tasksBlocked.value,
);

const updateTitle = computed(() => {
  const state = updater.state;
  switch (state.status) {
    case "checking":
      return t("about.update.checking");
    case "upToDate":
      return t("about.update.upToDate");
    case "available":
      return t("about.update.available", { version: state.version });
    case "downloading":
      return t("about.update.downloading", { percent: state.percent });
    case "installing":
      return t("about.update.installing");
    case "error":
      return t("about.update.failed");
    default:
      return t("about.update.title");
  }
});

const updateHint = computed(() => {
  const state = updater.state;
  if (state.status === "available") {
    if (tasksBlocked.value) return t("about.update.tasksBlocked");
    return updater.portable ? t("about.update.portableHint") : t("about.update.confirmHint");
  }
  if (state.status === "error") return state.message;
  if (state.status === "idle") return t("about.update.hint");
  return "";
});
const downloadPercent = computed(() => (updater.state.status === "downloading" ? updater.state.percent : 0));
const updateNotes = computed(() => (updater.state.status === "available" ? updater.state.notes : undefined));
const confirmOpen = ref(false);

function requestInstall() {
  if (canInstall.value) confirmOpen.value = true;
}

async function install() {
  confirmOpen.value = false;
  if (!canInstall.value) return;
  if (!manager.status.locked) await manager.lock();
  await updater.installUpdate();
}

onMounted(() => {
  void api.appVersion().then((value) => { version.value = value; });
  void managerApi.getVideoEngineVersion().then((value) => { engineVersion.value = value; }).catch(() => { engineVersion.value = "—"; });
});
</script>

<template>
  <main class="page">
    <section class="hero"><span><VaultMark /></span><h1>Private Vault</h1><p>{{ t("about.description") }}</p></section>
    <section class="panel"><div><span>{{ t("about.version") }}</span><strong>{{ version }}</strong></div><div><span>{{ t("about.engine") }}</span><strong>{{ engineVersion }}</strong></div><div><span>{{ t("about.license") }}</span><strong>GPL-3.0-or-later</strong></div></section>

    <section class="update" aria-live="polite">
      <div class="update-head">
        <div><h2>{{ updateTitle }}</h2><p v-if="updateHint">{{ updateHint }}</p></div>
        <button v-if="updater.state.status === 'available' && updater.portable" type="button" @click="updater.openDownloadPage()">{{ t("about.update.downloadPage") }}</button>
        <button v-else-if="updater.state.status === 'available'" type="button" :disabled="!canInstall" @click="requestInstall">{{ manager.status.locked ? t("about.update.install") : t("about.update.lockAndInstall") }}</button>
        <button v-else type="button" :disabled="updater.busy" @click="updater.checkForUpdate()">{{ updater.state.status === "error" ? t("about.update.retry") : t("about.update.check") }}</button>
      </div>
      <div v-if="updater.state.status === 'downloading'" class="bar" role="progressbar" :aria-valuenow="downloadPercent" aria-valuemin="0" aria-valuemax="100"><span :style="{ width: `${downloadPercent}%` }" /></div>
      <template v-if="updateNotes">
        <p class="notes-title">{{ t("about.update.notes") }}</p>
        <pre class="notes">{{ updateNotes }}</pre>
      </template>
    </section>

    <section class="notice"><ShieldCheck :size="22" /><div><h2>{{ t("about.security") }}</h2><p>{{ t("about.securityDesc") }}</p></div></section>

    <div v-if="confirmOpen" class="modal-overlay" role="presentation" @click.self="confirmOpen = false">
      <section class="modal" role="dialog" aria-modal="true" aria-labelledby="update-confirm-title">
        <h2 id="update-confirm-title">{{ t("about.update.confirmTitle") }}</h2>
        <p>{{ t("about.update.confirmBody") }}</p>
        <div class="modal-actions">
          <button type="button" @click="confirmOpen = false">{{ t("about.update.cancel") }}</button>
          <button type="button" class="primary" @click="install">{{ t("about.update.continue") }}</button>
        </div>
      </section>
    </div>
  </main>
</template>

<style scoped>
.page { max-width: 760px; margin: 0 auto; padding: 60px 48px; }
.hero { text-align: center; }
.hero > span { width: 74px; height: 74px; margin: 0 auto 20px; border-radius: 18px; background: var(--navy); color: var(--gold); display: grid; place-items: center; }
.hero > span svg { width: 46px; height: 46px; }
h1 { margin: 0; font-size: 36px; }
.hero p { color: var(--muted); font-size: 13px; line-height: 1.8; }
.panel { margin-top: 34px; background: var(--surface); border: 1px solid var(--line); border-radius: 14px; overflow: hidden; }
.panel div { display: flex; justify-content: space-between; padding: 18px 22px; border-bottom: 1px solid var(--line); font-size: 12px; }
.panel div:last-child { border-bottom: 0; }
.panel span { color: var(--muted); }
.update { margin-top: 20px; padding: 20px 22px; border: 1px solid var(--line); border-radius: 14px; background: var(--surface); }
.update-head { display: flex; align-items: center; justify-content: space-between; gap: 20px; }
.update-head h2 { margin: 0; font-size: 14px; }
.update-head p { margin: 7px 0 0; color: var(--muted); font-size: 11px; line-height: 1.7; }
.update-head button { flex: 0 0 auto; min-height: 34px; border: 1px solid var(--cta-border); border-radius: 8px; background: var(--cta-bg); color: var(--cta-fg); box-shadow: var(--cta-shadow); padding: 0 15px; cursor: pointer; font-size: 11px; }
.update-head button:disabled { opacity: .5; cursor: not-allowed; }
.bar { height: 6px; margin-top: 16px; border-radius: 999px; background: var(--line); overflow: hidden; }
.bar span { display: block; height: 100%; border-radius: inherit; background: var(--gold); transition: width .2s ease; }
.notes-title { margin: 18px 0 8px; color: var(--muted); font-size: 11px; }
.notes { max-height: 180px; margin: 0; padding: 14px 16px; border: 1px solid var(--line); border-radius: 10px; background: var(--bg); color: var(--ink); font: 11px/1.7 ui-monospace, SFMono-Regular, Consolas, monospace; white-space: pre-wrap; overflow: auto; }
.notice { display: flex; gap: 14px; margin-top: 20px; padding: 20px 22px; border-radius: 12px; background: var(--gold-soft); }
.notice > svg { color: var(--gold-strong); flex: 0 0 auto; }
.notice h2 { margin: 0 0 7px; font-size: 14px; }
.notice p { margin: 0; color: var(--muted); font-size: 11px; line-height: 1.8; }
.modal-overlay { position: fixed; inset: 0; z-index: 50; display: grid; place-items: center; padding: 24px; background: #00000066; }
.modal { width: min(420px, 100%); padding: 24px; border: 1px solid var(--line); border-radius: 14px; background: var(--surface); box-shadow: 0 20px 60px #00000033; }
.modal h2 { margin: 0; font-size: 16px; }
.modal p { margin: 10px 0 0; color: var(--muted); font-size: 12px; line-height: 1.8; }
.modal-actions { display: flex; justify-content: flex-end; gap: 10px; margin-top: 22px; }
.modal-actions button { min-height: 36px; padding: 0 16px; border: 1px solid var(--line); border-radius: 8px; background: var(--surface); color: var(--ink); font-size: 11px; cursor: pointer; }
.modal-actions .primary { border-color: var(--cta-border); background: var(--cta-bg); color: var(--cta-fg); box-shadow: var(--cta-shadow); }
</style>
