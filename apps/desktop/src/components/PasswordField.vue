<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { Eye, EyeOff } from "@lucide/vue";

const { t } = useI18n();

const props = withDefaults(defineProps<{ modelValue: string; label: string; autocomplete?: string; disabled?: boolean }>(), {
  autocomplete: "new-password", disabled: false,
});
const emit = defineEmits<{ "update:modelValue": [value: string] }>();
const visible = ref(false);
</script>

<template>
  <label class="field">
    <span class="field-label">{{ props.label }}</span>
    <span class="input-wrap">
      <input :type="visible ? 'text' : 'password'" :value="modelValue" :autocomplete="autocomplete" :disabled="disabled" @input="emit('update:modelValue', ($event.target as HTMLInputElement).value)" />
      <button class="icon-button" type="button" :aria-label="visible ? t('common.hidePassword') : t('common.showPassword')" @click="visible = !visible">
        <EyeOff v-if="visible" :size="17" /><Eye v-else :size="17" />
      </button>
    </span>
  </label>
</template>

<style scoped>
.field { display: grid; gap: 8px; min-width: 0; }
.field-label { font-size: 11px; font-weight: 650; }
.input-wrap { min-height: 40px; border: 1px solid var(--line); border-radius: 8px; background: var(--bg); display: flex; align-items: center; padding: 0 11px; }
.input-wrap:focus-within { border-color: var(--focus); box-shadow: 0 0 0 2px color-mix(in srgb, var(--focus) 20%, transparent); }
.input-wrap input { min-width: 0; flex: 1; border: 0; outline: 0; background: transparent; color: var(--ink); font-size: 12px; }
.icon-button { border: 0; background: transparent; padding: 5px; display: grid; place-items: center; color: var(--muted); cursor: pointer; }
</style>
