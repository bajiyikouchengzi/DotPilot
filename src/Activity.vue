<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { Activity, Bot, RefreshCw, Network } from 'lucide-vue-next'
import { format, type ProcessItem } from './model'

const tasks = ref<ProcessItem[]>([])
const points = ref<number[]>([])
const updated = ref('')
const error = ref('')
const loading = ref(false)
const filter = ref('全部进程')
const limit = ref(2048)
const running = ref(true)
const alarm = computed(() => limit.value > 0 && memory.value >= limit.value * 1024 ** 2)
const services = computed(() => tasks.value.filter((task) => task.service))
const detached = computed(() => tasks.value.filter((task) => task.detached))
const rows = computed(() =>
  filter.value === 'MCP 服务'
    ? services.value
    : filter.value === '父进程待核实'
      ? detached.value
      : tasks.value,
)
const memory = computed(() => tasks.value.reduce((n, t) => n + t.memory, 0))
const peak = computed(() => Math.max(...points.value, 1))
let timer: number

async function refresh() {
  if (loading.value) return
  loading.value = true
  try {
    tasks.value = await invoke<ProcessItem[]>('activity')
    points.value = [...points.value.slice(-29), memory.value]
    updated.value = new Date().toLocaleTimeString('zh-CN')
    error.value = ''
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}
onMounted(() => {
  refresh()
  // 只在当前页面短时采样，不将 PID、进程名和内存曲线写入本地快照。
  timer = window.setInterval(() => {
    if (running.value) refresh()
  }, 10000)
})
onUnmounted(() => window.clearInterval(timer))
</script>
<template>
  <section>
    <article class="card padded activityPanel">
      <header>
        <h2>已识别进程的内存趋势</h2>
        <small class="push">{{ running ? '每 10 秒采样' : '自动采样已暂停' }}　{{ updated }}</small>
        <button class="link" @click="running = !running">{{ running ? '暂停' : '继续' }}</button>
        <button class="btn" :disabled="loading" @click="refresh">
          <RefreshCw :size="15" />立即刷新
        </button>
      </header>
      <div class="trendHead">
        <strong>{{ format(memory) }}</strong><span
          >{{ tasks.length }} 个进程 · {{ services.length }} 个具名 MCP 服务</span
        >
      </div>
      <div class="chart">
        <button
          v-for="(value, i) in points"
          :key="i"
          :class="{ current: i === points.length - 1 }"
          :title="format(value)"
          disabled
        >
          <i :style="{ height: Math.max(2, (value / peak) * 100) + '%' }" />
        </button>
      </div>
      <div class="threshold">
        <label
          >内存提醒阈值 <input type="number" min="0" step="128" v-model.number="limit" /> MiB</label
        >
        <b v-if="alarm">已达到提醒阈值，请检查运行中的任务。</b>
        <small v-else>仅在当前页面提醒，设为 0 关闭</small>
      </div>
      <p class="muted">
        仅按进程名识别。通用解释器下的服务可能未列出，内存合计可能包含共享页。父进程缺失或为系统进程不代表可以结束任务。
      </p>
    </article>
    <div class="tabs">
      <button
        v-for="name in ['全部进程', 'MCP 服务', '父进程待核实']"
        :key="name"
        :class="{ on: filter === name }"
        @click="filter = name"
      >
        {{ name }}
      </button>
    </div>
    <p class="warning" v-if="error">{{ error }}</p>
    <div class="card empty" v-if="!rows.length">
      {{ loading ? '正在采样…' : '没有识别到匹配的进程。' }}
    </div>
    <div class="card taskTable" v-else>
      <div class="resourceRow" v-for="task in rows" :key="task.pid + '-' + task.started">
        <span class="appIcon"><component :is="task.service ? Network : Bot" :size="20" /></span>
        <div class="ellipsis">
          <b>{{ task.name }}</b
          ><small>{{ task.app }} · PID {{ task.pid }}</small>
        </div>
        <span class="push tag" :class="task.detached ? 'mixed' : 'keep'"
          ><Activity :size="14" />{{ task.detached ? '父进程待核实' : '运行中' }}</span
        >
        <small
          >启动于
          {{ task.started ? new Date(task.started * 1000).toLocaleString('zh-CN') : '未知' }}</small
        >
        <b>{{ format(task.memory) }}</b>
      </div>
    </div>
  </section>
</template>
