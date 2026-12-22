// 把页面里每个选项的名字抄成一张表，给搜索用。页面改了这张表自动跟着变
import { readdirSync, readFileSync } from 'node:fs';
import type { Plugin } from 'vite';
interface Option { page: string; name: string; say?: string; tab?: string; more?: string }
const PAGE: Record<string, string> = { Styles: 'kill', Setup: 'set' }, SKIP = ['Guide', 'Home', 'Lib'];
function collect(dir: string) {
  const out: Option[] = [];
  for (const f of readdirSync(dir)) {
    const base = f.replace('.vue', '');
    if (SKIP.includes(base)) continue;
    const text = readFileSync(`${dir}/${f}`, 'utf8'), body = text.slice(text.indexOf('<template>'));
    let page = PAGE[base] ?? base.toLowerCase(), tab: string | undefined, now: Option | null = null, tag = '';
    const more: string[] = [];
    for (const m of body.matchAll(/<(Row|Slide|Seg|More)\b|<\/More>|setTab === '(\w+)'|fn === '(\w+)'|[\s](name|label|say)="([^"]+)"/g)) {
      const [all, open, t, fn, attr, value] = m;
      if (all === '</More>') more.pop();
      else if (t) tab = t;
      else if (fn) page = fn;
      else if (open) { tag = open; now = null; if (open === 'More') more.push('更多调整'); }
      else if (attr === 'say') { if (now) now.say = value; }
      else if (tag === 'More' && attr === 'name') { more[more.length - 1] = value; out.push({ page, tab, name: value, more: value }); tag = ''; }
      else if (tag && attr === (tag === 'Seg' ? 'label' : 'name')) { now = { page, tab, name: value, more: more.at(-1) }; out.push(now); tag = ''; }
    }
  }
  // 单看名字不知道是什么的不收
  return out.filter((o, i) => !/^(打开|名字|网址)$|？$/.test(o.name) && out.findIndex(x => x.page === o.page && x.name === o.name && x.more === o.more) === i);
}
export default function options(): Plugin {
  const id = 'virtual:options', dir = 'src/pages';
  return {
    name: 'options',
    resolveId: s => (s === id ? '\0' + id : null),
    load: s => (s === '\0' + id ? `export default ${JSON.stringify(collect(dir))}` : null),
    handleHotUpdate({ file, server }) { if (file.includes('/pages/')) { const m = server.moduleGraph.getModuleById('\0' + id); if (m) server.moduleGraph.invalidateModule(m); } },
  };
}
