<script setup lang="ts">
import { computed, ref } from 'vue';
import { choose } from '../core';
import { call } from '../core';
import { kitNow } from '../kits';
import { kill } from '../stage';
import { flush, go, s, status, toast, ui } from '../store';
import KitGrid from '../parts/KitGrid.vue';
const files = ref(false);
const STEPS = ['连上游戏', '挑一套', '进游戏'], kit = computed(() => kitNow(s));
async function pick() { const [d] = await choose(true); if (d) { s.general.gameDir = d; await flush(); } }
async function step(n: number) {
  const first = ui.step === 1 && n > 1;
  ui.step = n;
  if (n === 2 && !ui.imported) kill(3, { quiet: true });
  if (first && status.gameDir && !status.gameFilesOk) await call({ cmd: 'repairGame' }).catch(e => toast(typeof e === 'string' ? e : '游戏里的文件没放好，进软件后点「没反应？」'));
}
function done() { s.general.onboarded = true; go('home'); kill(5, { who: 'Finn' }); toast('可以用了。改什么都会马上生效，不用保存'); }
</script>
<template>
  <div class="guide" :class="'g' + ui.step">
    <ol class="steps3"><li v-for="(t, i) in STEPS" :key="t" :class="{ done: i + 1 < ui.step }" :aria-current="i + 1 === ui.step ? 'step' : undefined">{{ t }}</li></ol>
    <template v-if="ui.step === 1">
      <h1>{{ ui.imported ? '以前的设置都搬过来了' : '先连上 CS2' }}</h1>
      <p v-if="ui.imported">一共搬了 {{ ui.imported.settings }} 项，声音和图标正在后台搬，不用等。旧版软件和它的文件没有动。<template v-if="ui.imported.notes.length"><br />{{ ui.imported.notes[0] }}<template v-if="ui.imported.notes.length > 1">，另外还有 {{ ui.imported.notes.length - 1 }} 处小调整</template></template></p>
      <p v-else-if="status.gameDir">软件已经自动找到游戏，需要的文件也会帮你放好。你什么都不用做。<br /><button class="lnk" :aria-expanded="files" @click="files = !files">会放哪些文件？</button></p>
      <ul v-if="files" class="notes"><li>一个让 CS2 把血量、击杀这些消息发给软件的文件，这是 Valve 官方留的接口。</li><li>几个 fanpai 开头的配置文件，换视角、改血量颜色时用。</li><li>在 autoexec.cfg 末尾加一行，原来的内容不动，另外留一份备份。</li><li>不想放就点「跳过，直接用」。</li></ul>
      <p v-else>没有自动找到 CS2。点下面的按钮，选它的安装文件夹。</p>
      <div v-if="status.gameDir" class="found"><b>找到 CS2 了</b><small>位置不对？<button class="lnk" @click="pick">自己选文件夹</button></small></div>
      <div class="bar"><button v-if="!status.gameDir" class="btn go big" @click="pick">选 CS2 文件夹</button><button v-else class="btn go big" @click="step(ui.imported ? 3 : 2)">下一步</button><button class="lnk" @click="done">跳过，直接用</button></div>
    </template>
    <template v-else-if="ui.step === 2">
      <h1>挑一套喜欢的</h1><p>点哪套就能看到、听到。以后随时能换，也能一项一项自己改。</p><KitGrid />
      <div class="bar"><button class="btn go big" @click="step(3)">{{ kit ? `就用「${kit.name}」` : '先不挑，下一步' }}</button><button class="btn" @click="step(1)">上一步</button></div>
    </template>
    <template v-else>
      <h1>进游戏杀一个试试</h1>
      <ol class="todo"><li>打开 CS2。如果它已经开着，关掉重开一次。</li><li>在游戏设置里，把显示模式改成「无边框窗口化」。</li><li>和机器人打一局，杀一个人，就能看到效果。</li></ol>
      <div class="bar"><button class="btn go big" @click="done">知道了，开始用</button><button class="btn" @click="step(ui.imported ? 1 : 2)">上一步</button><button class="lnk" @click="ui.help = ''">没反应怎么办？</button></div>
    </template>
  </div>
</template>
