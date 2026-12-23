<script setup lang="ts">
// 用自己的音频拼一套声音：起名字、选用在哪、给每个文件定位置，装好就用上
import { computed, ref, watch } from 'vue';
import { GUNS, SHOUT, THROWN } from '../catalog';
import { call, choose } from '../core';
import type { Cue } from '../gen/Cue';
import type { Installed } from '../gen/Installed';
import type { SoundKind } from '../gen/SoundKind';
import { dropCurves, hush, play } from '../sound';
import { edit, flush, refreshLib } from '../store';
import { AUDIO, mk, own } from '../take';
import { CUES, KIND, wear } from '../wear';
import Row from './Row.vue';
const el = ref<HTMLElement>(), busy = ref(false), why = ref('');
const steps = computed(() => mk.kind === 'kill' || mk.kind === 'voice');
const must = computed(() => ['gun', 'switch', 'reload', 'grenade'].includes(mk.kind));
/** 这一类能给哪些枪用 */
const guns = computed(() => {
  const all = GUNS.flatMap(g => g[1]), thrown = ['hegrenade', 'molotov', 'incgrenade'];
  if (mk.kind === 'grenade') return [...all.filter(g => thrown.includes(g.id)), ...THROWN];
  if (mk.kind === 'switch') return [...all, ...THROWN];
  return all.filter(g => mk.kind === 'kill' || mk.kind === 'voice' || !(g.id === 'knife' || thrown.includes(g.id) || (mk.kind === 'reload' && g.id === 'taser')));
});
watch(guns, l => { if (mk.weapon && !l.some(g => g.id === mk.weapon)) mk.weapon = ''; });
watch(() => mk.on, v => (v || hush()) && requestAnimationFrame(() => el.value?.scrollIntoView({ block: 'start', behavior: 'smooth' })), { immediate: true });
const HINT: Partial<Record<SoundKind, string>> = { kill: '一杀到五杀各放一个。只有一个文件也行，几杀都放它', voice: '一杀到五杀各放一个。只有一个文件也行，几杀都放它', gun: '放好几个的话，每次开枪随机挑一个', death: '放好几个的话，每次随机挑一个', flash: '放好几个的话，按你选的顺序轮着放', cue: '给每个声音选一个时机' };
const add = async () => own((await choose()).filter(f => AUDIO.test(f)));
async function done() {
  why.value = !mk.name.trim() ? '先起个名字' : must.value && !mk.weapon ? '选一下给哪把枪用' : !mk.files.length ? '先加几个声音' : '';
  if (why.value) return;
  busy.value = true;
  try {
    await flush();
    const got = await call<Installed>({ cmd: 'makeStyle', make: { name: mk.name.trim(), kind: mk.kind, weapon: mk.weapon || null, files: mk.files.map(f => ({ path: f.path, level: steps.value ? +f.level[0] : null, headshot: steps.value && f.level.endsWith('h'), cue: mk.kind === 'cue' ? (f.cue as Cue) : null })) } });
    dropCurves();
    await refreshLib();
    mk.on = false;
    mk.files = [];
    edit(() => wear(got), `「${got.name}」做好了，已经用上`);
  } catch (e) { why.value = typeof e === 'string' ? e : '没做成，换个名字或换几个文件再试'; }
  busy.value = false;
}
</script>
<template>
  <section v-if="mk.on" ref="el" class="pane make" aria-label="用自己的声音做一套">
    <div class="bar sp"><h2>用自己的声音做一套</h2><button class="lnk" @click="mk.on = false">先不做了</button></div>
    <Row name="起个名字"><input v-model="mk.name" class="txt" type="text" maxlength="40" placeholder="比如「我的五杀」" aria-label="这一套的名字" /></Row>
    <Row name="用在哪"><select v-model="mk.kind" aria-label="用在哪"><option v-for="(n, k) in KIND" :key="k" :value="k">{{ n }}</option></select></Row>
    <Row v-if="must || steps" :name="mk.kind === 'grenade' ? '给哪种投掷物' : '给哪把枪'"><select v-model="mk.weapon" aria-label="给哪把枪"><option value="">{{ must ? '选一个' : '所有枪' }}</option><option v-for="g in guns" :key="g.id" :value="g.id">{{ g.name }}</option></select></Row>
    <p v-if="HINT[mk.kind]" class="note">{{ HINT[mk.kind] }}</p>
    <div v-for="(f, i) in mk.files" :key="f.path" class="mf"><button class="play" :aria-label="`试听 ${f.name}`" @click="play({ type: 'file', path: f.path })"><svg viewBox="0 0 12 14" aria-hidden="true"><path d="M1 0l11 7-11 7z" /></svg></button><span :title="f.path">{{ f.name }}</span>
      <select v-if="steps" v-model="f.level" :aria-label="`${f.name} 第几杀放`"><template v-for="n in 5" :key="n"><option :value="`${n}`">{{ SHOUT[n] }}</option></template><option v-for="n in 5" :key="n + 'h'" :value="`${n}h`">{{ SHOUT[n] }}（爆头）</option></select>
      <select v-else-if="mk.kind === 'cue'" v-model="f.cue" :aria-label="`${f.name} 什么时候放`"><option value="lowHealth">血量低</option><optgroup v-for="[g, t, l] in CUES" :key="g" :label="t"><option v-for="[c, n] in l" :key="c" :value="c">{{ n }}</option></optgroup></select>
      <button class="ic sm" :aria-label="`不要 ${f.name}`" title="不要这个" @click="mk.files.splice(i, 1)">×</button></div>
    <p v-if="why" class="note no" role="alert">{{ why }}</p>
    <div class="bar"><button class="btn" :disabled="busy" @click="add">＋ 加声音</button><button class="btn go" :disabled="busy || !mk.files.length" @click="done">{{ busy ? '正在做…' : '做好，用上' }}</button></div>
  </section>
</template>
