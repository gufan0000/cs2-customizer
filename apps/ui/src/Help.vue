<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { call } from './core';
import type { Diagnosis } from './gen/Diagnosis';
import { ASKS } from './help';
import { go, status, toast, ui } from './store';
const dlg = ref<HTMLDialogElement>(), dia = ref<Diagnosis | null>(null), busy = ref(false);
const ask = computed(() => ASKS.find(a => a.id === ui.help)), ans = computed(() => ask.value?.answer());
const bad = computed(() => dia.value?.checks.filter(c => !c.ok) ?? []);
const look = async () => (dia.value = await call<Diagnosis>({ cmd: 'diagnose' }).catch(() => null));
async function repair() {
  busy.value = true;
  try { await call({ cmd: 'repairGame' }); toast('重新装好了。CS2 开着的话，关掉重开一次'); } catch (e) { toast(typeof e === 'string' ? e : '没装成，先把 CS2 关掉再试'); }
  await look();
  busy.value = false;
}
const elevate = () => call({ cmd: 'elevate' }).catch(e => toast(typeof e === 'string' ? e : '没重开成，再试一次'));
onMounted(() => { dlg.value!.showModal(); void look(); });
</script>
<template>
  <dialog id="dlg" ref="dlg" @close="ui.help = null" @click="$event.target === dlg && dlg!.close()">
    <h2>{{ ask?.name ?? '哪里不对？' }}</h2>
    <div v-if="bad.length" class="bad"><p v-for="c in bad" :key="c.id">{{ c.now }}</p><button v-if="bad.some(c => c.id === 'files')" class="btn go" :disabled="busy" @click="repair">{{ busy ? '正在装' : '帮我重新装好' }}</button><button v-if="bad.some(c => c.id === 'admin')" class="btn go" @click="elevate">用管理员身份重开</button><button v-if="bad.some(c => c.id === 'missing')" class="btn" @click="dlg!.close(); go('lib')">去素材库</button></div>
    <template v-if="ans"><p>{{ ans.say }}</p><button class="btn big" :class="{ go: !bad.length }" @click="dlg!.close(); ans.act()">{{ ans.button }}</button><p v-if="ans.then" class="then">{{ ans.then }}</p><button class="lnk" @click="ui.help = ''">是别的问题</button></template>
    <template v-else><div class="asks"><button v-for="a in ASKS" :key="a.id" @click="ui.help = a.id">{{ a.name }}</button></div><p v-if="dia && !bad.length" class="then">{{ status.game?.connected ? 'CS2 已连接，正在收到游戏数据。' : '软件这边都正常。打开 CS2 进一局，就会有反应。' }}</p></template>
    <button class="x" aria-label="关闭" @click="dlg!.close()">×</button>
  </dialog>
</template>
