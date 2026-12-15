#!/usr/bin/env python3
"""Metal提供元を解決し、LLVM AOTでCPUとの照合結果を検証する。"""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile


EXAMPLE = Path(__file__).resolve().parent
ROOT = EXAMPLE.parents[3]


def setup_profile(work, frontend):
    source = work / "gpu.reml"
    source.write_text("module Profile.Metal\n")
    identity = {
        "name": "reml-profile-gpu",
        "resolved_version": "0.1.0",
        "source_identity": "fixture:gpu-affine/metal",
        "checksum_sha256": hashlib.sha256(source.read_bytes()).hexdigest(),
    }
    declaration = work / "identity.json"
    declaration.write_text(json.dumps({
        **identity,
        "runtime_profile": {
            "abi_variant": "reml-profile-gpu-0.1-v3",
            "provider": "system",
        },
    }))
    artifact = work / "gpu.traits.json"
    subprocess.run(
        [frontend, "--emit-trait-artifact", str(artifact),
         "--package-identity", str(declaration), str(source)],
        stdout=subprocess.DEVNULL, check=True, timeout=30,
    )
    lock = work / "resolution.json"
    lock.write_text(json.dumps({
        "schema": "reml.package-resolution/1",
        "root": {
            "name": "gpu-affine-example",
            "resolved_version": "0.1.0",
            "source_identity": "fixture:gpu-affine/example",
            "checksum_sha256": hashlib.sha256((EXAMPLE / "main.reml").read_bytes()).hexdigest(),
        },
        "direct_dependencies": [{
            "import_alias": "GpuProfile",
            "package_id": "{name}@{resolved_version}#{source_identity}:{checksum_sha256}".format(**identity),
        }],
        "packages": [{
            "identity": identity,
            "artifact_sha256": hashlib.sha256(artifact.read_bytes()).hexdigest(),
            "dependencies": [],
            "reexported_packages": [],
        }],
    }))
    return lock, artifact


def verify(work):
    env = os.environ.copy()
    for name, path in {
        "REML_FRONTEND": "compiler/frontend/target/debug/reml_frontend",
        "REML_BACKEND": "compiler/backend/llvm/target/debug/reml_backend",
        "REML_RUST_RUNTIME_PATH": "runtime/target/debug/libreml_runtime.a",
    }.items():
        env.setdefault(name, str(ROOT / path))
    cli = env.get("REML", str(ROOT / "tools/reml/target/debug/reml"))
    lock, artifact = setup_profile(work, env["REML_FRONTEND"])
    completed = subprocess.run(
        [cli, "run", "--engine", "aot", "--capability", "gpu",
         "--timeout-ms", "30000", "--stage-timeout-ms", "60000",
         "--trait-lock", str(lock), "--trait-artifact", str(artifact), str(EXAMPLE / "main.reml")],
        cwd=work, env=env, stdout=subprocess.PIPE, timeout=120,
    )
    actual = completed.stdout.decode("utf-8")
    if completed.returncode:
        raise SystemExit(f"実行結果 {completed.returncode}\n{actual}")
    expected = (EXAMPLE / "expected.stdout").read_text(encoding="utf-8")
    if actual != expected:
        raise SystemExit(f"出力が一致しません。\n期待値 {expected!r}\n実測値 {actual!r}")
    print(actual, end="")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="reml-gpu-affine-") as directory:
        verify(Path(directory))
