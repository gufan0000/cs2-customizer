<script setup lang="ts">
// 一套东西的「更多」：改名、删除，还有各页自己加的。平时只是三个点
const to = defineModel<string>({ required: true });
defineProps<{ open: boolean; name: string; sure: boolean }>();
defineSlots<{ default?(): unknown }>();
defineEmits<{ toggle: []; rename: []; remove: [] }>();
</script>
<template>
  <button class="ic sm" :aria-expanded="open" :aria-label="`${name} 的更多操作`" title="更多操作" @click="$emit('toggle')">⋯</button>
  <form v-if="open" class="smenu" @submit.prevent="$emit('rename')"><input v-model="to" class="txt" type="text" maxlength="40" aria-label="新名字" /><button class="btn">改名</button><button type="button" class="btn" :class="{ danger: sure }" @click="$emit('remove')">{{ sure ? '真的删掉' : '删除' }}</button><slot /></form>
</template>
