<script setup lang="ts">
import { computed, onMounted } from 'vue';
import Search from './Search.vue';
import WinButtons from './parts/WinButtons.vue';
import { DIR, type FnId, type PageId } from './catalog';
import { act, loadSong, song } from './music';
import { canUndo, go, status, ui, undo } from './store';
const NAV: [PageId | 'dir', string, string][] = [['home', '总览', 'M3 11l9-7 9 7v9h-6v-6H9v6H3z'], ['dir', '功能', 'M4 6h16M4 12h16M4 18h16'], ['lib', '素材库', 'M4 5h6l2 3h8v11H4z'], ['set', '设置', 'M4 7h16M4 17h16M9 4v6M15 14v6']];
const inDir = computed(() => DIR.some(([, l]) => l.includes(ui.page as FnId)));
/** 放着歌又不在放歌那一页：顶上留个小控制条 */
const mini = computed(() => ui.page !== 'music' && ui.page !== 'guide' && song.now);
onMounted(loadSong);
const live = computed(() => (status.game?.connected ? 'CS2 已连接' : status.gameRunning ? '等 CS2 发来数据' : 'CS2 没打开'));
</script>
<template>
  <header id="top" data-tauri-drag-region>
    <div class="brand" data-tauri-drag-region><svg viewBox="0 0 30 30" aria-hidden="true"><path fill="#fff" d="M14 2l13 20H14z" /><path fill="var(--a)" d="M12 8v14H3z" /><path fill="var(--b)" d="M2 24h26l-5 4H7z" /></svg>{{ ui.name }}</div>
    <nav id="nav" aria-label="主导航"><button v-for="[k, n, d] in NAV" :key="k" :class="{ m: k === 'dir' }" :aria-current="(k === 'dir' ? inDir : ui.page === k) ? 'page' : undefined" @click="k === 'dir' ? (ui.menu = !ui.menu) : go(k)"><svg viewBox="0 0 24 24" aria-hidden="true"><path :d="d" /></svg>{{ n }}</button></nav>
    <div v-if="mini" class="mini"><button class="ic sm" :aria-label="mini.playing ? '暂停' : '接着放'" :title="mini.playing ? '暂停' : '接着放'" @click="act(mini.playing ? { type: 'pause' } : { type: 'play', index: null })"><svg viewBox="0 0 24 24"><path v-if="mini.playing" d="M8 5v14M16 5v14" /><path v-else d="m8 5 11 7-11 7z" /></svg></button><button class="nm" :title="mini.title" @click="go('music')">{{ mini.title }}</button><button class="ic sm" aria-label="下一首" title="下一首" @click="act({ type: 'next' })"><svg viewBox="0 0 24 24"><path d="M18 5v14M5 5l10 7-10 7z" /></svg></button></div>
    <Search />
    <button id="undo" class="ic" :disabled="!canUndo" aria-label="撤销上一步" title="撤销（Ctrl+Z）" @click="undo"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5L3 10l5 5M3 10h11a6 6 0 010 12h-3" /></svg></button>
    <button v-if="ui.update?.version || ui.update?.must" class="btn newer" @click="go('set', 'general')">{{ ui.update.version ? '有新版' : '要更新' }}</button>
    <button class="live" :class="{ off: !status.game?.connected }" @click="ui.help = ''"><i></i><b>{{ live }}</b><span>没反应？</span></button>
    <WinButtons />
  </header>
</template>
