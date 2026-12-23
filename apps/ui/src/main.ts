import { createApp } from 'vue';
import App from './App.vue';
import './style.css';

createApp(App).mount('#app');

// 开发时给截图和检查脚本用
if (import.meta.env.DEV) {
  void Promise.all([import('./store'), import('./stage'), import('./kits'), import('./take')]).then(([store, stage, kits, take]) => {
    const ui = {
      ...store,
      get fx() {
        return stage.fx;
      },
      stage: stage.stage,
      kill: stage.kill,
      take: take.take,
      own: take.own,
      kit: (id: string) => kits.applyKit(store.s, kits.KITS.find(k => k.id === id)!),
    };
    (window as unknown as Record<string, unknown>).__ui = ui;
  });
}
