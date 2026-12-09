<script setup lang="ts">
import { computed, nextTick, onMounted, ref } from "vue";
import { Search } from "@lucide/vue";
import { useManagerI18n } from "../i18n";
import type { PaletteCommand } from "../menu";

const props = defineProps<{ commands: PaletteCommand[] }>();
const emit = defineEmits<{ close: [] }>();
const t = useManagerI18n();
const query = ref("");
const active = ref(0);
const input = ref<HTMLInputElement | null>(null);
const filtered = computed(() => {
  const value = query.value.trim().toLowerCase();
  if (!value) return props.commands;
  return props.commands.filter((command) => command.label.toLowerCase().includes(value) || (command.hint ?? "").toLowerCase().includes(value));
});

function move(delta: number) {
  active.value = Math.max(0, Math.min(filtered.value.length - 1, active.value + delta));
}
function run(command?: PaletteCommand) {
  const target = command ?? filtered.value[active.value];
  if (!target) return;
  emit("close");
  target.run();
}

onMounted(() => { void nextTick(() => input.value?.focus()); });
</script>

<template>
  <div class="mg-palette-overlay" @click.self="emit('close')" @keydown.esc.prevent="emit('close')">
    <div class="mg-palette" role="dialog" aria-modal="true" :aria-label="t('commandPalette')">
      <header class="mg-palette-input">
        <Search :size="15" />
        <input ref="input" v-model="query" :placeholder="t('commandPlaceholder')" autocomplete="off" @keydown.down.prevent="move(1)" @keydown.up.prevent="move(-1)" @keydown.enter.prevent="run()" />
        <kbd>Esc</kbd>
      </header>
      <ul role="listbox">
        <li v-for="(command, index) in filtered" :key="command.id" role="option" :class="{ active: index === active }" :aria-selected="index === active" @mouseenter="active = index" @click="run(command)">
          <component :is="command.icon" v-if="command.icon" :size="15" />
          <span>{{ command.label }}</span>
          <small v-if="command.hint">{{ command.hint }}</small>
        </li>
        <li v-if="!filtered.length" class="mg-palette-empty">{{ t("noCommands") }}</li>
      </ul>
    </div>
  </div>
</template>