"""Clang が選定した列挙基底と、生成した C ビットフィールドの関数を使う。"""

import json
import os
from pathlib import Path
import runpy
import shutil


HERE = Path(__file__).resolve().parent
SHARED = runpy.run_path(str(HERE / "common.py"))
FIXTURES = SHARED["FIXTURES"]
REML = SHARED["REML"]
ROOT = SHARED["ROOT"]
run = SHARED["run"]


def verify(work):
    tool = Path(os.environ.get("REML_BINDGEN", ROOT / "tools/bindgen/target/debug/reml-bindgen"))
    env = dict(os.environ, REML_BINDGEN=str(tool))
    (work / "src").mkdir()
    for suffix in (".h", ".c"):
        shutil.copyfile(FIXTURES / f"bindgen-data{suffix}", work / f"bindgen-data{suffix}")
    main = (FIXTURES / "bindgen-data.reml").read_text(encoding="utf-8")
    config = work / "bindings.toml"
    config.write_text(
        'headers = ["bindgen-data.h"]\ninclude_paths = ["."]\ndefines = []\nexclude = []\n'
        'target = "arm64-apple-darwin"\noutput = "src/Data.reml"\nmanifest = "bindings.json"\n'
        'accessor_output = "accessors.c"\n[bitfield_accessors]\nSettingsBits = ["level", "delta", "neighbor"]\n',
        encoding="utf-8",
    )
    (work / "reml.toml").write_text(
        '[project]\nname = "test-bindgen-data"\nversion = "0.1.0"\ncapabilities = ["ffi"]\n'
        '[build]\nentry = "src/main.reml"\n'
        '[ffi]\nbindgen = "bindings.toml"\nobjects = ["bindgen-data.o", "accessors.o"]\n', encoding="utf-8",
    )
    original = config.read_text(encoding="utf-8")
    for enum_type, char_type, char_value, flags in (
        ("c_int", "c_char", -1, []),
        ("c_schar", "c_uchar", 255, ["-fshort-enums", "-funsigned-char"]),
    ):
        c_options = ["-target", "arm64-apple-darwin", "-std=c11", *flags]
        (work / "compile_commands.json").write_text(json.dumps([{
            "directory": str(work), "file": "bindgen-data.c",
            "arguments": ["clang", *c_options, "-c", "bindgen-data.c"],
        }]), encoding="utf-8")
        config.write_text('compile_commands = "compile_commands.json"\n' + original, encoding="utf-8")
        run(work, env, [tool, "--config", config])
        manifest = json.loads((work / "bindings.json").read_text(encoding="utf-8"))
        status = next(entry for entry in manifest["aggregates"] if entry["name"] == "StatusCode")
        assert status["repr"] == f"C/{enum_type}" and status["variants"][0]["discriminant"] == 3
        widths = {field["name"]: field["width"] for field in manifest["bitfield_accessors"]["SettingsBits"]}
        assert widths == {"delta": 4, "level": 3, "neighbor": 5}
        assert f"name: [std.interop.c.types.{char_type}; 16]" in (work / "src/Data.reml").read_text(encoding="utf-8")
        checks = f"""let typed_char: Result<std.interop.c.types.{char_type}, NumericConversionError> = base.intrinsics.convert.try_into({char_value});
    let char_ok = match typed_char {{ | Ok(value) -> C.read_plain_char(value) == {char_value} | Err(_) -> false }};
    """
        (work / "src/main.reml").write_text(main.replace("let enum_ok", checks + "let enum_ok").replace(
            "if zero", "if char_ok && zero",
        ), encoding="utf-8")
        for name in ("bindgen-data", "accessors"):
            run(work, env, ["xcrun", "clang", *c_options, "-Wall", "-Wextra", "-Werror", "-c", f"{name}.c", "-o", f"{name}.o"])
        run(work, env, [REML, "check", work])
        run(work, env, [REML, "run", "--engine", "aot", "--backend", "llvm", "--capability", "ffi", work], 42)
    print("生成した C ビットフィールドの getter・setter、列挙定数、関数ポインタを公開経路で照合 → 42", flush=True)


if __name__ == "__main__":
    with SHARED["temporary_project"](prefix="reml-bindgen-data-") as directory:
        verify(Path(directory))
