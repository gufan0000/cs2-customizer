<script setup lang="ts">
import { computed } from 'vue';
import type { Cue } from '../gen/Cue';
import { styles } from '../sound';
import { lib, s } from '../store';
import Head from '../parts/Head.vue';
import More from '../parts/More.vue';
import Row from '../parts/Row.vue';
import Slide from '../parts/Slide.vue';
import SoundPick from '../parts/SoundPick.vue';
import Sw from '../parts/Sw.vue';
const GROUPS: [string, [Cue, string, string?][]][] = [
  ['回合', [['roundStart', '回合开始'], ['roundAction', '可以行动了'], ['roundWin', '回合胜利'], ['roundLose', '回合失败'], ['mvp', '拿到 MVP'], ['assist', '助攻']]],
  ['C4', [['bombPlanted', '安放'], ['bombDefused', '拆除'], ['bombExploded', '爆炸']]],
  ['整场比赛', [['matchStart', '比赛开始'], ['halftime', '半场换边'], ['matchEnd', '比赛结束']]],
];
const NADES = [['hegrenade', '手雷'], ['flashbang', '闪光弹'], ['smokegrenade', '烟雾弹'], ['molotov', '燃烧瓶'], ['incgrenade', '燃烧弹'], ['decoy', '诱饵弹']];
const names = (c: Cue) => lib.sounds.filter(p => p.kind === 'cue' && p.cues.includes(c)).map(p => p.name);
const cue = (c: Cue) => ({ modelValue: s.cues.styles[c] ?? null, 'onUpdate:modelValue': (v: string | null) => (v ? (s.cues.styles[c] = v) : delete s.cues.styles[c]), names: names(c), preview: (style: string) => ({ type: 'cue' as const, cue: c, style }) });
const nade = (id: string) => ({ modelValue: s.cues.grenades[id] ?? null, 'onUpdate:modelValue': (v: string | null) => (v ? (s.cues.grenades[id] = v) : delete s.cues.grenades[id]), names: styles('grenade', id), preview: (style: string) => ({ type: 'sound' as const, kind: 'grenade' as const, style, weapon: id, level: 1 }) });
const every = computed({ get: () => s.cues.lowHealthEveryMs, set: v => (s.cues.lowHealthEveryMs = v) });
</script>
<template>
  <div class="wrap narrow">
    <Head fn="cues" />
    <div class="bar sp"><p class="now"></p><div class="vol"><Slide v-model="s.volume.cues" name="这一类音量" :min="0" :max="100" :times="100" unit="%" /></div></div>
    <section class="pane list">
      <h2>自己</h2>
      <Row name="被击杀"><SoundPick v-model="s.cues.death" label="被击杀" :names="styles('death')" :preview="n => ({ type: 'sound', kind: 'death', style: n, weapon: null, level: 1 })" /></Row>
      <Row name="血量低" :say="`低于 ${s.cues.lowHealthBelow} 滴血时响`"><SoundPick v-bind="cue('lowHealth')" label="血量低" /></Row>
      <Row name="被击杀时盖住游戏原声" say="死的那一下，游戏声音先小下去"><Sw v-model="s.cues.deathDuck" label="被击杀时盖住游戏原声" /></Row>
      <More name="自己的音量和血量细调"><Slide v-model="s.volume.death" name="被击杀音量" :min="0" :max="100" :times="100" unit="%" /><Slide v-model="s.cues.lowHealthBelow" name="低于多少血" :min="5" :max="90" unit=" 滴" /><Slide v-model="every" name="隔多久再响" :min="1" :max="30" :times="0.001" unit=" 秒" /></More>
    </section>
    <section v-for="[g, l] in GROUPS" :key="g" class="pane list"><h2>{{ g }}</h2><Row v-for="[c, n] in l" :key="c" :name="n"><SoundPick v-bind="cue(c)" :label="n" /></Row></section>
    <section class="pane list"><h2>扔出投掷物</h2><Row v-for="[id, n] in NADES" :key="id" :name="n"><SoundPick v-bind="nade(id)" :label="n" /></Row></section>
  </div>
</template>
