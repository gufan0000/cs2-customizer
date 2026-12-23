// 拍平时不容易看到的样子：没连上、空的、弹窗、搜索、出错。先 npm run dev，再 node tools/states.mjs
import { mkdirSync } from 'node:fs';
import { chromium } from 'playwright-core';

mkdirSync('.shots', { recursive: true });
const b = await chromium.launch({ channel: 'msedge', headless: true, args: ['--mute-audio', '--use-angle=d3d11', '--enable-gpu', '--ignore-gpu-blocklist'] });
const err = [];
const EMPTY = () => {
  const l = __ui.lib;
  l.sounds = [];
  l.icons = [];
  l.flashImages = [];
};
const CASES = [
  ['off-home', '&off', 'home'],
  ['off-help', '&off', 'home', p => p.click('.live')],
  ['nogame-guide', '&nogame', 'guide'],
  ['guide2', '', 'guide', p => p.evaluate(() => (__ui.ui.step = 2))],
  ['guide3', '', 'guide', p => p.evaluate(() => (__ui.ui.step = 3))],
  ['search', '', 'home', p => p.fill('#find', '声音')],
  ['search-none', '', 'home', p => p.fill('#find', '不存在的东西')],
  ['empty-kill', '', 'kill', p => p.evaluate(EMPTY)],
  ['empty-gun', '', 'gun', p => p.evaluate(EMPTY)],
  ['empty-lib', '', 'lib', p => p.evaluate(EMPTY)],
  ['empty-cues', '', 'cues', p => p.evaluate(EMPTY)],
  ['nocable', '&nocable', 'board'],
  ['slots', '', 'board', p => p.evaluate(() => { __ui.s.soundboard.slots = [{ ...__ui.s.soundboard.slots[0], name: '老铁没毛病', path: 'a.mp3', key: 'num1', volume: 1 }, { name: '一段名字特别特别长的音效文件', path: 'b.mp3', key: '', volume: 1 }]; })],
  ['trouble', '', 'gun', p => p.evaluate(() => { __ui.status.troubles = ['duck', 'keys', 'gameFiles']; })],
  ['set-keys', '', 'set', p => p.evaluate(() => (__ui.ui.setTab = 'keys'))],
  ['set-back', '', 'set', p => p.evaluate(() => (__ui.ui.setTab = 'backup'))],
  ['set-check', '&broken', 'set', p => p.evaluate(() => (__ui.ui.setTab = 'check'))],
  ['imported', '&imported', 'home'],
  ['newer', '&newer', 'set'],
  ['many', '', 'kill', p => p.evaluate(() => { __ui.lib.sounds = Array.from({ length: 80 }, (_, i) => ({ ...__ui.lib.sounds[0], name: `素材包 ${i} 名字比较长的那种` })); })],
];
const want = process.argv.slice(2);
await Promise.all([0, 1, 2].map(async k => {
  const p = await b.newPage({ viewport: { width: 1280, height: 820 } });
  p.setDefaultTimeout(6000);
  p.on('pageerror', e => err.push(e.message));
  for (const [name, q, page, act] of CASES.filter((c, i) => i % 3 === k && (!want.length || want.includes(c[0])))) {
    try {
      await p.goto(`http://127.0.0.1:5199/?dev${q}`);
      await p.waitForFunction(() => window.__ui?.fx?.ready);
      await p.evaluate(page => { __ui.s.general.onboarded = page !== 'guide'; if (page !== 'guide') __ui.kit('hot'); __ui.go(page); }, page);
      await p.waitForTimeout(300);
      await act?.(p);
      await p.waitForTimeout(400);
      await p.screenshot({ path: `.shots/st-${name}.png` });
    } catch (e) { err.push(`${name}: ${e.message.slice(0, 200)}`); }
  }
}));
console.log('报错', err.length, [...new Set(err)]);
await b.close();
