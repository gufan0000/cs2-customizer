import { rm } from 'node:fs/promises';
import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';
import options from './options';

export default defineConfig({
  plugins: [
    vue(),
    options(),
    {
      // public/local 不进仓库：scene.jpg 是正式包的底图，其余是开发预览用的试听文件，不能打进去
      name: 'drop-samples',
      apply: 'build',
      async closeBundle() {
        const n = [1, 2, 3, 4, 5];
        await Promise.all([...n.map(i => `icon${i}.webp`), ...n.flatMap(i => n.map(p => `s${p - 1}-${i}.mp3`))].map(f => rm(`dist/local/${f}`, { force: true })));
      },
    },
  ],
  base: './',
  build: { target: 'chrome120', assetsInlineLimit: 0 },
  server: { host: '127.0.0.1', port: 5199, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
});
