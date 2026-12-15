"""GUI と 2D ゲームの例を起動する。--stdout では窓を開かず検証結果を出力する。"""

import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
EXAMPLES = {
    **{name: HERE / name for name in ("temperature", "calculator", "todo")},
    **{name: HERE.parent / "games" / name for name in ("snake", "reversi", "minesweeper")},
    **{name: ROOT / "tests/examples/gui/basics" / name for name in ("counter", "greeting", "landscape")},
    **{name: ROOT / "tests/examples/gui/games" / name for name in ("lanterns", "star_catch", "sunset")},
}


def run(example, check, work):
    env = os.environ.copy()
    if sys.platform == "darwin":
        # システム付属の Python が継承しない開発用のライブラリ検索先を補う。
        paths = []
        if env.get("REML_GUI_RESKIA_BUILD_DIR"):
            paths.append(env["REML_GUI_RESKIA_BUILD_DIR"])
        if env.get("REML_GUI_ACCESSKIT_DIR"):
            paths.append(env["REML_GUI_ACCESSKIT_DIR"] + "/lib/macos/arm64/shared")
        if env.get("DYLD_LIBRARY_PATH"):
            paths.append(env["DYLD_LIBRARY_PATH"])
        if paths:
            env["DYLD_LIBRARY_PATH"] = os.pathsep.join(paths)

    builder = Path(env.get("REML_GUI_BUILD", ROOT / "tools/reml/target/debug/examples/gui_build"))
    if not builder.is_file():
        sys.exit("gui_build がありません。docs/examples/README.md の GUI の準備を確認してください。")
    source = example / "main.reml"
    if check:
        # 公開例の main も型検査に残し、検証用の入口だけを追加する。
        code = source.read_text(encoding="utf-8")
        if code.count("fn main()") != 1:
            sys.exit("検証対象の main 関数を特定できません。")
        source = work / "check.reml"
        source.write_text(code.replace("fn main()", "fn interactive()") + "\n"
                          + (example / "check.reml").read_text(encoding="utf-8"), encoding="utf-8")

    game = example.parent.name == "games"
    libraries = [ROOT / ("libraries/packages/reml-game/game.reml" if game else "libraries/packages/reml-gui/gui.reml")]
    if game or example.name in ("todo", "landscape"):
        libraries.insert(0, ROOT / "libraries/packages/reml-draw/draw.reml")
    output = work / "app"
    subprocess.run([builder.resolve(), source, output, *libraries], env=env, cwd=ROOT,
                   stdout=sys.stderr, check=True, timeout=280)
    binary = output / "build/reml" / source.stem / "native/program"
    env["REML_LAUNCH_CAPABILITIES"] = "" if check else "gui@experimental"
    return subprocess.run([binary], env=env, cwd=work, timeout=10 if check else None).returncode


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("name", nargs="?", choices=EXAMPLES)
    parser.add_argument("--stdout", action="store_true", help="窓を開かず検証結果を出力する")
    args = parser.parse_args()
    name = args.name
    if not name and args.stdout:
        name = Path(os.environ.get("REML_EXAMPLE_DIR", "")).name
    if name not in EXAMPLES:
        parser.error("実行する例を指定してください。")
    with tempfile.TemporaryDirectory(prefix="reml-gui-") as directory:
        sys.exit(run(EXAMPLES[name], args.stdout, Path(directory)))
