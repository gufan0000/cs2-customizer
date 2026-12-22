<script setup lang="ts">
import { HUD_COLORS } from '../catalog';
const v = defineModel<number>({ required: true });
defineProps<{ label: string }>();
</script>
<template><div class="dots hudc" role="group" :aria-label="label"><button v-for="([n, c], i) in HUD_COLORS" :key="i" :aria-label="n" :title="n" :aria-pressed="v === i" :style="{ background: c }" @click="v = i"></button></div></template>
