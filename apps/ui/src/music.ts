// 放歌的状态：核心只在变化时说一声，进度条自己往下数
import { reactive } from 'vue';
import { call, onPush } from './core';
import type { MusicAct } from './gen/MusicAct';
import type { NowPlaying } from './gen/NowPlaying';
import type { Song } from './gen/Song';
import { edit, s, toast } from './store';

export const song = reactive({ now: null as NowPlaying | null, ms: 0 });
let from = 0, timer = 0;
function set(n: NowPlaying | null) {
  song.now = n;
  song.ms = n?.atMs ?? 0;
  from = performance.now() - song.ms;
  clearInterval(timer);
  if (n?.playing) timer = window.setInterval(() => (song.ms = Math.min(n.totalMs || Infinity, performance.now() - from)), 500);
}
onPush(p => p.type === 'music' && set(p.now));
/** 正在从网上下的那一首。换到别的页面也接着下 */
export const net = reactive({ on: false, percent: 0 });
onPush(p => p.type === 'fetching' && (net.percent = p.percent));
/** 加进指定的歌单，歌单还没有就建一个 */
export function put(list: string, songs: Song[]) {
  edit(() => {
    let l = s.music.playlists.find(p => p.name === list) ?? s.music.playlists[0];
    if (!l) { s.music.playlists.push({ name: '默认', songs: [] }); l = s.music.playlists[0]; s.music.current = l.name; }
    l.songs.push(...songs);
  }, songs.length === 1 ? `加了「${songs[0].title}」` : `加了 ${songs.length} 首`);
}
/** 下一首歌。`old` 是歌单里还停在网址的那一首，下完原地换掉。成了回 true */
export async function fetchSong(text: string, list: string, old?: Song) {
  if (net.on) return void toast('上一首还在下，等它下完');
  Object.assign(net, { on: true, percent: 0 });
  try {
    const got = await call<Song>({ cmd: 'fetchSong', text });
    if (!old) put(list, [got]);
    else edit(() => { for (const p of s.music.playlists) for (const x of p.songs) if (x.path === old.path) Object.assign(x, { path: got.path, seconds: got.seconds, title: x.title || got.title }); }, `「${old.title || got.title}」下好了`);
    return true;
  } catch (e) { toast(typeof e === 'string' ? e : '没下成，过一会儿再试'); } finally { net.on = false; }
}
export const stopFetch = () => call({ cmd: 'stopFetch' }).catch(() => {});
export const online = (x: Song) => /^https?:/i.test(x.path);
export const loadSong = async () => set(await call<NowPlaying | null>({ cmd: 'nowPlaying' }).catch(() => null));
export const act = (a: MusicAct) => call({ cmd: 'music', act: a }).catch(e => toast(typeof e === 'string' ? e : '这首歌放不了'));
export const clock = (ms: number) => { const n = Math.floor(ms / 1000); return `${Math.floor(n / 60)}:${String(n % 60).padStart(2, '0')}`; };
