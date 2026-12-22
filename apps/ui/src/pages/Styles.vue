<script setup lang="ts">
// 击杀音效、击杀语音、换掉枪声
import { computed, ref } from 'vue';
import type { FnId } from '../catalog';
import { gunName } from '../catalog';
import { s } from '../store';
import Head from '../parts/Head.vue';
import More from '../parts/More.vue';
import Row from '../parts/Row.vue';
import Seg from '../parts/Seg.vue';
import Slide from '../parts/Slide.vue';
import StyleBlock from '../parts/StyleBlock.vue';
import Sw from '../parts/Sw.vue';
const p = defineProps<{ fn: FnId }>();
const sel = ref<string[]>([]);
const NADE = ['knife', 'hegrenade', 'molotov', 'incgrenade'];
const tune = computed(() => (sel.value.length === 1 ? sel.value[0] : null));
const one = (k: 'to' | 'holdMs', d: number) => computed({
  get: () => (tune.value ? s.gunSound.perWeaponDuck[tune.value]?.[k] : null) ?? d,
  set: v => { const id = tune.value!; s.gunSound.perWeaponDuck[id] = { holdMs: null, to: null, ...s.gunSound.perWeaponDuck[id], [k]: v }; },
});
const to = one('to', s.gunSound.duckTo), hold = one('holdMs', 240);
</script>
<template>
  <div class="wrap">
    <Head :fn="p.fn" />
    <template v-if="fn === 'kill'">
      <StyleBlock kind="kill" :model="s.killSound" vol="killSound" what="击杀音效" />
      <section class="pane list">
        <Row name="总音量" say="软件放的所有声音一起调"><div class="vol"><Slide v-model="s.volume.master" name="" :min="0" :max="100" :times="100" unit="%" /></div></Row>
        <Row name="连杀怎么算" say="死斗里选「按这条命」，死一次就重新数"><Seg v-model="s.general.mode" label="连杀怎么算" :options="[['match', '按回合'], ['deathmatch', '按这条命']]" /></Row>
        <Row name="爆头换一种声音" say="这一套里带爆头声音时才有区别"><Sw v-model="s.killSound.headshot" label="爆头换一种声音" /></Row>
      </section>
    </template>
    <StyleBlock v-else-if="fn === 'voice'" kind="voice" :model="s.killVoice" vol="killVoice" what="击杀语音" />
    <template v-else-if="fn === 'gun'">
      <StyleBlock kind="gun" :model="s.gunSound" vol="gunSound" what="枪声" :skip="NADE" @sel="sel = $event" />
      <section class="pane">
        <Row name="压低游戏原本的枪声" say="不压低的话，两种枪声会叠在一起"><Sw v-model="s.gunSound.duck" label="压低游戏原本的枪声" /></Row>
        <template v-if="s.gunSound.duck">
          <Slide v-model="s.gunSound.duckTo" name="原声留多少" :min="0" :max="100" :times="100" unit="%" />
          <More><Slide v-model="s.gunSound.duckReleaseMs" name="多久恢复" :min="20" :max="600" :step="10" unit=" 毫秒" /><Slide v-model="s.gunSound.duckAttackMs" name="多快压下" :min="0" :max="100" :step="5" unit=" 毫秒" />
            <template v-if="tune"><h2>只给{{ gunName(tune) }}调</h2><Slide v-model="to" name="原声留多少" :min="0" :max="100" :times="100" unit="%" /><Slide v-model="hold" name="压多久" :min="40" :max="1500" :step="10" unit=" 毫秒" /><button v-if="s.gunSound.perWeaponDuck[tune]" class="lnk end" @click="delete s.gunSound.perWeaponDuck[tune]">改回和其他枪一样</button></template>
            <p v-else class="note">想单独调某把枪，先在上面选中它。</p>
          </More>
        </template>
      </section>
    </template>
  </div>
</template>
