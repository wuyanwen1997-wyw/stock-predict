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

- CI：`.github/workflows/android-apk.yml`（`aarch64` only）
- 版本：`scripts/bump-version.py` / `npm run version:*`
- 环境与本地构建：`SETUP-ANDROID.md`
- 签名：`signing/`（**gitignore，勿提交**）；Secrets：`ANDROID_KEY_*`

## 选哪条路径

| 用户意图 | 做法 |
|----------|------|
| 发版 / 打真机包 / 触发 CI | **CI 一条龙**（下方） |
| 仅重跑打包、不改版本 | Actions 手动 Run `Android APK`；慎用删改 tag |
| 本机调试安装包 | **本地构建**（下方） |

## CI 一条龙（推荐）

发版前先对齐远端 tag，避免 `--auto` 撞已有 `v*`：

```bash
npm run version:get
git tag -l "v*" --sort=-v:refname | head -5
git ls-remote --tags origin "v*"
```

- 分支 `package.json` 版本 **落后于** 远端最新 tag（常见于 feature 分支）→ **显式**指定下一版，例如远端 `v0.1.5` 则用 `0.1.6`
- 版本已与最新 tag 对齐 → 可用 `--auto`

```bash
# 版本已对齐
npm run version:bump -- --auto --tag --push

# 版本落后 / 指定版
npm run version:bump -- 0.1.6 --tag --push
```

效果：commit 版本文件 → annotated tag `vX.Y.Z` → push 分支 + tag → 触发 **Android APK**。

**仅 bump、不 push：** 去掉 `--push`（用户未要求推远程时不要加）。

### 产物

- Artifact：`stock-predict-android-apk`
- 文件名：`stock-predict-<version>-arm64.apk`
- tag 推送时额外挂到 GitHub Release `vX.Y.Z`
- Actions：仓库 `Actions` → workflow **Android APK**

### 推送后核对

```bash
git ls-remote --tags origin "vX.Y.Z"
# 若已 gh auth：gh run list --workflow=android-apk.yml --limit 3
```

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

- 手改多处 version（必须走 `version:bump`）
- 提交 `signing/`、本机 `.apk` / `.idsig`
- 在用户未要求时 `--push` 或重建已有 tag
- CI 里对 `gen/android` 做 Gradle cache（init 前目录不存在）

## Agent 清单

- [ ] 先 `version:get` + 远端 tag，再决定 `--auto` 或显式版本
- [ ] 默认 CI arm64；本地仅在用户要本机包时做
- [ ] `--tag --push` 前确认用户要发版
- [ ] 不提交签名与 APK 产物
- [ ] 告知 Actions / Release 下载位置
