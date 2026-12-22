<script setup lang="ts">
import { ref, watchEffect } from 'vue';
import { ui } from '../store';
const open = ref(false);
const p = withDefaults(defineProps<{ name?: string }>(), { name: '更多调整' });
watchEffect(() => { if (ui.seek?.more === p.name) open.value = true; });
</script>
<template><button class="fold" :aria-expanded="open" @click="open = !open">{{ name }}</button><slot v-if="open" /></template>
