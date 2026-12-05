"""Signing keys for scripts that drive Botty Shop.

Every write is signed. A command that records an author or observer signs
with the key of that name; other writes sign as BOTTY_SHOP_SIGNER. Keys live
in BOTTY_SHOP_KEYS, by default botty-shop/keys in the user's config directory.
"""

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def shop_binary():
    """BOTTY_SHOP_BIN, else the checkout's debug build, else botty-shop on PATH."""
    built = ROOT / "target/debug/botty-shop"
    if os.environ.get("BOTTY_SHOP_BIN"):
        return os.environ["BOTTY_SHOP_BIN"]
    return str(built) if built.exists() else shutil.which("botty-shop") or str(built)


def isolate(signer="maker"):
    """Keep this process's keys in a fresh directory and sign as `signer`."""
    os.environ["BOTTY_SHOP_KEYS"] = tempfile.mkdtemp(prefix="botty-shop-keys-")
    os.environ["BOTTY_SHOP_SIGNER"] = signer
    ensure(signer)


def ensure(*names, binary=None):
    """Create a local key for each name that has none."""
    binary = binary or shop_binary()
    for name in names:
        shown = subprocess.run([binary, "key", "show", name], capture_output=True, text=True)
        if shown.returncode:
            subprocess.run([binary, "key", "new", name], capture_output=True, check=True)


def trust(project, *names, roles=(), binary=None):
    """Pin each name's local key in a project's botty.json with `roles`.

    A catalog that pins nobody yet first pins BOTTY_SHOP_SIGNER as its
    release manager, as `init` does.
    """
    binary = binary or shop_binary()
    signer = os.environ["BOTTY_SHOP_SIGNER"]
    ensure(signer, *names, binary=binary)
    catalog = json.loads((Path(project) / "botty.json").read_text())

    def pin(who, *flags):
        subprocess.run(
            [binary, "--project", str(project), "trust", *who, *flags],
            capture_output=True,
            text=True,
            check=True,
        )

    if not catalog.get("signers"):
        pin([signer], "--role", "release-manager")
    if names:
        pin(list(names), *[f for r in roles for f in ("--role", r)])
