// 收素材：拖进窗口、在素材库里选，都走这里。拖到哪一页都行
import { reactive } from 'vue';
import { call } from './core';
import type { Crosshair } from './gen/Crosshair';
import type { ImportReport } from './gen/ImportReport';
import type { Snapshot } from './gen/Snapshot';
import type { Song } from './gen/Song';
import { forget } from './icons';
import { put } from './music';
import { dropCurves } from './sound';
import { edit, flush, go, refreshLib, s, toast, ui } from './store';

export const box = reactive({ over: false, busy: false, kits: 0, report: null as ImportReport | null });
export function slots(paths: string[]) {
  edit(() => paths.forEach(path => s.soundboard.slots.push({ name: path.split(/[\\/]/).pop()!.replace(/\.\w+$/, ''), key: '', path, volume: 1 })), `加了 ${paths.length} 个声音，给它们设个按键就能用`);
}
export async function songs(paths: string[], list: string) {
  const got = await call<Song[]>({ cmd: 'readSongs', paths }).catch(() => [] as Song[]);
  if (got.length) put(list, got);
  return got.length;
}
export async function take(paths: string[]) {
  if (!paths.length || box.busy) return;
  const sound = paths.every(x => /\.(mp3|wav|flac|m4a|ogg|aac)$/i.test(x));
  if (sound && ui.page === 'board') return slots(paths);
  if (sound && ui.page === 'music') return void ((await songs(paths, s.music.current ?? '')) || toast('这些文件放不了，换一首'));
  box.busy = true;
  try {
    // 方案和准心不是素材，各去各的地方。准心文件里没写的项由核心照现在的补，先把刚改的存过去
    for (const path of paths.filter(x => /\.(fanpai|json)$/i.test(x))) { const k = await call<Snapshot>({ cmd: 'importKit', path }); box.kits++; toast(`收到方案「${k.name}」，在「设置 › 备份和恢复」里换上`); }
    for (const path of paths.filter(x => /\.xchr$/i.test(x))) { await flush(); const c = await call<Crosshair>({ cmd: 'importCrosshair', path }); edit(() => Object.assign(s.crosshair, c, { on: true }), '换成文件里的准心了'); }
  } catch (e) { toast(typeof e === 'string' ? e : '这个文件打不开'); }
  paths = paths.filter(x => !/\.(fanpai|json|xchr)$/i.test(x));
  if (paths.length) {
    go('lib');
    try { box.report = await call<ImportReport>({ cmd: 'import', paths }); forget(); dropCurves(); await refreshLib(); } catch (e) { toast(typeof e === 'string' ? e : '没装成，换个文件再试'); }
  }
  box.busy = false;
}
