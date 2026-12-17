export type SelectionState = 'none' | 'some' | 'all'

export function groupState(ids: string[], chosen: ReadonlySet<string>): SelectionState {
  const count = ids.reduce((n, id) => n + Number(chosen.has(id)), 0)
  return !count ? 'none' : count === ids.length ? 'all' : 'some'
}

// 全选只改动当前范围。跨筛选保留的选择同样计入批量上限。
export function updateSelection(current: string[], ids: string[], checked: boolean, limit = 100) {
  const next = new Set(current)
  let limited = false
  for (const id of ids) {
    if (!checked) {
      next.delete(id)
    } else if (next.size < limit || next.has(id)) {
      next.add(id)
    } else {
      limited = true
    }
  }
  return { ids: [...next], limited }
}

export function rangeOf(order: string[], anchor: string | undefined, id: string) {
  const from = anchor === undefined ? -1 : order.indexOf(anchor)
  const to = order.indexOf(id)
  if (from < 0 || to < 0) return [id]
  return order.slice(Math.min(from, to), Math.max(from, to) + 1)
}

// 只在路径段边界合并，不能将 .codex-session-delete 误作 .codex 的后代。
export function distinctRoots(paths: string[]) {
  const selected = new Set(paths)
  return [...selected].filter((path) => {
    let slash = path.indexOf('/')
    while (slash !== -1) {
      if (selected.has(path.slice(0, slash))) return false
      slash = path.indexOf('/', slash + 1)
    }
    return true
  })
}
