use crate::{scan::Snapshot, Session};
use serde::Serialize;
use std::collections::HashMap;

pub const PAGE_SIZE: usize = 100;

// 树使用相对名称，文件明细仅在允许浏览的维护目录下采集，不随快照序列化。
#[derive(Debug, Default)]
pub struct Node {
    pub name: String,
    pub size: u64,
    pub files: u64,
    pub errors: u64,
    pub skipped: u64,
    pub children: Vec<Node>,
    pub file_bytes: u64,
    pub preview: Vec<(String, u64)>,
}

impl Node {
    pub fn sort(&mut self) {
        self.preview
            .sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        self.children
            .sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    }
}

#[derive(Debug, Default)]
pub struct Index(pub HashMap<String, Node>);

#[derive(Serialize)]
pub struct Child {
    name: String,
    size: u64,
    files: u64,
    errors: u64,
    skipped: u64,
    children: usize,
}

#[derive(Serialize)]
pub struct Page {
    pub total: usize,
    pub entries: Vec<Child>,
    pub direct_files: u64,
    pub direct_size: u64,
}

impl Index {
    // 仅查找成功扫描的节点，不拼接前端传入的路径访问磁盘。
    pub fn find(&self, path: &str) -> Option<&Node> {
        if let Some(root) = self.0.get(path) {
            return Some(root);
        }
        let (mut node, tail) = self.0.iter().find_map(|(prefix, node)| {
            let tail = path.strip_prefix(prefix)?.strip_prefix('/')?;
            Some((node, tail))
        })?;
        for name in tail.split('/') {
            node = node.children.iter().find(|child| child.name == name)?;
        }
        Some(node)
    }
}

pub fn page(snapshot: &Snapshot, at: u64, path: &str, offset: usize) -> Result<Page, String> {
    if at != snapshot.at {
        return Err("扫描结果已更新，请重新展开。".into());
    }
    let node = snapshot
        .tree
        .find(path)
        .ok_or("未找到目录或该目录仅展示汇总。")?;
    let total = node.children.len();
    let slice = node.children.get(offset..).ok_or("目录分页无效")?;
    let entries = slice
        .iter()
        .take(PAGE_SIZE)
        .map(|child| Child {
            name: child.name.clone(),
            size: child.size,
            files: child.files,
            errors: child.errors,
            skipped: child.skipped,
            children: child.children.len(),
        })
        .collect();
    let direct_size = node
        .size
        .saturating_sub(node.children.iter().map(|n| n.size).sum());
    let direct_files = node
        .files
        .saturating_sub(node.children.iter().map(|n| n.files).sum());
    Ok(Page {
        total,
        entries,
        direct_files,
        direct_size,
    })
}

#[tauri::command]
pub fn directory_children(
    state: tauri::State<Session>,
    at: u64,
    path: String,
    offset: usize,
) -> Result<Page, String> {
    let latest = state.latest.lock().map_err(|_| "扫描状态不可用")?;
    page(latest.as_ref().ok_or("请先完成扫描")?, at, &path, offset)
}

#[derive(Serialize)]
pub struct PreviewEntry {
    pub name: String,
    pub size: u64,
    pub files: u64,
    pub directory: bool,
}

#[derive(Serialize)]
pub struct PreviewPage {
    pub entries: Vec<PreviewEntry>,
    pub more: bool,
}

// 只返回未在候选列表中显示的部分。这里只提供只读元数据，不签发文件操作 ID。
pub fn preview_page(
    snapshot: &Snapshot,
    at: u64,
    path: &str,
    offset: usize,
) -> Result<PreviewPage, String> {
    if snapshot.at != at {
        return Err("扫描已更新，请重新展开。".into());
    }
    let item = snapshot
        .insights
        .iter()
        .find(|i| {
            i.browsable()
                && (i.path == path
                    || path
                        .strip_prefix(&i.path)
                        .is_some_and(|tail| tail.starts_with('/')))
        })
        .ok_or("此目录不开放文件明细")?;
    let node = snapshot.tree.find(path).ok_or("未找到扫描目录")?;
    let candidates: std::collections::HashSet<_> = if item.path == path {
        item.candidates
            .iter()
            .map(|file| file.name.as_str())
            .collect()
    } else {
        std::collections::HashSet::new()
    };
    // 按文件分配块汇总，不把目录块混入维护中心的空间口径。
    let folders = node
        .children
        .iter()
        .filter(|dir| dir.files > 0)
        .map(|dir| (&dir.name, dir.file_bytes, dir.files, true));
    let files = node
        .preview
        .iter()
        .filter(|(name, _)| !candidates.contains(name.as_str()))
        .map(|(name, size)| (name, *size, 1, false));
    let mut page = folders.chain(files).skip(offset);
    let entries = page
        .by_ref()
        .take(PAGE_SIZE)
        .map(|(name, size, files, directory)| PreviewEntry {
            name: name.clone(),
            size,
            files,
            directory,
        })
        .collect();
    Ok(PreviewPage {
        entries,
        more: page.next().is_some(),
    })
}

#[tauri::command]
pub fn maintenance_children(
    state: tauri::State<Session>,
    at: u64,
    path: String,
    offset: usize,
) -> Result<PreviewPage, String> {
    let latest = state.latest.lock().map_err(|_| "扫描状态不可用")?;
    preview_page(latest.as_ref().ok_or("请先完成扫描")?, at, &path, offset)
}
