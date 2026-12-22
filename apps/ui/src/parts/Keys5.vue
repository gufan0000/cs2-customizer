<script setup lang="ts">
import { SHOUT } from '../catalog';
import { kill, stage, type KillOpt } from '../stage';
const p = defineProps<{ force?: KillOpt['force'] }>();
const hit = (n: number) => kill(n === 6 ? 1 : n, { head: n === 6, force: p.force });
</script>
<template><div><small>点数字看击杀效果</small><div class="keys5"><button v-for="n in 5" :key="n" :aria-label="SHOUT[n]" :class="{ hit: stage.hit === n }" @click="hit(n)">{{ n }}</button><button :class="{ hit: stage.hit === 6 }" @click="hit(6)">爆头</button></div></div></template>
