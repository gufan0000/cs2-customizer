// 放歌的状态：核心只在变化时说一声，进度条自己往下数
import { reactive } from 'vue';
import { call, onPush } from './core';
import type { MusicAct } from './gen/MusicAct';
import type { NowPlaying } from './gen/NowPlaying';
import { toast } from './store';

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
export const loadSong = async () => set(await call<NowPlaying | null>({ cmd: 'nowPlaying' }).catch(() => null));
export const act = (a: MusicAct) => call({ cmd: 'music', act: a }).catch(e => toast(typeof e === 'string' ? e : '这首歌放不了'));
export const clock = (ms: number) => { const n = Math.floor(ms / 1000); return `${Math.floor(n / 60)}:${String(n % 60).padStart(2, '0')}`; };
