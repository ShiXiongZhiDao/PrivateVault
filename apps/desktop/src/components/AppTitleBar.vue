<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import WindowControls from "./WindowControls.vue";

const { t } = useI18n();
const labels = computed(() => ({
  minimize: t("windowControls.minimize"),
  maximize: t("windowControls.maximize"),
  restore: t("windowControls.restore"),
  close: t("windowControls.close"),
}));
</script>

<template>
  <header class="app-titlebar" data-tauri-drag-region>
    <strong class="app-titlebar-name">{{ t("app.name") }}</strong>
    <div class="app-titlebar-spacer" data-tauri-drag-region></div>
    <WindowControls :labels="labels" />
  </header>
</template>