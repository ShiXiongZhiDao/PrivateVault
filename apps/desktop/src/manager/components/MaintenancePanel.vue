<script setup lang="ts">
import { computed, ref } from "vue";
import { ArchiveRestore, Check, FolderOpen, KeyRound, LoaderCircle, ShieldCheck } from "@lucide/vue";
import { managerApi } from "../api";
import { useManagerI18n } from "../i18n";
import { useManagerStore } from "../store/manager";
import SelectMenu from "../../components/ui/SelectMenu.vue";

const store = useManagerStore();
const t = useManagerI18n();
const oldPassword = ref("");
const newPassword = ref("");
const confirmPassword = ref("");
const verifyMode = ref<"structure" | "manifest" | "full">("full");
const verifyOptions = computed(() => [
  { value: "structure", label: t.value("verifyStructure") },
  { value: "manifest", label: t.value("verifyManifest") },
  { value: "full", label: t.value("verifyFull") },
]);
const verification = computed(() => store.tasks.find((task) => task.type === "verify" && task.label === t.value("verifyVault"))?.verification ?? null);
const backupDirectory = ref("");
const backupPath = ref("");
const backupCredential = ref("");
const restorePath = ref("");
const restoreCredential = ref("");
const restoreRecovery = ref(false);
const verifyRecovery = ref(false);
const restoreParent = ref("");
const restoreName = ref(t.value("restoredVaultName"));
const fullVerify = ref(true);
const busy = computed(() => Boolean(store.busy));

async function chooseBackupDirectory() {
  const selected = await managerApi.choosePath("directory");
  if (typeof selected !== "string") return;
  backupDirectory.value = selected;
  const name = (store.info?.vaultName ?? "Private Vault").replace(/[<>:"/\\|?*\x00-\x1F]/g, "_");
  backupPath.value = `${selected}\\${name}-${new Date().toISOString().slice(0, 10)}.pvbackup`;
}

async function chooseRestoreParent() {
  const selected = await managerApi.choosePath("directory");
  if (typeof selected === "string") restoreParent.value = selected;
}

async function submitPassword() {
  if (!oldPassword.value || !newPassword.value || newPassword.value !== confirmPassword.value) return;
  try {
    await store.changePassword(oldPassword.value, newPassword.value);
  } finally {
    oldPassword.value = "";
    newPassword.value = "";
    confirmPassword.value = "";
  }
}

async function runVerification() {
  await store.verifyVault(verifyMode.value);
}

async function runBackupVerification() {
  if (!restorePath.value.trim()) return;
  try {
    if (verifyRecovery.value) {
      await store.verifyBackup(restorePath.value.trim(), undefined, backupCredential.value || undefined);
    } else {
      await store.verifyBackup(restorePath.value.trim(), backupCredential.value || undefined);
    }
  } finally {
    backupCredential.value = "";
  }
}

async function runBackup() {
  if (!backupPath.value.trim()) return;
  await store.lock();
  await store.createBackup(backupPath.value.trim());
}

async function runRestore() {
  if (!restorePath.value.trim() || !restoreCredential.value || !restoreParent.value.trim() || !restoreName.value.trim()) return;
  try {
    await store.lock();
    await store.restoreBackup(
      restorePath.value.trim(),
      restoreRecovery.value ? null : restoreCredential.value,
      restoreParent.value.trim(),
      restoreName.value.trim(),
      fullVerify.value,
      restoreRecovery.value ? restoreCredential.value : undefined,
    );
  } finally {
    restoreCredential.value = "";
  }
}
</script>

<template>
  <section class="pv-settings-card pv-maintenance" aria-labelledby="maintenance-title">
    <h2 id="maintenance-title"><ShieldCheck :size="19" />{{ t("maintenance") }}</h2>

    <div class="pv-maintenance-block">
      <h3><KeyRound :size="16" />{{ t("changePassword") }}</h3>
      <label class="pv-field"><span>{{ t("currentPassword") }}</span><input v-model="oldPassword" type="password" autocomplete="current-password" /></label>
      <label class="pv-field"><span>{{ t("newPassword") }}</span><input v-model="newPassword" type="password" autocomplete="new-password" /></label>
      <label class="pv-field"><span>{{ t("confirmPassword") }}</span><input v-model="confirmPassword" type="password" autocomplete="new-password" /></label>
      <button class="pv-button" type="button" :disabled="busy || !oldPassword || !newPassword || newPassword !== confirmPassword" @click="submitPassword">
        <LoaderCircle v-if="store.busy === 'password'" :size="16" class="pv-spin" /><KeyRound v-else :size="16" />{{ t("changePassword") }}
      </button>
    </div>

    <div class="pv-maintenance-block">
      <h3><ShieldCheck :size="16" />{{ t("verifyVault") }}</h3>
      <label class="pv-field"><span>{{ t("verifyVault") }}</span><SelectMenu :model-value="verifyMode" :options="verifyOptions" :aria-label="t('verifyVault')" @update:model-value="verifyMode = $event as typeof verifyMode" /></label>
      <button class="pv-button" type="button" :disabled="busy" @click="runVerification"><LoaderCircle v-if="store.busy === 'verify'" :size="16" class="pv-spin" /><ShieldCheck v-else :size="16" />{{ t("verifyVault") }}</button>
      <p v-if="verification" class="pv-alert" :class="verification.issues.length ? 'pv-alert-danger' : 'pv-alert-success'" role="status">
        <Check :size="16" />{{ verification.issues.length ? t("verificationIssues", { count: verification.issues.length }) : t("verificationComplete") }}
      </p>
    </div>

    <div class="pv-maintenance-block">
      <h3><ArchiveRestore :size="16" />{{ t("backup") }}</h3>
      <p>{{ t("backupBody") }}</p>
      <label class="pv-field"><span>{{ t("destination") }}</span><span class="pv-input-group"><input v-model="backupPath" autocomplete="off" /><button class="pv-button" type="button" @click="chooseBackupDirectory"><FolderOpen :size="16" />{{ t("choose") }}</button></span></label>
      <button class="pv-button pv-button-primary" type="button" :disabled="busy || !backupPath.trim()" @click="runBackup"><ArchiveRestore :size="16" />{{ t("lockAndBackup") }}</button>
    </div>

    <div class="pv-maintenance-block">
      <h3><ArchiveRestore :size="16" />{{ t("restoreBackup") }}</h3>
      <label class="pv-field"><span>{{ t("backupFile") }}</span><input v-model="restorePath" autocomplete="off" /></label>
      <label class="pv-check"><input v-model="restoreRecovery" type="checkbox" />{{ t("useRecoveryCode") }}</label>
      <label class="pv-field"><span>{{ restoreRecovery ? t("recoveryCode") : t("password") }}</span><input v-model="restoreCredential" :type="restoreRecovery ? 'text' : 'password'" autocomplete="off" spellcheck="false" /></label>
      <label class="pv-field"><span>{{ t("restoreParent") }}</span><span class="pv-input-group"><input v-model="restoreParent" autocomplete="off" /><button class="pv-button" type="button" @click="chooseRestoreParent"><FolderOpen :size="16" />{{ t("choose") }}</button></span></label>
      <label class="pv-field"><span>{{ t("restoreName") }}</span><input v-model="restoreName" autocomplete="off" /></label>
      <label class="pv-check"><input v-model="fullVerify" type="checkbox" checked />{{ t("fullVerify") }}</label>
      <label class="pv-check"><input v-model="verifyRecovery" type="checkbox" />{{ t("useRecoveryCode") }}</label>
      <label class="pv-field"><span>{{ t("verifyBackup") }}</span><span class="pv-input-group"><input v-model="backupCredential" :type="verifyRecovery ? 'text' : 'password'" autocomplete="off" spellcheck="false" /><button class="pv-button" type="button" :disabled="busy || !restorePath.trim()" @click="runBackupVerification">{{ t("verifyBackup") }}</button></span></label>
      <button class="pv-button pv-button-primary" type="button" :disabled="busy || !restorePath.trim() || !restoreCredential || !restoreParent.trim() || !restoreName.trim()" @click="runRestore"><ArchiveRestore :size="16" />{{ t("restoreBackup") }}</button>
    </div>
  </section>
</template>

<style scoped>
.pv-maintenance { display: grid; gap: 22px; }
.pv-maintenance-block { display: grid; gap: 12px; padding-top: 18px; border-top: 1px solid var(--pv-border, #ffffff1c); }
.pv-maintenance-block h3 { display: flex; align-items: center; gap: 8px; margin: 0; font-size: 15px; }
.pv-maintenance-block p { margin: 0; color: var(--pv-muted, #9aa7b5); font-size: 13px; line-height: 1.6; }
.pv-check { display: flex; align-items: center; gap: 8px; font-size: 13px; }
</style>
