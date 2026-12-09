<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { Info, TriangleAlert, X } from "@lucide/vue";
import { useManagerI18n } from "../i18n";

const props = withDefaults(defineProps<{
  open: boolean;
  title: string;
  description?: string;
  tone?: "info" | "danger" | "warning";
}>(), { description: "", tone: "info" });
const emit = defineEmits<{ close: [] }>();
const t = useManagerI18n();
const closeLabel = computed(() => t.value("close"));
const dialog = ref<HTMLElement | null>(null);
let previousFocus: HTMLElement | null = null;

function focusable(): HTMLElement[] {
  return [...(dialog.value?.querySelectorAll<HTMLElement>('button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])') ?? [])];
}

function onKeydown(event: KeyboardEvent) {
  if (!props.open) return;
  if (event.key === "Escape") {
    event.preventDefault();
    emit("close");
    return;
  }
  if (event.key !== "Tab") return;
  const items = focusable();
  if (!items.length) { event.preventDefault(); return; }
  const first = items[0];
  const last = items[items.length - 1];
  if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last.focus(); }
  else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first.focus(); }
}

watch(() => props.open, async (open) => {
  if (open) {
    previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    document.addEventListener("keydown", onKeydown);
    await nextTick();
    const target = dialog.value?.querySelector<HTMLElement>("[autofocus], input:not([type='checkbox']), button");
    target?.focus();
  } else {
    document.removeEventListener("keydown", onKeydown);
    previousFocus?.focus();
  }
});

onBeforeUnmount(() => document.removeEventListener("keydown", onKeydown));
</script>

<template>
  <div v-if="open" class="pv-modal-overlay" @mousedown.self="emit('close')">
    <section ref="dialog" class="pv-modal" role="dialog" aria-modal="true" :aria-labelledby="`pv-dialog-${title}`" :aria-describedby="description ? `pv-desc-${title}` : undefined" :data-tone="tone">
      <header class="pv-modal-head">
        <span class="pv-modal-icon" aria-hidden="true"><TriangleAlert v-if="tone !== 'info'" :size="22" /><Info v-else :size="22" /></span>
        <div class="pv-modal-heading">
          <h2 :id="`pv-dialog-${title}`">{{ title }}</h2>
          <p v-if="description" :id="`pv-desc-${title}`">{{ description }}</p>
        </div>
        <button class="pv-icon-button" type="button" :aria-label="closeLabel" @click="emit('close')"><X :size="18" /></button>
      </header>
      <div class="pv-modal-body"><slot /></div>
      <footer v-if="$slots.footer" class="pv-modal-actions"><slot name="footer" /></footer>
    </section>
  </div>
</template>
