<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { Check, Copy, Grid2X2, Info, KeyRound, Languages, List, LockKeyhole, Monitor, Palette, Pencil, RefreshCw, Save, ShieldCheck, Sparkles, Trash2 } from "@lucide/vue";
import { errorMessage, managerApi } from "../api";
import { api } from "../../services/tauri";
import { useManagerI18n } from "../i18n";
import { doorSkinOptions } from "../skins";
import { useManagerStore } from "../store/manager";
import { useSettingsStore } from "../../stores/settings";
import { useTaskStore } from "../../stores/tasks";
import { useUpdaterStore } from "../../stores/updater";
import SelectMenu from "../../components/ui/SelectMenu.vue";
import MaintenancePanel from "./MaintenancePanel.vue";
import type { AppearanceSettings, VaultSettings } from "../types";

const store = useManagerStore();
const settingsStore = useSettingsStore();
const t = useManagerI18n();
const router = useRouter();
const autoLockOptions = computed(() => [
  { value: 5, label: `5 ${t.value("minutes")}` },
  { value: 10, label: `10 ${t.value("minutes")}` },
  { value: 30, label: `30 ${t.value("minutes")}` },
  { value: 0, label: t.value("never") },
]);
const defaultSortOptions = computed(() => [
  { value: 0, label: t.value("nameAsc") },
  { value: 1, label: t.value("newest") },
  { value: 2, label: t.value("largest") },
  { value: 3, label: t.value("typeSort") },
]);
const themeOptions = computed(() => [
  { value: "system", label: t.value("system") },
  { value: "light", label: t.value("light") },
  { value: "dark", label: t.value("dark") },
]);
const languageOptions = computed(() => [
  { value: "system", label: t.value("system") },
  { value: "en", label: "English" },
  { value: "zh", label: "简体中文" },
]);
/** 门皮选项（ADR-0023）：与 WelcomeView 外观菜单共用 doorSkinOptions（数据同源）。 */
const skinOptions = computed(() => doorSkinOptions((key) => t.value(key)));
/** ADR-0024：主题改走单一权威（settings store.applyThemeSetting：内存 + 后端 ThemeSetting），避免 data-theme 双写跳变。 */
function setTheme(theme: AppearanceSettings["theme"]) {
  settingsStore.applyThemeSetting(theme);
}
const draft = reactive<VaultSettings>({ ...store.vaultSettings });
const dirty = computed(() => JSON.stringify(draft) !== JSON.stringify(store.vaultSettings));
watch(() => store.vaultSettings, (settings) => Object.assign(draft, settings), { deep: true });
async function save() { await store.saveSettings({ ...draft }); }

/** ADR-0040：更新卡片与关于页共用同一状态机；安装前先过应用内门禁。 */
const updater = useUpdaterStore();
const appTasks = useTaskStore();
const currentVersion = ref("—");
const tasksBlocked = computed(() => appTasks.active || store.activeTasks.length > 0);
const canInstall = computed(
  () => updater.state.status === "available" && !updater.portable && !tasksBlocked.value,
);
const updateTitle = computed(() => {
  const state = updater.state;
  switch (state.status) {
    case "checking":
      return t.value("updateChecking");
    case "upToDate":
      return t.value("updateUpToDate");
    case "available":
      return t.value("updateAvailable", { version: state.version });
    case "downloading":
      return t.value("updateDownloading", { percent: state.percent });
    case "installing":
      return t.value("updateInstalling");
    case "error":
      return t.value("updateFailed");
    default:
      return t.value("updateTitle");
  }
});
const updateHint = computed(() => {
  const state = updater.state;
  if (state.status === "available") {
    if (tasksBlocked.value) return t.value("updateTasksBlocked");
    return updater.portable ? t.value("updatePortableHint") : t.value("updateConfirmHint");
  }
  if (state.status === "error") return state.message;
  if (state.status === "idle") return t.value("updateBody");
  return "";
});
const downloadPercent = computed(() => (updater.state.status === "downloading" ? updater.state.percent : 0));
const updateNotes = computed(() => (updater.state.status === "available" ? updater.state.notes : undefined));
function toggleAutoCheck() {
  settingsStore.applyAutoCheckSetting(!settingsStore.settings.autoCheckUpdates);
}

const confirmOpen = ref(false);
function requestInstall() {
  if (canInstall.value) confirmOpen.value = true;
}
async function installUpdate() {
  confirmOpen.value = false;
  if (!canInstall.value) return;
  if (!store.status.locked) await store.lock();
  await updater.installUpdate();
}
onMounted(() => {
  void api.appVersion().then((value) => { currentVersion.value = value; });
});

/** ADR-0041：关于页在主应用；离开保险箱前先锁定，任务进行中不再跳转。 */
async function openAboutPage() {
  if (store.activeTasks.length) {
    store.notify(t.value("aboutBusyTasks"), "info");
    return;
  }
  try {
    if (!store.status.locked) await store.lock();
  } catch {
    return;
  }
  await router.push("/about");
}

const recoveryEnabled = ref(false);
const recoveryOpen = ref(false);
const recoveryPassword = ref("");
const recoveryCode = ref("");
const recoveryError = ref("");
const recoveryBusy = ref(false);
onMounted(async () => {
  try {
    recoveryEnabled.value = await managerApi.getRecoveryStatus();
  } catch {
    recoveryEnabled.value = false;
  }
});
function openRecovery() {
  recoveryOpen.value = true;
  recoveryPassword.value = "";
  recoveryCode.value = "";
  recoveryError.value = "";
}
async function beginRecovery() {
  recoveryBusy.value = true;
  recoveryError.value = "";
  try {
    recoveryCode.value = await managerApi.beginRecoverySetup(recoveryPassword.value);
    recoveryPassword.value = "";
  } catch (cause) {
    recoveryError.value = errorMessage(cause);
  } finally {
    recoveryBusy.value = false;
  }
}
async function commitRecovery() {
  recoveryBusy.value = true;
  recoveryError.value = "";
  try {
    await managerApi.commitRecoverySetup();
    recoveryEnabled.value = true;
    recoveryOpen.value = false;
    store.notify(t.value("recoveryEnabled"), "success");
  } catch (cause) {
    recoveryError.value = errorMessage(cause);
  } finally {
    recoveryBusy.value = false;
  }
}
async function cancelRecovery() {
  try {
    if (recoveryCode.value) await managerApi.cancelRecoverySetup();
  } catch {
    /* Pending code is memory-only. */
  }
  recoveryOpen.value = false;
  recoveryCode.value = "";
}
async function copyRecoveryCode() {
  try {
    await navigator.clipboard.writeText(recoveryCode.value);
    store.notify(t.value("copied"), "success");
  } catch {
    /* The code remains visible for manual copying. */
  }
}

const renameOpen = ref(false);
const renameName = ref("");
const renameError = ref("");
function openRename() {
  renameName.value = store.info?.vaultName ?? "";
  renameError.value = "";
  renameOpen.value = true;
}
async function submitRename() {
  const next = renameName.value.trim();
  if (!next) return;
  try {
    await store.renameVault(next);
    renameOpen.value = false;
  } catch (cause) {
    renameError.value = errorMessage(cause);
  }
}

const deleteOpen = ref(false);
const deletePassword = ref("");
const deleteAcknowledged = ref(false);
const deleteError = ref("");
function openDelete() {
  deletePassword.value = "";
  deleteAcknowledged.value = false;
  deleteError.value = "";
  deleteOpen.value = true;
}
async function submitDelete() {
  if (!store.status.path || !deletePassword.value || !deleteAcknowledged.value) return;
  try {
    await store.deleteVault(store.status.path, deletePassword.value);
    deleteOpen.value = false;
  } catch (cause) {
    deleteError.value = errorMessage(cause);
  }
}
</script>

<template>
  <main id="manager-main" class="pv-main pv-settings-main" tabindex="-1">
    <header class="pv-page-heading"><div><p class="pv-eyebrow">{{ store.info?.vaultName }}</p><h1>{{ t("settings") }}</h1><p>{{ t("appearanceBody") }}</p></div><button class="pv-button pv-button-icon" type="button" :aria-label="t('lockVault')" @click="store.activeTasks.length ? store.notify(t('lockConfirmBody'), 'info') : store.lock()"><LockKeyhole :size="18" /></button></header>
    <div class="pv-settings-scroll">
      <div class="pv-settings-stack">
        <section class="pv-settings-card" aria-labelledby="security-title"><h2 id="security-title"><ShieldCheck :size="19" />{{ t("security") }}</h2><p>{{ t("securityBody") }}</p><div class="pv-settings-row"><div><strong>{{ t("vaultName") }}</strong><p>{{ store.info?.vaultName }}</p></div><button class="pv-button" type="button" @click="openRename"><Pencil :size="15" />{{ t("renameVault") }}</button></div><div class="pv-settings-row"><div><strong>{{ t("autoLock") }}</strong><p>{{ t("autoLockBody") }}</p></div><label><span class="pv-sr-only">{{ t("autoLock") }}</span><SelectMenu :model-value="draft.autoLockMinutes" :options="autoLockOptions" :aria-label="t('autoLock')" @update:model-value="draft.autoLockMinutes = Number($event)" /></label></div><div v-if="draft.autoLockMinutes === 0" class="pv-alert pv-alert-warning"><Info :size="17" /><span>{{ t("neverLockWarning") }}</span></div><div class="pv-settings-row pv-cleanup-row"><div><strong>{{ t("cleanupTitle") }}</strong><p>{{ t("cleanupBody") }}</p></div><button class="pv-button" type="button" @click="store.lock()"><LockKeyhole :size="15" />{{ t("lockNow") }}</button></div><div class="pv-settings-row"><div><strong>{{ t("recoveryCode") }}</strong><p>{{ recoveryEnabled ? t("recoveryStatusOn") : t("recoveryStatusOff") }}</p></div><button class="pv-button" type="button" @click="openRecovery"><KeyRound :size="15" />{{ recoveryEnabled ? t("regenerateRecovery") : t("generateRecovery") }}</button></div><div class="pv-settings-row"><div><strong>{{ t("deleteVault") }}</strong><p>{{ t("deleteVaultFromSettings") }}</p></div><button class="pv-button pv-button-danger-soft" type="button" @click="openDelete"><Trash2 :size="15" />{{ t("deleteVault") }}</button></div></section>
        <MaintenancePanel />
        <section class="pv-settings-card" aria-labelledby="defaults-title"><h2 id="defaults-title"><Grid2X2 :size="19" />{{ t("defaults") }}</h2><div class="pv-settings-row"><div><strong>{{ t("defaultSort") }}</strong></div><label><span class="pv-sr-only">{{ t("defaultSort") }}</span><SelectMenu :model-value="draft.defaultSort" :options="defaultSortOptions" :aria-label="t('defaultSort')" @update:model-value="draft.defaultSort = Number($event)" /></label></div><div class="pv-settings-row"><div><strong>{{ t("defaultView") }}</strong></div><div class="pv-segmented" role="group" :aria-label="t('defaultView')"><button type="button" :class="{ active: draft.viewMode === 0 }" :aria-pressed="draft.viewMode === 0" @click="draft.viewMode = 0"><Grid2X2 :size="16" />{{ t("gridView") }}</button><button type="button" :class="{ active: draft.viewMode === 1 }" :aria-pressed="draft.viewMode === 1" @click="draft.viewMode = 1"><List :size="16" />{{ t("listView") }}</button></div></div></section>
        <section class="pv-settings-card" aria-labelledby="appearance-title"><h2 id="appearance-title"><Palette :size="19" />{{ t("appearance") }}</h2><p>{{ t("appearanceBody") }}</p><div class="pv-settings-row"><div><strong><Monitor :size="15" />{{ t("theme") }}</strong></div><label><span class="pv-sr-only">{{ t("theme") }}</span><SelectMenu :model-value="settingsStore.settings.theme" :options="themeOptions" :aria-label="t('theme')" @update:model-value="setTheme($event as AppearanceSettings['theme'])" /></label></div><div class="pv-settings-row"><div><strong><LockKeyhole :size="15" />{{ t("appearanceSkin") }}</strong><p>{{ t("vaultSkinBody") }}</p></div><label><span class="pv-sr-only">{{ t("appearanceSkin") }}</span><SelectMenu :model-value="store.appearance.doorSkin" :options="skinOptions" :aria-label="t('appearanceSkin')" @update:model-value="store.setAppearance({ doorSkin: $event as AppearanceSettings['doorSkin'] })" /></label></div><div class="pv-settings-row"><div><strong><Sparkles :size="15" />{{ t("appearanceUnlockEnterAnimation") }}</strong><p>{{ t("appearanceUnlockEnterAnimationBody") }}</p></div><label><span class="pv-sr-only">{{ t("appearanceUnlockEnterAnimation") }}</span><button class="pv-toggle" :class="{ on: store.appearance.unlockEnterAnimation }" type="button" role="switch" :aria-checked="store.appearance.unlockEnterAnimation" @click="store.setAppearance({ unlockEnterAnimation: !store.appearance.unlockEnterAnimation })"><span /></button></label></div><div class="pv-settings-row"><div><strong><Languages :size="15" />{{ t("language") }}</strong></div><label><span class="pv-sr-only">{{ t("language") }}</span><SelectMenu :model-value="store.appearance.language" :options="languageOptions" :aria-label="t('language')" @update:model-value="store.setAppearance({ language: $event as AppearanceSettings['language'] })" /></label></div></section>
        <section class="pv-settings-card" aria-labelledby="update-title">
          <h2 id="update-title"><RefreshCw :size="19" />{{ t("updateTitle") }}</h2>
          <p v-if="updateHint">{{ updateHint }}</p>
          <div class="pv-settings-row">
            <div><strong>{{ t("autoCheckUpdates") }}</strong><p>{{ t("autoCheckUpdatesHint") }}</p></div>
            <button class="pv-toggle" :class="{ on: settingsStore.settings.autoCheckUpdates }" type="button" role="switch" :aria-checked="settingsStore.settings.autoCheckUpdates" @click="toggleAutoCheck"><span /></button>
          </div>
          <div class="pv-settings-row">
            <div><strong>{{ currentVersion }}</strong><p>{{ updateTitle }}</p></div>
            <button v-if="updater.state.status === 'available' && updater.portable" class="pv-button" type="button" @click="updater.openDownloadPage()">{{ t("updateDownloadPage") }}</button>
            <button v-else-if="updater.state.status === 'available'" class="pv-button pv-button-primary" type="button" :disabled="!canInstall" @click="requestInstall">{{ store.status.locked ? t("updateInstall") : t("updateLockAndInstall") }}</button>
            <button v-else class="pv-button" type="button" :disabled="updater.busy" @click="updater.checkForUpdate()">{{ updater.state.status === 'error' ? t('updateRetry') : t('updateCheck') }}</button>
          </div>
          <div v-if="updater.state.status === 'downloading'" class="pv-progress" role="progressbar" :aria-valuenow="downloadPercent" aria-valuemin="0" aria-valuemax="100"><span :style="{ width: `${downloadPercent}%` }" /></div>
          <template v-if="updateNotes">
            <p>{{ t("updateNotes") }}</p>
            <pre class="pv-update-notes">{{ updateNotes }}</pre>
          </template>
        </section>
        <section class="pv-settings-card" aria-labelledby="about-page-title">
          <h2 id="about-page-title"><Info :size="19" />{{ t("aboutPage") }}</h2>
          <p>{{ t("aboutPageBody") }}</p>
          <div class="pv-settings-row">
            <div><strong>Private Vault</strong><p>{{ currentVersion }}</p></div>
            <button class="pv-button" type="button" @click="openAboutPage"><Info :size="15" />{{ t("openAboutPage") }}</button>
          </div>
        </section>
        <div class="pv-settings-save"><button class="pv-button pv-button-primary" type="button" :disabled="!dirty || Boolean(store.busy)" @click="save"><Save :size="16" />{{ store.busy === "settings" ? t("loading") : t("save") }}</button><span v-if="dirty" class="pv-status-text"><i class="pv-status-dot" data-state="pending" />{{ t("pending") }}</span></div>
      </div>
    </div>
    <div v-if="confirmOpen" class="pv-modal-overlay" role="presentation">
      <section class="pv-modal" role="dialog" aria-modal="true" aria-labelledby="update-confirm-title">
        <header class="pv-modal-head"><span class="pv-modal-icon"><RefreshCw :size="18" /></span><div class="pv-modal-heading"><h2 id="update-confirm-title">{{ t("updateConfirmTitle") }}</h2><p>{{ t("updateConfirmBody") }}</p></div></header>
        <footer class="pv-modal-actions">
          <button class="pv-button" type="button" @click="confirmOpen = false">{{ t("cancel") }}</button>
          <button class="pv-button pv-button-primary" type="button" @click="installUpdate">{{ t("updateInstall") }}</button>
        </footer>
      </section>
    </div>
    <div v-if="renameOpen" class="pv-modal-overlay" role="presentation">
      <form class="pv-modal" role="dialog" aria-modal="true" aria-labelledby="settings-rename-title" @submit.prevent="submitRename">
        <header class="pv-modal-head"><span class="pv-modal-icon"><Pencil :size="18" /></span><div class="pv-modal-heading"><h2 id="settings-rename-title">{{ t("renameVault") }}</h2><p>{{ t("renameVaultBody") }}</p></div></header>
        <div class="pv-modal-body">
          <label class="pv-field"><span>{{ t("name") }}</span><input v-model="renameName" autocomplete="off" maxlength="256" autofocus /></label>
          <p v-if="renameError" class="pv-field-error" role="alert">{{ renameError }}</p>
        </div>
        <footer class="pv-modal-actions">
          <button class="pv-button" type="button" @click="renameOpen = false">{{ t("cancel") }}</button>
          <button class="pv-button pv-button-primary" type="submit" :disabled="!renameName.trim() || store.busy === 'rename'"><Check :size="15" />{{ store.busy === "rename" ? t("loading") : t("save") }}</button>
        </footer>
      </form>
    </div>
    <div v-if="deleteOpen" class="pv-modal-overlay" role="presentation">
      <form class="pv-modal" role="dialog" aria-modal="true" aria-labelledby="settings-delete-title" @submit.prevent="submitDelete">
        <header class="pv-modal-head"><span class="pv-modal-icon"><Trash2 :size="18" /></span><div class="pv-modal-heading"><h2 id="settings-delete-title">{{ t("deleteVault") }}</h2><p>{{ t("deleteVaultBody") }}</p></div></header>
        <div class="pv-modal-body">
          <label class="pv-field"><span>{{ t("password") }}</span><input v-model="deletePassword" type="password" autocomplete="current-password" autofocus /></label>
          <label class="pv-check-row"><input v-model="deleteAcknowledged" type="checkbox" required /><span>{{ t("deleteWarning") }}</span></label>
          <p v-if="deleteError" class="pv-field-error" role="alert">{{ deleteError }}</p>
        </div>
        <footer class="pv-modal-actions">
          <button class="pv-button" type="button" @click="deleteOpen = false">{{ t("cancel") }}</button>
          <button class="pv-button pv-button-danger" type="submit" :disabled="!deletePassword || !deleteAcknowledged || store.busy === 'delete'"><Trash2 :size="15" />{{ store.busy === "delete" ? t("loading") : t("deleteVault") }}</button>
        </footer>
      </form>
    </div>
    <div v-if="recoveryOpen" class="pv-modal-overlay" role="presentation">
      <section class="pv-modal" role="dialog" aria-modal="true" aria-labelledby="settings-recovery-title">
        <header class="pv-modal-head"><span class="pv-modal-icon"><KeyRound :size="18" /></span><div class="pv-modal-heading"><h2 id="settings-recovery-title">{{ recoveryEnabled ? t("regenerateRecovery") : t("generateRecovery") }}</h2><p>{{ t("recoverySetupBody") }}</p></div></header>
        <div class="pv-modal-body">
          <template v-if="!recoveryCode">
            <label class="pv-field"><span>{{ t("currentPassword") }}</span><input v-model="recoveryPassword" type="password" autocomplete="current-password" autofocus /></label>
            <p class="pv-status-text">{{ t("currentPasswordHint") }}</p>
          </template>
          <template v-else>
            <p class="pv-recovery-code">{{ recoveryCode }}</p>
            <p class="pv-alert pv-alert-warning"><Info :size="17" /><span>{{ t("recoveryClipboardWarning") }}</span></p>
          </template>
          <p v-if="recoveryError" class="pv-field-error" role="alert">{{ recoveryError }}</p>
        </div>
        <footer class="pv-modal-actions">
          <button v-if="recoveryCode" class="pv-button" type="button" @click="copyRecoveryCode"><Copy :size="15" />{{ t("copy") }}</button>
          <button class="pv-button" type="button" :disabled="recoveryBusy" @click="cancelRecovery">{{ recoveryCode ? t("skip") : t("cancel") }}</button>
          <button v-if="!recoveryCode" class="pv-button pv-button-primary" type="button" :disabled="recoveryBusy" @click="beginRecovery">{{ t("continue") }}</button>
          <button v-else class="pv-button pv-button-primary" type="button" :disabled="recoveryBusy" @click="commitRecovery">{{ t("savedRecovery") }}</button>
        </footer>
      </section>
    </div>
  </main>
</template>
