<script setup lang="ts">
import { computed } from 'vue';
import type { IconLook } from '../gen/IconLook';
import { iconLook, kill, real } from '../stage';
import { edit, go, lib, s } from '../store';
import Keys5 from '../parts/Keys5.vue';
import IconGrid from '../parts/IconGrid.vue';
import More from '../parts/More.vue';
import Pane from '../parts/Pane.vue';
import Place from '../parts/Place.vue';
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
/** 小屏幕上的位置，占屏幕的比例 */
const px = computed({ get: () => 0.5 + x.value / 1920, set: v => (x.value = Math.round((v - 0.5) * 1920)) }), py = computed({ get: () => 0.5 + y.value / 1080, set: v => (y.value = Math.round((v - 0.5) * 1080)) });
const home = () => edit(() => write({ scale: 1, x: 0, y: 130 }), '大小和位置改回默认了');
const fps = computed({ get: () => iconLook().fps ?? 0, set: v => write({ fps: v || null }) });
const hide = () => { const n = s.killIcon.style!; edit(() => { s.killIcon.hidden.push(n); s.killIcon.style = null; }, `「${n}」不在这里显示了`); };
</script>
<template>
  <Pane fn="icon" part="killIcon">
    <div class="icons"><button :aria-pressed="!s.killIcon.style" @click="use(null)"><Thumb icon="" :w="330" :h="224" />帆刃</button><button v-for="n in list" :key="n" :aria-pressed="s.killIcon.style === n" @click="use(n)"><Thumb :icon="n" :w="330" :h="224" /><span>{{ n }}</span></button></div>
    <Slide v-model="scale" name="大小" :min="30" :max="250" :times="100" unit="%" @done="show" />
    <span>拖方块摆位置</span><Place v-model:x="px" v-model:y="py" :w="0.18 * scale" :h="0.23 * scale" label="拖方块摆图标的位置" @done="show" />
    <Keys5 force="icon" />
    <div class="bar"><button class="btn" @click="go('lib')">导入更多图标</button><button class="btn" @click="real({ type: 'screen', streak: 5, headshot: false })">在桌面上真放一次</button></div>
    <More name="自己做图标、换某一格"><IconGrid /></More>
    <More><Slide v-model="x" name="左右位置" :min="-900" :max="900" @done="show" /><Slide v-model="y" name="上下位置" :min="-500" :max="500" @done="show" /><Slide v-model="op" name="不透明度" :min="10" :max="100" :times="100" unit="%" @done="show" /><Row name="爆头用专属图标"><Sw v-model="s.killIcon.headshot" label="爆头用专属图标" /></Row><Row name="淡入淡出"><Sw v-model="s.killIcon.fade" label="淡入淡出" /></Row>
      <Slide v-if="s.killIcon.style" v-model="fps" name="播放速度" :min="0" :max="120" :step="5" unit=" 帧" zero="原速" @done="show" />
      <button class="lnk end" @click="home">大小和位置改回默认</button><button v-if="s.killIcon.style" class="lnk end" @click="hide">把这套藏起来</button><button v-if="s.killIcon.hidden.length" class="lnk end" @click="s.killIcon.hidden = []">显示藏起来的 {{ s.killIcon.hidden.length }} 套</button></More>
  </Pane>
</template>
