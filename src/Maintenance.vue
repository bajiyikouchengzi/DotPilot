<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import {
  Archive,
  ArchiveRestore,
  ListChecks,
  Trash2,
  FolderInput,
  Folder,
  FolderOpen,
  FileText,
  AppWindow,
  ChevronRight,
  ChevronsDownUp,
  ChevronsUpDown,
  ShieldCheck,
  LockKeyhole,
  Info,
} from 'lucide-vue-next'
import CheckGroup from './CheckGroup.vue'
import MaintenancePreview from './MaintenancePreview.vue'
import { useSelection } from './useSelection'
import { protectedBy, fileDate, format, type FileRequest, type Insight } from './model'
import { buildMaintenanceTree, maintenanceLines, suggestedItems } from './maintenanceTree'

const props = defineProps<{
  items: Insight[]
  at: number
  protectedRoots: string[]
  working: boolean
  scope: string[]
}>()
const emit = defineEmits<{
  request: [request: FileRequest]
  reveal: [path: string]
  protect: [root: string]
  recovery: []
  unfilter: []
}>()
const filter = ref('全部')
const suggested = computed(() => filter.value === '建议清理')
const limit = computed(() => (suggested.value ? Infinity : 100))
const { chosen, marked, state, toggle: toggleGroup, limited, clear, pick } = useSelection(limit)
const expanded = ref(new Set<string>())
const visible = computed(() =>
  props.items
    .filter(
      (i) =>
        !['会话', '运行环境', '模型', '技能与插件'].includes(i.kind) &&
        (!props.scope.length || protectedBy(i.path, props.scope)),
    )
    .map((i) => (protectedBy(i.path, props.protectedRoots) ? { ...i, blocked: '自定义保护' } : i)),
)
const suggestions = computed(() => suggestedItems(visible.value))
const recommended = computed(() => buildMaintenanceTree(suggestions.value))
// 确认清单始终来自当前有效候选，切换分类不漏掉先前选中但已折叠的文件。
const choices = computed(() =>
  (suggested.value ? suggestions.value : visible.value).flatMap((item) =>
    item.blocked ? [] : item.candidates.map((file) => ({ ...file, path: item.path })),
  ),
)
const selected = computed(() => choices.value.filter((file) => marked.value.has(file.id)))
const review = ref<HTMLDialogElement>()
const pending = ref<'move' | 'clean' | 'delete'>('clean')
const actionLabels = { move: '移动', clean: '清理', delete: '删除' }
const categories = computed(() => [
  '全部',
  '建议清理',
  '可选择',
  ...new Set(visible.value.map((i) => i.kind)),
  '保护名单',
])
const matching = computed(() =>
  suggested.value
    ? suggestions.value
    : filter.value === '保护名单'
      ? visible.value
      : visible.value.filter(
          (item) =>
            filter.value === '全部' ||
            (filter.value === '可选择' && !item.blocked) ||
            filter.value === item.kind,
        ),
)
const tree = computed(() =>
  suggested.value ? recommended.value : buildMaintenanceTree(matching.value),
)
const lines = computed(() => maintenanceLines(tree.value.roots, expanded.value))
const shown = computed(() =>
  lines.value.flatMap((line) => (line.kind === 'file' && !line.item.blocked ? [line.file.id] : [])),
)
const hidden = computed(
  () => selected.value.length - shown.value.filter((id) => marked.value.has(id)).length,
)
const allOpen = computed(() => [...tree.value.branches].every((key) => expanded.value.has(key)))
const hasOpen = computed(() => [...tree.value.branches].some((key) => expanded.value.has(key)))
function protection(path: string) {
  return protectedBy(path, props.protectedRoots)
}
function count(ids: string[]) {
  return ids.reduce((sum, id) => sum + Number(marked.value.has(id)), 0)
}
function toggleFolder(key: string) {
  if (!expanded.value.delete(key)) expanded.value.add(key)
}
function toggleBranch(ids: string[]) {
  if (props.working || !ids.length) return
  // 达到上限时再次点半选父级，允许取消本组而不清空其他分支。
  if (chosen.value.length >= limit.value && state(ids) === 'some') {
    toggleGroup(ids.filter((id) => marked.value.has(id)))
    return
  }
  toggleGroup(ids)
}
function resetBranches() {
  expanded.value = new Set(suggested.value ? tree.value.branches : tree.value.expanded)
}
watch(choices, () => {
  chosen.value = selected.value.map((file) => file.id)
})
watch(
  () => props.scope,
  () => {
    filter.value = '全部'
    clear()
  },
)
watch([filter, () => props.scope], resetBranches, { immediate: true })
function changeFilter(tab: string) {
  // 建议模式与普通手选分离，避免误带其他分类的手选文件。
  if (suggested.value !== (tab === '建议清理')) clear()
  filter.value = tab
}
function selectSuggested() {
  if (props.working || !recommended.value.ids.length) return
  clear()
  filter.value = '建议清理'
  toggleGroup(recommended.value.ids)
  resetBranches()
}
function action(type: typeof pending.value) {
  if (suggested.value && type !== 'clean') return
  if (!selected.value.length || props.working) return
  pending.value = type
  review.value?.showModal()
}
function submit() {
  review.value?.close()
  emit('request', {
    action: pending.value,
    ids: selected.value.map((c) => c.id),
    suggested: suggested.value,
  })
}
</script>

<template>
  <section class="maintenance">
    <dialog ref="review" aria-labelledby="reviewTitle">
      <section class="dialogBody">
        <h2 id="reviewTitle">
          {{ suggested ? '建议清理' : actionLabels[pending] }}前核对 · {{ selected.length }} 项 ·
          {{ format(selected.reduce((n, file) => n + file.size, 0)) }}
        </h2>
        <p v-if="suggested && selected.length > 100">
          将分 {{ Math.ceil(selected.length / 100) }} 批确认，每批最多 100
          项。中途取消不会撤销之前的批次。
        </p>
        <p>
          {{
            pending === 'move'
              ? '接下来选择同卷目标文件夹，不覆盖同名文件。'
              : '文件将移入隔离区，原位置不再保留。可在恢复中心还原。'
          }}
        </p>
        <p>请确认没有更新、挂载或使用这些文件。下一步将显示系统确认框。</p>
        <div class="reviewList">
          <div v-for="(file, index) in selected" :key="file.id">
            <strong v-if="suggested && selected.length > 100 && index % 100 === 0" class="mint"
              >第 {{ Math.floor(index / 100) + 1 }} 批</strong
            >
            <small>~/{{ file.path }}/</small><b>{{ file.name }}</b>
            <small>{{ format(file.size) }} · {{ fileDate(file.modified) }}</small>
            <small v-if="file.suggestion" class="mint">{{ file.suggestion }}</small>
          </div>
        </div>
        <div class="tools">
          <button class="btn" autofocus @click="review?.close()">取消</button>
          <button
            class="btn primary confirmFiles"
            :disabled="working || !selected.length"
            @click="submit"
          >
            {{ pending === 'move' ? '选择文件夹' : '继续确认' }}
          </button>
        </div>
      </section>
    </dialog>
    <div class="card banner summaryBanner">
      <div class="heroIcon"><Archive :size="25" /></div>
      <div class="totals">
        <div>
          <small>{{ suggested ? '建议项占用' : '维护项占用' }}</small><strong>{{
            format(tree.size)
          }}</strong>
        </div>
        <div>
          <small>可清理空间</small><strong class="mint">{{ format(tree.cleanable) }}</strong>
        </div>
        <div>
          <small>可选文件</small><strong>{{ tree.ids.length.toLocaleString() }} 项</strong>
        </div>
      </div>
      <button class="btn" @click="$emit('recovery')"><ArchiveRestore :size="16" />恢复中心</button>
      <p>
        占用仅统计当前筛选的维护目录。可清理空间是符合规则的文件占用，清理后先隔离，不立即释放空间。
      </p>
    </div>
    <div v-if="scope.length" class="selectionStrip scopeHint">
      <span class="ellipsis" :title="scope.join('、')"
        >仅查看所选范围：~/{{ scope[0]
        }}{{ scope.length > 1 ? ' 等 ' + scope.length + ' 个目录' : '' }}</span
      >
      <button class="link push" @click="$emit('unfilter')">显示所有目录</button>
    </div>
    <section class="suggestionBar" v-if="filter !== '保护名单'">
      <ListChecks :size="23" />
      <div>
        <b v-if="recommended.ids.length"
          >建议清理 {{ recommended.ids.length }} 项 · {{ format(recommended.cleanable) }}</b
        >
        <b v-else>暂无建议清理的文件</b>
        <small>满 30 天的旧日志、满 90 天的 SDK 下载归档。保留最新一份，跳过保护项。</small>
        <small v-if="!suggested && chosen.length">一键勾选会替换当前选择，不会直接清理。</small>
      </div>
      <button
        v-if="suggested && selected.length"
        class="btn primary push"
        :disabled="working"
        @click="action('clean')"
      >
        <Archive :size="15" />核对并清理 {{ selected.length }} 项
      </button>
      <button
        v-else
        class="btn primary push"
        :disabled="working || !recommended.ids.length"
        @click="selectSuggested"
        title="替换当前勾选，选择本次目录范围内全部建议项，不会直接执行清理"
      >
        一键勾选建议项
      </button>
    </section>
    <div class="tabs">
      <button
        v-for="tab in categories"
        :key="tab"
        :class="{ on: filter === tab }"
        :disabled="working"
        @click="changeFilter(tab)"
      >
        {{ tab }}
      </button>
    </div>
    <template v-if="filter === '保护名单'">
      <p class="muted">已保护的目录及其子项不参与清理和移动。移出名单不会解除系统内置保护。</p>
      <article class="card resourceRow" v-for="path in protectedRoots" :key="path">
        <ShieldCheck class="blue" :size="20" /><b class="ellipsis">~/{{ path }}</b>
        <button class="link push" @click="$emit('protect', path)">移出名单</button>
      </article>
      <div class="card empty" v-if="!protectedRoots.length">可在目录详情或维护项目里添加保护。</div>
    </template>
    <template v-else>
      <section v-if="matching.length" class="card maintPanel">
        <header class="maintBar">
          <label>
            <CheckGroup
              :state="state(tree.ids)"
              :disabled="working || !tree.ids.length"
              label="全选当前筛选的可选文件"
              @toggle="toggleBranch(tree.ids)"
            />
            {{ suggested ? '全选建议项' : '全选可清理项' }}
          </label>
          <small :class="{ limit: limited }">{{
            suggested
              ? '仅显示建议文件 · 超过 100 项分批确认'
              : limited
                ? '已达 100 项上限，请分批处理'
                : '含折叠项 · Shift 连选 · 每批最多 100 项'
          }}</small>
          <div class="tools push">
            <button
              class="link"
              :disabled="allOpen"
              @click="expanded = new Set(tree.branches)"
              title="展开应用与维护目录，只读子目录按需展开"
            >
              <ChevronsUpDown :size="15" />全部展开
            </button>
            <button class="link" :disabled="!hasOpen" @click="expanded.clear()">
              <ChevronsDownUp :size="15" />全部收起
            </button>
          </div>
        </header>
        <div class="maintRow headings">
          <span /><span>应用 / 目录 / 文件</span><span>状态</span>
          <span class="amount">占用空间</span><span class="amount">可清理空间</span>
          <span class="amount">操作 / 修改</span>
        </div>
        <template
          v-for="line in lines"
          :key="
            line.kind === 'branch'
              ? line.branch.key
              : line.kind === 'file'
                ? line.file.id
                : 'rest:' + line.item.path
          "
        >
          <template v-if="line.kind === 'branch'">
            <div
              class="maintRow"
              :class="{ appLine: !line.depth, checked: state(line.branch.ids) !== 'none' }"
              :style="{ '--level': Math.min(line.depth, 6) }"
            >
              <CheckGroup
                :state="state(line.branch.ids)"
                :disabled="working || !line.branch.ids.length"
                :label="
                  line.depth
                    ? '选择目录及所有可清理文件 ~/' +
                      line.branch.path +
                      '（' +
                      line.branch.app +
                      '）'
                    : '选择应用 ' + line.branch.name + ' 全部可清理文件'
                "
                @toggle="toggleBranch(line.branch.ids)"
              />
              <button
                class="maintName"
                :title="line.depth ? '~/' + line.branch.path : line.branch.name"
                :aria-expanded="expanded.has(line.branch.key)"
                @click="toggleFolder(line.branch.key)"
              >
                <ChevronRight
                  class="branch"
                  :class="{ rotated: expanded.has(line.branch.key) }"
                  :size="15"
                />
                <component
                  v-if="line.depth"
                  :is="expanded.has(line.branch.key) ? FolderOpen : Folder"
                  class="folder"
                  :size="17"
                />
                <span v-else class="appMark"><AppWindow :size="16" /></span>
                <span class="ellipsis">
                  <b>{{ line.branch.name }}</b>
                  <small class="ellipsis">
                    {{
                      line.branch.item?.title ??
                      (line.depth ? '维护目录' : line.branch.children.size + ' 个根目录')
                    }}
                    · {{ line.branch.files.toLocaleString() }} 个文件
                  </small>
                </span>
              </button>
              <span v-if="line.branch.ids.length" class="tag keep">
                {{
                  count(line.branch.ids)
                    ? count(line.branch.ids) + ' / ' + line.branch.ids.length + ' 已选'
                    : line.branch.ids.length + ' 个可选'
                }}
              </span>
              <span v-else class="tag unknown" :title="line.branch.item?.blocked ?? '无可清理文件'">
                <LockKeyhole :size="12" /><span class="ellipsis">{{
                  line.branch.item?.blocked ?? '无可清理项'
                }}</span>
              </span>
              <b class="amount">{{ format(line.branch.size) }}</b>
              <b class="amount" :class="line.branch.cleanable ? 'mint' : 'zero'">{{
                format(line.branch.cleanable)
              }}</b>
              <div v-if="line.branch.item" class="tools amount">
                <button
                  class="bare"
                  :title="'定位 ~/' + line.branch.path"
                  @click="$emit('reveal', line.branch.path)"
                >
                  <FolderOpen :size="16" />
                </button>
                <button
                  class="bare"
                  :class="{ protected: protection(line.branch.path) }"
                  :title="
                    protection(line.branch.path)
                      ? '移出保护名单：~/' + protection(line.branch.path)
                      : '保护此目录：~/' + line.branch.path
                  "
                  @click="$emit('protect', protection(line.branch.path) ?? line.branch.path)"
                >
                  <ShieldCheck :size="17" />
                </button>
              </div>
              <button v-else class="link amount" @click="toggleFolder(line.branch.key)">
                {{ expanded.has(line.branch.key) ? '收起' : '展开' }}
              </button>
            </div>
            <p class="ruleNote" v-if="line.branch.item && expanded.has(line.branch.key)">
              <Info :size="14" />
              <span
                >{{ line.branch.item.note
                }}<template v-if="line.branch.item.blocked">
                  · {{ line.branch.item.blocked }}</template
                ></span
              >
            </p>
          </template>
          <div
            v-else-if="line.kind === 'file'"
            class="maintRow fileLine"
            :class="{ checked: marked.has(line.file.id) }"
            :style="{ '--level': Math.min(line.depth, 6) }"
          >
            <input
              type="checkbox"
              class="multiCheck"
              :checked="marked.has(line.file.id)"
              :disabled="
                working ||
                !!line.item.blocked ||
                (chosen.length >= limit && !marked.has(line.file.id))
              "
              :aria-label="'选择 ' + line.item.path + '/' + line.file.name"
              @click="pick($event, line.file.id, shown)"
            />
            <button
              class="maintName leaf"
              :title="'~/' + line.item.path + '/' + line.file.name"
              :disabled="
                working ||
                !!line.item.blocked ||
                (chosen.length >= limit && !marked.has(line.file.id))
              "
              @click="pick($event, line.file.id, shown)"
            >
              <FileText :size="15" /><span class="ellipsis">{{ line.file.name }}</span>
            </button>
            <small
              :class="{ mint: !line.item.blocked && line.file.suggestion }"
              :title="line.item.blocked ?? line.file.suggestion ?? '符合清理规则，需手动判断'"
              >{{
                line.item.blocked ? '已锁定' : line.file.suggestion ? '建议清理' : '手动复核'
              }}</small
            >
            <span class="amount">{{ format(line.file.size) }}</span>
            <span class="amount" :class="line.item.blocked ? 'zero' : 'mint'">{{
              format(line.item.blocked ? 0 : line.file.size)
            }}</span>
            <small class="amount" title="最近修改日期">{{ fileDate(line.file.modified) }}</small>
          </div>
          <MaintenancePreview
            v-else
            :at="at"
            :path="line.item.path"
            :files="line.files"
            :size="line.size"
            :depth="line.depth"
            :summary-only="line.item.kind === '备份'"
          />
        </template>
      </section>
      <div class="card empty" v-if="!matching.length">当前没有匹配的维护项目。</div>
      <div v-if="selected.length" class="card actionBar">
        <b
          >已选 {{ selected.length }} 项 ·
          {{ format(selected.reduce((sum, f) => sum + f.size, 0)) }}</b
        >
        <small v-if="hidden">含 {{ hidden }} 项折叠或已筛除文件</small>
        <button class="link" @click="clear">取消选择</button>
        <button v-if="!suggested" class="btn push" :disabled="working" @click="action('move')">
          <FolderInput :size="15" />移动
        </button>
        <button v-if="!suggested" class="btn danger" :disabled="working" @click="action('delete')">
          <Trash2 :size="15" />删除
        </button>
        <button
          class="btn primary"
          :class="{ push: suggested }"
          :disabled="working"
          @click="action('clean')"
        >
          <Archive :size="15" />清理到隔离区
        </button>
      </div>
    </template>
  </section>
</template>

<style scoped>
.suggestionBar {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 15px 20px;
  margin-top: 14px;
  border: 1px solid #d4e9df;
  border-radius: 14px;
  color: #18735e;
  background: linear-gradient(108deg, #effaf5, #fcfffd);
}
.suggestionBar b {
  font-weight: 620;
}
.suggestionBar small {
  color: #537a70;
  margin-top: 3px;
}
.suggestionBar .btn {
  flex: none;
  background: #15775e;
  border-color: #15775e;
  box-shadow: 0 2px 5px #156e5520;
  transition: box-shadow 0.15s;
}
.suggestionBar .btn.primary:not(:disabled):hover {
  background: #11674f;
}

.summaryBanner {
  display: grid;
  grid-template-columns: auto 1fr auto;
  gap: 12px 20px;
  padding: 19px 22px;
}
.summaryBanner p {
  grid-column: 1 / -1;
}
.totals {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
}
.totals > div + div {
  padding-left: clamp(12px, 2vw, 32px);
  border-left: 1px solid #dce4f4;
}
.totals strong {
  display: block;
  margin-top: 1px;
  font-size: clamp(17px, 1.65vw, 23px);
  letter-spacing: -0.4px;
  white-space: nowrap;
}
.mint,
.protected {
  color: #10846e;
}
.maintPanel {
  overflow: hidden;
}
.maintBar,
.maintBar label {
  display: flex;
  align-items: center;
  gap: 10px;
}
.maintBar {
  padding: 16px 20px;
  justify-content: flex-start;
  flex-wrap: wrap;
  font-size: 13px;
}
.maintBar label {
  cursor: pointer;
}
.limit {
  color: #a56718;
}
.appLine {
  background: #f8faff;
}
.appMark {
  display: inline-grid;
  flex: none;
  place-items: center;
  width: 26px;
  height: 26px;
  border-radius: 8px;
  color: var(--blue);
  background: #e4edff;
}
.appLine .maintName b {
  font-size: 14px;
  font-weight: 630;
}
.tag {
  max-width: 100%;
}
.checked {
  background: #eff5ff;
}
.ruleNote {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 9px 18px 9px 48px;
  border-top: 1px solid #eff2f8;
  background: #f9fbff;
  color: #667693;
  line-height: 1.6;
  font-size: 12px;
}
.actionBar {
  flex-wrap: wrap;
}
</style>

<style>
/* 主目录、候选文件和分页只读明细共用列宽，展开时保持容量列对齐。 */
.maintenance .maintRow {
  display: grid;
  grid-template-columns: 16px minmax(0, 1fr) minmax(106px, 14%) 104px 112px 89px;
  align-items: center;
  padding: 8px 20px;
  gap: 12px;
  border-top: 1px solid #edf0f6;
  color: #354764;
  min-height: 45px;
  font-size: 13px;
}
.maintenance .headings {
  min-height: 38px;
  font-size: 12px;
  background: #f5f8fc;
  color: var(--muted);
}
.maintenance .maintName {
  display: flex;
  justify-content: flex-start;
  align-items: center;
  gap: 7px;
  text-align: left;
  padding-left: calc(var(--level, 0) * 16px);
  min-width: 0;
  user-select: none;
}
.maintenance .leaf {
  padding-left: calc(var(--level, 0) * 16px + 22px);
}
.maintenance .leaf svg,
.maintenance .lock,
.maintenance .zero {
  color: #91a0b4;
}
.maintenance .amount {
  justify-self: end;
  text-align: right;
  white-space: nowrap;
}
.maintenance .retained {
  color: #697992;
  font-size: 12px;
}
.maintenance .maintRow:not(.headings):hover {
  background: #f2f6ff;
}
@media (max-width: 1120px) {
  .maintenance .maintRow {
    grid-template-columns: 16px minmax(0, 1fr) 100px 80px 86px 76px;
    padding-inline: 14px;
    gap: 8px;
    font-size: 12px;
  }
  .maintenance .maintName {
    padding-left: calc(var(--level, 0) * 11px);
  }
  .maintenance .leaf {
    padding-left: calc(var(--level, 0) * 11px + 21px);
  }
}
</style>
