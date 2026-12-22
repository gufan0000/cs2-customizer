<script setup lang="ts">
import { edit, s } from '../store';
import Head from '../parts/Head.vue';
import KeyPick from '../parts/KeyPick.vue';
import Row from '../parts/Row.vue';
import Slide from '../parts/Slide.vue';
import Sw from '../parts/Sw.vue';
import { ref } from 'vue';
const READY = [['默认', 60, 1, 1, -1], ['电竞常用', 68, 2.5, 0, -1.5], ['靠右靠下', 68, 2.5, -2, -2], ['离得更远', 68, 2.5, 2, -2]] as const;
const i = ref(0);
const add = () => { if (s.viewmodel.presets.length >= 5) return; edit(() => { s.viewmodel.presets.push({ name: `位置 ${s.viewmodel.presets.length + 1}`, key: null, fov: 68, x: 2.5, y: 0, z: -1.5 }); }); i.value = s.viewmodel.presets.length - 1; };
const del = () => { edit(() => { s.viewmodel.presets.splice(i.value, 1); }, '删掉了'); i.value = Math.max(0, i.value - 1); };
</script>
<template>
  <div class="wrap narrow">
    <Head fn="view" />
    <section class="pane">
      <div class="bar"><button v-for="(p, k) in s.viewmodel.presets" :key="k" class="btn" :aria-pressed="i === k" @click="i = k">{{ p.name }}</button><button v-if="s.viewmodel.presets.length < 5" class="btn" @click="add">＋ 添加一个</button></div>
      <p v-if="!s.viewmodel.presets.length" class="note">先添加一个位置，再给它设个按键。游戏里按一下就换过去。</p>
      <template v-if="s.viewmodel.presets[i]">
        <Row name="名字"><input v-model="s.viewmodel.presets[i].name" class="txt" type="text" maxlength="12" aria-label="名字" /></Row>
        <Row name="按哪个键换过去"><KeyPick v-model="s.viewmodel.presets[i].key" :label="`持枪位置：${s.viewmodel.presets[i].name}`" clear /></Row>
        <span>从现成的开始</span><div class="bar"><button v-for="[n, fov, x, y, z] in READY" :key="n" class="btn" @click="Object.assign(s.viewmodel.presets[i], { fov, x, y, z })">{{ n }}</button></div>
        <Slide v-model="s.viewmodel.presets[i].x" name="左右" :min="-2.5" :max="2.5" :step="0.1" /><Slide v-model="s.viewmodel.presets[i].y" name="前后" :min="-2" :max="2" :step="0.1" /><Slide v-model="s.viewmodel.presets[i].z" name="高低" :min="-2" :max="2" :step="0.1" /><Slide v-model="s.viewmodel.presets[i].fov" name="手臂远近" :min="54" :max="68" />
        <button class="lnk end" @click="del">删掉这个位置</button>
      </template>
    </section>
    <section class="pane list"><Row name="轮着换" say="按一下换到下一个位置"><KeyPick v-model="s.viewmodel.cycleKey" label="切换持枪位置" clear /></Row><Row name="自动换" :say="s.viewmodel.cycleKey ? '打开后每隔一会儿自己换' : '先给上面的「轮着换」设一个按键'"><Sw v-model="s.viewmodel.auto" label="自动换" /></Row><template v-if="s.viewmodel.auto"><Row name="开始和停止"><KeyPick v-model="s.viewmodel.autoKey" label="自动换持枪位置" clear /></Row><Slide v-model="s.viewmodel.autoEveryMs" name="隔多久" :min="0.5" :max="30" :step="0.5" :times="0.001" unit=" 秒" /></template></section>
  </div>
</template>
