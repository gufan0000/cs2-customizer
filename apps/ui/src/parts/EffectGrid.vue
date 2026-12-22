<script setup lang="ts">
import type { EffectPreset } from '../gen/EffectPreset';
import { EFFECTS } from '../fx';
import { kill } from '../stage';
import { edit, s } from '../store';
import Thumb from './Thumb.vue';
defineProps<{ cls: string }>();
const pick = (k: string) => { edit(() => { s.effects.preset = k as EffectPreset; s.effects.on = true; }); kill(3); };
</script>
<template><div :class="cls"><button v-for="e in EFFECTS" :key="e.key" class="ef" :title="e.say" :aria-pressed="s.effects.preset === e.key" @click="pick(e.key)"><Thumb :effect="e.key" :w="300" :h="150" /><span>{{ e.name }}</span></button></div></template>
