#!/usr/bin/env python3
"""言語の規則と、旧 ID ごとのフロントエンドの観測結果を別々に検査する。"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
INDEX = ROOT / "tests/conformance/cases.json"


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def area_of(path):
    parts = Path(path).parts
    return parts[1] if parts[0] == "spec" else "/".join(parts[1:3])


def select_paths(area, legacy, rules):
    def selected(path):
        if area == "effects":
            case = rules.get(path) or legacy[path]
            return area_of(path) == "control" and case.get("rule") == "effects"
        return not area or area_of(path) == area
    return sorted(key for key in legacy.keys() | rules.keys() if selected(key))


def inventory():
    cases = read(INDEX)
    names = set()
    paths = set()
    for case in cases:
        name, path = case["id"], case["path"]
        if name in names or path in paths:
            raise ValueError(f"ID または入力が重複しています {name} {path}")
        for file in [path, *case["goldens"]]:
            if not (ROOT / file).is_file():
                raise ValueError(f"{name} のファイルがありません {file}")
        if path.startswith("spec/") and not (ROOT / "spec" / area_of(path) / (case["rule"] + ".md")).is_file():
            raise ValueError(f"{name} の対応規則がありません")
        names.add(name)
        paths.add(path)
    for suite, count in (("core", 85), ("matrix", 394)):
        if sum(name.startswith(f"examples/spec_{suite}/") for name in names) != count:
            raise ValueError(f"旧 spec_{suite} は {count} 件です")
    rules = {}
    for file in sorted(ROOT.glob("spec/*/cases/expectations.json")):
        for case in read(file):
            path = file.parent / case["input"]
            rule = file.parent.parent / (case["rule"] + ".md")
            key = path.relative_to(ROOT).as_posix()
            if key in rules or not path.is_file() or not rule.is_file():
                raise ValueError(f"入力の重複または規則・入力の欠落 {key}")
            if case["outcome"] not in ("accept", "reject", "warning"):
                raise ValueError(f"判定の種類を確認してください {key}")
            if case["outcome"] != "accept" and not case.get("code"):
                raise ValueError(f"診断コードがありません {key}")
            if case.get("stdout") is not None and "exit" not in case:
                raise ValueError(f"終了値がありません {key}")
            rules[key] = case
    for case in cases:
        rule = rules.get(case["path"])
        if rule and rule["rule"] != case.get("rule"):
            raise ValueError(f"期待値と旧 ID の規則が異なります {case['id']}")
    return cases, rules


def run_frontend(frontend, path, options=()):
    result = subprocess.run(
        [frontend, "--output", "json", *options, path], cwd=ROOT,
        capture_output=True, text=True, timeout=90,
    )
    if result.returncode not in (0, 1, 2):
        raise ValueError(f"{path} の解析に失敗しました {result.stderr[-500:]}")
    try:
        diagnostics = json.loads(result.stdout)["diagnostics"]
    except (ValueError, KeyError) as error:
        raise ValueError(f"{path} の診断 JSON が不正です {result.stderr[-500:]}") from error
    return result.returncode, diagnostics


def check_rule(case, status, diagnostics, functions):
    errors = []
    expected = case["outcome"]
    if expected == "reject":
        if status != 1 or not any(d["severity"] == "error" and d.get("code") == case["code"] for d in diagnostics):
            errors.append(f"拒否と {case['code']} を期待")
    elif expected == "warning":
        if status not in (0, 2) or not any(d["severity"] == "warning" and d.get("code") == case["code"] for d in diagnostics):
            errors.append(f"警告 {case['code']} を期待")
    elif status != 0:
        errors.append("受理を期待")
    for name, effects in case.get("effects", {}).items():
        actual = functions.get(name, {}).get("effect_details", {})
        if not actual.get("inference_complete") or sorted(actual["inferred_effects"]) != sorted(effects):
            errors.append(f"{name} の推論結果が不一致 {actual}")
    return errors


def execute(args, path, rule, legacy, baseline):
    errors = []
    observation = None
    if legacy:
        status, diagnostics = run_frontend(args.frontend, path)
        observation = {
            "source": legacy["id"], "sha": hashlib.sha256((ROOT / path).read_bytes()).hexdigest(),
            "status": status, "codes": [d.get("code") for d in diagnostics],
        }
        if baseline is not None:
            previous = baseline[legacy["id"]]
            if previous["sha"] != observation["sha"]:
                errors.append(f"移動前と入力の SHA-256 が不一致 {previous['sha']} → {observation['sha']}")
            if any(previous[key] != observation[key] for key in ("status", "codes")):
                errors.append(f"移動前と終了状態か診断列が不一致 {previous} → {observation}")
    if rule:
        with tempfile.TemporaryDirectory() as tmp:
            experimental = ["--experimental-effects"] if rule.get("experimental_effects") else []
            options = list(experimental)
            mir = Path(tmp) / "mir.json"
            if rule.get("effects"):
                options.extend(["--emit-mir", str(mir)])
            if options or not legacy:
                status, diagnostics = run_frontend(args.frontend, path, options)
            functions = {f["name"]: f for f in read(mir)["functions"]} if mir.exists() else {}
            issues = check_rule(rule, status, diagnostics, functions)
            if issues:
                errors.extend(issues + [f"実際の終了値 {status}、診断 {[d.get('code') for d in diagnostics]}"])
            if "exit" in rule and args.reml:
                result = subprocess.run(
                    [args.reml, "run", "--engine", "mir", *experimental, ROOT / path],
                    cwd=tmp, capture_output=True, text=True, timeout=120,
                )
                if result.returncode != rule["exit"] or result.stdout.splitlines() != rule["stdout"]:
                    errors.append(f"終了値または出力順が不一致 {result.returncode} {result.stdout!r} {result.stderr[-300:]}")
    return path, observation, errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--area", help="分野名。例 control、effects、values、std/parse")
    parser.add_argument("--suite", choices=("core", "matrix"))
    parser.add_argument("--frontend", type=Path, default=Path(os.environ.get(
        "REML_FRONTEND", ROOT / "compiler/frontend/target/debug/reml_frontend")))
    parser.add_argument("--reml", type=Path, help="終了値・出力順も検査する公開 CLI")
    parser.add_argument("--baseline", type=Path, help="比較元の --report 出力")
    parser.add_argument("--report", type=Path, help="旧 ID 別の観測結果を保存")
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--mode", choices=("all", "rules", "legacy"), default="all")
    parser.add_argument("--check-index", action="store_true")
    args = parser.parse_args()
    cases, rules = inventory()
    legacy = {c["path"]: c for c in cases if not args.suite or f"/{args.suite}/" in c["path"]}
    if args.suite:
        rules = {key: rule for key, rule in rules.items() if key in legacy}
    if args.mode == "rules":
        legacy.clear()
    if args.mode == "legacy":
        rules.clear()
    paths = select_paths(args.area, legacy, rules)
    if not paths:
        parser.error("指定された条件に該当する入力がありません")
    if args.check_index:
        print(f"入力 {len(paths)} 件を確認しました")
        return 0
    args.frontend = args.frontend.resolve(strict=True)
    if args.reml:
        args.reml = args.reml.resolve(strict=True)
    baseline = None
    if args.baseline:
        rows = read(args.baseline)
        baseline = {row["source"]: row for row in rows}
        if not rows or len(rows) != len(baseline) or args.mode == "rules":
            parser.error("比較元が空か重複しています。旧 ID の検査が必要です")
        missing = {legacy[p]["id"] for p in paths if p in legacy} - baseline.keys()
        if missing:
            parser.error(f"比較元にない ID {sorted(missing)}")
    observations, failures = [], []
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        def run(path):
            return execute(args, path, rules.get(path), legacy.get(path), baseline)
        for path, observed, errors in pool.map(run, paths):
            if observed:
                observations.append(observed)
            if errors:
                failures.append(path)
                print(path, *errors, sep="\n  ", file=sys.stderr)
    if args.report:
        args.report.parent.mkdir(parents=True, exist_ok=True)
        args.report.write_text(json.dumps(observations, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    pending = sum(path in legacy and not legacy[path]["goldens"] for path in paths)
    runtime = sum("exit" in rules.get(path, {}) for path in paths)
    print(f"規則 {sum(p in rules for p in paths)} 件、旧 ID {len(observations)} 件"
          f"（保存出力なし・未判定 {pending} 件）、実行結果 {runtime if args.reml else 0}/{runtime} 件、"
          f"不一致 {len(failures)} 件")
    return int(bool(failures))


if __name__ == "__main__":
    raise SystemExit(main())
