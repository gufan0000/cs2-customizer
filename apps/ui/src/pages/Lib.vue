<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { call, choose, chooseSave, openUrl } from '../core';
import type { Installed } from '../gen/Installed';
import type { Pack } from '../gen/Pack';
import type { Shelf } from '../gen/Shelf';
import type { SoundKind } from '../gen/SoundKind';
import { gunName } from '../catalog';
import { EFFECTS } from '../fx';
import { play } from '../sound';
import { kill } from '../stage';
import { clearUndo, edit, flush, go, lib, s, toast, ui } from '../store';
import { flashUrl } from '../icons';
import { box, fresh, mk, own, take } from '../take';
import { GO, KIND, shelfName, shelfPage, together, wear } from '../wear';
import Make from '../parts/Make.vue';
import StyleMenu from '../parts/StyleMenu.vue';
import Bars from '../parts/Bars.vue';
import Thumb from '../parts/Thumb.vue';
const tab = ref<'all' | 'icon' | 'fx' | 'flashImage' | SoundKind>('all');
const kinds = computed(() => (Object.keys(KIND) as SoundKind[]).filter(k => lib.sounds.some(p => p.kind === k)));
const packs = computed(() => { const seen = new Map<string, Pack>(); for (const p of lib.sounds) if (tab.value === 'all' || tab.value === p.kind) { const k = p.kind + '/' + p.name; if (!seen.has(k)) seen.set(k, p); } return [...seen.values()]; });
const q = ref(''), hit = (n: string) => n.toLowerCase().includes(q.value.trim().toLowerCase());
const many = computed(() => lib.icons.length + new Set(lib.sounds.map(p => p.kind + p.name)).size > 12);
const none = computed(() => q.value && ![...lib.icons, ...lib.flashImages, '帆刃', ...EFFECTS.map(e => e.name), ...packs.value.map(p => p.name)].some(hit));
const inUse = (p: Pack) => p.name === (p.kind === 'death' ? s.cues.death : p.kind === 'flash' ? s.flash.soundStyle : ({ kill: s.killSound, voice: s.killVoice, gun: s.gunSound, switch: s.switchSound, reload: s.reloadSound } as Partial<Record<SoundKind, { style: string | null }>>)[p.kind]?.style);
/** 用上一整套：给几把枪做的那种，就只换那几把 */
function use(p: Pack) {
  const guns = lib.sounds.filter(x => x.kind === p.kind && x.name === p.name).map(x => x.weapon);
  const x: Installed = { shelf: shelf(p), name: p.name, weapons: guns.includes(null) ? [] : guns.filter(g => g !== null) };
  edit(() => wear(x), p.kind === 'cue' ? `「${p.name}」用在了 ${p.cues.length} 个时机` : `${KIND[p.kind]}换成「${p.name}」`);
}
const listen = (p: Pack) => (p.kind === 'cue' ? play({ type: 'cue', cue: p.cues[0], style: p.name }) : play({ type: 'sound', kind: p.kind, style: p.name, weapon: p.weapon, level: p.levels.at(-1) ?? 1 }));
const tryFx = (k: string) => { edit(() => { s.effects.preset = k as never; s.effects.on = true; }); go('home'); setTimeout(() => kill(5), 60); };
const useIcon = (n: string | null) => { edit(() => { s.killIcon.style = n; s.killIcon.on = true; }); go('icon'); setTimeout(() => kill(5, { quiet: true }), 60); };
const menu = ref(''), naming = ref(''), sure = ref(false);
const openMenu = (k: string, name: string) => { menu.value = menu.value === k ? '' : k; naming.value = name; sure.value = false; };
const shelf = (p: Pack): Shelf => ({ type: 'sound', kind: p.kind });
async function after(say: string) { menu.value = ''; clearUndo(); await fresh(); toast(say); }
async function rename(at: Shelf, from: string) {
  const to = naming.value.trim();
  if (!to || to === from) return void (menu.value = '');
  await flush();
  try { await call({ cmd: 'renameStyle', shelf: at, from, to }); await after(`改名叫「${to}」了`); } catch (e) { toast(typeof e === 'string' ? e : '没改成'); }
}
const got = computed(() => box.report?.styles ?? []);
const wearOne = (x: Installed) => { edit(() => wear(x), `「${x.name}」用上了`); go(shelfPage(x.shelf)); };
const wearAll = () => edit(() => got.value.forEach(wear), `${got.value.length} 套都用上了`);
const undoing = ref(false);
/** 装错了：把刚装的全部删到回收站 */
async function takeBack() {
  if (!undoing.value) return void (undoing.value = true);
  undoing.value = false;
  await flush();
  let n = 0;
  for (const x of got.value) await call({ cmd: 'removeStyle', shelf: x.shelf, name: x.name }).then(() => n++, () => {});
  box.report = null;
  await after(`刚装的 ${n} 套删到回收站了`);
}
async function give(at: Shelf, name: string) {
  menu.value = '';
  const path = await chooseSave(`${name}.zip`);
  if (path) try { await call({ cmd: 'exportStyle', shelf: at, name, path }); toast('存成压缩包了，别人拖进软件就能用'); } catch (e) { toast(typeof e === 'string' ? e : '没存成'); }
}
const show = (at: Shelf, name: string) => { menu.value = ''; void call({ cmd: 'openStyle', shelf: at, name }).catch(e => toast(typeof e === 'string' ? e : '文件夹打不开')); };
/** 社区里对应的那一类 */
const web = computed(() => ui.links[`community/${tab.value}`] ?? ui.links.community);
// 自己在文件夹里放了东西，切回来就能看到
const rescan = () => void call({ cmd: 'rescan' }).catch(() => {});
onMounted(() => { rescan(); addEventListener('focus', rescan); });
onBeforeUnmount(() => removeEventListener('focus', rescan));
async function remove(at: Shelf, name: string) {
  if (!sure.value) return void (sure.value = true);
  await flush();
  try { await call({ cmd: 'removeStyle', shelf: at, name }); await after(`「${name}」删到回收站了`); } catch (e) { toast(typeof e === 'string' ? e : '没删掉'); }
}
</script>
<template>
  <div class="wrap">
    <div class="hd"><h1>素材库</h1><p>装声音包、图标包，或者换一个已经装好的</p></div>
    <div class="drop" :class="{ over: box.over }"><div><h2>{{ box.busy ? '正在装…' : '把下载的素材包拖进来' }}</h2><small>压缩包不用解压，软件会自己认是声音还是图标。短视频、动图也能做成击杀图标</small></div><button class="btn go" :disabled="box.busy" @click="choose().then(take)">选择文件</button><button class="btn" :disabled="box.busy" @click="choose(true).then(take)">选择文件夹</button></div>
    <div class="bar"><button v-if="web" class="btn" @click="openUrl(web)">去社区找素材</button><button class="btn" :aria-pressed="mk.on" @click="mk.on ? (mk.on = false) : own([])">用自己的声音做一套</button><button class="btn" @click="go('icon', undefined, { name: '自己做图标、换某一格', more: '自己做图标、换某一格' })">自己做击杀图标</button><button class="lnk end" @click="call({ cmd: 'openFolder', what: 'library' }).catch(() => {})">打开素材文件夹</button></div>
    <Make />
    <section v-if="box.report" class="pane rep" role="status"><h2 v-if="got.length">装好了</h2><p v-for="d in got.length && got.length <= 8 ? [] : box.report.done" :key="d">✓ {{ d }}</p><p v-for="d in box.report.skipped" :key="d" class="no">没装：{{ d }}</p>
      <div v-if="got.length && got.length <= 8" class="got"><div v-for="x in got" :key="x.shelf.type + x.name" class="row"><span>{{ x.name }}<small>{{ shelfName(x.shelf) }}{{ x.weapons.length ? `・${x.weapons.length > 2 ? `${x.weapons.length} 把枪` : x.weapons.map(gunName).join('、')}` : '' }}</small></span><button class="btn" :class="{ go: got.length === 1 }" @click="wearOne(x)">现在就用</button></div></div>
      <div class="bar"><button v-if="got.length > 1 && together(got)" class="btn go" @click="wearAll">全部用上</button><button v-if="got.length" class="btn" :class="{ danger: undoing }" @click="takeBack">{{ undoing ? '真的删掉' : '装错了，删掉刚装的' }}</button><button class="lnk end" @click="box.report = null">知道了</button></div></section>
    <div class="tabs" role="tablist"><button role="tab" :aria-selected="tab === 'all'" @click="tab = 'all'">全部</button><button role="tab" :aria-selected="tab === 'icon'" @click="tab = 'icon'">击杀图标</button><button role="tab" :aria-selected="tab === 'fx'" @click="tab = 'fx'">屏幕特效</button><button v-if="lib.flashImages.length" role="tab" :aria-selected="tab === 'flashImage'" @click="tab = 'flashImage'">闪光图</button><button v-for="k in kinds" :key="k" role="tab" :aria-selected="tab === k" @click="tab = k">{{ KIND[k] }}</button></div>
    <input v-if="many" v-model="q" class="txt wide" type="search" placeholder="按名字找" aria-label="按名字找素材" /><p v-if="none" class="note">没有名字里带「{{ q }}」的。</p>
    <div class="lib">
      <template v-if="tab === 'all' || tab === 'icon'"><article v-for="n in [null, ...lib.icons].filter(n => hit(n ?? '帆刃'))" :key="'i' + n" class="tile"><Thumb :icon="n ?? ''" :w="460" :h="284" /><div><span><b>{{ n ?? '帆刃' }}</b><small>击杀图标</small></span><small v-if="s.killIcon.style === n">使用中</small><button v-else class="btn" @click="useIcon(n)">使用</button><StyleMenu v-if="n" v-model="naming" :open="menu === 'i' + n" :name="n" :sure="sure" @toggle="openMenu('i' + n, n)" @rename="rename({ type: 'icon' }, n)" @remove="remove({ type: 'icon' }, n)"><button type="button" class="btn" @click="give({ type: 'icon' }, n)">存成压缩包</button><button type="button" class="btn" @click="show({ type: 'icon' }, n)">看文件</button></StyleMenu></div></article></template>
      <template v-if="tab === 'all' || tab === 'fx'"><article v-for="e in EFFECTS.filter(e => hit(e.name))" :key="e.key" class="tile"><Thumb :effect="e.key" :w="460" :h="284" /><div><span><b>{{ e.name }}</b><small>屏幕特效</small></span><small v-if="s.effects.preset === e.key">使用中</small><button v-else class="btn" @click="tryFx(e.key)">使用</button></div></article></template>
      <template v-if="tab === 'all' || tab === 'flashImage'"><article v-for="n in lib.flashImages.filter(hit)" :key="'f' + n" class="tile"><img class="ph" :src="flashUrl(n)" alt="" loading="lazy" /><div><span><b :title="n">{{ n }}</b><small>闪光图</small></span><small v-if="s.flash.image === n">使用中</small><button v-else class="btn" @click="wearOne({ shelf: { type: 'flashImage' }, name: n, weapons: [] })">使用</button><StyleMenu v-model="naming" :open="menu === 'f' + n" :name="n" :sure="sure" @toggle="openMenu('f' + n, n)" @rename="rename({ type: 'flashImage' }, n)" @remove="remove({ type: 'flashImage' }, n)"><button type="button" class="btn" @click="give({ type: 'flashImage' }, n)">存成压缩包</button><button type="button" class="btn" @click="show({ type: 'flashImage' }, n)">看文件</button></StyleMenu></div></article></template>
      <article v-for="p in packs.filter(p => hit(p.name))" :key="p.kind + p.name" class="tile snd"><button class="bigplay" :aria-label="`试听 ${p.name}`" @click="listen(p)"><Bars :kind="p.kind" :name="p.name" :weapon="p.weapon" :levels="[p.levels.at(-1) ?? 1]" /></button><div><span><b :title="p.name">{{ p.name }}</b><small>{{ KIND[p.kind] }}<template v-if="p.weapon && packs.filter(x => x.kind === p.kind && x.name === p.name).length === 1">・{{ gunName(p.weapon) }}</template></small></span><small v-if="inUse(p)">使用中</small><button v-else class="btn" @click="use(p)">使用</button><button v-if="GO[p.kind] === 'cues'" class="ic sm" title="去调" :aria-label="`去调「${p.name}」用在哪`" @click="go('cues')">›</button><StyleMenu v-model="naming" :open="menu === p.kind + p.name" :name="p.name" :sure="sure" @toggle="openMenu(p.kind + p.name, p.name)" @rename="rename(shelf(p), p.name)" @remove="remove(shelf(p), p.name)"><button type="button" class="btn" @click="give(shelf(p), p.name)">存成压缩包</button><button type="button" class="btn" @click="show(shelf(p), p.name)">看文件</button></StyleMenu></div></article>
    </div>
  </div>
</template>
