---
name: push
description: >-
  Rebases onto main, resolves conflicts, then commits and pushes to a remote
  branch with user-defined branch name and commit message. Enforces feat/xxx,
  misc/xxx, fix/xxx branch prefixes and one-sentence commit messages. Use when
  the user asks to 提交, push, 推送, 自动提交, commit and push, or to
  create/push a feat/misc/fix remote branch.
---

# Push / 自动提交远端

将本地改动 **rebase 主分支 → 解决冲突 → commit → push** 到远端。用户可指定远端分支名与提交说明；未指定时按规范推断。

## 远端分支规范

| 类型 | 前缀 | 适用 |
|------|------|------|
| 新增特性 | `feat/xxx` | 新功能、新模块、新能力 |
| 优化/杂项 | `misc/xxx` | 优化、脚本、重构、文档、依赖、杂项 |
| 修改问题 | `fix/xxx` | bug 修复、回归修复 |

规则：

- `xxx` 用小写英文短横线，概括主题，如 `feat/intraday-chart`、`fix/kline-null`、`misc/bump-ci`
- **禁止**直接 push 到 `main` / `master`（除非用户明确要求）
- 用户给出完整分支名时原样使用（须已符合上述前缀之一）；只给主题时补前缀

## 提交说明规范

- **一句话**讲清楚修改内容（中文或英文均可，与仓库近期风格一致）
- 聚焦「改了什么 / 为何改」，不要堆文件列表
- 用户给出提交内容时 **原样使用**；未给出则根据 `git diff` 起草一句，执行前在回复里确认或直接用（用户说「直接提交」则不再追问）

示例：

- `支持分时图缩放与十字线联动`
- `修复 K 线在停牌日出现空值崩溃`
- `补充 Android 打包脚本与 CI 说明`

## 参数（用户可自定义）

| 参数 | 来源 | 缺省 |
|------|------|------|
| 远端分支名 | 用户指定，或按改动类型选 `feat/` / `misc/` / `fix/` + 主题 | 必填逻辑：无法推断时先问用户 |
| 提交内容 | 用户指定的一句话 | 根据 diff 起草一句 |
| 是否创建 PR | 仅当用户明确要求 | 默认不创建 |

## 工作流

按顺序执行；PowerShell 下用多次 `git` 调用，勿用 bash heredoc。  
**必须先 rebase 主分支并解决冲突，再 commit；禁止跳过 rebase。**

### 1. 勘察

并行：

```powershell
git status
git diff
git diff --staged
git branch -vv
git log -5 --oneline
git remote -v
```

确认主分支名（优先 `main`，否则 `master`）：

```powershell
git rev-parse --verify origin/main
git rev-parse --verify origin/master
```

- 无改动且无待推送提交 → 告知并停止，不空提交
- 有未跟踪的密钥类文件（`.env`、`signing/`、`credentials*` 等）→ **不要**加入，并警告用户

### 2. 确定分支

1. 解析用户指定的分支名；若无，按改动归类选前缀并拟定 `xxx`
2. 当前已在目标分支 → 继续
3. 目标分支仅存在于远端 → `git fetch origin` 后 `git checkout -b <branch> origin/<branch>`
4. 目标分支不存在 → 从当前基线创建：`git checkout -b <branch>`
5. 当前有应保留的未提交改动且需切分支 → 先保证改动可带过去（默认可直接 checkout -b；冲突时再 stash）

### 3. Rebase 主分支（提交前必做）

在目标分支上、**commit 之前**执行：

```powershell
git fetch origin
git stash push -u -m "push-skill-before-rebase"   # 仅当工作区/暂存区有未提交改动时
git rebase origin/<main|master>
```

#### 冲突处理

1. 查看冲突：`git status`
2. 打开冲突文件，保留正确语义，删掉冲突标记（`<<<<<<<` / `=======` / `>>>>>>>`）
3. `git add <已解决文件>`
4. `git rebase --continue`（若弹出编辑器，保持默认说明或用一句简述）
5. 重复直到 rebase 完成

无法自行判断取舍时：停下来说明冲突文件与两边差异，问用户怎么留；**不要** `rebase --abort` 后假装已对齐主分支。

rebase 成功后恢复未提交改动：

```powershell
git stash pop    # 仅当上面执行过 stash
```

若 `stash pop` 再起冲突：同样手动解决 → `git add`，不必 `stash drop`（pop 成功会自动移除）。

确认已基于最新主分支：

```powershell
git log --oneline -1 origin/<main|master>
git merge-base --is-ancestor origin/<main|master> HEAD
```

`merge-base --is-ancestor` 成功（exit 0）才进入下一步。

### 4. 暂存与提交

```powershell
git add <相关文件...>   # 或按用户范围；勿 add 密钥
git commit -m "一句话提交说明"
```

Windows / PowerShell 提交信息：

```powershell
git commit -m @"
一句话提交说明
"@
```

若 hook 失败：修复后 **新建** commit，不要 `--amend`（除非符合用户规则里的 amend 条件）。

### 5. 推送到远端

```powershell
git push -u origin HEAD
```

- 用户已指定远端分支名且与本地不同：`git push -u origin HEAD:refs/heads/<branch>`
- rebase 后远端分支已存在且历史被改写时：先普通 push；若被拒绝且用户未授权，说明原因并询问是否 `git push --force-with-lease`（**默认不 force**）
- **不要**改 git config

### 6. 回报

完成后简短告知：

- 已 rebase 的主分支（如 `origin/main`）
- 分支名（本地 = 远端）
- 提交说明（那一句话）
- 远端跟踪关系（如 `origin/feat/xxx`）
- 如有需要，贴出可开 PR 的对比基线（默认不创建 PR）

## 触发示例

| 用户说法 | 行为 |
|----------|------|
| 提交并推到 `feat/ashare-cache`，说明：… | rebase main → 用该分支与原文提交说明 → push |
| 自动提交远端，修了分时图崩溃 | rebase → `fix/...` → 一句话 commit → push |
| push 一下，misc 脚本整理 | rebase → `misc/...` → 起草一句 → commit + push |
| 提交到 feat/xxx 并开 PR | 先按本 skill（含 rebase）push，再按用户要求用 `gh pr create` |

## 禁止

- 跳过 rebase 主分支直接 commit / push
- 无用户意图时主动 commit / push
- 把密钥、签名目录、本地环境文件推上去
- 使用 `feat` / `fix` / `misc` 以外的随意前缀（用户显式要求除外）
- 多段冗长 commit body（本仓库该流程只要一句话）
- 未经询问的 `git push --force`；禁止 `-i` / 改 config
- rebase 冲突未解决就继续提交
