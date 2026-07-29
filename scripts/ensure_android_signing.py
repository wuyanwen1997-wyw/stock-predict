#!/usr/bin/env python3
"""Ensure signing/ exists (optional create) and apply to gen/android."""
from __future__ import annotations

import argparse
import base64
import secrets
import string
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SIGNING = ROOT / "signing"
JKS = SIGNING / "upload-keystore.jks"
PROPS = SIGNING / "keystore.properties"
CREDS = SIGNING / "credentials.env"
APPLY = ROOT / "scripts" / "apply_android_signing.py"
DEFAULT_ALIAS = "upload"


def _password(length: int = 24) -> str:
    alphabet = string.ascii_letters + string.digits
    return "".join(secrets.choice(alphabet) for _ in range(length))


def _find_keytool() -> str:
    java_home = Path(sys.getenv("JAVA_HOME") or "")
    candidates = [
        java_home / "bin" / "keytool.exe",
        java_home / "bin" / "keytool",
    ]
    for c in candidates:
        if c.is_file():
            return str(c)
    return "keytool"


def create_signing(*, alias: str = DEFAULT_ALIAS, force: bool = False) -> None:
    SIGNING.mkdir(parents=True, exist_ok=True)
    if JKS.is_file() and not force:
        print(f"keep existing {JKS}")
        return
    if JKS.is_file() and force:
        JKS.unlink()

    password = _password()
    store_file = JKS.resolve().as_posix()
    keytool = _find_keytool()
    cmd = [
        keytool,
        "-genkeypair",
        "-v",
        "-keystore",
        str(JKS),
        "-storetype",
        "JKS",
        "-keyalg",
        "RSA",
        "-keysize",
        "2048",
        "-validity",
        "10000",
        "-alias",
        alias,
        "-storepass",
        password,
        "-keypass",
        password,
        "-dname",
        "CN=StockPredict, OU=Mobile, O=StockPredict, L=Unknown, ST=Unknown, C=CN",
    ]
    subprocess.run(cmd, check=True)
    PROPS.write_text(
        f"storeFile={store_file}\nkeyAlias={alias}\npassword={password}\n",
        encoding="utf-8",
        newline="\n",
    )
    b64 = base64.b64encode(JKS.read_bytes()).decode("ascii")
    CREDS.write_text(
        f"ANDROID_KEY_ALIAS={alias}\n"
        f"ANDROID_KEY_PASSWORD={password}\n"
        f"ANDROID_KEY_BASE64={b64}\n",
        encoding="utf-8",
        newline="\n",
    )
    print(f"created {JKS}")
    print(f"wrote {PROPS.name} + {CREDS.name} (gitignored; do not commit)")


def apply_signing() -> int:
    if not PROPS.is_file():
        print(f"missing {PROPS}", file=sys.stderr)
        return 1
    return subprocess.run([sys.executable, str(APPLY)], cwd=ROOT).returncode


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--create",
        action="store_true",
        help="create signing/upload-keystore.jks if missing",
    )
    ap.add_argument(
        "--force-create",
        action="store_true",
        help="recreate keystore even if present (breaks update path)",
    )
    ap.add_argument("--alias", default=DEFAULT_ALIAS)
    ap.add_argument(
        "--apply-only",
        action="store_true",
        help="only copy/patch into gen/android (require existing signing/)",
    )
    args = ap.parse_args()

    if args.force_create:
        create_signing(alias=args.alias, force=True)
    elif args.create:
        if not PROPS.is_file() or not JKS.is_file():
            create_signing(alias=args.alias, force=False)
        else:
            print(f"signing already present: {SIGNING}")
    elif args.apply_only:
        pass
    elif not PROPS.is_file():
        print(
            f"missing {PROPS}\n"
            "  restore from backup / CI secrets, or pass --create",
            file=sys.stderr,
        )
        return 1

    return apply_signing()


if __name__ == "__main__":
    raise SystemExit(main())
