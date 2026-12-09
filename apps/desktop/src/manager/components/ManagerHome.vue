<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import {
  Clock3, FileText, Folder, FolderPlus, LockKeyhole, RefreshCw, Star, Tag, Trash2, type LucideIcon,
} from "@lucide/vue";
import { managerApi } from "../api";
import { managerLocale, useManagerI18n } from "../i18n";
import { useManagerStore } from "../store/manager";
import { formatBytes, formatDate } from "../utils/assets";
import { categoryIcons, categoryLabelKeys, categoryOrder } from "../utils/categories";
import type { Asset, AssetCategory, AssetScope } from "../types";

const store = useManagerStore();
const t = useManagerI18n();
const emit = defineEmits<{ navigate: [scope: AssetScope]; "new-folder": [parentId: string | null]; "open-asset": [payload: { asset: Asset; list: Asset[] }] }>();
const locale = computed(() => managerLocale.value === "zh" ? "zh-CN" : "en-US");
const recent = ref<Asset[]>([]);

const categoryItems: Array<{ category: AssetCategory; label: string; icon: LucideIcon }> =
  categoryOrder.map((category) => ({ category, label: categoryLabelKeys[category], icon: categoryIcons[category] }));
const quickLinks: Array<{ scope: AssetScope; label: string; icon: LucideIcon }> = [
  { scope: { kind: "recent" }, label: "recent", icon: Clock3 },
  { scope: { kind: "favorites" }, label: "favorites", icon: Star },
  { scope: { kind: "trash" }, label: "trash", icon: Trash2 },
];
const rootFolders = computed(() => store.folders
  .filter((folder) => !store.folders.some((parent) => parent.id === folder.parentId))
  .sort((left, right) => left.sortOrder - right.sortOrder || left.name.localeCompare(right.name)));
const stats = computed(() => [
  { label: t.value("statAssets"), value: (store.info?.assetCount ?? 0).toLocaleString() },
  { label: t.value("statUsage"), value: formatBytes(store.info?.totalBytes ?? 0, locale.value) },
  { label: t.value("folders"), value: (store.info?.folderCount ?? store.folders.length).toLocaleString() },
  { label: t.value("tags"), value: (store.info?.tagCount ?? store.tags.length).toLocaleString() },
]);

/** ADR-0033：优先采用解锁预热备好的最近导入；force=true（refresh 按钮）时绕过缓存拉最新并写回 store。 */
async function loadRecent(force = false) {
  if (!force && store.recentAssets.length) {
    recent.value = store.recentAssets;
    return;
  }
  try {
    const page = await managerApi.listAssets({ query: "", filter: {}, sort: { field: "importedAt", direction: "desc" }, offset: 0, limit: 5 });
    recent.value = page.assets;
    store.recentAssets = page.assets;
  } catch {
    recent.value = [];
  }
}
function refresh() {
  void store.loadHome();
  void loadRecent(true);
}
onMounted(() => { void loadRecent(); });
</script>

<template>
  <main id="manager-main" class="mg-home" tabindex="-1">
    <div class="mg-home-scroll">
      <header class="mg-home-head">
        <div class="mg-home-head-copy">
          <h1>{{ t("homePage") }}</h1>
          <p>{{ store.info?.vaultName ?? t("appName") }} · {{ t("assetsCount", { count: (store.info?.assetCount ?? 0).toLocaleString() }) }}</p>
        </div>
        <div class="mg-home-head-actions">
          <button class="mg-tool-btn" type="button" :aria-label="t('refresh')" :title="t('refresh')" @click="refresh"><RefreshCw :size="16" /></button>
        </div>
      </header>

      <section class="mg-home-section">
        <h2>{{ t("quickAccess") }}</h2>
        <div class="mg-home-cards">
          <button v-for="link in quickLinks" :key="link.label" class="mg-home-card" type="button" @click="emit('navigate', link.scope)">
            <span class="mg-home-card-icon"><component :is="link.icon" :size="20" /></span>
            <span class="mg-home-card-copy"><strong>{{ t(link.label) }}</strong></span>
          </button>
        </div>
      </section>

      <section class="mg-home-section">
        <h2>{{ t("folders") }}<span class="mg-home-count">{{ rootFolders.length }}</span></h2>
        <div class="mg-home-cards">
          <button v-for="folder in rootFolders" :key="folder.id" class="mg-home-card mg-home-folder" type="button" @click="emit('navigate', { kind: 'folder', id: folder.id })">
            <span class="mg-home-card-icon mg-home-folder-icon"><Folder :size="19" /></span>
            <span class="mg-home-card-copy"><strong>{{ folder.name }}</strong></span>
          </button>
          <button class="mg-home-card mg-home-dashed" type="button" @click="emit('new-folder', null)"><FolderPlus :size="18" /><span class="mg-home-card-copy"><strong>{{ t("newFolder") }}</strong></span></button>
        </div>
      </section>

      <section class="mg-home-section">
        <h2>{{ t("types") }}</h2>
        <div class="mg-home-cards">
          <button v-for="item in categoryItems" :key="item.category" class="mg-home-card" type="button" @click="emit('navigate', { kind: 'category', category: item.category })">
            <span class="mg-home-card-icon"><component :is="item.icon" :size="20" /></span>
            <span class="mg-home-card-copy"><strong>{{ t(item.label) }}</strong></span>
          </button>
        </div>
      </section>

      <section v-if="store.tags.length" class="mg-home-section">
        <h2>{{ t("tags") }}<span class="mg-home-count">{{ store.tags.length }}</span></h2>
        <div class="mg-home-cards">
          <button v-for="tag in store.tags" :key="tag.id" class="mg-home-card" type="button" @click="emit('navigate', { kind: 'tag', id: tag.id })">
            <span class="mg-home-card-icon"><Tag :size="19" /></span>
            <span class="mg-home-card-copy"><strong>{{ tag.name }}</strong></span>
          </button>
        </div>
      </section>

      <section class="mg-home-section">
        <h2>{{ t("overview") }}</h2>
        <div class="mg-home-overview">
          <div class="mg-home-vault">
            <span class="mg-home-vault-mark" aria-hidden="true"><LockKeyhole :size="21" /></span>
            <div class="mg-home-vault-copy"><strong>{{ store.info?.vaultName ?? t("appName") }}</strong><span>{{ t("managerName") }}</span></div>
          </div>
          <dl class="mg-home-stats">
            <div v-for="stat in stats" :key="stat.label"><dt>{{ stat.label }}</dt><dd>{{ stat.value }}</dd></div>
          </dl>
        </div>
      </section>

      <section class="mg-home-section">
        <h2>{{ t("recentImports") }}</h2>
        <div class="mg-home-recent">
          <button v-for="asset in recent" :key="asset.id" class="mg-home-recent-item" type="button" @click="emit('open-asset', { asset, list: recent })">
            <FileText :size="15" />
            <span class="mg-home-recent-name">{{ asset.name }}</span>
            <span class="mg-home-recent-date">{{ formatDate(asset.importedAt, locale, false) }}</span>
          </button>
          <p v-if="!recent.length" class="mg-home-recent-empty">—</p>
        </div>
      </section>
      </div>
  </main>
</template>