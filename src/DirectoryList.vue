<script setup lang="ts">
import { computed, ref, shallowReactive } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import CheckGroup from './CheckGroup.vue'
import { distinctRoots } from './selection'
import { useSelection } from './useSelection'
import {
  Search,
  ChevronRight,
  FolderOpen,
  ChevronsDownUp,
  LoaderCircle,
  Info,
  ArrowDown,
  ArrowUp,
  ChevronsUpDown,
  SlidersHorizontal,
  Folder,
  ShieldCheck,
  Boxes,
  Layers,
  CircleHelp,
  TriangleAlert,
} from 'lucide-vue-next'
import { basename, size, groups, format, protectedBy, type Row } from './model'

const props = defineProps<{
  rows: Row[]
  compact: boolean
  category: string
  at: number
  protectedRoots: string[]
  stale: boolean
}>()
const emit = defineEmits<{
  select: [row: Row]
  category: [category: string]
  all: []
  protect: [paths: string[]]
  maintain: [paths: string[]]
  reveal: [path: string]
}>()
const search = ref('')
const policy = ref('')
const source = ref('')
const sort = ref<'size' | 'files' | 'path'>('size')
const ascending = ref(false)
const policies: Record<string, { icon: typeof Folder; className: string }> = {
  重点保护: { icon: ShieldCheck, className: 'keep' },
  应用管理: { icon: Boxes, className: 'managed' },
  分类查看: { icon: Layers, className: 'mixed' },
  待识别: { icon: CircleHelp, className: 'unknown' },
}
const results = computed(() => {
  const query = search.value.trim().toLowerCase()
  return props.rows
    .filter((r) => {
      if (props.category && props.category !== r.category) return false
      if (policy.value && r.policy !== policy.value) return false
      if (source.value && r.path.startsWith('.') !== (source.value === 'home')) return false
      return [r.owner, r.category, r.path, r.note, ...r.parts.map((p) => p.name)]
        .join(' ')
        .toLowerCase()
        .includes(query)
    })
    .sort((a, b) => {
      const comparison =
        sort.value === 'path' ? a.path.localeCompare(b.path) : a[sort.value] - b[sort.value]
      return ascending.value ? comparison : -comparison
    })
})
function order(column: typeof sort.value) {
  ascending.value = sort.value === column ? !ascending.value : column === 'path'
  sort.value = column
}
function indicator(column: string) {
  return sort.value === column ? (ascending.value ? ArrowUp : ArrowDown) : ChevronsUpDown
}

type Child = Pick<Row, 'size' | 'files' | 'errors' | 'skipped' | 'children'> & { name: string }
type ChildPage = { total: number; entries: Child[]; direct_files: number; direct_size: number }
type Line = { row: Row; depth: number; root: Row; footer?: ChildPage }
const children = shallowReactive(new Map<string, ChildPage>())
const open = ref(new Set<string>())
const loading = ref(new Set<string>())
const failures = ref(new Map<string, string>())
const { chosen, marked, state, pick, toggle, clear } = useSelection(Infinity)
const known = shallowReactive(new Map<string, Row>(props.rows.map((row) => [row.path, row])))
const roots = computed(() => distinctRoots(chosen.value))
const combined = computed(() =>
  roots.value.reduce((sum, path) => sum + (known.get(path)?.size ?? 0), 0),
)

async function load(row: Row, root: Row) {
  if (loading.value.has(row.path)) return
  loading.value.add(row.path)
  failures.value.delete(row.path)
  const previous = children.get(row.path)
  try {
    const page = await invoke<ChildPage>('directory_children', {
      at: props.at,
      path: row.path,
      offset: previous?.entries.length ?? 0,
    })
    for (const file of page.entries) {
      const path = row.path + '/' + file.name
      const part = root.parts.find((p) => root.path + '/' + p.name === path)
      known.set(path, {
        ...file,
        path,
        parts: [],
        owner: part?.app ?? row.owner,
        policy: root.policy,
        category: root.category,
        note:
          (part?.label ? part.label + '。' : '') +
          '归属和分类参考上层目录；占用包含其所有可读子目录。',
      })
    }
    children.set(row.path, { ...page, entries: [...(previous?.entries ?? []), ...page.entries] })
  } catch (error) {
    failures.value.set(row.path, String(error))
  } finally {
    loading.value.delete(row.path)
  }
}
function rowClick(event: MouseEvent, row: Row, root: Row) {
  if (
    !(event.currentTarget instanceof HTMLButtonElement) &&
    (event.target as Element).closest('input,button')
  )
    return
  if (event.shiftKey || event.metaKey || event.ctrlKey) {
    pick(event, row.path, shown.value)
  } else if (row.children) {
    expand(row, root)
  } else {
    emit('select', row)
  }
}
function expand(row: Row, root: Row) {
  if (open.value.delete(row.path)) return
  open.value.add(row.path)
  if (!children.has(row.path)) void load(row, root)
}

// 展开状态与排序、筛选分离，重新展开时复用本次扫描缓存。
const lines = computed(() => {
  const list: Line[] = []
  function visit(row: Row, root: Row, depth: number) {
    list.push({ row, root, depth })
    if (!open.value.has(row.path)) return
    const page = children.get(row.path)
    if (!page) return
    for (const child of page.entries) {
      const node = known.get(row.path + '/' + child.name)
      if (node) visit(node, root, depth + 1)
    }
    if (page.direct_files || page.entries.length < page.total)
      list.push({ row, root, depth, footer: page })
  }
  for (const row of props.compact ? results.value.slice(0, 8) : results.value) visit(row, row, 0)
  return list
})
const shown = computed(() =>
  lines.value.filter((line) => !line.footer).map((line) => line.row.path),
)
const hidden = computed(
  () => chosen.value.length - shown.value.filter((path) => marked.value.has(path)).length,
)
</script>

<template>
  <section class="card directory">
    <header class="tableTools">
      <h2>
        目录明细 <span class="count">{{ results.length }}</span>
      </h2>
      <div class="tools">
        <button v-if="open.size" class="link" @click="open.clear()">
          <ChevronsDownUp :size="15" />全部收起
        </button>
        <label class="search">
          <Search :size="16" />
          <input
            v-model="search"
            placeholder="搜索目录或应用"
            type="search"
            aria-label="搜索目录或应用"
          />
        </label>
        <select v-if="!compact" v-model="source" aria-label="目录来源">
          <option value="">全部来源</option>
          <option value="home">主目录</option>
          <option value="app">平台应用数据</option>
        </select>
        <select v-if="!compact" v-model="policy" aria-label="管理建议">
          <option value="">全部建议</option>
          <option v-for="(_, key) in policies" :key="key">{{ key }}</option>
        </select>
        <label class="filter">
          <SlidersHorizontal :size="15" />
          <select
            :value="category"
            @change="$emit('category', ($event.target as HTMLSelectElement).value)"
            aria-label="用途分类"
          >
            <option value="">全部分类</option>
            <option v-for="g in groups" :key="g.name">{{ g.name }}</option>
          </select>
        </label>
      </div>
    </header>
    <div class="treeHelp" v-if="!chosen.length">
      <span>点击目录展开 · Shift 连选 · ⓘ 查看详情</span>
      <span v-if="open.size">子目录按占用降序显示，百分比为占根目录的比例</span>
    </div>
    <div v-if="chosen.length" class="selectionStrip">
      <b>已选 {{ chosen.length }} 项 · 去重合计 {{ format(combined) }}</b>
      <small v-if="hidden">{{ hidden }} 项未显示</small>
      <button class="link" @click="clear">取消选择</button>
      <button class="btn push" @click="$emit('protect', roots)">批量保护</button>
      <button v-if="!stale" class="btn primary" @click="$emit('maintain', roots)">
        查看维护项
      </button>
    </div>
    <div class="tableRow tableTitle">
      <CheckGroup
        :state="state(shown)"
        :disabled="!shown.length"
        label="全选或取消当前可见目录"
        @toggle="toggle(shown)"
      />
      <button @click="order('path')">
        目录名称 <component :is="indicator('path')" :size="13" />
      </button>
      <span>所属应用</span>
      <span>用途分类</span>
      <button @click="order('files')">
        文件数 <component :is="indicator('files')" :size="13" />
      </button>
      <button @click="order('size')">
        空间占用 <component :is="indicator('size')" :size="13" />
      </button>
      <span>管理建议</span>
    </div>
    <template
      v-for="{ row, depth, root, footer } in lines"
      :key="(footer ? 'footer:' : 'row:') + row.path"
    >
      <div v-if="footer" class="treeFooter">
        <span v-if="footer.direct_files"
          >本层文件与目录块 · {{ footer.direct_files.toLocaleString() }} 个文件 ·
          {{ format(footer.direct_size) }}</span
        >
        <button
          class="link"
          v-if="footer.entries.length < footer.total"
          :disabled="loading.has(row.path)"
          @click="load(row, root)"
        >
          加载更多子目录（{{ footer.entries.length }} / {{ footer.total }}）
        </button>
      </div>
      <div
        v-else
        class="tableRow item"
        @click="rowClick($event, row, root)"
        :class="{ nested: depth, checked: marked.has(row.path) }"
      >
        <input
          type="checkbox"
          class="multiCheck"
          :aria-label="'选择目录 ' + row.path"
          :checked="marked.has(row.path)"
          @click="pick($event, row.path, shown)"
        />
        <button
          class="rowName"
          :style="{ paddingLeft: Math.min(depth, 4) * 10 + 'px' }"
          :title="'~/' + row.path"
          :aria-expanded="row.children ? open.has(row.path) : undefined"
          @click.stop="rowClick($event, row, root)"
        >
          <LoaderCircle v-if="loading.has(row.path)" :size="15" class="spinning" />
          <ChevronRight
            v-else-if="row.children"
            :size="15"
            class="branch"
            :class="{ rotated: open.has(row.path) }"
          />
          <span v-else class="noBranch" />
          <component :is="open.has(row.path) ? FolderOpen : Folder" class="folder" :size="18" />
          <span class="ellipsis"
            >{{ basename(row.path) }}
            <small v-if="!depth && !row.path.startsWith('.')" class="ellipsis">{{
              row.path.substring(0, row.path.lastIndexOf('/'))
            }}</small>
          </span>
        </button>
        <span v-if="!depth" class="ellipsis" :title="row.owner">{{ row.owner }}</span>
        <span v-else class="ellipsis muted" :title="'~/' + row.path">{{
          row.children ? row.children + ' 个子目录' : '无子目录'
        }}</span>
        <span v-if="!depth" class="groupName"
          ><i :style="{ background: groups.find((g) => g.name === row.category)?.color }" />{{
            row.category
          }}</span
        >
        <span v-else class="treeShare" :title="'占 ' + root.path + ' 的比例'">
          <span class="meter"
            ><i :style="{ width: (row.size / (root.size || 1)) * 100 + '%' }" /></span
          >{{ ((row.size / (root.size || 1)) * 100).toFixed(1) }}%
        </span>
        <span>{{ row.errors && !row.files ? '—' : row.files.toLocaleString() }}</span>
        <b class="volume">{{ size(row) }}<TriangleAlert v-if="row.errors" :size="13" /></b>
        <button v-if="depth" class="link" @click="$emit('reveal', row.path)">
          <FolderOpen :size="14" />定位
        </button>
        <span v-else class="tag" :class="policies[row.policy].className">
          <component :is="policies[row.policy].icon" :size="14" />{{
            protectedBy(row.path, protectedRoots) ? '已保护' : row.policy
          }}
        </span>
        <button class="bare" :title="'查看详情 ' + row.path" @click="$emit('select', row)">
          <Info :size="16" />
        </button>
      </div>
      <div v-if="!footer && open.has(row.path) && failures.has(row.path)" class="treeFooter">
        {{ failures.get(row.path) }} <button class="link" @click="load(row, root)">重试</button>
      </div>
    </template>
    <div v-if="!results.length" class="empty">没有匹配的目录，请更换关键词或筛选条件。</div>
    <button v-if="compact && results.length > 8" class="more" @click="$emit('all')">
      进入完整目录分析 <ChevronRight :size="15" />
    </button>
  </section>
</template>
