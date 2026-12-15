#!/usr/bin/env python3
from collections import defaultdict
from copy import deepcopy
from datetime import datetime, timedelta
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import subprocess
import sys
from threading import Barrier, Thread
from urllib.parse import urlsplit
from uuid import UUID, uuid4

from verify_http_progress import run


class AuditServer(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def do_GET(self):
        self.server.requests.append(self.path)
        self.close_connection = True
        if self.path == "/parallel":
            self.server.parallel.wait(timeout=4)
            self.send_response(204)
            self.end_headers()
            return
        if self.path == "/json":
            self.send_response(200)
            self.send_header("Content-Length", "8")
            self.end_headers()
            self.wfile.write(b"not json")
            return
        if self.path == "/cancel-active":
            self.send_response(200)
            self.send_header("Content-Length", "6")
            self.end_headers()
            self.wfile.write(b"xyz")
            self.connection.settimeout(2)
            self.server.cancelled_connection_closed = self.connection.recv(1) == b""


def run_parallel(cli, lock, artifact, output):
    source = Path(__file__).resolve().with_name("http_audit_parallel.reml")
    with ThreadingHTTPServer(("127.0.0.1", 0), AuditServer) as server:
        server.requests = []
        server.parallel = Barrier(2)
        server.cancelled_connection_closed = False
        worker = Thread(target=server.serve_forever)
        worker.start()
        try:
            origin = f"http://127.0.0.1:{server.server_port}"
            run(cli, source, output, lock, artifact, origin, origin,
                extra_env=("REML_ASYNC_SCHEDULER=1", "REML_ASYNC_WORKERS=2"))
        finally:
            server.shutdown()
            worker.join()
            server.server_close()
            wire = {"paths": server.requests, "cancelled_connection_closed": server.cancelled_connection_closed}
            (output / "wire.json").write_text(json.dumps(wire) + "\n")
        assert wire == {"paths": ["/parallel", "/parallel", "/json", "/cancel-active"],
                        "cancelled_connection_closed": True}, wire


def read_http_events(path):
    events = []
    for line in path.read_text().splitlines():
        assert not line.startswith("[audit] net.audit.missing_metadata "), line
        if line.startswith("[audit] net.http."):
            events.append(json.loads(line.split(" ", 2)[2]))
    return events


def check_log(events):
    calls = defaultdict(list)
    for event in events:
        envelope = event["envelope"]
        audit_id = envelope["audit_id"]
        assert UUID(audit_id).version == 4, envelope
        calls[audit_id].append(envelope["metadata"])
    outcomes = defaultdict(list)
    for call in calls.values():
        kinds = [entry["event.kind"] for entry in call]
        assert kinds[0] == "net.http.start" and call[0]["net.attempt"] is None
        assert kinds[-1] == "net.http.finish" and kinds.count("net.http.finish") == 1, call
        finish = call[-1]
        path = urlsplit(finish["net.url"]).path if finish["net.url"] is not None else None
        for entry in call[1:-1]:
            assert entry["net.attempt"] == finish["net.attempt"] == 1, call
            assert entry["net.url"] == finish["net.url"], call
        outcomes[path].append(finish)
    return outcomes


def assert_finishes(outcomes, path, count, kind, status, sent, received):
    group = outcomes[path]
    assert len(group) == count, group
    for finish in group:
        actual = [finish[key] for key in ["net.outcome", "net.status", "net.request_bytes", "net.response_bytes"]]
        assert actual == [kind, status, sent, received], finish


def run_collector(collector, output, logs, observed_at=None):
    command = [str(collector), "net-http-audit", "--observation-ms", "1000"]
    if observed_at is not None:
        command.extend(["--as-of", observed_at.isoformat()])
    for log in logs:
        command.extend(["--log", str(log)])
    result = subprocess.run(command, capture_output=True, text=True, check=True, timeout=30)
    output.write_text(result.stdout)
    return json.loads(result.stdout)


def verify_metrics(collector, output, logs, events):
    start = next(event for event in events if event["envelope"]["metadata"]["event.kind"] == "net.http.start")
    finish = next(event for event in events if event["envelope"]["metadata"]["event.kind"] == "net.http.finish")
    # ランタイムのUTC時刻を秒単位に丸め、Pythonの版による小数秒桁数の制約を避ける。
    base = max(datetime.fromisoformat(event["timestamp"][:19] + "+00:00") for event in events)
    observed_at = base + timedelta(seconds=2)
    orphan_starts = []
    for milliseconds in [1500, 500]:
        orphan = deepcopy(start)
        orphan["envelope"]["audit_id"] = str(uuid4())
        orphan["timestamp"] = (observed_at - timedelta(milliseconds=milliseconds)).isoformat()
        orphan_starts.append(orphan)
    missing = deepcopy(finish)
    missing["envelope"]["audit_id"] = str(uuid4())
    del missing["envelope"]["metadata"]["net.status"]
    supplements = output / "aggregate-input.jsonl"
    supplements.write_text("".join(json.dumps(record) + "\n" for record in [*orphan_starts, missing, finish]))
    report = run_collector(collector, output / "metrics.json", [*logs, supplements], observed_at)
    assert report["response_complete"] == 4, report
    assert report["transport_error"] + report["timed_out"] == 12, report
    assert report["timed_out"] >= 2 and report["cancelled"] == 2, report
    assert report["failure_denominator"] == 16 and report["failure_rate"] == 0.75, report
    assert report["unobserved"] == 1 and report["in_progress"] == 1, report
    assert report["rejected"] == report["conflicting_finish"] == report["legacy_events"] == 0, report
    assert len(report["warnings"]) == 1, report
    warning = report["warnings"][0]
    assert warning["code"] == "net.audit.missing_metadata" and warning["keys"] == ["net.status"], warning


def main():
    output, cli, lock, artifact, legacy, collector = (Path(value).resolve() for value in sys.argv[1:])
    output.mkdir()
    progress = Path(__file__).resolve().with_name("verify_http_progress.py")
    subprocess.run([sys.executable, str(progress), str(output / "progress"),
                    str(cli), str(lock), str(artifact), str(legacy)], check=True, timeout=120)
    run_parallel(cli, lock, artifact, output / "parallel")
    logs = [output / "progress/current/audit.jsonl", output / "parallel/audit.jsonl"]
    events = [event for log in logs for event in read_http_events(log)]
    outcomes = check_log(events)
    assert_finishes(outcomes, "/silent", 2, "transport_error", None, 7, 0)
    assert_finishes(outcomes, "/head", 2, "transport_error", 201, 7, 0)
    for path in ["/short", "/chunk"]:
        assert_finishes(outcomes, path, 2, "transport_error", 201, 7, 3)
    assert_finishes(outcomes, "/slow", 2, "timed_out", 201, 7, 3)
    assert_finishes(outcomes, "/parallel", 2, "response_complete", 204, 0, 0)
    assert_finishes(outcomes, "/limit", 1, "response_complete", 201, 7, 2)
    assert_finishes(outcomes, "/json", 1, "response_complete", 200, 0, 8)
    assert outcomes["/json"][0]["error.code"] == "official.net.http.invalid_json"
    assert_finishes(outcomes, "/cancel-active", 1, "cancelled", 200, 0, 3)
    assert_finishes(outcomes, None, 1, "cancelled", None, 0, 0)
    assert outcomes[None][0]["net.attempt"] is None
    for finish in outcomes["/connect"]:
        assert finish["net.outcome"] in {"transport_error", "timed_out"}, finish
        assert finish["net.status"] is None and finish["net.request_bytes"] == finish["net.response_bytes"] == 0
    verify_metrics(collector, output, logs, events)
    print("HTTP監査の相関、終了結果、未観測・欠落警告を照合しました。")


if __name__ == "__main__":
    main()
