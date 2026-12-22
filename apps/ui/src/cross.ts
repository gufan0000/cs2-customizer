import type { Crosshair } from './gen/Crosshair';
/** 准心的画法。游戏里画的那份（核心）用同一套尺寸含义：1 就是 1 个像素 */
export function crossSvg(x: Crosshair) {
  const { gap: g, size: l, thickness: t } = x, st = x.outline ? `stroke="#000" stroke-width="${x.outline * 2}" paint-order="stroke"` : '', d: string[] = [];
  const box = (a: number, b: number, w: number, h: number) => d.push(`<rect x="${a}" y="${b}" width="${w}" height="${h}" fill="${x.color}" ${st}/>`);
  if (x.shape === 'custom') {
    const n = x.custom.length;
    x.custom.forEach((row, j) => [...row].forEach((c, i) => c === '1' && box((i - row.length / 2) * t, (j - n / 2) * t, t, t)));
  } else if (x.shape === 'circle') d.push(`<circle r="${l}" fill="none" stroke="#000" stroke-width="${x.outline ? t + x.outline * 2 : 0}"/><circle r="${l}" fill="none" stroke="${x.color}" stroke-width="${t}"/>`);
  else if (x.shape === 'dot') d.push(`<circle r="${t / 2}" fill="${x.color}" ${st}/>`);
  else {
    box(-t / 2, g, t, l);
    box(-g - l, -t / 2, l, t);
    box(g, -t / 2, l, t);
    if (x.shape !== 't') box(-t / 2, -g - l, t, l);
  }
  if (x.dot && x.shape !== 'dot') box(-t / 2, -t / 2, t, t);
  return `<g opacity="${x.opacity}">${d.join('')}</g>`;
}
