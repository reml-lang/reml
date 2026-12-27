#!/usr/bin/env python3
"""開発用 ServiceProfile で Web サーバーを起動し、HTTP 応答を照合する。"""

import hashlib
from http.client import HTTPConnection
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
from time import monotonic, sleep


EXAMPLE = Path(__file__).resolve().parent
ROOT = EXAMPLE.parents[3]


def setup_profile(work, frontend):
    source = work / "service.reml"
    source.write_text("module Profile.Service\npub trait ServiceProviderMarker {}\n")
    identity = {
        "name": "reml-profile-service",
        "resolved_version": "0.1.0",
        "source_identity": "fixture:web-server/service",
        "checksum_sha256": hashlib.sha256(source.read_bytes()).hexdigest(),
    }
    identity_file = work / "identity.json"
    identity_file.write_text(json.dumps(identity))
    artifact = work / "service.traits.json"
    subprocess.run(
        [frontend, "--emit-trait-artifact", str(artifact),
         "--package-identity", str(identity_file), str(source)],
        stdout=subprocess.DEVNULL, check=True, timeout=30,
    )
    lock = work / "resolution.json"
    lock.write_text(json.dumps({
        "schema": "reml.package-resolution/1",
        "root": {
            "name": "web-server-example",
            "resolved_version": "0.1.0",
            "source_identity": "fixture:web-server/example",
            "checksum_sha256": "c" * 64,
        },
        "direct_dependencies": [{
            "import_alias": "ServiceProfile",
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


def request(port, method, path, body=None, content_type=None):
    connection = HTTPConnection("127.0.0.1", port, timeout=5)
    try:
        headers = {"cOnTeNt-TyPe": content_type} if content_type is not None else {}
        connection.request(method, path, body, headers)
        response = connection.getresponse()
        return (
            response.status,
            response.getheader("Content-Type"),
            response.getheader("Location"),
            response.read().decode(),
        )
    finally:
        connection.close()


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
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]

    log = work / "server.log"
    with log.open("wb") as output, subprocess.Popen(
        [cli, "run", "--engine", "aot", "--capability", "net",
         "--timeout-ms", "30000", "--stage-timeout-ms", "60000",
         "--trait-lock", str(lock), "--trait-artifact", str(artifact),
         "--env", f"REML_WEB_ADDRESS=127.0.0.1:{port}", str(EXAMPLE / "main.reml")],
        cwd=work, env=env, stdout=output, stderr=output,
    ) as server:
        try:
            deadline = monotonic() + 60
            while True:
                assert server.poll() is None, log.read_text()
                try:
                    first = request(port, "GET", "/")
                    break
                except ConnectionRefusedError:
                    assert monotonic() < deadline, log.read_text()
                    sleep(0.05)
            json_type = "application/json; charset=UTF-8"
            form_type = "application/x-www-form-urlencoded"
            text_type = "text/plain; charset=utf-8"
            cases = [
                ("GET", "/", None, None, (200, "text/html; charset=utf-8", None,
                 "<h1>こんにちは、Reml!</h1><form method='post' action='/submit'>"
                 "<input name='title' aria-label='書名' required><button>送信</button></form>")),
                ("GET", "/health?probe=1", None, None,
                 (200, "application/json", None, '{"status":"ok"}')),
                ("POST", "/inspect?probe=1", '{"pages":48}', json_type,
                 (200, "application/json", None,
                  '{"content_type":"application/json; charset=UTF-8","path":"/inspect",'
                  '"payload":{"pages":48},"probe":"1","query":"probe=1"}')),
                ("POST", "/submit", "title=Reml+%E5%85%A5%E9%96%80", form_type,
                 (200, text_type, None, "Reml 入門")),
                ("GET", "/start", None, None, (303, None, "/", "")),
                ("GET", "/missing", None, None, (404, None, None, "")),
                ("POST", "/inspect?probe=1", "{}", text_type,
                 (415, text_type, None, "request Content-Type does not match the expected media type")),
                ("POST", "/inspect?probe=1", "{", json_type,
                 (400, text_type, None, "JSON body could not be decoded")),
                ("POST", "/submit", "title=one&title=two", form_type,
                 (422, text_type, None, "required field occurs more than once")),
                ("POST", "/submit", "title=%ZZ", form_type,
                 (400, text_type, None, "invalid form or query encoding")),
            ]
            replies = []
            for index, (method, path, body, content_type, expected) in enumerate(cases):
                actual = first if index == 0 else request(port, method, path, body, content_type)
                assert actual == expected, (method, path, actual, expected, log.read_text())
                replies.append((method, path, actual))
            assert server.wait(timeout=6) == 0, log.read_text()
        except Exception:
            # 接続の失敗や時間切れでは、例外だけではサーバー側の原因が分からない。
            print(f"サーバーの終了値: {server.poll()}\n{log.read_text()}", file=sys.stderr)
            raise
        finally:
            if server.poll() is None:
                server.terminate()
                try:
                    server.wait(timeout=2)
                except subprocess.TimeoutExpired:
                    server.kill()
                    server.wait()
    for method, path, (status, content_type, location, body) in replies:
        parts = [method, path, str(status)]
        if content_type is not None:
            parts.extend([content_type, body])
        if location is not None:
            parts.append(f"Location: {location}")
        print(" ".join(parts))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="reml-web-server-") as directory:
        verify(Path(directory))
