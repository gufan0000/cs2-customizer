// 用户装的击杀图标：一张图集 + 同名 json。按需加载，用过的留着。
import { inApp } from './core';

export interface Sheet { img: HTMLImageElement; w: number; h: number; frames: number; cols: number; fps: number; hold: number }
const got = new Map<string, Sheet | null>();
const base = (style: string) => (inApp ? `http://fan.localhost/icon/${encodeURIComponent(style)}/` : 'local/');

async function load(style: string, name: string): Promise<Sheet | null> {
  try {
    if (!inApp) {
      const img = new Image();
      img.src = `${base(style)}icon${parseInt(name)}.webp`;
      await img.decode();
      return { img, w: 350, h: 250, frames: 40, cols: 8, fps: 26, hold: 0.5 };
    }
    const j = await (await fetch(`${base(style)}${name}.json`)).json();
    const img = new Image();
    img.src = `${base(style)}${name}.png`;
    await img.decode();
    return { img, w: j.frame_width, h: j.frame_height, frames: j.frames, cols: j.cols, fps: j.fps || 30, hold: j.hold_seconds ?? 0.5 };
  } catch {
    return null;
  }
}
/** 还没加载好就先返回空，好了会叫 done */
export function sheet(style: string, n: number, head: boolean, done: () => void): Sheet | null {
  const want = [head ? `${n}hs` : '', String(n)].filter(Boolean);
  for (const name of want) {
    const k = `${style}/${name}`, v = got.get(k);
    if (v) return v;
    if (v === undefined) {
      got.set(k, null);
      void load(style, name).then(r => { got.set(k, r); if (r) { done(); ready.forEach(f => f()); } });
    }
  }
  return null;
}
const ready = new Set<() => void>();
export const onSheet = (f: () => void) => (ready.add(f), () => ready.delete(f));
export const forget = () => got.clear();
