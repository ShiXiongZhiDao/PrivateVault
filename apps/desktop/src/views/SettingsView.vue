<script setup lang="ts">
import { onMounted, reactive, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { Check } from "@lucide/vue";
import { api } from "../services/tauri";
import { useSettingsStore } from "../stores/settings";
import { doorSkinOptions } from "../manager/skins";
import { useManagerStore } from "../manager/store/manager";
import type { DoorSkin } from "../manager/types";
import type { AppSettings, FilenameMode, Language, StartupPage, Theme } from "../types/models";

const { t } = useI18n();
const store = useSettingsStore();
const managerStore = useManagerStore();
const form = reactive<AppSettings>({ ...store.settings });
const saved = ref(false);
const saving = ref(false);
const error = ref(false);
/** ADR-0042：开机自启以注册表为准，单独读写，不随「保存设置」提交。 */
const autostart = ref(false);
const autostartBusy = ref(false);
const autostartError = ref(false);
const themes: Theme[] = ["system", "light", "dark"];
const languages: Language[] = ["system", "zh", "en"];
const modes: FilenameMode[] = ["original", "random"];
const startupPages: StartupPage[] = ["manager", "home"];
const skinOptions = doorSkinOptions((key) => t(key));
/** ADR-0024 v10/v14：皮肤色块预览（bg/accent 双色块，直接引用皮肤 token 消除与 skin-tokens.css 的色值重复；skin-00 跟随主题） */
const skinSwatches: Record<string, string> = {
  "skin-00": "linear-gradient(135deg, var(--bg) 50%, var(--accent) 50%)",
  "skin-01": "linear-gradient(135deg, var(--pv-skin-bg) 50%, var(--pv-skin-accent) 50%)",
  "skin-02": "linear-gradient(135deg, var(--pv-skin-bg) 50%, var(--pv-skin-accent) 50%)",
  "skin-03": "linear-gradient(135deg, var(--pv-skin-bg) 50%, var(--pv-skin-accent) 50%)",
};

/** ADR-0024：皮肤是纯本地偏好，无后端字段，即时生效（不经保存按钮，与主题「保存生效」的差异是刻意的）。 */
function applySkin(skin: DoorSkin) {
  managerStore.setAppearance({ doorSkin: skin });
}

async function save() {
  if (saving.value) return;
  saving.value = true;
  error.value = false;
  saved.value = false;
  try {
    store.settings = await api.updateSettings({ ...form });
    saved.value = true;
    window.setTimeout(() => { saved.value = false; }, 1500);
  } catch {
    error.value = true;
  } finally {
    saving.value = false;
  }
}

watch(
  () => store.loaded,
  (loaded) => {
    if (loaded) Object.assign(form, store.settings);
  },
  { immediate: true },
);

onMounted(() => {
  if (store.loaded) Object.assign(form, store.settings);
  loadAutostart();
});

/** ADR-0042：自启状态来自 HKCU Run，读失败保持「关闭」显示。 */
async function loadAutostart() {
  try {
    autostart.value = await api.getAutostartStatus();
  } catch {
    autostart.value = false;
  }
}

async function toggleAutostart() {
  if (autostartBusy.value) return;
  autostartBusy.value = true;
  autostartError.value = false;
  const next = !autostart.value;
  try {
    autostart.value = await api.setAutostart(next);
  } catch {
    autostartError.value = true;
    await loadAutostart();
  } finally {
    autostartBusy.value = false;
  }
}
</script>

<template>
  <main class="page">
    <header><p class="eyebrow">Private Vault</p><h1>{{ t("settings.title") }}</h1></header>
    <section class="panel">
      <div class="row"><div><h2>{{ t("settings.theme") }}</h2><p>{{ t("settings.themeHint") }}</p></div><div class="segmented"><button v-for="theme in themes" :key="theme" :class="{ selected: form.theme === theme }" @click="form.theme = theme">{{ t(`settings.${theme}`) }}</button></div></div>
      <div class="row"><div><h2>{{ t("settings.skin") }}</h2><p>{{ t("settings.skinHint") }}</p></div><div class="segmented"><button v-for="option in skinOptions" :key="option.value" class="skin-option" :class="{ selected: managerStore.appearance.doorSkin === option.value }" @click="applySkin(option.value)"><span class="skin-swatch" :style="{ background: skinSwatches[option.value] }" />{{ option.label }}</button></div></div>
      <div class="row"><div><h2>{{ t("settings.language") }}</h2><p>{{ t("settings.languageHint") }}</p></div><div class="segmented"><button v-for="language in languages" :key="language" :class="{ selected: form.language === language }" @click="form.language = language">{{ t(`settings.${language}`) }}</button></div></div>
      <div class="row"><div><h2>{{ t("settings.openFolder") }}</h2><p>{{ t("settings.openFolderHint") }}</p></div><button class="toggle" :class="{ on: form.openFolderAfter }" role="switch" :aria-checked="form.openFolderAfter" @click="form.openFolderAfter = !form.openFolderAfter"><span></span></button></div>
      <div class="row"><div><h2>{{ t("settings.filenameMode") }}</h2><p>{{ t("encrypt.filenameMode") }}</p></div><div class="segmented"><button v-for="mode in modes" :key="mode" :class="{ selected: form.filenameMode === mode }" @click="form.filenameMode = mode">{{ t(`encrypt.${mode}`) }}</button></div></div>
      <div class="row"><div><h2>{{ t("settings.startupPage") }}</h2><p>{{ t("settings.startupPageHint") }}</p></div><div class="segmented"><button v-for="page in startupPages" :key="page" :class="{ selected: form.startupPage === page }" @click="form.startupPage = page">{{ t(`settings.${page}`) }}</button></div></div>
      <div class="row"><div><h2>{{ t("settings.autostart") }}</h2><p>{{ t("settings.autostartHint") }}</p><p v-if="autostartError" class="row-error" role="alert">{{ t("settings.autostartFailed") }}</p></div><button class="toggle" :class="{ on: autostart }" role="switch" :aria-checked="autostart" :disabled="autostartBusy" @click="toggleAutostart"><span></span></button></div>
      <div class="row"><div><h2>{{ t("settings.autoCheckUpdates") }}</h2><p>{{ t("settings.autoCheckUpdatesHint") }}</p></div><button class="toggle" :class="{ on: form.autoCheckUpdates }" role="switch" :aria-checked="form.autoCheckUpdates" @click="form.autoCheckUpdates = !form.autoCheckUpdates"><span></span></button></div>
    </section>
    <div class="save"><span v-if="saved"><Check :size="15" />{{ t("settings.saved") }}</span><p v-if="error" class="error" role="alert">{{ t("settings.saveFailed") }}</p><button :disabled="!store.loaded || saving" @click="save">{{ saving ? t("settings.saving") : t("settings.save") }}</button></div>
  </main>
</template>

<style scoped>
.page { max-width: 860px; margin: 0 auto; padding: 46px 48px; }
.eyebrow { margin: 0 0 10px; color: var(--gold-strong); font-size: 11px; font-weight: 700; letter-spacing: .16em; text-transform: uppercase; }
h1 { margin: 0 0 28px; font-size: 34px; }
.panel { background: var(--surface); border: 1px solid var(--line); border-radius: 16px; overflow: hidden; }
.row { display: flex; align-items: center; justify-content: space-between; gap: 24px; padding: 22px 26px; border-bottom: 1px solid var(--line); }
.row:last-child { border-bottom: 0; }
h2 { margin: 0; font-size: 14px; }
p { margin: 6px 0 0; color: var(--muted); font-size: 11px; }
.segmented { display: flex; padding: 3px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); }
.segmented button { border: 0; border-radius: 5px; background: transparent; color: var(--ink); min-height: 32px; padding: 0 13px; font-size: 11px; cursor: pointer; }
.segmented .selected { background: var(--surface); box-shadow: 0 1px 3px #00000012; font-weight: 650; }
.skin-option { display: inline-flex; align-items: center; gap: 7px; }
.skin-swatch { display: inline-block; width: 14px; height: 14px; flex: none; border-radius: 5px; border: 1px solid var(--line); }
.toggle { width: 42px; height: 24px; border: 0; border-radius: 20px; background: var(--line); padding: 3px; cursor: pointer; }
.toggle span { display: block; width: 18px; height: 18px; border-radius: 50%; background: #fff; transition: transform .15s ease; }
.toggle.on { background: var(--gold); }
.toggle.on span { transform: translateX(18px); }
.toggle:disabled { opacity: .6; cursor: progress; }
.row-error { margin: 6px 0 0; color: var(--danger); font-size: 11px; }
.save { display: flex; justify-content: flex-end; align-items: center; gap: 16px; margin-top: 20px; }
.save span { display: flex; align-items: center; gap: 6px; color: var(--gold-strong); font-size: 11px; }
.save .error { margin: 0; color: var(--danger); font-size: 11px; }
.save button { min-height: 40px; border: 1px solid var(--cta-border); border-radius: 8px; background: var(--cta-bg); color: var(--cta-fg); box-shadow: var(--cta-shadow); padding: 0 18px; cursor: pointer; font-size: 12px; }
.save button:disabled { opacity: .5; cursor: not-allowed; }
</style>
