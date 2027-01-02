"""構築済み SDK の照合と、別の作業場所での異常系を試す。"""
from pathlib import Path
import os
import shutil
import tempfile
import unittest

import build
import wayland
import windows

SOURCE = os.environ.get("REML_GUI_ANGLE_SDK")


@unittest.skipUnless(SOURCE, "REML_GUI_ANGLE_SDK を指定してください")
class SdkTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.sdk = Path(folder.name) / "試験 SDK"
        shutil.copytree(SOURCE, self.sdk)
        if (self.sdk / "lib/libEGL.dll").exists():
            self.libs, self.verify = windows.DLLS, windows.verify
        elif (self.sdk / "lib/libEGL.so").exists():
            self.libs, self.verify = wayland.LIBS, wayland.verify
        else:
            self.libs, self.verify = build.LIBS, build.verify

    def test_pin(self):
        expected = [build.digest(self.sdk / "lib" / name) for name in self.libs]
        self.assertEqual(self.verify(self.sdk), "bundle:" + ":".join(expected))

    def test_changed_library(self):
        with (self.sdk / "lib" / self.libs[1]).open("ab") as handle:
            handle.write(b"!")
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            self.verify(self.sdk)

    def test_missing_notice(self):
        (self.sdk / "notices/src/LICENSE").unlink()
        (self.sdk / "SHA256SUMS").write_text(build.inventory(self.sdk))
        with self.assertRaisesRegex(ValueError, "表示文書"):
            self.verify(self.sdk)

    def test_duplicate_via_link(self):
        try:
            (self.sdk / "extra").symlink_to(self.sdk / "lib", target_is_directory=True)
        except PermissionError:
            self.skipTest("ディレクトリへのリンクを作成できません")
        with self.assertRaisesRegex(ValueError, "リンク"):
            self.verify(self.sdk)

    def test_invalid_archive(self):
        (self.sdk / "angle.tar.gz").write_bytes(b"!")
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            build.prepare(self.sdk / "inputs", self.sdk)


if __name__ == "__main__":
    unittest.main()
