#!/usr/bin/env python3
"""凍結済み入力から最終stdlib API referenceを決定的・原子的に生成する。"""
from __future__ import annotations

import argparse
import csv
import hashlib
import html
import json
import os
import re
import shutil
import subprocess
import tempfile
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path
from typing import Callable

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "libraries/std/api"
OUTPUT = ROOT / "docs/reference/stdlib-api"
LOGICAL = ROOT / "compiler/contracts/data/stdlib/logical/canonical-logical-index.json"
PUBLIC_MANIFEST = ROOT / "compiler/contracts/data/stdlib_api_manifest.json"
SYSTEM_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/system.json"
PLATFORM_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/platform.json"
ERRORS_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/errors.json"
NET_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/net.json"
PROFILE_NET_CONTRACT = ROOT / "runtime/profiles/net/reml-profile-net.json"
PROFILE_SERVICE_CONTRACT = ROOT / "runtime/profiles/service/reml-profile-service.json"
COLLECTIONS_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/collections.json"
CONCURRENCY_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/concurrency.json"
PATH_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/path.json"
INTEROP_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/interop.json"
ENCODE_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/encode.json"
MATH_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/math.json"
OFFICIAL_MATH_CONTRACT = ROOT / "libraries/plugins/math/reml-official-math.json"
OFFICIAL_TEXT_CONTRACT = ROOT / "libraries/plugins/text/reml-official-text.json"
OFFICIAL_PARSE_CONTRACT = ROOT / "libraries/plugins/core-parse/reml-official-parse.json"
LSP_DIAGNOSTIC = "std.tools.lsp.diagnostic"
LSP_DIAGNOSTIC_ID = "IAPI-AA16EF027160"
PARSE_DIAGNOSTICS = "official.parse.tooling.diagnostics"
PARSE_ENCODE_PUBLISH = "official.parse.tooling.encode_publish_diagnostics"
OFFICIAL_TEMPLATE_FILTERS = (
    "official.text.template.compile_with_filters",
    "official.text.template.compile_with_capabilities",
    "official.text.template.filters.empty",
    "official.text.template.filters.register_pure",
    "official.text.template.filters.register_secure",
    "official.text.template.render_to_sink",
    "official.text.template.render_to_sink_with_capabilities",
    "official.text.template.render_with_capabilities",
)
OFFICIAL_TEMPLATE_FILTER_TYPES = ("TemplateFilters", "SecureTemplate")
TEXT_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/text.json"
IO_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/io.json"
TIME_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/time.json"
PARSE_CONTRACT = ROOT / "compiler/contracts/data/stdlib/v3/families/parse.json"
CLOCK_FIXTURE = "tests/examples/runtime_smoke/std-canonical-time-clock-types.reml"
WAIT_FIXTURE = "tests/examples/runtime_smoke/std-canonical-time-cancellable-wait.reml"
CHECKED_MATH_FIXTURE = "tests/examples/runtime_smoke/std-canonical-math-checked-bounds-smoke.reml"
BIT_QUERIES_AND_ENUMERATE_FIXTURE = (
    "tools/reml/tests/fixtures/reliability/modules/bit_queries_and_enumerate.reml"
)
FLOAT_FUNCTIONS_FIXTURE = "tools/reml/tests/fixtures/reliability/modules/math_float_functions.reml"
COMPLEX_NUMBERS_FIXTURE = "tools/reml/tests/fixtures/reliability/modules/complex_numbers.reml"
TEXT_GENERATION_FIXTURE = "tools/reml/tests/fixtures/reliability/modules/text_generation.reml"
FLOAT_TEXT_FIXTURE = "tests/examples/runtime_smoke/std-canonical-text-float-roundtrip-smoke.reml"
STATISTICS_FIXTURE = "tests/examples/runtime_smoke/std-canonical-math-statistics-bounds-smoke.reml"
SEQUENTIAL_STATISTICS_FIXTURE = "tests/examples/runtime_smoke/std-canonical-math-sequential-statistics-smoke.reml"
SCHEMA_VERSIONING_FIXTURE = "tools/reml/tests/fixtures/schema-versioning.reml"
SCHEMA_PATCH_FIXTURE = "tools/reml/tests/fixtures/schema-patch-conflicts.reml"
SCHEMA_MAPPING_FIXTURE = "tools/reml/tests/fixtures/schema-mapping.reml"
SEQUENTIAL_STATISTICS_IDS = {
    "std.math.mean": "IAPI-44C7D4401A0F",
    "std.math.variance": "IAPI-06781E31155B",
}
OFFICIAL_STATISTICS_NAMES = {
    "official.math.array.mean": "official.math.mean",
    "official.math.array.variance": "official.math.variance",
}
ITER_GENERATION_APIS = {
    "std.collections.iter.empty",
    "std.collections.iter.once",
    "std.collections.iter.try_unfold",
}
COLLECTION_ACCESS_FIXTURE = "tools/reml/tests/fixtures/reliability/collections/access_methods.reml"
MAP_OPERATIONS_ON_MIR = {
    f"std.collections.map.{name}" for name in ("keys", "merge", "remove", "update", "values")
}
TRY_COLLECT = "std.collections.iter.try_collect"
TRY_COLLECT_FIXTURE = "tests/examples/runtime_smoke/std-canonical-collections-try-collect-audit-smoke.reml"
PARSE_U64 = "std.parse.parse_u64"
PARSE_U64_FIXTURE = "tests/examples/runtime_smoke/std-parse-u64-boundaries-smoke.reml"
STREAM_STATE_VALUES = {"std.parse.stream.state", "std.parse.stream.state_v2"}
STREAM_TAKE_VALUES = {"std.parse.stream.take_continuation", "std.parse.stream.take_continuation_v2"}
STREAM_TAKE_FIXTURE = "tests/examples/runtime_smoke/std-parse-stream-take-continuation-smoke.reml"
STREAM_TERMINALS = {
    "std.parse.stream.cancel", "std.parse.stream.cancel_v2", "std.parse.stream.feeder_error_v2",
    "std.parse.stream.finish", "std.parse.stream.finish_v2",
}
TASK_RACE_INDEX = "std.concurrency.task.race_index"
TASK_RACE_VALUES = {
    TASK_RACE_INDEX, "std.concurrency.task.try_race",
    "std.concurrency.task.race_cancel_remaining", "std.concurrency.task.first_success",
}
# 凍結後に加えた、`scope`・`spawn` と組み合わせて使う API。
STRUCTURED_TASK_VALUES = {
    f"std.concurrency.task.{name}" for name in ("sleep", "result", "first_ok", "task_scope.cancel")
}
STRUCTURED_TASK_FIXTURE = "tools/reml/tests/structured_concurrency.rs"
TASK_RACE_INDEX_FIXTURE = "tests/examples/runtime_smoke/std-concurrency-task-race-index-smoke.reml"
STREAM_COUNT_VALUES = {"std.parse.stream.received_bytes_v2", "std.parse.stream.reclaimed_bytes_v2"}
STREAM_LEGACY_VALUES = {
    f"std.parse.stream.{name}" for name in (
        "status", "status_v2",
        "to_result", "to_result_v2", "rest_v2",
    )
}
STREAM_LEGACY_FIXTURE = "runtime/src/parse/ffi/tests/abi_decoder_tests/streams.rs"
STREAM_STATE_FIXTURE = "tests/examples/runtime_smoke/std-parse-stream-state-smoke.reml"
STREAM_STATE_OWNER = "runtime/src/parse/ffi/stream_runtime.rs"
PROCESS_ADAPTER_FIXTURE = "tools/reml/tests/fixtures/reliability/io/verify_process_adapters.sh"
PROCESS_OUTPUT_FIXTURE = "tools/reml/tests/fixtures/reliability/io/verify_process_output_retry.sh"
PLATFORM_MEMORY_FIXTURE = "tools/reml/tests/fixtures/reliability/io/verify_platform_memory.sh"
HTTP_REUSE_FIXTURE = "tools/reml/tests/fixtures/reliability/io/verify_http_request_reuse.py"
HTTP_PROGRESS_FIXTURE = "tools/reml/tests/fixtures/reliability/io/verify_http_progress.py"
HTTP_SERVICE_FIXTURE = "tools/reml/tests/fixtures/reliability/io/verify_http_service_limits.py"
HTTP_RESPONSE_STATUS_FIXTURE = "tools/reml/tests/fixtures/reliability/io/verify_http_response_status.py"
SOCKET_CLOSE_FIXTURE = "tools/reml/tests/fixtures/reliability/io/verify_socket_close.py"
NET_PORTS_FIXTURE = "tools/reml/tests/fixtures/reliability/io/verify_net_ports.sh"
NAMING_RESOLVER_FIXTURE = "tools/reml/tests/fixtures/reliability/io/verify_naming_resolver.sh"
PLATFORM_MEMORY_TYPES = {"MappedMemory", "SharedMemory", "MmapFlags", "MmapRequest", "MemoryProtection", "SharedMemoryRequest"}
MIGRATIONS = DATA / "name-migration-ledger.csv"
FILES = ["api-reference.json", "api-reference.csv", "README.md", "index.html", "app.js", "validation-report.json"]
CATALOG = ROOT / "compiler/contracts/data/stdlib/v3"
# 凍結済み台帳の番号付き章名を、文書サイトと同じ参照先に結び付ける。
REFERENCE_PAGES = json.loads((ROOT / "docs/reference/pages.json").read_text(encoding="utf-8"))
REFERENCE_CHAPTERS = {Path(previous).name: current for previous, current in REFERENCE_PAGES.items()}
REFERENCE_CHAPTERS["types-Inference.md"] = "spec/values/values-and-types.md"
REFERENCE_CHAPTERS["runtime-profile-package.md"] = "runtime/profiles/package/reference.md"
SEARCH_TERMS = {
    "std.text.find": ["文字列検索", "部分文字列", "リテラル検索"],
    "std.text.unicode.normalize": ["正規化", "Unicode 正規化", "NFC", "NFD", "NFKC", "NFKD"],
    "std.text.unicode.find_canonical": ["正準等価検索", "Unicode 検索"],
    "std.net.http.request": ["標準 HTTP", "HTTP 送信", "HTTP 前段"],
    "official.net.http.send": ["公式 HTTP", "HTTP 送信", "HTTP 取消し"],
    "official.net.http.get": ["公式 HTTP", "HTTP GET"],
    "std.testing.test": ["テスト", "基本のテスト"],
    "official.testing.snapshot.assert_snapshot": ["テスト スナップショット", "スナップショット", "snapshot"],
}
RELATED_APIS = {
    "std.text.find": ["std.text.unicode.normalize", "std.text.unicode.find_canonical"],
    "std.net.http.request": ["official.net.http.send", "official.net.http.get"],
    "std.testing.test": ["official.testing.snapshot.assert_snapshot"],
}
DOCUMENT_SECTIONS = {
    "std.text.find": "6-検索置換ビルダー",
    "std.text.unicode.normalize": "8-stdtextunicode",
    "std.net.http.request": "6-stdnethttp",
    "official.net.http.send": "41-標準httpからの移行",
}


def read(path: Path):
    return json.loads(path.read_text())


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def generated_at() -> str:
    epoch = int(os.environ.get("SOURCE_DATE_EPOCH", "0"))
    return datetime.fromtimestamp(epoch, timezone.utc).isoformat().replace("+00:00", "Z")


def import_alias(name: str) -> str:
    return "".join(part[:1].upper() + part[1:] for part in name.split("_"))


def add_discovery(entries, migrations, public_entries):
    core_paths = {entry["sourcePath"] for entry in public_entries if entry["category"] == "value"}
    provided = {}
    contracts = [
        *sorted((ROOT / "libraries/plugins").glob("*/reml-official-*.json")),
        *sorted((ROOT / "runtime/profiles").glob("*/reml-profile-*.json")),
    ]
    for path in contracts:
        contract = read(path)
        provider = contract.get("package") or contract.get("profile")
        if not provider or not isinstance(provider.get("id"), str):
            continue
        for value in contract.get("values", []):
            if isinstance(value, str) and value.startswith(provider["namespace"] + "."):
                provided[value] = (provider["id"], provider["namespace"])
    by_id = {entry["apiId"]: entry for entry in entries}
    indexed = {path for entry in entries for path in (entry["canonicalName"], entry.get("sourcePath"))}
    # 凍結済みの論理件数と、現在の公開マニフェストから引ける呼び出し面を対応づける。
    published_calls = []
    surfaces = {}
    for file in sorted((CATALOG / "families").glob("*.json")):
        contract = read(file).get("contract", {})
        routes = {row["surfaceKey"]: row for row in contract.get("execution", [])}
        for surface in contract.get("surfaces", []):
            if surface["category"] == "value":
                surfaces[surface["canonicalPath"]] = (
                    surface["specificationOwner"], routes.get(surface["key"], {}),
                )
    namespace_specs = defaultdict(Counter)
    for entry in entries:
        parts = entry["canonicalName"].split(".")
        if len(parts) >= 2:
            namespace_specs[".".join(parts[:2])][entry["specOwner"]] += 1
    canonical_by_source = {
        entry["sourcePath"]: entry.get("identityPath", entry["sourcePath"])
        for entry in public_entries if entry["category"] == "value"
    }
    for source in sorted(core_paths | provided.keys()):
        canonical = canonical_by_source.get(source, source)
        if source in indexed or canonical in indexed:
            continue
        namespace = ".".join(source.split(".")[:2])
        fallback = namespace_specs[namespace].most_common(1)
        spec, route = surfaces.get(canonical, (fallback[0][0] if fallback else "", {}))
        availability = {}
        for engine in route.get("availability", {}).get("engines", []):
            key = {"public_mir": "mir", "wasm": "wasm_wasi"}.get(engine["engine"], engine["engine"])
            availability[key] = engine["availability"]["status"].replace("_", "-")
        published_calls.append({
            "canonicalName": canonical, "displayName": source, "sourcePath": source, "kind": "function",
            "public": True, "specOwner": spec, "availability": availability,
        })
        indexed.update((source, canonical))
    searchable = entries + published_calls
    by_name = {entry["canonicalName"]: entry for entry in searchable}
    aliases = defaultdict(set)
    for migration in migrations:
        target = by_id.get(migration["targetApiId"]) or by_name.get(migration["canonicalName"])
        if target:
            aliases[target["canonicalName"]].add(migration["legacyName"])
    for entry in searchable:
        name = entry["canonicalName"]
        result = {}
        # 凍結した API 台帳の旧パスを現行の定義先へ解決する。
        entry["specOwner"] = re.sub(
            r"docs/(?:spec/|reference/[\w-]+/)[0-4]-(?:\d+|x)-([\w-]+\.md)",
            lambda match: REFERENCE_CHAPTERS.get(match[1], match[0]),
            entry["specOwner"],
        )
        if entry["specOwner"] == "compiler/execution/reference/execution-modes.md":
            if name.startswith("profile.host."):
                entry["specOwner"] = "runtime/profiles/host/reference.md"
            elif name.startswith("profile.web."):
                entry["specOwner"] = "runtime/profiles/web/reference.md"
        elif name.startswith("profile.package.") and entry["specOwner"] in {
            "tools/reml/reference/package-manager-cli.md",
            "docs/reference/ecosystem/runtime-profile-package.md",
        }:
            entry["specOwner"] = REFERENCE_CHAPTERS["runtime-profile-package.md"]
        spec = entry["specOwner"].split(";", 1)[0].split("#", 1)[0]
        if (spec.startswith("spec/") or spec in REFERENCE_PAGES.values()) and (ROOT / spec).is_file():
            anchor = DOCUMENT_SECTIONS.get(name)
            definition = Path(os.path.relpath(ROOT / spec, OUTPUT)).as_posix()
            result["definition"] = definition + (f"#{anchor}" if anchor else "")
        if name in SEARCH_TERMS:
            result["keywords"] = SEARCH_TERMS[name]
        if name in RELATED_APIS:
            result["related"] = [related for related in RELATED_APIS[name] if related in by_name]
        if aliases[name]:
            result["legacyNames"] = sorted(aliases[name])

        source = entry.get("sourcePath", name)
        if entry["public"] and entry["kind"] == "function" and (source in core_paths or source in provided):
            owner, _ = source.rsplit(".", 1)
            alias = import_alias(owner.rsplit(".", 1)[-1])
            if source in provided:
                package, namespace = provided[source]
                dependency_alias = import_alias(namespace.rsplit(".", 1)[-1])
                if alias == dependency_alias:
                    alias = f"{alias}Api"
                result.update(package=package, dependencyAlias=dependency_alias)
                module_path = f"package({dependency_alias}).{owner}"
            else:
                module_path = owner
            entry["sourcePath"] = source
            result.update(module=owner, alias=alias, use=f"use {module_path} as {alias}")
        if result:
            entry["discovery"] = result
    return published_calls


def require(value: bool, message: str) -> None:
    if not value:
        raise RuntimeError(message)


def load_inputs():
    baseline = read(DATA / "release-surface-baseline.json")
    logical_doc = read(LOGICAL)
    ledger = read(DATA / "implementation-ledger.json")
    edges = read(DATA / "logical-physical-edges.json")
    with MIGRATIONS.open(newline="") as handle:
        migrations = list(csv.DictReader(handle))
    return baseline, logical_doc, ledger, edges, migrations


def current_reference_name(name: str) -> str | None:
    if name in OFFICIAL_STATISTICS_NAMES:
        return OFFICIAL_STATISTICS_NAMES[name]
    if name == "std.text.slice":
        return "std.text.slice_by_byte"
    if name == "std.text.slice_from":
        return "std.text.slice_from_byte"
    if name.startswith(
        ("std.collections.cell.", "std.collections.ref.", "std.collections.vec.")
    ):
        return None
    if name in {
        "std.system.environment.get",
        "std.collections.iter.collect_vec",
        "std.collections.list.of_iter",
        "std.collections.table.to_map",
        "std.encode.JsonDecode",
        "std.encode.JsonEncode",
        "official.encode.TomlDecode",
        "official.encode.TomlEncode",
        "std.text.as_bytes",
        "std.text.bytes.from_slice",
        "std.text.bytes.decode_utf8",
        "std.parse.stream.continuation",
        "std.parse.stream.continuation_v2",
        "std.time.monotonic_now",
        "std.time.timestamp_now",
    }:
        return None
    prefix = "std.system.flags."
    if not name.startswith(prefix):
        return name
    suffix = name.removeprefix(prefix)
    if suffix.split("::", 1)[0] in {"CliError", "CliErrorKind"}:
        return f"std.system.cli.{suffix}"
    return None


def current_contract_entries(
    public_entries: list[dict], baseline_names: set[str],
    contract_path: Path, includes: Callable[[str], bool],
    family: str, contract_owner: str, test_owner: str, runtime_owner: str | None = None,
):
    public_paths = {entry["sourcePath"] for entry in public_entries}
    contract = read(contract_path)["contract"]
    frontend = {entry["surfaceKey"]: entry for entry in contract["frontend"]}
    execution = {entry["surfaceKey"]: entry for entry in contract["execution"]}
    abis = {entry["logicalOperation"]: entry for entry in contract["artifactAbis"]}
    for surface in contract["surfaces"]:
        name = surface["canonicalPath"]
        category = surface["category"]
        source_path = name.replace("::", ".") if category == "constructor" else name
        if not includes(name) or name in baseline_names or source_path not in public_paths:
            continue
        surface_key = surface["key"]
        signature = frontend[surface_key]["signature"] if category == "value" else surface["declaration"]
        require(signature is not None, f"current reference requires a signature: {name}")
        fingerprint = hashlib.sha256(json.dumps(signature, sort_keys=True).encode()).hexdigest()
        route = execution.get(surface_key)
        availability = (
            {
                ("mir" if engine["engine"] == "public_mir" else engine["engine"]):
                    engine["availability"]["status"].replace("_", "-")
                for engine in route["availability"]["engines"]
            }
            if route else {"frontend": "supported", "mir": "supported", "llvm_aot": "supported"}
        )
        yield {
            "apiId": surface_key,
            "canonicalName": name,
            "displayName": source_path,
            "sourcePath": source_path,
            "kind": "function" if category == "value" else category,
            "family": family,
            "product": "portable-std",
            "public": True,
            "surfaceStatus": "physical-canonical",
            "implementationStatus": "complete",
            "testStatus": "complete",
            "referenceStatus": "input-ready",
            "specOwner": surface["specificationOwner"],
            "owners": {
                "contract": contract_owner,
                "frontend": frontend[surface_key]["sourceOwner"],
                "backend": route["backendOwner"] if route else "compiler/backend/llvm/src/codegen.rs",
                "runtime": (
                    runtime_owner if runtime_owner is not None
                    else abis[name]["providers"][0]["sourceOwner"] if category == "value"
                    else "runtime/src/numeric/checked_convert.rs" if family == "math"
                    else "runtime/src/collections_callback_abi.rs"
                ),
                "test": test_owner,
            },
            "availability": availability,
            "physicalSurfaces": [{
                "key": surface_key,
                "path": name,
                "relation": "canonical",
                "contractOwner": f"{contract_path.relative_to(ROOT)}#{surface_key}",
            }],
            "migrations": [],
            "semanticFingerprint": fingerprint,
            "lastVerified": "2026-12-07",
        }


def update_owner_paths(entries: list[dict]) -> None:
    """台帳と証跡は当時のまま保持し、公開する担当ファイルだけを移管先へ案内する。"""
    paths = read(Path(__file__).with_name("owner-paths.json"))
    directories = {src: dst for src, dst in paths.items() if src.endswith("/")}

    def current(match: re.Match) -> str:
        original = match.group()
        target = paths.get(original)
        if target is None:
            for old, new in directories.items():
                if original.startswith(old):
                    target = new + original[len(old):]
                    break
        if target is None:
            return original
        require((ROOT / target).exists(), f"担当ファイルの移管先がありません: {original} → {target}")
        return target

    # 同じ欄に複数のファイルや関数名、説明が含まれるため、パスの部分だけを置換する。
    locator = re.compile(r"(?:compiler|runtime|tools|libraries|docs)/[\w./-]+")
    for entry in entries:
        for key, value in entry["owners"].items():
            if isinstance(value, str):
                entry["owners"][key] = locator.sub(current, value)


def build_reference():
    baseline, logical_doc, ledger, edges, migrations = load_inputs()
    public_entries = read(PUBLIC_MANIFEST)["entries"]
    source_paths_by_identity = {
        entry["identityPath"]: entry["sourcePath"] for entry in public_entries
        if "identityPath" in entry
    }
    constructor_source_paths = {
        entry["sourcePath"] for entry in public_entries
        if entry["category"] == "constructor"
    }
    ledger_by_id = {row["api_id"]: row for row in ledger}
    logical = logical_doc["entries"]
    logical_ids = {row["apiId"] for row in logical}
    logical_names = {row["canonicalName"]: row["apiId"] for row in logical}
    edges_by_id: dict[str, list[dict]] = defaultdict(list)
    for edge in edges:
        require(edge["logical_api_id"] in ledger_by_id, f"orphan physical edge: {edge['physical_key']}")
        edges_by_id[edge["logical_api_id"]].append(edge)
    migrations_by_name: dict[str, list[dict]] = defaultdict(list)
    migration_rows = []
    for row in migrations:
        target = logical_names.get(row["canonical_name"])
        item = {
            "migrationId": row["migration_id"],
            "legacyName": row["legacy_name"],
            "canonicalName": row["canonical_name"],
            "targetApiId": target,
            "targetResolution": "resolved-logical" if target else "compatibility-only-no-resolved-logical-target",
            "kind": row["migration_kind"],
            "family": row["family"],
            "currentState": row["current_state"],
            "targetState": row["target_state"],
            "forwardingSemantics": row["forwarding_semantics"],
            "diagnosticPhase": row["diagnostic_phase"],
            "automaticFix": row["automatic_fix"],
            "earliestRemoval": row["earliest_removal"],
            "removalAuthorized": row["removal_authorized"] == "yes",
            "reason": row["reason"],
        }
        migration_rows.append(item)
        migrations_by_name[row["canonical_name"]].append(item)
    entries = []
    for logical_row in sorted(logical, key=lambda row: (row["canonicalName"], row["apiId"])):
        api_id = logical_row["apiId"]
        name = current_reference_name(logical_row["canonicalName"])
        if name is None:
            continue
        ledger_row = ledger_by_id[api_id]
        physical = [
            {
                "key": edge["physical_key"],
                "path": edge["physical_path"],
                "relation": edge["relation"],
                "contractOwner": edge["contract_owner"],
            }
            for edge in sorted(edges_by_id.get(api_id, []), key=lambda edge: edge["physical_key"])
        ]
        entry = {
            "apiId": api_id,
            "canonicalName": name,
            "displayName": name.replace("::", "."),
            "kind": logical_row["kind"],
            "family": logical_row["family"],
            "product": logical_row["product"],
            "public": logical_row["defaultPublicVisibility"],
            "surfaceStatus": ledger_row["surface_status"],
            "implementationStatus": ledger_row["implementation_status"],
            "testStatus": ledger_row["test_status"],
            "referenceStatus": ledger_row["reference_status"],
            "specOwner": ledger_row["spec_owner"],
            "owners": {
                "contract": ledger_row["contract_owner"],
                "frontend": ledger_row["frontend_owner"],
                "backend": ledger_row["backend_owner"],
                "runtime": ledger_row["runtime_owner"],
                "test": ledger_row["test_owner"],
            },
            "availability": ledger_row["availability_by_target"],
            "physicalSurfaces": physical,
            "migrations": migrations_by_name.get(logical_row["canonicalName"], []),
            "semanticFingerprint": ledger_row["semantic_fingerprint"],
            "lastVerified": ledger_row["last_verified"],
        }
        if entry["kind"] == "constructor":
            source_paths = [
                surface["path"].replace("::", ".") for surface in physical
                if surface["relation"] == "canonical"
            ]
            require(len(source_paths) <= 1, f"multiple canonical constructor paths: {api_id}")
            if source_paths:
                source_path = source_paths[0]
                require(source_path in constructor_source_paths,
                        f"constructor source path missing from public manifest: {api_id}: {source_path}")
                entry["sourcePath"] = source_path
        elif entry["kind"] == "function" and entry["canonicalName"] in source_paths_by_identity:
            entry["sourcePath"] = source_paths_by_identity[entry["canonicalName"]]
        if name in OFFICIAL_STATISTICS_NAMES.values():
            official = read(OFFICIAL_MATH_CONTRACT)
            require(
                name in official["values"] and any(route["path"] == name for route in official["abi"]["routes"]),
                f"official Math reference requires a package route: {name}",
            )
            key = f"value:{name}"
            entry["sourcePath"] = name
            entry["physicalSurfaces"].append({
                "key": key,
                "path": name,
                "relation": "canonical",
                "contractOwner": str(OFFICIAL_MATH_CONTRACT.relative_to(ROOT)),
            })
            entry["lastVerified"] = "2026-12-07"
        entries.append(entry)
    baseline_names = {entry["canonicalName"] for entry in entries}
    profile_net = read(PROFILE_NET_CONTRACT)
    net_routes = {route["path"]: route for route in profile_net["abi"]["routes"]}
    socket_address_lookups = {"profile.net.tcp.local_address", "profile.net.udp.local_address"}
    for name in sorted(socket_address_lookups | {"profile.net.udp.close"}):
        require(name not in baseline_names, f"ネットワークプロファイルの公開面が重複しています: {name}")
        bind_path = name.rsplit(".", 1)[0] + ".bind"
        bind = next(entry for entry in entries if entry["canonicalName"] == bind_path)
        entries.append({**bind, "apiId": f"value:{name}", "canonicalName": name, "displayName": name})
    changed_socket_operations = socket_address_lookups | {
        "profile.net.tcp.close", "profile.net.udp.close", "profile.net.udp.receive_from", "profile.net.udp.send_to",
    }
    http_error_declaration = next(
        surface["declaration"]
        for surface in read(NET_CONTRACT)["contract"]["surfaces"]
        if surface["canonicalPath"] == "HttpError"
    )
    for entry in entries:
        name = entry["canonicalName"]
        if name in {"std.net.HttpError", "std.net.http.request", "official.net.http.send"}:
            entry["owners"]["test"] = HTTP_PROGRESS_FIXTURE
            entry["lastVerified"] = "2026-12-09"
        if name == "std.net.HttpError":
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(http_error_declaration, sort_keys=True).encode()
            ).hexdigest()
        if name in {"std.net.url.parse", "std.net.url.build"}:
            entry["owners"]["test"] = NET_PORTS_FIXTURE
            entry["lastVerified"] = "2026-12-09"
        if name == "std.net.naming.resolve":
            entry["owners"]["test"] = NAMING_RESOLVER_FIXTURE
            entry["lastVerified"] = "2026-12-09"
        if name not in changed_socket_operations:
            continue
        require(name in profile_net["values"] and name in net_routes,
                f"ネットワークプロファイルの公開宣言とネイティブABIの対応が必要です: {name}")
        entry["sourcePath"] = name
        entry["physicalSurfaces"] = [{
            "key": f"value:{name}",
            "path": name,
            "relation": "canonical",
            "contractOwner": str(PROFILE_NET_CONTRACT.relative_to(ROOT)),
        }]
        test_owner = NET_PORTS_FIXTURE if name in socket_address_lookups else SOCKET_CLOSE_FIXTURE
        entry["owners"] = {**entry["owners"], "test": test_owner}
        entry["semanticFingerprint"] = hashlib.sha256(json.dumps(net_routes[name], sort_keys=True).encode()).hexdigest()
        entry["lastVerified"] = "2026-12-09"
    service = read(PROFILE_SERVICE_CONTRACT)
    service_routes = {route["path"]: route for route in service["abi"]["routes"]}
    service_types = {declaration["canonicalPath"]: declaration for declaration in service["types"]}
    serve = next(entry for entry in entries if entry["canonicalName"] == "profile.service.http.serve")
    service_availability = serve["availability"].copy()
    service_shapes = {
        serve["canonicalName"]: ("value", service_routes[serve["canonicalName"]]),
        "profile.service.http.safe_options": ("value", service_routes["profile.service.http.safe_options"]),
        "profile.service.Shutdown": ("type", service_types["profile.service.Shutdown"]),
        "profile.service.ServeReport": ("type", service_types["profile.service.ServeReport"]),
        "profile.service.ServeReason": ("type", service_types["profile.service.ServeReason"]),
    }
    for tag, variant in enumerate(("RequestLimitReached", "ShutdownRequested")):
        service_shapes[f"profile.service.ServeReason::{variant}"] = ("constructor", {"tag": tag})
    status_values = [
        "profile.service.http.ResponseStatus.from_int", "profile.service.http.text",
        "profile.service.http.json",
    ]
    status_shapes = {name: ("value", service_routes[name]) for name in status_values}
    for name in ("profile.service.ResponseStatus", "profile.service.ResponseStatusCode"):
        status_shapes[name] = ("type", service_types[name])
    statuses = service["provider"]["finalResponseStatus"]
    for name, tag in statuses["named"].items():
        status_shapes[f"profile.service.ResponseStatus::{name}"] = ("constructor", {"tag": tag})
    status_shapes["profile.service.ResponseStatus::Other"] = (
        "constructor", {"tag": statuses["otherTag"], "parameters": ["ResponseStatusCode"]}
    )
    service_shapes.update(status_shapes)
    entries_by_name = {entry["canonicalName"]: entry for entry in entries}
    for name, (kind, shape) in service_shapes.items():
        key_path = name if kind == "value" else name.removeprefix("profile.service.")
        key = f"{kind}:{key_path}"
        source_path = name.replace("::", ".") if kind == "constructor" else name
        entry = entries_by_name.get(name)
        if entry is None:
            entry = {
                **serve, "apiId": key, "canonicalName": name, "displayName": source_path,
                "kind": "function" if kind == "value" else kind, "migrations": [],
            }
            entries.append(entry)
        entry.update({
            "sourcePath": source_path,
            "surfaceStatus": "physical-canonical",
            "implementationStatus": "complete",
            "testStatus": "complete",
            "referenceStatus": "input-ready",
            "owners": {**serve["owners"], "test": HTTP_RESPONSE_STATUS_FIXTURE
                       if name in status_shapes else HTTP_SERVICE_FIXTURE},
            "availability": service_availability,
            "physicalSurfaces": [{
                "key": key,
                "path": key_path,
                "relation": "canonical",
                "contractOwner": str(PROFILE_SERVICE_CONTRACT.relative_to(ROOT)),
            }],
            "semanticFingerprint": hashlib.sha256(json.dumps({
                "shape": shape, "serve": service_routes[serve["canonicalName"]],
            }, sort_keys=True).encode()).hexdigest(),
            "lastVerified": "2026-12-09",
        })
    template = next(entry for entry in entries if entry["canonicalName"] == "official.text.template.compile")
    official_text = read(OFFICIAL_TEXT_CONTRACT)
    routes = {route["path"]: route for route in official_text["abi"]["routes"]}
    shapes = {name: ("value", routes[name]) for name in OFFICIAL_TEMPLATE_FILTERS if name in routes}
    require(
        len(shapes) == len(OFFICIAL_TEMPLATE_FILTERS)
        and all(name in official_text["values"] for name in shapes),
        "テンプレートフィルターの公開宣言とネイティブABIの対応が必要です",
    )
    types = {item["canonicalPath"]: item for item in official_text["types"]}
    for name in OFFICIAL_TEMPLATE_FILTER_TYPES:
        require(name in types, f"公式テキストパッケージの型宣言が必要です: {name}")
        shapes[name] = ("type", types[name])
    for name, (category, shape) in shapes.items():
        require(name not in baseline_names, f"テンプレートフィルターの公開面が重複しています: {name}")
        key = f"{category}:{name}"
        entries.append({
            **template,
            "apiId": key,
            "canonicalName": name,
            "displayName": name,
            "sourcePath": name,
            "kind": "function" if category == "value" else category,
            "physicalSurfaces": [{
                "key": key,
                "path": name,
                "relation": "canonical",
                "contractOwner": str(OFFICIAL_TEXT_CONTRACT.relative_to(ROOT)),
            }],
            "semanticFingerprint": hashlib.sha256(json.dumps(shape, sort_keys=True).encode()).hexdigest(),
            "lastVerified": "2026-12-08",
        })
    # N138 restores a current canonical entry for the standard constructor and
    # preserves the frozen candidate and its historical relationship as inputs.
    lsp_standard = next(entry for entry in entries if entry["canonicalName"] == f"{LSP_DIAGNOSTIC}_related")
    lsp_entry = ledger_by_id[LSP_DIAGNOSTIC_ID]
    lsp_edges = edges_by_id[LSP_DIAGNOSTIC_ID]
    require(
        lsp_entry["canonical_name"] == LSP_DIAGNOSTIC and len(lsp_edges) == 1
        and lsp_edges[0]["physical_path"] == LSP_DIAGNOSTIC,
        "N138の標準LSP診断コンストラクターのAPI IDと物理経路が必要です",
    )
    entries.append({
        **lsp_standard,
        "apiId": LSP_DIAGNOSTIC_ID,
        "canonicalName": LSP_DIAGNOSTIC,
        "displayName": LSP_DIAGNOSTIC,
        "sourcePath": LSP_DIAGNOSTIC,
        "physicalSurfaces": [{
            "key": lsp_edges[0]["physical_key"],
            "path": LSP_DIAGNOSTIC,
            "relation": "canonical",
            "contractOwner": lsp_edges[0]["contract_owner"],
        }],
        "semanticFingerprint": lsp_entry["semantic_fingerprint"],
        "lastVerified": "2026-12-08",
    })
    parse = read(OFFICIAL_PARSE_CONTRACT)
    parse_routes = {route["path"]: route for route in parse["abi"]["routes"]}
    accessor = next(entry for entry in entries if entry["canonicalName"] == PARSE_DIAGNOSTICS)
    for name in (PARSE_DIAGNOSTICS, PARSE_ENCODE_PUBLISH):
        require(name in parse["values"] and name in parse_routes, f"公式パーサーの公開経路が必要です: {name}")
        key = f"value:{name}"
        updated = {
            "sourcePath": name,
            "physicalSurfaces": [{
                "key": key,
                "path": name,
                "relation": "canonical",
                "contractOwner": str(OFFICIAL_PARSE_CONTRACT.relative_to(ROOT)),
            }],
            "lastVerified": "2026-12-08",
        }
        if name == PARSE_DIAGNOSTICS:
            accessor.update(updated)
        else:
            entries.append({
                **accessor,
                **updated,
                "apiId": key,
                "canonicalName": name,
                "displayName": name,
                "availability": {**accessor["availability"], "mir": "unsupported"},
                "semanticFingerprint": hashlib.sha256(json.dumps(parse_routes[name], sort_keys=True).encode()).hexdigest(),
            })
    for entry in current_contract_entries(
        public_entries, baseline_names, MATH_CONTRACT,
        lambda name: name in SEQUENTIAL_STATISTICS_IDS, "math",
        "libraries/std/math/api/values.rs", SEQUENTIAL_STATISTICS_FIXTURE,
    ):
        entry["apiId"] = SEQUENTIAL_STATISTICS_IDS[entry["canonicalName"]]
        entry["availability"]["wasm_core"] = "unsupported"
        entries.append(entry)
    entries.extend(current_contract_entries(
        public_entries, baseline_names, SYSTEM_CONTRACT,
        lambda name: name.startswith("std.system.cli."), "system-process-cli",
        "libraries/std/system/api/flags.rs",
        "tests/examples/runtime_smoke/std-canonical-system-flags-validate-smoke.reml",
    ))
    realtime_types = {"TimerHandle", "TimerHandler", "TimerEvent", "RealTimeError", "RealTimeErrorKind"}
    scheduler_types = {"RealTimeSchedulingPolicy", "RealTimeScopeError"}

    def is_realtime_scheduler(name):
        return (
            name in scheduler_types
            or name == "std.system.runtime.realtime.with_scheduler"
            or name == "RealTimeErrorKind::SchedulerFailed"
            or name.startswith(("RealTimeSchedulingPolicy::", "RealTimeScopeError::"))
        )

    for entry in current_contract_entries(
        public_entries, baseline_names, SYSTEM_CONTRACT,
        lambda name: (name.startswith(("std.system.runtime.realtime.", "RealTimeErrorKind::"))
                      or name in realtime_types) and not is_realtime_scheduler(name),
        "system-runtime", "libraries/std/system/api/runtime.rs",
        "tools/reml/tests/fixtures/reliability/io/realtime_timer_handler.reml",
        "runtime/src/system_realtime_abi.rs",
    ):
        if entry["kind"] == "function":
            entry["availability"].update(macos="supported", linux="supported", windows="not-audited",
                                         mir="unsupported", wasm_core="unsupported")
        entry["lastVerified"] = "2026-12-09"
        entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, SYSTEM_CONTRACT,
        is_realtime_scheduler,
        "system-runtime", "libraries/std/system/api/runtime.rs",
        "tools/reml/tests/fixtures/reliability/io/realtime_scheduler_scope.reml",
        "runtime/src/system_scheduler_abi.rs",
    ):
        if entry["kind"] == "function":
            entry["availability"].update(macos="supported", linux="supported", windows="not-audited",
                                         mir="unsupported", wasm_core="unsupported")
        entry["lastVerified"] = "2026-12-10"
        entries.append(entry)
    for contract, paths, family, owner, runtime in (
        (
            SYSTEM_CONTRACT,
            {"std.system.process.exit_code", "std.system.process.exit_signal"},
            "system-process-cli", "system_flags_catalog", "system_process_abi.rs",
        ),
        (
            PLATFORM_CONTRACT,
            {"std.platform.system.process.from_child", "std.platform.system.process.into_child"},
            "platform", "platform_values_catalog", "platform_process_abi/transfer.rs",
        ),
    ):
        for entry in current_contract_entries(
            public_entries, baseline_names, contract, paths.__contains__, family,
            f"compiler/contracts/src/stdlib/v3/{owner}.rs", PROCESS_ADAPTER_FIXTURE,
            f"runtime/src/{runtime}",
        ):
            entry["availability"].update(macos="supported", linux="not-audited", windows="not-audited")
            entry["lastVerified"] = "2026-12-08"
            entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, PLATFORM_CONTRACT,
        lambda name: name in {
            "WaitOptions", "std.platform.system.process.collected_output",
            "std.platform.system.process.spawn_piped", "std.platform.system.process.wait_with_options",
        },
        "platform", "libraries/std/platform/api/values.rs",
        PROCESS_OUTPUT_FIXTURE, "runtime/src/platform_process_abi/output.rs",
    ):
        if entry["canonicalName"] == "WaitOptions":
            entry["owners"]["contract"] = "libraries/std/platform/api/declarations.rs"
            entry["availability"]["mir"] = "not-audited"
        entry["availability"].update(macos="supported", linux="supported", windows="not-audited")
        entry["lastVerified"] = "2026-12-09"
        entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, PLATFORM_CONTRACT,
        lambda name: name.startswith("std.platform.system.memory.") or name in PLATFORM_MEMORY_TYPES,
        "platform", "libraries/std/platform/api/values.rs",
        PLATFORM_MEMORY_FIXTURE, "runtime/src/platform_memory_abi.rs",
    ):
        if entry["kind"] == "type":
            entry["owners"]["contract"] = "libraries/std/platform/api/declarations.rs"
        mir = "unsupported" if entry["canonicalName"] == "std.platform.system.memory.read" else "not-audited"
        entry["availability"].update(mir=mir, macos="supported", linux="supported", windows="not-audited")
        entry["lastVerified"] = "2026-12-09"
        entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, ERRORS_CONTRACT,
        lambda name: name in {"MemoryError", "MemoryErrorKind", "MemoryReleaseStage"},
        "errors", "libraries/std/errors/api/declarations.rs",
        PLATFORM_MEMORY_FIXTURE, "runtime/src/platform_memory_abi.rs",
    ):
        entry["availability"].update(mir="not-audited", macos="supported", linux="supported", windows="not-audited")
        entry["lastVerified"] = "2026-12-09"
        entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, NET_CONTRACT,
        lambda name: name == "std.net.http.try_client",
        "network", "libraries/std/net/api/values.rs",
        HTTP_REUSE_FIXTURE, "runtime/src/net_http_abi.rs",
    ):
        entry["availability"].update(macos="supported", linux="not-audited", windows="not-audited")
        entry["lastVerified"] = "2026-12-08"
        entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, NET_CONTRACT,
        lambda name: name == "HttpRequestProgress" or name.startswith("HttpRequestProgress::"),
        "network", "libraries/std/net/api/declarations.rs",
        HTTP_PROGRESS_FIXTURE, "runtime/src/net_error_abi.rs",
    ):
        entry["canonicalName"] = f"std.net.{entry['canonicalName']}"
        entry["availability"].update(mir="not-audited", macos="supported", linux="not-audited", windows="not-audited")
        entry["lastVerified"] = "2026-12-09"
        entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, NET_CONTRACT,
        lambda name: name in {"std.net.naming.resolve_async", "std.net.naming.error_kind"},
        "network", "libraries/std/net/api/values.rs",
        NAMING_RESOLVER_FIXTURE, "runtime/src/net_address_abi.rs",
    ):
        entry["availability"].update(macos="supported", linux="not-audited", windows="not-audited")
        entry["lastVerified"] = "2026-12-09"
        entries.append(entry)
    entries.extend(current_contract_entries(
        public_entries, baseline_names, COLLECTIONS_CONTRACT,
        lambda name: name in ITER_GENERATION_APIS, "collections",
        "libraries/std/collections/api/iter.rs",
        "tests/examples/runtime_smoke/std-canonical-collections-try-unfold-smoke.reml",
    ))
    for entry in current_contract_entries(
        public_entries, baseline_names, COLLECTIONS_CONTRACT,
        lambda name: name == "std.collections.iter.enumerate", "collections",
        "libraries/std/collections/api/iter.rs",
        BIT_QUERIES_AND_ENUMERATE_FIXTURE,
    ):
        entry["lastVerified"] = "2026-12-13"
        entries.append(entry)
    entries.extend(current_contract_entries(
        public_entries, baseline_names, COLLECTIONS_CONTRACT,
        lambda name: name == "CollectFailure", "collections",
        "libraries/std/collections/api/iter.rs", TRY_COLLECT_FIXTURE,
    ))
    for entry in current_contract_entries(
        public_entries, baseline_names, COLLECTIONS_CONTRACT,
        lambda name: name in {"Slot", "Buffer", "ReadView"}
        or name.startswith(("std.collections.slot.", "std.collections.buffer.", "std.collections.read_view.")),
        "collections", "libraries/std/collections/api/storage.rs",
        read(DATA / "maintenance.json")["storageTestOwner"],
        "runtime/src/buffer_abi.rs",
    ):
        entry["lastVerified"] = "2026-12-10"
        entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, COLLECTIONS_CONTRACT,
        lambda name: name == "std.collections.iter.collect_buffer", "collections",
        "libraries/std/collections/api/iter.rs",
        "tests/examples/runtime_smoke/std-canonical-collections-collect-buffer-smoke.reml",
    ):
        entry["lastVerified"] = "2026-12-10"
        entries.append(entry)
    entries.extend(current_contract_entries(
        public_entries, baseline_names, COLLECTIONS_CONTRACT,
        lambda name: name.startswith("std.collections.table."), "collections",
        "libraries/std/collections/api/vec_table.rs",
        "tools/reml/tests/fixtures/reliability/collections/table_storage.reml",
        "runtime/src/collections_table_abi.rs",
    ))
    entries.extend(current_contract_entries(
        public_entries, baseline_names, COLLECTIONS_CONTRACT,
        lambda name: name in {"std.collections.map.len", "std.collections.map.update"}, "collections",
        "libraries/std/collections/api/map_set.rs", COLLECTION_ACCESS_FIXTURE,
        "runtime/src/collections_map_abi.rs",
    ))
    collection_signatures = {
        row["surfaceKey"]: row["signature"]
        for row in read(COLLECTIONS_CONTRACT)["contract"]["frontend"]
    }
    for entry in entries:
        name = entry["canonicalName"]
        table_operation = name.startswith("std.collections.table.") and entry["kind"] == "function"
        signature = collection_signatures.get(f"value:{name}")
        if signature and (
            name in {"std.collections.buffer.new", "std.collections.list.is_empty", "std.collections.list.len", "std.collections.list.length"}
            or any(
                {"CollectionKey", "Shareable"}.intersection(parameter["constraints"])
                for parameter in signature["typeParameters"]
            )
        ):
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(signature, sort_keys=True).encode()
            ).hexdigest()
        if name in {"std.collections.list.to_iter", "std.math.sin", "std.math.cos"}:
            entry["availability"]["mir"] = "supported"
            entry["owners"]["test"] += f";{COMPLEX_NUMBERS_FIXTURE}"
            entry["lastVerified"] = "2026-12-13"
        if name in MAP_OPERATIONS_ON_MIR:
            entry["availability"]["mir"] = "supported"
            entry["owners"]["test"] = COLLECTION_ACCESS_FIXTURE
            entry["lastVerified"] = "2026-12-26"
        if name == "std.math.sqrt":
            entry["availability"]["mir"] = "supported"
            entry["owners"]["test"] += f";{TEXT_GENERATION_FIXTURE}"
            entry["lastVerified"] = "2026-12-13"
        if name not in {TRY_COLLECT, "std.collections.list.from_iter", "std.collections.iter.collect_table"} and not table_operation:
            continue
        signature = collection_signatures[f"value:{name}"]
        entry["semanticFingerprint"] = hashlib.sha256(
            json.dumps(signature, sort_keys=True).encode()
        ).hexdigest()
        entry["owners"]["test"] = (
            "tools/reml/tests/fixtures/reliability/collections/table_storage.reml"
            if table_operation or name == "std.collections.iter.collect_table" else TRY_COLLECT_FIXTURE
        )
        entry["availability"].update(mir="supported", jit="supported")
        if table_operation or name == "std.collections.iter.collect_table":
            entry["availability"].update(
                macos="supported", linux="unsupported", windows="unsupported", wasm_wasi="unsupported"
            )
            if name.startswith("std.collections.table.load_csv"):
                entry["owners"]["test"] = "tests/examples/runtime_smoke/std-canonical-collections-table-load-csv-smoke.reml"
            entry["lastVerified"] = "2026-12-10"
        else:
            entry["lastVerified"] = "2026-12-07"
    entries.extend(current_contract_entries(
        public_entries, baseline_names, MATH_CONTRACT,
        lambda name: name in {"std.math.checked.clamp", "ClampError"} or name.startswith("ClampError::"),
        "math", "libraries/std/math/api/values.rs", CHECKED_MATH_FIXTURE,
    ))
    for entry in current_contract_entries(
        public_entries, baseline_names, MATH_CONTRACT,
        lambda name: name in {
            "std.math.bits.count_ones", "std.math.bits.is_set", "std.math.bits.lowest_one_mask",
        },
        "math", "libraries/std/math/api/values.rs",
        BIT_QUERIES_AND_ENUMERATE_FIXTURE, "compiler/interpreter/src/eval/named_operations/math.rs",
    ):
        entry["lastVerified"] = "2026-12-13"
        entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, MATH_CONTRACT,
        lambda name: name.startswith("std.math.complex."),
        "math", "libraries/std/math/api/complex.rs",
        COMPLEX_NUMBERS_FIXTURE,
        "runtime/src/stdlib/math/complex.rs",
    ):
        entry["lastVerified"] = "2026-12-13"
        entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, MATH_CONTRACT,
        lambda name: name in {
            "std.math.floor", "std.math.ceil", "std.math.round", "std.math.fract",
            "std.math.asin", "std.math.acos", "std.math.atan", "std.math.atan2",
            "std.math.sin_cos", "std.math.radians", "std.math.degrees", "std.math.lerp",
        },
        "math", "libraries/std/math/api/scalar.rs",
        FLOAT_FUNCTIONS_FIXTURE,
        "runtime/src/stdlib/math/scalar.rs",
    ):
        entry["lastVerified"] = "2026-12-26"
        entries.append(entry)
    entries.extend(current_contract_entries(
        public_entries, baseline_names, TEXT_CONTRACT,
        lambda name: name == "std.text.convert.parse_finite_float", "text",
        "libraries/std/text/api/values.rs", FLOAT_TEXT_FIXTURE,
    ))
    for entry in current_contract_entries(
        public_entries, baseline_names, TEXT_CONTRACT,
        lambda name: name == "std.text.generate", "text",
        "libraries/std/text/api/values.rs", TEXT_GENERATION_FIXTURE,
        "runtime/src/text_iteration_abi.rs",
    ):
        entry["lastVerified"] = "2026-12-13"
        entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, COLLECTIONS_CONTRACT,
        lambda name: name == "std.collections.array.map", "collections",
        "libraries/std/collections/api/array.rs",
        "tools/reml/tests/fixtures/reliability/modules/fixed_array_map.reml",
        "runtime/src/array_abi.rs",
    ):
        entry["lastVerified"] = "2026-12-13"
        entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, IO_CONTRACT,
        lambda name: name == "std.io.with_stdin_lines", "io",
        "libraries/std/io/api/values.rs",
        "tools/reml/tests/fixtures/reliability/io/io_stdin_lines.reml",
    ):
        entry["lastVerified"] = "2026-12-13"
        entries.append(entry)
    entries.extend(current_contract_entries(
        public_entries, baseline_names, PARSE_CONTRACT,
        lambda name: name in STREAM_STATE_VALUES | STREAM_TAKE_VALUES or name.split("::", 1)[0] in {
            "StreamState", "StreamAccessError",
        },
        "parse", "libraries/std/parse/api/declarations.rs",
        STREAM_STATE_FIXTURE, STREAM_STATE_OWNER,
    ))
    entries.extend(current_contract_entries(
        public_entries, baseline_names, CONCURRENCY_CONTRACT,
        lambda name: name == TASK_RACE_INDEX,
        "concurrency", "libraries/std/concurrency/api/channel_atomic.rs",
        TASK_RACE_INDEX_FIXTURE,
    ))
    for entry in current_contract_entries(
        public_entries, baseline_names, CONCURRENCY_CONTRACT,
        STRUCTURED_TASK_VALUES.__contains__,
        "concurrency", "libraries/std/concurrency/api/values.rs",
        STRUCTURED_TASK_FIXTURE,
    ):
        if entry["canonicalName"] == "std.concurrency.task.first_ok":
            entry["owners"]["contract"] = "libraries/std/concurrency/api/channel_atomic.rs"
        entry["availability"].update(mir="supported", macos="supported", linux="not-audited", windows="not-audited")
        entry["lastVerified"] = "2026-12-30"
        entries.append(entry)
    entries.extend(current_contract_entries(
        public_entries, baseline_names, MATH_CONTRACT,
        lambda name: name in {
            "StatisticsErrorKind::NonFiniteInput", "StatisticsErrorKind::LengthMismatch",
            "StatisticsErrorKind::ZeroVariance",
        },
        "math", "libraries/std/math/api/declarations.rs", STATISTICS_FIXTURE,
    ))
    for entry in current_contract_entries(
        public_entries, baseline_names, ENCODE_CONTRACT,
        lambda name: name == "SchemaVersionError",
        "encode", "libraries/std/encode/api/values.rs",
        "runtime/src/schema_composition_abi.rs",
        "runtime/core/src/data/schema.rs",
    ):
        entry["availability"] = {"frontend": "supported", "llvm_aot": "supported"}
        entry["lastVerified"] = "2026-12-09"
        entries.append(entry)
    for entry in current_contract_entries(
        public_entries, baseline_names, ENCODE_CONTRACT,
        lambda name: name == "std.encode.schema.merge_patches" or name.split("::", 1)[0] == "PatchConflict",
        "encode", "libraries/std/encode/api/values.rs", SCHEMA_PATCH_FIXTURE,
        "runtime/src/schema_patch_abi.rs",
    ):
        if entry["kind"] != "function":
            entry["availability"] = {"frontend": "supported", "llvm_aot": "supported"}
        else:
            entry["availability"]["mir"] = "unsupported"
        entry["lastVerified"] = "2026-12-09"
        entries.append(entry)
    schema_mapping_paths = {"std.encode.schema.prepare_mapping", "std.encode.schema.apply_mapping"}
    for entry in current_contract_entries(
        public_entries, baseline_names, ENCODE_CONTRACT,
        lambda name: name in schema_mapping_paths | {"FieldConversion", "ValidatedMapping"},
        "encode", "libraries/std/encode/api/values.rs", SCHEMA_MAPPING_FIXTURE,
        "runtime/src/schema_mapping_abi.rs",
    ):
        if entry["kind"] == "function":
            entry["availability"]["mir"] = "unsupported"
        else:
            entry["availability"] = {"frontend": "supported", "llvm_aot": "supported"}
        entry["lastVerified"] = "2026-12-09"
        entries.append(entry)
    schema_version_paths = {
        "std.encode.schema.auto_version_schema",
        "std.encode.schema.check_compatibility",
    }
    schema_signatures = {
        row["surfaceKey"]: row["signature"]
        for row in read(ENCODE_CONTRACT)["contract"]["frontend"]
        if row["surfaceKey"].removeprefix("value:") in schema_version_paths
    }
    transform_error_declaration = next(
        row["declaration"] for row in read(ENCODE_CONTRACT)["contract"]["surfaces"]
        if row["canonicalPath"] == "TransformError"
    )
    float_text_paths = {
        "std.text.convert.format_float", "std.text.convert.parse_float",
        "std.text.convert.parse_finite_float",
    }
    text_signatures = {
        row["surfaceKey"]: row["signature"]
        for row in read(TEXT_CONTRACT)["contract"]["frontend"]
    }
    utf8_conversion_owners = {
        "std.text.utf8.encode": "runtime/src/text_utf8_decoder_abi.rs",
        "std.text.utf8.decode": "runtime/src/text_bytes_abi.rs",
        "std.text.utf8.decode_lossy": "runtime/src/text_utf8_decoder_abi.rs",
    }
    checked_math_paths = {
        "std.math.checked.add", "std.math.checked.sub", "std.math.checked.mul",
        "std.math.checked.div", "std.math.checked.clamp", "std.math.clamp",
    }
    checked_math_signatures = {
        row["surfaceKey"]: row["signature"]
        for row in read(MATH_CONTRACT)["contract"]["frontend"]
    }
    clock_signatures = {
        row["surfaceKey"]: row["signature"]
        for row in read(TIME_CONTRACT)["contract"]["frontend"]
    }
    parse_signatures = {
        row["surfaceKey"]: row["signature"]
        for row in read(PARSE_CONTRACT)["contract"]["frontend"]
    }
    concurrency_signatures = {
        row["surfaceKey"]: row["signature"]
        for row in read(CONCURRENCY_CONTRACT)["contract"]["frontend"]
    }
    sequence_argument_signatures = {
        row["surfaceKey"]: row["signature"]
        for contract in [PATH_CONTRACT, INTEROP_CONTRACT, PARSE_CONTRACT]
        for row in read(contract)["contract"]["frontend"]
    }
    for entry in entries:
        name = entry["canonicalName"]
        if name in {"std.path.join_paths_str", "std.interop.c.dsl.fn_sig", "std.parse.choice"}:
            signature = sequence_argument_signatures[f"value:{name}"]
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(signature, sort_keys=True).encode()
            ).hexdigest()
        if name in TASK_RACE_VALUES:
            signature = concurrency_signatures[f"value:{name}"]
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(signature, sort_keys=True).encode()
            ).hexdigest()
            if name == TASK_RACE_INDEX:
                entry["availability"].update(mir="supported", jit="supported", wasm_core="unsupported", wasm_wasi="unsupported")
                entry["lastVerified"] = "2026-12-11"
        if name in STREAM_TERMINALS:
            signature = parse_signatures[f"value:{name}"]
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(signature, sort_keys=True).encode()
            ).hexdigest()
            entry["owners"]["runtime"] = STREAM_STATE_OWNER
            entry["availability"].update(wasm_core="unsupported", wasm_wasi="unsupported")
        if name == PARSE_U64:
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(parse_signatures[f"value:{name}"], sort_keys=True).encode()
            ).hexdigest()
            entry["sourcePath"] = name
            entry["owners"]["test"] = PARSE_U64_FIXTURE
            entry["availability"].update(mir="supported", llvm_aot="supported", jit="supported")
            entry["lastVerified"] = "2026-12-07"
        if name in STREAM_STATE_VALUES | STREAM_COUNT_VALUES | STREAM_TAKE_VALUES:
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(parse_signatures[f"value:{name}"], sort_keys=True).encode()
            ).hexdigest()
            entry["sourcePath"] = name
            entry["owners"]["runtime"] = STREAM_STATE_OWNER
            entry["owners"]["test"] = STREAM_TAKE_FIXTURE if name in STREAM_TAKE_VALUES else STREAM_STATE_FIXTURE
            entry["availability"].update(mir="supported", llvm_aot="supported", jit="supported")
            entry["lastVerified"] = "2026-12-07"
        if name in STREAM_LEGACY_VALUES:
            entry["owners"]["test"] = STREAM_LEGACY_FIXTURE
        if name in {"std.time.now", "std.time.instant_now", "std.time.elapsed"}:
            signature = clock_signatures[f"value:{name}"]
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(signature, sort_keys=True).encode()
            ).hexdigest()
            entry["sourcePath"] = name
            entry["owners"]["test"] = CLOCK_FIXTURE
            entry["availability"].update(mir="supported", wasm_core="unsupported", wasm_wasi="unsupported")
            entry["lastVerified"] = "2026-12-07"
        if name == "std.time.Timestamp":
            entry["availability"]["llvm_aot"] = "supported"
        if name in {"std.time.sleep", "std.time.sleep_until"}:
            entry["owners"]["test"] = WAIT_FIXTURE
            entry["availability"]["mir"] = "supported"
            entry["lastVerified"] = "2026-12-07"
        if name in float_text_paths:
            signature = text_signatures[f"value:{name}"]
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(signature, sort_keys=True).encode()
            ).hexdigest()
            entry["owners"]["test"] = FLOAT_TEXT_FIXTURE
            entry["availability"].update(mir="supported", jit="supported", wasm_core="unsupported")
            entry["lastVerified"] = "2026-12-07"
        if name in {"std.text.slice_by_byte", "std.text.slice_from_byte"}:
            key = f"value:{name}"
            entry["sourcePath"] = name
            entry["physicalSurfaces"] = [{
                "key": key,
                "path": name,
                "relation": "canonical",
                "contractOwner": f"{TEXT_CONTRACT.relative_to(ROOT)}#{key}",
            }]
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(text_signatures[key], sort_keys=True).encode()
            ).hexdigest()
            entry["owners"]["runtime"] = "runtime/src/text_position_abi.rs"
            entry["owners"]["test"] = "tests/examples/runtime_smoke/std-text-checked-byte-slices.reml"
            entry["availability"].update(mir="supported", jit="supported", wasm_core="unsupported", wasm_wasi="unsupported")
            entry["lastVerified"] = "2026-12-10"
        if name in utf8_conversion_owners:
            entry["owners"]["runtime"] = utf8_conversion_owners[name]
            entry["owners"]["test"] = "tests/examples/runtime_smoke/std-text-utf8-canonical-smoke.reml"
            entry["availability"].update(mir="supported", jit="supported", wasm_core="unsupported", wasm_wasi="unsupported")
            entry["lastVerified"] = "2026-12-10"
        if name in {"std.math.correlation", "std.math.quantiles"}:
            entry["owners"]["test"] = STATISTICS_FIXTURE
            entry["availability"].update(mir="supported", jit="supported", wasm_core="unsupported")
            entry["lastVerified"] = "2026-12-07"
        if name in checked_math_paths:
            signature = checked_math_signatures[f"value:{name}"]
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(signature, sort_keys=True).encode()
            ).hexdigest()
            entry["owners"]["test"] = CHECKED_MATH_FIXTURE
            entry["availability"].update(mir="supported", jit="supported", wasm_core="supported")
            entry["lastVerified"] = "2026-12-07"
        if name in schema_version_paths:
            signature = schema_signatures[f"value:{name}"]
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(signature, sort_keys=True).encode()
            ).hexdigest()
            entry["owners"]["runtime"] = "runtime/src/schema_composition_abi.rs"
            entry["owners"]["test"] = SCHEMA_VERSIONING_FIXTURE
            if name == "std.encode.schema.auto_version_schema":
                entry["availability"]["mir"] = "unsupported"
            entry["lastVerified"] = "2026-12-09"
        if name == "std.encode.TransformError":
            entry["semanticFingerprint"] = hashlib.sha256(
                json.dumps(transform_error_declaration, sort_keys=True).encode()
            ).hexdigest()
            entry["owners"]["runtime"] = "runtime/src/schema_mapping_abi.rs"
            entry["availability"].update(frontend="supported", llvm_aot="supported")
        if name in {"std.encode.TransformError", "std.encode.schema.transform_data"}:
            entry["owners"]["test"] = SCHEMA_MAPPING_FIXTURE
            entry["lastVerified"] = "2026-12-09"
    entries.sort(key=lambda row: (row["canonicalName"], row["apiId"]))
    supplemental = [
        {
            "apiId": row["api_id"],
            "canonicalName": row["canonical_name"],
            "kind": row["api_kind"],
            "family": row["family"],
            "product": row["product"],
            "surfaceStatus": row["surface_status"],
            "referenceStatus": row["reference_status"],
            "physicalSurfaces": [
                {"key": edge["physical_key"], "path": edge["physical_path"], "relation": edge["relation"], "contractOwner": edge["contract_owner"]}
                for edge in sorted(edges_by_id.get(row["api_id"], []), key=lambda edge: edge["physical_key"])
            ],
            "disposition": "candidate-ledger-only; excluded from frozen resolved logical count",
        }
        for row in sorted(ledger, key=lambda row: (row["canonical_name"], row["api_id"]))
        if row["api_id"] not in logical_ids
        and row["api_id"] != LSP_DIAGNOSTIC_ID
        and row["api_id"] not in SEQUENTIAL_STATISTICS_IDS.values()
        and current_reference_name(row["canonical_name"]) is not None
    ]
    require(len(ledger) == baseline["counts"]["candidateDecisionCount"], "candidate count differs from baseline")
    require(len(logical) == baseline["counts"]["resolvedCanonicalLogicalCount"], "logical count differs from baseline")
    require(len(edges) == baseline["counts"]["physicalSurfaceCount"], "physical count differs from baseline")
    require(len(migration_rows) == baseline["counts"]["spellingMigrations"], "migration count differs from baseline")
    visible_edges = [
        edge for entry in entries + supplemental for edge in entry["physicalSurfaces"]
    ]
    counts = {
        "candidateDecisions": len(entries) + len(supplemental),
        "resolvedLogicalApis": len(entries),
        "supplementalCandidateDecisions": len(supplemental),
        "physicalSurfaces": len(visible_edges),
        "canonicalPhysicalRelations": sum(edge["relation"] == "canonical" for edge in visible_edges),
        "compatibilityPhysicalRelations": sum(edge["relation"] == "compatibility" for edge in visible_edges),
        "migrations": len(migration_rows),
        "resolvedMigrationTargets": sum(row["targetApiId"] is not None for row in migration_rows),
        "compatibilityOnlyMigrationTargets": sum(row["targetApiId"] is None for row in migration_rows),
    }
    require(len({row["apiId"] for row in entries}) == len(entries), "duplicate API ID")
    require(len({row["canonicalName"] for row in entries}) == len(entries), "duplicate canonical name")
    require(len({row["displayName"] for row in entries}) == len(entries), "duplicate display name")
    update_owner_paths(entries)
    published_calls = add_discovery(entries, migration_rows, public_entries)
    return {
        "schemaVersion": "reml.stdlib-api-reference/1",
        "generatedAt": generated_at(),
        "baselineStatus": baseline["status"],
        "counts": counts,
        "entries": entries,
        "publishedCalls": published_calls,
        "supplementalCandidateDecisions": supplemental,
        "migrations": sorted(migration_rows, key=lambda row: row["migrationId"]),
        "browserAudit": "not-run",
    }


def write_outputs(directory: Path) -> None:
    directory.mkdir(parents=True, exist_ok=True)
    reference = build_reference()
    (directory / "api-reference.json").write_text(json.dumps(reference, ensure_ascii=False, indent=2) + "\n")
    fields = ["api_id", "canonical_name", "kind", "family", "product", "public", "surface_status", "implementation_status", "test_status", "reference_status", "spec_owner", "physical_surface_count", "migration_count", "display_name", "source_path"]
    with (directory / "api-reference.csv").open("w", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fields, lineterminator="\n")
        writer.writeheader()
        for row in reference["entries"]:
            writer.writerow({
                "api_id": row["apiId"], "canonical_name": row["canonicalName"], "kind": row["kind"], "family": row["family"], "product": row["product"], "public": str(row["public"]).lower(),
                "surface_status": row["surfaceStatus"], "implementation_status": row["implementationStatus"], "test_status": row["testStatus"], "reference_status": row["referenceStatus"],
                "spec_owner": row["specOwner"], "physical_surface_count": len(row["physicalSurfaces"]), "migration_count": len(row["migrations"]),
                "display_name": row["displayName"], "source_path": row.get("sourcePath", ""),
            })
    counts = reference["counts"]
    rows = [f"| `{row['displayName']}` | {row['kind']} | {row['family']} | {row['product']} | {row['referenceStatus']} |" for row in reference["entries"]]
    (directory / "README.md").write_text("\n".join([
        "# Reml standard library API reference", "",
        "型名・関数名・互換名から定義元を探すための生成済み索引です。使用条件と実行環境ごとの対応範囲は、検索結果の定義元を参照してください。 [参照資料の目次](../README.md)", "",
        f"正準論理API {counts['resolvedLogicalApis']:,}件。物理surface {counts['physicalSurfaces']:,}件。移行関係 {counts['migrations']:,}件。", "",
        "機械可読版は [JSON](api-reference.json) と [CSV](api-reference.csv)、検索UIは [HTML](index.html) を参照する。", "",
        "一覧はドット表記の表示名を使います。ソースで使う名前が分かる項目には `sourcePath`（CSV では `source_path`）を掲載します。たとえば `std.text.TextPattern.Literal` は、ソース上では `TextPattern.Literal` と書きます。内部項目も収録し、JSON と CSV の `public` で公開範囲を示します。  [標準ライブラリの概要](../../../libraries/std/stdlib-overview.md)", "",
        "検索UIは表示用JSONをHTMLに埋め込んでおり、file://直接表示で外部fetchを必要としない。", "",
        "検索欄ではAPI名、用途、互換名から検索できる。検索索引には正準論理APIに加え、現在の公開マニフェストから導入できる呼び出し面を掲載する。結果の推奨パス、定義元、use文、依存パッケージ、選択した環境の対応を確認できる。", "",
        "| API | kind | family | product | reference |", "| --- | --- | --- | --- | --- |", *rows, "",
    ]))
    browser_data = {
        "counts": {"searchableApis": counts["resolvedLogicalApis"] + len(reference["publishedCalls"])},
        "entries": [
            {key: row[key] for key in ("displayName", "canonicalName", "sourcePath", "kind", "availability", "discovery") if key in row}
            for row in reference["entries"] + reference["publishedCalls"]
        ],
    }
    # script elementを閉じる文字列とHTML parser依存の解釈を生成データ側で排除する。
    embedded_json = json.dumps(browser_data, ensure_ascii=False, separators=(",", ":"))
    embedded_json = embedded_json.replace("&", "\\u0026").replace("<", "\\u003c").replace(">", "\\u003e")
    shutil.copyfile(Path(__file__).with_name("stdlib_reference_ui.js"), directory / "app.js")
    title = html.escape("Reml standard library API reference")
    (directory / "index.html").write_text(f"""<!doctype html>
<html lang="ja"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title>
<style>
body{{font:15px system-ui;margin:2rem;max-width:1180px;color:#18283a}}label{{display:block;margin:0 0 .55rem}}
input{{box-sizing:border-box;width:100%;padding:.65rem}}select{{margin-left:.4rem}}
table{{border-collapse:collapse;width:100%;margin-top:1rem}}th,td{{text-align:left;vertical-align:top;border-bottom:1px solid #ddd;padding:.55rem}}
td>*{{display:block;margin:0 0 .35rem}}code{{overflow-wrap:anywhere}}a{{color:#185396}}
</style></head>
<body><h1>{title}</h1>
<label>検索 <input id="query" type="search" autocomplete="off"></label>
<label>対象環境 <select id="target">
<option value="llvm_aot">LLVM AOT</option><option value="wasm_wasi">WASI</option>
<option value="macos">macOS</option><option value="linux">Linux</option><option value="windows">Windows</option>
<option value="mir">MIR</option><option value="jit">JIT</option>
</select></label><p id="count" aria-live="polite"></p>
<table><thead><tr><th>推奨API</th><th>導入と依存</th><th>対応状況</th></tr></thead><tbody id="apis"></tbody></table>
<script id="api-reference-data" type="application/json">{embedded_json}</script><script src="app.js"></script>
<noscript>検索UIを使うにはJavaScriptを有効にしてください。</noscript></body></html>\n""")
    subprocess.run(["node", "--check", str(directory / "app.js")], cwd=ROOT, check=True, capture_output=True, text=True)
    subprocess.run([
        "node", "dev/scripts/spec_audit/validate-schemas.mjs",
        "libraries/std/api/schemas/stdlib-api-reference.schema.json", str(directory / "api-reference.json"),
    ], cwd=ROOT, check=True, capture_output=True, text=True)
    with (directory / "api-reference.csv").open(newline="") as handle:
        csv_count = sum(1 for _ in csv.DictReader(handle))
    require(csv_count == counts["resolvedLogicalApis"], "CSV count mismatch")
    for target in ("api-reference.json", "api-reference.csv", "index.html", "app.js"):
        require((directory / target).is_file(), f"missing output: {target}")
    index_text = (directory / "index.html").read_text()
    linked = re.findall(r'(?:href|src)="([^"#]+)"', index_text)
    linked += re.findall(r'\[[^]]+\]\(([^)#]+)', (directory / "README.md").read_text())
    # 公開時の相対参照は、外部ディスクの生成用ディレクトリからでも公開原稿と同じ場所を指す。
    linked += sorted({
        entry["discovery"]["definition"].split("#", 1)[0]
        for entry in reference["entries"] + reference["publishedCalls"]
        if "definition" in entry.get("discovery", {})
    })
    for target in linked:
        base = OUTPUT if target.startswith("../") else directory
        require(not target.startswith(("http:", "https:")) and (base / target).is_file(),
                f"relative output link is broken: {target}")
    embedded_match = re.search(r'<script id="api-reference-data" type="application/json">(.*?)</script>', index_text, re.DOTALL)
    require(embedded_match is not None, "embedded browser data is missing")
    embedded_data = json.loads(embedded_match.group(1))
    require(embedded_data == browser_data, "embedded browser data differs from reference projection")
    require("fetch(" not in (directory / "app.js").read_text(), "browser UI must not fetch local files")
    validation = {
        "schemaVersion": "reml.stdlib-api-reference-validation/1", "generatedAt": generated_at(), "status": "PASS", "counts": counts,
        "checks": {"json-schema-and-counts": "passed", "unique-api-id-and-name": "passed", "candidate-ledger-edge-closure": "passed", "migration-representation": "passed", "csv-json-count-parity": "passed", "javascript-syntax": "passed", "relative-output-links": "passed", "embedded-browser-data": "passed", "browser-audit": "not-run"},
        "artifactHashes": {name: digest(directory / name) for name in FILES if name != "validation-report.json"},
    }
    (directory / "validation-report.json").write_text(json.dumps(validation, ensure_ascii=False, indent=2) + "\n")


def hashes(directory: Path) -> dict[str, str]:
    return {name: digest(directory / name) for name in FILES}


def two_runs() -> tuple[Path, Path]:
    first = Path(tempfile.mkdtemp(prefix=".stdlib-api-reference-a-", dir=OUTPUT.parent))
    second = Path(tempfile.mkdtemp(prefix=".stdlib-api-reference-b-", dir=OUTPUT.parent))
    try:
        write_outputs(first); write_outputs(second)
        require(hashes(first) == hashes(second), "two-run generation is not deterministic")
        return first, second
    except Exception:
        shutil.rmtree(first, ignore_errors=True); shutil.rmtree(second, ignore_errors=True)
        raise


def publish(stage: Path) -> None:
    backup = OUTPUT.with_name(f".{OUTPUT.name}.backup")
    if backup.exists(): shutil.rmtree(backup)
    try:
        if OUTPUT.exists(): os.replace(OUTPUT, backup)
        os.replace(stage, OUTPUT)
        if backup.exists(): shutil.rmtree(backup)
    except Exception:
        if not OUTPUT.exists() and backup.exists(): os.replace(backup, OUTPUT)
        raise


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    first, second = two_runs()
    try:
        if args.check:
            require(OUTPUT.is_dir(), "published reference missing")
            require(hashes(OUTPUT) == hashes(first), "published reference drift")
            print(f"P70 reference: PASS ({len(read(OUTPUT / 'api-reference.json')['entries'])} APIs)")
        else:
            publish(first); first = None
            print(OUTPUT)
    finally:
        if first is not None: shutil.rmtree(first, ignore_errors=True)
        shutil.rmtree(second, ignore_errors=True)


if __name__ == "__main__":
    main()
