use crate::{report, rules, scan};
use std::{fs, path::PathBuf, sync::atomic::AtomicBool};

pub(crate) struct Fixture(pub(crate) PathBuf);
impl Fixture {
    pub(crate) fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dotpilot-{}-{name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        // 测试仅回收当前进程独占创建的临时样本，生产构建不包含此模块。
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn metadata_only() {
    let root = Fixture::new("scope");
    for sub in [
        ".codex/sessions",
        ".cache/codex-runtimes",
        ".ssh/projects",
        "visible",
        ".unknown",
    ] {
        let dir = root.0.join(sub);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("private-payload"), vec![7u8; 8192]).unwrap();
    }
    fs::write(root.0.join(".profile"), b"ignore").unwrap();
    let result = scan::scan(&root.0, true, &AtomicBool::new(false), &|_| {}).unwrap();
    assert_eq!(result.rows.len(), 4);
    assert_eq!(result.files, 4);
    assert_eq!(
        result.total,
        result.rows.iter().map(|r| r.size).sum::<u64>()
    );
    assert!(result
        .rows
        .iter()
        .find(|r| r.path == ".ssh")
        .unwrap()
        .parts
        .is_empty());
    assert!(!serde_json::to_string(&result)
        .unwrap()
        .contains("private-payload"));
    assert_eq!(rules::classify(".unknown").policy, "待识别");
    assert_eq!(rules::detail(".cache", "codex-runtimes").1, Some("Codex"));
    assert_eq!(
        fs::read(root.0.join(".codex/sessions/private-payload")).unwrap(),
        vec![7u8; 8192]
    );
    assert!(scan::checked_dir(&root.0, "../").is_none());
    assert!(scan::scan(&root.0, false, &AtomicBool::new(true), &|_| {}).is_err());
}

#[cfg(unix)]
#[test]
fn links_and_mount_boundaries() {
    use std::os::unix::fs::{symlink, MetadataExt};
    let root = Fixture::new("links");
    let dir = root.0.join(".cache");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("data");
    fs::write(&file, vec![0u8; 8192]).unwrap();
    fs::hard_link(&file, dir.join("duplicate")).unwrap();
    symlink(&root.0, dir.join("loop")).unwrap();
    symlink(&dir, root.0.join(".redirect")).unwrap();
    let result = scan::scan(&root.0, false, &AtomicBool::new(false), &|_| {}).unwrap();
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.skipped, 2);
    assert_eq!(
        result.total,
        512 * (file.metadata().unwrap().blocks() + dir.metadata().unwrap().blocks())
    );
    assert!(scan::checked_dir(&root.0, ".redirect").is_none());
}

#[test]
fn report_never_overwrites() {
    let root = Fixture::new("report");
    let path = root.0.join("report.html");
    let result = scan::Snapshot::default();
    report::save(&path, &result).unwrap();
    assert!(report::save(&path, &result).is_err());
    assert!(report::save(&root.0.join("report.txt"), &result).is_err());
}

#[test]
fn platform_directories_are_allowlisted() {
    let root = Fixture::new("apps");
    for base in ["Library/Application Support", "AppData/Roaming"] {
        for name in ["Codex", "CodexSomethingElse"] {
            fs::create_dir_all(root.0.join(base).join(name)).unwrap();
        }
    }
    let count = |extended| {
        scan::scan(&root.0, extended, &AtomicBool::new(false), &|_| {})
            .unwrap()
            .rows
            .len()
    };
    assert_eq!(count(false), 0);
    assert_eq!(count(true), if cfg!(target_os = "linux") { 0 } else { 1 });
}

#[test]
#[ignore = "仅在手动验证本机扫描时执行"]
fn local_scan() {
    let home = std::env::home_dir().unwrap();
    let snap = scan::scan(&home, true, &AtomicBool::new(false), &|_| {}).unwrap();
    eprintln!(
        "{} directories, {} files, {} bytes, {} errors, {} skipped, {} ms",
        snap.rows.len(),
        snap.files,
        snap.total,
        snap.errors,
        snap.skipped,
        snap.elapsed
    );
    assert!(snap.total > 0);
    assert!(snap.volume.is_some());
}

#[test]
fn xdg_does_not_double_count() {
    let root = Fixture::new("xdg");
    let base = root.0.join(".local/share/opencode");
    fs::create_dir_all(&base).unwrap();
    fs::write(base.join("data"), vec![9u8; 8192]).unwrap();
    let result = scan::scan(&root.0, true, &AtomicBool::new(false), &|_| {}).unwrap();
    let parts = &result.rows[0].parts;
    assert!(parts.iter().any(|p| p.app == Some("OpenCode")));
    assert!(parts.iter().map(|p| p.size).sum::<u64>() <= result.total);
}

#[test]
fn backup_overlap_uses_metadata_not_content() {
    let f = Fixture::new("overlap");
    for (name, content) in [("antigravity-ide", "abcd"), ("antigravity-backup", "efgh")] {
        let dir = f.0.join(".gemini").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("sensitive-session-id"), content).unwrap();
    }
    let snap = scan::scan(&f.0, false, &AtomicBool::new(false), &|_| {}).unwrap();
    let backup = snap
        .insights
        .iter()
        .find(|item| item.kind == "备份")
        .unwrap();
    assert!(backup.note.contains("1 个相对路径"));
    assert!(backup.blocked.is_some());
    assert!(!serde_json::to_string(&snap)
        .unwrap()
        .contains("sensitive-session-id"));
}

#[test]
fn overlap_only_exports_totals() {
    let f = Fixture::new("cross-agent");
    for tool in [".claude", ".codex"] {
        let dir = f.0.join(tool).join("skills").join("user-skill");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), "test").unwrap();
    }
    let snap = scan::scan(&f.0, false, &AtomicBool::new(false), &|_| {}).unwrap();
    assert!(snap
        .insights
        .iter()
        .all(|item| item.note.contains("1 个同路径")));
    let html = report::html(&snap);
    assert!(html.contains("1 个同路径"));
    assert!(!html.contains("user-skill"));
}

#[test]
fn directory_tree_is_private_paged_and_consistent() {
    let home = Fixture::new("tree");
    let root = home.0.join(".sample");
    fs::create_dir_all(root.join("largest/nested")).unwrap();
    fs::create_dir_all(home.0.join(".ssh/secret")).unwrap();
    fs::write(root.join("direct.txt"), b"test").unwrap();
    fs::write(root.join("largest/nested/private.txt"), vec![3u8; 32768]).unwrap();
    for i in 0..100 {
        fs::create_dir(root.join(format!("empty-{i}"))).unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&root, root.join("loop")).unwrap();
    let snap = scan::scan(&home.0, false, &AtomicBool::new(false), &|_| {}).unwrap();
    let page = |path: &str, offset| crate::tree::page(&snap, snap.at, path, offset);
    let first = page(".sample", 0).unwrap();
    assert_eq!(first.total, 101);
    assert_eq!(first.entries.len(), 100);
    assert_eq!(first.direct_files, 1);
    assert_eq!(page(".sample", 100).unwrap().entries.len(), 1);
    assert_eq!(page(".sample/largest/nested", 0).unwrap().direct_files, 1);
    assert_eq!(page(".sample/largest", 0).unwrap().total, 1);
    assert!(page(".sample/../.ssh", 0).is_err());
    assert!(page(".sample/loop", 0).is_err());
    assert!(page(".ssh", 0).is_err());
    assert!(page(".sample", usize::MAX).is_err());
    assert!(crate::tree::page(&snap, 0, ".sample", 0).is_err());
    let json = serde_json::to_string(&snap.clone()).unwrap();
    assert!(!json.contains("largest"));
    assert!(!json.contains("private.txt"));
    assert!(!report::html(&snap).contains("nested"));
}

#[test]
fn maintenance_preview_is_scoped_and_excludes_actionable_files() {
    let f = Fixture::new("maintenance");
    let dir = f.0.join(".codex-session-delete/updates");
    fs::create_dir_all(dir.join("archive")).unwrap();
    fs::write(dir.join("archive/embedded.dmg"), vec![1; 8192]).unwrap();
    fs::write(dir.join("recent.dmg"), b"new").unwrap();
    let old = dir.join("old.dmg");
    fs::write(&old, b"old").unwrap();
    let cutoff =
        std::time::SystemTime::now() - std::time::Duration::from_secs(crate::insights::AGE + 120);
    fs::File::options()
        .write(true)
        .open(old)
        .unwrap()
        .set_modified(cutoff)
        .unwrap();
    fs::create_dir_all(f.0.join(".gemini/antigravity-backup")).unwrap();
    fs::write(f.0.join(".gemini/antigravity-backup/session"), b"keep").unwrap();
    let snap = scan::scan(&f.0, false, &AtomicBool::new(false), &|_| {}).unwrap();
    let path = ".codex-session-delete/updates";
    let page = crate::tree::preview_page(&snap, snap.at, path, 0).unwrap();
    assert_eq!(page.entries.len(), 2);
    assert!(page
        .entries
        .iter()
        .any(|e| e.directory && e.name == "archive"));
    assert!(page
        .entries
        .iter()
        .any(|e| !e.directory && e.name == "recent.dmg"));
    let group = snap.insights.iter().find(|i| i.path == path).unwrap();
    assert_eq!(group.candidates.len(), 1);
    assert_eq!(
        group.candidates[0].size + page.entries.iter().map(|e| e.size).sum::<u64>(),
        group.size
    );
    assert_eq!(
        crate::tree::preview_page(&snap, snap.at, &format!("{path}/archive"), 0)
            .unwrap()
            .entries[0]
            .name,
        "embedded.dmg"
    );
    assert!(crate::tree::preview_page(&snap, snap.at, ".gemini/antigravity-backup", 0).is_err());
    assert!(crate::tree::preview_page(&snap, 0, path, 0).is_err());
    assert!(!serde_json::to_string(&snap).unwrap().contains("recent.dmg"));
}

#[test]
fn maintenance_preview_pages_do_not_change_totals() {
    let f = Fixture::new("preview-page");
    let path = ".npm/_cacache";
    let dir = f.0.join(path);
    fs::create_dir_all(&dir).unwrap();
    for i in 0..104 {
        fs::write(dir.join(format!("part-{i}")), b"cache").unwrap();
    }
    let snapshot = scan::scan(&f.0, false, &AtomicBool::new(false), &|_| {}).unwrap();
    let first = crate::tree::preview_page(&snapshot, snapshot.at, path, 0).unwrap();
    let last = crate::tree::preview_page(&snapshot, snapshot.at, path, 100).unwrap();
    assert_eq!(first.entries.len(), 100);
    assert!(first.more);
    assert_eq!(last.entries.len(), 4);
    assert!(!last.more);
    assert!(snapshot.insights[0].candidates.is_empty());
    assert_eq!(snapshot.insights[0].files, 104);
}

#[test]
fn suggestions_exclude_installers_new_archives_and_zero_bytes() {
    use crate::insights::{suggestion, AGE};
    assert!(suggestion(".npm/_logs", "old.log", AGE, 1).is_some());
    assert!(suggestion(".npm/_logs", "new.log", AGE - 1, 1).is_none());
    assert!(suggestion(".npm/_logs", "empty.log", AGE, 0).is_none());
    assert!(suggestion(".sdkman/tmp", "old.zip", 3 * AGE, 20).is_some());
    assert!(suggestion(".sdkman/tmp", "recent.zip", 3 * AGE - 1, 20).is_none());
    assert!(suggestion(".codex-session-delete/updates", "app.dmg", 10 * AGE, 50).is_none());
    assert!(suggestion(".ssh", "auth.log", 10 * AGE, 1).is_none());
}

#[test]
fn suggestions_keep_newest_and_do_not_move_files() {
    use crate::insights::{Collector, Overlap, AGE};
    use crate::vault::{from_scan, Action};
    let root = Fixture::new("recommended");
    let dir = root.0.join(".npm/_logs");
    fs::create_dir_all(&dir).unwrap();
    let mut collector = Collector::new(&root.0, ".npm", "npm");
    let mut overlap = Overlap::default();
    for (name, age) in [("older.log", 3 * AGE), ("newest.log", 2 * AGE)] {
        let path = dir.join(name);
        fs::write(&path, b"fixture").unwrap();
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(age))
            .unwrap();
        collector.observe(
            collector.scope(&dir).unwrap(),
            &path,
            &file.metadata().unwrap(),
            7,
            &mut overlap,
        );
    }
    let snapshot = scan::Snapshot {
        insights: collector.finish(0, Some(&[])),
        ..Default::default()
    };
    let candidates = &snapshot.insights[0].candidates;
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].name, "older.log");
    assert!(candidates[0].suggestion.is_some());
    let _entry = from_scan(&snapshot, &candidates[0].id, Action::Clean, None).unwrap();
    assert!(dir.join("newest.log").exists());
    assert!(dir.join("older.log").exists());
}
