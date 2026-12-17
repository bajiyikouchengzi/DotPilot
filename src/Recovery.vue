<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { invoke } from '@tauri-apps/api/core'
import {
  ArchiveRestore,
  RefreshCw,
  History,
  Trash2,
  Undo2,
  FolderTree,
  List,
  ChevronRight,
  Folder,
  FolderOpen,
  FileText,
  ChevronsDownUp,
  ChevronsUpDown,
} from 'lucide-vue-next'
import { format, basename, type RecordItem, type FileRequest } from './model'
import { buildRecoveryTree, recoveryLines } from './recoveryTree'
import CheckGroup from './CheckGroup.vue'
import { useSelection } from './useSelection'
const props = defineProps<{ working: boolean; protectedRoots: string[] }>()
const emit = defineEmits<{ request: [request: FileRequest] }>()
const list = ref<RecordItem[]>([])
const failure = ref('')
const loading = ref(false)
const tab = ref('可恢复')
const target = ref('')
const confirm = ref('')
const { chosen, marked, pick, toggle, clear, state, limited } = useSelection()
const modal = ref<HTMLDialogElement>()
const batchAction = ref<'restore' | 'purge'>('restore')
const selected = computed(() => pending.value.filter((r) => marked.value.has(r.id)))
const canPurge = computed(
  () =>
    selected.value.length > 0 &&
    selected.value.every((r) => r.status === '已隔离' && !protectedPath(r.source)),
)
const phrase = computed(() =>
  selected.value.length === 1 ? '永久删除' : '永久删除 ' + selected.value.length + ' 项',
)
function reviewBatch(action: 'restore' | 'purge') {
  if (props.working || !selected.value.length || (action === 'purge' && !canPurge.value)) return
  beginPurge('')
  batchAction.value = action
  modal.value?.showModal()
}
function submitBatch() {
  if (batchAction.value === 'purge' && (!canPurge.value || confirm.value !== phrase.value)) return
  modal.value?.close()
  emit('request', {
    action: batchAction.value,
    ids: selected.value.map((r) => r.id),
    confirmation: confirm.value,
  })
  confirm.value = ''
}
const labels = { clean: '清理', delete: '删除', move: '移动' }
const pending = computed(() => list.value.filter(isRecoverable))
function isRecoverable(record: RecordItem) {
  return record.status === '已隔离' || record.status === '已移动'
}
const size = computed(() =>
  list.value.filter((r) => r.status === '已隔离').reduce((n, r) => n + r.size, 0),
)
const rows = computed(() => (tab.value === '可恢复' ? pending.value : list.value))
const treeMode = ref(true)
const tree = computed(() => buildRecoveryTree(rows.value))
const open = ref(new Set<string>())
const details = ref(new Set<string>())
const lines = computed(() =>
  treeMode.value
    ? recoveryLines(tree.value.root, open.value)
    : rows.value.map((record) => ({ kind: 'file' as const, record, depth: 0 })),
)
// Shift 只跨越当前可见文件；勾选目录则包含这个目录下折叠的文件。
const visibleIds = computed(() =>
  lines.value.flatMap((line) => (line.kind === 'file' ? [line.record.id] : [])),
)
const pendingIds = computed(() => pending.value.map((r) => r.id))
const hiddenCount = computed(
  () => selected.value.length - visibleIds.value.filter((id) => marked.value.has(id)).length,
)
const fullyOpen = computed(() => open.value.size === tree.value.branches.size)
watch(tree, ({ expanded }) => {
  open.value = new Set(expanded)
  details.value.clear()
})
function toggleFolder(path: string) {
  if (!open.value.delete(path)) open.value.add(path)
  beginPurge('')
}
function expandAll(expanded: boolean) {
  open.value = expanded ? new Set(tree.value.branches) : new Set()
  beginPurge('')
}
function setView(enabled: boolean) {
  treeMode.value = enabled
  beginPurge('')
}
function toggleDetails(id: string) {
  if (!details.value.delete(id)) details.value.add(id)
}
function displayTime(time: number) {
  return time ? new Date(time * 1000).toLocaleString('zh-CN', { hour12: false }) : '时间未知'
}
function selectedIn(ids: string[]) {
  return ids.reduce((sum, id) => sum + Number(marked.value.has(id)), 0)
}
watch(chosen, () => beginPurge(''))
async function refresh() {
  clear()
  list.value = []
  loading.value = true
  target.value = ''
  failure.value = ''
  try {
    list.value = await invoke<RecordItem[]>('recovery_records')
  } catch (e) {
    failure.value = String(e)
  } finally {
    loading.value = false
  }
}
function protectedPath(source: string) {
  return props.protectedRoots.some((p) => source.startsWith(p + '/'))
}
function changeTab(name: string) {
  clear()
  tab.value = name
  beginPurge('')
}
function beginPurge(id: string) {
  target.value = id
  confirm.value = ''
}
function purge(id: string) {
  if (id !== target.value || confirm.value !== '永久删除') return
  emit('request', { action: 'purge', ids: [id], confirmation: confirm.value })
  beginPurge('')
}
onMounted(refresh)
</script>
<template>
  <section>
    <dialog ref="modal" aria-labelledby="batchTitle" @close="confirm = ''">
      <section class="dialogBody">
        <h2 id="batchTitle">
          {{ batchAction === 'restore' ? '批量恢复' : '永久删除' }} · {{ selected.length }} 项
        </h2>
        <p>
          {{
            batchAction === 'restore'
              ? '将逐项恢复到原位，遇到同名文件时跳过。'
              : '以下隔离副本将永久删除，无法撤销。请逐项核对原路径。'
          }}
        </p>
        <div class="reviewList">
          <div v-for="r in selected" :key="r.id">
            <b>~/{{ r.source }}</b>
            <small
              >{{ r.status }} · {{ format(r.size) }} ·
              {{ new Date(r.time * 1000).toLocaleString('zh-CN') }}</small
            >
          </div>
        </div>
        <label v-if="batchAction === 'purge'" class="confirmLine"
          >请输入「{{ phrase }}」
          <input autocomplete="off" v-model="confirm" :placeholder="phrase" />
        </label>
        <div class="tools">
          <button autofocus class="btn" @click="modal?.close()">取消</button>
          <button
            class="btn"
            :class="batchAction === 'purge' ? 'danger' : 'primary'"
            :disabled="
              working || !selected.length || (batchAction === 'purge' && confirm !== phrase)
            "
            @click="submitBatch"
          >
            继续确认
          </button>
        </div>
      </section>
    </dialog>
    <div class="card banner">
      <div class="heroIcon"><ArchiveRestore :size="25" /></div>
      <div>
        <h2>可恢复 {{ pending.length }} 项 · 隔离文件 {{ format(size) }}</h2>
        <p>仅限由 DotPilot 处理且未被修改的文件。恢复不覆盖现有文件。</p>
        <p>永久删除仅适用于隔离区，操作后无法撤销。</p>
      </div>
      <button class="btn" :disabled="working || loading" @click="refresh">
        <RefreshCw :size="15" />刷新
      </button>
    </div>
    <div class="tabs">
      <button
        v-for="name in ['可恢复', '操作记录']"
        :key="name"
        :class="{ on: tab === name }"
        @click="changeTab(name)"
      >
        {{ name }}
      </button>
      <div class="viewSwitch push" role="group" aria-label="记录显示方式">
        <button :aria-pressed="treeMode" @click="setView(true)">
          <FolderTree :size="15" />目录树
        </button>
        <button :aria-pressed="!treeMode" @click="setView(false)">
          <List :size="15" />时间列表
        </button>
      </div>
    </div>
    <p class="warning" v-if="failure">{{ failure }}</p>
    <div class="card empty" v-else-if="!rows.length">
      <History :size="28" />
      <p>{{ loading ? '正在读取记录…' : tab === '可恢复' ? '暂无可恢复文件' : '暂无操作记录' }}</p>
    </div>
    <section v-else class="card recoveryPanel">
      <header class="treeToolbar">
        <label v-if="tab === '可恢复'">
          <CheckGroup
            label="全选可恢复文件"
            :state="state(pendingIds)"
            :disabled="working"
            @toggle="toggle(pendingIds)"
          />
          全选可恢复文件
        </label>
        <b v-else>共 {{ rows.length }} 条记录</b>
        <small v-if="tab === '可恢复'">
          {{ limited ? '已达上限，请分批处理' : 'Shift 连选 · 每次最多 100 项' }}
        </small>
        <small v-else>按记录汇总大小，不代表当前磁盘占用</small>
        <div v-if="treeMode && tree.branches.size" class="tools push">
          <button class="link" :disabled="fullyOpen" @click="expandAll(true)">
            <ChevronsUpDown :size="15" />全部展开
          </button>
          <button class="link" :disabled="!open.size" @click="expandAll(false)">
            <ChevronsDownUp :size="15" />全部收起
          </button>
        </div>
      </header>
      <div class="recoveryRow headings" :class="{ history: tab !== '可恢复' }">
        <span v-if="tab === '可恢复'" />
        <span>{{ treeMode ? '原始目录 / 文件' : '文件 / 原路径' }}</span>
        <span>数量 / 状态</span>
        <span>最近操作</span>
        <span class="bytes">大小</span>
        <span class="bytes">操作</span>
      </div>
      <template
        v-for="line in lines"
        :key="line.kind === 'folder' ? 'folder:' + line.folder.path : 'file:' + line.record.id"
      >
        <div
          v-if="line.kind === 'folder'"
          class="recoveryRow folderLine"
          :class="{
            history: tab !== '可恢复',
            levelZero: line.depth === 0,
            checked: state(line.folder.ids) !== 'none',
          }"
        >
          <CheckGroup
            v-if="tab === '可恢复'"
            :state="state(line.folder.ids)"
            :disabled="working"
            :label="'选择目录及所有子项 ~/' + line.folder.path"
            @toggle="toggle(line.folder.ids)"
          />
          <button
            class="entryName"
            :aria-expanded="open.has(line.folder.path)"
            :title="'~/' + line.folder.path"
            :style="{ paddingLeft: line.depth * 17 + 'px' }"
            @click="toggleFolder(line.folder.path)"
          >
            <ChevronRight
              class="branch"
              :class="{ rotated: open.has(line.folder.path) }"
              :size="15"
            />
            <component
              class="folder"
              :is="open.has(line.folder.path) ? FolderOpen : Folder"
              :size="18"
            />
            <b class="ellipsis">{{ line.folder.name }}</b>
          </button>
          <span class="quantity">
            <template v-if="selectedIn(line.folder.ids)"
              >{{ selectedIn(line.folder.ids) }} / </template
            >{{ line.folder.ids.length }} {{ tab === '可恢复' ? '项' : '条' }}
          </span>
          <small>{{ displayTime(line.folder.newest) }}</small>
          <b class="bytes">{{ format(line.folder.size) }}</b>
          <button class="link branchAction" @click="toggleFolder(line.folder.path)">
            {{ open.has(line.folder.path) ? '收起' : '展开' }}
          </button>
        </div>
        <template v-else>
          <div
            class="recoveryRow fileLine"
            :class="{ history: tab !== '可恢复', checked: marked.has(line.record.id) }"
          >
            <input
              v-if="tab === '可恢复'"
              type="checkbox"
              class="multiCheck"
              :checked="marked.has(line.record.id)"
              :aria-label="'选择 ' + line.record.source"
              :disabled="working || (!marked.has(line.record.id) && chosen.length >= 100)"
              @click="pick($event, line.record.id, visibleIds)"
            />
            <button
              class="entryName"
              :style="{ paddingLeft: treeMode ? line.depth * 17 + 21 + 'px' : '0' }"
              :title="'~/' + line.record.source"
              :aria-expanded="details.has(line.record.id)"
              @click="toggleDetails(line.record.id)"
            >
              <FileText :size="16" />
              <span class="ellipsis"
                >{{ basename(line.record.source) }}
                <small class="ellipsis" v-if="!treeMode">~/{{ line.record.source }}</small>
              </span>
            </button>
            <span
              class="tag"
              :class="
                line.record.status === '已隔离'
                  ? 'managed'
                  : line.record.status === '已移动'
                    ? 'keep'
                    : 'unknown'
              "
            >
              {{ labels[line.record.action] }} · {{ line.record.status }}
            </span>
            <small>{{ displayTime(line.record.time) }}</small>
            <b class="bytes">{{ format(line.record.size) }}</b>
            <div class="rowActions" v-if="!selected.length && isRecoverable(line.record)">
              <button
                class="link"
                :disabled="working"
                @click="$emit('request', { action: 'restore', ids: [line.record.id] })"
              >
                恢复原位
              </button>
              <button
                class="dangerLink"
                v-if="line.record.status === '已隔离'"
                :disabled="working || protectedPath(line.record.source)"
                @click="beginPurge(line.record.id)"
              >
                {{ protectedPath(line.record.source) ? '已保护' : '永久删除' }}
              </button>
            </div>
            <button class="link branchAction" v-else @click="toggleDetails(line.record.id)">
              {{ details.has(line.record.id) ? '收起' : '详情' }}
            </button>
          </div>
          <div
            v-if="details.has(line.record.id) || target === line.record.id"
            class="recordDetails"
          >
            <p>原路径　~/{{ line.record.source }}</p>
            <p v-if="line.record.status === '已移动' || line.record.status === '需核实'">
              记录位置　{{ line.record.location }}
            </p>
            <small>记录编号　{{ line.record.id }}</small>
            <div v-if="!selected.length && target === line.record.id" class="confirmLine">
              <label
                >不可撤销，请输入「永久删除」<input
                  v-model="confirm"
                  autocomplete="off"
                  placeholder="永久删除"
              /></label>
              <button class="btn" @click="beginPurge('')">取消</button>
              <button
                class="btn danger"
                :disabled="confirm !== '永久删除' || working"
                @click="purge(line.record.id)"
              >
                继续确认
              </button>
            </div>
          </div>
        </template>
      </template>
    </section>
    <div v-if="selected.length" class="card actionBar">
      <b
        >已选 {{ selected.length }} 项 ·
        {{ format(selected.reduce((sum, r) => sum + r.size, 0)) }}</b
      >
      <small v-if="hiddenCount">含 {{ hiddenCount }} 项折叠记录</small>
      <button class="link" @click="clear">取消选择</button>
      <button class="btn primary push" :disabled="working" @click="reviewBatch('restore')">
        <Undo2 :size="15" />批量恢复
      </button>
      <button
        class="btn danger"
        :title="canPurge ? '只删除选中隔离副本' : '只允许选择未保护的隔离文件'"
        :disabled="!canPurge || working"
        @click="reviewBatch('purge')"
      >
        <Trash2 :size="15" />永久删除所选
      </button>
    </div>
  </section>
</template>

<style scoped>
.viewSwitch {
  display: flex;
  padding: 3px;
  border-radius: 10px;
  border: 1px solid var(--line);
  background: #edf1f7;
}
.viewSwitch button {
  gap: 6px;
  padding: 6px 12px;
  border-radius: 7px;
}
.viewSwitch [aria-pressed='true'] {
  color: var(--blue);
  background: #fff;
  box-shadow: 0 1px 4px #20346015;
}
.recoveryPanel {
  overflow: hidden;
}
.treeToolbar {
  display: flex;
  justify-content: flex-start;
  padding: 16px 20px;
  font-size: 13px;
  gap: 15px;
}
.treeToolbar label,
.entryName,
.rowActions {
  display: flex;
  gap: 9px;
  align-items: center;
}
.treeToolbar label {
  cursor: pointer;
}
.recoveryRow {
  display: grid;
  align-items: center;
  grid-template-columns: 16px minmax(0, 1fr) 108px 148px 86px 138px;
  min-height: 49px;
  gap: 12px;
  padding: 6px 20px;
  border-top: 1px solid #edf0f6;
  color: #425470;
  font-size: 13px;
}
.recoveryRow.history {
  grid-template-columns: minmax(0, 1fr) 118px 148px 86px 138px;
}
.headings {
  background: #f7f9fd;
  color: var(--muted);
  min-height: 38px;
  font-size: 12px;
}
.entryName {
  justify-content: flex-start;
  min-width: 0;
  text-align: left;
  color: #263853;
  gap: 6px;
  padding-block: 5px;
}
.fileLine .entryName svg {
  color: #90a0bc;
}
.fileLine .entryName:hover {
  text-decoration: underline;
}
.levelZero .entryName {
  font-size: 14px;
}
.folderLine {
  background: #fbfcff;
}
.folderLine:not(.levelZero) .folder {
  fill: #c7dcff;
}
.quantity {
  color: #697c97;
  white-space: nowrap;
}
.bytes,
.branchAction {
  justify-self: end;
  white-space: nowrap;
}
.rowActions {
  justify-content: flex-end;
  white-space: nowrap;
  font-size: 13px;
}
.dangerLink {
  color: #ba3c45;
}
.checked,
.recordDetails {
  background: #f1f6ff;
}
.recordDetails {
  padding: 13px 24px 13px 48px;
  font-size: 13px;
  line-height: 1.9;
  overflow-wrap: anywhere;
}
.actionBar {
  flex-wrap: wrap;
}
@media (max-width: 1120px) {
  .recoveryRow {
    grid-template-columns: 16px minmax(0, 1fr) 99px 126px 76px 118px;
    padding-inline: 14px;
    gap: 8px;
  }
  .recoveryRow.history {
    grid-template-columns: minmax(0, 1fr) 109px 126px 76px 118px;
  }
  .rowActions,
  .rowActions button,
  .recoveryRow {
    font-size: 12px;
  }
  .treeToolbar {
    padding-inline: 14px;
    flex-wrap: wrap;
  }
}
</style>
