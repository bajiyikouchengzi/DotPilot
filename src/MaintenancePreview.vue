<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import { ChevronRight, FileText, Folder, FolderOpen, LockKeyhole } from 'lucide-vue-next'
import { format } from './model'

interface Entry {
  name: string
  size: number
  files: number
  directory: boolean
}
const props = defineProps<{
  at: number
  path: string
  depth: number
  size: number
  files: number
  summaryOnly?: boolean
}>()
const entries = ref<Entry[]>([])
const open = ref(new Set<string>())
const loading = ref(false)
const more = ref(false)
const error = ref('')
const rest = computed(() => ({
  files: props.files - entries.value.reduce((n, e) => n + e.files, 0),
  size: Math.max(0, props.size - entries.value.reduce((n, e) => n + e.size, 0)),
}))

function toggle(name: string) {
  if (!open.value.delete(name)) open.value.add(name)
}

// 只读行没有文件操作 ID，按页读取同一次扫描的内存索引。
async function load() {
  if (props.summaryOnly || loading.value) return
  loading.value = true
  error.value = ''
  try {
    const page = await invoke<{ entries: Entry[]; more: boolean }>('maintenance_children', {
      at: props.at,
      path: props.path,
      offset: entries.value.length,
    })
    entries.value.push(...page.entries)
    more.value = page.more
  } catch (e) {
    error.value = String(e)
  } finally {
    loading.value = false
  }
}
onMounted(load)
</script>

<template>
  <template v-for="entry in entries" :key="entry.name">
    <div class="maintRow retained" :style="{ '--level': Math.min(depth, 6) }">
      <LockKeyhole :size="14" class="lock" />
      <button
        v-if="entry.directory"
        class="maintName"
        :title="'~/' + path + '/' + entry.name"
        :aria-expanded="open.has(entry.name)"
        @click="toggle(entry.name)"
      >
        <ChevronRight :size="15" class="branch" :class="{ rotated: open.has(entry.name) }" />
        <component :is="open.has(entry.name) ? FolderOpen : Folder" :size="16" class="folder" />
        <span class="ellipsis">{{ entry.name }}</span>
      </button>
      <span v-else class="maintName leaf" :title="'~/' + path + '/' + entry.name">
        <FileText :size="15" /><span class="ellipsis">{{ entry.name }}</span>
      </span>
      <small>{{ entry.directory ? entry.files.toLocaleString() + ' 个文件' : '保留' }}</small>
      <span class="amount">{{ format(entry.size) }}</span>
      <span class="amount">0 B</span>
      <small class="amount">只读</small>
    </div>
    <MaintenancePreview
      v-if="entry.directory && open.has(entry.name)"
      :at="at"
      :path="path + '/' + entry.name"
      :depth="depth + 1"
      :size="entry.size"
      :files="entry.files"
    />
  </template>
  <div v-if="rest.files > 0" class="maintRow retained" :style="{ '--level': Math.min(depth, 6) }">
    <LockKeyhole :size="14" class="lock" />
    <span class="maintName leaf">
      <span class="ellipsis" :title="error || undefined">{{
        error
          ? '明细读取失败'
          : loading
            ? '正在加载…'
            : summaryOnly
              ? '备份内容（仅汇总）'
              : more
                ? '其余只读内容'
                : '未索引的只读内容'
      }}</span>
    </span>
    <small>{{ rest.files.toLocaleString() }} 个文件</small>
    <span class="amount">{{ format(rest.size) }}</span>
    <span class="amount">0 B</span>
    <button v-if="error || more" class="link amount" :disabled="loading" @click="load">
      {{ error ? '重试' : '加载更多' }}
    </button>
    <small class="amount" v-else>只读</small>
  </div>
</template>
