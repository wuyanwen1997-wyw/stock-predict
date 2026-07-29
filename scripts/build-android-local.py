#!/usr/bin/env python3
"""Local arm64 Android APK build (Tauri gen/android).

One-shot for Agent / humans: env → init → icons → MainActivity → gradle
compat/mirrors → signing → tauri build → copy to dist-apk → optional apksigner.
"""
from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ANDROID_ROOT = ROOT / "src-tauri" / "gen" / "android"
OUT_DIR = ROOT / "dist-apk"
GRADLE_HOME = ROOT / ".gradle-local"
# Avoid Cursor sandbox CARGO_TARGET_DIR (symlinked jniLibs can confuse packaging).
CARGO_TARGET_DIR = ROOT / "src-tauri" / "target-android"
BUMP = ROOT / "scripts" / "bump-version.py"
ABI_BY_TARGET = {
    "aarch64": "arm64-v8a",
    "armv7": "armeabi-v7a",
    "x86_64": "x86_64",
    "i686": "x86",
}


def run(
    args: list[str],
    *,
    env: dict[str, str] | None = None,
    check: bool = True,
) -> subprocess.CompletedProcess[str]:
    print("+", " ".join(args), flush=True)
    # Windows: npm/npx are .cmd shims; CreateProcess needs shell or explicit .cmd
    use_shell = sys.platform == "win32" and args and args[0] in {
        "npx",
        "npm",
        "tauri",
    }
    cmd: str | list[str]
    if use_shell:
        cmd = subprocess.list2cmdline(args)
    else:
        cmd = args
    return subprocess.run(
        cmd,
        cwd=ROOT,
        env=env,
        check=check,
        text=True,
        shell=use_shell,
    )


def read_version() -> str:
    proc = subprocess.run(
        [sys.executable, str(BUMP), "--get"],
        cwd=ROOT,
        check=True,
        text=True,
        capture_output=True,
    )
    return proc.stdout.strip()


def _has_java(home: Path) -> bool:
    return (home / "bin" / "java.exe").is_file() or (home / "bin" / "java").is_file()


def find_java_home() -> Path | None:
    env = os.environ.get("JAVA_HOME")
    if env and _has_java(Path(env)):
        return Path(env)
    candidates: list[Path] = []
    for parent, pattern in (
        (Path(r"C:\Program Files\Microsoft"), "jdk-17*"),
        (Path(r"C:\Program Files\Eclipse Adoptium"), "jdk-17*"),
        (Path(r"C:\Program Files\Java"), "jdk-17*"),
    ):
        if parent.is_dir():
            candidates.extend(parent.glob(pattern))
    jbr = Path(r"C:\Program Files\Android\Android Studio\jbr")
    if jbr.is_dir():
        candidates.append(jbr)
    for home in sorted(candidates, key=lambda p: p.name, reverse=True):
        if _has_java(home):
            return home
    return None


def find_android_home() -> Path | None:
    for key in ("ANDROID_HOME", "ANDROID_SDK_ROOT"):
        env = os.environ.get(key)
        if env and Path(env).is_dir():
            return Path(env)
    local = Path(os.environ.get("LOCALAPPDATA", "")) / "Android" / "Sdk"
    if local.is_dir():
        return local
    # common custom install on this machine
    for cand in (Path(r"E:\Android\Sdk"), Path(r"D:\Android\Sdk")):
        if cand.is_dir():
            return cand
    return None


def find_ndk_home(android_home: Path) -> Path | None:
    env = os.environ.get("NDK_HOME")
    if env and Path(env).is_dir():
        return Path(env)
    ndk_root = android_home / "ndk"
    if not ndk_root.is_dir():
        return None
    versions = sorted(
        [p for p in ndk_root.iterdir() if p.is_dir()],
        key=lambda p: p.name,
        reverse=True,
    )
    return versions[0] if versions else None


def find_apksigner(android_home: Path) -> Path | None:
    bt = android_home / "build-tools"
    if not bt.is_dir():
        return None
    versions = sorted(bt.iterdir(), key=lambda p: p.name, reverse=True)
    for v in versions:
        for name in ("apksigner.bat", "apksigner"):
            p = v / name
            if p.is_file():
                return p
    return None


def build_env() -> dict[str, str]:
    env = os.environ.copy()
    java = find_java_home()
    sdk = find_android_home()
    if not java:
        raise SystemExit("JAVA_HOME / JDK 17 not found")
    if not sdk:
        raise SystemExit("ANDROID_HOME / Android SDK not found")
    ndk = find_ndk_home(sdk)
    if not ndk:
        raise SystemExit(f"NDK not found under {sdk / 'ndk'}")

    env["JAVA_HOME"] = str(java)
    env["ANDROID_HOME"] = str(sdk)
    env["ANDROID_SDK_ROOT"] = str(sdk)
    env["NDK_HOME"] = str(ndk)
    env["GRADLE_USER_HOME"] = str(GRADLE_HOME)
    env["CARGO_TARGET_DIR"] = str(CARGO_TARGET_DIR)
    # Drop inherited sandbox target dir if present
    path_parts = [
        str(java / "bin"),
        str(sdk / "platform-tools"),
        str(sdk / "cmdline-tools" / "latest" / "bin"),
        env.get("PATH", ""),
    ]
    env["PATH"] = os.pathsep.join(path_parts)
    print(f"JAVA_HOME={java}")
    print(f"ANDROID_HOME={sdk}")
    print(f"NDK_HOME={ndk}")
    print(f"GRADLE_USER_HOME={GRADLE_HOME}")
    print(f"CARGO_TARGET_DIR={CARGO_TARGET_DIR}")
    return env


def materialize_jni_libs(target: str) -> None:
    """Replace tauri symlinks under jniLibs with real .so copies."""
    abi = ABI_BY_TARGET.get(target)
    if not abi:
        return
    rust_triple = {
        "aarch64": "aarch64-linux-android",
        "armv7": "armv7-linux-androideabi",
        "x86_64": "x86_64-linux-android",
        "i686": "i686-linux-android",
    }[target]
    src = CARGO_TARGET_DIR / rust_triple / "release" / "libstock_predict_lib.so"
    dest_dir = (
        ANDROID_ROOT / "app" / "src" / "main" / "jniLibs" / abi
    )
    dest = dest_dir / "libstock_predict_lib.so"
    if not src.is_file():
        print(f"warning: expected native lib missing: {src}", file=sys.stderr)
        return
    dest_dir.mkdir(parents=True, exist_ok=True)
    if dest.exists() or dest.is_symlink():
        dest.unlink()
    shutil.copy2(src, dest)
    print(f"materialized jniLibs: {dest} ({dest.stat().st_size} bytes)")


def ensure_rust_target(target: str, env: dict[str, str]) -> None:
    rust_target = {
        "aarch64": "aarch64-linux-android",
        "armv7": "armv7-linux-androideabi",
        "x86_64": "x86_64-linux-android",
        "i686": "i686-linux-android",
    }.get(target, f"{target}-linux-android")
    proc = subprocess.run(
        ["rustup", "target", "list", "--installed"],
        check=True,
        text=True,
        capture_output=True,
        env=env,
    )
    if rust_target not in proc.stdout.splitlines():
        run(["rustup", "target", "add", rust_target], env=env)


def ensure_android_project(env: dict[str, str]) -> None:
    if ANDROID_ROOT.is_dir() and (ANDROID_ROOT / "gradlew.bat").is_file():
        print(f"gen/android present: {ANDROID_ROOT}")
        return
    print("running tauri android init …")
    run(["npx", "tauri", "android", "init"], env=env)


def load_keystore_props() -> dict[str, str] | None:
    props_path = ROOT / "signing" / "keystore.properties"
    if not props_path.is_file():
        return None
    out: dict[str, str] = {}
    for line in props_path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        k, v = line.split("=", 1)
        out[k.strip()] = v.strip()
    return out


def find_built_apk() -> Path | None:
    base = ANDROID_ROOT / "app" / "build" / "outputs" / "apk"
    if not base.is_dir():
        return None
    preferred = [
        "universal/release/app-universal-release.apk",
        "universal/release/app-universal-release-unsigned.apk",
        "arm64/release/app-arm64-release.apk",
        "arm64/release/app-arm64-release-unsigned.apk",
    ]
    for rel in preferred:
        p = base / rel
        if p.is_file():
            return p
    apks = sorted(base.rglob("*.apk"), key=lambda p: p.stat().st_mtime, reverse=True)
    return apks[0] if apks else None


def sign_apk(unsigned: Path, signed: Path, env: dict[str, str]) -> None:
    props = load_keystore_props()
    if not props:
        raise SystemExit("signing/keystore.properties missing; cannot sign")
    sdk = Path(env["ANDROID_HOME"])
    apksigner = find_apksigner(sdk)
    if not apksigner:
        raise SystemExit("apksigner not found under build-tools")
    if signed.exists():
        signed.unlink()
    run(
        [
            str(apksigner),
            "sign",
            "--ks",
            props["storeFile"],
            "--ks-key-alias",
            props["keyAlias"],
            "--ks-pass",
            f"pass:{props['password']}",
            "--key-pass",
            f"pass:{props['password']}",
            "--out",
            str(signed),
            str(unsigned),
        ],
        env=env,
    )
    run([str(apksigner), "verify", "--verbose", str(signed)], env=env)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--target",
        default="aarch64",
        help="Tauri android target (default aarch64 / arm64)",
    )
    ap.add_argument(
        "--compat-gradle",
        choices=("auto", "on", "off"),
        default="auto",
        help="pin Gradle/AGP for old Windows (default auto)",
    )
    ap.add_argument(
        "--create-signing",
        action="store_true",
        help="create signing/ if missing (new key ≠ CI key)",
    )
    ap.add_argument(
        "--no-sign",
        action="store_true",
        help="skip release signing / apksigner",
    )
    ap.add_argument(
        "--skip-init",
        action="store_true",
        help="do not run tauri android init",
    )
    ap.add_argument(
        "--out-dir",
        type=Path,
        default=OUT_DIR,
        help="copy APK here (default dist-apk/)",
    )
    ap.add_argument(
        "--prepare-only",
        action="store_true",
        help="env/icons/signing/gradle patch only; no tauri build",
    )
    args = ap.parse_args()

    env = build_env()
    GRADLE_HOME.mkdir(parents=True, exist_ok=True)

    ensure_rust_target(args.target, env)
    if not args.skip_init:
        ensure_android_project(env)
    elif not ANDROID_ROOT.is_dir():
        raise SystemExit("gen/android missing; omit --skip-init")

    run([sys.executable, str(ROOT / "scripts" / "sync-android-icons.py")], env=env)
    run(
        [sys.executable, str(ROOT / "scripts" / "patch-android-mainactivity.py")],
        env=env,
    )
    run(
        [
            sys.executable,
            str(ROOT / "scripts" / "patch_android_gradle_local.py"),
            "--compat-gradle",
            args.compat_gradle,
        ],
        env=env,
    )

    signed_requested = not args.no_sign
    if signed_requested:
        ensure_args = [sys.executable, str(ROOT / "scripts" / "ensure_android_signing.py")]
        if args.create_signing:
            ensure_args.append("--create")
        rc = subprocess.run(ensure_args, cwd=ROOT, env=env).returncode
        if rc != 0:
            if args.create_signing:
                return rc
            print(
                "warning: signing unavailable — will produce unsigned APK "
                "(pass --create-signing or restore signing/)",
                file=sys.stderr,
            )
            signed_requested = False

    if args.prepare_only:
        print("prepare-only done")
        return 0

    run(
        [
            "npx",
            "tauri",
            "android",
            "build",
            "--apk",
            "--target",
            args.target,
        ],
        env=env,
    )

    # Prefer a real .so on disk for subsequent Gradle/IDE builds (packaging already done).
    materialize_jni_libs(args.target)

    built = find_built_apk()
    if not built:
        raise SystemExit("APK not found under gen/android/.../outputs/apk")

    version = read_version()
    args.out_dir.mkdir(parents=True, exist_ok=True)
    arch = "arm64" if args.target == "aarch64" else args.target
    is_unsigned_name = "unsigned" in built.name.lower()
    final_name = f"stock-predict-{version}-{arch}-release"
    if is_unsigned_name and not signed_requested:
        final_name += "-unsigned"
    final_name += ".apk"
    dest = args.out_dir / final_name

    if is_unsigned_name and signed_requested:
        dest = args.out_dir / f"stock-predict-{version}-{arch}-release.apk"
        print(f"signing {built.name} → {dest.name}")
        sign_apk(built, dest, env)
    else:
        shutil.copy2(built, dest)
        print(f"copied {built} → {dest}")

    size_mb = dest.stat().st_size / (1024 * 1024)
    print()
    print("apk:")
    print(f"  path: {dest}")
    print(f"  size: {size_mb:.1f} MB")
    print(f"  version: {version}")
    print(f"  target: {args.target} ({arch})")
    print(f"  signed: {signed_requested and 'unsigned' not in dest.name}")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except subprocess.CalledProcessError as e:
        print(f"command failed ({e.returncode}): {e.cmd}", file=sys.stderr)
        raise SystemExit(e.returncode)
