use crate::activity::Task;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::Metadata,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const AGE: u64 = 30 * 86400;
const LIMIT: usize = 300;
pub const BACKUP: &str = ".gemini/antigravity-backup";
const IDE: &str = ".gemini/antigravity-ide";

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Stamp {
    pub len: u64,
    pub seconds: u64,
    nanos: u32,
    identity: String,
}

impl Stamp {
    pub fn read(meta: &Metadata) -> Option<Self> {
        if !meta.is_file() || meta.is_symlink() {
            return None;
        }
        let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        #[cfg(unix)]
        let identity = {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() != 1 {
                return None;
            }
            format!("{}:{}", meta.dev(), meta.ino())
        };
        #[cfg(windows)]
        let identity = {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0 {
                return None;
            }
            meta.creation_time().to_string()
        };
        Some(Self {
            len: meta.len(),
            seconds: modified.as_secs(),
            nanos: modified.subsec_nanos(),
            identity,
        })
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Candidate {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub modified: u64,
    pub suggestion: Option<&'static str>,
    #[serde(skip)]
    pub stamp: Stamp,
}

#[derive(Clone, Debug, Serialize)]
pub struct Insight {
    pub root: String,
    pub path: String,
    pub app: String,
    pub kind: &'static str,
    pub title: &'static str,
    pub size: u64,
    pub files: u64,
    pub modified: Option<u64>,
    pub note: String,
    pub blocked: Option<&'static str>,
    pub candidates: Vec<Candidate>,
}

impl Insight {
    // 展示范围和操作白名单独立。备份、会话和凭据不建立文件名索引。
    pub fn browsable(&self) -> bool {
        matches!(self.kind, "缓存" | "下载缓存" | "安装包" | "日志")
    }
}

// 允许文件操作的范围独立于展示规则；只允许这些路径下的直属普通文件。
pub fn file_rule(dir: &str, name: &str) -> Option<(&'static str, &'static str)> {
    let component = Path::new(name);
    if name.is_empty()
        || name.starts_with('.')
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
        || component.file_name()?.to_str()? != name
    {
        return None;
    }
    let ext = component.extension()?.to_str()?.to_ascii_lowercase();
    match (dir, ext.as_str()) {
        (
            ".codex-session-delete/updates",
            "dmg" | "pkg" | "msi" | "exe" | "appimage" | "deb" | "rpm",
        ) => Some(("Codex 会话管理工具", "安装包")),
        (".npm/_logs", "log") => Some(("npm", "日志")),
        (".grok/logs", "log") => Some(("Grok", "日志")),
        (".qoder/logs", "log") => Some(("Qoder", "日志")),
        (
            "Library/Logs/Claude" | "Library/Logs/Claude-3p" | "AppData/Roaming/Claude/logs",
            "log",
        ) => Some(("Claude", "日志")),
        ("Library/Logs/com.openai.codex" | "AppData/Roaming/Codex/logs", "log") => {
            Some(("Codex", "日志"))
        }
        ("Library/Logs/Antigravity", "log") => Some(("Antigravity", "日志")),
        (".sdkman/tmp", "zip" | "tgz") => Some(("SDKMAN!", "下载缓存")),
        _ => None,
    }
}

// 建议是可操作候选中的保守子集。安装包可能用于回退，始终手动判断。
pub fn suggestion(dir: &str, name: &str, age: u64, size: u64) -> Option<&'static str> {
    if size == 0 {
        return None;
    }
    match file_rule(dir, name)?.1 {
        "日志" if age >= AGE => Some("已满 30 天的旧日志，已保留最新记录"),
        "下载缓存" if age >= 90 * 86400 => Some("已满 90 天的 SDK 下载归档，已保留最新归档"),
        _ => None,
    }
}

pub fn process_lock(app: &str, tasks: Option<&[Task]>) -> Option<&'static str> {
    match tasks {
        None => Some("运行状态未知"),
        Some(list) if list.iter().any(|t| t.app == app) => Some("关联进程运行中"),
        _ => None,
    }
}

struct Probe {
    item: Insight,
    folder: PathBuf,
    operable: bool,
    newest: Option<u64>,
    index: HashMap<PathBuf, u64>,
    incomplete: bool,
}

#[derive(Default)]
pub struct Collector {
    probes: Vec<Probe>,
}

impl Collector {
    pub fn new(home: &Path, root: &str, owner: &str) -> Self {
        let mut probes = Vec::new();
        let mut add =
            |sub: &str, app: &str, kind: &'static str, title: &'static str, note: &str| {
                let path = if sub.is_empty() {
                    root.to_string()
                } else {
                    format!("{root}/{sub}")
                };
                let operable = matches!(kind, "安装包" | "日志" | "下载缓存");
                probes.push(Probe {
                    folder: home.join(&path),
                    operable,
                    newest: None,
                    index: HashMap::new(),
                    incomplete: false,
                    item: Insight {
                        root: root.to_string(),
                        path,
                        app: app.to_string(),
                        kind,
                        title,
                        size: 0,
                        files: 0,
                        modified: None,
                        note: note.to_string(),
                        blocked: None,
                        candidates: Vec::new(),
                    },
                });
            };
        let log_note = "仅限直属 .log 文件，保留最近修改的文件与 30 天内的记录。";
        match root {
            ".codex-session-delete" => {
                let note = "保留最近修改的安装包和近 30 天的文件。请先确认无需回退且镜像已卸载。";
                add("updates", owner, "安装包", "历史安装包", note);
            }
            ".npm" => {
                add(
                    "_cacache",
                    "npm",
                    "缓存",
                    "包数据缓存",
                    "应用内部索引与依赖相互关联。仅供分析，请通过 npm 自身维护。",
                );
                add("_logs", "npm", "日志", "命令日志", log_note);
            }
            ".sdkman" => {
                let note = "仅识别旧 ZIP 和 TGZ，保留最新归档。请先确认没有安装任务。";
                add("tmp", "SDKMAN!", "下载缓存", "SDK 下载归档", note);
            }
            ".cache" => {
                add(
                    "uv",
                    "uv",
                    "缓存",
                    "Python 包缓存",
                    "可能有虚拟环境依赖此缓存，应使用 uv 的管理功能。",
                );
                add(
                    "chrome-devtools-mcp/chrome-profile/Default/Cache",
                    "Chrome DevTools MCP",
                    "缓存",
                    "浏览器网页缓存",
                    "由浏览器管理。Cookie、站点存储、会话均不在此项中。",
                );
                add(
                    "chrome-devtools-mcp/chrome-profile/Default/Code Cache",
                    "Chrome DevTools MCP",
                    "缓存",
                    "浏览器代码缓存",
                    "重建会影响首次加载速度。浏览器内部缓存不开放直接操作。",
                );
                add(
                    "codex-runtimes",
                    "Codex",
                    "运行环境",
                    "内置运行环境",
                    "Agent 可能依赖这些工具。",
                );
                add(
                    "huggingface/hub",
                    "Hugging Face",
                    "模型",
                    "模型缓存",
                    "权重和索引可能共享，需在原工具中管理。",
                );
            }
            ".gemini" => {
                add(
                    "antigravity-backup",
                    "Antigravity",
                    "备份",
                    "迁移备份",
                    "仅比较相对路径和文件长度，未读取内容，不能证明副本相同。",
                );
                add(
                    "antigravity-ide",
                    "Antigravity",
                    "会话",
                    "IDE 数据",
                    "包含任务、会话与产物。",
                );
                add(
                    "antigravity/conversations",
                    "Antigravity",
                    "会话",
                    "对话历史",
                    "对话与索引可能互相引用。",
                );
                add(
                    "antigravity/brain",
                    "Antigravity",
                    "会话",
                    "工作产物",
                    "可能包含计划、日志与生成媒体。",
                );
            }
            ".lmstudio" | ".ollama" | ".modelscope" => {
                add(
                    "models",
                    owner,
                    "模型",
                    "本地模型",
                    "仅统计默认路径，模型分片与清单可能关联。",
                );
                if root == ".lmstudio" {
                    add(
                        "extensions/backends",
                        owner,
                        "运行环境",
                        "推理后端",
                        "请通过 LM Studio 管理运行时版本。",
                    );
                }
            }
            ".agents" | ".codex" | ".claude" | ".grok" | ".qoder" | ".pi-desktop" | ".cursor"
            | ".vscode" | ".hermes" => {
                add(
                    "skills",
                    owner,
                    "技能与插件",
                    "技能库",
                    "技能可能由多个工具共享，链接不计入容量。",
                );
                add(
                    "plugins",
                    owner,
                    "技能与插件",
                    "插件库",
                    "包含扩展依赖与运行状态。",
                );
                add(
                    "extensions",
                    owner,
                    "技能与插件",
                    "扩展库",
                    "请通过应用的扩展管理器维护。",
                );
                add(
                    "sessions",
                    owner,
                    "会话",
                    "历史会话",
                    "仅汇总元数据，不打开会话正文。",
                );
                add(
                    "archived_sessions",
                    owner,
                    "会话",
                    "归档会话",
                    "归档仍有恢复价值。",
                );
                if root == ".claude" {
                    add(
                        "projects",
                        owner,
                        "会话",
                        "项目记录",
                        "可能包括项目记忆与对话。",
                    );
                }
                if root == ".grok" || root == ".qoder" {
                    add("logs", owner, "日志", "诊断日志", log_note);
                }
            }
            name if name.starts_with("Library/Logs/") => {
                add("", owner, "日志", "应用日志", log_note)
            }
            name if name.starts_with("Library/Application Support/")
                || name.starts_with("AppData/")
                || name.starts_with("Library/Caches/") =>
            {
                for key in [
                    "Cache",
                    "Code Cache",
                    "Cache.noindex",
                    "Default/Cache",
                    "Default/Code Cache",
                ] {
                    add(
                        key,
                        owner,
                        "缓存",
                        "桌面应用缓存",
                        "结构由应用维护，仅统计缓存子目录，不包含整份应用资料。",
                    );
                }
                add("logs", owner, "日志", "应用日志", log_note);
            }
            _ => {}
        }
        Self { probes }
    }

    pub fn scope(&self, dir: &Path) -> Option<usize> {
        self.probes.iter().position(|p| dir.starts_with(&p.folder))
    }

    pub fn browsable(&self, scope: usize) -> bool {
        self.probes[scope].item.browsable()
    }

    pub fn observe(
        &mut self,
        scope: usize,
        path: &Path,
        meta: &Metadata,
        size: u64,
        overlap: &mut Overlap,
    ) {
        let probe = &mut self.probes[scope];
        overlap.observe(probe, path, meta.len());
        let item = &mut probe.item;
        item.files += 1;
        item.size += size;
        let seconds = meta
            .modified()
            .ok()
            .and_then(|v| v.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs());
        item.modified = item.modified.max(seconds);
        if item.path == BACKUP || item.path == IDE {
            // 比对索引只在本轮内存中存在，限制条数与路径长度，不写进快照或日志。
            if let Ok(rel) = path.strip_prefix(&probe.folder) {
                if probe.index.len() < 50000 && rel.as_os_str().len() <= 512 {
                    probe.index.insert(rel.to_owned(), meta.len());
                } else {
                    probe.incomplete = true;
                }
            }
        }
        if !probe.operable || path.parent() != Some(&probe.folder) {
            return;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            return;
        };
        if file_rule(&item.path, name).is_none() {
            return;
        }
        let Some(stamp) = Stamp::read(meta) else {
            return;
        };
        probe.newest = probe.newest.max(seconds);
        if now().saturating_sub(stamp.seconds) < AGE {
            return;
        }
        if item.candidates.len() >= LIMIT {
            probe.incomplete = true;
            return;
        }
        item.candidates.push(Candidate {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.to_string(),
            size,
            modified: stamp.seconds,
            suggestion: None,
            stamp,
        });
    }

    pub fn finish(mut self, errors: u64, tasks: Option<&[Task]>) -> Vec<Insight> {
        let comparison = self
            .probes
            .iter()
            .find(|p| p.item.path == BACKUP)
            .and_then(|a| {
                let b = self.probes.iter().find(|p| p.item.path == IDE)?;
                if a.incomplete || b.incomplete || errors > 0 || b.index.is_empty() {
                    return Some("比对范围不完整，不判断相似度。".to_string());
                }
                let matched = a
                    .index
                    .iter()
                    .filter(|(path, size)| b.index.get(*path) == Some(*size))
                    .count();
                Some(format!(
                    "备份 {} 个文件，IDE {} 个；其中 {matched} 个相对路径及长度相同。",
                    a.index.len(),
                    b.index.len()
                ))
            });
        let mut result = Vec::new();
        for mut p in self.probes.drain(..).filter(|p| p.item.files > 0) {
            let item = &mut p.item;
            if item.path == BACKUP {
                if let Some(text) = &comparison {
                    item.note = format!("{text} {}", item.note);
                }
            }
            item.candidates.retain(|c| Some(c.modified) < p.newest);
            item.candidates.sort_by_key(|c| c.modified);
            item.blocked = if !p.operable {
                Some("默认保护")
            } else if errors > 0 || p.incomplete {
                Some("统计不完整或超过 300 项")
            } else if item.candidates.is_empty() {
                Some("无符合条件的文件")
            } else {
                process_lock(&item.app, tasks)
            };
            if item.blocked.is_none() {
                let at = now();
                for file in &mut item.candidates {
                    file.suggestion = suggestion(
                        &item.path,
                        &file.name,
                        at.saturating_sub(file.modified),
                        file.size,
                    );
                }
            }
            result.push(p.item);
        }
        result
    }
}

// 相对路径与文件长度仅用于本轮交叉比对。多个工具中的相同条目只输出匹配数。
#[derive(Default)]
pub struct Overlap {
    first: HashMap<(&'static str, PathBuf, u64), String>,
    hits: HashMap<(String, String), usize>,
}

impl Overlap {
    fn observe(&mut self, probe: &Probe, path: &Path, len: u64) {
        let item = &probe.item;
        if !matches!(item.kind, "技能与插件" | "模型") || len == 0 || self.first.len() >= 50000
        {
            return;
        }
        let Ok(relative) = path.strip_prefix(&probe.folder) else {
            return;
        };
        if relative.as_os_str().len() > 256 {
            return;
        }
        let first = self
            .first
            .entry((item.kind, relative.to_owned(), len))
            .or_insert_with(|| item.path.clone());
        if first != &item.path {
            *self
                .hits
                .entry((first.clone(), item.path.clone()))
                .or_default() += 1;
        }
    }

    pub fn annotate(self, items: &mut [Insight]) {
        for ((a, b), count) in self.hits {
            for item in items.iter_mut().filter(|i| i.path == a || i.path == b) {
                let peer = if item.path == a { &b } else { &a };
                item.note.push_str(&format!(
                    " 与 ~/{peer} 有 {count} 个同路径、同长度文件，未验证内容。"
                ));
            }
        }
    }
}
