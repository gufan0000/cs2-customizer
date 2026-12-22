<script setup lang="ts">
import { s } from '../store';
import Head from '../parts/Head.vue';
import KeyPick from '../parts/KeyPick.vue';
import More from '../parts/More.vue';
import Row from '../parts/Row.vue';
import Seg from '../parts/Seg.vue';
import Slide from '../parts/Slide.vue';
</script>
<template>
  <div class="wrap narrow">
    <Head fn="utility" />
    <section class="pane"><Row name="打开瞄点菜单" say="活着的时候在游戏里按"><KeyPick v-model="s.utility.key as string | null" label="道具瞄点菜单" /></Row><span>怎么按</span><Seg v-model="s.utility.trigger" label="怎么按" :options="[['toggle', '按一下开关'], ['hold', '按住才显示']]" /><span>哪些排前面</span><Seg v-model="s.utility.sort" label="哪些排前面" :options="[['frequency', '用得最多的'], ['recent', '最近用过的'], ['manual', '按文件名']]" /><Slide v-model="s.utility.showMs" name="图片留多久" :min="2" :max="60" :times="0.001" unit=" 秒" /><Slide v-model="s.utility.scale" name="图片大小" :min="30" :max="200" :step="5" :times="100" unit="%" />
      <More><Slide v-model="s.utility.opacity" name="图片不透明" :min="20" :max="100" :times="100" unit="%" /><Slide v-model="s.utility.menuOpacity" name="菜单不透明" :min="20" :max="100" :times="100" unit="%" /><Slide v-model="s.utility.x" name="左右位置" :min="-800" :max="800" :step="10" /><Slide v-model="s.utility.y" name="上下位置" :min="-450" :max="450" :step="10" /></More></section>
  </div>
</template>
