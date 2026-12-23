<script setup lang="ts">
import { kill, real } from '../stage';
import { s } from '../store';
import EffectGrid from '../parts/EffectGrid.vue';
import Keys5 from '../parts/Keys5.vue';
import More from '../parts/More.vue';
import Pane from '../parts/Pane.vue';
import Seg from '../parts/Seg.vue';
import Slide from '../parts/Slide.vue';
const show = () => kill(3, { quiet: true, force: 'fx' });
</script>
<template>
  <Pane fn="effects" part="effects">
    <EffectGrid cls="grid2" />
    <span>有多猛</span><Seg v-model="s.effects.strength" label="有多猛" :options="[[0.55, '轻一点'], [1, '标准'], [1.3, '拉满']]" @done="show" />
    <span>连杀时</span><Seg v-model="s.effects.play" label="连杀时" :options="[['streak', '越杀越猛'], ['steady', '每次一样'], ['chaos', '随机']]" />
    <Keys5 force="fx" />
    <button class="btn" @click="real({ type: 'screen', streak: 5, headshot: false })">在桌面上真放一次</button>
    <More><Slide v-model="s.effects.width" name="边缘宽度" :min="3" :max="20" :times="100" unit="%" @done="show" /><Slide v-model="s.effects.strength" name="强度" :min="30" :max="150" :times="100" unit="%" @done="show" /><Slide v-model="s.effects.durationMs" name="持续多久" :min="150" :max="1500" :step="10" unit=" 毫秒" @done="show" /><Slide v-model="s.effects.headshotBoost" name="爆头加强" :min="100" :max="200" :step="5" :times="100" unit="%" /></More>
  </Pane>
</template>
