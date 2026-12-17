use crate::scan::Snapshot;
use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn html(snapshot: &Snapshot) -> String {
    let mut body = String::from(
        r#"<!doctype html>
<html lang="zh-CN">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<title>DotPilot · 存储分析</title>
<style>
  body { max-width: 1120px; padding: 36px; margin: auto; font: 15px/1.65 system-ui; color: #192642; }
  h1 { color: #265be2; }
  table { border-collapse: collapse; width: 100%; }
  th, td { text-align: left; padding: 12px; border-bottom: 1px solid #dfe6f5; }
  th { background: #eef3fc; }
  td { overflow-wrap: anywhere; }
  tr { break-inside: avoid; }
  small { color: #516584; }
</style>
<h1>DotPilot · 存储分析</h1>"#,
    );
    let scope = if snapshot.extended {
        "点目录及关联应用"
    } else {
        "点目录"
    };
    let basis = if cfg!(windows) {
        "逻辑大小，硬链接可能重复计入"
    } else {
        "按已分配块估计，硬链接去重"
    };
    let _ = write!(body, "<p>{} · {} · {:.2} GiB · {} 个目录 · {} 个文件</p>
        <p>扫描时间戳：{} ms · {} 处访问异常 · {} 项跳过 · {}</p>
        <p>占用不代表可释放容量。归属由路径推测，未读取文件内容。此报告含目录名，请谨慎分享。</p>
        <table><thead><tr><th>目录 / 应用</th><th>大小 (MiB)</th><th>文件数</th><th>分类建议</th><th>用途说明</th></tr></thead><tbody>",
        snapshot.platform,scope,snapshot.total as f64/1048576.,snapshot.rows.len(),snapshot.files,snapshot.at,snapshot.errors,snapshot.skipped,basis);
    for row in &snapshot.rows {
        let size = if row.errors > 0 && row.files == 0 {
            "未统计".to_string()
        } else {
            format!(
                "{:.3}{}",
                row.size as f64 / 1048576.,
                if row.errors > 0 { "（部分）" } else { "" }
            )
        };
        let _ = write!(body, "<tr><td>~/{}<br><small>{} · {}</small></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
          escape(&row.path),row.rule.owner,row.rule.category,size,row.files,row.rule.policy,row.rule.note);
    }
    body.push_str("</tbody></table>");
    if !snapshot.insights.is_empty() {
        body.push_str("<h2>资源与维护预览</h2><p>这里只展示汇总，不包含候选文件名、进程和恢复记录。可复核不表示可以安全删除。</p>
            <table><thead><tr><th>应用与目录</th><th>类型</th><th>占用 (MiB)</th><th>状态</th><th>说明</th></tr></thead><tbody>");
        for item in &snapshot.insights {
            let state = item
                .blocked
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{} 项可复核", item.candidates.len()));
            let _ = write!(
                body,
                "<tr><td>{}<br><small>~/{}</small></td><td>{}</td><td>{:.2}</td><td>{}</td><td>{}</td></tr>",
                escape(&item.app),escape(&item.path),item.kind,item.size as f64 / 1048576.,
                escape(&state),escape(&item.note)
            );
        }
        body.push_str("</tbody></table>");
    }
    body.push_str("</html>");
    body
}

pub fn save(path: &Path, snapshot: &Snapshot) -> Result<(), String> {
    if !path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("html"))
    {
        return Err("请使用 .html 扩展名".into());
    }
    // 只新建用户选定的报告，不截断已有文件，也不覆盖链接目标。
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(path)
        .map_err(|_| "无法新建报告，请选用未占用的文件名和可写位置。")?;
    file.write_all(html(snapshot).as_bytes())
        .map_err(|_| "报告写入失败，请检查磁盘空间。".into())
}
