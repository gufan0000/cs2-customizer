<script setup lang="ts">
import type { FlashStyle } from '../gen/FlashStyle';
import { styles } from '../sound';
import { computed } from 'vue';
import { blind, real } from '../stage';
import { lib, s } from '../store';
import Dots from '../parts/Dots.vue';
import More from '../parts/More.vue';
import Pane from '../parts/Pane.vue';
import Place from '../parts/Place.vue';
import Row from '../parts/Row.vue';
import Slide from '../parts/Slide.vue';
import SoundPick from '../parts/SoundPick.vue';
import Sw from '../parts/Sw.vue';
const STYLE: [FlashStyle, string][] = [['standard', '纯色'], ['blur', '模糊'], ['rainbow', '彩虹'], ['wave', '波纹'], ['flicker', '闪烁'], ['spiral', '旋转'], ['particles', '颗粒'], ['pulse', '忽明忽暗'], ['halo', '光晕']];
/** 图片方块的中心 */
const mid = (i: 0 | 1) => computed({ get: () => s.flash.imageRect[i] + s.flash.imageRect[i + 2] / 2, set: v => (s.flash.imageRect[i] = Math.round(Math.min(1 - s.flash.imageRect[i + 2], Math.max(0, v - s.flash.imageRect[i + 2] / 2)) * 1000) / 1000) });
const cx = mid(0), cy = mid(1);
</script>
<template>
  <Pane fn="flash" part="flash">
    <Row name="颜色"><Dots v-model="s.flash.color" label="闪光颜色" :colors="[['#43e8ff', '青'], ['#120d18', '黑'], ['#ffe23d', '黄'], ['#ff4fb0', '粉'], ['#ffffff', '白']]" @done="blind" /></Row>
    <Row name="样子"><select v-model="s.flash.style" aria-label="闪光的样子" @change="blind"><option v-for="[k, n] in STYLE" :key="k" :value="k">{{ n }}</option></select></Row>
    <Slide v-model="s.flash.opacity" name="最亮时" :min="1" :max="100" :times="100" unit="%" @done="blind" />
    <div class="bar"><button class="btn go" @click="blind">被闪一次试试</button><button class="btn" @click="real({ type: 'flash', ms: 1200 })">在桌面上真闪一次</button></div>
    <More>
      <Slide v-model="s.flash.fadeMs" name="多久退干净" :min="0.2" :max="5" :step="0.1" :times="0.001" unit=" 秒" @done="blind" /><Row name="慢慢亮起来"><Sw v-model="s.flash.fadeIn" label="慢慢亮起来" /></Row><Row name="慢慢退掉"><Sw v-model="s.flash.fadeOut" label="慢慢退掉" /></Row>
    </More>
    <More name="被闪时放图片">
      <Row name="图片"><select :value="s.flash.image ?? ''" aria-label="闪光图片" @change="s.flash.image = ($event.target as HTMLSelectElement).value || null"><option value="">不放</option><option v-for="n in lib.flashImages" :key="n" :value="n">{{ n }}</option></select></Row>
      <template v-if="s.flash.image"><Slide v-model="s.flash.imageOpacity" name="不透明度" :min="1" :max="100" :times="100" unit="%" /><Place v-model:x="cx" v-model:y="cy" :w="s.flash.imageRect[2]" :h="s.flash.imageRect[3]" label="拖方块摆图片的位置" /><Slide v-model="s.flash.imageRect[2]" name="宽" :min="5" :max="100" :times="100" unit="%" /><Slide v-model="s.flash.imageRect[3]" name="高" :min="5" :max="100" :times="100" unit="%" />
        <Row name="有好几张时"><select v-model="s.flash.imageRotation" aria-label="图片怎么换"><option value="random">随机</option><option value="sequence">按顺序</option><option value="fixed">只用第一张</option></select></Row></template>
    </More>
    <More name="被闪时放声音">
      <Row name="放声音"><Sw v-model="s.flash.sound" label="被闪时放声音" /></Row>
      <template v-if="s.flash.sound"><Row name="哪一套"><SoundPick v-model="s.flash.soundStyle" label="闪光声音" :names="styles('flash')" :preview="n => ({ type: 'sound', kind: 'flash', style: n, weapon: null, level: 1 })" /></Row><Slide v-model="s.flash.soundVolume" name="音量" :min="0" :max="100" :times="100" unit="%" /><Row name="有好几个时"><select v-model="s.flash.soundRotation" aria-label="声音怎么换"><option value="sequence">按顺序</option><option value="random">随机</option><option value="fixed">只用第一个</option></select></Row><Row name="闪光退了就停"><Sw v-model="s.flash.soundStop" label="闪光退了就停" /></Row></template>
    </More>
  </Pane>
</template>
