<script setup lang="ts">
defineProps<{ name: string; say?: string }>();
</script>
<template><div class="row"><span>{{ name }}<small v-if="say">{{ say }}</small></span><slot /></div></template>
