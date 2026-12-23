<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { call } from '../core';
import type { AimMap } from '../gen/AimMap';
import { real } from '../stage';
import { s, toast } from '../store';
import Head from '../parts/Head.vue';
import KeyPick from '../parts/KeyPick.vue';
import More from '../parts/More.vue';
import Row from '../parts/Row.vue';
import Seg from '../parts/Seg.vue';
import Slide from '../parts/Slide.vue';
const maps = ref<AimMap[] | null>(null);
const look = async () => { maps.value = await call<AimMap[]>({ cmd: 'aimPlaces' }).catch(() => []); };
const open = (map: string | null = null) => call({ cmd: 'openAim', map }).catch(e => toast(typeof e === 'string' ? e : '文件夹打不开'));
// 放完图片切回来就能看到数变了
onMounted(() => { void look(); addEventListener('focus', look); });
onBeforeUnmount(() => removeEventListener('focus', look));
</script>
<template>
  <div class="wrap narrow">
    <Head fn="utility" />
    <section class="pane list"><h2>你的瞄点图</h2>
      <Row v-for="m in maps" :key="m.map" :name="m.map.replace(/^de_(.)/, (_, c) => c.toUpperCase())"><small>{{ m.spots }} 个</small><button class="btn" @click="open(m.map)">打开</button></Row>
      <p v-if="maps && !maps.length" class="note">还没有图。点下面的按钮，把图片放进对应地图的文件夹，进游戏按键就能看。</p>
      <div class="bar"><button class="btn" :class="{ go: maps && !maps.length }" @click="open()">打开放图片的文件夹</button><button v-if="maps?.length" class="btn" @click="real({ type: 'aim' })">在桌面上看一张</button></div>
      <More name="图片怎么放"><ol class="todo"><li>先选地图，再选 T 或 CT。</li><li>在里面按位置建文件夹，比如「A 点」。</li><li>每个道具放两张图：「过点烟_站位.jpg」和「过点烟_瞄准.jpg」，前面的名字要一样。</li></ol></More></section>
    <section class="pane"><Row name="打开瞄点菜单" say="活着的时候在游戏里按"><KeyPick v-model="s.utility.key as string | null" label="道具瞄点菜单" /></Row><span>怎么按</span><Seg v-model="s.utility.trigger" label="怎么按" :options="[['toggle', '按一下开关'], ['hold', '按住才显示']]" /><span>哪些排前面</span><Seg v-model="s.utility.sort" label="哪些排前面" :options="[['frequency', '用得最多的'], ['recent', '最近用过的'], ['manual', '按文件名']]" /><Slide v-model="s.utility.showMs" name="图片留多久" :min="0" :max="120" :times="0.001" unit=" 秒" zero="一直" /><Slide v-model="s.utility.scale" name="图片大小" :min="30" :max="200" :times="100" unit="%" />
      <More><Slide v-model="s.utility.opacity" name="图片不透明" :min="20" :max="100" :times="100" unit="%" /><Slide v-model="s.utility.menuOpacity" name="菜单不透明" :min="20" :max="100" :times="100" unit="%" /><Slide v-model="s.utility.x" name="左右位置" :min="-1000" :max="1000" :step="5" /><Slide v-model="s.utility.y" name="上下位置" :min="-1000" :max="1000" :step="5" /></More></section>
  </div>
</template>
