<script setup lang="ts">
import { computed, ref } from 'vue'
import { History, ArrowDownRight, ArrowUpRight, Minus } from 'lucide-vue-next'
import { type Snapshot, format, date, signed, sameScope, changes } from './model'
const props = defineProps<{ scans: Snapshot[] }>()
const position = ref(0)
const current = computed(() => props.scans[position.value])
const similar = computed(() => props.scans.filter((item) => sameScope(item, current.value)))
const before = computed(() => similar.value.find((item) => item.at < current.value.at))
const diff = computed(() => (before.value ? changes(current.value, before.value) : []))
const bars = computed(() => {
  const list = similar.value.slice().reverse()
  const max = Math.max(...list.map((s) => s.total), 1)
  return list.map((s) => ({
    scan: s,
    height: Math.max(2, (s.total / max) * 100),
    index: props.scans.indexOf(s),
  }))
})
</script>

<template>
  <div class="historyPage" v-if="current">
    <section class="card padded">
      <header>
        <h2>空间变化</h2>
        <span class="muted">同一范围 · {{ similar.length }} 次扫描</span>
      </header>
      <div class="trendHead">
        <strong>{{ format(current.total) }}</strong>
        <span v-if="before && !current.errors && !before.errors"
          >较前一次 {{ signed(current.total - before.total) }}</span
        >
        <span v-else-if="before"
          >可比目录净变化 {{ signed(diff.reduce((n, d) => n + (d.delta ?? 0), 0)) }} ·
          已排除缺失或异常项</span
        >
        <span v-else>基准快照 · 再次扫描后显示变化</span>
      </div>
      <div class="chart">
        <button
          v-for="bar in bars"
          :key="bar.scan.at"
          :title="date(bar.scan.at) + ' · ' + format(bar.scan.total)"
          :class="{ current: bar.index === position }"
          @click="position = bar.index"
        >
          <i :style="{ height: bar.height + '%' }" />
        </button>
      </div>
      <div class="axis">
        <span>{{ date(bars[0].scan.at) }}</span>
        <span v-if="bars.length > 1">{{ date(bars[bars.length - 1].scan.at) }}</span>
      </div>
    </section>
    <div class="split">
      <article class="card padded">
        <h2>扫描记录</h2>
        <button
          class="record"
          v-for="(s, index) in scans"
          :key="s.at"
          :class="{ chosen: position === index }"
          @click="position = index"
        >
          <History :size="17" />
          <span
            >{{ date(s.at)
            }}<small
              >{{ s.rows.length }} 个目录 · {{ s.extended ? '含应用数据' : '仅点目录' }}</small
            ></span
          >
          <b>{{ format(s.total) }}</b>
        </button>
      </article>
      <article class="card padded">
        <h2>目录变化</h2>
        <p class="muted" v-if="before">{{ date(before.at) }} → {{ date(current.at) }}</p>
        <p class="muted" v-if="!diff.length">
          {{ before ? '未发现目录大小变化。' : '还没有更早的同范围快照。' }}
        </p>
        <div class="change" v-for="d in diff" :key="d.path">
          <span class="ellipsis" :title="d.path">{{ d.path }}</span>
          <b :class="d.delta === null ? 'muted' : d.delta > 0 ? 'up' : 'down'">
            <component
              :is="d.delta === null ? Minus : d.delta > 0 ? ArrowUpRight : ArrowDownRight"
              :size="15"
            />
            {{ d.label }}
          </b>
        </div>
      </article>
    </div>
  </div>
  <div v-else class="card empty">尚无本地扫描记录</div>
</template>
