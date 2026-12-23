<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';
import type { BoardStatus } from '../gen/BoardStatus';
import type { Forward } from '../gen/Forward';
import { call, choose, openUrl } from '../core';
import { edit, flush, s, toast, ui } from '../store';
import { slots } from '../take';
import Head from '../parts/Head.vue';
import KeyPick from '../parts/KeyPick.vue';
import More from '../parts/More.vue';
import Row from '../parts/Row.vue';
import Seg from '../parts/Seg.vue';
import Slide from '../parts/Slide.vue';
import Sw from '../parts/Sw.vue';
const mics = ref<string[]>([]), open = ref(-1);
const st = ref<BoardStatus | null>(null);
const look = async () => { st.value = await call<BoardStatus>({ cmd: 'board' }).catch(() => null); };
let timer = 0;
onMounted(async () => { void look(); timer = window.setInterval(look, 2000); mics.value = await call<string[]>({ cmd: 'microphones' }).catch(() => []); });
onBeforeUnmount(() => clearInterval(timer));
const hear = async (index: number) => { await flush(); await call({ cmd: 'playSlot', index }).catch(e => toast(typeof e === 'string' ? e : '这一声放不出来')); };
async function add() {
  const got = await choose();
  if (!got.length) return;
  slots(got);
  open.value = s.soundboard.slots.length - 1;
}
/** 按键、音量都不动，只换文件 */
async function swap(i: number) {
  const [path] = await choose();
  if (path) edit(() => { s.soundboard.slots[i].path = path; }, `「${s.soundboard.slots[i].name}」换了声音`);
}
const slotKey = (i: number) => ({ modelValue: s.soundboard.slots[i].key || null, 'onUpdate:modelValue': (k: string | null) => (s.soundboard.slots[i].key = k ?? '') });
const FWD: [keyof Omit<Forward, 'on'>, string][] = [['killSound', '击杀音效'], ['killVoice', '击杀语音'], ['gunSound', '枪声'], ['switchSound', '切枪声'], ['reloadSound', '换弹声'], ['death', '被击杀'], ['cues', '回合和 C4']];
</script>
<template>
  <div class="wrap">
    <Head fn="board" />
    <section v-if="st && !st.cable" class="pane"><h2>还差一步，队友才听得到</h2><p>要装一个免费的小驱动 VB-Cable，它把声音送进语音。装好后重启电脑，回到这里就会自动认出来。</p><div class="bar"><button class="btn go" @click="openUrl(ui.links.cable ?? 'https://vb-audio.com/Cable/')">去下载 VB-Cable</button></div></section>
    <p v-else-if="st" class="note">在 CS2 的语音设置里，把麦克风选成「CABLE Output」。你平时说话的声音也会从这里送过去{{ st.microphone ? `，现在用的是「${st.microphone}」` : '，但是没有找到你的麦克风' }}。</p>
    <div class="two">
      <section class="pane list"><div v-for="(b, i) in s.soundboard.slots" :key="i"><Row :name="b.name || '没起名'"><KeyPick v-bind="slotKey(i)" :label="`放声音：${b.name}`" /><button class="ic sm" :aria-label="`放一下 ${b.name}`" title="放一下" @click="hear(i)">▶</button><button class="ic sm" :aria-expanded="open === i" :aria-label="`调整 ${b.name}`" title="调整" @click="open = open === i ? -1 : i">⋯</button></Row><div v-if="open === i" class="sub"><Row name="名字"><input v-model="b.name" class="txt" type="text" maxlength="16" aria-label="名字" /></Row><Slide v-model="b.volume" name="音量" :min="0" :max="200" :times="100" unit="%" /><span class="bar"><button class="lnk end" @click="swap(i)">换个声音文件</button><button class="lnk end" @click="edit(() => s.soundboard.slots.splice(i, 1), `删掉了「${b.name}」`); open = -1">删掉</button></span></div></div>
        <p v-if="!s.soundboard.slots.length" class="note">还没有声音。添加几个音频文件，再给每个设一个按键。</p><div class="bar"><button class="btn go" @click="add">添加声音</button></div></section>
      <section class="pane"><Slide v-model="s.soundboard.volume" name="队友音量" :min="0" :max="200" :times="100" unit="%" /><Row name="自己也听到"><Sw v-model="s.soundboard.hearSelf" label="自己也听到" /></Row><Row name="自动按住开麦键" say="放声音时帮你按住，放完松开"><Sw v-model="s.soundboard.ptt" label="自动按住开麦键" /></Row><Row v-if="s.soundboard.ptt" name="游戏里的开麦键"><KeyPick v-model="s.soundboard.pttKey as string | null" label="游戏里的开麦键" /></Row><Row name="马上停下"><KeyPick v-model="s.soundboard.stopKey" label="停止放声音" clear /></Row>
        <More><span>放声音时你说的话</span><Seg v-model="s.soundboard.mode" label="放声音时你说的话" :options="[['replace', '先盖住'], ['mix', '一起放'], ['auto', '自动']]" /><Slide v-model="s.soundboard.pttReleaseMs" name="多久后松开" :min="0" :max="2000" :step="50" unit=" 毫秒" /><Row name="你的麦克风"><select :value="s.soundboard.microphone ?? ''" aria-label="你的麦克风" @change="s.soundboard.microphone = ($event.target as HTMLSelectElement).value || null"><option value="">系统默认的</option><option v-if="s.soundboard.microphone && !mics.includes(s.soundboard.microphone)" :value="s.soundboard.microphone">{{ s.soundboard.microphone }}（没插上）</option><option v-for="m in mics" :key="m" :value="m">{{ m }}</option></select></Row></More>
        <More name="让队友听到击杀音效这些"><Row name="打开"><Sw v-model="s.soundboard.forward.on" label="让队友听到击杀音效这些" /></Row><div v-if="s.soundboard.forward.on && !s.soundboard.on" class="bar"><p class="note">要先打开这一页的总开关，队友才听得到。</p><button class="btn go" @click="edit(() => (s.soundboard.on = true), '「按键放声音」打开了')">打开它</button></div><template v-if="s.soundboard.forward.on"><Row v-for="[k, n] in FWD" :key="k" :name="n"><Sw v-model="s.soundboard.forward[k]" :label="n" /></Row></template></More></section>
    </div>
  </div>
</template>
