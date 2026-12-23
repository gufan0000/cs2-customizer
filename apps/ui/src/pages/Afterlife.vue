<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from 'vue';
import { call } from '../core';
import { flush, s, toast } from '../store';
import Head from '../parts/Head.vue';
import More from '../parts/More.vue';
import Row from '../parts/Row.vue';
import Seg from '../parts/Seg.vue';
import Slide from '../parts/Slide.vue';
import Sw from '../parts/Sw.vue';
const SITES = [['douyin', '抖音'], ['bilibili', 'B 站'], ['kuaishou', '快手'], ['custom', '自己填网址']], MODES = [['deathmatch', '死斗'], ['casual', '休闲'], ['competitive', '竞技'], ['premier', '优先排位'], ['scrimcomp2v2', '双人'], ['gungameprogressive', '军备竞赛'], ['gungametrbomb', '拆弹突击'], ['survival', '危险区'], ['custom', '社区服、自定义']];
const on = ref(false);
async function tryIt(v: boolean) { await flush(); try { await call({ cmd: 'tryAfterlife', on: v }); on.value = v; } catch (e) { toast(typeof e === 'string' ? e : '没打开'); } }
onBeforeUnmount(() => { if (on.value) void tryIt(false); });
// 换了平台，核心会把旧窗口关掉
watch(() => [s.afterlife.platform, s.afterlife.url, s.afterlife.mobile, s.afterlife.browser], () => (on.value = false));
const flip = (m: string, v: boolean) => (s.afterlife.modes = v ? [...s.afterlife.modes, m] : s.afterlife.modes.filter(x => x !== m));
</script>
<template>
  <div class="wrap narrow">
    <Head fn="afterlife" />
    <section class="pane"><Row name="先看看样子" say="第一次要在里面登录，以后都记得"><button class="btn" @click="tryIt(!on)">{{ on ? '收起来' : '打开看看' }}</button></Row><Row name="看哪个"><select v-model="s.afterlife.platform" aria-label="看哪个"><option v-for="[k, n] in SITES" :key="k" :value="k">{{ n }}</option></select></Row><Row v-if="s.afterlife.platform === 'custom'" name="网址"><input :value="s.afterlife.url ?? ''" class="txt wide" type="text" placeholder="https://" aria-label="网址" @change="s.afterlife.url = ($event.target as HTMLInputElement).value.trim() || null" /></Row><span>放在屏幕哪边</span><Seg v-model="s.afterlife.side" label="放在屏幕哪边" :options="[['left', '左边'], ['right', '右边']]" /><Slide v-model="s.afterlife.height" name="多高" :min="30" :max="100" :times="100" unit="%" /></section>
    <section class="pane list"><h2>哪些模式里打开</h2><p v-if="!s.afterlife.modes.length" class="note no">一个都没选，死了也不会打开。至少打开一个。</p><Row v-for="[k, n] in MODES" :key="k" :name="n"><Sw :model-value="s.afterlife.modes.includes(k)" :label="n" @update:model-value="flip(k, $event)" /></Row></section>
    <section class="pane"><Slide v-model="s.afterlife.delayMs" name="死后等多久" :min="0" :max="10" :step="0.1" :times="0.001" unit=" 秒" /><Slide v-model="s.afterlife.maxPerMatch" name="每局最多" :min="0" :max="100" unit=" 次" zero="不限" /><More><Slide v-model="s.afterlife.maxStayMs" name="最多开着" :min="0" :max="1800" :step="10" :times="0.001" unit=" 秒" zero="一直" /><Row name="手机版网页" say="竖着的短视频要用手机版"><Sw v-model="s.afterlife.mobile" label="手机版网页" /></Row></More></section>
  </div>
</template>
