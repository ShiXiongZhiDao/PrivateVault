<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { AlertTriangle } from "@lucide/vue";
import type { KdfParams } from "../types/models";

const props = defineProps<{ params: KdfParams; action: "decrypt" | "verify" }>();
const emit = defineEmits<{ confirm: []; cancel: [] }>();
const { t } = useI18n();
const dialog = ref<HTMLElement | null>(null);
let previousFocus: HTMLElement | null = null;
const estimate = computed(() => {
  const value = 0.167 * (props.params.memoryKib / 65_536) * (props.params.iterations / 3);
  return value < 1 ? t("kdf.lessThanSecond") : t("kdf.aboutSeconds", { seconds: value.toFixed(1) });
});

function onKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.preventDefault();
    emit("cancel");
    return;
  }
  if (event.key !== "Tab") return;
  const buttons = [...(dialog.value?.querySelectorAll<HTMLButtonElement>("button") ?? [])];
  const first = buttons[0];
  const last = buttons[buttons.length - 1];
  if (!first || !last) return;
  if (event.shiftKey && document.activeElement === first) {
    event.preventDefault();
    last.focus();
  } else if (!event.shiftKey && document.activeElement === last) {
    event.preventDefault();
    first.focus();
  }
}

onMounted(async () => {
  previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  await nextTick();
  dialog.value?.querySelector<HTMLButtonElement>(".primary")?.focus();
});
onBeforeUnmount(() => {
  if (previousFocus?.isConnected) previousFocus.focus();
});
</script>

<template>
  <div class="modal-backdrop">
    <section ref="dialog" class="modal" role="dialog" aria-modal="true" :aria-label="t('kdf.title')" @keydown="onKeydown">
      <span class="warning"><AlertTriangle :size="26" /></span>
      <h2>{{ t("kdf.title") }}</h2>
      <p>{{ t("kdf.description") }}</p>
      <dl>
        <div><dt>{{ t("kdf.memory") }}</dt><dd>{{ (params.memoryKib / 1024).toFixed(0) }} MiB</dd></div>
        <div><dt>{{ t("kdf.iterations") }}</dt><dd>{{ params.iterations }}</dd></div>
        <div><dt>{{ t("kdf.parallelism") }}</dt><dd>{{ params.parallelism }}</dd></div>
        <div><dt>{{ t("kdf.estimate") }}</dt><dd>{{ estimate }}</dd></div>
      </dl>
      <div class="actions">
        <button class="secondary" @click="emit('cancel')">{{ t("common.cancel") }}</button>
        <button class="primary" @click="emit('confirm')">{{ t(`kdf.confirm.${action}`) }}</button>
      </div>
    </section>
  </div>
</template>

<style scoped>
.modal-backdrop { position: fixed; inset: 0; background: var(--overlay); display: grid; place-items: center; z-index: 30; }
.modal { width: min(500px, calc(100vw - 64px)); background: var(--surface); border: 1px solid var(--line); border-radius: 16px; padding: 28px; box-shadow: 0 20px 70px #0005; }
.warning { color: var(--gold-strong); }
h2 { margin: 14px 0 8px; font-size: 22px; }
p { color: var(--muted); font-size: 13px; line-height: 1.7; }
dl { margin: 20px 0; border-top: 1px solid var(--line); }
dl div { display: flex; justify-content: space-between; gap: 12px; padding: 11px 0; border-bottom: 1px solid var(--line); font-size: 12px; }
dt { color: var(--muted); }
dd { margin: 0; font-weight: 650; text-align: right; }
.actions { display: flex; justify-content: flex-end; gap: 10px; margin-top: 22px; }
button { min-height: 40px; border-radius: 8px; padding: 0 16px; cursor: pointer; font-size: 12px; }
.secondary { border: 1px solid var(--line); background: transparent; color: var(--ink); }
.primary { border: 1px solid var(--cta-border); background: var(--cta-bg); color: var(--cta-fg); box-shadow: var(--cta-shadow); }
</style>
