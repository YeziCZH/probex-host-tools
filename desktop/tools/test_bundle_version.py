# SPDX-License-Identifier: BSD-3-Clause
import os
from pathlib import Path
import tomllib
import unittest
from unittest.mock import patch

from build_all_in_one import bundle_version


class BundleVersionTests(unittest.TestCase):
    desktop = Path(__file__).resolve().parents[1]

    def test_tag_overrides_desktop_version(self):
        for tag in ("v0.2.1", "v1.2.3-rc.1", "v1.2.3+build.42"):
            with self.subTest(tag=tag), patch.dict(os.environ, GITHUB_REF_TYPE="tag", GITHUB_REF_NAME=tag):
                self.assertEqual(bundle_version(self.desktop), tag[1:])

    def test_branch_keeps_desktop_version(self):
        with (self.desktop / "Cargo.toml").open("rb") as stream:
            expected = tomllib.load(stream)["package"]["version"]
        with patch.dict(os.environ, GITHUB_REF_TYPE="branch", GITHUB_REF_NAME="v9.0.0"):
            self.assertEqual(bundle_version(self.desktop), expected)

    def test_invalid_tag_cannot_fall_back_or_form_a_path(self):
        for tag in ("", "v", "v1/invalid"):
            with self.subTest(tag=tag), patch.dict(os.environ, GITHUB_REF_TYPE="tag", GITHUB_REF_NAME=tag):
                with self.assertRaises(ValueError):
                    bundle_version(self.desktop)


if __name__ == "__main__":
    unittest.main()
