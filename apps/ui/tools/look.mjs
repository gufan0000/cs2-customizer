// 无窗口、静音地把每页拍下来，顺便收集报错和横向溢出。先 npm run dev，再 node tools/look.mjs [页面…] [--w=宽] [--h=高] [--open] [--big]
import { mkdirSync } from 'node:fs';
import { chromium } from 'playwright-core';

const ALL = ['home', 'kill', 'voice', 'gun', 'swap', 'cues', 'effects', 'icon', 'crosshair', 'flash', 'hud', 'magnifier', 'view', 'utility', 'music', 'board', 'afterlife', 'lib', 'set'];
const args = process.argv.slice(2);
const opt = k => args.find(a => a.startsWith(`--${k}=`))?.split('=')[1];
const want = args.filter(a => !a.startsWith('--'));
const w = +(opt('w') ?? 1280);
const h = +(opt('h') ?? 820);
const open = args.includes('--open');
const big = args.includes('--big');
mkdirSync('.shots', { recursive: true });

const b = await chromium.launch({ channel: 'msedge', headless: true, args: ['--mute-audio', '--use-angle=d3d11', '--enable-gpu', '--ignore-gpu-blocklist'] });
const p = await b.newPage({ viewport: { width: w, height: h } });
const err = [];
p.on('pageerror', e => err.push(e.message));
p.on('console', m => {
  if (['error', 'warning'].includes(m.type()) && !/GL Driver|GPU stall/.test(m.text())) err.push(m.text().slice(0, 300));
});
await p.goto('http://127.0.0.1:5199/?dev');
await p.waitForFunction(() => window.__ui?.fx?.ready);
await p.evaluate(big => {
  __ui.s.general.onboarded = true;
  __ui.kit('hot');
  __ui.s.general.bigText = big;
}, big);
for (const id of want.length ? want : ALL) {
  await p.evaluate(id => __ui.go(id), id);
  await p.waitForTimeout(450);
  if (open) {
    for (const f of await p.$$('#main .fold[aria-expanded=false]')) await f.click();
    await p.waitForTimeout(200);
  }
  const over = await p.evaluate(() => {
    const m = document.querySelector('#main');
    const bad = [...m.querySelectorAll('*')]
      .filter(e => e.clientWidth && e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).overflowX === 'visible' && !['svg', 'path'].includes(e.tagName))
      .map(e => e.className || e.tagName);
    return { x: m.scrollWidth - m.clientWidth, bad: [...new Set(bad)].slice(0, 5) };
  });
  if (over.x > 0 || over.bad.length) console.log(id, '溢出', JSON.stringify(over));
  await p.screenshot({ path: `.shots/${id}${w === 1280 && h === 820 ? '' : `-${w}x${h}`}${big ? '-big' : ''}${open ? '-open' : ''}.png` });
}
console.log('报错', err.length, [...new Set(err)].slice(0, 8));
await b.close();
