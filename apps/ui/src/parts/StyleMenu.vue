<script setup lang="ts">
// 一套素材的「更多」：改名、删除。平时只是三个点
const to = defineModel<string>({ required: true });
defineProps<{ open: boolean; name: string; sure: boolean }>();
defineEmits<{ toggle: []; rename: []; remove: [] }>();
</script>
<template>
  <button class="ic sm" :aria-expanded="open" :aria-label="`改名或删除 ${name}`" title="改名或删除" @click="$emit('toggle')">⋯</button>
  <form v-if="open" class="smenu" @submit.prevent="$emit('rename')"><input v-model="to" class="txt" type="text" maxlength="40" aria-label="新名字" /><button class="btn">改名</button><button type="button" class="btn" :class="{ danger: sure }" @click="$emit('remove')">{{ sure ? '真的删掉' : '删除' }}</button></form>
</template>
