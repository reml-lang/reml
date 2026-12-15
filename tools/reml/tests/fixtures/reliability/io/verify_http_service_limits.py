#!/usr/bin/env python3
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import sys
from time import monotonic, sleep


HEAD = b"POST /echo HTTP/1.1\r\nHost: localhost\r\nContent-Length: 4\r\n\r\n"


def wait_ready(output, process):
    deadline = monotonic() + 35
    while not (output / "ready").exists():
        if process.poll() is not None or monotonic() >= deadline:
            raise RuntimeError("HTTPポートの待受け開始を確認できませんでした。")
        sleep(0.005)


def connect(address):
    return socket.create_connection(address, timeout=2)


def receive(client, timeout=2):
    client.settimeout(timeout)
    chunks = []
    while True:
        try:
            part = client.recv(4096)
        except ConnectionResetError:
            break
        if not part:
            break
        chunks.append(part)
    return b"".join(chunks).decode("ascii")


def expect_status(response, code, body=None):
    assert response.startswith(f"HTTP/1.1 {code} "), response
    if body is not None:
        assert response.split("\r\n\r\n", 1)[1] == body, response


def send(address, request, delay=0, timeout=2):
    with connect(address) as client:
        if delay:
            sleep(delay)
        client.sendall(request)
        return receive(client, timeout)


def quota(address):
    with connect(address) as first, connect(address) as second:
        second.sendall(HEAD + b"last")
        second.settimeout(0.06)
        try:
            raise AssertionError(f"二件目を接続枠が空く前に処理しました。{second.recv(1)!r}")
        except socket.timeout:
            pass
        first.sendall(HEAD + b"ping")
        one = receive(first)
        two = receive(second)
    expect_status(one, 200, "ping")
    expect_status(two, 200, "last")
    return {"while_first_open": "waiting", "one": one, "two": two}


def limits(address):
    with connect(address) as slow:
        start = monotonic()
        slow.sendall(HEAD[:-2])
        fast = send(address, HEAD + b"fast", delay=0.01, timeout=0.20)
        expect_status(fast, 200, "fast")
        sleep(max(0, 0.30 - (monotonic() - start)))
        slow.sendall(HEAD[-2:] + b"pi")
        timeout = receive(slow)
        elapsed = round((monotonic() - start) * 1000)
        expect_status(timeout, 408)
        assert 400 <= elapsed < 710, elapsed
    large_head = send(address, HEAD[:-2] + b"X-Fill: " + b"x" * 200 + b"\r\n\r\n")
    expect_status(large_head, 431)
    large_body = send(address, HEAD.replace(b"4\r\n", b"5\r\n") + b"large")
    expect_status(large_body, 413)
    after_rejections = send(address, HEAD + b"next")
    expect_status(after_rejections, 200, "next")
    return {
        "other_connection": fast,
        "read_duration_ms": elapsed,
        "timeout": timeout,
        "header_limit": large_head,
        "body_limit": large_body,
        "after_rejections": after_rejections,
    }


def explicit_stop(address, output, process, mode):
    if mode == "idle":
        sleep(0.65)
        assert process.poll() is None
        response = send(address, HEAD + b"live", delay=0.01)
        expect_status(response, 200, "live")
        (output / "stop").touch()
        return {"after_idle": response}
    with connect(address) as client:
        client.sendall(HEAD + b"pi")
        sleep(0.08)
        start = monotonic()
        (output / "stop").touch()
        if mode == "drain":
            sleep(0.08)
            try:
                with connect(address):
                    raise AssertionError("停止要求後もリスナーが接続を受け付けています。")
            except ConnectionRefusedError:
                pass
            client.sendall(b"ng")
        response = receive(client, timeout=0.4)
        elapsed = round((monotonic() - start) * 1000)
        if mode == "drain":
            expect_status(response, 200, "ping")
        else:
            assert response == "" and 65 <= elapsed < 300, (response, elapsed)
    return {"after_stop_request": response, "elapsed_ms": elapsed}


def stop_during_write(address, output, process):
    with socket.socket() as client:
        client.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
        client.settimeout(2)
        client.connect(address)
        client.sendall(HEAD + b"ping")
        prefix = b""
        while b"\r\n\r\n" not in prefix:
            received = client.recv(256)
            assert received, prefix
            prefix += received
        header = prefix.split(b"\r\n\r\n", 1)[0].decode("ascii")
        assert header.startswith("HTTP/1.1 200 ") and "Content-Length: 8388608" in header
        start = monotonic()
        (output / "stop").touch()
        process.wait(timeout=1)
        elapsed = round((monotonic() - start) * 1000)
        assert 65 <= elapsed < 450, elapsed
    return {"response_header": header, "elapsed_ms": elapsed}


REPORTS = {
    "quota": ["2", "2", "0", "request_limit", "drained"],
    "limits": ["2", "2", "3", "request_limit", "drained"],
    "idle": ["1", "1", "0", "shutdown", "drained"],
    "drain": ["1", "1", "0", "shutdown", "drained"],
    "force": ["0", "0", "1", "shutdown", "forced"],
    "force-write": ["1", "0", "1", "shutdown", "forced"],
    "invalid": ["profile.service.invalid_shutdown"],
}


def run_case(cli, lock, artifact, output, mode):
    output.mkdir()
    with socket.socket() as reserved:
        reserved.bind(("127.0.0.1", 0))
        address = reserved.getsockname()
    source = Path(__file__).resolve().with_name("http_service_limits.reml")
    command = [
        str(cli), "run", "--engine", "aot", "--backend", "llvm", "--profile", "debug",
        "--timeout-ms", "12000", "--capability", "net", "--capability", "filesystem",
        "--trait-lock", str(lock), "--trait-artifact", str(artifact),
        "--outcome", "outcome.json", "--keep-artifacts", "artifacts",
        "--env", "REML_ASYNC_SCHEDULER=1", "--env", "REML_ASYNC_WORKERS=2",
        "--env", f"REML_SERVICE_ADDRESS={address[0]}:{address[1]}",
        "--env", f"REML_SERVICE_MODE={mode}", str(source),
    ]
    with (output / "stdout").open("wb") as stdout, (output / "stderr").open("wb") as stderr:
        process = subprocess.Popen(command, cwd=output, stdout=stdout, stderr=stderr, start_new_session=True)
        try:
            wait_ready(output, process)
            if mode == "invalid":
                wire = {}
            else:
                if mode == "quota":
                    wire = quota(address)
                elif mode == "limits":
                    wire = limits(address)
                elif mode == "force-write":
                    wire = stop_during_write(address, output, process)
                else:
                    wire = explicit_stop(address, output, process, mode)
            status = process.wait(timeout=15)
        except Exception as error:
            if process.poll() is None:
                try:
                    os.killpg(process.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
            process.wait(timeout=10)
            details = (output / "stderr").read_text()
            raise RuntimeError(f"{mode} のHTTPサービス検証が失敗しました。{details}") from error
    counts = (output / "stdout").read_text().splitlines()
    result = {"status": status, "report": counts, "wire": wire}
    (output / "observation.json").write_text(json.dumps(result, indent=2) + "\n")
    expected_status = 3 if mode == "invalid" else 42
    assert status == expected_status and counts == REPORTS[mode], (result, (output / "stderr").read_text())
    return result


def main():
    output, cli, lock, artifact = (Path(value).resolve() for value in sys.argv[1:5])
    output.mkdir()
    modes = sys.argv[5:] or list(REPORTS)
    results = {mode: run_case(cli, lock, artifact, output / mode, mode) for mode in modes}
    (output / "observations.json").write_text(json.dumps(results, indent=2) + "\n")
    print("HTTPサービスの同時接続数、読取り期限、要求数、停止時の終了理由を照合しました。")


if __name__ == "__main__":
    main()
