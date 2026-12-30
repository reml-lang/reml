#!/usr/bin/env python3
"""P01生成物の件数、owner、edge、work package coverageを検査する。"""
from __future__ import annotations

import csv
import json
from collections import Counter
from pathlib import Path


REPO = Path(__file__).resolve().parents[2]
DATA = REPO / "libraries/std/api"


def main() -> int:
    ledger = json.loads((DATA / "implementation-ledger.json").read_text(encoding="utf-8"))
    edges = json.loads((DATA / "logical-physical-edges.json").read_text(encoding="utf-8"))
    summary = json.loads((DATA / "owner-census-summary.json").read_text(encoding="utf-8"))
    baseline = json.loads((DATA / "release-surface-baseline.json").read_text(encoding="utf-8"))
    schema = json.loads((DATA / "implementation-ledger-schema.json").read_text(encoding="utf-8"))
    progress = json.loads((DATA / "implementation-progress-overrides.json").read_text(encoding="utf-8"))
    retirements = json.loads((DATA / "post-freeze-api-retirements.json").read_text(encoding="utf-8"))
    retired = retirements["entries"]
    retired_counts = retirements["counts"]
    retired_related = Counter(package for row in retired for package in row["relatedWorkPackages"])
    counts = baseline["counts"]
    with (DATA / "p50-function-slices.csv").open(encoding="utf-8", newline="") as stream:
        slices = list(csv.DictReader(stream))
    errors = []
    ids = {row["api_id"] for row in ledger}
    retired_kinds = Counter(row["apiKind"] for row in retired)
    if (retirements["schemaVersion"] != "reml.stdlib-post-freeze-api-retirements/1"
            or len({row["apiId"] for row in retired}) != retired_counts["candidate"]
            or len(retired) != retired_counts["candidate"]
            or any(row["apiId"] in ids for row in retired)
            or (retired_kinds["function"], retired_kinds["type"], retired_kinds["constructor"])
            != (retired_counts["functions"], retired_counts["types"], retired_counts["constructors"])
            or sum(len(row["physicalKeys"]) for row in retired) != retired_counts["physical"]
            or sum(len(row["progressScopes"]) for row in retired) != retired_counts["progressApis"]
            or any(not row["reason"].strip() or not row["approvedOn"] for row in retired)):
        errors.append("廃止した API の記録が不正です")
    # P80 の確定済み判定に対する照合。現在の実行結果としては扱わない。
    # 判定後に廃止した API は、廃止の記録の件数を加えて照合する。
    audit = json.loads((DATA / "p80-release-readiness-checklist.json").read_text(encoding="utf-8"))
    closures = json.loads((DATA / "closure-index.json").read_text(encoding="utf-8"))
    if (audit["status"] != "PASS" or audit["checks"]["closure-evidence-api-join"] != "passed"
            or audit["checks"]["full-gate-pass"] != "passed"
            or audit["counts"]["closureEvidenceScopes"] != len(progress["overrides"]) + retired_counts["progressScopes"]
            or audit["counts"]["closureEvidenceApis"] != progress["apiCount"] + retired_counts["progressApis"]):
        errors.append("P80 の完了判定と API 実装証跡の件数が一致しません")
    closure_backed_test_only_ids = set()
    for override in progress.get("overrides", []):
        name = Path(override["closureEvidence"]).name
        closure = closures.get(name, {})
        results = closure.get("gateResults", {})
        if (closure.get("schemaVersion") != "reml.stdlib-api-gate-evidence/2"
                or closure.get("scopeId") != override["scopeId"]
                or not set(override["apiIds"]).issubset(closure.get("apiIds", []))
                or set(results) != {f"G{i}" for i in range(12)}
                or any(value != "passed" and not (gate in {"G6", "G11"} and value == "not-applicable")
                       for gate, value in results.items())):
            errors.append(f"API と確定済みの実装証跡が一致しません: {name}")
        elif any("/stdlib-api-gates/" in ref for ref in override["appendEvidenceRefs"]):
            closure_backed_test_only_ids.update(override.get("apiIds", []))
    candidate_count = counts["candidateDecisionCount"]
    if len(ledger) != candidate_count or len(ids) != candidate_count:
        errors.append(f"logical ledgerは{candidate_count}件かつapi_id一意でなければならない")
    if Counter(row["api_kind"] for row in ledger) != {
        "function": counts["candidateFunctionCount"],
        "type": counts.get("candidateTypeCount", counts["resolvedTypeCount"]),
        "constructor": counts.get("candidateConstructorCount", counts["resolvedConstructorCount"]),
    }:
        errors.append("logical kind件数が不正")
    physical_count = counts["physicalSurfaceCount"]
    if len(edges) != physical_count or any(edge["logical_api_id"] not in ids for edge in edges):
        errors.append(f"physical edgeは{physical_count}件で既知logical APIだけを参照しなければならない")
    edge_relations = Counter(edge["relation"] for edge in edges)
    compatibility_count = edge_relations.get("compatibility", 0)
    minimum_compatibility = counts["physicalConstructorSurfaceCount"] - counts["resolvedConstructorCount"]
    if (
        set(edge_relations) - {"canonical", "compatibility"}
        or sum(edge_relations.values()) != physical_count
        or not minimum_compatibility <= compatibility_count <= counts["spellingMigrations"]
        or edge_relations.get("canonical", 0) != physical_count - compatibility_count
    ):
        errors.append("canonical/compatibility edge件数が不正")
    owners = ["spec_owner", "contract_owner", "frontend_owner", "backend_owner", "runtime_owner", "test_owner"]
    for row in ledger:
        if any(not str(row.get(owner, "")).strip() for owner in owners):
            errors.append(f"空owner: {row['api_id']}")
        if any(str(row[owner]).startswith("N/A:") and len(str(row[owner]).split()) < 5 for owner in owners):
            errors.append(f"根拠不足N/A: {row['api_id']}")
        if not row.get("evidence_refs"):
            errors.append(f"evidenceなし: {row['api_id']}")
        if row["implementation_status"] == "unknown" or row["test_status"] == "unknown":
            errors.append(f"unknown status: {row['api_id']}")
        if not row.get("semantic_fingerprint") or not row.get("source_snapshot"):
            errors.append(f"fingerprint不足: {row['api_id']}")
        for field in ["implementation_status", "test_status", "reference_status", "surface_status"]:
            allowed = set(schema["items"]["properties"][field]["enum"])
            if row.get(field) not in allowed:
                errors.append(f"schema外status: {row['api_id']}:{field}={row.get(field)}")
        if row.get("reference_status") == "input-ready" and (
            (
                row.get("implementation_status") != "complete"
                and not (
                    row.get("implementation_status") == "test-only"
                    and row.get("api_id") in closure_backed_test_only_ids
                )
            )
            or row.get("test_status") != "complete"
            or not row.get("reopen_judgment")
        ):
            errors.append(f"input-readyに実装・test・判断証拠が不足: {row['api_id']}")
    p50_ids = []
    for item in slices:
        api_ids = item["api_ids"].split(";")
        if not 1 <= len(api_ids) <= 8 or int(item["api_count"]) != len(api_ids):
            errors.append(f"P50 sliceサイズ不正: {item['slice_id']}")
        p50_ids.extend(api_ids)
    expected_p50 = {row["api_id"] for row in ledger if row["api_kind"] == "function"}
    function_count = counts["candidateFunctionCount"]
    if len(p50_ids) != function_count or len(set(p50_ids)) != function_count or set(p50_ids) != expected_p50:
        errors.append(f"P50 sliceは全{function_count}関数を重複なく覆う必要がある")
    # P13-005でNormalizationFormの20名称aliasを正準surface metadataへ移しても、
    # naming ledger上のconstructor spelling migration 164件という判断母数は変わらない。
    conceptual_constructor_migrations = 164
    expected_related = {"P13-existing-types": sum(row["work_package"] == "P13-existing-types" and row["api_kind"] == "type" for row in ledger), "P20a-callable-constant-names": counts["spellingMigrations"] - conceptual_constructor_migrations - retired_related["P20a-callable-constant-names"], "P20b-constructor-aliases": counts.get("candidateConstructorCount", counts["resolvedConstructorCount"]), "P30-public-boundaries": 95 - retired_related["P30-public-boundaries"], "P31-c-ffi-boundary": 23, "P50-function-drift": function_count}
    actual_related = Counter(package for row in ledger for package in row["related_work_packages"])
    for package, count in expected_related.items():
        if actual_related[package] != count:
            errors.append(f"{package} coverageは{count}件でなければならない")
    if summary.get("unknown_status_count") != 0 or summary.get("empty_owner_count") != 0:
        errors.append("summaryに未解決unknown/空ownerがある")
    override_ids = [api_id for row in progress.get("overrides", []) for api_id in row.get("apiIds", [])]
    if (
        progress.get("schemaVersion") != "reml.stdlib-api-implementation-progress-overrides/1"
        or len(override_ids) != progress.get("apiCount")
        or len(set(override_ids)) != len(override_ids)
        or summary.get("progress_override_api_count") != len(override_ids)
    ):
        errors.append("implementation progress overrideのschema・件数・一意性・summary同期が不正")
    report = {"schema_version": "reml.stdlib-api-owner-census-validation/1", "status": "PASS" if not errors else "FAIL", "logical_api_count": len(ledger), "physical_edge_count": len(edges), "p50_slice_count": len(slices), "errors": errors, "browser_html_audit": "not-run-by-user-instruction"}
    output = REPO / "reports/build-artifacts/stdlib-rebuild-pipeline/owner-census-validation-report.json"
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, ensure_ascii=False))
    return 0 if not errors else 1


if __name__ == "__main__":
    raise SystemExit(main())
