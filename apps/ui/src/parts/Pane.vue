<script setup lang="ts">
// 画面类页面右边的设置栏。reset：恢复这一项的默认值，开关不动
import type { FnId } from '../catalog';
import { DEFAULTS } from '../defaults';
import { edit, s } from '../store';
import Head from './Head.vue';
const p = defineProps<{ fn: FnId; part?: 'effects' | 'killIcon' | 'crosshair' | 'flash' | 'hud' | 'magnifier' }>();
const reset = () => edit(() => { const k = p.part!; Object.assign(s[k], structuredClone(DEFAULTS[k]), { on: s[k].on }); }, '这一项恢复默认了');
</script>
<template><div class="look"><section class="pane"><Head :fn="fn" /><slot /><button v-if="part" class="lnk end" @click="reset">这一项恢复默认</button></section></div></template>
