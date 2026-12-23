// 收素材：拖进窗口、在素材库里选，都走这里。拖到哪一页都行
import { reactive } from 'vue';
import { call } from './core';
import type { Cue } from './gen/Cue';
import type { Crosshair } from './gen/Crosshair';
import type { ImportReport } from './gen/ImportReport';
import type { Snapshot } from './gen/Snapshot';
import type { Song } from './gen/Song';
import type { SoundKind } from './gen/SoundKind';
import { forget } from './icons';
import { put } from './music';
import { dropCurves } from './sound';
import { edit, flush, go, refreshLib, s, toast, ui } from './store';

export const box = reactive({ over: false, busy: false, kits: 0, report: null as ImportReport | null });
export const AUDIO = /\.(mp3|wav|ogg)$/i;
const nameOf = (path: string) => path.split(/[\\/]/).pop()!.replace(/\.\w+$/, '');

/** 正在拼的那一套声音。level：第几杀，带 h 是爆头 */
export const mk = reactive({ on: false, name: '', kind: 'kill' as SoundKind, weapon: '', files: [] as { path: string; name: string; level: string; cue: string }[] });
const HAN: [RegExp, string][] = [[/五杀|penta|ace/i, '5'], [/四杀|quad/i, '4'], [/三杀|triple/i, '3'], [/双杀|二杀|两杀|double/i, '2'], [/一杀|首杀|单杀/, '1']];
const WHEN: [RegExp, Cue][] = [[/mvp/i, 'mvp'], [/助攻|assist/i, 'assist'], [/拆|defus/i, 'bombDefused'], [/炸|explo/i, 'bombExploded'], [/包|c4|bomb|plant/i, 'bombPlanted'], [/血|health/i, 'lowHealth'], [/半场|half/i, 'halftime'], [/(比赛|match).*(开|start)/i, 'matchStart'], [/(比赛|match).*(结束|完|end)/i, 'matchEnd'], [/输|败|lose|loss/i, 'roundLose'], [/开始|start/i, 'roundStart'], [/行动|go/i, 'roundAction']];
/** 往那一套里加几个文件，位置先替用户猜好 */
export function own(paths: string[], kind?: SoundKind) {
  if (kind) mk.kind = kind;
  mk.on = true;
  for (const path of paths) {
    if (mk.files.some(f => f.path === path)) continue;
    const name = nameOf(path), used = new Set(mk.files.map(f => f.level)), n = HAN.find(([r]) => r.test(name))?.[1] ?? /(?:^|\D)([1-5])(?:\D|$)/.exec(name)?.[1], head = /hs|head|爆头/i.test(name) ? 'h' : '';
    const free = [1, 2, 3, 4, 5].map(i => `${i}${head}`).find(l => !used.has(l)) ?? `5${head}`;
    mk.files.push({ path, name, level: n && !used.has(n + head) ? n + head : free, cue: WHEN.find(([r]) => r.test(name))?.[1] ?? 'roundWin' });
  }
  if (!mk.name && mk.files.length === 1) mk.name = mk.files[0].name.slice(0, 40);
}
/** 从某个功能页过来：带着那一类直接开始做 */
export const make = (kind: SoundKind) => { own([], kind); go('lib'); };

export function slots(paths: string[]) {
  edit(() => paths.forEach(path => s.soundboard.slots.push({ name: nameOf(path), key: '', path, volume: 1 })), `加了 ${paths.length} 个声音，给它们设个按键就能用`);
}
export async function songs(paths: string[], list: string) {
  const got = await call<Song[]>({ cmd: 'readSongs', paths }).catch(() => [] as Song[]);
  if (got.length) put(list, got);
  return got.length;
}
/** 素材变过以后，用过的图和波形都要重取 */
export async function fresh() { forget(); dropCurves(); await refreshLib(); }
export async function take(paths: string[]) {
  if (!paths.length || box.busy) return;
  const sound = paths.every(x => /\.(mp3|wav|flac|m4a|ogg|aac)$/i.test(x));
  if (sound && ui.page === 'board') return slots(paths);
  if (sound && ui.page === 'music') return void ((await songs(paths, s.music.current ?? '')) || toast('这些文件放不了，换一首'));
  if (mk.on && ui.page === 'lib' && paths.every(x => AUDIO.test(x))) return own(paths);
  box.busy = true;
  try {
    // 方案和准心不是素材，各去各的地方。准心文件里没写的项由核心照现在的补，先把刚改的存过去
    for (const path of paths.filter(x => /\.(fanpai|json)$/i.test(x))) {
      if (/\.json$/i.test(path) && ui.page === 'crosshair') { await cross(path); continue; }
      const k = await call<Snapshot>({ cmd: 'importKit', path });
      box.kits++;
      toast(`收到方案「${k.name}」，在「设置 › 备份和恢复」里换上`);
    }
    for (const path of paths.filter(x => /\.xchr$/i.test(x))) await cross(path);
  } catch (e) { toast(typeof e === 'string' ? e : '这个文件打不开'); }
  paths = paths.filter(x => !/\.(fanpai|json|xchr)$/i.test(x));
  if (paths.length) {
    go('lib');
    try {
      const r = await call<ImportReport>({ cmd: 'import', paths });
      await fresh();
      box.report = r.done.length || r.skipped.length ? r : null;
      if (r.loose.length) own(r.loose);
    } catch (e) { toast(typeof e === 'string' ? e : '没装成，换个文件再试'); }
  }
  box.busy = false;
}
async function cross(path: string) {
  await flush();
  const c = await call<Crosshair>({ cmd: 'importCrosshair', path });
  edit(() => Object.assign(s.crosshair, c, { on: true }), '换成文件里的准心了');
}
