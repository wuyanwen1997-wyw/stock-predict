---
name: package
description: >-
  Packages StockPredict Android APK (CI arm64 release preferred; local build
  optional). Use when the user asks to 打包, build APK, cut a signed arm64
  package, trigger Android CI, or publish an installable APK for real devices.
---

# Package / 打包

默认产物：**真机 arm64-v8a 签名 APK**（CI）。版本 bump 细则见 [release](../release/SKILL.md)。

## 必读

- **一条龙脚本**：`scripts/package-android.py` / `npm run package:android`
- CI：`.github/workflows/android-apk.yml`（`aarch64` only）
- 版本底层：`scripts/bump-version.py`（由 package 脚本调用）
- 环境与本地构建：`SETUP-ANDROID.md`
- 签名：`signing/`（**gitignore，勿提交**）；Secrets：`ANDROID_KEY_*`

## 选哪条路径

| 用户意图 | 做法 |
|----------|------|
| 发版 / 打真机包 / 触发 CI | **`npm run package:android -- --push`** |
| 只 bump+tag、不推远程 | `npm run package:android`（或 `--no-push`） |
| 预览下一版、不改仓库 | `npm run package:android -- --dry-run` |
| 仅重跑打包、不改版本 | Actions 手动 Run `Android APK`；慎用删改 tag |
| 本机调试安装包 | **本地构建**（下方） |

## Agent：直接调脚本

用户要打包 / 发版时，**不要手写** `version:get` + 比对 tag + `version:bump` 清单，一律：

```bash
# 先看计划（可选）
npm run package:android -- --dry-run

# 用户确认发版 / /package → 推远程触发 CI
npm run package:android -- --push

# 指定版本（少用；脚本已能从远端 tag 对齐）
npm run package:android -- 1.0.2 --push
```

脚本会：读本地版本 + `git ls-remote` 远端 `v*` → 决定下一版（对齐则 patch+1；落后则按远端+1；超前则打当前版 tag）→ 调用 `bump-version.py --tag [--push]` → 核对 tag → 打印 **`links:`**（tag / release / ci）与 Artifact 说明。

**未要求推远程时不要加 `--push`。**

### 完成后必须回显（Agent）

打包命令结束后，从脚本输出的 `links:` 块把下面两项**原样贴给用户**（可点击 URL）：

1. **tag / release**：`links.tag`（或 `links.release`，同页）
2. **CI**：`links.ci`（优先具体 run URL；否则 workflow 页）

不要只写「去 Actions 看」；没有 `links:` 时再根据 `origin` 拼：

- tag：`https://github.com/<owner>/<repo>/releases/tag/vX.Y.Z`
- CI：`https://github.com/<owner>/<repo>/actions/workflows/android-apk.yml`

### 产物

- Artifact：`stock-predict-android-apk`
- 文件名：`stock-predict-<version>-arm64.apk`
- tag 推送时额外挂到 GitHub Release `vX.Y.Z`

## 本地构建（可选）

```powershell
npm run android:setup          # 查环境
npm run android:init           # 首次；gen/android 在 gitignore
npm run android:icons
npm run android:signing        # 需要签名时
npx tauri android build --apk --target aarch64
```

输出在 `src-tauri/gen/android/app/build/outputs/apk/`。  
`npm run android:build` 默认可能打 universal；**真机包与 CI 一致时加 `--target aarch64`**。

## 禁止

- 手改多处 version（必须走 `version:bump` / `package:android`）
- 手搓远端 tag 对齐逻辑（必须走 `package:android`）
- 提交 `signing/`、本机 `.apk` / `.idsig`
- 在用户未要求时 `--push` 或重建已有 tag
- CI 里对 `gen/android` 做 Gradle cache（init 前目录不存在）

## Agent 清单

- [ ] 发版/打包：`npm run package:android -- --push`（或先 `--dry-run`）
- [ ] 默认 CI arm64；本地仅在用户要本机包时做
- [ ] 不提交签名与 APK 产物
- [ ] **回显**脚本 `links:` 中的 tag 链接与 CI 链接
