<script setup lang="ts">
import { computed, onBeforeUnmount, reactive, ref, watch } from "vue";
import {
  Bookmark, Boxes, ChevronDown, ChevronRight,
  Folder, FolderInput, FolderPlus, House, LibraryBig, LockKeyhole, Monitor,
  Moon, MoreHorizontal, Pencil, Plus, Settings, Sun, Tag, Trash2, X, ArrowLeftRight, ExternalLink, type LucideIcon,
} from "@lucide/vue";
import { useManagerI18n } from "../i18n";
import { useSettingsStore } from "../../stores/settings";
import { assetDrag, folderDrag, folderDropOver } from "../utils/assetDrag";
import { childrenOf, rootsOf } from "../utils/folders";
import type { AppearanceSettings, AssetScope, Folder as VaultFolder, Tag as VaultTag, VaultInfo, VaultSettings } from "../types";

const props = defineProps<{
  dashboardActive: boolean;
  settingsActive: boolean;
  scopesActive: boolean;
  vaultName: string;
  info: VaultInfo | null;
  folders: VaultFolder[];
  tags: VaultTag[];
  scope: AssetScope;
  settings: VaultSettings;
  appearance: AppearanceSettings;
}>();
const emit = defineEmits<{
  navigate: [scope: AssetScope];
  dashboard: [];
  settings: [];
  lock: [];
  "switch-vault": [];
  "back-to-app": [];
  "new-folder": [parentId: string | null];
  "new-tag": [];
  "folder-action": [action: "rename" | "move" | "delete", folder: VaultFolder];
  "tag-action": [action: "rename" | "delete", tag: VaultTag];
  appearance: [patch: Partial<AppearanceSettings>];
}>();
const t = useManagerI18n();
const settingsStore = useSettingsStore();
const flyout = ref<"library" | null>(null);
const expanded = reactive(new Set<string>());
const openMenu = ref<string | null>(null);
const pageItems: Array<{ kind: "home" | "all"; label: string; icon: LucideIcon }> = [
  { kind: "home", label: "homePage", icon: House },
  { kind: "all", label: "allAssets", icon: Boxes },
];
const roots = computed(() => rootsOf(props.folders));
const visibleFolders = computed(() => {
  const result: Array<{ folder: VaultFolder; depth: number }> = [];
  const visit = (items: VaultFolder[], depth: number) => {
    for (const folder of items) {
      result.push({ folder, depth });
      if (expanded.has(folder.id)) visit(children(folder.id), depth + 1);
    }
  };
  visit(roots.value, 0);
  return result;
});
const themeIcon = computed(() => settingsStore.settings.theme === "dark" ? Moon : settingsStore.settings.theme === "light" ? Sun : Monitor);
let libraryHoverTimer: number | undefined;
watch(() => (assetDrag.active && assetDrag.hoverLibrary) || (folderDrag.active && folderDrag.hoverLibrary), (hovered) => {
  window.clearTimeout(libraryHoverTimer);
  if (hovered) libraryHoverTimer = window.setTimeout(() => { if (!flyout.value) toggleFlyout(); }, 350);
});
onBeforeUnmount(() => window.clearTimeout(libraryHoverTimer));

function children(id: string): VaultFolder[] {
  return childrenOf(props.folders, id);
}
function toggleFolder(id: string) {
  if (expanded.has(id)) expanded.delete(id); else expanded.add(id);
}
function toggleFlyout() {
  flyout.value = flyout.value === "library" ? null : "library";
  openMenu.value = null;
}
function leaveFlyout() {
  flyout.value = null;
  openMenu.value = null;
}
function go(scope: AssetScope) {
  leaveFlyout();
  emit("navigate", scope);
}
function cycleTheme() {
  leaveFlyout();
  const order = ["system", "light", "dark"] as const;
  const index = order.indexOf(settingsStore.settings.theme as (typeof order)[number]);
  emit("appearance", { theme: order[(index + 1) % order.length] });
}
function isActive(kind: AssetScope["kind"], id?: string) {
  return props.scope.kind === kind && (!id || props.scope.id === id);
}
</script>

<template>
  <aside class="mg-rail-wrap" :aria-label="t('appName')">
    <div class="mg-rail">
      <div class="mg-rail-items">
        <button v-for="item in pageItems" :key="item.kind" class="mg-rail-btn" :class="{ active: !flyout && scopesActive && isActive(item.kind) }" type="button" :title="t(item.label)" :aria-label="t(item.label)" @click="go({ kind: item.kind })"><component :is="item.icon" :size="18" /></button>
        <button class="mg-rail-btn" data-rail-library :class="{ active: flyout === 'library' || (!flyout && scopesActive && (scope.kind === 'folder' || scope.kind === 'tag')) }" type="button" :title="t('library')" :aria-label="t('library')" :aria-expanded="flyout === 'library'" @click="toggleFlyout"><LibraryBig :size="18" /></button>
        <button class="mg-rail-btn" :class="{ active: !flyout && dashboardActive }" type="button" :title="t('dashboard')" :aria-label="t('dashboard')" @click="leaveFlyout(); emit('dashboard')"><Bookmark :size="18" /></button>
        <button class="mg-rail-btn" :class="{ active: !flyout && scopesActive && isActive('trash') }" type="button" :title="t('trash')" :aria-label="t('trash')" @click="go({ kind: 'trash' })"><Trash2 :size="18" /></button>
      </div>
      <span class="mg-rail-spacer" />
      <div class="mg-rail-bottom">
        <button class="mg-rail-btn" type="button" :title="t('switchVault')" :aria-label="t('switchVault')" @click="leaveFlyout(); emit('switch-vault')"><ArrowLeftRight :size="16" /></button>
        <button class="mg-rail-btn" type="button" :title="t('backToApp')" :aria-label="t('backToApp')" @click="leaveFlyout(); emit('back-to-app')"><ExternalLink :size="16" /></button>
        <button class="mg-rail-btn" :class="{ active: !flyout && settingsActive }" type="button" :title="t('settings')" :aria-label="t('settings')" @click="leaveFlyout(); emit('settings')"><Settings :size="16" /></button>
        <button class="mg-rail-btn" type="button" :title="t(settingsStore.settings.theme)" :aria-label="t(settingsStore.settings.theme)" @click="cycleTheme"><component :is="themeIcon" :size="16" /></button>
        <button class="mg-rail-btn mg-rail-lock" type="button" :title="t('lock')" :aria-label="t('lock')" @click="leaveFlyout(); emit('lock')"><LockKeyhole :size="16" /></button>
      </div>
    </div>

    <div v-if="flyout === 'library'" class="mg-flyout">
      <header class="mg-flyout-head">
        <strong>{{ t("library") }}</strong>
        <span class="mg-flyout-actions">
          <button class="mg-flyout-icon" type="button" :aria-label="t('cancel')" :title="t('cancel')" @click="flyout = null"><X :size="15" /></button>
        </span>
      </header>
      <div class="mg-flyout-body">
        <section class="mg-flyout-section">
          <header class="mg-flyout-section-head">
            <span class="mg-flyout-section-label">{{ t("folders") }}</span>
            <span class="mg-flyout-actions">
              <button class="mg-flyout-icon" type="button" :aria-label="t('newFolder')" :title="t('newFolder')" @click="emit('new-folder', null)"><FolderPlus :size="15" /></button>
            </span>
          </header>
          <div v-for="{ folder, depth } in visibleFolders" :key="folder.id" class="mg-fly-row" :style="{ '--depth': depth }">
            <button v-if="children(folder.id).length" class="mg-fly-chevron" type="button" :aria-label="folder.name" :aria-expanded="expanded.has(folder.id)" @click="toggleFolder(folder.id)"><ChevronDown v-if="expanded.has(folder.id)" :size="13" /><ChevronRight v-else :size="13" /></button>
            <span v-else class="mg-fly-chevron-spacer" />
            <button class="mg-fly-item mg-fly-folder" :class="{ active: isActive('folder', folder.id), 'drop-over': folderDropOver(folder.id) }" type="button" data-drop-kind="folder" :data-drop-id="folder.id" @click="openMenu = null; emit('navigate', { kind: 'folder', id: folder.id })"><Folder :size="15" /><span class="mg-fly-label">{{ folder.name }}</span></button>
            <button class="mg-fly-more" type="button" :aria-label="t('folderActions')" :aria-expanded="openMenu === `folder-${folder.id}`" @click="openMenu = openMenu === `folder-${folder.id}` ? null : `folder-${folder.id}`"><MoreHorizontal :size="14" /></button>
            <div v-if="openMenu === `folder-${folder.id}`" class="mg-fly-menu" role="menu"><button type="button" role="menuitem" @click="openMenu = null; if (!expanded.has(folder.id)) expanded.add(folder.id); emit('new-folder', folder.id)"><FolderPlus :size="14" />{{ t("newSubfolder") }}</button><button type="button" role="menuitem" @click="openMenu = null; emit('folder-action', 'rename', folder)"><Pencil :size="14" />{{ t("rename") }}</button><button type="button" role="menuitem" @click="openMenu = null; emit('folder-action', 'move', folder)"><FolderInput :size="14" />{{ t("batchMove") }}</button><button type="button" role="menuitem" @click="openMenu = null; emit('folder-action', 'delete', folder)"><Trash2 :size="14" />{{ t("delete") }}</button></div>
          </div>
          <button v-if="!folders.length" class="mg-fly-empty" type="button" @click="emit('new-folder', null)"><FolderPlus :size="15" />{{ t("newFolder") }}</button>
        </section>

        <section class="mg-flyout-section">
          <header class="mg-flyout-section-head">
            <span class="mg-flyout-section-label">{{ t("tags") }}</span>
            <span class="mg-flyout-actions">
              <button class="mg-flyout-icon" type="button" :aria-label="t('newTag')" :title="t('newTag')" @click="emit('new-tag')"><Plus :size="15" /></button>
            </span>
          </header>
          <div v-for="tag in tags" :key="tag.id" class="mg-fly-row">
            <button class="mg-fly-item" :class="{ active: isActive('tag', tag.id), 'drop-over': assetDrag.active && assetDrag.over?.kind === 'tag' && assetDrag.over.id === tag.id }" type="button" data-drop-kind="tag" :data-drop-id="tag.id" @click="openMenu = null; emit('navigate', { kind: 'tag', id: tag.id })"><Tag :size="15" /><span class="mg-fly-label">{{ tag.name }}</span></button>
            <button class="mg-fly-more" type="button" :aria-label="t('tagActions')" :aria-expanded="openMenu === `tag-${tag.id}`" @click="openMenu = openMenu === `tag-${tag.id}` ? null : `tag-${tag.id}`"><MoreHorizontal :size="14" /></button>
            <div v-if="openMenu === `tag-${tag.id}`" class="mg-fly-menu" role="menu"><button type="button" role="menuitem" @click="openMenu = null; emit('tag-action', 'rename', tag)"><Pencil :size="14" />{{ t("rename") }}</button><button type="button" role="menuitem" @click="openMenu = null; emit('tag-action', 'delete', tag)"><Trash2 :size="14" />{{ t("delete") }}</button></div>
          </div>
          <button v-if="!tags.length" class="mg-fly-empty" type="button" @click="emit('new-tag')"><Plus :size="15" />{{ t("newTag") }}</button>
        </section>
      </div>
    </div>
  </aside>
</template>