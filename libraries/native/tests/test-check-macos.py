"""macOS の移設検査。生成した小さな試験用バイナリだけを使う。"""
from pathlib import Path
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).with_name("check-macos.sh")


class BundleTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.bundle = Path(tmp.name) / "移設 CLI"
        (self.bundle / "notices/rust").mkdir(parents=True)
        (self.bundle / "lib").mkdir()
        for name in ("links.txt", "README.txt", "notices/rust/index.json"):
            (self.bundle / name).write_text("試験\n")
        (self.bundle / "mode.txt").write_text("cli\n")
        for name, flags in (("program", []), ("lib/test.dylib", ["-dynamiclib"])):
            file = self.bundle / name
            subprocess.run(["cc", *flags, "-x", "c", "-", "-o", file], check=True,
                           input=b"int main(void) { return 0; }\n")
            subprocess.run(["codesign", "--sign", "-", "--force", file],
                           check=True, capture_output=True)
        self.record()

    def record(self):
        data = subprocess.check_output(["sh", SCRIPT, "cli", self.bundle, "--list"])
        (self.bundle / "SHA256SUMS").write_bytes(data)

    def check(self, success, mode="cli"):
        result = subprocess.run(["sh", SCRIPT, mode, self.bundle], capture_output=True)
        self.assertEqual(result.returncode == 0, success, result.stderr)

    def test_inventory(self):
        self.check(True)
        self.check(False, "cpu")
        extra = self.bundle / "lib/追加.dylib"
        extra.write_bytes(b"unexpected")
        self.check(False)
        extra.unlink()
        (self.bundle / "links.txt").write_text("変更\n")
        self.check(False)

    def test_link(self):
        file = self.bundle / "README.txt"
        source = self.bundle.parent / "source"
        file.rename(source)
        file.symlink_to(source)
        self.check(False)

    def test_missing_signature(self):
        subprocess.run(["codesign", "--remove-signature", self.bundle / "program"], check=True)
        self.record()
        self.check(False)


if __name__ == "__main__":
    unittest.main()
