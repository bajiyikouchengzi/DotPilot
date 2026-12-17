export interface Part {
  name: string
  label: string
  app?: string | null
  size: number
}

export interface Row {
  path: string
  owner: string
  category: string
  policy: string
  note: string
  size: number
  files: number
  skipped: number
  errors: number
  parts: Part[]
  children?: number
}

export interface Snapshot {
  at: number
  volume?: { capacity: number; available: number } | null
  elapsed: number
  extended: boolean
  platform: string
  total: number
  files: number
  skipped: number
  errors: number
  rows: Row[]
  insights?: Insight[]
}

export interface Progress {
  path: string
  done: number
  count: number
  files: number
  size: number
}

export const groups = [
  { name: 'AI 工具', color: '#3768f6' },
  { name: '开发环境', color: '#32b9a0' },
  { name: '共享数据', color: '#9980ed' },
  { name: '其他应用', color: '#f2ae50' },
  { name: '系统与凭据', color: '#90a2bd' },
]

export function format(n: number) {
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB']
  const index = Math.min(units.length - 1, Math.floor(Math.log2(Math.max(n, 1)) / 10))
  return (n / 1024 ** index).toFixed(index === 0 ? 0 : index < 3 ? 1 : 2) + ' ' + units[index]
}

export function signed(n: number) {
  return (n < 0 ? '−' : n > 0 ? '+' : '') + format(Math.abs(n))
}

export function date(at: number) {
  return new Date(at).toLocaleString('zh-CN', {
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: false,
  })
}

export function size(row: Row) {
  return row.errors && !row.files ? '未统计' : format(row.size)
}

export function basename(path: string) {
  return path.split('/').pop() || path
}

export function platformName(platform?: string) {
  return platform === 'macos' ? 'macOS' : platform === 'windows' ? 'Windows' : 'Linux'
}

export function folderName(platform?: string) {
  return platform === 'macos' ? 'Finder' : platform === 'windows' ? '文件资源管理器' : '文件管理器'
}

// 应用视图把共享目录内已知的子项单列，根目录视图仍按真实路径计量。
export function applications(rows: Row[]) {
  const apps = new Map<
    string,
    { owner: string; total: number; entries: { row: Row; name: string; size: number }[] }
  >()
  function add(owner: string, row: Row, name: string, bytes: number) {
    if (owner === 'Gemini / Antigravity' || owner === 'Antigravity') owner = 'Gemini / Antigravity'
    if (owner === 'Claude Code' || owner === 'Claude') owner = 'Claude / Claude Code'
    let app = apps.get(owner)
    if (!app) {
      app = { owner, total: 0, entries: [] }
      apps.set(owner, app)
    }
    app.total += bytes
    app.entries.push({ row, name, size: bytes })
  }
  for (const row of rows) {
    if (row.category === 'AI 工具') {
      add(row.owner, row, row.path, row.size)
    } else {
      for (const part of row.parts) {
        if (part.app) add(part.app, row, row.path + '/' + part.name, part.size)
      }
    }
  }
  return [...apps.values()].sort((a, b) => b.total - a.total)
}

export function sameScope(a: Snapshot, b: Snapshot) {
  return a.extended === b.extended && a.platform === b.platform
}

export function changes(latest: Snapshot, previous: Snapshot) {
  const old = new Map(previous.rows.map((row) => [row.path, row]))
  const result = latest.rows.map((row) => {
    const before = old.get(row.path)
    old.delete(row.path)
    const delta = before && !before.errors && !row.errors ? row.size - before.size : null
    const label = !before ? '新发现' : delta === null ? '不可比较' : signed(delta)
    return { path: row.path, label, delta }
  })
  for (const row of old.values()) {
    result.push({ path: row.path, label: '本次未发现', delta: null })
  }
  return result
    .filter((row) => row.delta !== 0)
    .sort((a, b) => Math.abs(b.delta ?? 0) - Math.abs(a.delta ?? 0))
}

export interface Candidate {
  suggestion?: string | null
  id: string
  name: string
  size: number
  modified: number
}

export interface Insight {
  root: string
  path: string
  app: string
  kind: string
  title: string
  size: number
  files: number
  modified: number | null
  note: string
  blocked: string | null
  candidates: Candidate[]
}

export interface RecordItem {
  id: string
  source: string
  location: string
  size: number
  time: number
  action: 'clean' | 'move' | 'delete'
  status: string
}

export interface FileRequest {
  action: RecordItem['action'] | 'restore' | 'purge'
  ids: string[]
  confirmation?: string
  suggested?: boolean
}

export interface ProcessItem {
  pid: number
  started: number
  name: string
  app: string
  memory: number
  service: boolean
  detached: boolean
}

export function fileDate(seconds: number | null) {
  return seconds ? new Date(seconds * 1000).toLocaleDateString('zh-CN') : '未知'
}

export function protectedBy(path: string, roots: string[]) {
  return roots.find((root) => path === root || path.startsWith(root + '/'))
}

export function available(items: Insight[], protectedRoots: string[]) {
  return items
    .filter((item) => !item.blocked && !protectedBy(item.path || item.root, protectedRoots))
    .flatMap((item) => item.candidates)
}

// 只比较范围相同、两次均完整的目录，不将初次识别的目录当成增长。
export function growthAlerts(current: Snapshot, history: Snapshot[]) {
  const old = history.find((s) => s.at < current.at && sameScope(s, current))
  if (!old) return []
  return changes(current, old).filter((row) => row.delta !== null && row.delta >= 512 * 1024 ** 2)
}
