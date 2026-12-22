<script setup lang="ts">
import { computed, ref } from 'vue';
import { SHOUT } from '../catalog';
import { kitNow } from '../kits';
import { kill, rampage, stage } from '../stage';
import { s } from '../store';
import EffectGrid from '../parts/EffectGrid.vue';
import KitGrid from '../parts/KitGrid.vue';
const strip = ref<'kit' | 'fx'>('kit'), kit = computed(() => kitNow(s));
</script>
<template>
  <div class="home">
    <div class="lead"><div><h1>{{ kit?.name ?? '我的搭配' }}</h1><p>{{ kit?.say ?? '你自己调过的搭配，已经自动保存' }}</p></div>
      <div><small class="onpic">点数字看击杀效果，也可以按键盘 1 到 5</small><div class="combo"><button v-for="n in 5" :key="n" :aria-label="SHOUT[n]" :class="{ hit: stage.hit === n }" @click="kill(n)">{{ n }}</button><button class="hs" :class="{ hit: stage.hit === 6 }" @click="kill(1, { head: true })">爆头</button><button class="all" @click.stop="rampage()">来一套五连杀</button></div></div></div>
    <div class="strip"><div class="pickbar"><button :aria-pressed="strip === 'kit'" @click="strip = 'kit'">一键换整套</button><button :aria-pressed="strip === 'fx'" @click="strip = 'fx'">只换特效</button></div><KitGrid v-if="strip === 'kit'" /><EffectGrid v-else cls="efs" /></div>
  </div>
</template>
