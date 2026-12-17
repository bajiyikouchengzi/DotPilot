use serde::Serialize;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Clone, Debug, Serialize)]
pub struct Task {
    pub pid: u32,
    pub started: u64,
    pub name: String,
    pub app: &'static str,
    pub memory: u64,
    pub service: bool,
    pub detached: bool,
}

fn identify(name: &str) -> Option<&'static str> {
    let n = name.trim_end_matches(".exe");
    if n == "mcp" || n.starts_with("mcp-") || n.ends_with("-mcp") || n.contains("mcp-server") {
        return Some("MCP");
    }
    Some(match n.split(" helper").next()? {
        "codex" | "codex-cli" | "codex-app-server" => "Codex",
        "claude" | "claude code" => "Claude",
        "gemini" | "antigravity" | "agy" => "Antigravity",
        "qoder" | "qodercli" => "Qoder",
        "cursor" | "cursor-agent" => "Cursor",
        "ollama" | "ollama app" => "Ollama",
        "grok" | "grok bot" => "Grok",
        "lm studio" | "lm-studio" | "lms" => "LM Studio",
        "opencode" => "OpenCode",
        "windsurf" => "Windsurf",
        "codex-session-delete" | "codex session delete" | "codex-session-d" => "Codex 会话管理工具",
        "npm" | "npm-cli" | "npx" => "npm",
        "uv" | "uvx" => "uv",
        _ => return None,
    })
}

// 不请求进程命令行、环境变量、工作目录或打开的文件列表。
pub fn sample() -> Result<Vec<Task>, String> {
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_memory().without_tasks(),
    );
    if system.processes().is_empty() {
        return Err("系统未返回进程信息，文件操作已暂停。".into());
    }
    let mut tasks = Vec::new();
    for (pid, process) in system.processes() {
        let name = process.name().to_string_lossy();
        let Some(app) = identify(&name.to_lowercase()) else {
            continue;
        };
        let detached = process
            .parent()
            .is_some_and(|p| p.as_u32() == 1 || !system.processes().contains_key(&p));
        tasks.push(Task {
            pid: pid.as_u32(),
            started: process.start_time(),
            name: name.into_owned(),
            app,
            memory: process.memory(),
            service: app == "MCP",
            detached,
        });
    }
    tasks.sort_by_key(|task| std::cmp::Reverse(task.memory));
    Ok(tasks)
}

#[tauri::command]
pub async fn activity() -> Result<Vec<Task>, String> {
    tauri::async_runtime::spawn_blocking(sample)
        .await
        .map_err(|_| "进程采样失败")?
}

#[test]
fn names_are_conservative() {
    assert_eq!(identify("claude helper (renderer)"), Some("Claude"));
    assert_eq!(identify("mcp-server-filesystem.exe"), Some("MCP"));
    assert_eq!(identify("node"), None);
}
