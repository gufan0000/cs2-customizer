<script setup lang="ts">
// 左边的功能表：每一页都在同一个位置，开关直接在旁边
import { reactive } from 'vue';
import { DIR, FN, type FnId } from './catalog';
import { isOn, setOn } from './fnswitch';
import { go, ui } from './store';
import Sw from './parts/Sw.vue';
const tip = reactive({ on: false, text: '', x: 0, y: 0 });
function show(e: Event, id: FnId) {
  if (innerWidth <= 760 || ui.page === id) return void (tip.on = false);
  const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
  Object.assign(tip, { on: true, text: FN[id].say, x: r.right + 10, y: r.top + r.height / 2 });
}
function move(e: KeyboardEvent) {
  if (!/^Arrow(Up|Down)$/.test(e.key)) return;
  e.preventDefault();
  const all = [...document.querySelectorAll<HTMLElement>('#dir .it')], n = all.indexOf((e.target as HTMLElement).closest('.it')!), d = e.key === 'ArrowDown' ? 1 : all.length - 1;
  (all[(n + d) % all.length].firstElementChild as HTMLElement).focus();
}
</script>
<template>
  <nav id="dir" aria-label="全部功能" @keydown="move" @pointerleave="tip.on = false" @focusout="tip.on = false">
    <template v-for="[g, l] in DIR" :key="g"><h2>{{ g }}</h2><div v-for="id in l" :key="id" class="it" :class="{ on: isOn(id), cur: ui.page === id }" @pointerenter="show($event, id)" @focusin="show($event, id)"><button :aria-current="ui.page === id ? 'page' : undefined" @click="go(id); tip.on = false">{{ FN[id].name }}</button><Sw :model-value="isOn(id)" :label="FN[id].name" @update:model-value="setOn(id, $event)" /></div></template>
  </nav>
  <div id="tip" :class="{ on: tip.on }" :style="{ left: tip.x + 'px', top: tip.y + 'px' }" aria-hidden="true">{{ tip.text }}</div>
</template>
