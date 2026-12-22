<script setup lang="ts">
const on = defineModel<boolean>({ required: true });
defineProps<{ label: string }>();
</script>
<template><button class="sw" role="switch" :aria-checked="on" :aria-label="label" @click="on = !on"></button></template>
