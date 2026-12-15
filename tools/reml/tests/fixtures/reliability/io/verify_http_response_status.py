#!/usr/bin/env python3
import json
from pathlib import Path
import socket
import subprocess
import sys

from verify_http_service_limits import expect_status, send, wait_ready


def main():
    cli, source, lock, provider, output = sys.argv[1:]
    output = Path(output).resolve()
    output.mkdir()
    with socket.socket() as reservation:
        reservation.bind(("127.0.0.1", 0))
        address = reservation.getsockname()
    command = [
        cli, "run", "--engine", "aot", "--backend", "llvm", "--profile", "debug",
        "--timeout-ms", "12000", "--capability", "net", "--capability", "filesystem",
        "--trait-lock", lock, "--trait-artifact", provider,
        "--outcome", "outcome.json", "--keep-artifacts", "artifacts",
        "--env", f"REML_STATUS_ADDRESS={address[0]}:{address[1]}", source,
    ]
    responses = {}
    with (output / "stdout").open("wb") as stdout, (output / "stderr").open("wb") as stderr:
        process = subprocess.Popen(command, cwd=output, stdout=stdout, stderr=stderr)
        try:
            wait_ready(output, process)
            for path, code, body in [
                ("/text/200", 200, "text"), ("/json/200", 200, '"json"'),
                ("/text/599", 599, "text"), ("/json/599", 599, '"json"'),
            ]:
                request = f"GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n"
                responses[path] = send(address, request.encode("ascii"))
                expect_status(responses[path], code, body)
        finally:
            try:
                status = process.wait(timeout=16)
            except subprocess.TimeoutExpired:
                process.kill()
                status = process.wait()
            result = {
                "exit_status": status, "wire": responses,
                "stdout": (output / "stdout").read_text().splitlines(),
            }
            (output / "observation.json").write_text(json.dumps(result, indent=2) + "\n")
    assert status == 42, result
    assert result["stdout"] == [
        "199 InvalidStatus profile.service.invalid_status",
        "200 200 200",
        "599 599 599",
        "600 InvalidStatus profile.service.invalid_status",
        "700 InvalidStatus profile.service.invalid_status",
        "named 201 201",
        "encode JsonEncodeFailed profile.service.json_encode_failed",
        "limit 201",
        "oversize BodyTooLarge profile.service.body_too_large",
    ], result
    print(json.dumps(result))


if __name__ == "__main__":
    main()
