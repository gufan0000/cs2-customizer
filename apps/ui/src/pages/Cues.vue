<script setup lang="ts">
import { computed } from 'vue';
import type { Cue } from '../gen/Cue';
import type { CueGroup } from '../gen/CueGroup';
import { styles } from '../sound';
import { make } from '../take';
import { lib, s } from '../store';
import { CUES } from '../wear';
import Head from '../parts/Head.vue';
import More from '../parts/More.vue';
import Row from '../parts/Row.vue';
import Slide from '../parts/Slide.vue';
import SoundPick from '../parts/SoundPick.vue';
import Sw from '../parts/Sw.vue';
const NADES = [['hegrenade', '手雷'], ['flashbang', '闪光弹'], ['smokegrenade', '烟雾弹'], ['molotov', '燃烧瓶'], ['incgrenade', '燃烧弹'], ['decoy', '诱饵弹']];
const names = (c: Cue) => lib.sounds.filter(p => p.kind === 'cue' && p.cues.includes(c)).map(p => p.name);
const cue = (c: Cue) => ({ modelValue: s.cues.styles[c] ?? null, 'onUpdate:modelValue': (v: string | null) => (v ? (s.cues.styles[c] = v) : delete s.cues.styles[c]), names: names(c), preview: (style: string) => ({ type: 'cue' as const, cue: c, style }) });
const nade = (id: string) => ({ modelValue: s.cues.grenades[id] ?? null, 'onUpdate:modelValue': (v: string | null) => (v ? (s.cues.grenades[id] = v) : delete s.cues.grenades[id]), names: styles('grenade', id), preview: (style: string) => ({ type: 'sound' as const, kind: 'grenade' as const, style, weapon: id, level: 1 }) });
/** 每组单独开关，关掉以后选好的声音还在 */
const on = (g: CueGroup) => !s.cues.off.includes(g), flip = (g: CueGroup, v: boolean) => { s.cues.off = v ? s.cues.off.filter(x => x !== g) : [...s.cues.off, g]; };
const every = computed({ get: () => s.cues.lowHealthEveryMs, set: v => (s.cues.lowHealthEveryMs = v) });
</script>
<template>
  <div class="wrap narrow">
    <Head fn="cues" />
    <div class="bar sp"><p class="now"></p><div class="vol"><Slide v-model="s.volume.cues" name="这一类音量" :min="0" :max="100" :times="100" unit="%" /></div></div>
    <section class="pane list">
      <h2>自己</h2>
      <Row name="被击杀"><SoundPick v-model="s.cues.death" label="被击杀" :names="styles('death')" :preview="n => ({ type: 'sound', kind: 'death', style: n, weapon: null,  level: 1 })" /><Sw :model-value="on('death')" label="被击杀时出声" @update:model-value="flip('death', $event)" /></Row>
      <Row name="血量低" :say="`剩 ${s.cues.lowHealthBelow} 滴血以下时响`"><SoundPick v-bind="cue('lowHealth')" label="血量低" /><Sw :model-value="on('lowHealth')" label="血量低时出声" @update:model-value="flip('lowHealth', $event)" /></Row>
      <Row name="被击杀时盖住游戏原声" say="死的那一下，游戏声音先小下去"><Sw v-model="s.cues.deathDuck" label="被击杀时盖住游戏原声" /></Row>
      <More name="自己的音量和血量细调"><Slide v-model="s.volume.death" name="被击杀音量" :min="0" :max="100" :times="100" unit="%" /><Slide v-model="s.cues.lowHealthBelow" name="低于多少血" :min="5" :max="90" unit=" 滴" /><Slide v-model="every" name="一直残血时，隔多久再响" :min="0" :max="30" zero="只响一次" :times="0.001" unit=" 秒" /></More>
    </section>
    <section v-for="[g, t, l] in CUES" :key="g" class="pane list"><div class="ghd"><h2>{{ t }}</h2><Sw :model-value="on(g)" :label="t" @update:model-value="flip(g, $event)" /></div><template v-if="on(g)"><Row v-for="[c, n] in l" :key="c" :name="n"><SoundPick v-bind="cue(c)" :label="n" /></Row></template></section>
    <section class="pane list"><div class="ghd"><h2>扔出投掷物</h2><Sw :model-value="on('grenade')" label="扔出投掷物" @update:model-value="flip('grenade', $event)" /></div><template v-if="on('grenade')"><Row v-for="[id, n] in NADES" :key="id" :name="n"><SoundPick v-bind="nade(id)" :label="n" /></Row></template></section>
    <div class="bar"><button class="btn" @click="make('cue')">用自己的声音做一套</button></div>
  </div>
</template>
