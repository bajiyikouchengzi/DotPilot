import type { RecordItem } from './model'

export interface RecoveryFolder {
  kind: 'folder'
  name: string
  path: string
  ids: string[]
  size: number
  newest: number
  folders: Map<string, RecoveryFolder>
  records: RecordItem[]
}

type RecoveryLine =
  | { kind: 'folder'; depth: number; folder: RecoveryFolder }
  | { kind: 'file'; depth: number; record: RecordItem }

function directory(name: string, path: string): RecoveryFolder {
  return {
    kind: 'folder',
    name,
    path,
    ids: [],
    size: 0,
    newest: 0,
    folders: new Map(),
    records: [],
  }
}

// 只使用恢复凭据中的原路径。目录在磁盘上已不存在时，也能还原其层级。
export function buildRecoveryTree(records: RecordItem[]) {
  const root = directory('~', '')
  const branches = new Set<string>()
  const expanded = new Set<string>()
  for (const record of records) {
    const parts = record.source.split('/')
    parts.pop()
    let parent = root
    for (const name of parts) {
      let child = parent.folders.get(name)
      if (!child) {
        const path = parent.path ? parent.path + '/' + name : name
        child = directory(name, path)
        parent.folders.set(name, child)
        branches.add(path)
        // 默认显示原目录结构，文件列表按需展开。
        if (parent !== root) expanded.add(parent.path)
      }
      child.ids.push(record.id)
      child.size += record.size
      child.newest = Math.max(child.newest, record.time)
      parent = child
    }
    // 同一路径可能有多次操作，保留每条记录的独立 ID。
    parent.records.push(record)
  }
  return { root, branches, expanded }
}

export function recoveryLines(root: RecoveryFolder, open: ReadonlySet<string>) {
  const lines: RecoveryLine[] = []
  function visit(node: RecoveryFolder, depth: number) {
    for (const folder of node.folders.values()) {
      lines.push({ kind: 'folder', depth, folder })
      if (open.has(folder.path)) visit(folder, depth + 1)
    }
    for (const record of node.records) {
      lines.push({ kind: 'file', depth, record })
    }
  }
  visit(root, 0)
  return lines
}
