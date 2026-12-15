#!/usr/bin/env python3
import argparse
import json
import sys

DEFAULT_RUN_ID = "RUN_ID"
DEFAULT_TIME = "1970-01-01T00:00:00Z"


def normalize_payload(payload: dict) -> dict:
    if isinstance(payload, dict) and "run_id" in payload:
        payload["run_id"] = DEFAULT_RUN_ID

    summary = payload.get("summary")
    if isinstance(summary, dict):
        if "started_at" in summary:
            summary["started_at"] = DEFAULT_TIME
        if "finished_at" in summary:
            summary["finished_at"] = DEFAULT_TIME

    return payload


def read_input(path: str) -> dict:
    if path == "-":
        data = sys.stdin.read()
    else:
        with open(path, "r", encoding="utf-8") as handle:
            data = handle.read()
    return json.loads(data)


def write_output(payload: dict, path: str) -> None:
    text = json.dumps(payload, ensure_ascii=True, sort_keys=True, separators=(",", ":"))
    if path == "-":
        sys.stdout.write(text)
        if not text.endswith("\n"):
            sys.stdout.write("\n")
    else:
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
            handle.write("\n")


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Normalize reml_frontend JSON output for stable diffs."
    )
    parser.add_argument(
        "--input",
        default="-",
        help="Input JSON file path (default: stdin).",
    )
    parser.add_argument(
        "--output",
        default="-",
        help="Output JSON file path (default: stdout).",
    )
    args = parser.parse_args()

    payload = read_input(args.input)
    normalized = normalize_payload(payload)
    write_output(normalized, args.output)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
