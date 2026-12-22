<script setup lang="ts">
// 自己画准心：点格子上色，按住拖着画
import { computed, ref } from 'vue';
const v = defineModel<string[]>({ required: true });
const N = 15, pen = ref<string | null>(null);
const grid = computed<string[][]>(() => Array.from({ length: N }, (_, j) => Array.from({ length: N }, (_, i) => (v.value[j]?.[i] === '1' ? '1' : '0'))));
function put(j: number, i: number) { if (pen.value === null) return; const g = grid.value.map(r => [...r]); g[j][i] = pen.value; v.value = g.map(r => r.join('')); }
function down(e: PointerEvent) { const t = cell(e); if (!t) return; (e.currentTarget as Element).setPointerCapture(e.pointerId); pen.value = grid.value[t[0]][t[1]] === '1' ? '0' : '1'; put(...t); }
function cell(e: PointerEvent): [number, number] | null { const r = (e.currentTarget as Element).getBoundingClientRect(), i = Math.floor(((e.clientX - r.left) / r.width) * N), j = Math.floor(((e.clientY - r.top) / r.height) * N); return i >= 0 && j >= 0 && i < N && j < N ? [j, i] : null; }
const move = (e: PointerEvent) => { const t = cell(e); if (t) put(...t); };
</script>
<template>
  <div class="draw"><svg :viewBox="`0 0 ${N} ${N}`" role="img" aria-label="准心画板，用鼠标点格子" @pointerdown="down" @pointermove="move" @pointerup="pen = null" @pointercancel="pen = null"><template v-for="(r, j) in grid" :key="j"><rect v-for="(c, i) in r" :key="i" :x="i + 0.04" :y="j + 0.04" width=".92" height=".92" :class="{ on: c === '1', mid: i === 7 || j === 7 }" /></template></svg><button class="lnk end" @click="v = []">擦干净</button></div>
</template>
