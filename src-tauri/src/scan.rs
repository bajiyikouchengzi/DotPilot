use crate::insights::{Collector, Insight};
use crate::rules::{self, Rule};
use crate::tree::{Index, Node};
use serde::Serialize;
use std::sync::Arc;
use std::{
    fs::{self, Metadata},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt;

#[derive(Clone, Serialize, Debug, Default)]
pub struct Part {
    pub name: String,
    pub label: &'static str,
    pub app: Option<&'static str>,
    pub size: u64,
}

#[derive(Clone, Serialize, Debug)]
pub struct Row {
    pub path: String,
    #[serde(flatten)]
    pub rule: Rule,
    pub size: u64,
    pub files: u64,
    pub errors: u64,
    pub skipped: u64,
    pub parts: Vec<Part>,
    pub children: usize,
}

impl Row {
    fn new(path: String) -> Self {
        Self {
            rule: rules::classify(&path),
            path,
            size: 0,
            files: 0,
            errors: 0,
            skipped: 0,
            parts: Vec::new(),
            children: 0,
        }
    }
}

#[derive(Clone, Serialize, Debug, Default)]
pub struct Snapshot {
    pub at: u64,
    pub volume: Option<crate::volume::Volume>,
    pub elapsed: u64,
    pub extended: bool,
    pub platform: &'static str,
    pub total: u64,
    pub files: u64,
    pub skipped: u64,
    pub errors: u64,
    pub rows: Vec<Row>,
    pub insights: Vec<Insight>,
    // 目录索引只随当前扫描在内存中共享，不进入 IPC 快照、报告或历史。
    #[serde(skip)]
    pub tree: Arc<Index>,
}

#[derive(Clone, Serialize)]
pub struct Progress<'a> {
    pub path: &'a str,
    pub done: usize,
    pub count: usize,
    pub files: u64,
    pub size: u64,
}

#[derive(Default)]
struct Identity {
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    links: std::collections::HashSet<(u64, u64)>,
}

impl Identity {
    fn from_home(home: &Path) -> Result<Self, String> {
        let root = fs::metadata(home).map_err(|_| "主目录不可访问")?;
        if !root.is_dir() {
            return Err("主目录不是有效的文件夹".into());
        }
        Ok(Self {
            #[cfg(unix)]
            device: root.dev(),
            ..Self::default()
        })
    }

    fn excluded(&self, metadata: &Metadata) -> bool {
        if metadata.is_symlink() {
            return true;
        }
        #[cfg(unix)]
        return metadata.dev() != self.device;
        // Windows 重解析点包括目录联接，脱机文件也不触发下载。
        #[cfg(windows)]
        return metadata.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0;
    }

    fn bytes(&mut self, metadata: &Metadata) -> u64 {
        #[cfg(unix)]
        {
            if metadata.is_file()
                && metadata.nlink() > 1
                && !self.links.insert((metadata.dev(), metadata.ino()))
            {
                return 0;
            }
            metadata.blocks().saturating_mul(512)
        }
        #[cfg(windows)]
        {
            metadata.len()
        }
    }
}

fn app_bases(platform: &str) -> &'static [&'static str] {
    match platform {
        "macos" => &[
            "Library/Application Support",
            "Library/Caches",
            "Library/Logs",
        ],
        "windows" => &["AppData/Local", "AppData/Roaming"],
        // Linux 默认 XDG 目录已在点目录内，避免重复计量。
        _ => &[],
    }
}

// 逐级核对父目录，避免经 Library、AppData 或目录联接进入其他位置。
pub fn checked_dir(home: &Path, rel: &str) -> Option<PathBuf> {
    let identity = Identity::from_home(home).ok()?;
    let mut path = home.to_path_buf();
    for component in Path::new(rel).components() {
        let std::path::Component::Normal(name) = component else {
            return None;
        };
        path.push(name);
        let meta = fs::symlink_metadata(&path).ok()?;
        if !meta.is_dir() || identity.excluded(&meta) {
            return None;
        }
    }
    Some(path)
}

fn discover(
    home: &Path,
    platform: &str,
    snapshot: &mut Snapshot,
    identity: &Identity,
    stop: &AtomicBool,
) -> Result<Vec<String>, String> {
    let mut paths = Vec::new();
    let mut bases = vec![""];
    if snapshot.extended {
        bases.extend_from_slice(app_bases(platform));
    }
    for base in bases {
        let folder = if base.is_empty() {
            home.to_path_buf()
        } else if let Some(dir) = checked_dir(home, base) {
            dir
        } else {
            if !matches!(home.join(base).try_exists(), Ok(false)) {
                snapshot.skipped += 1;
            }
            continue;
        };
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(_) if base.is_empty() => return Err("读取主目录失败，请确认访问权限。".into()),
            Err(_) => {
                snapshot.errors += 1;
                continue;
            }
        };
        for entry in entries {
            if stop.load(Ordering::Relaxed) {
                return Err("已停止扫描".into());
            }
            let Ok(entry) = entry else {
                snapshot.errors += 1;
                continue;
            };
            let Ok(name) = entry.file_name().into_string() else {
                snapshot.skipped += 1;
                continue;
            };
            if name.eq_ignore_ascii_case(".dotpilot") {
                continue;
            }
            let rel = if base.is_empty() && name.starts_with('.') {
                name
            } else if !base.is_empty() && rules::app_owner(&name).is_some() {
                format!("{base}/{name}")
            } else {
                continue;
            };
            match entry.metadata() {
                Ok(meta) if identity.excluded(&meta) => snapshot.skipped += 1,
                Ok(meta) if meta.is_dir() => paths.push(rel),
                Ok(_) => (),
                Err(_) => snapshot.errors += 1,
            }
        }
    }
    paths.sort();
    Ok(paths)
}

struct Walker<'a> {
    overlap: crate::insights::Overlap,
    collector: Collector,
    detail_budget: usize,
    identity: Identity,
    stop: &'a AtomicBool,
    last: Instant,
    progress: &'a dyn Fn(Progress),
    snapshot: Snapshot,
    count: usize,
}

impl Walker<'_> {
    fn check(&mut self, row: &Row) -> Result<(), String> {
        if self.stop.load(Ordering::Relaxed) {
            return Err("已停止扫描".into());
        }
        if self.last.elapsed().as_millis() >= 100 {
            (self.progress)(Progress {
                path: &row.path,
                done: self.snapshot.rows.len(),
                count: self.count,
                files: self.snapshot.files + row.files,
                size: self.snapshot.total + row.size,
            });
            self.last = Instant::now();
        }
        Ok(())
    }

    // 单线程深度优先，仅查询元数据；限制目录深度和进度更新频率。
    fn walk(
        &mut self,
        dir: &Path,
        row: &mut Row,
        depth: usize,
        mut node: Option<&mut Node>,
    ) -> Result<(), String> {
        self.check(row)?;
        if depth > 128 || dir.ends_with("app.dotpilot.desktop") {
            row.skipped += 1;
            return Ok(());
        }
        let Ok(meta) = fs::symlink_metadata(dir) else {
            row.errors += 1;
            return Ok(());
        };
        if !meta.is_dir() || self.identity.excluded(&meta) {
            row.skipped += 1;
            return Ok(());
        }
        let Ok(entries) = fs::read_dir(dir) else {
            row.errors += 1;
            return Ok(());
        };
        row.size += self.identity.bytes(&meta);
        let scope = self.collector.scope(dir);
        let index_files = scope.is_some_and(|s| self.collector.browsable(s));
        for entry in entries {
            self.check(row)?;
            let Ok(entry) = entry else {
                row.errors += 1;
                continue;
            };
            let Ok(meta) = entry.metadata() else {
                row.errors += 1;
                continue;
            };
            if self.identity.excluded(&meta) {
                row.skipped += 1;
            } else if meta.is_file() {
                row.files += 1;
                let bytes = self.identity.bytes(&meta);
                row.size += bytes;
                if let Some(parent) = node.as_deref_mut() {
                    parent.file_bytes += bytes;
                    if index_files && self.detail_budget > 0 {
                        if let Ok(name) = entry.file_name().into_string() {
                            parent.preview.push((name, bytes));
                            self.detail_budget -= 1;
                        }
                    }
                }
                if let Some(scope) = scope {
                    self.collector
                        .observe(scope, &entry.path(), &meta, bytes, &mut self.overlap);
                }
            } else if meta.is_dir() {
                let before = row.size;
                let (files, errors, skipped) = (row.files, row.errors, row.skipped);
                // 无法无损表示的名称只并入父级。系统与凭据目录不建立子树。
                let child_name = node
                    .as_ref()
                    .and_then(|_| entry.file_name().into_string().ok());
                if let Some(name) = child_name {
                    let mut child = Node {
                        name,
                        ..Node::default()
                    };
                    self.walk(&entry.path(), row, depth + 1, Some(&mut child))?;
                    child.size = row.size - before;
                    child.files = row.files - files;
                    child.skipped = row.skipped - skipped;
                    child.errors = row.errors - errors;
                    child.sort();
                    if let Some(parent) = node.as_deref_mut() {
                        parent.file_bytes += child.file_bytes;
                        parent.children.push(child);
                    }
                } else {
                    self.walk(&entry.path(), row, depth + 1, None)?;
                }
                // XDG 的应用数据位于 .local/share 下，拆分已知应用并从 share 汇总中扣除。
                let xdg = depth == 1 && row.path == ".local" && dir.ends_with("share");
                if (depth == 0 || xdg) && row.rule.category != rules::SYSTEM {
                    let mut name = entry.file_name().to_string_lossy().into_owned();
                    let (label, app) = rules::detail(&row.path, &name);
                    if xdg {
                        if app.is_none() {
                            continue;
                        }
                        name = format!("share/{name}");
                    }
                    let nested = if row.path == ".local" && name == "share" {
                        row.parts
                            .iter()
                            .filter(|p| p.name.starts_with("share/"))
                            .map(|p| p.size)
                            .sum()
                    } else {
                        0
                    };
                    if !label.is_empty() {
                        row.parts.push(Part {
                            name,
                            label,
                            app,
                            size: row.size - before - nested,
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

pub fn scan(
    home: &Path,
    extended: bool,
    stop: &AtomicBool,
    progress: &dyn Fn(Progress),
) -> Result<Snapshot, String> {
    let start = Instant::now();
    let mut snapshot = Snapshot {
        platform: std::env::consts::OS,
        extended,
        ..Snapshot::default()
    };
    let identity = Identity::from_home(home)?;
    let roots = discover(home, snapshot.platform, &mut snapshot, &identity, stop)?;
    let tasks = crate::activity::sample().ok();
    let mut walker = Walker {
        overlap: crate::insights::Overlap::default(),
        collector: Collector::default(),
        // 限制只读文件明细内存；超出上限后仍完整统计占用和维护候选。
        detail_budget: 100_000,
        identity,
        stop,
        last: start,
        progress,
        snapshot,
        count: roots.len(),
    };
    let mut tree = Index::default();
    for path in roots {
        let mut row = Row::new(path);
        walker.collector = Collector::new(home, &row.path, row.rule.owner);
        walker.check(&row)?;
        if let Some(dir) = checked_dir(home, &row.path) {
            if row.rule.category == rules::SYSTEM {
                walker.walk(&dir, &mut row, 0, None)?;
            } else {
                let mut node = Node::default();
                walker.walk(&dir, &mut row, 0, Some(&mut node))?;
                node.size = row.size;
                node.files = row.files;
                node.sort();
                row.children = node.children.len();
                tree.0.insert(row.path.clone(), node);
            }
        } else {
            row.errors += 1;
        }
        row.parts.sort_by_key(|p| std::cmp::Reverse(p.size));
        let snap = &mut walker.snapshot;
        let insights = std::mem::take(&mut walker.collector).finish(row.errors, tasks.as_deref());
        snap.insights.extend(insights);
        snap.total += row.size;
        snap.files += row.files;
        snap.errors += row.errors;
        snap.skipped += row.skipped;
        snap.rows.push(row);
    }
    if stop.load(Ordering::Relaxed) {
        return Err("已停止扫描".into());
    }
    let mut result = walker.snapshot;
    result.tree = Arc::new(tree);
    walker.overlap.annotate(&mut result.insights);
    result
        .insights
        .sort_by_key(|item| std::cmp::Reverse(item.size));
    result.rows.sort_by_key(|row| std::cmp::Reverse(row.size));
    result.at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    result.volume = crate::volume::volume(home);
    result.elapsed = start.elapsed().as_millis() as u64;
    Ok(result)
}
