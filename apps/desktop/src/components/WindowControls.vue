<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Minus, Square, X } from "@lucide/vue";

defineProps<{ labels: { minimize: string; maximize: string; restore: string; close: string } }>();

const maximized = ref(false);
let unlisten: (() => void) | undefined;
const isTauri = "__TAURI_INTERNALS__" in window;

async function sync() {
  if (!isTauri) return;
  try {
    maximized.value = await getCurrentWindow().isMaximized();
    document.documentElement.classList.toggle("is-maximized", maximized.value);
  } catch { /* missing capability */ }
}
async function minimize() {
  if (isTauri) await getCurrentWindow().minimize().catch(() => undefined);
}
async function toggleMaximize() {
  if (!isTauri) return;
  await getCurrentWindow().toggleMaximize().catch(() => undefined);
  await sync();
}
async function close() {
  if (isTauri) await getCurrentWindow().close().catch(() => undefined);
}

onMounted(async () => {
  await sync();
  if (!isTauri) return;
  const stop = await getCurrentWindow().onResized(() => void sync()).catch(() => undefined);
  unlisten = stop;
});
onBeforeUnmount(() => unlisten?.());
</script>

<template>
  <div class="window-controls">
    <button type="button" class="window-control" :aria-label="labels.minimize" :title="labels.minimize" @click="minimize"><Minus :size="16" /></button>
    <button type="button" class="window-control" :aria-label="maximized ? labels.restore : labels.maximize" :title="maximized ? labels.restore : labels.maximize" @click="toggleMaximize"><Square :size="14" /></button>
    <button type="button" class="window-control window-control-close" :aria-label="labels.close" :title="labels.close" @click="close"><X :size="18" /></button>
  </div>
</template>