<script setup lang="ts">
import { onBeforeUnmount, onMounted } from "vue";
import type { MenuEntry } from "../menu";

defineProps<{ x: number; y: number; items: MenuEntry[] }>();
const emit = defineEmits<{ select: [id: string]; close: [] }>();

function onPointerDown(event: PointerEvent) {
  const target = event.target as HTMLElement;
  if (!target.closest(".mg-menu")) emit("close");
}
function onKey(event: KeyboardEvent) { if (event.key === "Escape") emit("close"); }
onMounted(() => {
  window.addEventListener("pointerdown", onPointerDown, true);
  window.addEventListener("keydown", onKey);
});
onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", onPointerDown, true);
  window.removeEventListener("keydown", onKey);
});
</script>

<template>
  <div class="mg-menu" role="menu" :style="{ left: `${x}px`, top: `${y}px` }">
    <template v-for="entry in items" :key="entry.id">
      <hr v-if="entry.divider" />
      <button type="button" role="menuitem" :class="{ danger: entry.danger }" :disabled="entry.disabled" @click="emit('select', entry.id); emit('close')">
        <component :is="entry.icon" v-if="entry.icon" :size="14" /><span>{{ entry.label }}</span>
      </button>
    </template>
  </div>
</template>