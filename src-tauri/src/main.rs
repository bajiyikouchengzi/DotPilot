#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod activity;
mod insights;
mod report;
mod rules;
mod scan;
mod tree;
mod vault;
mod volume;

use scan::Snapshot;
use std::{
    path::PathBuf,
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
struct Session {
    running: Mutex<Option<Arc<AtomicBool>>>,
    latest: Mutex<Option<Snapshot>>,
    protected: Mutex<std::collections::HashSet<String>>,
    changing: Mutex<()>,
}

fn home(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .home_dir()
        .map_err(|_| "无法定位用户主目录".to_string())
}

#[tauri::command]
async fn start_scan(
    app: AppHandle,
    state: State<'_, Session>,
    extended: bool,
) -> Result<Snapshot, String> {
    let root = home(&app)?;
    let stop = Arc::new(AtomicBool::new(false));
    {
        let _guard = state.changing.try_lock().map_err(|_| "文件操作进行中")?;
        let mut active = state.running.lock().map_err(|_| "状态异常")?;
        if active.is_some() {
            return Err("已有扫描正在进行".into());
        }
        *active = Some(stop.clone());
    }
    let task = tauri::async_runtime::spawn_blocking(move || {
        scan::scan(&root, extended, &stop, &|event| {
            let _ = app.emit("scan-progress", event);
        })
    })
    .await;
    let mut running = state.running.lock().map_err(|_| "状态异常")?;
    *running = None;
    let result = task.map_err(|_| "扫描任务中断")??;
    *state.latest.lock().map_err(|_| "状态异常")? = Some(result.clone());
    Ok(result)
}

#[tauri::command]
fn cancel_scan(state: State<Session>) -> Result<(), String> {
    if let Some(stop) = state.running.lock().map_err(|_| "状态异常")?.as_ref() {
        stop.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
async fn export_report(app: AppHandle, state: State<'_, Session>) -> Result<bool, String> {
    let mut snapshot = state
        .latest
        .lock()
        .map_err(|_| "状态异常")?
        .clone()
        .ok_or("请先完成扫描")?;
    {
        let protected = state.protected.lock().map_err(|_| "保护状态不可用")?;
        for item in &mut snapshot.insights {
            if protected
                .iter()
                .any(|root| item.path == *root || item.path.starts_with(&format!("{root}/")))
            {
                item.blocked = Some("自定义保护");
            }
        }
    }
    tauri::async_runtime::spawn_blocking(move || {
        let path = app
            .dialog()
            .file()
            .set_title("导出本地报告 · 请使用新文件名")
            .add_filter("HTML", &["html"])
            .set_file_name(format!("DotPilot-{}.html", snapshot.at))
            .blocking_save_file();
        let Some(path) = path else { return Ok(false) };
        let file = path.into_path().map_err(|_| "请选择本地路径")?;
        report::save(&file, &snapshot)?;
        Ok(true)
    })
    .await
    .map_err(|_| "导出失败")?
}

#[tauri::command]
fn reveal(app: AppHandle, state: State<Session>, path: String) -> Result<(), String> {
    // 只允许定位最新扫描列出的目录；不接受任意文件、网址或 shell 命令。
    let latest = state.latest.lock().map_err(|_| "状态异常")?;
    if !latest.as_ref().is_some_and(|s| {
        s.tree.find(&path).is_some()
            || s.rows.iter().any(|row| row.path == path)
            || s.insights.iter().any(|i| i.path == path)
    }) {
        return Err("请先重新扫描此目录".into());
    }
    let dir = scan::checked_dir(&home(&app)?, &path).ok_or("目录已变更或不可访问")?;
    #[cfg(target_os = "macos")]
    let launch = Command::new("/usr/bin/open").arg("-R").arg(dir).spawn();
    #[cfg(target_os = "linux")]
    let launch = Command::new("xdg-open").arg(dir).spawn();
    #[cfg(windows)]
    let launch = Command::new("explorer.exe").arg(dir).spawn();
    let mut child = launch.map_err(|_| "文件管理器启动失败")?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .manage(Session::default())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            vault::file_action,
            vault::protect,
            vault::recovery_records,
            activity::activity,
            tree::directory_children,
            tree::maintenance_children,
            start_scan,
            cancel_scan,
            reveal,
            export_report
        ])
        .run(tauri::generate_context!())
        .expect("启动 DotPilot 失败");
}

#[cfg(test)]
mod tests;
