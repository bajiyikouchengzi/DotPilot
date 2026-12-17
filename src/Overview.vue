<script setup lang="ts">
import { computed } from 'vue'
import { ChevronRight, HardDrive, Info, FolderClosed } from 'lucide-vue-next'
import { type Row, type Snapshot, groups, format, basename } from './model'

const props = defineProps<{ scan: Snapshot }>()
defineEmits<{ select: [row: Row]; category: [name: string]; all: []; info: [] }>()

const segments = computed(() => {
  let offset = 0
  return groups.map((group) => {
    const rows = props.scan.rows.filter((row) => row.category === group.name)
    const size = rows.reduce((sum, row) => sum + row.size, 0)
    const percent = (100 * size) / (props.scan.total || 1)
    const part = { ...group, size, percent, offset, count: rows.length }
    offset += percent
    return part
  })
})
const top = computed(() => props.scan.rows.filter((r) => r.size > 0).slice(0, 5))
</script>

<template>
  <section class="summary">
    <article class="card distribution">
      <header>
        <h2>空间分布</h2>
        <button class="bare" title="查看统计口径" @click="$emit('info')">
          <Info :size="15" />
        </button>
      </header>
      <div class="composition">
        <div class="ring">
          <svg viewBox="0 0 200 200" aria-hidden="true">
            <circle cx="100" cy="100" r="87" stroke="#e9eef7" />
            <circle
              v-for="g in segments"
              :key="g.name"
              cx="100"
              cy="100"
              r="87"
              :stroke="g.color"
              pathLength="100"
              :stroke-dasharray="Math.max(0, g.percent - Math.min(0.55, g.percent * 0.1)) + ' 100'"
              :stroke-dashoffset="-g.offset"
              transform="rotate(-90 100 100)"
            />
          </svg>
          <div class="ringText">
            <HardDrive :size="22" />
            <strong>{{ format(scan.total).split(' ')[0] }}</strong>
            <span>总占用 · {{ format(scan.total).split(' ')[1] }}</span>
          </div>
        </div>
        <div class="legend">
          <button
            v-for="group in segments"
            :key="group.name"
            :disabled="!group.count"
            @click="$emit('category', group.name)"
            :title="group.count + ' 个目录 · ' + group.percent.toFixed(1) + '%'"
          >
            <i :style="{ background: group.color }"></i>
            {{ group.name }} <b>{{ format(group.size) }}</b>
          </button>
        </div>
      </div>
    </article>
    <article class="card ranking">
      <header>
        <h2>目录占用排行</h2>
        <button class="link" @click="$emit('all')">查看全部 <ChevronRight :size="15" /></button>
      </header>
      <div class="ranks" v-if="top.length">
        <button
          v-for="row in top"
          :key="row.path"
          @click="$emit('select', row)"
          :title="'~/' + row.path"
        >
          <FolderClosed :size="18" class="folder" />
          <span class="ellipsis">{{ basename(row.path) }}</span>
          <span class="meter"><i :style="{ width: (row.size / top[0].size) * 100 + '%' }" /></span>
          <b>{{ format(row.size) }}</b>
        </button>
      </div>
      <p v-else class="muted">暂无非零占用目录</p>
    </article>
  </section>
</template>
