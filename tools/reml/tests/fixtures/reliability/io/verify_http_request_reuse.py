#!/usr/bin/env python3
import hashlib
import json
import os
import subprocess
import sys
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path


def package_fixture(workspace):
    package = {
        "name": "reml-official-net",
        "resolved_version": "0.1.0",
        "source_identity": "fixture:n89/reml-official-net",
        "checksum_sha256": "7" * 64,
    }
    source = workspace / "package.reml"
    identity = workspace / "identity.json"
    artifact = workspace / "official.traits.json"
    resolution = workspace / "resolution.json"
    source.write_text("module Official.Net\n")
    identity.write_text(json.dumps(package))
    subprocess.run(
        [os.environ["REML_FRONTEND"], "--emit-trait-artifact", str(artifact),
         "--package-identity", str(identity), str(source)],
        check=True, capture_output=True, timeout=30,
    )
    package_id = (
        f"{package['name']}@{package['resolved_version']}"
        f"#{package['source_identity']}:{package['checksum_sha256']}"
    )
    resolution.write_text(json.dumps({
        "schema": "reml.package-resolution/1",
        "root": {"name": "consumer", "resolved_version": "1.0.0",
                 "source_identity": "fixture:n89/consumer", "checksum_sha256": "c" * 64},
        "direct_dependencies": [{"import_alias": "OfficialNet", "package_id": package_id}],
        "packages": [{"identity": package, "artifact_sha256": hashlib.sha256(artifact.read_bytes()).hexdigest(),
                      "dependencies": [], "reexported_packages": []}],
    }))
    return ["--trait-lock", str(resolution), "--trait-artifact", str(artifact)]


class FixtureServer(HTTPServer):
    def __init__(self):
        self.connections = 0
        self.requests = []
        super().__init__(("127.0.0.1", 0), ResponseHandler)

    def get_request(self):
        stream, address = super().get_request()
        self.connections += 1
        stream.settimeout(3)
        return stream, address


class ResponseHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.respond()

    def do_POST(self):
        self.respond()

    def log_message(self, *_):
        pass

    def respond(self):
        body = self.rfile.read(int(self.headers.get("Content-Length", "0")))
        self.server.requests.append([self.command, self.path, body.hex()])
        number = len(self.server.requests)
        if number == 3:
            self.close_connection = True
            return
        self.send_response(404 if number == 2 else 200)
        self.send_header("Content-Length", "2")
        self.end_headers()
        self.wfile.write(b"ok")


def run(reml, workspace, fixture, arguments):
    output = workspace / fixture.stem
    output.mkdir()
    result = subprocess.run(
        [str(reml), "run", "--engine", "aot", "--backend", "llvm", "--profile", "debug",
         "--timeout-ms", "15000", "--capability", "net",
         "--env", f"REML_EFFECT_LOG_PATH={output / 'audit.jsonl'}",
         "--outcome", str(output / "outcome.json"), "--keep-artifacts", str(output / "artifacts"),
         *arguments, str(fixture)],
        cwd=output, capture_output=True, timeout=120,
    )
    (output / "stdout").write_bytes(result.stdout)
    (output / "stderr").write_bytes(result.stderr)
    (output / "status").write_text(f"{result.returncode}\n")
    if result.returncode != 42:
        details = (result.stderr + result.stdout).decode(errors="replace")
        raise RuntimeError(f"{fixture.name} は {result.returncode} で終了しました。\n{details}")


def check_audit(workspace):
    output = workspace / "http_request_reuse"
    requests, responses = [], []
    for line in (output / "audit.jsonl").read_text().splitlines():
        if line.startswith("[audit] net.http."):
            event = json.loads(line.split(" ", 2)[2])["envelope"]["metadata"]
            if event["event.kind"] == "net.http.request":
                requests.append(event["net.request_bytes"])
            if event["event.kind"] == "net.http.response":
                responses.append([event["net.status"], event["net.response_bytes"]])
    if requests != [0, 0, 7, 7, 7, 7] or responses != [[200, 2], [404, 2]] + [[200, 2]] * 3:
        raise RuntimeError("監査に記録された要求の長さ、応答の状態または本文の長さが一致しません。")


def main():
    workspace, reml = (Path(arg).resolve() for arg in sys.argv[1:])
    workspace.mkdir(mode=0o700)
    fixtures = Path(__file__).resolve().parent
    with FixtureServer() as server:
        worker = threading.Thread(target=server.serve_forever)
        worker.start()
        try:
            arguments = package_fixture(workspace) + ["--env", f"REML_HTTP_ORIGIN=http://127.0.0.1:{server.server_port}"]
            run(reml, workspace, fixtures / "http_client_validation.reml", arguments)
            if server.connections != 0:
                raise RuntimeError("不正なクライアント設定で接続が発生しました。")
            try:
                run(reml, workspace, fixtures / "http_request_reuse.reml", arguments)
            finally:
                observed = {"connections": server.connections, "requests": server.requests}
                (workspace / "wire.json").write_text(json.dumps(observed, indent=2) + "\n")
            expected = [["GET", "/empty", ""]] * 2 + [["POST", "/bytes", b"payload".hex()]] * 4
            if observed != {"connections": len(expected), "requests": expected}:
                raise RuntimeError(f"接続回数または受信した要求が一致しません。\n{observed}")
            check_audit(workspace)
            print("設定検証で接続0回、再利用対照で接続6回と本文を照合しました。")
        finally:
            server.shutdown()
            worker.join()


if __name__ == "__main__":
    main()
