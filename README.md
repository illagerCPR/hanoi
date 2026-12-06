# 汉诺塔（Hanoi Tower）

经典汉诺塔游戏，用 Rust 编写，单个可执行文件同时提供图形界面、命令行与终端界面。

## 功能特性

### 三种界面

| 界面 | 启动参数 | 说明 |
| --- | --- | --- |
| 图形界面 | `--gui`（默认） | 鼠标点击柱子移动盘子，带平滑动画 |
| 命令行 | `--cli` | 仅挑战模式，输出稳定可解析，适合脚本与 AI Agent |
| 终端界面 | `--tui` | 全屏终端 UI，键盘 + 鼠标操作，配色与图形界面一致 |

### 三种模式（图形界面与终端界面）

- **挑战模式**：玩家亲自操作，通关后自动记录成绩
- **自动模式**：按最优解自动演示，步进间隔 0.1~5 秒，可暂停
- **推断模式**：按最优解逐步执行，每一步由玩家确认

自动模式与推断模式**不计入挑战记录**。

### 其他

- 层数选择：**5~10 层**（通关 10 层后解锁更多层数）
- 挑战记录：时间戳、层数、移动步数、理论最佳步数、挑战时长
- 进度与记录保存在可执行文件同目录的 `data/` 下，图形界面、命令行、终端界面共享
- 支持环境变量 `HANOI_DATA_DIR` 指定数据目录
- 兼容 1.x 版本的存档文件，升级后进度与历史记录不会丢失

## 下载与运行

从 [Releases](https://github.com/illagerCPR/hanoi/releases) 下载对应平台的文件：

- `Hanoi-windows-x64.exe` — Windows x64
- `Hanoi-linux-x64` — Linux x64（运行前 `chmod +x`）

```bash
./Hanoi-linux-x64            # 图形界面（默认）
./Hanoi-linux-x64 --cli      # 命令行
./Hanoi-linux-x64 --tui      # 终端界面
./Hanoi-linux-x64 --help     # 查看全部参数
```

> 图形界面需要 OpenGL 2.0 及以上。远程桌面、无显卡或旧驱动环境可能无法创建窗口，
> 可改用 `--tui` 或 `--cli`。

### 完整性校验

每个 Release 都提供 `SHA256SUMS.txt`，下载后建议校验：

- PowerShell：`Get-FileHash .\Hanoi-windows-x64.exe -Algorithm SHA256`，与 `SHA256SUMS.txt` 比对
- Linux：`sha256sum -c SHA256SUMS.txt`

若 Windows 提示"文件已被阻止"，先执行 `Unblock-File .\Hanoi-windows-x64.exe`。

## 玩法说明

- 三根柱子：0（起始）、1（辅助）、2（目标）
- 一次只能移动一个盘子，大盘不能压在小盘上
- 目标：将全部盘子从柱 0 移到柱 2，理论最少步数 = 2^n − 1
- 挑战记录窗口可查看历史成绩

## 隐藏内容

通关 10 层挑战后将有新的内容解锁——具体的惊喜由你在游戏中亲自发现。

## 从源码构建

要求：Rust 1.85 及以上；Linux 另需 X11/Wayland 与 OpenGL 开发库。

```bash
cargo build --release            # 产物：target/release/hanoi
cargo run --release -- --gui     # 直接运行
cargo test                       # 运行测试
```

Linux 构建依赖（Debian/Ubuntu）：

```bash
sudo apt-get install libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev libegl1-mesa-dev
```

## 文档

- [CLI.md](CLI.md)：命令行模式说明书（面向自动化脚本与 AI Agent）
- [docs/CHANGELOG_SPEC.md](docs/CHANGELOG_SPEC.md)：提交信息与更新日志规范
- [CHANGELOG.md](CHANGELOG.md)：版本更新日志

## 许可证

本项目以 **GPL-3.0-or-later** 发布，详见 [LICENSE](LICENSE)。

1.x 的 Python 实现保留在 [`old`](https://github.com/illagerCPR/hanoi/tree/old) 分支，采用 Unlicense（公有领域）。
