#!/usr/bin/env python3
"""CI Android APK package flow: align version with remote tags, bump, tag, push.

Resolves the next semver from local package.json vs remote v* tags, then
delegates to bump-version.py (--tag [--push]). Prefer this over hand-rolling
the package skill checklist.
"""
from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BUMP = ROOT / "scripts" / "bump-version.py"
WORKFLOW_FILE = "android-apk.yml"
SEMVER_CORE = re.compile(r"^(\d+)\.(\d+)\.(\d+)$")
TAG_RE = re.compile(r"(?:^|refs/tags/)v(\d+\.\d+\.\d+)$")
GITHUB_REMOTE_RE = re.compile(
    r"(?:github\.com[:/]|git@github\.com:)(?P<owner>[^/]+)/(?P<repo>[^/.]+)"
)


def run(
    args: list[str],
    *,
    check: bool = True,
    cwd: Path = ROOT,
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        args,
        cwd=cwd,
        check=check,
        text=True,
        capture_output=True,
    )


def parse_semver(version: str) -> tuple[int, int, int]:
    m = SEMVER_CORE.match(version.strip().lstrip("v"))
    if not m:
        raise SystemExit(f"invalid X.Y.Z semver: {version!r}")
    return int(m.group(1)), int(m.group(2)), int(m.group(3))


def bump_patch(version: str) -> str:
    major, minor, patch = parse_semver(version)
    return f"{major}.{minor}.{patch + 1}"


def read_current() -> str:
    proc = run([sys.executable, str(BUMP), "--get"])
    return proc.stdout.strip()


def list_remote_tag_versions() -> list[str]:
    proc = run(["git", "ls-remote", "--tags", "origin", "v*"], check=False)
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr or proc.stdout or "")
        raise SystemExit(f"git ls-remote failed ({proc.returncode})")
    versions: list[str] = []
    for line in proc.stdout.splitlines():
        # skip peeled ^{} lines
        if "^{}" in line:
            continue
        parts = line.split()
        if len(parts) < 2:
            continue
        ref = parts[1]
        m = TAG_RE.search(ref)
        if m:
            versions.append(m.group(1))
    versions.sort(key=parse_semver)
    return versions


def list_local_tag_versions(limit: int = 5) -> list[str]:
    proc = run(["git", "tag", "-l", "v*", "--sort=-v:refname"], check=False)
    if proc.returncode != 0:
        return []
    out: list[str] = []
    for line in proc.stdout.splitlines():
        m = TAG_RE.search(line.strip())
        if m:
            out.append(m.group(1))
        if len(out) >= limit:
            break
    return out


def resolve_next_version(current: str, remote_latest: str | None) -> tuple[str, str]:
    """Return (next_version, reason)."""
    if remote_latest is None:
        nxt = bump_patch(current)
        return nxt, f"no remote v* tags; auto from local {current} -> {nxt}"

    cur_t = parse_semver(current)
    rem_t = parse_semver(remote_latest)

    if cur_t == rem_t:
        nxt = bump_patch(current)
        return nxt, f"aligned with remote v{remote_latest}; auto -> {nxt}"

    if cur_t < rem_t:
        nxt = bump_patch(remote_latest)
        return (
            nxt,
            f"local {current} behind remote v{remote_latest}; explicit -> {nxt}",
        )

    # local ahead of remote: already bumped, reuse current without +1
    return (
        current,
        f"local {current} ahead of remote v{remote_latest}; tag current (no bump)",
    )


def print_plan(
    *,
    current: str,
    remote_latest: str | None,
    local_recent: list[str],
    next_version: str,
    reason: str,
    do_push: bool,
    dry_run: bool,
) -> None:
    print("package-android plan")
    print(f"  current:        {current}")
    print(f"  remote latest:  {('v' + remote_latest) if remote_latest else '(none)'}")
    if local_recent:
        print(f"  local recent:   {', '.join('v' + v for v in local_recent)}")
    print(f"  next:           {next_version}")
    print(f"  reason:         {reason}")
    print(f"  push:           {do_push}")
    print(f"  dry-run:        {dry_run}")


def already_at_version(current: str, next_version: str) -> bool:
    return parse_semver(current) == parse_semver(next_version)


def tag_exists_local(tag: str) -> bool:
    proc = run(["git", "tag", "-l", tag], check=False)
    return bool(proc.stdout.strip())


def tag_exists_remote(tag: str) -> bool:
    proc = run(["git", "ls-remote", "--tags", "origin", tag], check=False)
    if proc.returncode != 0:
        return False
    for line in proc.stdout.splitlines():
        if "^{}" in line:
            continue
        if line.split() and tag in line.split()[-1]:
            return True
    return False


def run_bump(next_version: str, *, do_push: bool) -> None:
    """Delegate to bump-version.py (rewrite version files + annotated tag [+ push])."""
    cmd = [sys.executable, str(BUMP), next_version, "--tag"]
    if do_push:
        cmd.append("--push")
    print(f"run: {' '.join(cmd)}")
    proc = subprocess.run(cmd, cwd=ROOT)
    if proc.returncode != 0:
        raise SystemExit(proc.returncode)


def github_repo_slug() -> str | None:
    proc = run(["git", "remote", "get-url", "origin"], check=False)
    if proc.returncode != 0:
        return None
    m = GITHUB_REMOTE_RE.search(proc.stdout.strip())
    if not m:
        return None
    return f"{m.group('owner')}/{m.group('repo')}"


def github_urls(tag: str) -> dict[str, str]:
    """Stable browser links for tag / release / workflow (no gh auth required)."""
    slug = github_repo_slug()
    if not slug:
        return {}
    base = f"https://github.com/{slug}"
    return {
        "tag": f"{base}/releases/tag/{tag}",
        "release": f"{base}/releases/tag/{tag}",
        "ci_workflow": f"{base}/actions/workflows/{WORKFLOW_FILE}",
    }


def find_ci_run_url(tag: str, *, attempts: int = 10, delay_s: float = 2.0) -> str | None:
    """Best-effort: resolve the Actions run URL for this tag push."""
    for _ in range(attempts):
        proc = run(
            [
                "gh",
                "run",
                "list",
                f"--workflow={WORKFLOW_FILE}",
                "--branch",
                tag,
                "--limit",
                "1",
                "--json",
                "url,status,conclusion,databaseId,headBranch",
            ],
            check=False,
        )
        if proc.returncode == 0 and proc.stdout.strip():
            try:
                rows = json.loads(proc.stdout)
            except json.JSONDecodeError:
                rows = []
            if rows and rows[0].get("url"):
                return str(rows[0]["url"])
        time.sleep(delay_s)
    return None


def verify(tag: str, do_push: bool) -> str | None:
    """Verify tags; return CI run URL when push+gh succeed."""
    print(f"verify: local tag {tag}")
    if not tag_exists_local(tag):
        raise SystemExit(f"local tag missing after package: {tag}")
    if do_push:
        print(f"verify: remote tag {tag}")
        if not tag_exists_remote(tag):
            raise SystemExit(f"remote tag missing after push: {tag}")
        print("verify: remote tag ok")
        print("verify: waiting for Android APK workflow run…")
        ci_run = find_ci_run_url(tag)
        if ci_run:
            print(f"verify: CI run found")
            return ci_run
        print("note: CI run not listed yet (gh missing/unauth or still queued)")
    return None


def print_links(
    version: str,
    *,
    do_push: bool,
    ci_run_url: str | None,
) -> None:
    tag = f"v{version}"
    urls = github_urls(tag)
    print()
    print("links:")
    if urls.get("tag"):
        print(f"  tag:      {urls['tag']}")
        print(f"  release:  {urls['release']}")
    else:
        print(f"  tag:      {tag} (could not resolve github remote)")
    if ci_run_url:
        print(f"  ci:       {ci_run_url}")
    elif urls.get("ci_workflow"):
        print(f"  ci:       {urls['ci_workflow']}")
        if do_push:
            print("            (workflow page; open latest run for this tag)")
    else:
        print("  ci:       (unknown — set git remote origin to GitHub)")
    print()
    print("artifacts:")
    print("  name: stock-predict-android-apk")
    print(f"  file: stock-predict-{version}-arm64.apk")
    if not do_push:
        print("  note: tag/CI links apply after --push")


def main() -> int:
    parser = argparse.ArgumentParser(
        description=(
            "Package StockPredict Android APK via CI: resolve next version from "
            "remote tags, bump + annotated tag, optionally push to trigger Android APK."
        )
    )
    parser.add_argument(
        "version",
        nargs="?",
        help="Explicit next version (0.1.6 / v0.1.6). Omit to resolve from remote tags.",
    )
    parser.add_argument(
        "--push",
        action="store_true",
        help="Push branch + tag (triggers Android APK CI). Required for CI release.",
    )
    parser.add_argument(
        "--no-push",
        action="store_true",
        help="Bump + tag only; do not push (default if --push omitted).",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print resolved plan only; do not bump/tag/push",
    )
    args = parser.parse_args()

    if args.push and args.no_push:
        raise SystemExit("use either --push or --no-push, not both")

    do_push = bool(args.push)
    if not args.push and not args.no_push:
        # Default: no push unless explicitly requested (matches skill safety).
        do_push = False

    if not BUMP.is_file():
        raise SystemExit(f"missing {BUMP}")

    current = read_current()
    remote_versions = list_remote_tag_versions()
    remote_latest = remote_versions[-1] if remote_versions else None
    local_recent = list_local_tag_versions(5)

    if args.version:
        major, minor, patch = parse_semver(args.version)
        next_version = f"{major}.{minor}.{patch}"
        reason = f"explicit version {next_version}"
    else:
        next_version, reason = resolve_next_version(current, remote_latest)

    tag = f"v{next_version}"
    print_plan(
        current=current,
        remote_latest=remote_latest,
        local_recent=local_recent,
        next_version=next_version,
        reason=reason,
        do_push=do_push,
        dry_run=args.dry_run,
    )

    if tag_exists_remote(tag) or tag_exists_local(tag):
        where = []
        if tag_exists_local(tag):
            where.append("local")
        if tag_exists_remote(tag):
            where.append("remote")
        raise SystemExit(
            f"tag {tag} already exists ({', '.join(where)}); "
            "pick another version or re-run Actions without a new tag"
        )

    if args.dry_run:
        print("dry-run: no changes")
        print_links(next_version, do_push=do_push, ci_run_url=None)
        return 0

    if already_at_version(current, next_version):
        print(f"note: package.json already at {next_version}; will tag as-is")

    run_bump(next_version, do_push=do_push)
    ci_run_url = verify(tag, do_push)
    print_links(next_version, do_push=do_push, ci_run_url=ci_run_url)

    if not do_push:
        print()
        print("next: re-run with --push to publish tag and trigger Android APK CI")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
