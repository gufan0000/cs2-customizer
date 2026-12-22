<script setup lang="ts" generic="T extends string | number | boolean">
const v = defineModel<T>({ required: true });
defineProps<{ options: readonly (readonly [T, string])[]; label: string }>();
const emit = defineEmits<{ done: [] }>();
</script>
<template><div class="seg" role="group" :aria-label="label"><button v-for="[k, t] in options" :key="String(k)" :aria-pressed="v === k" @click="v = k; emit('done')">{{ t }}</button></div></template>
