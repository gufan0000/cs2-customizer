<script setup lang="ts">
// 特效缩略图或图标徽章，用同一套画法定格
import { onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { EFFECTS } from '../fx';
import { onSheet } from '../icons';
import { effectAt, fx } from '../stage';
import { s } from '../store';
const p = defineProps<{ effect?: string; icon?: string; w: number; h: number }>();
const el = ref<HTMLCanvasElement>();
function draw() {
  if (!el.value || !fx?.ready) return;
  if (p.icon !== undefined) fx.badge(el.value, 5, p.icon, effectAt());
  else fx.thumb(EFFECTS.findIndex(e => e.key === p.effect), el.value);
}
let off = () => {};
onMounted(() => { draw(); addEventListener('stage-ready', draw); if (p.icon !== undefined) { const f = onSheet(draw); off = () => void f(); void document.fonts?.ready.then(draw); } });
onBeforeUnmount(() => { off(); removeEventListener('stage-ready', draw); });
watch(() => (p.icon !== undefined ? s.effects.preset : p.effect), draw);
</script>
<template><canvas ref="el" :width="w" :height="h" aria-hidden="true"></canvas></template>
