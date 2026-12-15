#!/usr/bin/env python3
import json
import socket
import subprocess
import sys
import threading
from pathlib import Path


def run(reml, workspace, source, package, *environment):
    output = workspace / source.stem
    output.mkdir()
    env_args = [argument for assignment in environment for argument in ("--env", assignment)]
    result = subprocess.run(
        [str(reml), "run", "--engine", "aot", "--backend", "llvm", "--profile", "debug",
         "--timeout-ms", "15000", "--capability", "net", "--capability", "net.tcp.connect",
         "--capability", "filesystem", "--capability", "clock",
         "--trait-lock", str(package[0]), "--trait-artifact", str(package[1]),
         *env_args, "--env", f"REML_EFFECT_LOG_PATH={output / 'audit.jsonl'}",
         "--outcome", str(output / "outcome.json"), "--keep-artifacts", str(output / "artifacts"),
         str(source)],
        cwd=output, capture_output=True, timeout=120,
    )
    (output / "stdout").write_bytes(result.stdout)
    (output / "stderr").write_bytes(result.stderr)
    (output / "status").write_text(f"{result.returncode}\n")
    if result.returncode != 42:
        details = (result.stderr + result.stdout).decode(errors="replace")
        raise RuntimeError(f"{source.name} は {result.returncode} で終了しました。\n{details}")


def tcp_peer(listener, done, events):
    for index in range(3):
        while not done.is_set():
            try:
                stream, _ = listener.accept()
                break
            except socket.timeout:
                continue
        else:
            return
        with stream:
            try:
                if index == 1:
                    stream.shutdown(socket.SHUT_WR)
                    events.append("peer_eof")
                else:
                    stream.settimeout(3)
                    events.append("close_eof" if stream.recv(1) == b"" else "unexpected_data")
            except OSError as error:
                events.append(str(error))


def main():
    workspace, reml, lock, artifact = (Path(arg).resolve() for arg in sys.argv[1:])
    workspace.mkdir(mode=0o700)
    fixtures = Path(__file__).resolve().parent
    package = (lock, artifact)
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        listener.settimeout(0.25)
        peer = f"127.0.0.1:{listener.getsockname()[1]}"
        done = threading.Event()
        events = []
        worker = threading.Thread(target=tcp_peer, args=(listener, done, events))
        worker.start()
        try:
            run(reml, workspace, fixtures / "tcp_shared_close.reml", package, f"REML_TCP_PEER={peer}")
        finally:
            done.set()
            worker.join()
            (workspace / "tcp-wire.json").write_text(json.dumps(events) + "\n")
        if events != ["close_eof", "peer_eof", "close_eof"]:
            raise RuntimeError(f"TCPの終了観測が一致しません。{events}")

    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as reservation:
        reservation.bind(("127.0.0.1", 0))
        address = reservation.getsockname()
    run(reml, workspace, fixtures / "udp_shared_close.reml", package, f"REML_UDP_ADDRESS={address[0]}:{address[1]}")
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as rebound:
        rebound.bind(address)

    with socket.socket() as reservation:
        reservation.bind(("127.0.0.1", 0))
        tcp_port = reservation.getsockname()[1]
    run(reml, workspace, fixtures / "socket_pending_close.reml", package,
        f"REML_TCP_ADDRESS=127.0.0.1:{tcp_port}", f"REML_UDP_ADDRESS={address[0]}:{address[1]}",
        "REML_ASYNC_SCHEDULER=1", "REML_ASYNC_WORKERS=3")
    print("TCPのEOFと受付済み接続、TCPとUDPの待機終了、UDPポートの再利用を照合しました。")


if __name__ == "__main__":
    main()
