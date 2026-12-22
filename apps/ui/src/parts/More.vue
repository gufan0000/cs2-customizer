<script setup lang="ts">
import { ref } from 'vue';
const open = ref(false);
withDefaults(defineProps<{ name?: string }>(), { name: '更多调整' });
</script>
<template><button class="fold" :aria-expanded="open" @click="open = !open">{{ name }}</button><slot v-if="open" /></template>
