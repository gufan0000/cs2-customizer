<script setup lang="ts">
import { computed, ref } from 'vue';
import { GUNS, THROWN, gunName } from '../catalog';
import { scope } from '../stage';
import { s } from '../store';
import Guns from '../parts/Guns.vue';
import KeyPick from '../parts/KeyPick.vue';
import More from '../parts/More.vue';
import Pane from '../parts/Pane.vue';
import Row from '../parts/Row.vue';
import Seg from '../parts/Seg.vue';
import Slide from '../parts/Slide.vue';
import Sw from '../parts/Sw.vue';
const held = ref(false), one = ref('ak47');
let t = 0;
/** 照着现在的按法试：按住就放大，或者点一下开、再点一下关 */
function down() { clearTimeout(t); held.value = s.magnifier.trigger === 'hold' ? true : !held.value; scope(held.value); }
function up() { if (s.magnifier.trigger === 'hold' && held.value) t = window.setTimeout(() => { held.value = false; scope(false); }, 180); }
const EVERY = [...GUNS.flatMap(([, l]) => l), ...THROWN, { id: 'c4', name: 'C4' }].map(g => g.id);
const zoom = computed({ get: () => s.magnifier.perWeaponZoom[one.value] ?? s.magnifier.zoom, set: v => (s.magnifier.perWeaponZoom[one.value] = v) });
</script>
<template>
  <Pane fn="magnifier" part="magnifier">
    <Slide v-model="s.magnifier.zoom" name="放大几倍" :min="1.2" :max="8" :step="0.1" unit=" 倍" />
    <span>怎么按</span><Seg v-model="s.magnifier.trigger" label="怎么按" :options="[['hold', '按住才放大'], ['toggle', '按一下开关']]" />
    <Row name="用哪个键"><KeyPick v-model="s.magnifier.key as string | null" label="右键放大" /></Row>
    <button class="btn go" @pointerdown="down" @pointerup="up" @pointerleave="up" @keydown.enter.space="!$event.repeat && down()" @keyup.enter.space="up">{{ s.magnifier.trigger === 'hold' ? '按住我试试' : held ? '再点一下关掉' : '点我试试' }}</button>
    <More name="哪些枪能放大"><Guns v-model="s.magnifier.weapons" title="点亮的枪才会放大" :extra="[...THROWN, { id: 'c4', name: 'C4' }]" always><button class="btn" @click="s.magnifier.weapons = EVERY">全部</button><button class="btn" @click="s.magnifier.weapons = []">清空</button></Guns><p v-if="!s.magnifier.weapons.length" class="note no">一把都没点亮，按了不会放大。</p></More>
    <More name="某把枪单独设倍数"><Row name="哪把枪"><select v-model="one" aria-label="哪把枪"><option v-for="id in s.magnifier.weapons.length ? s.magnifier.weapons : ['ak47']" :key="id" :value="id">{{ gunName(id) }}</option></select></Row><Slide v-model="zoom" name="倍数" :min="1.2" :max="6" :step="0.1" unit=" 倍" /><button v-if="one in s.magnifier.perWeaponZoom" class="lnk end" @click="delete s.magnifier.perWeaponZoom[one]">改回和其他枪一样</button></More>
    <More name="放大时鼠标慢一点"><Row name="跟着放大一起变"><Sw v-model="s.magnifier.sensSync" label="放大时鼠标慢一点" /></Row><template v-if="s.magnifier.sensSync"><Slide v-model="s.magnifier.baseSens" name="平时灵敏度" :min="0.01" :max="10" :step="0.01" /><Slide v-model="s.magnifier.sensScale" name="放大时变成" :min="5" :max="200" :times="100" unit="%" /><p class="note">平时灵敏度要和游戏里的一样，不然松开以后会变。</p><Row name="借一个键" say="软件按它让游戏换灵敏度，选个你平时不用的"><KeyPick v-model="s.magnifier.syncKey as string | null" label="换灵敏度借用的键" /></Row></template></More>
    <More><Row name="备用键"><KeyPick v-model="s.magnifier.secondKey" label="右键放大（备用键）" clear /></Row><Slide v-if="s.magnifier.trigger === 'hold'" v-model="s.magnifier.holdDelayMs" name="按住多久才放大" :min="0" :max="500" :step="10" unit=" 毫秒" zero="马上" /><Slide v-model="s.magnifier.offset[0]" name="左右校准" :min="-300" :max="300" unit=" 像素" /><Slide v-model="s.magnifier.offset[1]" name="上下校准" :min="-300" :max="300" unit=" 像素" /></More>
  </Pane>
</template>
