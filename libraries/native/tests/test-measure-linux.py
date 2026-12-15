"""デスクトップの計測ログと比較順の検査。実窓は不要。"""
import contextlib
import io
import json
from pathlib import Path
import runpy
import unittest
from unittest.mock import patch

runner = runpy.run_path(str(Path(__file__).with_name("measure-linux.py")))
timings = runner["timings"]

LOG = """計測 Gpu 初回提示要求=21.001ms
計測 初回内訳 アプリ=1ms EGL設定=2ms 窓=3ms 描画方式=4ms 文字=5ms 描画=6ms
計測 待機2秒 イベント=0 再描画=0 起床通知=0 自発的切替=1 非自発的切替=0
計測 更新=128 省略=0 最大常駐量=123KiB
計測 合成起床から提示要求 n=120 中央値=1ms p95=2ms
計測 ゲーム描画 n=120 中央値=2ms p95=3ms
"""


class Startup(unittest.TestCase):
    def test_breakdown(self):
        row = timings(LOG, "Gpu")
        self.assertEqual(row["startup_ms"]["egl"], 2.0)
        for log in (LOG + LOG, LOG.replace("初回内訳", "欠落"), LOG.replace("6ms", "7ms"),
                    LOG.replace("120", "119"), LOG.replace("Gpu", "Cpu")):
            with self.subTest(log=log), self.assertRaises(ValueError):
                timings(log, "Gpu")

    def test_compare(self):
        calls = []

        def gui(folder, name):
            calls.append(name)
            return LOG.replace("Gpu", "Cpu") if name.startswith("cpu-") else LOG

        compare = runner["compare"]
        output = io.StringIO()
        with patch.dict(compare.__globals__, check_environment=lambda: None,
                        check_bundle=lambda folder, gpu: str(folder), gui=gui), \
                contextlib.redirect_stdout(output):
            compare([__file__, ".", ".."])
            with self.assertRaises(ValueError):
                compare([".", "."])
        self.assertEqual(calls, ["cpu-0", "gpu-source-0", "gpu-test-0",
                                 "gpu-source-1", "gpu-test-1", "cpu-1",
                                 "gpu-test-2", "cpu-2", "gpu-source-2"])
        self.assertEqual(len(json.loads(output.getvalue())["gpu-source"]["trials"]), 3)


if __name__ == "__main__":
    unittest.main()
