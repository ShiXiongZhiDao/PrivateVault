<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { ArrowLeft, ArrowRight, X } from "@lucide/vue";
import ReaderView from "./ReaderView.vue";
import { managerApi } from "../api";
import { useManagerI18n } from "../i18n";
import { readerKind } from "../utils/assets";
import type { Asset, ReaderTicket } from "../types";

const props = defineProps<{ asset: Asset; canPrev?: boolean; canNext?: boolean }>();
const emit = defineEmits<{ close: []; prev: []; next: [] }>();
const t = useManagerI18n();
const ticket = ref<ReaderTicket | null>(null);
let token: string | null = null;

function closeTicket() {
  if (token) void managerApi.closeAssetReader(token).catch(() => undefined);
  token = null;
  ticket.value = null;
}
async function loadTicket(asset: Asset) {
  closeTicket();
  if (readerKind(asset) === "video") return;
  try {
    const opened = await managerApi.openAssetReader(asset.id);
    ticket.value = opened;
    token = opened.token;
  } catch {
    ticket.value = null;
  }
}
watch(() => props.asset.id, () => void loadTicket(props.asset), { immediate: true });
onBeforeUnmount(closeTicket);

function onKey(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.preventDefault();
    emit("close");
  }
}
onMounted(() => window.addEventListener("keydown", onKey));
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));

function stepAsset(delta: number) {
  if (delta > 0) emit("next");
  else emit("prev");
}
</script>

<template>
  <div class="mg-quickview" role="dialog" aria-modal="true" :aria-label="t('preview')" @click.self="emit('close')">
    <div class="mg-quickview-panel">
      <header class="mg-quickview-head">
        <strong :title="asset.name">{{ asset.name }}</strong>
        <span class="mg-quickview-actions">
          <button type="button" :aria-label="t('previousAsset')" :title="t('previousAsset')" :disabled="canPrev === false" @click="emit('prev')"><ArrowLeft :size="15" /></button>
          <button type="button" :aria-label="t('nextAsset')" :title="t('nextAsset')" :disabled="canNext === false" @click="emit('next')"><ArrowRight :size="15" /></button>
          <button type="button" :aria-label="t('close')" :title="t('close')" @click="emit('close')"><X :size="15" /></button>
        </span>
      </header>
      <div class="mg-quickview-body"><ReaderView :asset="asset" preview :preview-ticket="ticket" :can-step-prev="canPrev" :can-step-next="canNext" @close="emit('close')" @step="stepAsset" /></div>
    </div>
  </div>
</template>