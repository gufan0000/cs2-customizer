<script setup lang="ts">
import { computed, ref } from 'vue';
import { call, choose } from '../core';
import type { Pack } from '../gen/Pack';
import type { Shelf } from '../gen/Shelf';
import type { SoundKind } from '../gen/SoundKind';
import { gunName, type PageId } from '../catalog';
import { EFFECTS } from '../fx';
import { forget } from '../icons';
import { dropCurves, play } from '../sound';
import { kill } from '../stage';
import { clearUndo, edit, flush, go, lib, refreshLib, s, toast } from '../store';
import { box, take } from '../take';
import StyleMenu from '../parts/StyleMenu.vue';
import Bars from '../parts/Bars.vue';
import Thumb from '../parts/Thumb.vue';
const KIND: Record<SoundKind, string> = { kill: '击杀音效', voice: '击杀语音', gun: '枪声', switch: '切枪声', reload: '换弹声', death: '被击杀', grenade: '投掷物', cue: '回合和 C4', flash: '闪光' };
const GO: Record<SoundKind, PageId> = { kill: 'kill', voice: 'voice', gun: 'gun', switch: 'swap', reload: 'swap', death: 'cues', grenade: 'cues', cue: 'cues', flash: 'flash' };
const tab = ref<'all' | 'icon' | 'fx' | SoundKind>('all');
const kinds = computed(() => (Object.keys(KIND) as SoundKind[]).filter(k => lib.sounds.some(p => p.kind === k)));
const packs = computed(() => { const seen = new Map<string, Pack>(); for (const p of lib.sounds) if (tab.value === 'all' || tab.value === p.kind) { const k = p.kind + '/' + p.name; if (!seen.has(k)) seen.set(k, p); } return [...seen.values()]; });
const q = ref(''), hit = (n: string) => n.toLowerCase().includes(q.value.trim().toLowerCase());
const many = computed(() => lib.icons.length + new Set(lib.sounds.map(p => p.kind + p.name)).size > 12);
const none = computed(() => q.value && ![...lib.icons, '帆刃', ...EFFECTS.map(e => e.name), ...packs.value.map(p => p.name)].some(hit));
const inUse = (p: Pack) => ({ kill: s.killSound, voice: s.killVoice, gun: s.gunSound, switch: s.switchSound, reload: s.reloadSound } as Partial<Record<SoundKind, { style: string | null }>>)[p.kind]?.style === p.name;
function use(p: Pack) {
  const t = ({ kill: s.killSound, voice: s.killVoice, gun: s.gunSound, switch: s.switchSound, reload: s.reloadSound } as Partial<Record<SoundKind, { style: string | null; on: boolean }>>)[p.kind];
  if (!t) return go(GO[p.kind]);
  edit(() => Object.assign(t, { style: p.name, on: true }), `${KIND[p.kind]}换成「${p.name}」`);
}
const listen = (p: Pack) => (p.kind === 'cue' ? play({ type: 'cue', cue: p.cues[0], style: p.name }) : play({ type: 'sound', kind: p.kind, style: p.name, weapon: p.weapon, level: p.levels.at(-1) ?? 1 }));
const tryFx = (k: string) => { edit(() => { s.effects.preset = k as never; s.effects.on = true; }); go('home'); setTimeout(() => kill(5), 60); };
const useIcon = (n: string | null) => { edit(() => { s.killIcon.style = n; s.killIcon.on = true; }); go('icon'); setTimeout(() => kill(5, { quiet: true }), 60); };
const menu = ref(''), naming = ref(''), sure = ref(false);
const openMenu = (k: string, name: string) => { menu.value = menu.value === k ? '' : k; naming.value = name; sure.value = false; };
const shelf = (p: Pack): Shelf => ({ type: 'sound', kind: p.kind });
async function after(say: string) { menu.value = ''; clearUndo(); forget(); dropCurves(); await refreshLib(); toast(say); }
async function rename(at: Shelf, from: string) {
  const to = naming.value.trim();
  if (!to || to === from) return void (menu.value = '');
  await flush();
  try { await call({ cmd: 'renameStyle', shelf: at, from, to }); await after(`改名叫「${to}」了`); } catch (e) { toast(typeof e === 'string' ? e : '没改成'); }
}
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
    <section v-if="box.report" class="pane rep" role="status"><p v-for="d in box.report.done" :key="d">✓ {{ d }}</p><p v-for="d in box.report.skipped" :key="d" class="no">没装：{{ d }}</p><button class="lnk end" @click="box.report = null">知道了</button></section>
    <div class="tabs" role="tablist"><button role="tab" :aria-selected="tab === 'all'" @click="tab = 'all'">全部</button><button role="tab" :aria-selected="tab === 'icon'" @click="tab = 'icon'">击杀图标</button><button role="tab" :aria-selected="tab === 'fx'" @click="tab = 'fx'">屏幕特效</button><button v-for="k in kinds" :key="k" role="tab" :aria-selected="tab === k" @click="tab = k">{{ KIND[k] }}</button></div>
    <input v-if="many" v-model="q" class="txt wide" type="search" placeholder="按名字找" aria-label="按名字找素材" /><p v-if="none" class="note">没有名字里带「{{ q }}」的。</p>
    <div class="lib">
      <template v-if="tab === 'all' || tab === 'icon'"><article v-for="n in [null, ...lib.icons].filter(n => hit(n ?? '帆刃'))" :key="'i' + n" class="tile"><Thumb :icon="n ?? ''" :w="460" :h="284" /><div><span><b>{{ n ?? '帆刃' }}</b><small>击杀图标</small></span><small v-if="s.killIcon.style === n">使用中</small><button v-else class="btn" @click="useIcon(n)">使用</button><StyleMenu v-if="n" v-model="naming" :open="menu === 'i' + n" :name="n" :sure="sure" @toggle="openMenu('i' + n, n)" @rename="rename({ type: 'icon' }, n)" @remove="remove({ type: 'icon' }, n)" /></div></article></template>
      <template v-if="tab === 'all' || tab === 'fx'"><article v-for="e in EFFECTS.filter(e => hit(e.name))" :key="e.key" class="tile"><Thumb :effect="e.key" :w="460" :h="284" /><div><span><b>{{ e.name }}</b><small>屏幕特效</small></span><small v-if="s.effects.preset === e.key">使用中</small><button v-else class="btn" @click="tryFx(e.key)">使用</button></div></article></template>
      <article v-for="p in packs.filter(p => hit(p.name))" :key="p.kind + p.name" class="tile snd"><button class="bigplay" :aria-label="`试听 ${p.name}`" @click="listen(p)"><Bars :kind="p.kind" :name="p.name" :weapon="p.weapon" :levels="[p.levels.at(-1) ?? 1]" /></button><div><span><b :title="p.name">{{ p.name }}</b><small>{{ KIND[p.kind] }}<template v-if="p.weapon && packs.filter(x => x.kind === p.kind && x.name === p.name).length === 1">・{{ gunName(p.weapon) }}</template></small></span><small v-if="inUse(p)">使用中</small><button v-else class="btn" @click="use(p)">{{ GO[p.kind] === 'cues' || p.kind === 'flash' ? '去设置' : '使用' }}</button><StyleMenu v-model="naming" :open="menu === p.kind + p.name" :name="p.name" :sure="sure" @toggle="openMenu(p.kind + p.name, p.name)" @rename="rename(shelf(p), p.name)" @remove="remove(shelf(p), p.name)" /></div></article>
    </div>
  </div>
</template>
