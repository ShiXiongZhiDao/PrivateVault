<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import {
  Archive, AudioLines, BookOpen, Clock3, File, FileText, Film, Image, LoaderCircle, Star, Tag,
  TrendingUp, type LucideIcon,
} from "@lucide/vue";
import { managerApi } from "../api";
import { managerLocale, useManagerI18n } from "../i18n";
import { useManagerStore } from "../store/manager";
import { assetCategory, formatBytes, formatDate } from "../utils/assets";
import type { Asset } from "../types";

type Segment = "favorites" | "tagged" | "frequent" | "history";

const store = useManagerStore();
const t = useManagerI18n();
const emit = defineEmits<{ "quick-view": [payload: { asset: Asset; list: Asset[] }] }>();
const locale = computed(() => managerLocale.value === "zh" ? "zh-CN" : "en-US");
const active = ref<Segment>("favorites");
const loading = ref<"favorites" | "tagged" | null>(null);
const favorites = ref<Asset[]>([]);
const tagged = ref<Asset[]>([]);
const totals = ref<{ favorites: number; tagged: number }>({ favorites: 0, tagged: 0 });
const segments: Array<{ id: Segment; label: string; icon: LucideIcon }> = [
  { id: "favorites", label: "favorites", icon: Star },
  { id: "tagged", label: "tagged", icon: Tag },
  { id: "frequent", label: "frequent", icon: TrendingUp },
  { id: "history", label: "history", icon: Clock3 },
];
const frequentList = computed(() => Object.values(store.sessionOpens).sort((left, right) => right.count - left.count).slice(0, 60).map((entry) => entry.asset));
const historyList = computed(() => store.sessionHistory.slice(0, 60).map((entry) => entry.asset));
const counts = computed(() => ({
  favorites: totals.value.favorites,
  tagged: totals.value.tagged,
  frequent: frequentList.value.length,
  history: historyList.value.length,
}));
const rows = computed<Asset[]>(() => {
  if (active.value === "favorites") return favorites.value;
  if (active.value === "tagged") return tagged.value;
  if (active.value === "frequent") return frequentList.value;
  return historyList.value;
});
const emptyKeys: Record<Segment, { title: string; body: string }> = {
  favorites: { title: "dashEmptyFavorites", body: "dashEmptyFavoritesBody" },
  tagged: { title: "dashEmptyTagged", body: "dashEmptyTaggedBody" },
  frequent: { title: "dashEmptyFrequent", body: "dashEmptyFrequentBody" },
  history: { title: "dashEmptyHistory", body: "dashEmptyHistoryBody" },
};
const activeIcon = computed(() => segments.find((segment) => segment.id === active.value)?.icon ?? Star);

function assetIcon(asset: Asset): LucideIcon {
  const category = assetCategory(asset);
  return ({ image: Image, video: Film, comic: BookOpen, novel: FileText, document: FileText, audio: AudioLines, archive: Archive, other: File })[category];
}

async function loadSegment(segment: "favorites" | "tagged") {
  loading.value = segment;
  try {
    const page = await managerApi.listAssets({
      query: "",
      filter: segment === "favorites" ? { favoriteOnly: true } : { taggedOnly: true },
      sort: { field: "importedAt", direction: "desc" },
      offset: 0,
      limit: 200,
    });
    if (segment === "favorites") favorites.value = page.assets;
    else tagged.value = page.assets;
    totals.value = { ...totals.value, [segment]: page.total };
  } catch { /* The store surfaces loaded errors elsewhere; dashboard stays usable. */ }
  finally { if (loading.value === segment) loading.value = null; }
}

watch(active, (segment) => {
  if (segment === "favorites" && !favorites.value.length) void loadSegment("favorites");
  if (segment === "tagged" && !tagged.value.length) void loadSegment("tagged");
});
onMounted(() => {
  void loadSegment("favorites");
  void loadSegment("tagged");
});
</script>

<template>
  <main id="manager-main" class="mg-dash" tabindex="-1">
    <div class="mg-dash-scroll">
      <header class="mg-dash-head">
        <h1>{{ t("dashboard") }}</h1>
        <p>{{ t("dashboardHint") }}</p>
      </header>

      <div class="mg-dash-tabs" role="tablist" :aria-label="t('dashboard')">
        <button v-for="segment in segments" :key="segment.id" type="button" role="tab" :aria-selected="active === segment.id" :class="{ active: active === segment.id }" @click="active = segment.id">
          <component :is="segment.icon" :size="17" /><span>{{ t(segment.label) }}</span><span class="mg-dash-count">{{ counts[segment.id] }}</span>
        </button>
      </div>

      <div class="mg-dash-list">
        <div v-if="loading === active" class="mg-dash-loading" role="status"><LoaderCircle :size="22" class="pv-spin" /></div>
        <div v-else-if="!rows.length" class="mg-dash-empty">
          <component :is="activeIcon" :size="36" />
          <h2>{{ t(emptyKeys[active].title) }}</h2>
          <p>{{ t(emptyKeys[active].body) }}</p>
        </div>
        <template v-else>
          <button v-for="asset in rows" :key="asset.id" class="mg-dash-row" type="button" @click="emit('quick-view', { asset, list: rows })" @dblclick="emit('quick-view', { asset, list: rows })">
            <span class="mg-dash-row-icon"><component :is="assetIcon(asset)" :size="18" /></span>
            <span class="mg-dash-row-name">{{ asset.name }}</span>
            <span class="mg-dash-row-meta">{{ formatBytes(asset.size, locale) }}</span>
            <span class="mg-dash-row-meta">{{ formatDate(asset.importedAt, locale, false) }}</span>
          </button>
        </template>
      </div>
    </div>
  </main>
</template>