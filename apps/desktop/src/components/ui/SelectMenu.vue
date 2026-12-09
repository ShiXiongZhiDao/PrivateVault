<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Check, ChevronDown } from "@lucide/vue";

export type UiSelectValue = string | number | null;
export interface UiSelectOption {
  value: UiSelectValue;
  label: string;
  disabled?: boolean;
}

const props = defineProps<{
  modelValue: UiSelectValue;
  options: UiSelectOption[];
  disabled?: boolean;
  ariaLabel?: string;
}>();
const emit = defineEmits<{ "update:modelValue": [value: UiSelectValue] }>();

const open = ref(false);
const active = ref(0);
const trigger = ref<HTMLElement | null>(null);
const menu = ref<HTMLElement | null>(null);
const rect = ref({ left: 0, top: 0, bottom: 0, width: 0, up: false });
const current = computed(() => props.options.find((option) => option.value === props.modelValue) ?? props.options[0]);

function toggle() {
  if (props.disabled) return;
  open.value = !open.value;
}
watch(open, async (isOpen) => {
  if (!isOpen) return;
  active.value = Math.max(0, props.options.findIndex((option) => option.value === props.modelValue));
  await nextTick();
  updatePosition();
  menu.value?.focus();
});
function updatePosition() {
  const element = trigger.value;
  if (!element) return;
  const bounds = element.getBoundingClientRect();
  const estimated = Math.min(340, 10 + props.options.length * 32);
  const up = bounds.bottom + 4 + estimated > window.innerHeight && bounds.top > estimated + 4;
  rect.value = { left: bounds.left, top: up ? bounds.top - 4 : bounds.bottom + 4, bottom: window.innerHeight - (bounds.top - 4), width: bounds.width, up };
}
function choose(option: UiSelectOption | undefined) {
  if (!option || option.disabled) return;
  emit("update:modelValue", option.value);
  open.value = false;
}
function move(delta: number) {
  const count = props.options.length;
  active.value = (active.value + delta + count) % count;
}
function onTriggerKey(event: KeyboardEvent) {
  if (["ArrowDown", "ArrowUp", "Enter", " "].includes(event.key)) {
    event.preventDefault();
    open.value = true;
  }
}
function onMenuKey(event: KeyboardEvent) {
  if (event.key === "Escape") { open.value = false; event.preventDefault(); event.stopPropagation(); }
  else if (event.key === "ArrowDown") { event.preventDefault(); move(1); }
  else if (event.key === "ArrowUp") { event.preventDefault(); move(-1); }
  else if (event.key === "Enter") { event.preventDefault(); choose(props.options[active.value]); }
}
function onWindowPointerDown(event: PointerEvent) {
  const target = event.target as Node;
  if (trigger.value?.contains(target) || menu.value?.contains(target)) return;
  open.value = false;
}
onMounted(() => {
  window.addEventListener("pointerdown", onWindowPointerDown, true);
  window.addEventListener("resize", updatePosition);
  window.addEventListener("scroll", updatePosition, true);
});
onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", onWindowPointerDown, true);
  window.removeEventListener("resize", updatePosition);
  window.removeEventListener("scroll", updatePosition, true);
});
</script>

<template>
  <div class="ui-select">
    <button ref="trigger" type="button" class="ui-select-trigger" :disabled="disabled" :aria-label="ariaLabel" :aria-expanded="open" @click="toggle" @keydown="onTriggerKey">
      <span>{{ current?.label ?? "" }}</span>
      <ChevronDown :size="16" class="ui-select-chevron" />
    </button>
    <Teleport to="body">
      <ul v-if="open" ref="menu" class="ui-select-content" :class="{ 'is-up': rect.up }" role="listbox" tabindex="-1" :style="{ left: `${rect.left}px`, top: rect.up ? 'auto' : `${rect.top}px`, bottom: rect.up ? `${rect.bottom}px` : 'auto', minWidth: `${rect.width}px` }" @keydown="onMenuKey">
        <li v-for="(option, index) in options" :key="String(option.value)" role="option" :aria-selected="option.value === modelValue" class="ui-select-item" :class="{ 'is-active': index === active, 'is-selected': option.value === modelValue, 'is-disabled': option.disabled }" @mouseenter="active = index" @mousedown.prevent="choose(option)">
          <span>{{ option.label }}</span>
          <span v-if="option.value === modelValue" class="ui-select-check"><Check :size="14" /></span>
        </li>
      </ul>
    </Teleport>
  </div>
</template>