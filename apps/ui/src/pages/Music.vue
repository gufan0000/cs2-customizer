<script setup lang="ts">
import { computed, onMounted, onBeforeUnmount, ref } from 'vue';
import { choose } from '../core';
import { act, clock, fetchSong, loadSong, net, online, song, stopFetch } from '../music';
import { edit, flush, s, toast, ui } from '../store';
import { songs } from '../take';
import Head from '../parts/Head.vue';
import More from '../parts/More.vue';
import Row from '../parts/Row.vue';
import Seg from '../parts/Seg.vue';
import Slide from '../parts/Slide.vue';
import Sw from '../parts/Sw.vue';
const M = computed(() => s.music);
const name = computed(() => M.value.playlists.find(p => p.name === M.value.current)?.name ?? M.value.playlists[0]?.name ?? '');
const list = computed(() => M.value.playlists.find(p => p.name === name.value));
const naming = ref<string | null>(null);
onMounted(loadSong);
async function add(folder: boolean) {
  const paths = await choose(folder);
  if (!paths.length) return;
  if (!(await songs(paths, name.value))) toast(folder ? '这个文件夹里没有能放的歌' : '选的文件不是能放的歌。常见的 mp3、flac、wav、m4a、ogg 都行');
}
const link = ref<string | null>(null);
const from = computed(() => (ui.songSites.length ? `${ui.songSites.join('、')}里点「分享 › 复制链接」，整段粘贴过来就行` : '要的是 .mp3、.m4a 这类音频文件本身的网址'));
async function get() { if (link.value?.trim() && (await fetchSong(link.value, name.value))) link.value = null; }
function make() {
  let n = 1;
  while (M.value.playlists.some(p => p.name === `歌单 ${n}`)) n++;
  edit(() => { M.value.playlists.push({ name: `歌单 ${n}`, songs: [] }); M.value.current = `歌单 ${n}`; });
  naming.value = `歌单 ${n}`;
}
function rename() {
  const to = naming.value?.trim(), l = list.value;
  naming.value = null;
  if (!to || !l || to === l.name) return;
  if (M.value.playlists.some(p => p.name === to)) return toast(`已经有一个歌单叫「${to}」了`);
  edit(() => { l.name = to; M.value.current = to; });
}
const drop = () => edit(() => { M.value.playlists.splice(M.value.playlists.indexOf(list.value!), 1); M.value.current = M.value.playlists[0]?.name ?? null; }, `删掉了歌单「${name.value}」，歌的文件还在`);
const empty = () => edit(() => { list.value!.songs = []; }, `「${name.value}」清空了，歌的文件还在`);
const move = (i: number, by: number) => edit(() => { const l = list.value!.songs, [x] = l.splice(i, 1); l.splice(i + by, 0, x); });
// 刚加的歌先存过去再放，不然核心还不认识
const play = async (index: number | null) => { await flush(); await act({ type: 'play', index }); };
const seek = (e: Event) => act({ type: 'seek', ms: +(e.target as HTMLInputElement).value });
const customDeath = computed({ get: () => M.value.deathVolume !== null, set: v => (M.value.deathVolume = v ? 1 : null) });
const focus = (e: { el: unknown }) => (e.el as HTMLInputElement).select();
onBeforeUnmount(rename);
</script>
<template>
  <div class="wrap">
    <Head fn="music" />
    <section v-if="list?.songs.length" class="pane player">
      <div class="bar"><button class="ic" aria-label="上一首" title="上一首" @click="act({ type: 'prev' })"><svg viewBox="0 0 24 24"><path d="M6 5v14M19 5 9 12l10 7z" /></svg></button><button class="ic pp" :aria-label="song.now?.playing ? '暂停' : '播放'" @click="song.now?.playing ? act({ type: 'pause' }) : play(null)"><svg viewBox="0 0 24 24"><path v-if="song.now?.playing" d="M8 5v14M16 5v14" /><path v-else d="m8 5 11 7-11 7z" /></svg></button><button class="ic" aria-label="下一首" title="下一首" @click="act({ type: 'next' })"><svg viewBox="0 0 24 24"><path d="M18 5v14M5 5l10 7-10 7z" /></svg></button></div>
      <div class="what"><b>{{ song.now?.title ?? '点三角开始放，先听听音量' }}</b><small v-if="song.now?.artist">{{ song.now.artist }}</small></div>
      <label v-if="song.now" class="seek"><span>{{ clock(song.ms) }}</span><input type="range" aria-label="放到哪了" min="0" :max="song.now.totalMs || 1" step="1000" :value="song.ms" :aria-valuetext="clock(song.ms)" :style="{ '--p': (song.ms / (song.now.totalMs || 1)) * 100 + '%' }" @change="seek" /><span>{{ clock(song.now.totalMs) }}</span></label>
    </section>
    <div class="two">
      <section class="pane list"><div class="bar"><template v-for="p in M.playlists" :key="p.name"><input v-if="naming !== null && p.name === name" v-model="naming" class="txt" type="text" maxlength="20" aria-label="歌单名字" @vue:mounted="focus" @keydown.enter="rename" @keydown.esc.stop="naming = null" @blur="rename" /><button v-else class="btn" :aria-pressed="name === p.name" @click="M.current = p.name">{{ p.name }}</button></template><button class="btn" @click="make">＋ 新歌单</button><span v-if="list" class="ends"><button class="lnk" :disabled="net.on" @click="naming = name">改名</button><button v-if="list.songs.length > 1" class="lnk" :disabled="net.on" @click="empty">清空</button><button class="lnk" :disabled="net.on" @click="drop">删掉歌单</button></span></div>
        <div v-for="(m, i) in list?.songs" :key="m.path + i" class="row tune" :class="{ on: song.now?.index === i && song.now.title === m.title }"><button class="pick" :aria-label="`播放 ${m.title}`" @click="play(i)">{{ m.title }}<small v-if="m.artist">{{ m.artist }}</small></button><button v-if="online(m)" class="btn" :disabled="net.on" @click="fetchSong(m.path, name, m)">下载</button><small v-else>{{ m.seconds ? clock(m.seconds * 1000) : '' }}</small><button class="ic sm" :disabled="!i" :aria-label="`把 ${m.title} 往前挪`" title="往前挪" @click="move(i, -1)">↑</button><button class="ic sm" :aria-label="`移除 ${m.title}`" title="从歌单里移除" @click="edit(() => list!.songs.splice(i, 1), `移除了「${m.title}」`)">×</button></div>
        <p v-if="!list?.songs.length" class="note">这个歌单还是空的。<button v-if="ui.sampleSong && !net.on" class="lnk" @click="fetchSong(ui.sampleSong, name)">先用一首现成的</button></p>
        <div v-if="net.on" class="bar" role="status"><span>正在下载</span><progress :value="net.percent" max="100" aria-label="下载进度"></progress><b>{{ net.percent }}%</b><button class="btn" @click="stopFetch">停下</button></div>
        <form v-else-if="link !== null" class="bar" @submit.prevent="get"><input v-model="link" class="txt wide" type="text" aria-label="歌的链接" placeholder="粘贴歌的链接" @vue:mounted="focus" @keydown.esc.stop="link = null" /><button class="btn go" :disabled="!link.trim()">下载</button><button type="button" class="btn" @click="link = null">算了</button><small class="note">{{ from }}</small></form>
        <div class="bar"><button class="btn" :class="{ go: link === null }" @click="add(false)">添加自己的歌</button><button class="btn" @click="add(true)">添加整个文件夹</button><button class="btn" :aria-expanded="link !== null" @click="link = link === null ? '' : null">从网上下载</button></div></section>
      <section class="pane"><Slide v-model="s.music.volume" name="音乐音量" :min="0" :max="100" :times="100" unit="%" /><span>阵亡以后</span><Seg v-model="s.music.onDeath" label="阵亡以后" :options="[['play', '开始放'], ['lower', '小声放'], ['pause', '暂停'], ['nothing', '不管']]" /><span>复活以后</span><Seg v-model="s.music.onRevive" label="复活以后" :options="[['pause', '停'], ['lower', '小声放'], ['keep', '继续放']]" /><Slide v-if="s.music.onRevive === 'lower'" v-model="s.music.reviveVolume" name="小声到" :min="0" :max="100" :times="100" unit="%" />
        <Row name="放歌顺序"><select v-model="s.music.order" aria-label="放歌顺序"><option value="sequence">按顺序</option><option value="shuffle">随机</option><option value="repeatOne">一首循环</option><option value="repeatAll">整个歌单循环</option></select></Row>
        <More><Row name="阵亡时换个音量"><Sw v-model="customDeath" label="阵亡时换个音量" /></Row><Slide v-if="s.music.deathVolume !== null" v-model="s.music.deathVolume" name="阵亡音量" :min="0" :max="100" :times="100" unit="%" /><Row name="慢慢变大变小"><Sw v-model="s.music.fade" label="慢慢变大变小" /></Row><template v-if="s.music.fade"><Slide v-model="s.music.fadeInMs" name="变大用时" :min="0" :max="5" :step="0.1" :times="0.001" unit=" 秒" /><Slide v-model="s.music.fadeOutMs" name="变小用时" :min="0" :max="5" :step="0.1" :times="0.001" unit=" 秒" /></template><Row name="换歌时在游戏里说一声" say="角落里显示歌名，两秒就消失"><Sw v-model="s.music.showBar" label="换歌时在游戏里说一声" /></Row></More></section>
    </div>
  </div>
</template>
