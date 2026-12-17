import type { Candidate, Insight } from './model'

export interface MaintenanceBranch {
  key: string
  name: string
  app: string
  path: string
  size: number
  cleanable: number
  files: number
  ids: string[]
  children: Map<string, MaintenanceBranch>
  item?: Insight
}

export type MaintenanceLine =
  | { kind: 'branch'; branch: MaintenanceBranch; depth: number }
  | { kind: 'file'; file: Candidate; item: Insight; depth: number }
  | { kind: 'remaining'; item: Insight; depth: number; size: number; files: number }

function branch(app: string, path: string, name: string): MaintenanceBranch {
  return {
    key: JSON.stringify([app, path]),
    name,
    app,
    path,
    size: 0,
    cleanable: 0,
    files: 0,
    ids: [],
    children: new Map(),
  }
}

function order(a: MaintenanceBranch, b: MaintenanceBranch) {
  return b.cleanable - a.cleanable || b.size - a.size || a.name.localeCompare(b.name)
}

// 每个维护项由扫描器独占计量。仅向其祖先累加，一律不叠加目录分析里的整棵根目录。
export function buildMaintenanceTree(items: Insight[]) {
  const apps = new Map<string, MaintenanceBranch>()
  const branches = new Set<string>()
  const expanded = new Set<string>()
  const paths = new Set<string>()
  for (const item of items) {
    if (paths.has(item.path)) continue
    paths.add(item.path)
    const app = item.app
    let node = apps.get(app)
    if (!node) {
      node = branch(app, '', app)
      apps.set(app, node)
    }
    const chain = [node]
    // 同一应用的不同来源共享上级节点，按原始路径段合并，不跨应用合并。
    const parts = item.path.split('/')
    for (const part of parts) {
      const path = node.path ? node.path + '/' + part : part
      let child: MaintenanceBranch | undefined = node.children.get(part)
      if (!child) {
        child = branch(app, path, part)
        node.children.set(part, child)
      }
      chain.push(child)
      node = child
    }
    node.item = item
    const eligible = item.blocked ? [] : item.candidates
    const ids = eligible.map((file) => file.id)
    const bytes = eligible.reduce((sum, file) => sum + file.size, 0)
    for (const parent of chain) {
      branches.add(parent.key)
      parent.files += item.files
      parent.size += item.size
      parent.cleanable += bytes
      parent.ids.push(...ids)
      if (parent !== node && eligible.length) expanded.add(parent.key)
    }
  }
  const roots = [...apps.values()].sort(order)
  return {
    roots,
    branches,
    expanded,
    ids: roots.flatMap((app) => app.ids),
    size: roots.reduce((total, app) => total + app.size, 0),
    cleanable: roots.reduce((total, app) => total + app.cleanable, 0),
  }
}

export function maintenanceLines(roots: MaintenanceBranch[], open: ReadonlySet<string>) {
  const lines: MaintenanceLine[] = []
  function visit(node: MaintenanceBranch, depth: number) {
    lines.push({ kind: 'branch', branch: node, depth })
    if (!open.has(node.key)) return
    for (const child of [...node.children.values()].sort(order)) visit(child, depth + 1)
    const item = node.item
    if (!item) return
    let remainder = item.size
    for (const file of item.candidates) {
      lines.push({ kind: 'file', file, item, depth: depth + 1 })
      remainder -= file.size
    }
    if (item.files > item.candidates.length) {
      lines.push({
        kind: 'remaining',
        item,
        depth: depth + 1,
        size: Math.max(0, remainder),
        files: item.files - item.candidates.length,
      })
    }
  }
  for (const app of roots) visit(app, 0)
  return lines
}

// 建议模式只展示后端标记的文件，不继承旧的勾选，也不把同目录的其他文件算作建议。
export function suggestedItems(items: Insight[]) {
  const result: Insight[] = []
  for (const item of items) {
    if (item.blocked) continue
    const candidates = item.candidates.filter((file) => file.suggestion)
    if (!candidates.length) continue
    result.push({
      ...item,
      candidates,
      files: candidates.length,
      size: candidates.reduce((sum, file) => sum + file.size, 0),
      note: candidates[0].suggestion ?? item.note,
    })
  }
  return result
}
