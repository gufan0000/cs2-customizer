<script setup lang="ts">
// 「所有枪用一套，某把枪可以单独换」。击杀音效、语音、枪声、切枪、换弹都是同一个用法
import { computed, ref, watch } from 'vue';
import { SHOUT, gunName } from '../catalog';
import type { SoundKind } from '../gen/SoundKind';
import type { StylePick } from '../gen/StylePick';
import type { Volumes } from '../gen/Volumes';
import { play, styles } from '../sound';
import { edit, go, lib, s, ui } from '../store';
import Bars from './Bars.vue';
import Guns from './Guns.vue';
import Slide from './Slide.vue';

const p = defineProps<{ kind: SoundKind; model: StylePick; vol: keyof Omit<Volumes, 'master' | 'normalize'>; what: string; skip?: string[] }>();
const emit = defineEmits<{ sel: [string[]] }>();
const sel = ref<string[]>([]);
watch(sel, v => emit('sel', v));
watch(() => ui.seek, k => { if (k?.gun && !p.skip?.includes(k.gun)) sel.value = [k.gun]; }, { immediate: true });
const first = computed(() => sel.value[0] ?? null);
const names = computed(() => styles(p.kind, first.value ?? undefined));
const of = (id: string) => (id in p.model.perWeapon ? p.model.perWeapon[id] ?? null : p.model.style);
const now = computed(() => (first.value ? of(first.value) : p.model.style));
const pack = computed(() => lib.sounds.find(x => x.kind === p.kind && x.name === now.value && (!x.weapon || x.weapon === first.value)) ?? lib.sounds.find(x => x.kind === p.kind && x.name === now.value));
const levels = computed(() => (pack.value?.levels.length ? pack.value.levels : [1]));
const who = computed(() => (!sel.value.length ? '所有枪' : sel.value.length > 1 ? `${sel.value.length} 把枪` : gunName(sel.value[0])));
const own = computed(() => sel.value.some(id => id in p.model.perWeapon));
const only = computed(() => lib.sounds.filter(x => x.kind === p.kind && x.name === now.value).every(x => x.weapon) && !first.value && now.value);
const weaponFor = () => first.value ?? pack.value?.weapon ?? null;

function use(name: string | null) {
  edit(() => {
    if (!sel.value.length) { p.model.style = name; return; }
    for (const id of sel.value) { if (name === p.model.style) delete p.model.perWeapon[id]; else p.model.perWeapon[id] = name; }
  }, `${who.value}${name ? `换成「${name}」` : none === '不出声' ? '不出声了' : '用回游戏原声'}`);
  if (name) listen(name, Math.min(3, levels.value.at(-1)!));
}
const listen = (style: string, level: number) => play({ type: 'sound', kind: p.kind, style, weapon: weaponFor(), level });
const tag = (id: string) => (id in p.model.perWeapon ? p.model.perWeapon[id] ?? none : '');
const none = p.kind === 'gun' ? '用游戏原声' : '不出声';
const follow = () => edit(() => sel.value.forEach(id => delete p.model.perWeapon[id]), '改回和所有枪一样了');
</script>
<template>
  <div class="bar sp"><p class="now">现在改的是：<b>{{ who }}</b></p><div class="vol"><Slide v-model="s.volume[vol]" name="这一类音量" :min="0" :max="100" :times="100" unit="%" @done="now && listen(now, 1)" /></div></div>
  <div v-if="names.length" class="packs"><button v-for="n in names" :key="n" :aria-pressed="now === n" @click="use(n)"><Bars :kind="kind" :name="n" :weapon="first" :levels="[levels.at(-1)!]" /><b>{{ n }}</b></button><button class="mutep" :aria-pressed="now === null" @click="use(null)"><b>{{ kind === 'gun' ? '用游戏原声' : '不出声' }}</b></button></div>
  <div v-else class="empty"><p>还没有{{ what }}的素材。</p><button class="btn go" @click="go('lib')">去素材库装一套</button></div>
  <p v-if="only" class="note">「{{ now }}」只有一部分枪有，没有的枪保持游戏原声。</p>
  <div v-if="now && names.length" class="wave" :class="{ one: levels.length === 1 }"><Bars :kind="kind" :name="now" :weapon="weaponFor()" :levels="levels" big /><div class="hit"><button v-for="n in levels" :key="n" :aria-label="`试听${levels.length > 1 ? SHOUT[n] : now}`" @click="listen(now!, n)"><span>{{ levels.length > 1 ? SHOUT[n] : '试听' }}</span></button></div></div>
  <section class="pane"><Guns v-model="sel" title="想给某把枪单独换？" :skip="skip" :tag="tag" all><button v-if="own" class="btn" @click="follow">改回和所有枪一样</button></Guns></section>
</template>
