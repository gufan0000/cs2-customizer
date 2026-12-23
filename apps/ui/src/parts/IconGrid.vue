<script setup lang="ts">
// 一格一格做击杀图标：一杀到五杀各一格，爆头可以另放。点一格，再在下面换图、改时长、删掉
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue';
import { SHOUT } from '../catalog';
import { call, choose } from '../core';
import type { IconAct } from '../gen/IconAct';
import type { IconInfo } from '../gen/IconInfo';
import { onSheet } from '../icons';
import { fx, kill } from '../stage';
import { edit, flush, lib, s, toast } from '../store';
import { fresh } from '../take';
import Row from './Row.vue';
import Slide from './Slide.vue';
import Sw from './Sw.vue';
const info = ref<IconInfo[]>([]), at = reactive({ level: 1, headshot: false }), busy = ref(false), sure = ref(false), name = ref('');
const cut = reactive({ trim: true, key: false, near: 24, grid: false, cols: 5, rows: 5 });
const style = computed(() => s.killIcon.style);
const has = (level: number, headshot: boolean) => info.value.find(x => x.slot.level === level && x.slot.headshot === headshot);
const now = computed(() => has(at.level, at.headshot));
const box = ref<HTMLElement>();
async function look() { info.value = style.value ? await call<IconInfo[]>({ cmd: 'iconInfo', style: style.value }).catch(() => []) : []; paint(); }
function paint() { requestAnimationFrame(() => box.value?.querySelectorAll('canvas').forEach(c => { const n = +c.dataset.n!, h = c.dataset.h === '1'; if (style.value && fx?.ready) fx.badge(c, n, style.value, undefined, h, true); })); }
watch(style, () => { sure.value = false; void look(); }, { immediate: true });
watch(at, () => (sure.value = false));
let off = () => {};
onMounted(() => { const f = onSheet(paint); off = () => void f(); });
onBeforeUnmount(() => off());
async function act(a: IconAct, say: string, to = style.value) {
  if (!to) return;
  busy.value = true;
  try {
    await flush();
    await call({ cmd: 'editIcon', style: to, slot: { ...at }, act: a });
    await fresh();
    if (to !== style.value) edit(() => Object.assign(s.killIcon, { style: to, on: true }));
    await look();
    if (a.type !== 'remove') kill(at.level, { head: at.headshot, quiet: true, force: 'icon' });
    else if (!lib.icons.includes(to)) edit(() => (s.killIcon.style = null));
    if (say) toast(say);
  } catch (e) { toast(typeof e === 'string' ? e : '这个文件做不成图标，换一个试试'); }
  busy.value = false;
}
async function put(to = style.value) {
  const [path] = await choose();
  if (path) await act({ type: 'put', path, cut: { trim: cut.trim, key: cut.key ? cut.near : null, grid: cut.grid ? [cut.cols, cut.rows] : null } }, '放进去了', to);
}
function make() {
  const n = name.value.trim();
  if (!n) return toast('先给这一套起个名字');
  const old = lib.icons.find(x => x.toLowerCase() === n.toLowerCase());
  if (old) return toast(`已经有一套叫「${old}」了，换个名字`);
  Object.assign(at, { level: 1, headshot: false });
  void put(n).then(() => { if (style.value === n) name.value = ''; });
}
const ms = computed({ get: () => now.value?.ms ?? 1000, set: v => { if (now.value) now.value.ms = v; } });
const drop = () => { if (!sure.value) return void (sure.value = true); sure.value = false; void act({ type: 'remove' }, '删到回收站了'); };
</script>
<template>
  <div class="ig">
    <template v-if="style">
      <div ref="box" class="igs"><template v-for="h in [false, true]" :key="`${h}`"><small>{{ h ? '爆头' : '普通' }}</small><button v-for="n in 5" :key="n" :aria-pressed="at.level === n && at.headshot === h" :aria-label="SHOUT[n] + (h ? '爆头' : '') + (has(n, h) ? '' : '，还没有图')" @click="Object.assign(at, { level: n, headshot: h })"><canvas v-show="has(n, h)" :data-n="n" :data-h="h ? 1 : 0" width="96" height="72" aria-hidden="true"></canvas><i v-if="!has(n, h)">＋</i></button></template></div>
      <p class="note">{{ now ? `${SHOUT[at.level]}${at.headshot ? '爆头' : ''}，${now.frames > 1 ? `${now.frames} 帧` : '不会动的图'}` : at.headshot ? '这一格没有图，爆头时放普通的那张' : '这一格没有图，放前面有的最高一格' }}</p>
      <Slide v-if="now" v-model="ms" name="播多久" :min="0.3" :max="5" :step="0.1" :times="0.001" unit=" 秒" @done="act({ type: 'time', ms }, '')" />
      <div class="bar"><button class="btn go" :disabled="busy" @click="put()">{{ busy ? '正在做…' : now ? '换一张' : '放图片、动图或视频' }}</button><button v-if="now" class="btn" :class="{ danger: sure }" :disabled="busy" @click="drop">{{ sure ? '真的删掉' : '删掉这格' }}</button></div>
    </template>
    <form class="bar" @submit.prevent="make"><input v-model="name" class="txt wide" type="text" maxlength="40" placeholder="起个名字，新做一套" aria-label="新做的这一套叫什么" /><button class="btn" :disabled="busy">选图开始做</button></form>
    <Row name="裁掉四周空白"><Sw v-model="cut.trim" label="裁掉四周空白" /></Row>
    <Row name="去掉纯色背景" say="绿幕、黑底的视频打开它"><Sw v-model="cut.key" label="去掉纯色背景" /></Row><Slide v-if="cut.key" v-model="cut.near" name="去得多狠" :min="0" :max="128" />
    <Row name="图里已经拼好很多格" say="别人做好的一整张动画图"><Sw v-model="cut.grid" label="图里已经拼好很多格" /></Row><template v-if="cut.grid"><Slide v-model="cut.cols" name="横着几格" :min="1" :max="64" /><Slide v-model="cut.rows" name="竖着几格" :min="1" :max="64" /></template>
  </div>
</template>
