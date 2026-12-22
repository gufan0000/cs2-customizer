<script setup lang="ts">
import { computed } from 'vue';
import { KITS, applyKit, kitNow, type Kit } from '../kits';
import { play } from '../sound';
import { kill } from '../stage';
import { edit, s } from '../store';
import Thumb from './Thumb.vue';
const now = computed(() => kitNow(s)?.id);
function use(k: Kit) {
  edit(() => applyKit(s, k), `整套换成「${k.name}」`);
  if (s.effects.on || s.killIcon.on) kill(3);
  else if (s.killSound.style) play({ type: 'sound', kind: 'kill', style: s.killSound.style, weapon: null, level: 3 });
}
</script>
<template><div class="kits"><button v-for="k in KITS" :key="k.id" class="ef kit" :aria-pressed="now === k.id" @click="use(k)"><Thumb :effect="k.effect" :w="560" :h="190" /><span><b>{{ k.name }}</b><small>{{ k.say }}</small></span></button></div></template>
