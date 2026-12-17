import assert from 'node:assert/strict'
import test from 'node:test'
import { applications, format, sameScope, changes } from '../src/model.ts'

test('合并平台路径，只计入有归属的共享目录子项', () => {
  const apps = applications([
    { category: 'AI 工具', owner: 'Codex', path: '.codex', size: 400 },
    { category: 'AI 工具', owner: 'Codex', path: 'Library/Caches/Codex', size: 100 },
    {
      category: '共享数据',
      path: '.cache',
      size: 4000,
      parts: [
        { name: 'codex-runtimes', app: 'Codex', size: 700 },
        { name: 'uv', size: 3300 },
      ],
    },
  ])
  assert.equal(apps.length, 1)
  assert.equal(apps[0].total, 1200)
  assert.equal(apps[0].entries.length, 3)
})

test('快照范围、平台必须相同', () => {
  const a = { platform: 'linux', extended: false }
  assert.equal(sameScope(a, { ...a }), true)
  assert.equal(sameScope(a, { ...a, platform: 'macos' }), false)
  assert.equal(sameScope(a, { ...a, extended: true }), false)
})

test('目录不可读、缺失或新增不作为大小变化', () => {
  const a = {
    rows: [
      { path: '.cache', size: 100 },
      { path: '.ssh', size: 99 },
      { path: '.before', size: 31 },
    ],
  }
  const b = {
    rows: [
      { path: '.cache', size: 150 },
      { path: '.ssh', size: 0, errors: 1 },
      { path: '.after', size: 80 },
    ],
  }
  const list = changes(b, a)
  assert.equal(list[0].delta, 50)
  assert.deepEqual(
    list.slice(1).map((d) => d.delta),
    [null, null, null],
  )
})

test('容量使用 1024 进制，零值可读', () => {
  assert.equal(format(0), '0 B')
  assert.equal(format(2 ** 30), '1.00 GiB')
})

test('保护名单和内置锁均优先于维护候选', async () => {
  const { available } = await import('../src/model.ts')
  const groups = [
    { root: '.npm', candidates: [{ id: 'npm' }] },
    { root: '.grok', blocked: '关联进程运行中', candidates: [{ id: 'grok' }] },
    { root: '.qoder', candidates: [{ id: 'qoder' }] },
  ]
  assert.deepEqual(available(groups, ['.npm']), [{ id: 'qoder' }])
})
test('异常增长只取上次同范围扫描，忽略缺失目录', async () => {
  const { growthAlerts } = await import('../src/model.ts')
  const latest = {
    platform: 'macos',
    extended: true,
    at: 100,
    rows: [{ path: '.gemini', size: 1024 ** 3 }],
  }
  const previous = { ...latest, at: 2, rows: [{ path: '.gemini', size: 200 }] }
  assert.equal(growthAlerts(latest, [latest, { ...previous, extended: false }]).length, 0)
  assert.equal(growthAlerts(latest, [latest, previous])[0].delta, 1024 ** 3 - 200)
})

test('同选父子目录只统计一次，正确区分同前缀兄弟目录', async () => {
  const { distinctRoots } = await import('../src/selection.ts')
  assert.deepEqual(
    distinctRoots([
      '.cache/uv/archive',
      '.cache/uv',
      '.cache',
      '.cache-old',
      'Library/Logs/Codex',
      'Library/Logs/Codex/logs',
    ]),
    ['.cache', '.cache-old', 'Library/Logs/Codex'],
  )
})

test('范围多选支持逆序和失效锚点，切换筛选仍保留其他选择', async () => {
  const { rangeOf, updateSelection, groupState } = await import('../src/selection.ts')
  const items = ['a', 'b', 'c', 'd']
  assert.deepEqual(rangeOf(items, 'd', 'b'), ['b', 'c', 'd'])
  assert.deepEqual(rangeOf(items, 'x', 'b'), ['b'])
  assert.equal(groupState(items, new Set(['a'])), 'some')
  assert.equal(groupState([], new Set(['a'])), 'none')
  const next = updateSelection(['other'], items, true)
  assert.equal(groupState(items, new Set(next.ids)), 'all')
  assert.deepEqual(updateSelection(next.ids, items, false).ids, ['other'])
  const capped = updateSelection(['other'], items, true, 3)
  assert.deepEqual(capped, { ids: ['other', 'a', 'b'], limited: true })
})

test('对子目录添加保护只排除匹配目录的操作项', async () => {
  const { available } = await import('../src/model.ts')
  const items = ['.cache/a', '.cache/a2', '.cache/a/logs'].map((path) => ({
    root: '.cache',
    path,
    candidates: [{ id: path }],
  }))
  assert.deepEqual(available(items, ['.cache/a']), [{ id: '.cache/a2' }])
  assert.equal(available(items, ['.cache']).length, 0)
})

test('恢复中心按原目录逐层汇总，保留同名文件的多条记录', async () => {
  const { buildRecoveryTree, recoveryLines } = await import('../src/recoveryTree.ts')
  const records = [
    { id: 'new', source: 'Library/Logs/Claude/app.log', size: 12, time: 200 },
    { id: 'other', source: 'Library/Logs/Claude-3p/app.log', size: 41, time: 170 },
    { id: 'old', source: 'Library/Logs/Claude/app.log', size: 7, time: 100 },
    { id: 'npm', source: '.npm/_logs/a.log', size: 1, time: 10 },
  ]
  const { root, branches, expanded } = buildRecoveryTree(records)
  const library = root.folders.get('Library')
  assert.equal(root.folders.size, 2)
  assert.equal(library.size, 60)
  assert.equal(library.newest, 200)
  assert.deepEqual(library.ids, ['new', 'other', 'old'])
  const claude = library.folders.get('Logs').folders.get('Claude')
  assert.equal(claude.size, 19)
  assert.deepEqual(claude.ids, ['new', 'old'])
  const initial = recoveryLines(root, expanded)
  assert.equal(initial.filter((line) => line.kind === 'file').length, 0)
  assert.deepEqual(
    initial.map((line) => line.folder.name),
    ['Library', 'Logs', 'Claude', 'Claude-3p', '.npm', '_logs'],
  )
  const all = recoveryLines(root, branches).filter((line) => line.kind === 'file')
  assert.deepEqual(
    all.map((line) => line.record.id),
    ['new', 'old', 'other', 'npm'],
  )
  assert.deepEqual(
    all.map((line) => line.depth),
    [3, 3, 3, 2],
  )
})

test('目录选择包括收起的后代，Shift 范围只经过展开的文件', async () => {
  const { buildRecoveryTree, recoveryLines } = await import('../src/recoveryTree.ts')
  const { groupState, updateSelection } = await import('../src/selection.ts')
  const records = Array.from({ length: 104 }, (_, n) => ({
    id: String(n),
    source: '.npm/_logs/' + n + '.log',
    size: 1,
    time: 10,
  }))
  const { root } = buildRecoveryTree(records)
  assert.equal(recoveryLines(root, new Set()).length, 1)
  const ids = root.folders.get('.npm').ids
  assert.equal(ids.length, 104)
  const chosen = updateSelection([], ids, true)
  assert.equal(chosen.limited, true)
  assert.equal(groupState(ids, new Set(chosen.ids)), 'some')
  assert.equal(recoveryLines(root, new Set(['.npm'])).length, 2)
  assert.deepEqual(recoveryLines(buildRecoveryTree([]).root, new Set()), [])
})

test('维护树按应用合并多处路径，父级只选未锁定文件且不重复计量', async () => {
  const { buildMaintenanceTree, maintenanceLines } = await import('../src/maintenanceTree.ts')
  const base = {
    app: '工具',
    root: '.sample',
    path: '.sample/logs',
    size: 120,
    files: 3,
    candidates: [
      { id: 'a', name: 'old.log', size: 60 },
      { id: 'b', name: 'older.log', size: 40 },
    ],
  }
  const locked = {
    ...base,
    path: '.sample/cache',
    size: 80,
    files: 1,
    blocked: '自定义保护',
    candidates: [{ id: 'c', name: 'locked', size: 80 }],
  }
  const another = {
    ...base,
    root: 'Library/Logs/Example',
    path: 'Library/Logs/Example',
    size: 50,
    files: 1,
    candidates: [{ id: 'd', name: 'old.log', size: 50 }],
  }
  const tree = buildMaintenanceTree([base, locked, another, base])
  assert.equal(tree.roots.length, 1)
  assert.equal(tree.size, 250)
  assert.equal(tree.cleanable, 150)
  assert.deepEqual(tree.ids, ['a', 'b', 'd'])
  const app = tree.roots[0]
  const folder = app.children.get('.sample')
  assert.equal(app.files, 5)
  assert.deepEqual(folder.ids, ['a', 'b'])
  assert.equal(folder.cleanable, 100)
  assert.equal(folder.size, 200)
  assert.equal(folder.children.get('cache').cleanable, 0)
  assert.deepEqual(folder.children.get('cache').ids, [])
  const collapsed = maintenanceLines(tree.roots, new Set())
  assert.equal(collapsed.length, 1)
  const expanded = maintenanceLines(tree.roots, tree.branches)
  const rest = expanded.find((line) => line.kind === 'remaining')
  assert.equal(rest.files, 1)
  assert.equal(rest.size, 20)
  assert.equal(expanded.filter((line) => line.kind === 'file').length, 4)
})

test('同一共享根目录下不同应用独立展开、选择，空树和全部锁定项可清理为零', async () => {
  const { buildMaintenanceTree, maintenanceLines } = await import('../src/maintenanceTree.ts')
  const cache = { root: '.cache', size: 1024, files: 3, candidates: [], blocked: '默认保护' }
  const tree = buildMaintenanceTree([
    { ...cache, app: 'uv', path: '.cache/uv' },
    { ...cache, app: 'Chrome', path: '.cache/chrome/profile' },
  ])
  assert.equal(tree.cleanable, 0)
  assert.deepEqual(tree.ids, [])
  assert.equal(tree.size, 2048)
  assert.equal(tree.roots.length, 2)
  assert.equal(tree.branches.size, 7)
  const first = tree.roots[0]
  const lines = maintenanceLines(tree.roots, new Set([first.key, first.children.get('.cache').key]))
  assert.equal(lines.filter((line) => line.depth === 2).length, 1)
  assert.equal(buildMaintenanceTree([]).size, 0)
})

test('建议树仅选择本轮推荐项，排除锁定、保护及手动复核文件，容量不含其他文件', async () => {
  const { suggestedItems, buildMaintenanceTree, maintenanceLines } =
    await import('../src/maintenanceTree.ts')
  const log = {
    app: 'Claude',
    root: 'Library/Logs/Claude',
    path: 'Library/Logs/Claude',
    kind: '日志',
    size: 300,
    files: 6,
    candidates: [
      { id: 'suggest', size: 12, suggestion: '旧日志' },
      { id: 'manual', size: 25, suggestion: null },
    ],
  }
  const groups = suggestedItems([
    log,
    { ...log, blocked: '自定义保护', path: '.grok/logs' },
    { ...log, blocked: '关联进程运行中', path: '.qoder/logs' },
  ])
  const tree = buildMaintenanceTree(groups)
  assert.equal(groups.length, 1)
  assert.equal(groups[0].note, '旧日志')
  assert.deepEqual(tree.ids, ['suggest'])
  assert.equal(tree.cleanable, 12)
  assert.equal(tree.size, 12)
  assert.equal(
    maintenanceLines(tree.roots, tree.branches).filter((row) => row.kind === 'remaining').length,
    0,
  )
  assert.equal(log.files, 6)
})

test('一键建议选择保留超过 100 项的完整 ID，普通批次仍受上限约束', async () => {
  const { suggestedItems, buildMaintenanceTree } = await import('../src/maintenanceTree.ts')
  const { updateSelection } = await import('../src/selection.ts')
  const candidates = Array.from({ length: 132 }, (_, i) => ({
    id: String(i),
    size: 1,
    suggestion: '建议日志',
  }))
  const tree = buildMaintenanceTree(
    suggestedItems([{ app: 'npm', path: '.npm/_logs', candidates }]),
  )
  assert.equal(updateSelection([], tree.ids, true, Infinity).ids.length, 132)
  assert.equal(updateSelection([], tree.ids, true).ids.length, 100)
})
