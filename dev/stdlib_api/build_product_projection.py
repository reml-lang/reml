#!/usr/bin/env python3
"""P03のcandidate/final-logical/product/compatibility/physical投影を生成・検査する。"""
from __future__ import annotations

import argparse
import csv
import json
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "libraries/std/api"
OUTPUT = ROOT / "compiler/contracts/data/stdlib/logical"
CANDIDATE = DATA / "canonical-api-manifest.json"
MIGRATIONS = DATA / "name-migration-ledger.csv"
BOUNDARIES = DATA / "boundary-decisions.csv"
REJECTIONS = DATA / "p30-logical-rejections.json"
RETIREMENTS = DATA / "post-freeze-api-retirements.json"
# 凍結時の件数。廃止した API を加えた数と照合する。
FROZEN_FUNCTION_PRODUCTS = {"portable-std": 873, "runtime-profile": 104, "official-package": 128, "internal": 9}
FROZEN_BOUNDARY_ROLES = {"compatibility-forwarder": 54, "direct-public": 21, "package-relocation": 11, "internal-only": 9}


def encoded(value: object) -> str:
    return json.dumps(value, ensure_ascii=False, indent=2) + "\n"


def read_csv(path: Path) -> list[dict[str, str]]:
    with path.open(encoding="utf-8", newline="") as stream:
        return list(csv.DictReader(stream))


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    check = parser.parse_args().check
    candidate = json.loads(CANDIDATE.read_text(encoding="utf-8"))["entries"]
    ledger = json.loads((DATA / "implementation-ledger.json").read_text(encoding="utf-8"))
    current_edges = json.loads((DATA / "logical-physical-edges.json").read_text(encoding="utf-8"))
    migrations = read_csv(MIGRATIONS)
    boundaries = read_csv(BOUNDARIES)
    rejections = json.loads(REJECTIONS.read_text(encoding="utf-8"))["rejections"]
    retired = json.loads(RETIREMENTS.read_text(encoding="utf-8"))["entries"]
    retired_by_id = {row["apiId"]: row for row in retired}
    retired_functions = Counter(row["product"] for row in retired if row["apiKind"] == "function")
    retired_roles = Counter(row["boundaryRole"] for row in retired if row["boundaryRole"])
    by_id = {row["api_id"]: row for row in ledger}
    candidate_by_id = {row["api_id"]: row for row in candidate}
    by_name = {row["canonical_name"]: row for row in ledger}
    boundary_by_id = {row["integrated_api_id"]: row for row in boundaries}
    rejected_by_id = {row["apiId"]: row for row in rejections}
    errors = []
    candidate_count = len(candidate)
    physical_count = len(current_edges)
    if len(ledger) != candidate_count:
        errors.append("candidate/ledger/physical count mismatch")
    if len(by_id) != candidate_count or len(by_name) != candidate_count:
        errors.append("candidate api id/name must be unique before boundary resolution")
    if len(retired_by_id) != len(retired) or set(retired_by_id) & set(by_id):
        errors.append("廃止した API が重複しているか、現行の台帳に残っています")
    candidate_products = Counter(row["product"] for row in ledger)
    current_relations = Counter(edge["relation"] for edge in current_edges)
    if set(current_relations) - {"canonical", "compatibility"} or sum(current_relations.values()) != physical_count:
        errors.append("current physical spelling relation mismatch")
    # 縮約済みのconstructor表記は物理edgeではなくcontractのalias metadataへ保持する。
    retained_constructor_aliases = sum(
        edge["relation"] == "compatibility"
        and by_id[edge["logical_api_id"]]["api_kind"] == "constructor"
        for edge in current_edges
    )
    non_constructor_compatibility = {
        (by_id[edge["logical_api_id"]]["api_kind"], edge["physical_path"])
        for edge in current_edges
        if edge["relation"] == "compatibility"
        and by_id[edge["logical_api_id"]]["api_kind"] != "constructor"
    }
    expected_non_constructor_compatibility = {
        ("type", "Box"),
        ("function", "std.io.copy"),
        ("function", "std.io.metadata"),
        ("function", "std.io.remove"),
    }
    if (
        current_relations.get("compatibility", 0)
        != retained_constructor_aliases + len(expected_non_constructor_compatibility)
        or non_constructor_compatibility != expected_non_constructor_compatibility
    ):
        errors.append("物理互換辺はconstructor互換面、型互換Box、承認済みstd.io互換面だけを保持する")
    if len(migrations) != 187 or (
        Counter(row["migration_role"] for row in boundaries) + retired_roles != FROZEN_BOUNDARY_ROLES
    ):
        errors.append("migration/boundary decision counts mismatch")
    if set(rejected_by_id) != {"IAPI-4D2A73DFB154", "IAPI-54FF474F021F"}:
        errors.append("P30 corrective logical rejection set mismatch")
    for api_id, rejection in rejected_by_id.items():
        candidate_row = by_id.get(api_id)
        replacement_id = rejection.get("replacementApiId")
        # 却下時の代替先が後に廃止された場合は、廃止の記録と照合する。
        replacement_name = (
            by_id[replacement_id]["canonical_name"] if replacement_id in by_id
            else retired_by_id.get(replacement_id, {}).get("canonicalName")
        )
        if (
            candidate_row is None
            or replacement_name is None
            or candidate_row["canonical_name"] != rejection.get("canonicalName")
            or replacement_name != rejection.get("replacementName")
            or not (ROOT / rejection.get("judgment", "")).is_file()
        ):
            errors.append(f"P30 corrective logical rejection is invalid: {api_id}")

    forward_targets = {}
    projected_names = {}
    boundary_aliases = []
    for api_id, boundary in boundary_by_id.items():
        role = boundary["migration_role"]
        target = boundary["canonical_target"]
        if role == "compatibility-forwarder":
            target_entry = by_name.get(target)
            if not target_entry:
                errors.append(f"forward target is absent: {api_id} -> {target}")
                continue
            forward_targets[api_id] = target_entry["api_id"]
            boundary_aliases.append({
                "sourceApiId": api_id, "sourceName": by_id[api_id]["canonical_name"],
                "targetApiId": target_entry["api_id"], "targetName": target,
                "kind": "boundary-forwarder", "removalAuthorized": False,
            })
        elif role == "package-relocation":
            projected_names[api_id] = target
            boundary_aliases.append({
                "sourceApiId": api_id, "sourceName": by_id[api_id]["canonical_name"],
                "targetApiId": api_id, "targetName": target,
                "kind": "package-relocation", "removalAuthorized": False,
            })
        elif role == "internal-only" and target:
            errors.append(f"internal-only target must be empty: {api_id}")

    logical_aliases = []
    for row in ledger:
        candidate_row = candidate_by_id.get(row["api_id"])
        if candidate_row is None:
            continue
        if candidate_row["availability"] != "compatibility-only":
            continue
        prefix = "alias-of:"
        contract = candidate_row["effect_contract"]
        if not contract.startswith(prefix):
            errors.append(f"compatibility-only APIのalias targetがない: {row['api_id']}")
            continue
        target = contract.removeprefix(prefix)
        target_entry = by_name.get(target)
        if target_entry is None or target_entry["api_kind"] != row["api_kind"]:
            errors.append(f"logical alias target is absent: {row['api_id']} -> {target}")
            continue
        forward_targets[row["api_id"]] = target_entry["api_id"]
        logical_aliases.append({
            "sourceApiId": row["api_id"], "sourceName": row["canonical_name"],
            "targetApiId": target_entry["api_id"], "targetName": target,
            "kind": "logical-compatibility-alias", "removalAuthorized": False,
        })

    final_entries = []
    for row in ledger:
        if row["api_id"] in forward_targets or row["api_id"] in rejected_by_id:
            continue
        name = projected_names.get(row["api_id"], row["canonical_name"])
        final_entries.append({
            "apiId": row["api_id"], "canonicalName": name,
            "candidateName": row["canonical_name"], "kind": row["api_kind"],
            "family": row["family"], "product": row["product"],
            "defaultPublicVisibility": row["product"] != "internal",
            "surfaceStatus": row["surface_status"],
            "implementationStatus": row["implementation_status"],
            "physicalSurfaceCount": row["physical_surface_count"],
        })
    final_by_id = {row["apiId"]: row for row in final_entries}
    resolved_count = candidate_count - len(forward_targets) - len(rejected_by_id)
    if len(final_entries) != resolved_count or len(final_by_id) != resolved_count:
        errors.append(f"resolved canonical logical count must be {resolved_count}: {len(final_entries)}")
    if len({row["canonicalName"] for row in final_entries}) != resolved_count:
        errors.append("resolved canonical names must be unique")
    final_kind_counts = Counter(row["kind"] for row in final_entries)
    final_products = Counter(row["product"] for row in final_entries)
    final_function_products = Counter(row["product"] for row in final_entries if row["kind"] == "function")
    expected_kind_counts = Counter(row["api_kind"] for row in candidate)
    expected_kind_counts.subtract(Counter(by_id[api_id]["api_kind"] for api_id in forward_targets))
    expected_kind_counts.subtract(Counter(by_id[api_id]["api_kind"] for api_id in rejected_by_id))
    if final_kind_counts != expected_kind_counts:
        errors.append(f"resolved kind counts mismatch: {dict(final_kind_counts)}")
    if final_function_products + retired_functions != FROZEN_FUNCTION_PRODUCTS:
        errors.append(f"resolved function product counts mismatch: {dict(final_function_products)}")

    final_edges = []
    for edge in current_edges:
        source_id = edge["logical_api_id"]
        resolved_id = forward_targets.get(source_id, source_id)
        if source_id in forward_targets:
            relation = "boundary-compatibility"
        elif source_id in projected_names and edge["relation"] == "canonical":
            relation = "placement-compatibility"
        elif edge["relation"] == "compatibility":
            relation = "name-compatibility"
        else:
            relation = "canonical"
        final_edges.append({**edge, "candidateApiId": source_id, "logical_api_id": resolved_id, "relation": relation})
    final_relations = Counter(edge["relation"] for edge in final_edges)
    expected_final_relations = Counter()
    for edge in current_edges:
        source_id = edge["logical_api_id"]
        if source_id in forward_targets:
            expected_final_relations["boundary-compatibility"] += 1
        elif source_id in projected_names and edge["relation"] == "canonical":
            expected_final_relations["placement-compatibility"] += 1
        elif edge["relation"] == "compatibility":
            expected_final_relations["name-compatibility"] += 1
        else:
            expected_final_relations["canonical"] += 1
    if final_relations != expected_final_relations:
        errors.append(f"resolved physical relations mismatch: {dict(final_relations)}")
    if any(edge["logical_api_id"] not in final_by_id for edge in final_edges):
        errors.append("resolved physical edge references absent logical API")
    constructor_edges = [edge for edge in final_edges if final_by_id[edge["logical_api_id"]]["kind"] == "constructor"]
    constructor_ids_with_canonical_edge = {
        edge["logical_api_id"] for edge in constructor_edges if edge["relation"] == "canonical"
    }
    missing_constructor_edges = [
        entry for entry in final_entries
        if entry["kind"] == "constructor" and entry["apiId"] not in constructor_ids_with_canonical_edge
    ]
    if any(entry["product"] not in {"runtime-profile", "official-package"} for entry in missing_constructor_edges):
        errors.append("portable/internal constructors must project to one canonical physical edge")
    expected_constructor_relations = {
        "canonical": final_kind_counts["constructor"] - len(missing_constructor_edges),
        "name-compatibility": retained_constructor_aliases,
    }
    if len(constructor_edges) != sum(expected_constructor_relations.values()) or Counter(edge["relation"] for edge in constructor_edges) != expected_constructor_relations:
        errors.append("constructor physical edges must preserve canonical and retained compatibility relations")
    if errors:
        print(encoded({"status": "FAIL", "errors": errors}), end="")
        return 1

    candidate_entries = []
    for row in ledger:
        api_id = row["api_id"]
        if api_id in rejected_by_id:
            replacement_id = rejected_by_id[api_id]["replacementApiId"]
            replacement_name = rejected_by_id[api_id]["replacementName"]
            if replacement_id in retired_by_id:
                current = retired_by_id[replacement_id]["replacement"]
                replacement_id = by_name.get(current["name"], {}).get("api_id")
                replacement_name = current["name"]
            candidate_entries.append({
                "apiId": api_id, "candidateName": row["canonical_name"], "kind": row["api_kind"],
                "family": row["family"], "candidateProduct": row["product"],
                "resolution": "rejected", "resolvedApiId": None, "resolvedCanonicalName": None,
                "replacementApiId": replacement_id,
                "replacementName": replacement_name,
                "judgment": rejected_by_id[api_id]["judgment"],
            })
            continue
        resolved_id = forward_targets.get(api_id, api_id)
        candidate_entries.append({
            "apiId": api_id, "candidateName": row["canonical_name"], "kind": row["api_kind"],
            "family": row["family"], "candidateProduct": row["product"],
            "resolution": "compatibility-forwarder" if api_id in forward_targets else "retained-logical",
            "resolvedApiId": resolved_id,
            "resolvedCanonicalName": final_by_id[resolved_id]["canonicalName"],
        })
    # 旧名・境界転送はRCCC C10で撤去済み。過去台帳はcanonical productの
    # provenance入力として読むが、現行compatibility surfaceへは投影しない。
    compatibility_entries = []
    resolved_function_slices = []
    slice_groups = {}
    for entry in final_entries:
        if entry["kind"] == "function":
            slice_groups.setdefault((entry["family"], entry["product"], entry["implementationStatus"]), []).append(entry)
    for key in sorted(slice_groups):
        rows = sorted(slice_groups[key], key=lambda entry: entry["canonicalName"])
        for offset in range(0, len(rows), 8):
            chunk = rows[offset:offset + 8]
            resolved_function_slices.append({
                "sliceId": f"P50-{key[0]}-{key[1]}-{key[2]}-{offset // 8 + 1:03d}",
                "family": key[0], "product": key[1], "initialStatus": key[2],
                "apiCount": len(chunk), "apiIds": [entry["apiId"] for entry in chunk],
                "canonicalNames": [entry["canonicalName"] for entry in chunk], "state": "queued",
            })
    function_count = final_kind_counts["function"]
    if sum(item["apiCount"] for item in resolved_function_slices) != function_count or any(item["apiCount"] > 8 for item in resolved_function_slices):
        raise AssertionError(f"resolved P50 slices must cover {function_count} functions in chunks of at most 8")
    outputs = {
        "candidate-decision-index.json": {
            "schemaVersion": "reml.stdlib-api-candidate-index/1", "count": candidate_count, "entries": candidate_entries,
        },
        "canonical-logical-index.json": {
            "schemaVersion": "reml.stdlib-logical-api/1", "source": str(CANDIDATE.relative_to(ROOT)),
            "counts": {"functions": final_kind_counts["function"], "types": final_kind_counts["type"], "constructors": final_kind_counts["constructor"], "total": resolved_count}, "entries": final_entries,
        },
        "logical-physical-edges.json": {
            "schemaVersion": "reml.stdlib-logical-physical-edges/1",
            "counts": {**dict(final_relations), "total": physical_count}, "edges": final_edges,
        },
        "compatibility-catalog.json": {
            "schemaVersion": "reml.stdlib-compatibility-catalog/1",
            "spellingMigrationCount": 0, "boundaryForwarderCount": 0,
            "packageRelocationCount": 0, "entries": compatibility_entries,
        },
        "resolved-function-slices.json": {
            "schemaVersion": "reml.stdlib-resolved-function-slices/1",
            "functionCount": function_count, "sliceCount": len(resolved_function_slices),
            "slices": resolved_function_slices,
        },
    }
    targets = {
        "portable-std": "compiler-checked-stdlib", "runtime-profile": "runtime-profile-catalog",
        "official-package": "official-package-registry", "internal": "no-public-projection",
    }
    for product_name, target in targets.items():
        entries = [entry for entry in final_entries if entry["product"] == product_name]
        outputs[f"products/{product_name}.json"] = {
            "schemaVersion": "reml.stdlib-product-catalog/1", "product": product_name,
            "projectionTarget": target,
            "unsupportedPolicy": "stable-diagnostic-required" if product_name == "runtime-profile" else "not-applicable",
            "publicProjectionAllowed": product_name != "internal",
            "count": len(entries), "entries": entries,
        }
    official_entries = outputs["products/official-package.json"]["entries"]
    package_groups = {}
    for entry in official_entries:
        namespace = ".".join(entry["canonicalName"].split(".")[:2])
        group = package_groups.setdefault(namespace, {
            "packageId": f"reml-{namespace.replace('.', '-')}",
            "namespace": namespace,
            "versioningOwner": f"PKG-{namespace.replace('.', '-').upper()}",
            "versioningPolicy": "independent-semver",
            "apiIds": [],
        })
        group["apiIds"].append(entry["apiId"])
    official_api_count = len(official_entries)
    if sum(len(group["apiIds"]) for group in package_groups.values()) != official_api_count:
        raise AssertionError("all official APIs must have a package/versioning owner")
    outputs["official-package-owners.json"] = {
        "schemaVersion": "reml.official-package-owners/1",
        "packageCount": len(package_groups),
        "apiCount": official_api_count,
        "packages": [package_groups[key] for key in sorted(package_groups)],
    }
    physical_debt = Counter(by_id[edge["candidateApiId"]]["product"] for edge in final_edges if by_id[edge["candidateApiId"]]["product"] in {"official-package", "internal"})
    summary = {
        "schemaVersion": "reml.stdlib-product-projection-summary/1", "status": "PASS",
        "candidateDecisionCount": candidate_count, "resolvedCanonicalLogicalCount": resolved_count,
        "publicCanonicalLogicalCount": sum(row["defaultPublicVisibility"] for row in final_entries), "internalLogicalCount": final_products["internal"],
        "physicalSurfaceCount": physical_count, "compatibilityForwarderCandidates": len(forward_targets),
        "packageRelocations": 11, "spellingMigrations": 187,
        "resolvedLogicalCounts": dict(final_kind_counts),
        "resolvedPhysicalRelations": dict(final_relations),
        "candidateProductCounts": dict(candidate_products),
        "resolvedProductCounts": dict(final_products),
        "resolvedFunctionProductCounts": dict(final_function_products),
        "logicalConstructors": final_kind_counts["constructor"], "physicalConstructorSurfaces": len(constructor_edges),
        "existingPhysicalPlacementDebt": dict(physical_debt),
        "newOfficialOrInternalPhysicalAdditions": 0,
        "officialPackageOwnerCount": len(package_groups),
        "resolvedFunctionSliceCount": len(resolved_function_slices),
        "browserHtmlAudit": "not-run-by-user-instruction",
    }
    outputs["projection-summary.json"] = summary
    stale = []
    for relative, value in outputs.items():
        path = OUTPUT / relative
        content = encoded(value)
        if check:
            if not path.exists() or path.read_text(encoding="utf-8") != content:
                stale.append(str(path.relative_to(ROOT)))
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8")
            print(f"generated: {path.relative_to(ROOT)}")
    if stale:
        print(encoded({"status": "FAIL", "stale": stale}), end="")
        return 1
    print(encoded(summary), end="")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
