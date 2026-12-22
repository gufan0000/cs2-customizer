<script setup lang="ts">
import { flush } from '../store';
import { inApp } from '../core';
const win = async () => (await import('@tauri-apps/api/window')).getCurrentWindow();
const min = async () => (await win()).minimize();
const max = async () => (await win()).toggleMaximize();
// 先把刚改的存好再关
const close = async () => { await flush().catch(() => {}); await (await win()).close(); };
</script>
<template>
  <div v-if="inApp" class="winb"><button aria-label="最小化" title="最小化" @click="min"><svg viewBox="0 0 11 11" aria-hidden="true"><path d="M.5 5.5h10" /></svg></button><button aria-label="最大化或还原" title="最大化或还原" @click="max"><svg viewBox="0 0 11 11" aria-hidden="true"><path d="M.5.5h10v10H.5z" /></svg></button><button aria-label="关闭窗口" title="关闭窗口" @click="close"><svg viewBox="0 0 11 11" aria-hidden="true"><path d="M.5.5l10 10M10.5.5l-10 10" /></svg></button></div>
</template>
