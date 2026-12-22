<script setup lang="ts">
import { computed } from 'vue';
import type { IconLook } from '../gen/IconLook';
import { iconLook, kill } from '../stage';
import { edit, go, lib, s } from '../store';
import Keys5 from '../parts/Keys5.vue';
import More from '../parts/More.vue';
import Pane from '../parts/Pane.vue';
import Row from '../parts/Row.vue';
import Slide from '../parts/Slide.vue';
import Sw from '../parts/Sw.vue';
import Thumb from '../parts/Thumb.vue';
const list = computed(() => lib.icons.filter(n => !s.killIcon.hidden.includes(n)));
const show = () => kill(5, { quiet: true, force: 'icon' });
const use = (n: string | null) => { edit(() => { s.killIcon.style = n; }); show(); };
/** 每套图标各记各的大小和位置 */
const f = (k: 'scale' | 'x' | 'y' | 'opacity') => computed({ get: () => iconLook()[k], set: v => write({ [k]: v }) });
function write(v: Partial<IconLook>) { const n = s.killIcon.style; if (n) s.killIcon.perStyle[n] = { ...iconLook(), ...v }; else Object.assign(s.killIcon.look, v); }
const scale = f('scale'), x = f('x'), y = f('y'), op = f('opacity');
const fps = computed({ get: () => iconLook().fps ?? 0, set: v => write({ fps: v || null }) });
const hide = () => { const n = s.killIcon.style!; edit(() => { s.killIcon.hidden.push(n); s.killIcon.style = null; }, `「${n}」不在这里显示了`); };
</script>
<template>
  <Pane fn="icon" part="killIcon">
    <div class="icons"><button :aria-pressed="!s.killIcon.style" @click="use(null)"><Thumb icon="" :w="330" :h="224" />帆刃</button><button v-for="n in list" :key="n" :aria-pressed="s.killIcon.style === n" @click="use(n)"><Thumb :icon="n" :w="330" :h="224" /><span>{{ n }}</span></button></div>
    <Slide v-model="scale" name="大小" :min="30" :max="250" :step="5" :times="100" unit="%" @done="show" /><Slide v-model="y" name="上下位置" :min="-400" :max="500" :step="5" @done="show" />
    <Keys5 force="icon" />
    <button class="btn" @click="go('lib')">导入更多图标</button>
    <More><Slide v-model="x" name="左右位置" :min="-800" :max="800" :step="5" @done="show" /><Slide v-model="op" name="不透明度" :min="10" :max="100" :times="100" unit="%" @done="show" /><Row name="爆头用专属图标"><Sw v-model="s.killIcon.headshot" label="爆头用专属图标" /></Row><Row name="淡入淡出"><Sw v-model="s.killIcon.fade" label="淡入淡出" /></Row>
      <Slide v-if="s.killIcon.style" v-model="fps" name="播放速度" :min="0" :max="120" :step="5" :unit="fps ? ' 帧' : '＝原速'" @done="show" />
      <button v-if="s.killIcon.style" class="lnk end" @click="hide">把这套藏起来</button><button v-if="s.killIcon.hidden.length" class="lnk end" @click="s.killIcon.hidden = []">显示藏起来的 {{ s.killIcon.hidden.length }} 套</button></More>
  </Pane>
</template>
