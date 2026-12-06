# 更新日志

本项目遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/) 与[语义化版本](https://semver.org/lang/zh-CN/)，提交信息规范见 [docs/CHANGELOG_SPEC.md](docs/CHANGELOG_SPEC.md)。

## [2.0.0] - 2026-12-06

### 新功能

- **core**：使用 Rust 重写全部游戏逻辑，产出原生单文件可执行程序，不再需要 Python 运行时
- **gui**：基于 egui 的图形界面，保留三柱棋盘、点击选柱移动、平滑动画与挑战记录窗口
- **tui**：基于 ratatui 的终端界面，支持鼠标点击柱子、记录表与帮助/层数/记录弹窗
- **cli**：命令行模式输出与 1.x 逐字一致，既有脚本与 AI Agent 调用无需修改
- **ci**：发布流程自动用 git-cliff 生成中文更新日志，并随 Release 一并发布

### 变更

- 终端界面由 v1（ANSI 自绘）与 v2（Textual）合并为一个 ratatui 版本，`--tui-v2` 作为 `--tui` 的别名保留
- 图形界面改用 egui 现代控件重新排布，棋盘、配色与交互语义与 1.x 对齐
- 1.x 的 Python 实现归档到 [`old`](https://github.com/illagerCPR/hanoi/tree/old) 分支

### 破坏性变更

- 分发形式由 Python 源码 / PyInstaller 包改为原生可执行文件，启动方式由 `python main.py --gui` 改为 `hanoi --gui`
- 许可协议由 Unlicense（公有领域）改为 **GPL-3.0-or-later**
- 2.0 仍读取 1.x 的 `data/progress.json` 与 `data/records.json`，存档格式未变，进度不会丢失
