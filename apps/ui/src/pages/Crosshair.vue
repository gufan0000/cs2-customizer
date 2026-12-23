<script setup lang="ts">
import { computed, ref } from 'vue';
import type { Crosshair } from '../gen/Crosshair';
import type { SharedCrosshair } from '../gen/SharedCrosshair';
import type { CrosshairKill } from '../gen/CrosshairKill';
import type { CrosshairMotion } from '../gen/CrosshairMotion';
import { call, choose, chooseSave } from '../core';
import { crossSvg } from '../cross';
import { edit, flush, s, toast } from '../store';
import Dots from '../parts/Dots.vue';
import Draw from '../parts/Draw.vue';
import KeyPick from '../parts/KeyPick.vue';
import More from '../parts/More.vue';
import Pane from '../parts/Pane.vue';
import Row from '../parts/Row.vue';
import Slide from '../parts/Slide.vue';
import Sw from '../parts/Sw.vue';
type P = Partial<Crosshair>;
const READY: [string, P][] = [['经典十字', { shape: 'cross', size: 9, gap: 4, thickness: 2, dot: false }], ['小十字', { shape: 'cross', size: 5, gap: 2, thickness: 2, dot: false }], ['大十字', { shape: 'cross', size: 18, gap: 7, thickness: 3, dot: false }], ['十字加点', { shape: 'cross', size: 9, gap: 6, thickness: 2, dot: true }], ['T 形', { shape: 't', size: 10, gap: 4, thickness: 2, dot: false }], ['圆环', { shape: 'circle', size: 13, thickness: 2, dot: true }], ['一个点', { shape: 'dot', thickness: 6 }]];
const MOTION: [CrosshairMotion, string][] = [['none', '不动'], ['breathing', '呼吸'], ['pulse', '脉冲'], ['color', '变色'], ['rotate', '旋转'], ['wave', '扩散'], ['bounce', '弹跳'], ['blink', '闪烁'], ['shake', '抖动']];
const KILL: [CrosshairKill, string][] = [['none', '没有'], ['xOverlay', '十字星辉'], ['xFlash', 'X 形闪烁'], ['pulse', '脉冲'], ['multiPulse', '多重脉冲'], ['explosion', '爆炸'], ['shatter', '破碎重组'], ['rainbowWave', '彩虹冲击波'], ['neonWave', '霓虹扩散'], ['rotate', '旋转'], ['shake', '抖动']];
const x = computed(() => s.crosshair);
const is = (v: P) => Object.entries(v).every(([k, a]) => s.crosshair[k as keyof Crosshair] === a);
const use = (v: P) => edit(() => Object.assign(s.crosshair, v, { on: true }));
/** 分享码里有、我们画不出来的 */
const notes = ref<string[]>([]);
/** 剪贴板读不到或不是分享码时，让用户自己填 */
const typing = ref(false), code = ref('');
async function paste(own = '') {
  const t = own.trim() || (await navigator.clipboard.readText().catch(() => '')).trim();
  try { await flush(); const r = await call<SharedCrosshair>({ cmd: 'readCrosshair', code: t }); notes.value = r.notes; edit(() => Object.assign(s.crosshair, r.crosshair, { on: true }), '换成分享码里的准心了'); typing.value = false; code.value = ''; } catch (e) { typing.value = true; toast(typeof e === 'string' ? e : '剪贴板里不是准心分享码。先在游戏或网页上复制，再点这里'); }
}
async function share() {
  try { await navigator.clipboard.writeText(await call<string>({ cmd: 'shareCrosshair' })); toast('分享码已复制，可以发给朋友'); } catch (e) { toast(typeof e === 'string' ? e : '没复制成，再点一次'); }
}
async function load() { const [path] = await choose(); if (path) try { await flush(); const c = await call<Crosshair>({ cmd: 'importCrosshair', path }); edit(() => Object.assign(s.crosshair, c, { on: true }), '换成文件里的准心了'); } catch (e) { toast(typeof e === 'string' ? e : '这个文件不是准心'); } }
async function save() { await flush(); const path = await chooseSave('我的准心.xchr'); if (path) try { await call({ cmd: 'exportCrosshair', path }); toast('存好了，自己画的准心也在里面'); } catch (e) { toast(typeof e === 'string' ? e : '没存成'); } }
</script>
<template>
  <Pane fn="crosshair" part="crosshair">
    <span>挑一个现成的</span>
    <div class="crs"><button v-for="[n, v] in READY" :key="n" :aria-pressed="is(v)" @click="use(v)"><svg viewBox="-32 -32 64 64" aria-hidden="true" v-html="crossSvg({ ...x, ...v, opacity: 1 })"></svg>{{ n }}</button><button :aria-pressed="x.shape === 'custom'" @click="use({ shape: 'custom' })"><svg viewBox="-32 -32 64 64" aria-hidden="true"><path d="M-14 12l3-10L6-15l7 7-17 17z" fill="none" stroke="currentColor" stroke-width="3" /></svg>自己画</button></div>
    <Draw v-if="x.shape === 'custom'" v-model="s.crosshair.custom" /><p v-if="x.shape === 'custom' && !x.dot && !x.custom.some(r => r.includes('1'))" class="note no">现在是空的，游戏里什么都看不到。点几个格子画出你的准心。</p>
    <Row name="颜色"><Dots v-model="s.crosshair.color" label="准心颜色" /></Row>
    <Slide v-if="x.shape !== 'custom' && x.shape !== 'dot'" v-model="s.crosshair.size" name="大小" :min="1" :max="60" /><Slide v-else v-model="s.crosshair.thickness" name="大小" :min="1" :max="20" />
    <div class="bar"><button class="btn" @click="paste()">贴分享码</button><button class="btn" @click="share">复制分享码</button></div>
    <form v-if="typing" class="bar" @submit.prevent="paste(code)"><input v-model="code" class="txt wide" type="text" maxlength="80" placeholder="CSGO-…" aria-label="准心分享码" /><button class="btn" :disabled="!code.trim()">用这个</button></form><div class="bar"><button class="lnk end" @click="load">打开准心文件</button><button class="lnk end" @click="save">存成准心文件</button></div>
    <div v-if="notes.length" class="note" role="status"><p v-for="n in notes" :key="n">{{ n }}</p></div>
    <More>
      <Slide v-if="x.shape === 'cross' || x.shape === 't'" v-model="s.crosshair.gap" name="中间空隙" :min="-10" :max="40" /><Slide v-if="x.shape !== 'dot' && x.shape !== 'custom'" v-model="s.crosshair.thickness" name="粗细" :min="1" :max="12" :step="0.5" /><Slide v-model="s.crosshair.opacity" name="不透明度" :min="0" :max="100" :times="100" unit="%" /><Slide v-model="s.crosshair.outline" name="黑色描边" :min="0" :max="4" :step="0.5" />
      <Row v-if="x.shape !== 'dot'" name="中心点"><Sw v-model="s.crosshair.dot" label="中心点" /></Row>
      <Row name="杀人时"><select v-model="s.crosshair.onKill" aria-label="杀人时准心的动画"><option v-for="[k, n] in KILL" :key="k" :value="k">{{ n }}</option></select></Row>
      <Row name="平时动起来"><select v-model="s.crosshair.motion" aria-label="平时准心的动画"><option v-for="[k, n] in MOTION" :key="k" :value="k">{{ n }}</option></select></Row>
    </More>
    <More name="游戏里的准心">
      <Row name="松开就回正" say="松开开火键，游戏准心马上收拢"><Sw v-model="s.crosshair.reset" label="松开就回正" /></Row>
      <template v-if="s.crosshair.reset"><Row name="开火键" say="和游戏里的一样"><KeyPick v-model="s.crosshair.resetKey as string | null" label="开火键" shared /></Row><Row name="另一个键也要"><Sw v-model="s.crosshair.resetSecond" label="另一个键也要" /></Row><Row v-if="s.crosshair.resetSecond" name="另一个键"><KeyPick v-model="s.crosshair.resetSecondKey as string | null" label="另一个开火键" shared /></Row></template>
    </More>
  </Pane>
</template>
