<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { call, choose, inApp } from '../core';
import type { ImportReport } from '../gen/ImportReport';
import type { Pack } from '../gen/Pack';
import type { Crosshair } from '../gen/Crosshair';
import type { Shelf } from '../gen/Shelf';
import type { Snapshot } from '../gen/Snapshot';
import type { SoundKind } from '../gen/SoundKind';
import { gunName, type PageId } from '../catalog';
import { EFFECTS } from '../fx';
import { forget } from '../icons';
import { dropCurves, play } from '../sound';
import { kill } from '../stage';
import { clearUndo, edit, flush, go, lib, refreshLib, s, toast } from '../store';
import StyleMenu from '../parts/StyleMenu.vue';
import Bars from '../parts/Bars.vue';
import Thumb from '../parts/Thumb.vue';
const KIND: Record<SoundKind, string> = { kill: '击杀音效', voice: '击杀语音', gun: '枪声', switch: '切枪声', reload: '换弹声', death: '被击杀', grenade: '投掷物', cue: '回合和 C4', flash: '闪光' };
const GO: Record<SoundKind, PageId> = { kill: 'kill', voice: 'voice', gun: 'gun', switch: 'swap', reload: 'swap', death: 'cues', grenade: 'cues', cue: 'cues', flash: 'flash' };
const tab = ref<'all' | 'icon' | 'fx' | SoundKind>('all'), over = ref(false), busy = ref(false), report = ref<ImportReport | null>(null);
const kinds = computed(() => (Object.keys(KIND) as SoundKind[]).filter(k => lib.sounds.some(p => p.kind === k)));
const packs = computed(() => { const seen = new Map<string, Pack>(); for (const p of lib.sounds) if (tab.value === 'all' || tab.value === p.kind) { const k = p.kind + '/' + p.name; if (!seen.has(k)) seen.set(k, p); } return [...seen.values()]; });
const inUse = (p: Pack) => ({ kill: s.killSound, voice: s.killVoice, gun: s.gunSound, switch: s.switchSound, reload: s.reloadSound } as Partial<Record<SoundKind, { style: string | null }>>)[p.kind]?.style === p.name;
function use(p: Pack) {
  const t = ({ kill: s.killSound, voice: s.killVoice, gun: s.gunSound, switch: s.switchSound, reload: s.reloadSound } as Partial<Record<SoundKind, { style: string | null; on: boolean }>>)[p.kind];
  if (!t) return go(GO[p.kind]);
  edit(() => Object.assign(t, { style: p.name, on: true }), `${KIND[p.kind]}换成「${p.name}」`);
}
const listen = (p: Pack) => (p.kind === 'cue' ? play({ type: 'cue', cue: p.cues[0], style: p.name }) : play({ type: 'sound', kind: p.kind, style: p.name, weapon: p.weapon, level: p.levels.at(-1) ?? 1 }));
const tryFx = (k: string) => { edit(() => { s.effects.preset = k as never; s.effects.on = true; }); go('home'); setTimeout(() => kill(5), 60); };
const useIcon = (n: string | null) => { edit(() => { s.killIcon.style = n; s.killIcon.on = true; }); go('icon'); setTimeout(() => kill(5, { quiet: true }), 60); };
async function take(paths: string[]) {
  if (!paths.length || busy.value) return;
  busy.value = true;
  try {
    // 方案和准心不是素材，各去各的地方
    for (const path of paths.filter(x => /\.fanpai$/i.test(x))) { const k = await call<Snapshot>({ cmd: 'importKit', path }); toast(`收到方案「${k.name}」，在「设置 › 备份和恢复」里换上`); }
    for (const path of paths.filter(x => /\.xchr$/i.test(x))) { const c = await call<Crosshair>({ cmd: 'importCrosshair', path }); edit(() => Object.assign(s.crosshair, c, { on: true }), '换成文件里的准心了'); }
  } catch (e) { toast(typeof e === 'string' ? e : '这个文件打不开'); }
  paths = paths.filter(x => !/\.(fanpai|xchr)$/i.test(x));
  if (!paths.length) return void (busy.value = false);
  try { report.value = await call<ImportReport>({ cmd: 'import', paths }); forget(); dropCurves(); await refreshLib(); } catch (e) { toast(typeof e === 'string' ? e : '没装成，换个文件再试'); }
  busy.value = false;
}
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
let off = () => {};
onMounted(async () => {
  if (!inApp) return;
  const { getCurrentWebview } = await import('@tauri-apps/api/webview');
  off = await getCurrentWebview().onDragDropEvent(e => { const t = e.payload.type; over.value = t === 'enter' || t === 'over'; if (e.payload.type === 'drop') void take(e.payload.paths); });
});
onBeforeUnmount(() => off());
</script>
<template>
  <div class="wrap">
    <div class="hd"><div><h1>素材库</h1><p>装声音包、图标包，或者换一个已经装好的</p></div></div>
    <div class="drop" :class="{ over }"><div><h2>{{ busy ? '正在装…' : '把下载的素材包拖进来' }}</h2><small>压缩包不用解压，软件会自己认是声音还是图标。短视频、动图也能做成击杀图标</small></div><button class="btn go" :disabled="busy" @click="choose().then(take)">选择文件</button><button class="btn" :disabled="busy" @click="choose(true).then(take)">选择文件夹</button></div>
    <section v-if="report" class="pane rep" role="status"><p v-for="d in report.done" :key="d">✓ {{ d }}</p><p v-for="d in report.skipped" :key="d" class="no">没装：{{ d }}</p><button class="lnk end" @click="report = null">知道了</button></section>
    <div class="tabs" role="tablist"><button role="tab" :aria-selected="tab === 'all'" @click="tab = 'all'">全部</button><button role="tab" :aria-selected="tab === 'icon'" @click="tab = 'icon'">击杀图标</button><button role="tab" :aria-selected="tab === 'fx'" @click="tab = 'fx'">屏幕特效</button><button v-for="k in kinds" :key="k" role="tab" :aria-selected="tab === k" @click="tab = k">{{ KIND[k] }}</button></div>
    <div class="lib">
      <template v-if="tab === 'all' || tab === 'icon'"><article v-for="n in [null, ...lib.icons]" :key="'i' + n" class="tile"><Thumb :icon="n ?? ''" :w="460" :h="284" /><div><span><b>{{ n ?? '帆刃' }}</b><small>击杀图标</small></span><small v-if="s.killIcon.style === n">使用中</small><button v-else class="btn" @click="useIcon(n)">使用</button><StyleMenu v-if="n" v-model="naming" :open="menu === 'i' + n" :name="n" :sure="sure" @toggle="openMenu('i' + n, n)" @rename="rename({ type: 'icon' }, n)" @remove="remove({ type: 'icon' }, n)" /></div></article></template>
      <template v-if="tab === 'all' || tab === 'fx'"><article v-for="e in EFFECTS" :key="e.key" class="tile"><Thumb :effect="e.key" :w="460" :h="284" /><div><span><b>{{ e.name }}</b><small>屏幕特效</small></span><small v-if="s.effects.preset === e.key">使用中</small><button v-else class="btn" @click="tryFx(e.key)">使用</button></div></article></template>
      <article v-for="p in packs" :key="p.kind + p.name" class="tile snd"><button class="bigplay" :aria-label="`试听 ${p.name}`" @click="listen(p)"><Bars :kind="p.kind" :name="p.name" :weapon="p.weapon" :levels="[p.levels.at(-1) ?? 1]" /></button><div><span><b>{{ p.name }}</b><small>{{ KIND[p.kind] }}<template v-if="p.weapon && packs.filter(x => x.kind === p.kind && x.name === p.name).length === 1">・{{ gunName(p.weapon) }}</template></small></span><small v-if="inUse(p)">使用中</small><button v-else class="btn" @click="use(p)">{{ GO[p.kind] === 'cues' || p.kind === 'flash' ? '去设置' : '使用' }}</button><StyleMenu v-model="naming" :open="menu === p.kind + p.name" :name="p.name" :sure="sure" @toggle="openMenu(p.kind + p.name, p.name)" @rename="rename(shelf(p), p.name)" @remove="remove(shelf(p), p.name)" /></div></article>
    </div>
  </div>
</template>
