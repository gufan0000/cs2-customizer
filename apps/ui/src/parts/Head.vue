<script setup lang="ts">
import { computed } from 'vue';
import { FN, type FnId } from '../catalog';
import { isOn, setOn } from '../fnswitch';
import type { Trouble } from '../gen/Trouble';
import { status } from '../store';
import Sw from './Sw.vue';
const p = defineProps<{ fn: FnId }>();
const f = computed(() => FN[p.fn]);
/** 开着却没办成的事，说在用得着它的那一页 */
const BAD: Record<Trouble, [FnId[], string]> = {
  gameFiles: [['hud', 'crosshair', 'view', 'magnifier'], '刚才的改动没能写进游戏的文件夹，游戏里还是旧的。软件会自己再试。一直这样，就在「设置 → 检查问题」里点「重新装」。'],
  keys: [['magnifier', 'utility', 'board', 'view'], '软件现在收不到按键，按了不会有反应。把软件退出再打开试试。'],
  duck: [['gun'], '游戏原声压不下去，会和你选的枪声叠在一起。把 CS2 关掉重开一次试试。'],
};
const SCREEN: FnId[] = ['effects', 'icon', 'crosshair', 'flash', 'magnifier', 'utility'];
const full = computed(() => status.exclusiveFullscreen && SCREEN.includes(p.fn) && isOn(p.fn));
const bad = computed(() => (isOn(p.fn) ? (status.troubles ?? []).filter(t => BAD[t][0].includes(p.fn)).map(t => BAD[t][1]) : []));
</script>
<template><div class="hd"><h1>{{ f.name }}</h1><Sw :model-value="isOn(fn)" :label="f.name" @update:model-value="setOn(fn, $event)" /><p>{{ f.say }}</p></div><p v-for="t in bad" :key="t" class="note no" role="alert">{{ t }}</p><p v-if="full" class="note no" role="alert">CS2 现在设的是「全屏」，这里的画面会被它盖住。在 CS2 的视频设置里，把显示模式改成「无边框窗口化」。</p></template>
