use crate::{
    activity::{self, Task},
    insights::{file_rule, now, process_lock, Stamp, AGE},
    scan::{checked_dir, Snapshot},
    Session,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use uuid::Uuid;

const BATCH: usize = 100;
const VAULT: &str = ".dotpilot/recovery";
const CHANGED: &str = "文件已变化、不可访问或存在链接，已跳过";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Clean,
    Delete,
    Move,
    Restore,
    Purge,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Clean => "清理到隔离区",
            Self::Delete => "删除到隔离区",
            Self::Move => "移动",
            Self::Restore => "恢复原位",
            Self::Purge => "永久删除",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Receipt {
    pub id: String,
    pub action: Action,
    pub time: u64,
    pub dir: String,
    pub name: String,
    pub destination: Option<PathBuf>,
    pub stamp: Stamp,
}

#[derive(Serialize)]
pub struct Record {
    pub id: String,
    pub source: String,
    pub location: String,
    pub size: u64,
    pub time: u64,
    pub action: Action,
    pub status: &'static str,
}

#[derive(Serialize, Default)]
pub struct Outcome {
    pub success: usize,
    pub failures: Vec<String>,
}

fn fail(reason: impl ToString) -> String {
    reason.to_string()
}

fn private_dir(path: &Path) -> Result<(), String> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(path)
        .map_err(|_| fail("无法新建私有隔离目录"))
}

fn create(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|_| fail("写入恢复记录失败"))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| fail("恢复记录未能落盘"))
}

fn validate_file(path: &Path, stamp: &Stamp) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|_| fail(CHANGED))?;
    if Stamp::read(&meta).as_ref() != Some(stamp) {
        return Err(fail(CHANGED));
    }
    Ok(())
}

// 各平台都使用同卷、不覆盖的原子改名；禁止使用可能覆盖目标的普通 rename。
#[cfg(unix)]
fn transfer(from: &Path, to: &Path) -> Result<(), String> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let src = CString::new(from.as_os_str().as_bytes()).map_err(fail)?;
    let dst = CString::new(to.as_os_str().as_bytes()).map_err(fail)?;
    // SAFETY: 两个路径由本地 CString 持有；系统调用不会保存指针。
    #[cfg(target_os = "macos")]
    let result = unsafe { libc::renamex_np(src.as_ptr(), dst.as_ptr(), libc::RENAME_EXCL) };
    #[cfg(target_os = "linux")]
    let result = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            src.as_ptr(),
            libc::AT_FDCWD,
            dst.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if result != 0 {
        return Err(format!(
            "移动失败（不覆盖、仅同卷）：{}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn transfer(from: &Path, to: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let src: Vec<_> = from.as_os_str().encode_wide().chain([0]).collect();
    let dst: Vec<_> = to.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: 以零结尾的缓冲区在调用期间有效；不启用覆盖和跨卷复制。
    if unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), 0) } == 0 {
        return Err(format!(
            "移动失败（不覆盖、仅同卷）：{}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

fn slot(home: &Path, id: &str) -> Result<PathBuf, String> {
    if !Uuid::parse_str(id).is_ok_and(|v| v.to_string() == id) {
        return Err(fail("无效的记录编号"));
    }
    checked_dir(home, &format!("{VAULT}/{id}")).ok_or_else(|| fail("隔离路径不可用"))
}

fn load(home: &Path, id: &str) -> Result<Receipt, String> {
    let manifest = slot(home, id)?.join("receipt.json");
    let meta = fs::symlink_metadata(&manifest).map_err(fail)?;
    if Stamp::read(&meta).is_none() || meta.len() > 16384 {
        return Err(fail("恢复记录异常"));
    }
    let entry: Receipt =
        serde_json::from_slice(&fs::read(manifest).map_err(fail)?).map_err(fail)?;
    if entry.id != id
        || file_rule(&entry.dir, &entry.name).is_none()
        || !matches!(entry.action, Action::Move | Action::Clean | Action::Delete)
        || (entry.action == Action::Move) != entry.destination.is_some()
    {
        return Err(fail("恢复记录校验失败"));
    }
    Ok(entry)
}

impl Receipt {
    fn source(&self) -> String {
        format!("{}/{}", self.dir, self.name)
    }

    fn payload(&self, folder: &Path) -> PathBuf {
        match &self.destination {
            Some(dir) => dir.join(&self.name),
            None => folder.join("payload"),
        }
    }

    fn status(&self, folder: &Path) -> &'static str {
        if folder.join("restored").exists() {
            return "已恢复";
        }
        if folder.join("purged").exists() {
            return "已永久删除";
        }
        if folder.join("failed").exists() {
            return "未执行";
        }
        if validate_file(&self.payload(folder), &self.stamp).is_err() {
            return "需核实";
        }
        if self.destination.is_some() {
            "已移动"
        } else {
            "已隔离"
        }
    }

    fn store(&self, home: &Path) -> Result<PathBuf, String> {
        for rel in [".dotpilot", VAULT] {
            if checked_dir(home, rel).is_none() {
                private_dir(&home.join(rel))?;
            }
            let path = checked_dir(home, rel).ok_or("隔离目录无效")?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                let meta = fs::symlink_metadata(path).map_err(fail)?;
                if meta.mode() & 0o077 != 0 || meta.uid() != fs::metadata(home).map_err(fail)?.uid()
                {
                    return Err(fail("隔离目录权限或所有者异常"));
                }
            }
            #[cfg(windows)]
            let _ = path;
        }
        private_dir(&home.join(VAULT).join(&self.id))?;
        let folder = slot(home, &self.id)?;
        // 先持久化恢复凭据，再移动源文件。异常退出后仍能从目标位置核对。
        create(
            &folder.join("receipt.json"),
            &serde_json::to_vec(self).map_err(fail)?,
        )?;
        Ok(folder)
    }

    fn apply(
        &self,
        home: &Path,
        action: Action,
        tasks: &[Task],
        protected: &HashSet<String>,
    ) -> Result<(), String> {
        let (owner, _) = file_rule(&self.dir, &self.name).ok_or("目标不在可操作范围内")?;
        if action != Action::Restore
            && protected
                .iter()
                .any(|p| self.dir == *p || self.dir.starts_with(&format!("{p}/")))
        {
            return Err(fail("此路径已加入保护名单"));
        }
        if let Some(reason) = process_lock(owner, Some(tasks)) {
            return Err(fail(reason));
        }
        if let Some(dest) = &self.destination {
            if !dest.is_absolute()
                || dest.canonicalize().ok().as_ref() != Some(dest)
                || dest.starts_with(home.join(".dotpilot"))
            {
                return Err(fail("移动目录不可用或已被替换"));
            }
        }
        if matches!(action, Action::Restore | Action::Purge) {
            let folder = slot(home, &self.id)?;
            if !matches!(self.status(&folder), "已移动" | "已隔离") {
                return Err(fail(CHANGED));
            }
            let payload = self.payload(&folder);
            if action == Action::Purge {
                // 永久删除只允许本应用私有隔离槽内的单个原始文件。
                if self.destination.is_some() || payload != folder.join("payload") {
                    return Err(fail("不允许永久删除外部文件"));
                }
                validate_file(&payload, &self.stamp)?;
                fs::remove_file(&payload).map_err(fail)?;
                create(&folder.join("purged"), b"")?;
            } else {
                let target = checked_dir(home, &self.dir)
                    .ok_or("原目录不可用，保留恢复记录")?
                    .join(&self.name);
                validate_file(&payload, &self.stamp)?;
                transfer(&payload, &target)?;
                create(&folder.join("restored"), b"")?;
            }
            return Ok(());
        }
        if self.action != action
            || (action == Action::Move) != self.destination.is_some()
            || now().saturating_sub(self.stamp.seconds) < AGE
        {
            return Err(fail("操作类型或文件年龄不匹配"));
        }
        let dir = checked_dir(home, &self.dir).ok_or(CHANGED)?;
        let source = dir.join(&self.name);
        validate_file(&source, &self.stamp)?;
        // 最新一份必须实际存在，避免扫描后其他文件消失造成误判。
        let mut newer = false;
        for entry in fs::read_dir(&dir).map_err(fail)? {
            let entry = entry.map_err(fail)?;
            if file_rule(&self.dir, &entry.file_name().to_string_lossy()).is_some()
                && Stamp::read(&entry.metadata().map_err(fail)?)
                    .is_some_and(|s| s.seconds > self.stamp.seconds)
            {
                newer = true;
                break;
            }
        }
        if !newer {
            return Err(fail("保留最新文件"));
        }
        let folder = self.store(home)?;
        let payload = self.payload(&folder);
        let result = validate_file(&source, &self.stamp).and_then(|_| transfer(&source, &payload));
        if result.is_err() {
            let _ = create(&folder.join("failed"), b"");
        }
        result
    }
}

pub fn records(home: &Path) -> Result<Vec<Record>, String> {
    let Some(base) = checked_dir(home, VAULT) else {
        if !matches!(home.join(VAULT).try_exists(), Ok(false)) {
            return Err(fail("恢复目录受限或为链接，请检查路径和权限。"));
        }
        return Ok(Vec::new());
    };
    let mut list = Vec::new();
    for item in fs::read_dir(base).map_err(fail)? {
        let item = item.map_err(fail)?;
        let id = item.file_name().to_string_lossy().into_owned();
        let Ok(entry) = load(home, &id) else { continue };
        let folder = item.path();
        list.push(Record {
            id,
            source: entry.source(),
            action: entry.action,
            size: entry.stamp.len,
            time: entry.time,
            status: entry.status(&folder),
            location: entry.payload(&folder).display().to_string(),
        });
    }
    list.sort_by_key(|r| std::cmp::Reverse(r.time));
    Ok(list)
}

pub fn from_scan(
    snap: &Snapshot,
    id: &str,
    action: Action,
    destination: Option<PathBuf>,
) -> Result<Receipt, String> {
    for item in &snap.insights {
        if let Some(file) = item.candidates.iter().find(|c| c.id == id) {
            if let Some(reason) = item.blocked {
                return Err(fail(reason));
            }
            return Ok(Receipt {
                id: Uuid::new_v4().to_string(),
                dir: item.path.clone(),
                name: file.name.clone(),
                stamp: file.stamp.clone(),
                action,
                time: now(),
                destination,
            });
        }
    }
    Err(fail("候选文件已过期，请重新扫描"))
}

#[tauri::command]
pub async fn recovery_records(app: AppHandle) -> Result<Vec<Record>, String> {
    let home = crate::home(&app)?;
    tauri::async_runtime::spawn_blocking(move || records(&home))
        .await
        .map_err(fail)?
}

#[tauri::command]
pub fn protect(state: tauri::State<Session>, paths: Vec<String>) -> Result<(), String> {
    *state.protected.lock().map_err(fail)? = paths.into_iter().collect();
    Ok(())
}

// 不可逆操作需手动确认实际数量，前端筛选或选择变化后不能沿用旧确认词。
fn validate_selection(action: Action, ids: &[String], confirmation: &str) -> Result<(), String> {
    if ids.is_empty() || ids.len() > BATCH || ids.iter().collect::<HashSet<_>>().len() != ids.len()
    {
        return Err(fail("请一次选择 1 至 100 个不同的文件"));
    }
    if action == Action::Purge {
        let expected = if ids.len() == 1 {
            String::from("永久删除")
        } else {
            format!("永久删除 {} 项", ids.len())
        };
        if confirmation != expected {
            return Err(fail("永久删除确认词与选择数量不匹配"));
        }
    }
    Ok(())
}

// 仅本轮后端建议的 ID 可进入分批清理，不接受前端提供的路径或建议结论。
fn validate_suggestions(snapshot: &Snapshot, ids: &[String]) -> Result<(), String> {
    let mut allowed: HashSet<_> = snapshot
        .insights
        .iter()
        .filter(|item| item.blocked.is_none())
        .flat_map(|item| item.candidates.iter())
        .filter(|file| file.suggestion.is_some())
        .map(|file| file.id.as_str())
        .collect();
    if ids.is_empty() || ids.iter().any(|id| !allowed.remove(id.as_str())) {
        return Err(fail("建议项失效、重复或包含非建议文件，请重新扫描"));
    }
    Ok(())
}

#[tauri::command]
pub async fn file_action(
    app: AppHandle,
    action: Action,
    ids: Vec<String>,
    confirmation: String,
    suggested: Option<bool>,
) -> Result<Option<Outcome>, String> {
    let suggested = suggested.unwrap_or(false);
    if !suggested {
        validate_selection(action, &ids, &confirmation)?;
    } else if action != Action::Clean || ids.is_empty() {
        return Err(fail("建议项只允许清理到隔离区"));
    }
    let home = crate::home(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Session>();
        let _exclusive = state.changing.try_lock().map_err(|_| "已有操作正在执行")?;
        // changing 持有到全部批次结束，禁止扫描和文件操作交叉执行。
        if state.running.lock().map_err(fail)?.is_some() {
            return Err(fail("扫描进行中，请稍后重试"));
        }
        let destination = if action == Action::Move {
            let Some(dir) = app
                .dialog()
                .file()
                .set_title("选择同一磁盘上的目标文件夹")
                .blocking_pick_folder()
            else {
                return Ok(None);
            };
            let dir = dir
                .into_path()
                .map_err(fail)?
                .canonicalize()
                .map_err(fail)?;
            if dir.strip_prefix(&home).is_ok_and(|p| {
                p.components()
                    .any(|s| s.as_os_str().to_string_lossy().starts_with('.'))
            }) {
                return Err(fail("请勿将文件移入隐藏目录"));
            }
            Some(dir)
        } else {
            None
        };
        let latest = state.latest.lock().map_err(fail)?;
        if suggested {
            validate_suggestions(latest.as_ref().ok_or("请先扫描")?, &ids)?;
        }
        let mut list = Vec::new();
        for id in ids {
            let record = if matches!(action, Action::Restore | Action::Purge) {
                load(&home, &id)?
            } else {
                from_scan(
                    latest.as_ref().ok_or("请先扫描")?,
                    &id,
                    action,
                    destination.clone(),
                )?
            };
            // 不允许将已移至外部的文件混入永久删除批次。
            if action == Action::Purge && record.destination.is_some() {
                return Err(fail("仅允许永久删除隔离副本"));
            }
            list.push(record);
        }
        drop(latest);
        let impact = match action {
            Action::Purge => "仅删除选中的隔离副本，操作不可撤销。".to_string(),
            Action::Restore => "恢复到原目录，不覆盖现有文件。".to_string(),
            Action::Move => format!(
                "移动至 {}，原路径将不再保留文件。",
                destination.as_ref().unwrap().display()
            ),
            _ => "移入 DotPilot 隔离区，原路径将不再保留文件。可在恢复中心撤销，暂不释放磁盘空间。"
                .to_string(),
        };
        let mut result = Outcome::default();
        let batches = list.len().div_ceil(BATCH);
        for (index, batch) in list.chunks(BATCH).enumerate() {
            let paths = batch
                .iter()
                .take(4)
                .map(|r| match &r.destination {
                    Some(dir) if action == Action::Restore => {
                        format!("{} → ~/{}", dir.join(&r.name).display(), r.source())
                    }
                    _ => format!("~/{}", r.source()),
                })
                .collect::<Vec<_>>()
                .join("\n");
            let title = if suggested {
                format!("建议清理 · 第 {} / {} 批", index + 1, batches)
            } else {
                action.label().to_string()
            };
            let prompt = format!(
                "{} · 共 {} 项\n{}{}\n\n{}\n请确认文件未挂载、未被使用。",
                title,
                batch.len(),
                paths,
                if batch.len() > 4 { "\n…" } else { "" },
                impact
            );
            if !app
                .dialog()
                .message(prompt)
                .title("DotPilot · 确认文件操作")
                .kind(MessageDialogKind::Warning)
                .buttons(MessageDialogButtons::OkCancel)
                .blocking_show()
            {
                if index == 0 {
                    return Ok(None);
                }
                // 取消后续批次时也要报告前面已完成的操作。
                result.failures.extend(
                    list[index * BATCH..]
                        .iter()
                        .map(|r| format!("{}：已取消", r.name)),
                );
                break;
            }
            let protected = state.protected.lock().map_err(fail)?.clone();
            let tasks = match activity::sample() {
                Ok(tasks) => tasks,
                Err(reason) => {
                    result.failures.extend(
                        list[index * BATCH..]
                            .iter()
                            .map(|r| format!("{}：{reason}", r.name)),
                    );
                    break;
                }
            };
            for entry in batch {
                match entry.apply(&home, action, &tasks, &protected) {
                    Ok(()) => result.success += 1,
                    Err(e) => result.failures.push(format!("{}：{e}", entry.name)),
                }
            }
        }
        // 一轮操作后作废候选 ID，防止恢复后重放旧请求。
        if let Some(snapshot) = state.latest.lock().map_err(fail)?.as_mut() {
            for insight in &mut snapshot.insights {
                insight.candidates.clear();
                insight.blocked = Some("请重新扫描");
            }
        }
        Ok(Some(result))
    })
    .await
    .map_err(fail)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    fn fixture(name: &str, action: Action) -> (Fixture, Receipt, PathBuf) {
        let home = Fixture::new(name);
        let dir = ".codex-session-delete/updates";
        let path = home.0.join(dir);
        fs::create_dir_all(&path).unwrap();
        let source = path.join("old.dmg");
        fs::write(&source, b"sample").unwrap();
        let past = std::time::SystemTime::now() - std::time::Duration::from_secs(AGE + 3600);
        fs::File::options()
            .write(true)
            .open(&source)
            .unwrap()
            .set_modified(past)
            .unwrap();
        fs::write(path.join("current.dmg"), b"recent").unwrap();
        let mut result = crate::scan::scan(
            &home.0,
            false,
            &std::sync::atomic::AtomicBool::new(false),
            &|_| {},
        )
        .unwrap();
        // 测试不依赖宿主机上是否运行同名应用。
        let item = &mut result.insights[0];
        item.blocked = None;
        assert_eq!(item.candidates.len(), 1);
        let id = item.candidates[0].id.clone();
        assert!(from_scan(&result, "unknown", action, None).is_err());
        let dst = if action == Action::Move {
            let out = home.0.join("output");
            fs::create_dir(&out).unwrap();
            Some(out.canonicalize().unwrap())
        } else {
            None
        };
        let entry = from_scan(&result, &id, action, dst).unwrap();
        (home, entry, source)
    }

    #[test]
    fn suggestions_require_fresh_distinct_ids() {
        let (home, _, _) = fixture("manual-only", Action::Clean);
        let mut snap = crate::scan::scan(
            &home.0,
            false,
            &std::sync::atomic::AtomicBool::new(false),
            &|_| {},
        )
        .unwrap();
        let id = snap.insights[0].candidates[0].id.clone();
        assert!(validate_suggestions(&snap, std::slice::from_ref(&id)).is_err());
        snap.insights[0].blocked = None;
        snap.insights[0].candidates[0].suggestion = Some("模拟符合条件");
        assert!(validate_suggestions(&snap, std::slice::from_ref(&id)).is_ok());
        assert!(validate_suggestions(&snap, &[id.clone(), id.clone()]).is_err());
        snap.insights[0].blocked = Some("运行中");
        assert!(validate_suggestions(&snap, &[id]).is_err());
    }

    #[test]
    fn quarantine_survives_restart_and_conflict() {
        let (home, entry, source) = fixture("restore", Action::Clean);
        let deny = HashSet::new();
        entry.apply(&home.0, Action::Clean, &[], &deny).unwrap();
        assert!(!source.exists());
        assert_eq!(records(&home.0).unwrap()[0].status, "已隔离");
        let stored = load(&home.0, &entry.id).unwrap();
        fs::write(&source, b"new").unwrap();
        assert!(stored.apply(&home.0, Action::Restore, &[], &deny).is_err());
        assert_eq!(fs::read(&source).unwrap(), b"new");
        fs::rename(&source, home.0.join("new")).unwrap();
        stored.apply(&home.0, Action::Restore, &[], &deny).unwrap();
        assert_eq!(fs::read(&source).unwrap(), b"sample");
        assert!(stored.apply(&home.0, Action::Restore, &[], &deny).is_err());
        assert_eq!(records(&home.0).unwrap()[0].status, "已恢复");
    }

    #[test]
    fn delete_then_purge_only_private_payload() {
        let (home, entry, source) = fixture("purge", Action::Delete);
        let deny = HashSet::new();
        entry.apply(&home.0, Action::Delete, &[], &deny).unwrap();
        fs::write(&source, b"replacement").unwrap();
        entry.apply(&home.0, Action::Purge, &[], &deny).unwrap();
        assert_eq!(records(&home.0).unwrap()[0].status, "已永久删除");
        assert_eq!(fs::read(&source).unwrap(), b"replacement");
        assert!(entry.apply(&home.0, Action::Restore, &[], &deny).is_err());
        assert!(load(&home.0, "../other").is_err());
    }

    #[test]
    fn move_is_reversible_but_never_purgeable() {
        let (home, entry, source) = fixture("move", Action::Move);
        let deny = HashSet::new();
        entry.apply(&home.0, Action::Move, &[], &deny).unwrap();
        assert!(!source.exists());
        assert!(entry.apply(&home.0, Action::Purge, &[], &deny).is_err());
        entry.apply(&home.0, Action::Restore, &[], &deny).unwrap();
        assert_eq!(fs::read(source).unwrap(), b"sample");
    }

    #[test]
    fn stale_or_protected_selection_fails_closed() {
        let (home, entry, source) = fixture("stale", Action::Delete);
        let protected = HashSet::from([".codex-session-delete".to_string()]);
        assert!(entry
            .apply(&home.0, Action::Delete, &[], &protected)
            .is_err());
        let tasks = [Task {
            pid: 1,
            started: 1,
            app: "Codex 会话管理工具",
            name: "test".into(),
            memory: 0,
            service: false,
            detached: false,
        }];
        assert!(entry
            .apply(&home.0, Action::Delete, &tasks, &HashSet::new())
            .is_err());
        fs::write(&source, b"modified").unwrap();
        assert!(entry
            .apply(&home.0, Action::Delete, &[], &HashSet::new())
            .is_err());
        assert_eq!(fs::read(source).unwrap(), b"modified");
        assert!(file_rule(".ssh", "key.log").is_none());
        assert!(file_rule(".npm/_logs", "../../secret.log").is_none());
        assert!(file_rule(".codex/sessions", "sample.log").is_none());
        assert!(records(&home.0).unwrap().is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn link_substitution_is_blocked() {
        use std::os::unix::fs::symlink;
        let (home, entry, source) = fixture("substitute", Action::Clean);
        let original = home.0.join("other");
        fs::rename(&source, &original).unwrap();
        symlink(&original, &source).unwrap();
        assert!(entry
            .apply(&home.0, Action::Clean, &[], &HashSet::new())
            .is_err());
        assert_eq!(fs::read(original).unwrap(), b"sample");
    }
}

#[test]
fn batch_requires_distinct_ids_and_exact_count() {
    let ids = vec![String::from("a"), String::from("b")];
    assert!(validate_selection(Action::Purge, &ids, "永久删除").is_err());
    assert!(validate_selection(Action::Purge, &ids, "永久删除 3 项").is_err());
    assert!(validate_selection(Action::Purge, &ids, "永久删除 2 项").is_ok());
    assert!(validate_selection(Action::Purge, &ids[..1], "永久删除").is_ok());
    assert!(validate_selection(Action::Restore, &[ids[0].clone(), ids[0].clone()], "").is_err());
    assert!(validate_selection(Action::Restore, &[], "").is_err());
    let many: Vec<_> = (0..101).map(|i| i.to_string()).collect();
    assert!(validate_selection(Action::Restore, &many, "").is_err());
}
