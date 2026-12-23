<script setup lang="ts">
// 自己画准心：点格子上色，按住拖着画
import { computed, ref } from 'vue';
const v = defineModel<string[]>({ required: true });
/** 旧版画板是 30 格。已经画过的按它原来的大小来，不能一改就丢图 */
const N = computed(() => v.value.length || 30), mid = computed(() => N.value >> 1), pen = ref<string | null>(null);
const grid = computed<string[][]>(() => Array.from({ length: N.value }, (_, j) => Array.from({ length: N.value }, (_, i) => (v.value[j]?.[i] === '1' ? '1' : '0'))));
function put(j: number, i: number) { if (pen.value === null) return; const g = grid.value.map(r => [...r]); g[j][i] = pen.value; v.value = g.map(r => r.join('')); }
function down(e: PointerEvent) { const t = cell(e); if (!t) return; (e.currentTarget as Element).setPointerCapture(e.pointerId); pen.value = grid.value[t[0]][t[1]] === '1' ? '0' : '1'; put(...t); }
function cell(e: PointerEvent): [number, number] | null { const r = (e.currentTarget as Element).getBoundingClientRect(), i = Math.floor(((e.clientX - r.left) / r.width) * N.value), j = Math.floor(((e.clientY - r.top) / r.height) * N.value); return i >= 0 && j >= 0 && i < N.value && j < N.value ? [j, i] : null; }
const move = (e: PointerEvent) => { const t = cell(e); if (t) put(...t); };
</script>
<template>
  <div class="draw"><svg :viewBox="`0 0 ${N} ${N}`" role="img" aria-label="准心画板，用鼠标点格子" @pointerdown="down" @pointermove="move" @pointerup="pen = null" @pointercancel="pen = null"><template v-for="(r, j) in grid" :key="j"><rect v-for="(c, i) in r" :key="i" :x="i + 0.04" :y="j + 0.04" width=".92" height=".92" :class="{ on: c === '1', mid: i === mid || j === mid || (N % 2 === 0 && (i === mid - 1 || j === mid - 1)) }" /></template></svg><button class="lnk end" @click="v = []">擦干净</button></div>
</template>
