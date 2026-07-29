---
name: package-android-local
description: >-
  Builds a local StockPredict Android APK on this machine (arm64 release,
  icons, MainActivity patch, Gradle mirrors/compat, optional signing). Use when
  the user asks to 本地打包, 本机打 APK, local android build, or wants an APK
  without pushing tags / GitHub Actions.
---

# Package Android Local / 本地打 APK

与 [package](../package/SKILL.md)（CI 发版）分开：**本 skill 只做本机产物**，不 bump、不 tag、不 push。

## 必读

- **一条龙脚本**：`scripts/build-android-local.py` / `npm run android:build:local`
- 辅助脚本（脚本会调，勿手搓清单）：
  - `scripts/sync-android-icons.py`
  - `scripts/patch-android-mainactivity.py`
  - `scripts/patch_android_gradle_local.py`（阿里云镜像；旧 Windows 自动钉 Gradle 8.11.1 + AGP 8.9.2）
  - `scripts/ensure_android_signing.py` / `scripts/apply_android_signing.py`
- 环境说明：`SETUP-ANDROID.md`
- 签名目录：`signing/`（**gitignore，勿提交**）

## Agent：直接调脚本

用户要本机 APK 时，**不要**逐步手敲 `android:init` / icons / gradle 补丁，一律：

```bash
# 默认：arm64 release；有 signing/ 则签名，拷到 dist-apk/
npm run android:build:local

# 没有 signing/ 时新建本地密钥（≠ CI Secrets，覆盖安装可能失败）
npm run android:build:local -- --create-signing

# 只要未签名包
npm run android:build:local -- --no-sign

# 只准备 gen/android（不编译）
npm run android:build:local -- --prepare-only
```

等价：`python scripts/build-android-local.py …`

### 脚本会做什么

1. 解析 `JAVA_HOME` / `ANDROID_HOME` / `NDK_HOME`，`GRADLE_USER_HOME=.gradle-local`
2. 缺则 `tauri android init`
3. 同步图标、patch `MainActivity`（`stock_predict_lib`）
4. 本地 Gradle 补丁（镜像；旧 Windows 降 Gradle/AGP）
5. 应用 `signing/`（或 `--create-signing`）
6. `tauri android build --apk --target aarch64`
7. 拷贝到 `dist-apk/stock-predict-<ver>-arm64-release[.apk]`；若产物仍 unsigned 则 `apksigner`

### 完成后必须回显

从脚本输出的 `apk:` 块贴给用户：

1. **path**（绝对路径）
2. **signed** / **version** / **size**

## 常见坑（已由脚本处理）

| 现象 | 脚本对策 |
|------|----------|
| Gradle `fileevents.dll` /「不是有效的 Win32」| 旧 Windows 自动钉 Gradle 8.11.1 + AGP 8.9.2 |
| Maven Central 超时 | `settings`/`build.gradle*` 阿里云镜像 |
| 默认 Tauri 图标 | `android:icons` |
| 后台插件找不到 so | `patch-android-mainactivity.py` |
| Release 白屏/闪退 | 关掉 minify；`base:'./'` + `HashRouter`；`tauri.android.conf.json` 关 CSP + `useHttpsScheme` |
| jniLibs 符号链接 | `CARGO_TARGET_DIR=src-tauri/target-android` + 物化 `.so` |
| 无签名 | `--create-signing` 或还原 `signing/` |

## 禁止

- 提交 `signing/`、`dist-apk/`、`.gradle-local/`、`*.apk` / `*.idsig`
- 把本机新建密钥当成 CI `ANDROID_KEY_*`（除非用户明确要换密钥并更新 Secrets）
- 本机打包流程里执行 `package:android --push` / 打 tag（那是 [package](../package/SKILL.md)）

## Agent 清单

- [ ] `npm run android:build:local`（需要签名且无 `signing/` 时加 `--create-signing`，先征得用户同意换密钥）
- [ ] 回显 `apk.path`
- [ ] 不提交签名与 APK
