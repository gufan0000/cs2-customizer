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
  ['full', '&full', 'icon'],
  ['cross-code', '', 'crosshair', async p => { await p.click('text=贴分享码'); await p.fill('[aria-label=准心分享码]', 'CSGO-AAAAA-AAAAA-AAAAA-AAAAA-AAAAA'); await p.click('text=用这个'); }],
  ['icon-grid', '', 'icon', async p => { await p.click('.icons button:has-text("默认")'); await p.click('.fold:has-text("自己做图标")'); await p.evaluate(() => document.querySelector('.ig').scrollIntoView({ block: 'start' })); }],
  ['make', '', 'lib', async p => { await p.click('text=用自己的声音做一套'); await p.evaluate(() => __ui.own(['C:/a/1 开门红.mp3', 'C:/a/三杀.wav', 'C:/a/headshot5.mp3'])); }],
  ['make-cue', '', 'cues', async p => { await p.click('.wrap > .bar .btn'); await p.evaluate(() => __ui.own(['C:/a/下包了.mp3'])); }],
  ['report', '', 'lib', p => p.evaluate(() => __ui.take(['C:/a.zip']))],
  ['tile-menu', '', 'lib', p => p.click('.tile .ic >> nth=0')],
  ['snap-menu', '', 'set', async p => { await p.evaluate(() => (__ui.ui.setTab = 'backup')); await p.fill('form .txt.wide', '上分用'); await p.click('text=存下来'); await p.click('.row .ic.sm'); }],
  ['lost', '', 'kill', p => p.evaluate(() => { __ui.s.killSound.perWeapon = { ak47: '没了', awp: '没了' }; })],
  ['view-on', '', 'view', p => p.click('.hd .sw')],
  ['flash-more', '', 'flash', async p => { for (const f of await p.$$('.fold')) await f.click(); await p.evaluate(() => { __ui.s.flash.image = '猫'; document.querySelector('.look .pane').scrollTop = 9999; }); }],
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
