<script setup lang="ts">
import { computed } from 'vue';
const v = defineModel<string>({ required: true });
const p = withDefaults(defineProps<{ label: string; colors?: [string, string][] }>(), { colors: () => [['#5dff8f', '绿'], ['#43e8ff', '青'], ['#ffe23d', '黄'], ['#ff4a3a', '红'], ['#ff4fb0', '粉'], ['#ffffff', '白']] });
const emit = defineEmits<{ done: [] }>();
const own = computed(() => !p.colors.some(([c]) => c === v.value));
</script>
<template>
  <div class="dots" role="group" :aria-label="label">
    <button v-for="[c, n] in colors" :key="c" :aria-label="n + '色'" :title="n + '色'" :aria-pressed="v === c" :style="{ background: c }" @click="v = c; emit('done')"></button>
    <label class="own" :class="{ is: own }" title="自己挑颜色"><input type="color" :value="v" aria-label="自己挑颜色" @input="v = ($event.target as HTMLInputElement).value" @change="emit('done')" /><i :style="{ background: own ? v : '' }"></i></label>
  </div>
</template>
