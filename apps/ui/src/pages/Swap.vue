<script setup lang="ts">
import { ref } from 'vue';
import { s } from '../store';
import Head from '../parts/Head.vue';
import { THROWN } from '../catalog';
import StyleBlock from '../parts/StyleBlock.vue';
import Sw from '../parts/Sw.vue';
import Row from '../parts/Row.vue';
const tab = ref<'switch' | 'reload'>('switch');
const NO = ['knife', 'hegrenade', 'molotov', 'incgrenade', 'taser'];
</script>
<template>
  <div class="wrap">
    <Head fn="swap" />
    <div class="tabs" role="tablist"><button role="tab" :aria-selected="tab === 'switch'" @click="tab = 'switch'">切枪</button><button role="tab" :aria-selected="tab === 'reload'" @click="tab = 'reload'">换弹</button></div>
    <section class="pane list"><Row v-if="tab === 'switch'" name="切枪时出声"><Sw v-model="s.switchSound.on" label="切枪时出声" /></Row><Row v-else name="换弹时出声" say="换到一半切走，声音跟着停"><Sw v-model="s.reloadSound.on" label="换弹时出声" /></Row></section>
    <StyleBlock v-if="tab === 'switch'" key="a" kind="switch" :model="s.switchSound" vol="switchSound" what="切枪声" :extra="THROWN" />
    <StyleBlock v-else key="b" kind="reload" :model="s.reloadSound" vol="reloadSound" what="换弹声" :skip="NO" />
  </div>
</template>
