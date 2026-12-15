"""OpenAL Soft の WAV 出力で再生と一時停止の波形を検査する。"""
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile


def verify(samples, rate):
    # 50 ms の窓で先頭の無音やスケジュールのずれを許容する。
    step = rate // 20
    levels = []
    for i in range(0, len(samples) - step + 1, step):
        peak = max(map(abs, samples[i:i + step]))
        if peak > 500 or peak < 16:
            levels.append(peak > 500)
    pattern = ''.join("音" if level else "静" for level in levels)
    print("仮想音声出力 50 ms ごと", pattern)
    if not re.search("音{3,}静{3,}音{3,}", pattern):
        sys.exit("再生、休止、復帰のいずれかを確認できませんでした")


with tempfile.TemporaryDirectory() as work:
    out = Path(work) / "output.wav"
    config = Path(work) / "alsoft.conf"
    config.write_text(f"""[general]
frequency = 48000
channels = stereo
sample-type = int16
[wave]
file = {out}
""")
    env = dict(os.environ, ALSOFT_DRIVERS="wave", ALSOFT_CONF=str(config))
    subprocess.run([sys.argv[1], "render"], env=env, check=True, timeout=10)
    data = out.read_bytes()
    if data[:4] != b"RIFF" or data[8:12] != b"WAVE":
        sys.exit("WAV 出力を取得できませんでした")
    i = 12
    fmt = None
    while i + 8 <= len(data):
        tag, length = struct.unpack_from("<4sI", data, i)
        i += 8
        if i + length > len(data):
            sys.exit("出力が途中で切れています")
        if tag == b"fmt ":
            fmt = struct.unpack_from("<HHIIHH", data, i)
        elif tag == b"data":
            if not fmt or fmt[0] not in (1, 65534) or fmt[1:] != (2, 48000, 192000, 4, 16):
                sys.exit(f"想定外の出力形式 {fmt}")
            verify([x for x, _ in struct.iter_unpack("<hh", data[i:i + length])], fmt[2])
            break
        i += length + length % 2
    else:
        sys.exit("音声サンプルがありません")
