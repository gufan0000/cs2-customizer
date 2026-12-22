// 把字体裁到只剩界面用到的字，写进 public/fonts。改了文案以后重跑：npm run fonts -- <字体所在目录>
// 三款都是 OFL 授权。用户自己起的名字可能有没收进来的字，那些字自动落到微软雅黑。
import { readdirSync, readFileSync, writeFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import subset from 'subset-font';

const dir = process.argv[2];
if (!dir) throw Error('要给出 NotoSansSC-VF.ttf 和 SmileySans-Oblique.ttf 所在的目录');
const walk = d => readdirSync(d).flatMap(f => { const p = join(d, f); return statSync(p).isDirectory() ? walk(p) : [p]; });
const ascii = Array.from({ length: 95 }, (_, i) => String.fromCharCode(32 + i)).join('');
// 核心也会回中文句子（自检、报错、最近发生的事），只收引号里的，不收注释
const rust = ['../core/src', '../../crates'].flatMap(walk).filter(f => f.endsWith('.rs') && !/tests?[\\/.]|examples/.test(f)).map(f => (readFileSync(f, 'utf8').replace(/(^|\s)\/\/.*$/gm, '').match(/"[^"]*"/g) ?? []).join('')).join('');
const text = [...new Set(ascii + '·—…「」『』，。！？、：；（）％＋－×℃' + rust + walk('src').filter(f => /\.(vue|ts)$/.test(f)).map(f => readFileSync(f, 'utf8')).join(''))].filter(c => c >= ' ').join('');
const make = async (from, to, o = {}) => { const b = await subset(readFileSync(from), text, { targetFormat: 'woff2', ...o }); writeFileSync('public/fonts/' + to, b); console.log(to, (b.length / 1024).toFixed(0) + ' KB'); };
await make(join(dir, 'NotoSansSC-VF.ttf'), 'body.woff2', { variationAxes: { wght: { min: 400, max: 700 } } });
await make(join(dir, 'SmileySans-Oblique.ttf'), 'title.woff2');
await make('node_modules/@fontsource/saira-extra-condensed/files/saira-extra-condensed-latin-700-normal.woff2', 'num.woff2');
