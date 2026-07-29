#!/usr/bin/env python3
"""Patch gen/android for reliable local builds (mirrors + old-Windows Gradle compat).

gen/android is gitignored; safe to mutate for this machine only.
"""
from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ANDROID_ROOT = ROOT / "src-tauri" / "gen" / "android"

COMPAT_GRADLE = "8.11.1"
COMPAT_AGP = "8.9.2"
# Gradle fileevents (8.12+) needs Windows 10 1709+ (build >= 16299)
WIN_FILEEVENTS_MIN_BUILD = 16299

ALIYUN = [
    "https://maven.aliyun.com/repository/google",
    "https://maven.aliyun.com/repository/central",
    "https://maven.aliyun.com/repository/public",
    "https://maven.aliyun.com/repository/gradle-plugin",
]


def write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text.replace("\r\n", "\n"), encoding="utf-8", newline="\n")


def windows_build_number() -> int | None:
    if sys.platform != "win32":
        return None
    try:
        import winreg

        with winreg.OpenKey(
            winreg.HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        ) as key:
            build, _ = winreg.QueryValueEx(key, "CurrentBuild")
            return int(str(build))
    except OSError:
        return None


def need_compat_gradle(mode: str) -> bool:
    if mode == "on":
        return True
    if mode == "off":
        return False
    build = windows_build_number()
    if build is None:
        return False
    return build < WIN_FILEEVENTS_MIN_BUILD


def maven_block_kts(indent: str = "        ") -> str:
    lines = [f'{indent}maven {{ url = uri("{url}") }}' for url in ALIYUN]
    lines.append(f"{indent}google()")
    lines.append(f"{indent}mavenCentral()")
    return "\n".join(lines)


def maven_block_groovy(indent: str = "        ") -> str:
    lines = [f"{indent}maven {{ url '{url}' }}" for url in ALIYUN]
    lines.append(f"{indent}google()")
    lines.append(f"{indent}mavenCentral()")
    lines.append(f"{indent}gradlePluginPortal()")
    return "\n".join(lines)


def patch_settings_gradle(path: Path) -> None:
    text = path.read_text(encoding="utf-8") if path.is_file() else ""
    # strip UTF-8 BOM if present
    if text.startswith("\ufeff"):
        text = text.lstrip("\ufeff")
    if "maven.aliyun.com" in text and "pluginManagement" in text:
        print(f"settings.gradle mirrors already present")
        return
    body = text
    # keep include / apply lines at end
    include_part = ""
    for line in text.splitlines():
        if line.strip().startswith("include ") or line.strip().startswith("apply "):
            include_part += line + "\n"
    if not include_part.strip():
        include_part = "include ':app'\n\napply from: 'tauri.settings.gradle'\n"
    content = f"""pluginManagement {{
    repositories {{
{maven_block_groovy()}
    }}
}}

{include_part.rstrip()}
"""
    write_text(path, content + "\n")
    print(f"wrote {path} (Aliyun pluginManagement)")


def patch_root_build_gradle_kts(path: Path, *, compat: bool) -> None:
    agp = COMPAT_AGP if compat else "8.11.0"
    content = f"""buildscript {{
    repositories {{
{maven_block_kts()}
        maven {{ url = uri("https://maven.aliyun.com/repository/gradle-plugin") }}
    }}
    dependencies {{
        classpath("com.android.tools.build:gradle:{agp}")
        classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:1.9.25")
    }}
}}

allprojects {{
    repositories {{
{maven_block_kts()}
    }}
}}

tasks.register("clean").configure {{
    delete("build")
}}
"""
    write_text(path, content)
    print(f"wrote {path} (AGP {agp}, mirrors)")


def patch_buildsrc_build_gradle_kts(path: Path, *, compat: bool) -> None:
    agp = COMPAT_AGP if compat else "8.11.0"
    content = f"""plugins {{
    `kotlin-dsl`
}}

gradlePlugin {{
    plugins {{
        create("pluginsForCoolKids") {{
            id = "rust"
            implementationClass = "RustPlugin"
        }}
    }}
}}

repositories {{
{maven_block_kts("    ")}
    maven {{ url = uri("https://maven.aliyun.com/repository/gradle-plugin") }}
}}

dependencies {{
    compileOnly(gradleApi())
    implementation("com.android.tools.build:gradle:{agp}")
}}
"""
    write_text(path, content)
    print(f"wrote {path} (AGP {agp}, mirrors)")


def patch_wrapper_properties(path: Path, *, compat: bool) -> None:
    if not path.is_file():
        raise SystemExit(f"missing {path}")
    text = path.read_text(encoding="utf-8")
    if text.startswith("\ufeff"):
        text = text.lstrip("\ufeff")
    if not compat:
        print("gradle wrapper: leave version (compat off)")
        return
    url = (
        f"https\\://mirrors.cloud.tencent.com/gradle/gradle-{COMPAT_GRADLE}-bin.zip"
    )
    new_text, n = re.subn(
        r"distributionUrl=.*",
        f"distributionUrl={url}",
        text,
        count=1,
    )
    if n == 0:
        raise SystemExit(f"no distributionUrl in {path}")
    write_text(path, new_text if new_text.endswith("\n") else new_text + "\n")
    print(f"pinned Gradle wrapper -> {COMPAT_GRADLE}")


def patch_disable_release_minify(path: Path) -> None:
    """Tauri Android often crashes/blank-screens with R8 minify + thin keep rules."""
    if not path.is_file():
        raise SystemExit(f"missing {path}")
    text = path.read_text(encoding="utf-8")
    if text.startswith("\ufeff"):
        text = text.lstrip("\ufeff")

    marker = 'getByName("release")'
    idx = text.find(marker)
    if idx < 0:
        raise SystemExit(f"no release buildType in {path}")
    # Limit edits to the release block (until next getByName or closing of buildTypes).
    rest = text[idx:]
    end_rel = re.search(r"\n        getByName\(", rest[len(marker) :])
    end_bt = re.search(r"\n    \}\s*\n    kotlinOptions", rest)
    cut = len(rest)
    if end_rel:
        cut = min(cut, len(marker) + end_rel.start())
    if end_bt:
        cut = min(cut, end_bt.start())
    block = rest[:cut]
    if "isMinifyEnabled = false" in block and "isMinifyEnabled = true" not in block:
        print(f"release minify already disabled in {path.name}")
        return
    new_block, n = re.subn(
        r"isMinifyEnabled\s*=\s*true",
        "isMinifyEnabled = false",
        block,
        count=1,
    )
    if n == 0:
        raise SystemExit(f"failed to disable release minify in {path}")
    write_text(path, text[:idx] + new_block + rest[cut:])
    print(f"disabled release isMinifyEnabled in {path}")


def patch_gradle_properties(path: Path) -> None:
    lines: list[str] = []
    if path.is_file():
        lines = path.read_text(encoding="utf-8").splitlines()
    wanted = {
        "org.gradle.jvmargs": "-Xmx2048m -Dfile.encoding=UTF-8",
        "org.gradle.vfs.watch": "false",
        "org.gradle.native": "false",
        "systemProp.org.gradle.native": "false",
        "android.useAndroidX": "true",
        "kotlin.code.style": "official",
        "android.nonTransitiveRClass": "true",
        "android.nonFinalResIds": "false",
    }
    keys_seen: set[str] = set()
    out: list[str] = []
    for line in lines:
        if "=" in line and not line.strip().startswith("#"):
            key = line.split("=", 1)[0].strip()
            if key in wanted:
                out.append(f"{key}={wanted[key]}")
                keys_seen.add(key)
                continue
        out.append(line)
    for key, val in wanted.items():
        if key not in keys_seen:
            out.append(f"{key}={val}")
    write_text(path, "\n".join(out).rstrip() + "\n")
    print(f"updated {path}")


def apply(*, compat_mode: str = "auto") -> None:
    if not ANDROID_ROOT.is_dir():
        raise SystemExit(f"missing {ANDROID_ROOT} — run android init first")
    compat = need_compat_gradle(compat_mode)
    build = windows_build_number()
    print(
        f"gradle local patch: compat={compat}"
        + (f" (Windows build {build})" if build is not None else "")
    )
    patch_settings_gradle(ANDROID_ROOT / "settings.gradle")
    patch_root_build_gradle_kts(ANDROID_ROOT / "build.gradle.kts", compat=compat)
    patch_buildsrc_build_gradle_kts(
        ANDROID_ROOT / "buildSrc" / "build.gradle.kts",
        compat=compat,
    )
    patch_wrapper_properties(
        ANDROID_ROOT / "gradle" / "wrapper" / "gradle-wrapper.properties",
        compat=compat,
    )
    patch_gradle_properties(ANDROID_ROOT / "gradle.properties")
    patch_disable_release_minify(ANDROID_ROOT / "app" / "build.gradle.kts")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--compat-gradle",
        choices=("auto", "on", "off"),
        default="auto",
        help="pin Gradle 8.11.1 + AGP 8.9.2 (auto: Windows < 1709)",
    )
    args = ap.parse_args()
    apply(compat_mode=args.compat_gradle)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
