<script setup lang="ts">
// 一块小屏幕，拖里面的方块摆位置。数都是占屏幕的比例；x、y 是方块的中心
import { ref } from 'vue';
const x = defineModel<number>('x', { required: true }), y = defineModel<number>('y', { required: true });
defineProps<{ w: number; h: number; label: string }>();
const emit = defineEmits<{ done: [] }>();
const on = ref(false);
function move(e: PointerEvent) {
  if (!on.value) return;
  const r = (e.currentTarget as Element).getBoundingClientRect(), at = (v: number) => { const n = Math.min(1, Math.max(0, v)); return Math.abs(n - 0.5) < 0.02 ? 0.5 : n; };
  x.value = at((e.clientX - r.left) / r.width);
  y.value = at((e.clientY - r.top) / r.height);
}
function down(e: PointerEvent) { (e.currentTarget as Element).setPointerCapture(e.pointerId); on.value = true; move(e); }
const up = () => { if (on.value) { on.value = false; emit('done'); } };
</script>
<template><div class="place" :class="{ on }" role="img" :aria-label="label" :title="label" @pointerdown="down" @pointermove="move" @pointerup="up" @pointercancel="up"><i :style="{ width: w * 100 + '%', height: h * 100 + '%', left: x * 100 + '%', top: y * 100 + '%' }"></i></div></template>
