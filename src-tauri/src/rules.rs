use serde::Serialize;

pub const AI: &str = "AI 工具";
const DEV: &str = "开发环境";
const SHARED: &str = "共享数据";
pub const SYSTEM: &str = "系统与凭据";
const OTHER: &str = "其他应用";
const KEEP: &str = "重点保护";
const MANAGED: &str = "应用管理";
const MIXED: &str = "分类查看";

#[derive(Serialize, Debug, Clone)]
pub struct Rule {
    pub owner: &'static str,
    pub category: &'static str,
    pub policy: &'static str,
    pub note: &'static str,
}

// 平台应用数据只匹配白名单，避免遍历其他应用的资料。
pub fn app_owner(name: &str) -> Option<&'static str> {
    Some(match name.to_ascii_lowercase().as_str() {
        "antigravity" => "Antigravity",
        "com.google.antigravity" => "Antigravity",
        "com.google.antigravity.shipit" => "Antigravity",
        "antigravity-ide" => "Antigravity",
        "codex" => "Codex",
        "com.openai.codex" => "Codex",
        "chatgpt" => "ChatGPT",
        "com.openai.chat" => "ChatGPT",
        "claude" => "Claude",
        "claude-3p" => "Claude",
        "com.anthropic.claudefordesktop" => "Claude",
        "com.anthropic.claudefordesktop.shipit" => "Claude",
        "claude-cli-nodejs" => "Claude Code",
        "claudesessionmanager" => "Claude 会话管理工具",
        "qoder" => "Qoder",
        "qoder-updater" => "Qoder",
        "com.qoder.app.stable" => "Qoder",
        "com.qoder.app" => "Qoder",
        "com.qoder.app.shipit" => "Qoder",
        "ollama" => "Ollama",
        "com.electron.ollama" => "Ollama",
        "grok bot" => "Grok Bot",
        "lm studio" => "LM Studio",
        "lm-studio" => "LM Studio",
        "cursor" => "Cursor",
        "cursor-updater" => "Cursor",
        "windsurf" => "Windsurf",
        "opencode" => "OpenCode",
        "ai.opencode.desktop" => "OpenCode",
        "trae" => "Trae",
        "kiro" => "Kiro",
        "github-copilot" => "GitHub Copilot",
        _ => return None,
    })
}

const AI_NOTE: &str = "按目录名推测，可能含智能体配置、插件、模型或个人工作状态。";
const DEV_NOTE: &str = "开发环境、扩展或依赖及其配置。具体用途需结合原工具确认。";
const OTHER_NOTE: &str = "按名称推测，可能包含个人偏好、文档和历史记录。";

pub fn classify(rel: &str) -> Rule {
    let key = rel.to_ascii_lowercase();
    let (owner, category, policy, note) = match key.as_str() {
        ".gemini" => (
            "Gemini / Antigravity",
            AI,
            KEEP,
            "可能包含对话、任务计划、生成图片和迁移备份。名称相近的目录不一定是重复数据。",
        ),
        ".codex" => (
            "Codex",
            AI,
            KEEP,
            "会话、工作树、插件、后台服务与生成内容共用此目录。工作树可能含未提交代码。",
        ),
        ".codex-session-delete" => (
            "Codex 会话管理工具",
            AI,
            MIXED,
            "可能包含更新镜像、迁移记录和历史备份，按名称推测归属。",
        ),
        ".claude" => (
            "Claude Code",
            AI,
            KEEP,
            "包含项目会话、技能、记忆和偏好设置，可能关联正在进行的工作。",
        ),
        ".lmstudio" => (
            "LM Studio",
            AI,
            MANAGED,
            "本地模型、推理后端和共享运行库。不同后端版本可能服务于不同模型。",
        ),
        ".ollama" => (
            "Ollama",
            AI,
            MANAGED,
            "模型清单、模型分层与身份数据。模型也可能存放在自定义位置。",
        ),
        ".grok" => (
            "Grok",
            AI,
            MIXED,
            "会话、工具下载与记忆，下载目录也可能是正在使用的程序。",
        ),
        ".agents" => (
            "Agent 共享技能",
            AI,
            KEEP,
            "多个智能体可能共用技能、指令与工具配置。",
        ),
        ".cursor" => ("Cursor", AI, KEEP, "扩展、Agent 状态和编辑器配置。"),
        ".copilot" => (
            "GitHub Copilot",
            AI,
            KEEP,
            "可能包含身份、偏好设置与会话状态。",
        ),
        ".cache" => (
            "跨应用缓存",
            SHARED,
            MIXED,
            "除了可再生成的缓存，也可能包含浏览器资料、开发工具依赖和运行时。",
        ),
        ".config" => ("应用配置", SHARED, KEEP, "多个工具的偏好、认证与运行状态。"),
        ".local" => (
            "本地程序与数据",
            SHARED,
            KEEP,
            "用户命令、共享库、应用数据与状态。移动会影响程序查找路径。",
        ),
        ".npm" => (
            "npm / npx",
            DEV,
            MIXED,
            "软件包缓存与 npx 执行环境，可能供 MCP 等工具启动或离线使用。",
        ),
        ".pyenv" => (
            "pyenv",
            DEV,
            MANAGED,
            "Python 解释器及环境，项目可能依赖具体版本。",
        ),
        ".nvm" => (
            "Node Version Manager",
            DEV,
            MANAGED,
            "Node.js 多版本解释器与全局命令。",
        ),
        ".sdkman" => ("SDKMAN!", DEV, MANAGED, "Java 等开发工具链和已安装版本。"),
        ".docker" => (
            "Docker",
            DEV,
            KEEP,
            "客户端认证与上下文配置，不代表虚拟机和镜像的全部占用。",
        ),
        ".ssh" => (
            "SSH",
            SYSTEM,
            KEEP,
            "可能存放私钥、主机信任及连接设置，仅统计汇总。",
        ),
        ".kube" => (
            "Kubernetes",
            SYSTEM,
            KEEP,
            "集群连接配置和证书，仅统计汇总。",
        ),
        ".gnupg" => ("GnuPG", SYSTEM, KEEP, "密钥与信任库，仅统计汇总。"),
        ".aws" => ("AWS CLI", SYSTEM, KEEP, "云服务凭据和配置，仅统计汇总。"),
        ".zsh_sessions" => ("终端会话", SYSTEM, KEEP, "命令历史与终端状态，仅统计汇总。"),
        ".trash" => ("废纸篓", SYSTEM, KEEP, "系统管理的已移除项目，仅统计汇总。"),
        ".opencode" => ("OpenCode", AI, KEEP, AI_NOTE),
        ".qoder" => ("Qoder", AI, KEEP, AI_NOTE),
        ".hermes" => ("Hermes", AI, KEEP, AI_NOTE),
        ".grokbot" => ("Grok Bot", AI, KEEP, AI_NOTE),
        ".agently-cli" => ("Agently CLI", AI, KEEP, AI_NOTE),
        ".pi" => ("Pi", AI, KEEP, AI_NOTE),
        ".pi-desktop" => ("Pi Desktop", AI, KEEP, AI_NOTE),
        ".modelscope" => ("ModelScope", AI, KEEP, AI_NOTE),
        ".codemoss" => ("CodeMoss", AI, KEEP, AI_NOTE),
        ".t3" => ("T3", AI, KEEP, AI_NOTE),
        ".windsurf" => ("Windsurf", AI, KEEP, AI_NOTE),
        ".codeium" => ("Codeium", AI, KEEP, AI_NOTE),
        ".continue" => ("Continue", AI, KEEP, AI_NOTE),
        ".openclaw" => ("OpenClaw", AI, KEEP, AI_NOTE),
        ".kiro" => ("Kiro", AI, KEEP, AI_NOTE),
        ".aider" => ("Aider", AI, KEEP, AI_NOTE),
        ".huggingface" => ("Hugging Face", AI, KEEP, AI_NOTE),
        ".anthropic" => ("Anthropic", AI, KEEP, AI_NOTE),
        ".trae" => ("Trae", AI, KEEP, AI_NOTE),
        ".bun" => ("Bun", DEV, MANAGED, DEV_NOTE),
        ".vscode" => ("VS Code", DEV, MANAGED, DEV_NOTE),
        ".vscode-shared" => ("VS Code", DEV, MANAGED, DEV_NOTE),
        ".swiftpm" => ("SwiftPM", DEV, MANAGED, DEV_NOTE),
        ".orbstack" => ("OrbStack", DEV, MANAGED, DEV_NOTE),
        ".subversion" => ("Subversion", DEV, MANAGED, DEV_NOTE),
        ".m2" => ("Maven", DEV, MANAGED, DEV_NOTE),
        ".jrebel" => ("JRebel", DEV, MANAGED, DEV_NOTE),
        ".homebrew" => ("Homebrew", DEV, MANAGED, DEV_NOTE),
        ".rustup" => ("Rustup", DEV, MANAGED, DEV_NOTE),
        ".cargo" => ("Cargo", DEV, MANAGED, DEV_NOTE),
        ".gradle" => ("Gradle", DEV, MANAGED, DEV_NOTE),
        ".conda" => ("Conda", DEV, MANAGED, DEV_NOTE),
        ".pnpm" => ("pnpm", DEV, MANAGED, DEV_NOTE),
        ".yarn" => ("Yarn", DEV, MANAGED, DEV_NOTE),
        ".nuget" => ("NuGet", DEV, MANAGED, DEV_NOTE),
        ".dotnet" => (".NET", DEV, MANAGED, DEV_NOTE),
        ".virtualenvs" => ("Python 虚拟环境", DEV, MANAGED, DEV_NOTE),
        ".android" => ("Android SDK", DEV, MANAGED, DEV_NOTE),
        ".go" => ("Go", DEV, MANAGED, DEV_NOTE),
        ".snipaste" => ("Snipaste", OTHER, KEEP, OTHER_NOTE),
        ".kingsoft" => ("金山办公", OTHER, KEEP, OTHER_NOTE),
        ".pdf-translate" => ("PDF 翻译工具", OTHER, KEEP, OTHER_NOTE),
        ".qmind" => ("QMind", OTHER, KEEP, OTHER_NOTE),
        _ if key.contains('/') => {
            let name = key.rsplit('/').next().unwrap_or_default();
            let owner = app_owner(name).unwrap_or("未确认归属");
            if key.contains("/caches/") || key.contains("/logs/") || name.ends_with("-updater") {
                (
                    owner,
                    AI,
                    MIXED,
                    "应用缓存、日志或更新数据，可能仍在使用。按平台默认路径识别。",
                )
            } else {
                (
                    owner,
                    AI,
                    KEEP,
                    "桌面应用数据，可能包含登录状态、本地数据库、会话与配置。",
                )
            }
        }
        _ => (
            "未确认归属",
            OTHER,
            "待识别",
            "没有匹配到可靠规则。仅凭名称、大小或修改日期不足以确定用途，默认保留。",
        ),
    };
    Rule {
        owner,
        category,
        policy,
        note,
    }
}

// 仅展示规则命中的子目录。项目名称、会话 ID 与散落文件统一汇总。
pub fn detail(parent: &str, name: &str) -> (&'static str, Option<&'static str>) {
    match (parent, name) {
        (".cache", "uv") => ("Python 包与环境缓存", None),
        (".cache", "chrome-devtools-mcp") => ("浏览器资料与缓存", Some("Chrome DevTools MCP")),
        (".cache", "codex-runtimes") => ("运行时依赖", Some("Codex")),
        (".npm", "_cacache") => ("包缓存", None),
        (".npm", "_npx") => ("命令执行环境", None),
        (".lmstudio", "extensions") => ("推理后端与扩展", None),
        (".cache" | ".config" | ".local", _) if app_owner(name).is_some() => {
            ("关联应用数据", app_owner(name))
        }
        (_, "antigravity") => ("会话与生成产物", None),
        (_, "antigravity-backup") => ("疑似迁移备份", None),
        (_, "antigravity-ide") => ("IDE 工作数据", None),
        (_, "sessions" | "archived_sessions" | "conversations") => ("会话记录", None),
        (_, "worktrees") => ("工作树与本地修改", None),
        (_, "plugins" | "skills" | "extensions") => ("扩展或技能", None),
        (_, "backups" | "legacy-migrations") => ("备份与迁移数据", None),
        (_, "updates" | "pending") => ("更新文件", None),
        (_, "packages" | "versions" | "bin") => ("程序与依赖", None),
        (_, "projects" | "brain") => ("项目数据", None),
        (_, "cache" | "Cache" | "Code Cache" | "Cache.noindex") => ("应用缓存", None),
        (_, "logs") => ("日志", None),
        (_, "models") => ("本地模型", None),
        (_, "downloads") => ("下载数据", None),
        (_, "Default" | "Partitions" | "share" | "lib" | "dbhub" | "generated_images") => {
            ("应用资料", None)
        }
        _ => ("", None),
    }
}
