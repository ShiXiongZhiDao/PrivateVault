<script setup lang="ts">
import { computed } from "vue";
import { useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import {
  FolderLock, LockKeyhole, UnlockKeyhole, ShieldCheck, Settings, CircleHelp, Info, LibraryBig,
} from "@lucide/vue";
import VaultMark from "./VaultMark.vue";

const { t } = useI18n();
const route = useRoute();
const items = computed(() => [
  { name: "home", label: t("nav.home"), icon: FolderLock },
  { name: "manager", label: t("nav.manager"), icon: LibraryBig },
  { name: "encrypt", label: t("nav.encrypt"), icon: LockKeyhole },
  { name: "decrypt", label: t("nav.decrypt"), icon: UnlockKeyhole },
  { name: "verify", label: t("nav.verify"), icon: ShieldCheck },
]);
const secondary = computed(() => [
  { name: "settings", label: t("nav.settings"), icon: Settings },
  { name: "help", label: t("nav.help"), icon: CircleHelp },
  { name: "about", label: t("nav.about"), icon: Info },
]);
</script>

<template>
  <aside class="app-rail" :aria-label="t('app.name')">
    <span class="app-rail-brand" :title="t('app.name')" aria-hidden="true"><VaultMark /></span>
    <RouterLink v-for="item in items" :key="item.name" :to="{ name: item.name }" class="app-rail-btn" :class="{ active: route.name === item.name }" :title="item.label" :aria-label="item.label">
      <component :is="item.icon" :size="18" />
    </RouterLink>
    <span class="app-rail-spacer" />
    <RouterLink v-for="item in secondary" :key="item.name" :to="{ name: item.name }" class="app-rail-btn" :class="{ active: route.name === item.name }" :title="item.label" :aria-label="item.label">
      <component :is="item.icon" :size="16" />
    </RouterLink>
  </aside>
</template>

<style scoped>
.app-rail {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  width: var(--rail-width);
  margin: 6px 0 6px 6px;
  padding: 2px 0 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-2);
}
.app-rail-brand {
  display: grid;
  place-items: center;
  width: 28px;
  height: 28px;
  margin-top: 4px;
  color: var(--gold-strong);
}
.app-rail-brand svg { width: 20px; height: 20px; }
.app-rail-btn {
  display: grid;
  place-items: center;
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  color: var(--icon);
  text-decoration: none;
}
.app-rail-btn:hover { background: color-mix(in srgb, var(--text) 3%, transparent); color: var(--text); }
.app-rail-btn.active { background: color-mix(in srgb, var(--text) 5%, transparent); color: var(--gold); }
.app-rail-spacer { flex: 1; }
</style>