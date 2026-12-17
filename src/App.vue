<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import {
  LayoutDashboard,
  Folders,
  Bot,
  History as HistoryIcon,
  Settings2,
  ShieldCheck,
  RefreshCw,
  Download,
  ScanLine,
  X,
  ChevronRight,
  FolderOpen,
  Clock3,
  CircleCheck,
  Laptop,
  TriangleAlert,
  Folder,
  Search,
  CircleStop,
  HardDrive,
  ArchiveRestore,
  Activity as Pulse,
  ListChecks,
} from 'lucide-vue-next'
import Overview from './Overview.vue'
import DirectoryList from './DirectoryList.vue'
import History from './History.vue'
import Activity from './Activity.vue'
import Maintenance from './Maintenance.vue'
import Resources from './Resources.vue'
import Recovery from './Recovery.vue'
import {
  type Snapshot,
  type Row,
  type Progress,
  type FileRequest,
  growthAlerts,
  protectedBy,
  available,
  basename,
  date,
  size,
  format,
  applications,
  platformName,
  folderName,
} from './model'

const pages = [
  { label: '空间概览', icon: LayoutDashboard },
  { label: '目录分析', icon: Folders },
  { label: 'AI 应用', icon: Bot },
  { label: '扫描历史', icon: HistoryIcon },
  { label: '维护中心', icon: ListChecks },
  { label: '运行监测', icon: Pulse },
  { label: '恢复中心', icon: ArchiveRestore },
]
const page = ref(0)
const category = ref('')
const working = ref(false)
const protectedRoots = ref<string[]>([])
const focusPaths = ref<string[]>([])
const reviewCount = computed(
  () => available(current.value?.insights ?? [], protectedRoots.value).length,
)
const alerts = computed(() => (current.value ? growthAlerts(current.value, history.value) : []))
const refreshKey = ref(0)
const outcome = ref<{ success: number; failures: string[] }>()
const stale = ref(false)
const current = ref<Snapshot>()
const selected = ref<Row>()
const busy = ref(false)
const stopping = ref(false)
const exporting = ref(false)
const progress = ref<Progress>()
const modal = ref<'info' | 'settings' | 'row'>()
const notice = ref('')
const failure = ref('')
const appSearch = ref('')
const scroll = ref<HTMLElement>()
const dialog = ref<HTMLDialogElement>()
const storageKey = 'dotpilot.v1.snapshots'
const history = ref<Snapshot[]>([])
const remember = ref(true)
const extended = ref(true)
const platform = computed(
  () =>
    current.value?.platform ??
    (/Windows/.test(navigator.userAgent)
      ? 'windows'
      : /Macintosh/.test(navigator.userAgent)
        ? 'macos'
        : 'linux'),
)
const desktop = isTauri()
let unlisten: UnlistenFn | undefined
let timer: number | undefined

function toast(text: string) {
  notice.value = text
  window.clearTimeout(timer)
  timer = window.setTimeout(() => {
    notice.value = ''
  }, 3800)
}

function go(index: number, filter = '') {
  if (working.value) return
  focusPaths.value = []
  page.value = index
  category.value = filter
  appSearch.value = ''
  scroll.value?.scrollTo(0, 0)
}
function show(type: typeof modal.value, row?: Row) {
  selected.value = row
  modal.value = type
  dialog.value?.showModal()
  dialog.value?.scrollTo(0, 0)
}
function close() {
  dialog.value?.close()
}
function readStorage() {
  try {
    const saved = JSON.parse(localStorage.getItem('dotpilot.protected') ?? '[]')
    if (Array.isArray(saved)) protectedRoots.value = saved.filter((v) => typeof v === 'string')
    extended.value = localStorage.getItem('extended') !== 'false'
    remember.value = localStorage.getItem('remember') !== 'false'
    const list = JSON.parse(localStorage.getItem(storageKey) ?? '[]')
    if (Array.isArray(list))
      history.value = list
        .filter((s) => s && Array.isArray(s.rows) && typeof s.at === 'number')
        .slice(0, 30)
  } catch {
    toast('读取本地快照失败，本次扫描仍可正常使用。')
  }
}
watch([extended, remember], () => {
  try {
    localStorage.setItem('extended', String(extended.value))
    localStorage.setItem('remember', String(remember.value))
  } catch {
    toast('偏好未保存，请检查应用数据权限。')
  }
})
async function start() {
  if (busy.value || exporting.value || working.value) return
  busy.value = true
  stopping.value = false
  failure.value = ''
  progress.value = undefined
  close()
  try {
    // 只有桌面端能够启动扫描，浏览器开发页不访问本机文件。
    if (!desktop) throw new Error('请在 DotPilot 桌面应用内启动扫描。')
    const result = await invoke<Snapshot>('start_scan', { extended: extended.value })
    current.value = result
    stale.value = false
    outcome.value = undefined
    if (remember.value) {
      // 快照只保存在应用本地，省略全部子项明细。
      const summary = {
        ...result,
        insights: undefined,
        rows: result.rows.map((r) => ({ ...r, parts: [] })),
      }
      history.value = [summary, ...history.value].slice(0, 30)
      try {
        localStorage.setItem(storageKey, JSON.stringify(history.value))
      } catch {
        toast('快照仅保留在当前窗口，本地存储空间不足。')
      }
    }
    category.value = ''
    scroll.value?.scrollTo(0, 0)
  } catch (error) {
    if (stopping.value) toast('扫描已停止，未生成新快照。')
    else failure.value = String(error)
  } finally {
    busy.value = false
    stopping.value = false
  }
}
async function stop() {
  stopping.value = true
  try {
    await invoke('cancel_scan')
  } catch (error) {
    stopping.value = false
    toast(String(error))
  }
}
async function exportReport() {
  exporting.value = true
  try {
    if (await invoke('export_report')) toast('本地 HTML 报告已导出。')
  } catch (error) {
    toast(String(error))
  } finally {
    exporting.value = false
  }
}
function focusMaintenance(paths: string[]) {
  go(4)
  focusPaths.value = paths
}

async function toggleProtection(target: string | string[]) {
  if (working.value) return
  const paths = typeof target === 'string' ? [target] : target
  const remove = typeof target === 'string' && protectedRoots.value.includes(target)
  const next = remove
    ? protectedRoots.value.filter((p) => p !== target)
    : [
        ...new Set([
          ...protectedRoots.value,
          ...paths.filter((path) => !protectedBy(path, protectedRoots.value)),
        ]),
      ]
  try {
    localStorage.setItem('dotpilot.protected', JSON.stringify(next))
    protectedRoots.value = next
    await invoke('protect', { paths: next })
    close()
    toast(remove ? '已移出保护名单，内置保护不变。' : '已保护所选目录及其子项。')
  } catch (e) {
    close()
    toast(String(e))
  }
}

async function operate(request: FileRequest) {
  if (working.value || busy.value || exporting.value) return
  working.value = true
  outcome.value = undefined
  try {
    await invoke('protect', { paths: protectedRoots.value })
    const result = await invoke<{ success: number; failures: string[] } | null>('file_action', {
      ...request,
      confirmation: request.confirmation ?? '',
      suggested: request.suggested ?? false,
    })
    if (!result) return
    outcome.value = result
    refreshKey.value++
    if (result.success || result.failures.length) stale.value = true
  } catch (e) {
    outcome.value = { success: 0, failures: [String(e)] }
  } finally {
    working.value = false
  }
}
async function revealPath(path: string) {
  try {
    await invoke('reveal', { path })
  } catch (error) {
    close()
    toast(String(error))
  }
}
onMounted(async () => {
  readStorage()
  if (desktop) {
    try {
      await invoke('protect', { paths: protectedRoots.value })
      unlisten = await listen<Progress>('scan-progress', (e) => {
        progress.value = e.payload
      })
    } catch {
      toast('暂时无法显示实时进度，扫描结束后仍会显示结果。')
    }
    await start()
  }
})
onUnmounted(() => {
  unlisten?.()
  window.clearTimeout(timer)
})
const apps = computed(() =>
  applications(current.value?.rows ?? []).filter((a) =>
    a.owner.toLowerCase().includes(appSearch.value.trim().toLowerCase()),
  ),
)
const hiddenCount = computed(
  () => current.value?.rows.filter((r) => r.path.startsWith('.')).length ?? 0,
)
const remaining = computed(() =>
  selected.value ? selected.value.size - selected.value.parts.reduce((v, p) => v + p.size, 0) : 0,
)
</script>

<template>
  <aside>
    <div class="brand"><img src="./logo.svg" alt="" />DotPilot</div>
    <nav>
      <button v-for="(p, i) in pages" :key="p.label" :class="{ active: page === i }" @click="go(i)">
        <component :is="p.icon" :size="19" /> {{ p.label }}
        <span v-if="i === 4 && reviewCount && !stale" class="count push">{{ reviewCount }}</span>
      </button>
    </nav>
    <div class="sideBottom">
      <section
        v-if="current?.volume?.capacity"
        class="disk"
        title="主目录所在磁盘的可用空间，与扫描占用分别统计"
      >
        <div><HardDrive :size="15" />本机磁盘</div>
        <div class="meter">
          <i
            :style="{
              width:
                Math.max(0, 100 - (current.volume.available / current.volume.capacity) * 100) + '%',
            }"
          />
        </div>
        <small>{{ format(current.volume.available) }} 可用</small>
      </section>
      <button class="privacy" @click="show('info')">
        <ShieldCheck :size="19" />
        <span>扫描只读<small>文件操作需确认</small></span>
        <ChevronRight :size="14" />
      </button>
      <button class="settings" @click="show('settings')"><Settings2 :size="18" />扫描设置</button>
      <div class="device">
        <Laptop :size="16" />{{ platformName(platform) }} <span>v2.4.0</span>
      </div>
    </div>
  </aside>
  <main ref="scroll">
    <div class="canvas">
      <div class="pageHead">
        <div>
          <h1>{{ pages[page].label }}</h1>
          <div class="subline" v-if="current && !busy">
            <Clock3 :size="14" />上次扫描 {{ date(current.at) }} <em>·</em>
            {{ (current.elapsed / 1000).toFixed(1) }} 秒
          </div>
          <div class="subline" v-else>
            用户主目录 {{ extended && platform !== 'linux' ? '与关联应用数据' : '' }}
          </div>
        </div>
        <div class="tools">
          <button
            class="btn"
            v-if="current && !busy && page < 5 && !stale"
            @click="exportReport"
            :disabled="exporting || working"
            title="导出本次完整扫描的 HTML 报告"
          >
            <Download :size="16" />导出报告
          </button>
          <button v-if="busy" class="btn" @click="stop" :disabled="stopping">
            <CircleStop :size="17" />{{ stopping ? '正在停止' : '停止扫描' }}
          </button>
          <button v-else class="btn primary" @click="start" :disabled="exporting || working">
            <component :is="current ? RefreshCw : ScanLine" :size="16" />{{
              current ? '重新扫描' : '开始扫描'
            }}
          </button>
        </div>
      </div>
      <p class="warning" v-if="failure" role="alert"><TriangleAlert :size="16" />{{ failure }}</p>
      <div v-if="outcome" class="card outcome" role="status">
        <header>
          <b>成功 {{ outcome.success }} 项 · 跳过或失败 {{ outcome.failures.length }} 项</b>
          <button v-if="page !== 6" class="link push" @click="go(6)">前往恢复中心</button>
          <button class="bare" aria-label="关闭结果" @click="outcome = undefined">
            <X :size="16" />
          </button>
        </header>
        <small v-for="(message, index) in outcome.failures" :key="index">{{ message }}</small>
      </div>
      <div class="warning" v-if="stale && !busy && page < 5">
        文件操作后原快照已过期，请重新扫描再查看占用或继续维护。
        <button class="link" @click="start">重新扫描</button>
      </div>
      <Activity v-if="page === 5" />
      <Recovery
        v-else-if="page === 6"
        :key="refreshKey"
        :working="working || busy"
        :protected-roots="protectedRoots"
        @request="operate"
      />
      <section
        v-else-if="busy || (!current && page !== 3)"
        class="card scanning"
        aria-live="polite"
      >
        <div class="orbit" :class="{ moving: busy }">
          <img src="./logo.svg" alt="" /><i /><i /><i />
        </div>
        <h2>{{ busy ? '正在分析本机存储' : '本机存储分析' }}</h2>
        <template v-if="busy">
          <p class="muted ellipsis">
            {{ progress ? '~/' + progress.path : '正在识别应用与隐藏目录…' }}
          </p>
          <div class="meter">
            <i
              :style="{
                width: Math.max(2, ((progress?.done || 0) / (progress?.count || 1)) * 100) + '%',
              }"
            />
          </div>
          <p class="muted">
            {{ progress?.done || 0 }} / {{ progress?.count || '—' }} 个目录　 ·　
            {{ format(progress?.size || 0) }}　 ·　
            {{ (progress?.files || 0).toLocaleString() }} 个文件
          </p>
        </template>
        <p v-else class="muted">
          {{
            desktop
              ? '点击「开始扫描」查看当前目录占用。'
              : '请使用 npm run tauri dev 启动桌面应用，浏览器预览不具备文件系统权限。'
          }}
        </p>
      </section>
      <History v-else-if="page === 3" :scans="history" />
      <template v-else-if="current">
        <div v-if="page === 0 && alerts.length && !stale" class="card alertLine">
          <TriangleAlert :size="16" />
          {{ alerts.length }} 个目录增长超过 512 MiB，最大增量为 {{ alerts[0].path }} +{{
            format(alerts[0].delta ?? 0)
          }}
          <button class="link push" @click="go(3)">查看变化</button>
        </div>
        <Maintenance
          v-if="page === 4 && !stale"
          :items="current.insights ?? []"
          :scope="focusPaths"
          :at="current.at"
          @unfilter="focusPaths = []"
          :protected-roots="protectedRoots"
          :working="working || exporting"
          @request="operate"
          @protect="toggleProtection"
          @recovery="go(6)"
          @reveal="revealPath"
        />
        <Overview
          v-if="page === 0"
          :scan="current"
          @select="show('row', $event)"
          @all="go(1)"
          @category="go(1, $event)"
          @info="show('info')"
        />
        <div v-if="page === 0 || page === 1" class="stats">
          <span><Folders :size="15" />{{ hiddenCount }} 个隐藏目录</span>
          <span v-if="current.extended && platform !== 'linux'"
            >{{ current.rows.length - hiddenCount }} 个关联目录</span
          >
          <span>{{ current.files.toLocaleString() }} 个文件</span>
          <button @click="show('info')" :class="{ caution: current.errors }">
            <TriangleAlert v-if="current.errors" :size="14" /><CircleCheck v-else :size="14" />
            {{ current.errors ? current.errors + ' 处访问异常' : '统计完成' }} ·
            {{ current.skipped.toLocaleString() }} 项跳过
          </button>
        </div>
        <DirectoryList
          v-if="page < 2"
          :key="page"
          :rows="current.rows"
          :at="current.at"
          :stale="stale"
          :protected-roots="protectedRoots"
          @protect="toggleProtection"
          @maintain="focusMaintenance"
          @reveal="revealPath"
          :category="category"
          :compact="page === 0"
          @category="category = $event"
          @all="go(1, category)"
          @select="show('row', $event)"
        />
        <Resources v-if="page === 2" :items="current.insights ?? []" @reveal="revealPath">
          <section>
            <div class="appsHead">
              <p class="muted">按应用汇总 {{ apps.length }} 组数据，包含已识别的共享目录子项。</p>
              <label class="search"
                ><Search :size="15" /><input
                  v-model="appSearch"
                  type="search"
                  aria-label="搜索应用"
                  placeholder="搜索应用"
              /></label>
            </div>
            <div class="appGrid">
              <article class="card appCard" v-for="app in apps" :key="app.owner">
                <header>
                  <span class="appIcon"><Bot :size="20" /></span>
                  <h2>{{ app.owner }}</h2>
                  <b>{{ format(app.total) }}</b>
                </header>
                <button
                  v-for="entry in app.entries"
                  :key="entry.name"
                  @click="show('row', entry.row)"
                  :title="'~/' + entry.name"
                >
                  <span class="ellipsis">~/{{ entry.name }}</span
                  ><b>{{ format(entry.size) }}</b
                  ><ChevronRight :size="14" />
                </button>
              </article>
            </div>
            <p v-if="!apps.length" class="empty card">未找到匹配的应用。</p>
          </section>
        </Resources>
      </template>
    </div>
  </main>
  <dialog ref="dialog" @close="modal = undefined" @click.self="close" aria-labelledby="dialogTitle">
    <div class="dialogBody">
      <button class="close bare" @click="close" aria-label="关闭"><X :size="20" /></button>
      <template v-if="modal === 'row' && selected">
        <Folder class="folder" :size="34" />
        <h2 id="dialogTitle">{{ basename(selected.path) }}</h2>
        <p class="path">~/{{ selected.path }}</p>
        <div class="metrics">
          <div>
            <small>空间占用</small><strong>{{ size(selected) }}</strong>
          </div>
          <div>
            <small>文件数</small
            ><strong>{{
              selected.errors && !selected.files ? '—' : selected.files.toLocaleString()
            }}</strong>
          </div>
          <div>
            <small>管理建议</small><strong>{{ selected.policy }}</strong>
          </div>
        </div>
        <h3>{{ selected.owner }} · {{ selected.category }}</h3>
        <p>{{ selected.note }}</p>
        <p v-if="selected.errors" class="warning">
          {{ selected.errors }} 处访问异常，仅统计可读部分。
        </p>
        <template v-if="selected.parts.length">
          <h3>占用构成</h3>
          <div class="part" v-for="part in selected.parts" :key="part.name">
            <span
              >{{ part.name }} <small>{{ part.label }}</small></span
            >
            <div class="meter">
              <i :style="{ width: (part.size / (selected.size || 1)) * 100 + '%' }" />
            </div>
            <b>{{ format(part.size) }}</b>
          </div>
          <div class="part" v-if="remaining > 0">
            <span>其余项目与目录块</span><b>{{ format(remaining) }}</b>
          </div>
        </template>
        <p class="muted">归属根据默认路径推测 · 已跳过 {{ selected.skipped }} 项</p>
        <button class="btn" style="margin-right: 8px" @click="toggleProtection(selected.path)">
          <ShieldCheck :size="16" />{{
            protectedRoots.includes(selected.path) ? '移出保护名单' : '加入保护名单'
          }}
        </button>
        <button class="btn primary" @click="revealPath(selected.path)">
          <FolderOpen :size="16" />在 {{ folderName(platform) }} 中显示
        </button>
      </template>
      <template v-if="modal === 'settings'">
        <Settings2 class="blue" :size="27" />
        <h2 id="dialogTitle">扫描设置</h2>
        <p>偏好在当前设备保存，下次扫描时生效。</p>
        <label class="setting" v-if="platform !== 'linux'">
          <span
            >包括关联应用数据<small
              >仅查找 {{ platform === 'macos' ? 'Library' : 'AppData' }} 下已知的 AI 工具路径</small
            ></span
          >
          <input type="checkbox" v-model="extended" />
        </label>
        <label class="setting">
          <span
            >保留本地快照<small
              >最近 30 次扫描的目录级汇总，不含子项明细。关闭后不再新增，已有记录保留。</small
            ></span
          >
          <input type="checkbox" v-model="remember" />
        </label>
        <button class="btn primary" @click="close">完成</button>
      </template>
      <template v-if="modal === 'info'">
        <ShieldCheck class="blue" :size="30" />
        <h2 id="dialogTitle">扫描与操作边界</h2>
        <h3>统计范围</h3>
        <p>
          主目录下的点目录，不包括独立隐藏文件。{{
            platform === 'linux'
              ? '默认 XDG 数据已包含于 .local、.config 与 .cache。'
              : '可额外统计平台应用数据中命中规则的路径。'
          }}按目录名称推测用途，不代表安装或使用状态。
        </p>
        <h3>容量口径</h3>
        <p>
          {{
            platform === 'windows'
              ? '按文件逻辑大小估算，硬链接可能重复计入。'
              : '按已分配磁盘块估算，硬链接只计一次，共享块可能重复计入。'
          }}占用并非可释放容量，也不代表运行内存。
        </p>
        <p v-if="current">
          跳过 {{ current.skipped.toLocaleString() }} 项（含链接、跨卷或受限路径等）。{{
            current.errors
              ? '有 ' + current.errors + ' 处访问失败或文件变化，结果可能偏低。'
              : '未遇到读取错误。'
          }}
        </p>
        <h3>数据边界</h3>
        <p>
          扫描仅查询文件元数据与进程名、内存等信息，不读取会话正文或上传数据。快照不含候选文件名。报告含目录名，请谨慎分享。
        </p>
        <h3>文件操作</h3>
        <p>
          只处理手动勾选、符合规则且通过确认的文件。删除和清理先移到
          ~/.dotpilot/recovery；移动保留恢复记录。仅隔离副本可永久删除。运行状态按进程名匹配，不保证识别所有文件占用。
        </p>
        <button class="btn" @click="close"><HardDrive :size="16" />知道了</button>
      </template>
    </div>
  </dialog>
  <div v-if="notice" role="status" class="toast">{{ notice }}</div>
</template>
