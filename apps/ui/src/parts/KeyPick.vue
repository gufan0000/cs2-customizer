<script setup lang="ts">
// 点一下，然后按想用的键。记成和核心一致的小写名字：mouse2、f5、ctrl+1
import { computed, onBeforeUnmount, ref } from 'vue';
import { gameUse, keyName, readKey, readMouse, usedBy } from '../keys';
const v = defineModel<string | null>({ required: true });
/** shared：就是要和游戏用同一个键，不用提醒 */
const p = defineProps<{ label: string; clear?: boolean; shared?: boolean }>();
const wait = ref(false);
const clash = computed(() => usedBy(v.value).filter(n => n !== p.label));
const game = computed(() => (clash.value.length || p.shared ? null : gameUse(v.value)));
const stop = () => { wait.value = false; for (const t of ['keydown', 'pointerdown', 'contextmenu', 'click', 'auxclick']) removeEventListener(t, on, true); };
function on(e: Event) {
  e.preventDefault();
  e.stopImmediatePropagation();
  if (e instanceof KeyboardEvent) {
    if (e.key === 'Escape') return stop();
    const k = readKey(e);
    if (k) { v.value = k; stop(); }
  } else if (e.type === 'pointerdown') { v.value = readMouse(e as PointerEvent); setTimeout(stop, 350); wait.value = false; }
}
function start() {
  wait.value = true;
  for (const t of ['keydown', 'pointerdown', 'contextmenu', 'click', 'auxclick']) addEventListener(t, on, true);
}
onBeforeUnmount(stop);
</script>
<template>
  <span class="kp" :class="{ bad: clash.length || game }"><small v-if="clash.length" class="clash">和「{{ clash[0] }}」用了同一个键</small><small v-else-if="game" class="clash">游戏里按它会{{ game }}，两边会一起动</small><button class="key" :class="{ warn: clash.length, wait }" :aria-label="`${label}：${wait ? '等你按键' : keyName(v)}，点一下更换`" @click="start">{{ wait ? '按一个键，Esc 取消' : keyName(v) }}</button><button v-if="clear && v" class="ic sm" :aria-label="`${label}：不用按键`" title="不用按键" @click="v = null">×</button></span>
</template>
