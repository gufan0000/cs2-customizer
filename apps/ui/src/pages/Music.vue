<script setup lang="ts">
import { computed, ref } from 'vue';
import { choose } from '../core';
import { edit, s, toast } from '../store';
import Head from '../parts/Head.vue';
import More from '../parts/More.vue';
import Row from '../parts/Row.vue';
import Seg from '../parts/Seg.vue';
import Slide from '../parts/Slide.vue';
import Sw from '../parts/Sw.vue';
const name = ref(s.music.current ?? s.music.playlists[0]?.name ?? '默认');
const list = computed(() => s.music.playlists.find(p => p.name === name.value));
const time = (n: number) => (n ? `${Math.floor(n / 60)}:${String(n % 60).padStart(2, '0')}` : '');
async function add() {
  const got = await choose();
  if (!got.length) return;
  edit(() => { if (!list.value) s.music.playlists.push({ name: name.value, songs: [] }); list.value!.songs.push(...got.map(path => ({ title: path.split(/[\\/]/).pop()!.replace(/\.\w+$/, ''), artist: '', path, seconds: 0 }))); }, `加了 ${got.length} 首`);
}
function make() { let n = 1; while (s.music.playlists.some(p => p.name === `歌单 ${n}`)) n++; edit(() => s.music.playlists.push({ name: `歌单 ${n}`, songs: [] })); name.value = `歌单 ${n}`; toast('新歌单建好了'); }
const use = (n: string) => { name.value = n; s.music.current = n; };
const customDeath = computed({ get: () => s.music.deathVolume !== null, set: v => (s.music.deathVolume = v ? 1 : null) });
</script>
<template>
  <div class="wrap">
    <Head fn="music" />
    <div class="two">
      <section class="pane list"><div class="bar"><button v-for="p in s.music.playlists" :key="p.name" class="btn" :aria-pressed="name === p.name" @click="use(p.name)">{{ p.name }}</button><button class="btn" @click="make">＋ 新歌单</button></div>
        <div v-for="(m, i) in list?.songs" :key="m.path + i" class="row"><span>{{ m.title }}<small v-if="m.artist">{{ m.artist }}</small></span><small>{{ time(m.seconds) }}</small><button class="ic sm" :aria-label="`移除 ${m.title}`" title="从歌单里移除" @click="edit(() => list!.songs.splice(i, 1), `移除了「${m.title}」`)">×</button></div>
        <p v-if="!list?.songs.length" class="note">这个歌单还是空的。</p><div class="bar"><button class="btn go" @click="add">添加自己的歌</button></div></section>
      <section class="pane"><Slide v-model="s.music.volume" name="音乐音量" :min="0" :max="100" :times="100" unit="%" /><span>阵亡以后</span><Seg v-model="s.music.onDeath" label="阵亡以后" :options="[['play', '开始放'], ['lower', '小声放'], ['pause', '暂停'], ['nothing', '不管']]" /><span>复活以后</span><Seg v-model="s.music.onRevive" label="复活以后" :options="[['pause', '停'], ['lower', '小声放'], ['keep', '继续放']]" /><Slide v-if="s.music.onRevive === 'lower'" v-model="s.music.reviveVolume" name="小声到" :min="0" :max="100" :times="100" unit="%" />
        <Row name="放歌顺序"><select v-model="s.music.order" aria-label="放歌顺序"><option value="sequence">按顺序</option><option value="shuffle">随机</option><option value="repeatOne">一首循环</option><option value="repeatAll">整个歌单循环</option></select></Row>
        <More><Row name="阵亡时换个音量"><Sw v-model="customDeath" label="阵亡时换个音量" /></Row><Slide v-if="s.music.deathVolume !== null" v-model="s.music.deathVolume" name="阵亡音量" :min="0" :max="100" :times="100" unit="%" /><Row name="慢慢变大变小"><Sw v-model="s.music.fade" label="慢慢变大变小" /></Row><template v-if="s.music.fade"><Slide v-model="s.music.fadeInMs" name="变大用时" :min="0" :max="5" :step="0.1" :times="0.001" unit=" 秒" /><Slide v-model="s.music.fadeOutMs" name="变小用时" :min="0" :max="5" :step="0.1" :times="0.001" unit=" 秒" /></template><Row name="游戏里显示播放条"><Sw v-model="s.music.showBar" label="游戏里显示播放条" /></Row></More></section>
    </div>
  </div>
</template>
