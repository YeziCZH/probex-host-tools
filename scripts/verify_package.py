#!/usr/bin/env python3
# SPDX-License-Identifier: BSD-3-Clause
"""Verify an archive built by this checkout and smoke-test its CLI."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

DESKTOP = Path(__file__).resolve().parents[1] / "desktop"
sys.path.insert(0, str(DESKTOP / "tools"))
from build_all_in_one import bundle_version


def verify(archive: Path) -> None:
    with tempfile.TemporaryDirectory() as tmp:
        if archive.suffix == ".zip":
            shutil.unpack_archive(archive, tmp)
        else:
            shutil.unpack_archive(archive, tmp, filter="data")
        root, = Path(tmp).iterdir()
        manifest = root / "BUILD-INFO.json"
        info = json.loads(manifest.read_text(encoding="utf-8"))
        revision = subprocess.check_output(["git", "rev-parse", "--short=12", "HEAD"], text=True).strip()
        if info["git_revision"] != revision or info["profile"] != "release":
            raise ValueError("Expected a release build of the current commit")
        expected_version = bundle_version(DESKTOP)
        if info["version"] != expected_version:
            raise ValueError(f"Expected bundle version {expected_version}, got {info['version']}")
        files = {}
        for path in root.rglob("*"):
            if path.is_file() and path != manifest:
                with path.open("rb") as stream:
                    files[path.relative_to(root).as_posix()] = hashlib.file_digest(stream, "sha256").hexdigest()
        if files != info["files"]:
            raise ValueError("Archive does not match BUILD-INFO.json")
        suffix = ".exe" if os.name == "nt" else ""
        binaries = ["probex-" + name + suffix for name in (
            "desktop", "spi-programmer", "fpga-programmer", "cli", "mcp", "gdbserver"
        )]
        helper = f"fpga/openFPGALoader{suffix}"
        if not suffix:
            binaries.append("probexd")
        for name in [*binaries, helper]:
            if name not in files or not os.access(root / name, os.X_OK):
                raise ValueError(f"Missing or non-executable binary: {name}")
        if not {"LICENSE", "THIRD_PARTY.md"} <= files.keys():
            raise ValueError("Missing license files")
        for name in binaries:
            expected = f"{Path(name).stem} {info['version']}"
            actual = subprocess.check_output([root / name, "--version"], text=True, timeout=30).strip()
            if actual != expected:
                raise ValueError(f"{name}: expected {expected!r}, got {actual!r}")
            print(actual)
        subprocess.run([root / f"probex-cli{suffix}", "--help"], check=True, timeout=30)
        subprocess.run([root / helper, "--version"], check=True, timeout=30)


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
