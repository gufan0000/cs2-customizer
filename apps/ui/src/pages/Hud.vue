<script setup lang="ts">
import { computed } from 'vue';
import type { HudRule } from '../gen/HudRule';
import type { HudWhen } from '../gen/HudWhen';
import { DEFAULTS } from '../defaults';
import { edit, s } from '../store';
import HudDots from '../parts/HudDots.vue';
import More from '../parts/More.vue';
import Pane from '../parts/Pane.vue';
import Row from '../parts/Row.vue';
import Slide from '../parts/Slide.vue';
import Sw from '../parts/Sw.vue';
const MAIN: [HudWhen, string][] = [['lowHealth', '血量低'], ['kill', '击杀'], ['headshotKill', '爆头击杀'], ['multiKill', '连杀'], ['death', '阵亡']];
const REST: [HudWhen, string][] = [['bombPlanted', 'C4 已安放'], ['roundWin', '回合胜利'], ['roundLose', '回合失败'], ['roundStart', '回合准备'], ['roundLive', '回合进行中'], ['rifle', '拿着步枪'], ['sniper', '拿着狙击枪'], ['pistol', '拿着手枪'], ['knife', '拿着刀']];
const EVENTS: HudWhen[] = ['kill', 'headshotKill', 'multiKill', 'death'];
const find = (w: HudWhen) => s.hud.rules.find(r => r.when === w);
function ensure(w: HudWhen): HudRule { let r = find(w); if (!r) { s.hud.rules.push({ ...structuredClone(DEFAULTS.hudRule), when: w, on: false }); r = find(w)!; } return r; }
const rules = computed(() => ({ main: MAIN.map(([w, n]) => ({ w, n, r: find(w) })), rest: REST.map(([w, n]) => ({ w, n, r: find(w) })) }));
const EFF = [['solid', '一直亮'], ['blink', '慢闪'], ['flash', '快闪'], ['pulse', '忽明忽暗']];
/** 现成的几套规则。平时的颜色、残血线不动 */
type Tune = Partial<Record<HudWhen, Partial<HudRule>>>;
const OFF = { on: false }, READY: [string, Tune][] = [
  ['标准', {}],
  ['干净', { kill: { effect: 'solid', holdMs: 500 }, headshotKill: { effect: 'solid', holdMs: 500 }, multiKill: { effect: 'solid', holdMs: 1000 }, lowHealth: { effect: 'solid' } }],
  ['热闹', { kill: { effect: 'flash', alt: 1, holdMs: 1000 }, headshotKill: { effect: 'blink', alt: 1, holdMs: 1000 }, multiKill: { effect: 'flash', alt: 6, holdMs: 2000 }, bombPlanted: { effect: 'blink', color: 7, alt: 5 }, roundWin: { color: 8 }, roundLose: { color: 5 } }],
  ['只管击杀', { death: OFF, lowHealth: OFF }],
  ['只看局势', { kill: OFF, headshotKill: OFF, multiKill: OFF, bombPlanted: { effect: 'blink', color: 7, alt: 5 }, roundWin: { color: 8 }, roundLose: { color: 5 } }],
];
const build = (t: Tune): HudRule[] => {
  const base: HudRule[] = structuredClone(DEFAULTS.hud.rules);
  for (const w of Object.keys(t) as HudWhen[]) if (!base.some(r => r.when === w)) base.push({ ...structuredClone(DEFAULTS.hudRule), when: w });
  return base.map(r => ({ ...r, ...t[r.when] }));
};
const same = (t: Tune) => { const a = build(t).filter(r => r.on), b = s.hud.rules.filter(r => r.on); return a.length === b.length && a.every(r => b.some(x => (Object.keys(r) as (keyof HudRule)[]).every(k => x[k] === r[k]))); };
const key = (n: number) => computed({ get: () => s.hud.keys[n] ?? -1, set: v => (v < 0 ? delete s.hud.keys[n] : (s.hud.keys[n] = v)) });
const keys = Array.from({ length: 9 }, (_, i) => key(i + 1));
</script>
<template>
  <Pane fn="hud" part="hud">
    <Row name="平时" /><HudDots v-model="s.hud.base" label="平时的颜色" />
    <Row name="有事时换颜色" say="关掉就一直用平时的颜色"><Sw v-model="s.hud.rulesOn" label="有事时换颜色" /></Row>
    <template v-if="s.hud.rulesOn">
      <span>从现成的开始</span><div class="bar"><button v-for="[n, t] in READY" :key="n" class="btn" :aria-pressed="same(t)" @click="edit(() => { s.hud.rules = build(t); }, `换成「${n}」这一套`)">{{ n }}</button></div>
      <div v-for="{ w, n, r } in rules.main" :key="w" class="hr"><Row :name="n"><Sw :model-value="!!r?.on" :label="n" @update:model-value="ensure(w).on = $event" /></Row><template v-if="r?.on"><HudDots v-model="r.color" :label="n + '的颜色'" /></template></div>
      <Slide v-model="s.hud.lowHealthBelow" name="血量低于" :min="5" :max="90" />
      <More name="闪不闪、亮多久">
        <template v-for="{ w, n, r } in rules.main" :key="w"><template v-if="r?.on"><Row :name="n"><select v-model="r.effect" :aria-label="n + '的闪法'"><option v-for="[k, t] in EFF" :key="k" :value="k">{{ t }}</option></select></Row><template v-if="r.effect !== 'solid'"><small>和哪个颜色来回换</small><HudDots :model-value="r.alt ?? 1" :label="n + '的另一种颜色'" @update:model-value="r.alt = $event" /><Slide v-model="r.flashMs" name="多久闪一下" :min="0.08" :max="1" :step="0.02" :times="0.001" unit=" 秒" /></template><Slide v-if="EVENTS.includes(w)" v-model="r.holdMs" name="亮多久" :min="0.5" :max="10" :step="0.5" :times="0.001" unit=" 秒" /></template></template>
      </More>
      <More name="更多时机"><div v-for="{ w, n, r } in rules.rest" :key="w" class="hr"><Row :name="n"><Sw :model-value="!!r?.on" :label="n" @update:model-value="ensure(w).on = $event" /></Row><HudDots v-if="r?.on" v-model="r.color" :label="n + '的颜色'" /></div></More>
      <More name="按数字键换颜色"><Row v-for="(k, i) in keys" :key="i" :name="`按 ${i + 1}`"><select v-model="k.value" :aria-label="`按 ${i + 1} 时的颜色`"><option :value="-1">不变</option><option v-for="(c, n) in ['默认', '白', '浅蓝', '深蓝', '紫', '红', '橙', '黄', '绿', '青', '粉']" :key="n" :value="n">{{ c }}</option></select></Row></More>
      <More name="颜色没有马上变？"><p class="note">游戏只在你按移动键时换颜色。换一个你按得更勤的键试试。</p><Row name="跟着哪个键"><select v-model="s.hud.refreshKey" aria-label="跟着哪个移动键"><option value="w">W</option><option value="a">A</option><option value="s">S</option></select></Row></More>
    </template>
  </Pane>
</template>
