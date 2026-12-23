<script setup lang="ts">
// 「所有枪用一套，某把枪可以单独换」。击杀音效、语音、枪声、切枪、换弹都是同一个用法
import { computed, nextTick, ref, watch } from 'vue';
import { SHOUT, gunName, type GunDef } from '../catalog';
import type { SoundKind } from '../gen/SoundKind';
import type { StylePick } from '../gen/StylePick';
import type { Volumes } from '../gen/Volumes';
import { seriesOf, type Series } from '../series';
import { play, styles } from '../sound';
import { edit, go, lib, s, ui } from '../store';
import { make } from '../take';
import { openUrl } from '../core';
import Bars from './Bars.vue';
import Guns from './Guns.vue';
import Slide from './Slide.vue';

const p = defineProps<{ kind: SoundKind; model: StylePick; vol: keyof Omit<Volumes, 'master' | 'normalize'>; what: string; skip?: string[]; extra?: GunDef[] }>();
const emit = defineEmits<{ sel: [string[]] }>();
const sel = ref<string[]>([]);
watch(sel, v => emit('sel', v));
watch(() => ui.seek, k => { if (k?.gun && !p.skip?.includes(k.gun)) sel.value = [k.gun]; }, { immediate: true });
const first = computed(() => sel.value[0] ?? null);
/** 选「所有枪」时，一个系列只占一张卡 */
const series = computed(() => (first.value ? [] : seriesOf(lib.sounds, p.kind, p.skip)));
const names = computed(() => styles(p.kind, first.value ?? undefined).filter(n => !series.value.some(x => x.names.includes(n))));
/** 装了很多套的时候才用得上，按名字找 */
const q = ref(''), box = ref<HTMLElement>(), hit = (n: string) => n.toLowerCase().includes(q.value.trim().toLowerCase());
const many = computed(() => names.value.length + series.value.length > 12);
const shownSeries = computed(() => (many.value ? series.value.filter(x => hit(x.key) || x.names.some(hit)) : series.value)), shown = computed(() => (many.value ? names.value.filter(hit) : names.value));
// 打开页面、换枪之后，选中的那套要看得见
watch([sel, () => names.value.length], () => nextTick(() => { const b = box.value, on = b?.querySelector<HTMLElement>('[aria-pressed=true]'); if (b && on) b.scrollTop = on.offsetTop - 60; }), { immediate: true });
const of = (id: string) => (id in p.model.perWeapon ? p.model.perWeapon[id] ?? null : p.model.style);
const now = computed(() => (first.value ? of(first.value) : p.model.style));
const pack = computed(() => lib.sounds.find(x => x.kind === p.kind && x.name === now.value && (!x.weapon || x.weapon === first.value)) ?? lib.sounds.find(x => x.kind === p.kind && x.name === now.value));
const levels = computed(() => (pack.value?.levels.length ? pack.value.levels : [1]));
const who = computed(() => (!sel.value.length ? '所有枪' : sel.value.length > 1 ? `${sel.value.length} 把枪` : gunName(sel.value[0])));
const own = computed(() => sel.value.some(id => id in p.model.perWeapon));
const lost = computed(() => !!now.value && !lib.sounds.some(x => x.kind === p.kind && x.name === now.value));
/** 单独给某把枪选的那套不见了 */
const gone = computed(() => Object.entries(p.model.perWeapon).filter(([, n]) => n && !lib.sounds.some(x => x.kind === p.kind && x.name === n)).map(([id]) => id));
const more = computed(() => ui.links[`community/${p.kind}`] ?? ui.links.community);
const only = computed(() => lib.sounds.filter(x => x.kind === p.kind && x.name === now.value).every(x => x.weapon) && !first.value && now.value);
const full = (x: Series) => Object.entries(x.picks).every(([g, n]) => of(g) === n);
const whole = computed(() => series.value.find(x => now.value && x.names.includes(now.value) && full(x)));
const part = computed(() => series.value.find(x => now.value && x.names.includes(now.value) && !full(x)));
const weaponFor = () => first.value ?? pack.value?.weapon ?? null;

/** 所有枪一起换时，上一个系列替各枪写下的那几条先收回，玩家自己单独挑的留着 */
const undo = () => series.value.filter(full).forEach(x => Object.entries(x.picks).forEach(([g, n]) => { if (p.model.perWeapon[g] === n) delete p.model.perWeapon[g]; }));
function use(name: string | null) {
  edit(() => {
    if (!sel.value.length) { undo(); p.model.style = name; return; }
    for (const id of sel.value) { if (name === p.model.style) delete p.model.perWeapon[id]; else p.model.perWeapon[id] = name; }
  }, `${who.value}${name ? `换成「${name}」` : none === '不出声' ? '不出声了' : '用回游戏原声'}`);
  if (name) listen(name, Math.min(3, levels.value.at(-1)!));
}
function useAll(x: Series) {
  edit(() => {
    undo();
    p.model.style = x.main;
    for (const [g, n] of Object.entries(x.picks)) { if (n === x.main) delete p.model.perWeapon[g]; else p.model.perWeapon[g] = n; }
  }, `${Object.keys(x.picks).length} 把枪换成了「${x.key}」系列`);
  listen(x.main, 1);
}
const listen = (style: string, level: number) => play({ type: 'sound', kind: p.kind, style, weapon: weaponFor(), level });
const tag = (id: string) => (id in p.model.perWeapon ? p.model.perWeapon[id] ?? none : '');
const none = p.kind === 'gun' ? '用游戏原声' : '不出声';
const follow = () => edit(() => sel.value.forEach(id => delete p.model.perWeapon[id]), '改回和所有枪一样了');
</script>
<template>
  <div class="bar sp"><p class="now">现在改的是：<b>{{ who }}</b></p><input v-if="many" v-model="q" class="txt" type="search" placeholder="按名字找" aria-label="按名字找素材" /><div class="vol"><Slide v-model="s.volume[vol]" name="这一类音量" :min="0" :max="100" :times="100" unit="%" @done="now && listen(now, 1)" /></div></div>
  <div v-if="names.length || series.length" ref="box" class="packs"><button v-for="x in shownSeries" :key="x.key" :aria-pressed="full(x)" :title="x.names.join('、')" @click="useAll(x)"><Bars :kind="kind" :name="x.main" :weapon="null" :levels="[1]" /><b>{{ x.key }} 系列 · {{ Object.keys(x.picks).length }} 把枪</b></button><button v-for="n in shown" :key="n" :aria-pressed="now === n" :title="n" @click="use(n)"><Bars :kind="kind" :name="n" :weapon="first" :levels="[levels.at(-1)!]" /><b>{{ n }}</b></button><button class="mutep" :aria-pressed="now === null" @click="use(null)"><b>{{ kind === 'gun' ? '用游戏原声' : '不出声' }}</b></button></div>
  <div v-else class="empty"><p>还没有{{ what }}的素材。</p><div class="bar"><button class="btn go" @click="go('lib')">去素材库装一套</button><button class="btn" @click="make(kind)">用自己的声音做</button></div></div>
  <div v-if="names.length || series.length" class="bar"><button class="lnk end" @click="go('lib')">装更多</button><button class="lnk end" @click="make(kind)">用自己的声音做一套</button><button v-if="more" class="lnk end" @click="openUrl(more)">去社区找</button></div>
  <p v-if="many && q && !shown.length && !shownSeries.length" class="note">没有名字里带「{{ q }}」的。</p>
  <p v-if="lost" class="note no">「{{ now }}」的素材不见了，现在{{ kind === 'gun' ? '放的是游戏原声' : '不会出声' }}。换一套，或者去素材库重新装。</p>
  <p v-else-if="part" class="note">现在只有名字正好叫「{{ now }}」的枪换了声音。点上面的「{{ part.key }} 系列」，其他枪也用上这一套。</p>
  <p v-else-if="whole" class="note">「{{ whole.key }}」系列有 {{ Object.keys(whole.picks).length }} 把枪，各用各的声音。其他枪{{ kind === 'gun' ? '保持游戏原声' : '不出声' }}。</p>
  <p v-else-if="only" class="note">「{{ now }}」只有一部分枪有，没有的枪{{ kind === 'gun' ? '保持游戏原声' : '不出声' }}。</p>
  <p v-if="gone.length" class="note no">{{ gone.map(gunName).slice(0, 4).join('、') }}{{ gone.length > 4 ? ` 等 ${gone.length} 把枪` : '' }} 单独选的素材不见了，{{ kind === 'gun' ? '现在放游戏原声' : '现在不会出声' }}。<button class="lnk" @click="edit(() => gone.forEach(id => delete p.model.perWeapon[id]), '改回和所有枪一样了')">改回和所有枪一样</button></p>
  <p v-if="kind === 'gun' && pack && pack.files > 5" class="note">这一套有 {{ pack.files }} 个声音，开枪时从前 5 个里随机放。</p>
  <div v-if="now && !lost" class="wave" :class="{ one: levels.length === 1 }"><Bars :kind="kind" :name="now" :weapon="weaponFor()" :levels="levels" big /><div class="hit"><button v-for="n in levels" :key="n" :aria-label="`试听${levels.length > 1 ? SHOUT[n] : now}`" @click="listen(now!, n)"><span>{{ levels.length > 1 ? SHOUT[n] : '试听' }}</span></button></div></div>
  <section class="pane"><Guns v-model="sel" title="想给某把枪单独换？" :skip="skip" :extra="extra" :tag="tag" all><button v-if="own" class="btn" @click="follow">改回和所有枪一样</button></Guns></section>
</template>
