<p align="center">
  <img src="src-tauri/icons/128x128.png" width="82" height="82" alt="DotPilot 图标">
</p>

<h1 align="center">DotPilot</h1>

<p align="center">
  <strong>看懂 AI 工具在本机留下的数据，再决定哪些值得清理。</strong>
</p>

<p align="center">
  v2.4.0 · macOS / Windows / Linux · Rust + Tauri 2 + Vue 3
</p>

<p align="center">
  <a href="#快速启动">快速启动</a> ·
  <a href="#从扫描到恢复">从扫描到恢复</a> ·
  <a href="docs/guide.md">使用指南</a> ·
  <a href="#开发与测试">开发与测试</a>
</p>

`~/.cache` 里可能同时有 Python 依赖、MCP 浏览器资料和 Codex 运行环境。只看目录名，很难判断删掉它们有什么影响。

DotPilot 把隐藏目录按应用和用途归类，展示空间占用、增长历史和进程内存。你可以只看分析，也可以逐项核对旧日志、下载归档等维护建议。**启动扫描只读，不会自动删除文件。**

![DotPilot 空间概览：按用途展示空间分布、目录占用排行和保护建议](docs/images/overview.png)

> 本页截图使用模拟数据。容量和文件名仅用于演示。

## 快速启动

从 [GitHub Releases](https://github.com/bajiyikouchengzi/DotPilot/releases/latest) 下载安装包：macOS 通用版（Apple Silicon 和 Intel）选 `.dmg`，Windows x64 选 `.exe`，Debian / Ubuntu amd64 选 `.deb`。每个版本附带 `SHA256SUMS.txt` 校验文件。

如需从源码运行，请准备好 **Node.js 22.18+ 或 24、npm、Rust stable**，以及对应平台的桌面构建依赖：

| 平台 | 还需要 | 扫描范围 |
| --- | --- | --- |
| macOS | Xcode 命令行工具 | 主目录点目录，以及可选的 `~/Library` 已知应用路径 |
| Windows | MSVC C++ 构建工具、WebView2 | 用户目录点目录，以及可选的 `AppData/Local`、`AppData/Roaming` 已知应用路径 |
| Linux | GTK 3、WebKitGTK 4.1 等，[Ubuntu 依赖清单](.github/workflows/desktop.yml) | 主目录点目录，包括默认的 `.config`、`.cache`、`.local` |

```sh
git clone https://github.com/bajiyikouchengzi/DotPilot.git
cd DotPilot
npm ci
npm run tauri dev
```

首次构建需要下载并编译 Rust 依赖。请在弹出的**桌面窗口**里使用；单独运行 `npm run dev` 只会启动网页预览，浏览器没有本机扫描权限。

macOS Apple Silicon 已完成本机运行验证。Windows 和 Linux 配有原生构建任务，尚待实机验证。

## 从扫描到恢复

### 1. 找到占用来源

打开「目录分析」，按大小排序并展开目录。用复选框选中多项，或按住 <kbd>Shift</kbd> 连选。父子目录同时勾选时，合计容量只算一次。

想知道某个工具的全部**已识别数据**，可以切到「AI 应用」，按应用查找会话、技能、插件、模型和运行环境。

<details>
<summary>查看示例：同一个 .cache 下的三种数据</summary>

![目录树：展开 .cache，查看 uv、Chrome DevTools MCP 和 Codex 运行环境各自的占用](docs/images/directories.png)

</details>

### 2. 核对清理建议

「维护中心」按**应用 → 目录 → 文件**展示。每层都能看到总占用和可清理空间。勾选父目录只会选中满足条件的文件，**不会删除整棵目录**。

| 文件类型 | 默认处理 |
| --- | --- |
| 指定目录中的非空旧日志 | 满 30 天才建议清理 |
| SDKMAN! 的非空 ZIP / TGZ 下载归档 | 满 90 天才建议清理 |
| 旧安装包 | 手动复核，避免丢失回退版本 |
| 会话、配置、密钥、模型、运行库、工作树 | 不纳入文件清理范围 |

点击「一键勾选建议项」会**替换当前选择**。可逐项取消，再点击「核对并清理」。每批最多 100 项，系统会再次要求确认。最新一份、受保护项和检测到关联进程正在运行的项目会被排除。

![维护中心：按应用展开建议项，分别显示占用空间、可清理空间和选中容量](docs/images/suggestions.png)

### 3. 需要时恢复原位

**清理和删除都会先将原文件移入隔离区，不会立即释放磁盘空间。** 打开「恢复中心」，按原目录勾选文件，选择「批量恢复」。已有同名文件时会跳过，不会覆盖。

确认不再需要隔离副本后，才考虑永久删除。该操作需要输入确认词，且不可撤销。隔离区不是备份，请保留重要数据的独立副本。

<details>
<summary>查看示例：按原路径恢复文件</summary>

![恢复中心：原始目录、隔离状态、最近操作时间和恢复入口](docs/images/recovery.png)

</details>

## 还有哪些变化值得关注？

- **磁盘增长**：「扫描历史」保留最近 30 次已保存的目录级快照。同范围内，单个目录较上次增长至少 512 MiB 时，概览会提示。
- **运行内存**：「运行监测」每 10 秒采样已识别的 Agent 和 MCP 进程。离开页面后停止采样，不自动结束进程。
- **本地报告**：导出本轮扫描的 HTML 汇总，便于离线查看。报告包含目录名，分享前请先检查。

## 数据边界

扫描只查询文件系统元数据，不打开会话、密钥或配置文件的正文。DotPilot 不要求登录，不把扫描结果上传到远程服务。设置和历史保存在本机，隔离文件与恢复凭据位于 `~/.dotpilot/recovery/`。

目录归属来自路径规则，进程识别依赖名称。**没有检测到进程，不等于文件没有被占用。** 操作前请退出相关应用，确认没有进行中的安装、挂载或离线依赖需求。

详见[使用指南](docs/guide.md)：扫描范围、容量计算、保护名单、批量选择和恢复冲突处理。

## 开发与测试

在项目根目录执行：

```sh
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --locked
npm run tauri build
```

发布新版本时，先同步更新前端、Rust 和 Tauri 的版本号及锁文件并提交，再推送与应用版本一致的标签（例如 `git tag v2.4.0 && git push origin v2.4.0`）。三个平台测试与打包全部通过后，GitHub Actions 自动创建 Release。

桌面构建产物位于 `src-tauri/target/release/bundle/`。仅构建 macOS 应用可运行 `npm run tauri build -- --bundles app`。

| 想了解或修改 | 代码入口 |
| --- | --- |
| 应用识别、目录遍历、容量口径 | [rules.rs](src-tauri/src/rules.rs) · [scan.rs](src-tauri/src/scan.rs) · [volume.rs](src-tauri/src/volume.rs) |
| 清理建议与文件操作白名单 | [insights.rs](src-tauri/src/insights.rs) |
| 隔离、移动、恢复与永久删除 | [vault.rs](src-tauri/src/vault.rs) |
| 进程识别与内存采样 | [activity.rs](src-tauri/src/activity.rs) |
| 桌面界面与目录树 | [Vue 组件](src/) · [树索引](src-tauri/src/tree.rs) |
| 测试与跨平台构建 | [前端测试](tests/model.test.mjs) · [Rust 测试](src-tauri/src/tests.rs) · [GitHub Actions](.github/workflows/desktop.yml) |
