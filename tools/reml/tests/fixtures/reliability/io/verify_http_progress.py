#!/usr/bin/env python3
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
from threading import Thread
from time import sleep


class ResponseHandler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        self.server.requests.append([self.path, body.hex()])
        self.close_connection = True
        if self.path == "/silent":
            return
        if self.path == "/head":
            self.wfile.write(b"HTTP/1.1 201 Created\r\nLocation: /order/42\r\n")
            return
        self.send_response(201)
        self.send_header("Location", "/order/42")
        if self.path == "/chunk":
            self.send_header("Transfer-Encoding", "chunked")
            data = b"3\r\nxyz\r\n"
        else:
            incomplete = self.path in {"/short", "/slow"}
            self.send_header("Content-Length", "6" if incomplete else "2")
            data = b"xyz" if incomplete else b"ok"
        self.end_headers()
        self.wfile.write(data)
        if self.path == "/slow":
            sleep(1.6)


def run(cli, source, output, lock, artifact, origin, refused, runtime=None, extra_env=()):
    output.mkdir()
    environment = os.environ.copy()
    if runtime is not None:
        environment["REML_RUST_RUNTIME_PATH"] = str(runtime)
    command = [
        str(cli), "run", "--engine", "aot", "--backend", "llvm", "--profile", "debug",
        "--timeout-ms", "12000", "--capability", "net", "--trait-lock", str(lock),
        "--trait-artifact", str(artifact), "--outcome", "outcome.json", "--keep-artifacts", "artifacts",
        "--env", "REML_EFFECT_LOG_PATH=audit.jsonl", "--env", f"REML_HTTP_ORIGIN={origin}",
        "--env", f"REML_HTTP_REFUSED={refused}",
    ]
    for assignment in extra_env:
        command.extend(["--env", assignment])
    command.append(str(source))
    result = subprocess.run(command, cwd=output, env=environment, capture_output=True, timeout=60)
    (output / "stdout").write_bytes(result.stdout)
    (output / "stderr").write_bytes(result.stderr)
    (output / "status").write_text(f"{result.returncode}\n")
    if result.returncode != 42:
        details = (result.stderr + result.stdout).decode(errors="replace")
        raise RuntimeError(f"{source.name} は {result.returncode} で終了しました。\n{details}")


def main():
    workspace, cli, lock, artifact, legacy_runtime = (Path(value).resolve() for value in sys.argv[1:])
    workspace.mkdir(mode=0o700)
    fixtures = Path(__file__).resolve().parent
    with ThreadingHTTPServer(("127.0.0.1", 0), ResponseHandler) as server, socket.socket() as refused:
        server.requests = []
        refused.bind(("127.0.0.1", 0))
        address = f"http://127.0.0.1:{server.server_port}"
        closed_address = f"http://127.0.0.1:{refused.getsockname()[1]}"
        worker = Thread(target=server.serve_forever)
        worker.start()
        try:
            run(cli, fixtures / "http_request_progress.reml", workspace / "current", lock, artifact,
                address, closed_address)
            run(cli, fixtures / "http_request_progress_legacy.reml", workspace / "legacy", lock, artifact,
                address, closed_address, legacy_runtime)
        finally:
            server.shutdown()
            worker.join()
            (workspace / "wire.json").write_text(json.dumps(server.requests) + "\n")
        expected = ["/silent", "/head", "/short", "/chunk", "/slow"] * 2 + ["/limit"]
        if server.requests != [[path, b"payload".hex()] for path in expected]:
            raise RuntimeError(f"HTTP対向側の通信記録が一致しません。{server.requests}")
    print("HTTPエラーの4つの進行状態と、途切れた201応答のステータス・ヘッダーを照合しました。")


if __name__ == "__main__":
    main()
