"""公開 CLI からの束縛生成と実 C ライブラリのリンクを照合する。"""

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
    src = work / "src"
    src.mkdir()
    for name in ("bindgen-api.h", "bindgen-types.h", "bindgen-api.c", "c-output.c"):
        shutil.copyfile(FIXTURES / name, work / name)
    shutil.copyfile(FIXTURES / "bindgen-main.reml", src / "main.reml")
    (work / "reml.toml").write_text(
        '[project]\nname = "test-bindgen"\nversion = "0.1.0"\ncapabilities = ["ffi"]\n\n'
        '[build]\nentry = "src/main.reml"\n\n[ffi]\n'
        'bindgen = "reml-bindgen.toml"\n'
        'objects = ["bindgen-api.o", "c-output.o"]\nlibraries = ["z"]\n',
        encoding="utf-8",
    )
    (work / "reml-bindgen.toml").write_text(
        'headers = ["bindgen-api.h"]\ninclude_paths = ["."]\ndefines = []\n'
        'output = "src/Bindings.reml"\nmanifest = "bindings.json"\nexclude = []\n'
        'target = "arm64-apple-darwin"\n'
        '[buffers.sum_samples]\nparameter = "samples"\nlength = "count"\nkind = "read_only_slice"\n'
        '[buffers.checked_compress2]\nparameter = "destination"\nlength = "capacity"\nkind = "output_bytes"\n',
        encoding="utf-8",
    )
    tool = Path(os.environ.get("REML_BINDGEN", ROOT / "tools/bindgen/target/debug/reml-bindgen"))
    env = dict(os.environ, REML_BINDGEN=str(tool))
    for name in ("bindgen-api", "c-output"):
        run(work, env, ["xcrun", "clang", "-target", "arm64-apple-darwin",
                        "-std=c11", "-Wall", "-Wextra", "-Werror", "-c", f"{name}.c", "-o", f"{name}.o"])
    run(work, env, [REML, "check", work])
    bindings = src / "Bindings.reml"
    manifest = work / "bindings.json"
    original_bytes = bindings.read_bytes(), manifest.read_bytes()
    original_manifest = json.loads(original_bytes[1])
    assert str(work / "bindgen-types.h") in original_manifest["dependencies"]
    assert any(entry["c"] == "Capacity" and entry["reml"] == "size_t" for entry in original_manifest["types"])
    assert any("SampleInputs" in entry["c"].split() and entry["pointer_qualifiers"] == [["restrict"]]
               for entry in original_manifest["types"])
    assert "samples: &[u16]" in bindings.read_text(encoding="utf-8")
    run(work, env, [REML, "check", work])
    assert original_bytes == (bindings.read_bytes(), manifest.read_bytes())
    run(work, env, [REML, "run", "--engine", "aot", "--backend", "llvm", "--capability", "ffi", work], 42)
    print("生成した同名リンク、長さ付き配列、zlib の出力束縛を公開 CLI で実行 → 42", flush=True)

    included = work / "bindgen-types.h"
    included.write_text(included.read_text(encoding="utf-8").replace("VARIANT 1", "VARIANT 2"), encoding="utf-8")
    run(work, env, [REML, "check", work])
    regenerated_manifest = json.loads(manifest.read_bytes())
    assert original_manifest["input_hash"] != regenerated_manifest["input_hash"]
    assert "bound_variant() -> std.interop.c.types.c_uint" in bindings.read_text(encoding="utf-8")
    print("間接ヘッダーの変更で束縛と依存ハッシュが更新されたことを確認", flush=True)

    (work / "widths.h").write_text(
        "#if __SIZEOF_LONG__ == 4\nunsigned long narrow_long(void);\n"
        "#else\nunsigned long wide_long(void);\n#endif\n",
        encoding="utf-8",
    )
    (work / "cross.toml").write_text(
        'headers = ["widths.h"]\ninclude_paths = ["."]\ndefines = []\n'
        'output = "Widths.reml"\nmanifest = "widths.json"\nexclude = []\n',
        encoding="utf-8",
    )
    results = []
    for target, name in (("arm64-apple-darwin", "wide_long"), ("x86_64-pc-windows-msvc", "narrow_long")):
        run(work, env, [tool, "--config", work / "cross.toml", "--target", target])
        result = json.loads((work / "widths.json").read_bytes())
        assert [entry["name"] for entry in result["declarations"]] == [name]
        results.append(result["input_hash"])
    assert results[0] != results[1]
    print("ターゲット変更で Clang の前処理・宣言・生成ハッシュが変わることを確認", flush=True)


if __name__ == "__main__":
    with SHARED["temporary_project"](prefix="reml-c-bindgen-") as directory:
        verify(Path(directory))
