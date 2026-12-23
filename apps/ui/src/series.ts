import type { Pack } from './gen/Pack';
import type { SoundKind } from './gen/SoundKind';

/** 作者给每把枪起的名字不一样（离子AK、离子战神、离子大狙），按名字开头归成一个系列，各枪各用各的 */
export interface Series { key: string; picks: Record<string, string>; names: string[]; main: string }

function head(a: string, b: string) { let n = 0; while (n < a.length && a[n] === b[n]) n++; return a.slice(0, n).trim(); }
/** 开头相同两个字以上才算；全是英文数字的要三个，免得 AK、AW 这类撞上 */
const near = (a: string, b: string) => { const h = head(a, b); return h.length >= (/^[\x20-\x7e]*$/.test(h) ? 3 : 2); };

export function seriesOf(packs: Pack[], kind: SoundKind, skip: string[] = []): Series[] {
  const guns = new Map<string, Set<string>>();
  for (const p of packs) if (p.kind === kind && p.weapon && !skip.includes(p.weapon)) guns.set(p.name, (guns.get(p.name) ?? new Set()).add(p.weapon));
  const names = [...guns.keys()].sort(), up = new Map(names.map(n => [n, n]));
  const root = (n: string): string => (up.get(n) === n ? n : root(up.get(n)!));
  // 同一把枪自己带的两个近名是让人挑的，不算一个系列
  names.forEach((a, i) => names.slice(i + 1).forEach(b => { if (near(a, b) && ![...guns.get(a)!].some(g => guns.get(b)!.has(g))) up.set(root(a), root(b)); }));
  const sets = new Map<string, string[]>();
  for (const n of names) sets.set(root(n), [...(sets.get(root(n)) ?? []), n]);
  return [...sets.values()].filter(l => l.length > 1).map(l => {
    const key = l.reduce(head) || l[0], picks: Record<string, string> = {};
    for (const n of [...l].sort((a, b) => a.length - b.length)) for (const g of guns.get(n)!) picks[g] ??= n;
    const used = Object.values(picks), many = (n: string) => used.filter(x => x === n).length;
    return { key, picks, names: l, main: [...l].sort((a, b) => many(b) - many(a))[0] };
  }).sort((a, b) => Object.keys(b.picks).length - Object.keys(a.picks).length);
}
