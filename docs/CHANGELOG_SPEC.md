# 提交信息与更新日志规范

本规范规定汉诺塔项目的**提交信息格式**、**版本号规则**与**更新日志生成方式**。目的是让每次发布都能从提交历史自动产出准确、可读的中文更新日志，无需手工整理。

## 1. 提交信息格式

采用 [Conventional Commits 1.0.0](https://www.conventionalcommits.org/zh-hans/v1.0.0/)：

```
<type>(<scope>)!: <subject>

<body>

<footer>
```

- `type`、`scope` 用英文；`subject` 用**中文**。
- `scope` 与 `!`（破坏性标记）可省略。
- `subject` 用祈使句，不加句号，不超过 50 个字符。
- 一行标题不超过 72 个字符。

示例：

```
feat(tui): 支持鼠标点击选择柱子
fix(gui): 修复窗口缩放后盘子错位
refactor(core): 抽出任意盘面求解函数
docs: 更新命令行模式说明
feat(cli)!: 移除旧版 `hint 全部` 形式
```

### 1.1 type 取值

| type | 含义 | 是否进入更新日志 |
| --- | --- | --- |
| `feat` | 新功能 | ✅ 新功能 |
| `fix` | 缺陷修复 | ✅ 修复 |
| `perf` | 性能优化 | ✅ 性能 |
| `refactor` | 重构（不改变行为） | ✅ 重构 |
| `docs` | 文档 | ✅ 文档 |
| `test` | 测试 | ✅ 测试 |
| `build` | 构建/依赖/打包 | ✅ 构建 |
| `ci` | 持续集成 | ✅ 持续集成 |
| `chore` | 杂项（不含发布提交） | ✅ 杂项 |
| `revert` | 回滚提交 | ✅ 回滚 |

`chore(release)` 是发布流程自动产生的提交，**不进入**更新日志。

### 1.2 scope 取值

常用 scope：`core`、`storage`、`session`、`cli`、`tui`、`gui`、`ci`、`docs`、`release`。
新增模块时可自行扩充，但应保持简短、稳定、小写。

### 1.3 破坏性变更

两种标记方式，任选其一，**推荐同时使用**：

1. `type(scope)!: subject` 中的 `!`
2. footer 中的 `BREAKING CHANGE: <说明>`

```
feat(cli)!: 命令行改为 UTF-8 强制输出

BREAKING CHANGE: 不再接受 GBK 编码的管道输入，调用方需统一改为 UTF-8。
```

带破坏性标记的提交会被单独提取到更新日志的「破坏性变更」段。

### 1.4 正文与页脚

- 正文写**动机**与**影响面**，不要复述代码。
- 关联 Issue 写在 footer：`Closes #12`。
- 一个提交只做一件事；跨模块改动拆成多个提交，便于生成分类日志。

## 2. 版本号规则

遵循[语义化版本 2.0.0](https://semver.org/lang/zh-CN/)，版本号唯一来源是 `Cargo.toml` 的 `version` 字段。

| 变更性质 | 版本位 | 示例 |
| --- | --- | --- |
| 存在 `BREAKING CHANGE` | 主版本号 +1 | `2.1.3` → `3.0.0` |
| 至少一个 `feat` | 次版本号 +1 | `2.1.3` → `2.2.0` |
| 仅有 `fix` / `perf` / 其他 | 修订号 +1 | `2.1.3` → `2.1.4` |

- 版本号由维护者**人工判断**后写入 `Cargo.toml`，不做自动推断。
- 发布后版本号不得回退；`0.x` 阶段同样遵守本表。
- tag 名固定为 `v` + 版本号，例如 `v2.0.0`。

## 3. 更新日志生成

更新日志由 [git-cliff](https://git-cliff.org/) 依据本规范从提交历史生成，配置文件为仓库根目录的 `cliff.toml`。

### 3.1 分组映射

| 日志分组 | 来源 type |
| --- | --- |
| 新功能 | `feat` |
| 修复 | `fix` |
| 性能 | `perf` |
| 重构 | `refactor` |
| 文档 | `docs` |
| 测试 | `test` |
| 构建 | `build` |
| 持续集成 | `ci` |
| 杂项 | `chore` |
| 回滚 | `revert` |
| 破坏性变更 | 任意带 `!` 或 `BREAKING CHANGE` 的提交 |

`chore(release)`、合并提交与不符合本规范的提交默认过滤，不进入日志。

### 3.2 生成命令

```bash
# 仅生成当前 tag 的发布说明（写入 Release 正文）
git cliff --latest --strip header

# 生成完整 CHANGELOG.md
git cliff --output CHANGELOG.md
```

### 3.3 自动发布流程

1. 维护者在 `main` 上更新 `Cargo.toml` 的版本号并提交；
2. 本地创建**签名** tag：`git tag -s vX.Y.Z -m "汉诺塔 vX.Y.Z"`；
3. 推送提交与 tag：`git push origin main --tags`；
4. `.github/workflows/release.yml` 校验 tag 与 `Cargo.toml` 版本一致，随后：
   - 双平台构建并冒烟测试；
   - 用 git-cliff 生成本次发布说明与完整 `CHANGELOG.md`；
   - 创建 Release，正文使用发布说明，并附带 `CHANGELOG.md`、可执行文件与 `SHA256SUMS.txt`。

发布说明与 `CHANGELOG.md` 由 CI 生成并作为 Release 资产发布，**不回写仓库**——仓库内的提交必须保持签名，自动提交无法满足该要求。需要把 `CHANGELOG.md` 纳入仓库时，由维护者本地执行生成命令并签名提交。

### 3.4 日志内容要求

- 面向**使用者**：写"改了什么、有什么影响"，不写内部实现细节。
- 每条一行，保留 scope 前缀，例如 `**gui**：修复窗口缩放后盘子错位`。
- 破坏性变更必须写清迁移方式。
- 同一版本内按分组排列，组内按提交时间从旧到新。

## 4. 发布检查清单

- [ ] `Cargo.toml` 版本已更新，且与预期 tag 一致
- [ ] 提交信息全部符合本规范（`git log --oneline <上个 tag>..HEAD` 自查）
- [ ] `cargo fmt --all -- --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` 全部通过
- [ ] 涉及 CLI 输出的改动已同步 `CLI.md`
- [ ] tag 已签名并推送
- [ ] Release 的更新日志分组正确、无 `chore(release)` 噪音

## 5. 常见问题

**一个提交同时包含新功能和修复怎么办？**
拆分提交。更新日志按 type 归类，混合提交会落进单一分组，丢失信息。

**回滚提交怎么写？**
使用 `revert` 类型，正文写明被回滚的提交哈希与原因。

**提交写错了但还没推送？**
用 `git commit --amend` 修正；已推送则不要重写历史，补一个说明性提交。

**为什么日志里看不到某次提交？**
多为不符合 Conventional Commits 格式（缺少 type），或被 `chore(release)` 规则过滤。
