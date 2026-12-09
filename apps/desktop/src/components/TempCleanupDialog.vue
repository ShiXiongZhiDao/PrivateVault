<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { AlertTriangle } from "@lucide/vue";
import type { JournalEntry } from "../types/models";

const props = defineProps<{ entries: JournalEntry[] }>();
const emit = defineEmits<{ clean: []; later: [] }>();
const { t } = useI18n();
const shown = computed(() => props.entries.slice(0, 5));
</script>

<template>
  <div class="modal-backdrop">
    <section class="modal" role="dialog" aria-modal="true" :aria-label="t('cleanup.title')">
      <span class="warning"><AlertTriangle :size="26" /></span>
      <h2>{{ t("cleanup.title") }}</h2>
      <p>{{ t("cleanup.description") }}</p>
      <ul><li v-for="entry in shown" :key="entry.path">{{ entry.path }}</li></ul>
      <p v-if="entries.length > 5" class="more">+{{ entries.length - 5 }}</p>
      <div class="actions"><button class="secondary" @click="emit('later')">{{ t("cleanup.later") }}</button><button class="primary" @click="emit('clean')">{{ t("cleanup.clean") }}</button></div>
    </section>
  </div>
</template>

<style scoped>
.modal-backdrop { position: fixed; inset: 0; background: var(--overlay); display: grid; place-items: center; z-index: 20; }
.modal { width: min(520px, calc(100vw - 64px)); background: var(--surface); border: 1px solid var(--line); border-radius: 16px; padding: 28px; box-shadow: 0 20px 70px #0005; }
.warning { color: var(--gold-strong); }
h2 { margin: 14px 0 8px; font-size: 22px; }
p { color: var(--muted); font-size: 13px; line-height: 1.7; }
ul { max-height: 180px; overflow: auto; background: var(--bg); border-radius: 8px; padding: 12px 12px 12px 30px; font-size: 11px; overflow-wrap: anywhere; }
.more { text-align: center; }
.actions { display: flex; justify-content: flex-end; gap: 10px; margin-top: 22px; }
button { min-height: 40px; border-radius: 8px; padding: 0 16px; cursor: pointer; font-size: 12px; }
.secondary { border: 1px solid var(--line); background: transparent; color: var(--ink); }
.primary { border: 1px solid var(--cta-border); background: var(--cta-bg); color: var(--cta-fg); box-shadow: var(--cta-shadow); }
</style>
