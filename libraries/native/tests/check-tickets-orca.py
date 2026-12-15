"""Ubuntu の専用 Xvfb・Weston で Orca、キー、マウスから同じボタンを押す。"""
from contextlib import contextmanager
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import time


@contextmanager
def child(*args, **options):
    with subprocess.Popen(args, **options) as process:
        try:
            yield process
        finally:
            process.terminate()
            try:
                process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                process.kill()


def until(predicate, description, *processes):
    deadline = time.monotonic() + 10
    while not predicate():
        for process in processes:
            if process.poll() is not None:
                raise RuntimeError(f"{process.args[0]} が終了しました {process.returncode}")
        if time.monotonic() > deadline:
            raise TimeoutError(description)
        time.sleep(0.05)


def read(path):
    return path.read_text(errors="replace") if path.exists() else ""


def reader():
    # Orca 46 の標準コマンドをフォーカス先に一度だけ実行する。
    from gi.repository import GLib

    def activate():
        from orca import focus_manager, script_manager
        from orca.ax_object import AXObject

        focus = focus_manager.getManager().get_locus_of_focus()
        if focus is None or AXObject.get_name(focus) != "増やす":
            return True
        script = script_manager.getManager().getActiveScript()
        if script.leftClickReviewItem():
            (Path.home() / "clicked").touch()
        return False

    GLib.timeout_add(300, activate)
    runpy.run_path("/usr/bin/orca", run_name="__main__")


def pointer(horizontal):
    # 専用 Xvfb の倍率は2。縦並びでは下、横並びでは右のボタンを押す。
    import gi
    gi.require_version("Gdk", "3.0")
    from gi.repository import Gdk
    root = Gdk.get_default_root_window()
    frame = Gdk.pixbuf_get_from_window(root, 0, 0, root.get_width(), root.get_height())
    pixels = frame.get_pixels()
    stride = frame.get_rowstride()
    if frame.get_n_channels() != 3:
        raise RuntimeError("Xvfb の標準 RGB 出力が必要です")
    rows = []
    width = 192 if horizontal else 632
    for y in range(frame.get_height()):
        row = pixels[y * stride:(y + 1) * stride]
        for color in ("574293", "283978"):
            fill = bytes.fromhex(color) * width
            for offset in {row.find(fill), row.rfind(fill)}:
                if offset >= 0 and offset % 3 == 0:
                    rows.append((offset // 3, y))
    if not rows or rows[-1][1] - rows[0][1] != (75 if horizontal else 163):
        return False
    if horizontal and max(x for x, _ in rows) - min(x for x, _ in rows) != 440:
        return False
    x, y = max(rows) if horizontal else rows[-1]
    subprocess.run(["xdotool", "mousemove", str(x + width // 2), str(y - 38), "click", "1"], check=True)
    return True


def probe(program):
    home = Path.home()
    log = home / "orca.log"
    speech = home / "log/speech-dispatcher.log"
    env = dict(os.environ, DISPLAY=os.environ["TEST_DISPLAY"], XAUTHORITY=os.environ["TEST_AUTH"],
               GDK_BACKEND="x11", XDG_SESSION_TYPE="x11", XDG_RUNTIME_DIR=str(home / "run"))
    env.pop("WAYLAND_DISPLAY", None)
    with child(sys.executable, "-c", "import runpy;runpy.run_path('check-tickets-orca.py')['reader']()",
               "--debug-file", str(log), env=env, cwd=Path(__file__).resolve().parent) as orca:
        until(lambda: "Screen reader on." in read(log), "Orca の起動", orca)
        import pyatspi
        desktop = pyatspi.Registry.getDesktop(0)
        wait_for = runpy.run_path(str(Path(__file__).with_name("check-tickets-atspi.py")))["wait_for"]
        with child(program, env=dict(os.environ, REML_LAUNCH_CAPABILITIES="gui@experimental")) as app:
            def amount(count, total):
                title = f"星の劇場　{count}枚　合計 {total} 円"
                wait_for(app, desktop, title)
                print(title, flush=True)

            def spoken(name):
                until(lambda: f"SPEECH OUTPUT: '{name} push button." in read(log)
                      and any("Command sent to output module:" in line and name in line
                              and "push " in line and "button." in line and "(0)" in line
                              for line in read(speech).splitlines()), name, orca, app)
                print(f"音声合成に送信 {name} push button", flush=True)

            amount(1, 800)
            until(lambda: "星の劇場 panel" in read(log), "画面の認識", orca, app)
            subprocess.run(["xdotool", "key", "Tab"], check=True, env=env)
            spoken("増やす")
            until(lambda: (home / "clicked").exists(), "Orca の操作", orca, app)
            amount(2, 1600)
            subprocess.run(["xdotool", "key", "Return"], check=True, env=env)
            amount(3, 2400)
            os.environ.pop("WAYLAND_DISPLAY", None)
            os.environ.update(env)
            horizontal = Path(program).parent.parent.name == "tickets_high"
            until(lambda: pointer(horizontal), "増やすボタンの描画", orca, app)
            amount(4, 2800)
            subprocess.run(["xdotool", "key", "Tab"], check=True, env=env)
            spoken("減らす")
            amount(4, 2800)


def run(home, program):
    config = home / ".config/speech-dispatcher"
    shutil.copytree("/etc/speech-dispatcher", config)
    (config / "speechd.conf").write_text(
        'AudioOutputMethod "alsa"\nAudioALSADevice "null"\n'
        'AddModule "espeak-ng" "sd_espeak-ng" "espeak-ng.conf"\nDefaultModule espeak-ng\n')
    (home / "log").mkdir()
    runtime = home / "run"
    runtime.mkdir(mode=0o700)
    socket = runtime / "speech-dispatcher/speechd.sock"
    env = {key: os.environ[key] for key in ("PATH", "LD_LIBRARY_PATH") if key in os.environ}
    env.update(HOME=str(home), LANG="C.UTF-8", GSETTINGS_BACKEND="memory",
               XDG_RUNTIME_DIR=str(runtime), SPEECHD_ADDRESS=f"unix_socket:{socket}")
    weston = Path(__file__).with_name("run-wayland.sh").resolve()
    with child("speech-dispatcher", "-s", "-t", "0", "-C", str(config),
               "-L", str(home / "log"), "-l", "5", env=env, stderr=subprocess.DEVNULL) as speaker:
        until(socket.is_socket, "音声合成の起動", speaker)
        probe_cmd = 'import runpy,sys;runpy.run_path(sys.argv[1])["probe"](sys.argv[2])'
        subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 1600x1000x24",
                        "dbus-run-session", "--", "sh", "-ec",
                        'export TEST_DISPLAY="$DISPLAY" TEST_AUTH="$XAUTHORITY"; exec "$@"',
                        "test", "sh", weston, "--client", "reader", "--nested",
                        sys.executable, "-c", probe_cmd, Path(__file__).resolve(), program],
                       check=True, env=env, cwd=home)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("手動版 tickets のパスを指定してください")
    with TemporaryDirectory(prefix="reml-reader-") as directory:
        run(Path(directory).resolve(), Path(sys.argv[1]).resolve(strict=True))
