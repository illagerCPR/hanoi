# AGENTS.md

汉诺塔游戏：Rust 实现，单个二进制承载图形界面（egui）、命令行与终端界面（ratatui）。1.x 的 Python 实现归档在 `old` 分支，主线自 2.0.0 起为 Rust。

## 命令

- 运行：`cargo run -- --gui`（默认）、`--cli`、`--tui`
- 测试：`cargo test`（核心逻辑、存储、CLI 契约、TUI 缓冲区、GUI 无头）
- 静态检查：`cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`
- 无头自检：`HANOI_TUI_SELFTEST=1 cargo run -- --tui`（输出 `SELFTEST OK`）
- GUI 冒烟（Linux 无显示器）：`xvfb-run -a env HANOI_GUI_SELFTEST=1 cargo run -- --gui`
- 发布构建：`cargo build --release`（Windows 需 `--target x86_64-pc-windows-msvc` 由 CI 负责）

## 硬性约束：隐藏挑战保密

通关 10 层前**不得**以任何形式（代码输出、帮助文本、CLI.md、README）出现 11~20 层、奖杯等隐藏信息。文档只允许模糊写"通关 10 层后解锁更多内容"。解锁逻辑集中在 `storage.passed_in(dir, 10)` / `Session::level_limit()` 与各处的层数上限。

## 架构要点

- `src/core.rs`：纯逻辑（状态 = 三柱 `Vec<u32>`，栈顶在末尾；`optimal_steps` 2^n−1；`plan_from_state` 对任意盘面求解；`format_state` 生成 ASCII 棋盘，输出与 1.x 逐字一致）
- `src/storage.rs`：JSON 持久化（`progress.json` / `records.json`），格式与 1.x 完全兼容；`*_in(dir)` 形式便于测试注入目录，不读进程环境
- `src/session.rs`：界面共用状态机——三模式、移动校验、通关记录与解锁，TUI/GUI 只做绘制与交互
- `src/cli.rs`：交互循环，输出是**对外契约**，改动需同步 `CLI.md` 与 golden 测试
- `src/tui.rs`：ratatui 版终端界面，`TestBackend` 支撑无头断言
- `src/gui.rs`：egui/eframe 版图形界面，`Context::run_ui` 支撑无头渲染测试；中文依赖 `eframe` 的 `system_fonts` 特性
- `src/main.rs`：参数分发（`--gui` / `--cli` / `--tui` / `--help` / `--version`）

## 数据与兼容

- 数据目录：`HANOI_DATA_DIR` 覆盖，否则可执行文件同目录的 `data/`
- 记录字段：`timestamp` / `level` / `moves` / `best` / `duration_sec`
- 损坏或缺失的 JSON 一律回落到默认值，不 panic
- 合并存储逻辑时不得改动文件格式，否则会破坏 1.x 存档兼容

## 交互约定

- 挑战模式计时从 `reset()` 开始；自动/推断模式不计时、不写记录
- 自动模式的节奏：每步动画结束后至少等待 `interval` 再走下一步
- 动画期间忽略点击与推进入口，避免重入

## 发布流程

1. 更新 `Cargo.toml` 的 `version`（语义化版本，唯一版本来源）
2. 按 `docs/CHANGELOG_SPEC.md` 整理提交信息
3. 本地打**签名** tag 并推送：`git tag -s vX.Y.Z -m "..."`、`git push origin main --tags`
4. `release.yml` 校验 tag 与 `Cargo.toml` 一致，双平台构建、冒烟、生成更新日志并发布 Release

## 其他

- 源代码文件名、变量名、函数名一律英文，不用拼音
- 每个源文件首行保留 `// SPDX-License-Identifier: GPL-3.0-or-later`
- 修改 CLI 输出时，同步更新 `CLI.md` 与 `src/cli.rs` 的断言
- `data/` 目录运行时自动创建；未通关时不应残留 progress/records 数据在仓库
