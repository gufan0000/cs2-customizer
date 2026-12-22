<script setup lang="ts">
import { computed } from 'vue';
import { FN, type FnId } from '../catalog';
import { isOn, setOn } from '../fnswitch';
import Sw from './Sw.vue';
const p = defineProps<{ fn: FnId }>();
const f = computed(() => FN[p.fn]);
</script>
<template><div class="hd"><div><h1>{{ f.name }}</h1><p>{{ f.say }}</p></div><Sw :model-value="isOn(fn)" :label="f.name" @update:model-value="setOn(fn, $event)" /></div></template>
