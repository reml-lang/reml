"""Windows 向け試験の出力選択と AOT 起動引数を全ホストで検査する。"""
import json
from pathlib import Path
import runpy
import tempfile
import unittest
from unittest.mock import patch

import windows_stage as stage

runner = runpy.run_path(str(Path(__file__).with_name("run-link-windows.py")))


class WindowsRunner(unittest.TestCase):
    def test_archives(self):
        with tempfile.TemporaryDirectory(prefix="実行 物") as directory:
            out = Path(directory).resolve()
            rust = out / "runtime.lib"
            native = out / "native-build/reml_runtime.lib"
            native.parent.mkdir()
            rust.touch()
            native.touch()
            artifact = dict(reason="compiler-artifact", target=dict(name="reml_runtime"),
                            package_id="runtime", filenames=[str(rust), "runtime.dll.lib"])
            build = dict(reason="build-script-executed", package_id="runtime", out_dir=str(out))
            self.assertEqual(runner["archives"]([artifact, build]), (str(native), str(rust)))
            for invalid in [[artifact, build, build], [artifact, dict(build, package_id="other")],
                            [dict(artifact, filenames=[str(native)]), build]]:
                with self.assertRaises(ValueError):
                    runner["archives"](invalid)

    def test_gui_link_environment_is_separate(self):
        env = {"REML_RUNTIME_PATH": "c.lib", "REML_RUST_RUNTIME_PATH": "rust.lib",
               "REML_GUI_RESKIA_BUILD_DIR": "GUI", "PATH": "bin"}
        names = [f"system_gui_{name}_through_public_aot" for name in ("canvas", "tickets", "game")]
        listing = "\n".join(f"{name}: test" for name in names)
        exe = dict(executable="test.exe", target=dict(name="profile_gpu_gui"))
        run = runner["run_aot"]
        with patch.dict(run.__globals__, build_tests=self.build_test), \
                patch("subprocess.check_output", return_value=listing) as output, \
                patch("subprocess.run") as invoke:
            self.programs = [exe]
            run(env, "aot")
            self.assertEqual([call.args[0][3] for call in invoke.call_args_list], names)
            for call in invoke.call_args_list:
                self.assertTrue(call.kwargs["check"])
                self.assertEqual(call.kwargs["env"], env)
            output.return_value = ""
            with self.assertRaises(ValueError):
                run(env, "aot")
            output.return_value = "build_desktop_examples: test"
            run(env, "examples")
            self.assertEqual(invoke.call_args.args[0][3], "build_desktop_examples")
            self.programs = [exe, exe]
            with self.assertRaises(ValueError):
                run(env, "examples")

    def test_measurement_requires_three_complete_trials(self):
        measure = runner["run_measurements"]
        log = "\n".join("計測 " + item for item in (
            "初回内訳 アプリ=0ms EGL設定=0ms 窓=0ms 描画方式=0ms 文字=0ms 描画=1ms",
            "Cpu 初回提示要求=1ms", "Win32 192×128 倍率=1", "待機2秒 イベント=0",
            "更新=128 省略=0", "合成起床から提示要求 n=120 中央値=1ms",
            "ゲーム描画 n=120 中央値=1ms"))
        messages = [dict(executable="measure.exe", target=dict(name="gui_events"))]
        with patch("subprocess.check_output", return_value=log) as output, patch("builtins.print"):
            measure({}, messages)
            self.assertEqual(output.call_count, 3)
            with self.assertRaises(ValueError):
                measure({"REML_GUI_ANGLE_INCLUDE_DIR": "include"}, messages)
            output.return_value = log.replace("初回内訳", "欠落")
            with self.assertRaises(ValueError):
                measure({}, messages)
            output.return_value = log.replace("n=120", "n=1")
            with self.assertRaises(ValueError):
                measure({}, messages)

    def build_test(self, manifest, target, env, features):
        self.assertEqual(manifest, "tools/reml/Cargo.toml")
        self.assertEqual(target, "profile_gpu_gui")
        self.assertEqual(env, {"PATH": "bin"})
        self.assertIn("reml_contracts/windows-gui-probe", features)
        return self.programs


class WindowsStage(unittest.TestCase):
    def test_reskia_exports(self):
        with tempfile.TemporaryDirectory() as directory, patch("subprocess.check_output") as read:
            build = Path(directory)
            dll = build / "libreskia.dll"
            for gpu in (False, True):
                names = ["SkSurfaces_WrapPixels"]
                if gpu:
                    names.append("Reskia_GaneshContext_MakeGLES")
                (build / "reskia.def").write_text("LIBRARY libreskia.dll\nEXPORTS\n" + "\n".join(names))
                names.append("reml_typeface_from_directwrite")
                read.return_value = "".join(f"  Name: {name}\n" for name in names)
                stage.check_exports(build, dll, gpu)
                with self.assertRaises(ValueError):
                    stage.check_exports(build, dll, not gpu)
                read.return_value += "  Name: Extra\n"
                with self.assertRaises(ValueError):
                    stage.check_exports(build, dll, gpu)

    def test_pe_headers(self):
        info = "Format: COFF-x86-64\nArch: x86_64\nImport {\n  Name: KERNEL32.dll\n}\n"
        with patch("subprocess.check_output", return_value=info) as read:
            self.assertEqual(stage.imports(Path("例.exe")), {"kernel32.dll"})
            for old, new in [("x86_64", "aarch64"), ("KERNEL32", "../other"), ("Name:", "Symbol:")]:
                read.return_value = info.replace(old, new)
                with self.assertRaises(ValueError):
                    stage.imports(Path("例.exe"))

    def test_dependencies(self):
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory)
            for name in ("canvas.exe", "libreskia.dll"):
                (out / name).touch()
            deps = {"canvas.exe": {"libreskia.dll"}, "libreskia.dll": {"vcruntime140.dll"}}
            with patch.object(stage, "imports", side_effect=lambda p: deps[p.name]):
                check = lambda: stage.check_links(out, ["canvas.exe"], {"libreskia.dll"})
                self.assertEqual(check()["external"], ["vcruntime140.dll"])
                for name, extra in (("libreskia.dll", "libegl.dll"),
                                    ("canvas.exe", "libglesv2.dll"),
                                    ("canvas.exe", "accesskit.dll")):
                    deps[name].add(extra)
                    with self.assertRaises(ValueError):
                        check()
                    deps[name].remove(extra)
                (out / "libreskia.dll").unlink()
                with self.assertRaises(ValueError):
                    check()

    def test_source_sdk_does_not_use_test_binaries(self):
        with tempfile.TemporaryDirectory() as directory:
            sdk = Path(directory).resolve()
            (sdk / "include").mkdir()
            (sdk / "lib").mkdir()
            (sdk / "notices").mkdir()
            (sdk / "SHA256SUMS").write_text("test")
            for name in stage.ANGLE:
                (sdk / "lib" / name).write_bytes(name.encode())
            env = {"REML_GUI_ANGLE_SDK": str(sdk), "REML_GUI_ANGLE_INCLUDE_DIR": str(sdk / "include")}
            pin = "bundle:" + ":".join(stage.digest(sdk / "lib" / name) for name in stage.ANGLE)
            with patch.object(stage.subprocess, "check_output", return_value=pin):
                stage.angle_files(sdk / "out", "gpu-source", env)
                self.assertTrue((sdk / "out/notices/angle/SDK-SHA256SUMS").is_file())
                (sdk / "lib" / stage.ANGLE[0]).write_bytes(b"!")
                with self.assertRaisesRegex(ValueError, "固定値"):
                    stage.angle_files(sdk / "bad", "gpu-source", env)
                env["REML_GUI_ANGLE_INCLUDE_DIR"] = str(sdk)
                with self.assertRaisesRegex(ValueError, "ヘッダー"):
                    stage.angle_files(sdk / "bad-header", "gpu-source", env)

    def test_move_and_verify(self):
        with tempfile.TemporaryDirectory(prefix="日本語 ") as directory:
            root = Path(directory).resolve()
            out = root / "元"
            out.mkdir()
            dll = "lib/libGLESv2.dll"
            for name in (*stage.EXAMPLES, "libreskia.dll", dll, "lib/libEGL.dll"):
                (out / name).parent.mkdir(exist_ok=True)
                (out / name).write_bytes(b"test")
            files = {p.relative_to(out).as_posix(): stage.digest(p) for p in out.rglob("*") if p.is_file()}
            data = dict(mode="gpu-test", programs=stage.EXAMPLES, files=files)
            index = out / "manifest.json"
            index.write_text(json.dumps(data))
            sha = stage.digest(index)
            dest = out.rename(root / "移設 後")
            self.assertEqual(stage.verify(dest, sha), ("gpu-test", stage.EXAMPLES))
            with self.assertRaises(ValueError):
                stage.verify(dest, "0" * 64)
            (dest / dll).unlink()
            with self.assertRaises(ValueError):
                stage.verify(dest, sha)
            (dest / dll).write_bytes(b"test2")
            with self.assertRaises(ValueError):
                stage.verify(dest, sha)
            (dest / dll).write_bytes(b"test")
            (dest / "extra.dll").touch()
            with self.assertRaises(ValueError):
                stage.verify(dest, sha)
            (dest / "extra.dll").unlink()
            index = dest / "manifest.json"
            index.write_text(json.dumps(dict(data, mode="cpu")))
            with self.assertRaises(ValueError):
                stage.verify(dest, stage.digest(index))

    def test_notices(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            doc = root / "LICENSE"
            doc.write_bytes(b"notice")
            index = root / "index.json"
            package = dict(files=[dict(path="LICENSE", sha256=stage.digest(doc))])
            data = dict(target=stage.TARGET, component="runtime", missing=[],
                        lock_sha256=stage.digest(Path("runtime/Cargo.lock")),
                        packages=dict(dependency=package))
            for key, value in (("target", "aarch64-apple-darwin"), ("component", "execution"),
                               ("missing", ["dependency"]), ("lock_sha256", "0")):
                index.write_text(json.dumps(dict(data, **{key: value})))
                with self.assertRaises(ValueError):
                    stage.rust_notices(root, "runtime", root / "out")
            index.write_text(json.dumps(data))
            stage.rust_notices(root, "runtime", root / "out")
            cli = dict(data, component="execution",
                       lock_sha256=stage.digest(Path("tools/reml/Cargo.lock")))
            index.write_text(json.dumps(cli))
            stage.rust_notices(root, "execution", root / "cli")
            index.write_text(json.dumps(data))
            doc.write_bytes(b"changed")
            with self.assertRaises(ValueError):
                stage.rust_notices(root, "runtime", root / "changed")


if __name__ == "__main__":
    unittest.main()
