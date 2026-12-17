<script setup lang="ts">
import { computed, ref } from 'vue'
import { FolderOpen, Boxes, MessagesSquare, Puzzle, Cpu } from 'lucide-vue-next'
import { format, fileDate, type Insight } from './model'
const props = defineProps<{ items: Insight[] }>()
defineEmits<{ reveal: [path: string] }>()
const filters = ['按应用', '技能与插件', '模型', '会话', '运行环境']
const current = ref(filters[0])
const rows = computed(() => props.items.filter((i) => i.kind === current.value))
const icons: Record<string, typeof Boxes> = {
  技能与插件: Puzzle,
  模型: Boxes,
  会话: MessagesSquare,
  运行环境: Cpu,
}
</script>
<template>
  <div class="tabs">
    <button
      v-for="name in filters"
      :key="name"
      :class="{ on: current === name }"
      @click="current = name"
    >
      {{ name }}
    </button>
  </div>
  <slot v-if="current === '按应用'" />
  <template v-else>
    <p class="muted">
      {{ rows.length }} 组资源 · {{ format(rows.reduce((n, r) => n + r.size, 0)) }} ·
      仅统计已识别的默认目录，文件数不等于资源数量。
    </p>
    <article class="card group" v-for="item in rows" :key="item.path">
      <div class="groupLine">
        <span class="appIcon"><component :is="icons[item.kind]" :size="20" /></span>
        <div class="groupTitle">
          <h2>{{ item.app }} · {{ item.title }}</h2>
          <p class="ellipsis" :title="item.path">~/{{ item.path }}</p>
        </div>
        <small>{{ item.files.toLocaleString() }} 个文件 · {{ fileDate(item.modified) }}</small>
        <b>{{ format(item.size) }}</b>
        <button class="btn" @click="$emit('reveal', item.path)">
          <FolderOpen :size="15" />定位
        </button>
      </div>
      <p class="muted">{{ item.note }}</p>
    </article>
    <div v-if="!rows.length" class="card empty">本次扫描未发现对应资源。</div>
  </template>
</template>
