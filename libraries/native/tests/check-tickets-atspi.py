"""専用 D-Bus で、公開 AOT のチケット例を AT-SPI から操作する。"""
import os
from pathlib import Path
import subprocess
import sys
import time


def wait_for(app, desktop, name):
    deadline = time.monotonic() + 8
    while app.poll() is None:
        nodes = list(desktop)
        seen = []
        while nodes:
            node = nodes.pop()
            if node is None:
                continue
            if node.name == name:
                return node
            seen.append(node.name)
            nodes.extend(node)
        if time.monotonic() >= deadline:
            raise TimeoutError(f"{name} が見つかりません。公開中の名前 {seen}")
        time.sleep(0.025)
    raise RuntimeError(f"チケット例が終了しました。終了値 {app.returncode}")


def probe(program):
    # 新しく開始したセッションだけで支援技術を有効にする。
    from gi.repository import Gio, GLib
    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    bus.call_sync("org.a11y.Bus", "/org/a11y/bus", "org.freedesktop.DBus.Properties",
                  "Set", GLib.Variant("(ssv)", ("org.a11y.Status", "IsEnabled",
                                                 GLib.Variant("b", True))),
                  None, Gio.DBusCallFlags.NONE, 5000, None)
    import pyatspi
    desktop = pyatspi.Registry.getDesktop(0)
    env = dict(os.environ, REML_LAUNCH_CAPABILITIES="gui@experimental")
    program = Path(program)
    with subprocess.Popen([program], env=env) as app:
        try:
            for count, total, press in [(1, 800, "増やす"), (2, 1600, "増やす"),
                                        (3, 2400, "増やす"), (4, 2800, "減らす"), (3, 2400, None)]:
                title = f"星の劇場　{count}枚　合計 {total} 円"
                wait_for(app, desktop, title)
                print(title, flush=True)
                buttons = {}
                bounds = {}
                for name, enabled in [("増やす", count < 4), ("減らす", count > 1)]:
                    item = wait_for(app, desktop, name)
                    if item.getRole() != pyatspi.ROLE_PUSH_BUTTON:
                        raise ValueError(f"{name} の役割が異なります")
                    if item.getState().contains(pyatspi.STATE_ENABLED) != enabled:
                        raise ValueError(f"{name} の有効状態が異なります")
                    extent = item.queryComponent().getExtents(pyatspi.WINDOW_COORDS)
                    if extent.width <= 0 or extent.height != 38:
                        raise ValueError(f"{name} の論理矩形が異なります {extent}")
                    buttons[name] = item
                    bounds[name] = extent
                minus, plus = bounds["減らす"], bounds["増やす"]
                if program.parent.parent.name == "tickets_high":
                    if not (minus.y == plus.y and minus.width == plus.width == 96
                            and minus.x + minus.width < plus.x):
                        raise ValueError(f"横並びのボタンの位置が異なります {bounds}")
                    if count == 4:
                        wait_for(app, desktop, "4枚目は半額です")
                elif minus.y >= plus.y:
                    raise ValueError(f"縦並びのボタンの位置が異なります {bounds}")
                if press is None:
                    break
                action = buttons[press].queryAction()
                clicks = [i for i in range(action.nActions) if action.getName(i) == "click"]
                if len(clicks) != 1 or not action.doAction(clicks[0]):
                    raise RuntimeError("ボタンを操作できません")
        finally:
            # 手動例は閉鎖操作を待ち続ける。ここで起動したプロセスだけを終了する。
            app.terminate()
            try:
                app.wait(3)
            except subprocess.TimeoutExpired:
                app.kill()


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("手動版 tickets のパスを指定してください")
    program = Path(sys.argv[1]).resolve(strict=True)
    os.environ["GSETTINGS_BACKEND"] = "memory"
    os.environ.pop("AT_SPI_BUS_ADDRESS", None)
    os.environ.pop("DISPLAY", None)
    # このファイルをモジュールとして実行し、呼び出し元のバスには接続しない。
    os.execvp("dbus-run-session", ["dbus-run-session", "--", sys.executable, "-c",
                    "import runpy,sys; runpy.run_path(sys.argv[1])['probe'](sys.argv[2])",
                    __file__, str(program)])
