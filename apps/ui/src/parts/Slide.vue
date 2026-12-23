<script setup lang="ts">
import { computed, useId } from 'vue';
const v = defineModel<number>({ required: true });
/** times：界面上的数 = 设置里的数 × times。zero：是 0 的时候换成这句话 */
const p = withDefaults(defineProps<{ name: string; min: number; max: number; step?: number; times?: number; unit?: string; zero?: string; off?: boolean }>(), { step: 1, times: 1, unit: '' });
const emit = defineEmits<{ done: [] }>();
const id = useId(), round = (n: number) => Math.round(n * 1000) / 1000;
const shown = computed(() => round(v.value * p.times));
const text = computed(() => (p.zero && !shown.value ? p.zero : shown.value + p.unit));
const at = computed(() => Math.min(100, Math.max(0, ((shown.value - p.min) / (p.max - p.min)) * 100)));
const put = (e: Event) => (v.value = round(+(e.target as HTMLInputElement).value / p.times));
</script>
<template>
  <label class="sl" :for="id"><span>{{ name }}</span><input :id="id" type="range" :min="min" :max="max" :step="step" :value="shown" :disabled="off" :aria-valuetext="text" :style="{ '--p': at + '%' }" @input="put" @change="emit('done')" /><output :class="{ word: zero && !shown }">{{ text }}</output></label>
</template>
