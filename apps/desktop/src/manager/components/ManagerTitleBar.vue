<script setup lang="ts">
import { computed, ref } from "vue";
import {
  Boxes, Clock3, Command, Folder, House, Plus, Star, Tag, Trash2, X, type LucideIcon,
} from "@lucide/vue";
import WindowControls from "../../components/WindowControls.vue";
import ContextMenu from "./ContextMenu.vue";
import { useManagerI18n } from "../i18n";
import { useManagerStore } from "../store/manager";
import { useManagerTabs, type ManagerTab } from "../tabs";
import { categoryIcons } from "../utils/categories";
import { scopeTitleFor } from "../utils/scope";
import type { AssetScope } from "../types";
import type { MenuEntry } from "../menu";

defineProps<{ showTabs: boolean }>();
const emit = defineEmits<{ palette: [] }>();
const store = useManagerStore();
const t = useManagerI18n();
const tabsStore = useManagerTabs();
const draggingId = ref<number | null>(null);
const tabMenu = ref<{ x: number; y: number; tab: ManagerTab } | null>(null);

const labels = computed(() => ({
  minimize: t.value("windowMinimize"),
  maximize: t.value("windowMaximize"),
  restore: t.value("windowRestore"),
  close: t.value("windowClose"),
}));

function scopeTitle(scope: AssetScope): string {
  return scopeTitleFor(scope, { folders: store.folders, tags: store.tags }, t.value);
}
function scopeIcon(scope: AssetScope): LucideIcon {
  if (scope.kind === "home") return House;
  if (scope.kind === "folder") return Folder;
  if (scope.kind === "tag") return Tag;
  if (scope.kind === "category") return categoryIcons[scope.category ?? "other"];
  return scope.kind === "recent" ? Clock3 : scope.kind === "favorites" ? Star : scope.kind === "trash" ? Trash2 : Boxes;
}
function tabScope(tab: ManagerTab): AssetScope | null {
  return tab.history[tab.index] ?? null;
}
function activate(tab: ManagerTab) {
  const next = tabsStore.activate(tab.id);
  if (next) store.setScope(next.history[next.index]);
}
function closeTab(tab: ManagerTab, event?: MouseEvent) {
  event?.stopPropagation();
  const next = tabsStore.close(tab.id);
  if (next) store.setScope(next.history[next.index]);
  else {
    tabsStore.newTab({ kind: "all" });
    store.setScope({ kind: "all" });
  }
}
function addTab() {
  tabsStore.newTab({ kind: "home" });
  store.setScope({ kind: "home" });
}

function onDragStart(tab: ManagerTab, event: DragEvent) {
  draggingId.value = tab.id;
  event.dataTransfer?.setData("text/plain", String(tab.id));
  if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
}
function onDragOver(tab: ManagerTab) {
  if (draggingId.value === null || draggingId.value === tab.id) return;
  const target = tabsStore.tabs.value.findIndex((item) => item.id === tab.id);
  if (target >= 0) tabsStore.move(draggingId.value, target);
}
function onDragEnd() {
  draggingId.value = null;
}

function openMenu(tab: ManagerTab, event: MouseEvent) {
  event.preventDefault();
  tabMenu.value = { x: event.clientX, y: event.clientY, tab };
}
const tabMenuItems = computed<MenuEntry[]>(() => [
  { id: "duplicate", label: t.value("duplicateTab") },
  { id: "close", label: t.value("closeTab") },
  { id: "close-others", label: t.value("closeOtherTabs") },
]);
function menuSelect(id: string) {
  const target = tabMenu.value?.tab;
  if (!target) return;
  if (id === "duplicate") {
    const next = tabsStore.duplicate(target.id);
    if (next) store.setScope(next.history[next.index]);
  } else if (id === "close") closeTab(target);
  else if (id === "close-others") {
    const next = tabsStore.closeOthers(target.id);
    if (next) store.setScope(next.history[next.index]);
  }
}
</script>

<template>
  <header class="mg-titlebar" data-tauri-drag-region>
    <button v-if="!store.status.locked" class="mg-titlebar-btn" type="button" :aria-label="t('commandPalette')" :title="t('commandPalette')" @click="emit('palette')"><Command :size="17" /></button>
    <div v-if="!store.status.locked && showTabs" class="mg-tabbar" data-tauri-drag-region>
      <div v-for="tab in tabsStore.tabs.value" :key="tab.id" class="mg-tab" :class="{ active: tab.id === tabsStore.activeTab.value?.id, dragging: tab.id === draggingId }" :title="tabScope(tab) ? scopeTitle(tabScope(tab)!) : ''" role="tab" :aria-selected="tab.id === tabsStore.activeTab.value?.id" tabindex="0" draggable="true" @click="activate(tab)" @keydown.enter="activate(tab)" @dragstart="onDragStart(tab, $event)" @dragover.prevent="onDragOver(tab)" @drop.prevent="onDragEnd" @dragend="onDragEnd" @contextmenu="openMenu(tab, $event)">
        <component :is="scopeIcon(tabScope(tab) ?? { kind: 'all' })" :size="14" class="mg-tab-icon" />
        <span class="mg-tab-label">{{ tabScope(tab) ? scopeTitle(tabScope(tab)!) : "" }}</span>
        <button class="mg-tab-close" type="button" :aria-label="t('closeTab')" @click="closeTab(tab, $event)"><X :size="12" /></button>
      </div>
      <button class="mg-tab-new" type="button" :aria-label="t('newTab')" :title="t('newTab')" @click="addTab"><Plus :size="15" /></button>
    </div>
    <div class="mg-titlebar-spacer" data-tauri-drag-region></div>
    <WindowControls :labels="labels" />
    <ContextMenu v-if="tabMenu" :x="tabMenu.x" :y="tabMenu.y" :items="tabMenuItems" @select="menuSelect" @close="tabMenu = null" />
  </header>
</template>