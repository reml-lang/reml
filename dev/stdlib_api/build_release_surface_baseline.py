#!/usr/bin/env python3
"""P03/P06で凍結する標準ライブラリrelease母数を生成・検査する。"""
from __future__ import annotations

import argparse
import csv
import json
from pathlib import Path


REPO = Path(__file__).resolve().parents[2]
DATA = REPO / "libraries/std/api"
LOGICAL = REPO / "compiler/contracts/data/stdlib/logical"
OUTPUT = DATA / "release-surface-baseline.json"


def load_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def build() -> dict:
    state = load_json(DATA / "maintenance.json")
    # 凍結時点の出典。検査では参照先のファイルを開かない。
    history = state["historyRoot"]
    summary = load_json(LOGICAL / "projection-summary.json")
    canonical = load_json(LOGICAL / "canonical-logical-index.json")
    resolved_slices = load_json(LOGICAL / "resolved-function-slices.json")
    ledger = load_json(DATA / "implementation-ledger.json")
    post_freeze_amendments = load_json(
        DATA / "post-freeze-api-amendments.json"
    )["entries"]
    post_freeze_decisions = load_json(
        DATA / "post-freeze-api-decisions.json"
    )["entries"]
    edges = load_json(DATA / "logical-physical-edges.json")
    retirements = load_json(DATA / "post-freeze-api-retirements.json")
    retired_counts = retirements["counts"]
    runtime_profile = load_json(LOGICAL / "products/runtime-profile.json")
    official_package = load_json(LOGICAL / "products/official-package.json")
    with (DATA / "p50-function-slices.csv").open(encoding="utf-8", newline="") as stream:
        candidate_slices = list(csv.DictReader(stream))
    candidate_function_count = sum(len(row["api_ids"].split(";")) for row in candidate_slices)
    candidate_type_count = sum(row["api_kind"] == "type" for row in ledger)
    candidate_constructor_count = sum(row["api_kind"] == "constructor" for row in ledger)
    p06_complete = "P06-signature-type-closure" in state.get("completed_work_packages", [])
    p13_collections_amended = canonical["counts"]["types"] >= 295 and canonical["counts"]["constructors"] >= 176
    p13_io_amended = any(row["api_id"] == "P13-io-type:BomHandling" for row in ledger)
    p13_time_amended = any(row["api_id"] == "P13-time-type:TimeErrorKind" for row in ledger)
    p13_path_amended = any(row["api_id"] == "P13-path-type:PathErrorKind" for row in ledger)
    p13_net_amended = any(row["api_id"] == "P13-net-ctor:NetErrorKind:DnsFailure" for row in ledger)
    p13_concurrency_amended = any(
        row["api_id"] == "P13-concurrency-type:AsyncErrorLink" for row in ledger
    )
    p13_concurrency_plan_resource_amended = any(
        row["api_id"] == "P13-concurrency-ctor:ExecutionStrategy:Parallel" for row in ledger
    )
    p13_concurrency_task_scope_amended = any(
        row["apiId"] == "CURRENT-concurrency-type:SchedulerHandle"
        and row.get("owner") == "P13-016-concurrency"
        for row in post_freeze_amendments
    )
    p13_parse_first_amended = any(
        row["apiId"] == "CURRENT-parse-type:BinaryUInt"
        and row.get("owner") == "P13-017-parse"
        for row in post_freeze_amendments
    )
    p13_parse_second_amended = any(
        row["apiId"] == "CURRENT-parse-type:Input"
        and row.get("owner") == "P13-018-parse"
        for row in post_freeze_amendments
    )
    p13_parse_third_amended = any(
        row["apiId"] == "CURRENT-parse-type:Parser"
        and row.get("owner") == "P13-019-parse"
        for row in post_freeze_amendments
    )
    p13_parse_fourth_amended = any(
        row["apiId"] == "CURRENT-parse-type:Reply"
        and row.get("owner") == "P13-020-parse"
        for row in post_freeze_amendments
    )
    p13_encode_first_amended = any(
        row["apiId"] == "CURRENT-encode-type:DslEntry"
        and row.get("owner") == "P13-021-encode"
        for row in post_freeze_amendments
    )
    p13_encode_second_amended = any(
        row["apiId"] == "CURRENT-encode-type:Json"
        and row.get("owner") == "P13-022-encode"
        for row in post_freeze_amendments
    )
    p13_encode_third_amended = any(
        row["apiId"] == "CURRENT-encode-type:SchemaRecord"
        and row.get("owner") == "P13-023-encode"
        for row in post_freeze_amendments
    )
    p13_interop_first_amended = any(
        row["apiId"] == "CURRENT-interop-type:FfiArgs"
        and row.get("owner") == "P13-024-interop"
        for row in post_freeze_amendments
    )
    p13_interop_second_amended = any(
        row["apiId"] == "CURRENT-interop-type:Ownership"
        and row.get("owner") == "P13-025-interop"
        for row in post_freeze_amendments
    )
    p13_platform_signal_amended = any(
        row["apiId"] == "CURRENT-platform-type:Signal"
        and row.get("owner") == "P13-027-platform"
        for row in post_freeze_amendments
    )
    p13_system_first_amended = any(
        row["apiId"] == "CURRENT-system-type:CapabilityRegistry"
        and row.get("owner") == "P13-028-system"
        for row in post_freeze_amendments
    )
    p13_system_second_amended = any(
        row["apiId"] == "CURRENT-system-type:AuditPolicy"
        and row.get("owner") == "P13-029-system"
        for row in post_freeze_amendments
    )
    p13_system_third_amended = any(
        row["apiId"] == "CURRENT-system-type:NumberCompatibility"
        and row.get("owner") == "P13-030-system"
        for row in post_freeze_amendments
    )
    p13_system_fourth_amended = any(
        row["apiId"] == "CURRENT-system-type:CliSpec"
        and row.get("owner") == "P13-031-system"
        for row in post_freeze_amendments
    )
    p13_system_fifth_amended = any(
        row["apiId"] == "CURRENT-system-type:RuntimeBridgeDescriptor"
        and row.get("owner") == "P13-032-system"
        for row in post_freeze_amendments
    )
    p13_system_sixth_amended = any(
        row["apiId"] == "CURRENT-system-type:StageRequirement"
        and row.get("owner") == "P13-033-system"
        for row in post_freeze_amendments
    )
    p13_db_amended = any(
        row["apiId"] == "CURRENT-db-type:MigrationPlan"
        and row.get("owner") == "P13-034-db"
        for row in post_freeze_amendments
    )
    p13_tools_amended = any(
        row["apiId"] == "CURRENT-tools-type:DslExportSignature"
        and row.get("owner") == "P13-035-tools"
        for row in post_freeze_amendments
    )
    p30_system_cli_types_amended = any(
        row["api_id"] == "P30-system-cli-type:ArgDecoder" for row in ledger
    ) and any(row["api_id"] == "P30-system-cli-type:CliCommand" for row in ledger)
    p50_collections_first_amended = all(
        any(row["api_id"] == api_id for row in ledger)
        for api_id in (
            "P50-collections-type:BoundsError",
            "P50-collections-type:BoundsErrorKind",
            "P50-collections-ctor:BoundsErrorKind:NegativeIndex",
            "P50-collections-ctor:BoundsErrorKind:IndexOutOfBounds",
            "P50-collections-ctor:BoundsErrorKind:InvalidRange",
        )
    )
    p50_collections_second_amended = any(
        row.get("owner") == "P50-collections-portable-std-multi-layer-gap-002"
        for row in post_freeze_amendments
    )
    p50_collections_third_amended = any(
        row.get("owner") == "P50-collections-portable-std-multi-layer-gap-003"
        for row in post_freeze_amendments
    )
    p50_concurrency_first_amended = all(
        any(row.get("api_id") == api_id for row in post_freeze_decisions)
        for api_id in (
            "P50-concurrency-type:Atomic",
            "P50-concurrency-type:MemoryOrder",
            "P50-concurrency-type:Sender",
            "P50-concurrency-type:Receiver",
            "P50-concurrency-type:Cancellation",
            "P50-concurrency-type:ReceiveError",
            "P50-concurrency-type:SendError",
            "P50-concurrency-ctor:MemoryOrder:Relaxed",
            "P50-concurrency-ctor:MemoryOrder:Acquire",
            "P50-concurrency-ctor:MemoryOrder:Release",
            "P50-concurrency-ctor:MemoryOrder:AcqRel",
            "P50-concurrency-ctor:MemoryOrder:SeqCst",
        )
    )
    p50_concurrency_second_amended = all(
        any(row.get("api_id") == api_id for row in post_freeze_decisions)
        for api_id in (
            "P50-concurrency-type:TryReceiveError",
            "P50-concurrency-type:TrySendError",
            "P50-concurrency-type:StreamError",
            "P50-concurrency-type:StreamOrdering",
            "P50-concurrency-type:CancelReason",
            "P50-concurrency-ctor:StreamOrdering:Preserve",
            "P50-concurrency-ctor:StreamOrdering:Unordered",
        )
    )
    p50_concurrency_third_amended = all(
        any(row.get("api_id") == api_id for row in post_freeze_decisions)
        for api_id in (
            "P50-concurrency-type:Semaphore",
            "P50-concurrency-type:Deadline",
            "P50-concurrency-type:Permit",
            "P50-concurrency-type:LockError",
            "P50-concurrency-type:Barrier",
            "P50-concurrency-type:Mutex",
            "P50-concurrency-type:MutexGuard",
            "P50-concurrency-type:Once",
            "P50-concurrency-type:RwLock",
            "P50-concurrency-type:ReadGuard",
        )
    )
    p50_concurrency_fourth_amended = any(
        row.get("api_id") == "P50-concurrency-type:WriteGuard"
        for row in post_freeze_decisions
    )
    p50_concurrency_fifth_amended = any(
        row.get("logical_name") == "std.concurrency.task.yield_now"
        and row.get("relation") == "canonical"
        for row in edges
    )
    p50_official_db_first_amended = all(
        any(row.get("api_id") == f"P50-official-db-type:{name}" for row in post_freeze_decisions)
        for name in (
            "Connection", "ConnectOptions", "DbEncode", "DbError", "DbHealth",
            "DbResource", "MigrationError", "MigrationPlan", "MigrationReport",
            "Parameter", "Pool", "PooledConnection", "PoolOptions", "RowStream",
            "SecretText", "Statement",
        )
    )
    p50_official_db_second_amended = all(
        any(row.get("api_id") == f"P50-official-db-type:{name}" for row in post_freeze_decisions)
        for name in ("Column", "DbDecode", "DbSession", "Driver", "ExecuteResult", "QueryOptions", "Row", "RowDecode")
    )
    p50_official_db_third_amended = all(
        any(row.get("api_id") == f"P50-official-db-type:{name}" for row in post_freeze_decisions)
        for name in ("Savepoint", "Transaction", "TransactionOptions")
    )
    p50_profile_host_first_amended = all(
        any(row.get("api_id") == f"P50-profile-host-type:{name}" for row in post_freeze_decisions)
        for name in (
            "CapabilityManifest", "Host", "CapabilityGrant", "EventLoop",
            "CapabilityStatus", "HostErrorKind", "HostError", "EventLoopOptions",
        )
    ) and any(
        row.get("apiId") == "IAPI-BB9F9C2B32CA"
        and row.get("owner") == "P50-embedded-host-runtime-profile-multi-layer-gap-001"
        and row.get("changes", {}).get("canonical_name") == "profile.host.event.create_loop"
        for row in post_freeze_amendments
    )
    p50_encode_second_amended = all(
        any(row.get("api_id") == f"P50-encode-type:{name}" for row in post_freeze_decisions)
        for name in ("SchemaVersion", "CompatibilityResult")
    ) and all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-encode-portable-std-test-only-002"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-6798338A736E", "IAPI-A6E79C105662", "IAPI-5521DFCF1F06",
            "IAPI-98519E84BDF5", "IAPI-59B727720CB5", "IAPI-C1A7B9F5D106",
            "IAPI-A273C503D672", "IAPI-C7FE482B3A10",
        )
    )
    p50_encode_third_amended = all(
        any(row.get("api_id") == f"P50-encode-type:{name}" for row in post_freeze_decisions)
        for name in ("FieldMapping", "MappingError")
    ) and all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-encode-portable-std-test-only-003"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-D8291518FF32", "IAPI-2015B33A2459", "IAPI-41BB05490415",
            "IAPI-8CD035D44139", "IAPI-3643667D4BC1", "IAPI-DBBD2BC03175",
            "IAPI-F58268CE166C", "IAPI-7219C8B9038C",
        )
    )
    p50_encode_fourth_amended = any(
        row.get("api_id") == "P50-encode-type:TransformError"
        for row in post_freeze_decisions
    ) and all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-encode-portable-std-test-only-004"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-8F282DC85EFA", "IAPI-852D859275BB", "IAPI-A50979E441F8",
            "IAPI-0F6CEB5C8011", "IAPI-6A50B0F8F192", "IAPI-AC732870B00B",
            "IAPI-A4698E1F7410", "IAPI-79D7C682D7A4",
        )
    )
    p50_encode_fifth_amended = any(
        row.get("apiId") == "IAPI-8543A0E7C7E1"
        and row.get("owner") == "P50-encode-portable-std-test-only-005"
        for row in post_freeze_amendments
    )
    p50_official_encoding_first_amended = all(
        any(
            row.get("api_id") == f"P50-official-encoding-type:{namespace}:{name}"
            for row in post_freeze_decisions
        )
        for namespace, names in (
            ("official.archive", (
                "ArchiveError", "ArchiveFormat", "ArchiveLimits", "ArchiveReader",
                "ArchiveEntry", "ArchiveEntryInfo", "Compression", "CompressionReport",
                "CreateOptions", "ExtractPolicy", "ExtractReport",
            )),
            ("official.encode", ("MimeError", "MultipartWriter")),
        )
        for name in names
    ) and all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-encoding-official-package-multi-layer-gap-001"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-D77E5F32D6D1", "IAPI-3EFC984502DF", "IAPI-5496B2A495A0",
            "IAPI-64702913945B", "IAPI-8B09EA3BE8BB", "IAPI-C15E2C755BF5",
            "IAPI-DAE185BC42D7", "IAPI-7F0DF47A4EC8",
        )
    )
    p50_official_encoding_second_amended = all(
        any(
            row.get("api_id") == f"P50-official-encoding-type:official.encode:{name}"
            for row in post_freeze_decisions
        )
        for name in (
            "Boundary", "MediaType", "MimePart", "MimePartReader",
            "MultipartLimits", "MultipartReader",
        )
    ) and all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-encoding-official-package-multi-layer-gap-002"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-AC966C22FD67", "IAPI-EAF617E7E6BC", "IAPI-87764B6200EE",
            "IAPI-E24CB3041235", "IAPI-D87FCF1E94A6", "IAPI-F81CEB6EBA98",
        )
    )
    p50_official_encoding_third_amended = all(
        any(
            row.get("api_id") == f"P50-official-encoding-type:official.encode:{name}"
            for row in post_freeze_decisions
        )
        for name in ("TomlDecode", "TomlEncode", "TomlOptions")
    ) and all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-encoding-official-package-multi-layer-gap-003"
            for row in post_freeze_amendments
        )
        for api_id in ("IAPI-DA3224FC8D9E", "IAPI-7EC1BE7BE20C")
    )
    p50_portable_encoding_third_amended = all(
        any(
            row.get("api_id") == f"P50-encoding-type:{name}"
            for row in post_freeze_decisions
        )
        for name in ("JsonEncoder", "JsonLimits")
    ) and all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-encoding-portable-std-multi-layer-gap-005"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-F5F5297CC9D7", "IAPI-68BEAFA8896B",
            "IAPI-156295059BDC", "IAPI-A4813A1C6B43",
        )
    )
    p50_portable_encoding_first_amended = all(
        any(
            row.get("api_id") == f"P50-encoding-type:{name}"
            for row in post_freeze_decisions
        )
        for name in (
            "Base64Options", "BinaryDecode", "BinaryEncode", "CsvOptions",
            "CsvReader", "DecodeError", "EncodeError", "Endian",
        )
    ) and all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-encoding-portable-std-multi-layer-gap-001"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-118E9F63F532", "IAPI-115F9FF9898A", "IAPI-BF84FC1E58F0",
            "IAPI-0688EBB63A21", "IAPI-C73DF45AE218", "IAPI-4A63C5516D0D",
        )
    )
    p50_portable_encoding_second_amended = all(
        any(
            row.get("api_id") == f"P50-encoding-type:{name}"
            for row in post_freeze_decisions
        )
        for name in (
            "LetterCase", "JsonDecode", "JsonDecodeOptions", "JsonDecoder",
            "JsonEncode", "JsonWriteOptions",
        )
    ) and all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-encoding-portable-std-multi-layer-gap-003"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-BC4012F38E77", "IAPI-CE1DDCCCA3DB", "IAPI-D721B586AF05",
            "IAPI-E244AC4F41E5", "IAPI-D905BF50B8C9", "IAPI-FC23B33D5BDF",
        )
    )
    p50_errors_first_amended = all(
        any(
            row.get("api_id") == f"P50-errors-type:{name}"
            for row in post_freeze_decisions
        )
        for name in (
            "AvailabilityError", "CapabilityInfo", "DenialReason", "ProfileId",
            "UnavailableReason", "RedactionPolicy", "DiagnosticStyle",
        )
    ) and all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-errors-portable-std-multi-layer-gap-001"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-91517CA05597", "IAPI-3A621A123922", "IAPI-A82A55CCD335",
            "IAPI-1D2518FFFF32", "IAPI-903F828942DB", "IAPI-7EBE583636D2",
            "IAPI-7BE11EAC4674", "IAPI-0A13113A7CC3",
        )
    )
    p50_errors_second_amended = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-errors-portable-std-multi-layer-gap-002"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-BB997A1C223D", "IAPI-8A066380A25A", "IAPI-D5CAE81F60E9",
            "IAPI-A0D4954EDB02", "IAPI-9952BDEAC739", "IAPI-24C51D5057A3",
            "IAPI-A009BD9B6FC8", "IAPI-70D2FE4993E2",
        )
    )
    p50_errors_third_amended = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-errors-portable-std-multi-layer-gap-003"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-5BFB9B21E8C2", "IAPI-28BF04245D32", "IAPI-D14D54878B1C",
            "IAPI-9440B4FA31E1", "IAPI-2B1577B3858D", "IAPI-7307AC256298",
        )
    )
    p50_interop_platform_first_amended = all(
        any(
            row.get("api_id") == f"P50-interop-platform-type:{namespace}:{name}"
            for row in post_freeze_decisions
        )
        for namespace, name in (
            ("std.interop.ffi", "DynamicLibrary"),
            ("std.interop.ffi", "ForeignArena"),
            ("std.interop.ffi", "ForeignFunction"),
            ("std.interop.ffi", "ForeignLayout"),
            ("std.interop.ffi", "ForeignValue"),
            ("std.interop.ffi", "LibraryOptions"),
            ("std.interop.resource", "BorrowedHandle"),
            ("std.interop.resource", "OwnedHandle"),
        )
    ) and all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-interop-platform-portable-std-multi-layer-gap-003"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-5E8466381E9A", "IAPI-5791FD44AA02", "IAPI-9BE7E34E5D3A",
            "IAPI-6098D5792C3A", "IAPI-4FC84DA8A710", "IAPI-5D54DDB87405",
            "IAPI-FD0078EEDA1D", "IAPI-41B40FA00BD2",
        )
    )
    p50_interop_platform_second_amended = all(
        any(row.get("api_id") == api_id for row in post_freeze_decisions)
        for api_id in (
            "P50-interop-platform-type:std.interop.c.memory:ForeignPtr",
            "P50-interop-platform-type:std.interop.resource:ResourceLimit",
            "P50-interop-platform-type:std.interop.resource:OwnershipTarget",
            "P50-interop-platform-type:std.interop.resource:TransferredHandle",
            "P50-interop-platform-ctor:OwnershipTarget:NativeHost",
        )
    ) and all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-interop-platform-portable-std-multi-layer-gap-002"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-996C13C139E1", "IAPI-60539FAFCE87", "IAPI-B52FCBD7787F",
            "IAPI-FCD2A30EE731", "IAPI-70ED4859FB0E",
        )
    )
    p50_io_filesystem_first_amended = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-io-filesystem-path-portable-std-multi-layer-gap-001"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-8978CD8E05D4", "IAPI-FA26C35D8383", "IAPI-62A193B6D183",
            "IAPI-2C4B4A5529BF", "IAPI-3A36E2C76570", "IAPI-F5E3BDA05296",
            "IAPI-F1434288DFCF", "IAPI-A2C51EF089F1",
        )
    )
    p50_io_filesystem_second_amended = (
        {"P50-io-type:TempDir", "P50-io-type:Close"}.issubset(
            {row.get("api_id") for row in post_freeze_decisions}
        )
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-io-filesystem-path-portable-std-multi-layer-gap-002"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-BFBE6C9865D0", "IAPI-6049516734A9", "IAPI-AFC5C451027C",
                "IAPI-BE1D4CBD408D", "IAPI-5E414A01D9BE", "IAPI-3969378965E7",
                "IAPI-B2EC520F5997", "IAPI-A93BFA09E139",
            )
        )
    )
    p50_io_filesystem_third_amended = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-io-filesystem-path-portable-std-multi-layer-gap-003"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-66F59943FBC7", "IAPI-6161FC3B78E9", "IAPI-5B0D5CC8C2F6",
            "IAPI-3399E019942C", "IAPI-414741BFD374", "IAPI-E057760EAFFC",
            "IAPI-78FE0CE8486A", "IAPI-AA1D45D228D2",
        )
    )
    p50_io_filesystem_fourth_amended = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-io-filesystem-path-portable-std-multi-layer-gap-004"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-83D35C54C363", "IAPI-B3E23DAD01BD", "IAPI-FF1BB36A370E",
            "IAPI-5C1BB48B05BA", "IAPI-DFC23D133893", "IAPI-3CEED0774C12",
            "IAPI-5EA0F26DE9B3", "IAPI-F3ACB830632F",
        )
    )
    p50_io_filesystem_fifth_amended = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-io-filesystem-path-portable-std-multi-layer-gap-005"
            for row in post_freeze_amendments
        )
        for api_id in ("IAPI-0079298A3FDE", "IAPI-00EEEC078454")
    )
    p50_official_locale_first_amended = (
        {
            "P50-prelude-type:Ordering",
            *{f"P50-prelude-ctor:Ordering:{variant}" for variant in ("Less", "Equal", "Greater")},
            *{f"P50-official-locale-type:{name}" for name in (
                "LocaleError", "LocaleErrorKind", "CollationOptions", "Collator",
                "MessageCatalog", "MessageValue", "Decimal", "PluralKind", "PluralCategory",
            )},
        }.issubset({row.get("api_id") for row in post_freeze_decisions})
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-localization-gui-media-gpu-official-package-multi-layer-gap-001"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-754DF0EFF56C", "IAPI-3BC7AAEFC3A1", "IAPI-44C588BCFA18",
                "IAPI-D79CE0364185", "IAPI-215A7E30902E", "IAPI-483892587006",
                "IAPI-BE267F73F24A",
            )
        )
    )
    p50_official_time_first_amended = (
        {
            *{f"P50-official-time-type:{name}" for name in (
                "TimeZoneDatabase", "OffsetDateTime", "TimePrecision", "TimeZone",
                "TimeZoneError", "DateTimeParseError", "LocalDateTime",
                "LocalTimePolicy", "LocalTimeError", "ZonedDateTime",
            )},
            *{f"P50-official-time-ctor:TimeZoneDatabase:{name}" for name in ("Embedded", "System")},
            *{f"P50-official-time-ctor:TimePrecision:{name}" for name in ("Auto", "Seconds", "Milliseconds", "Microseconds", "Nanoseconds")},
            *{f"P50-official-time-ctor:LocalTimePolicy:{name}" for name in ("Reject", "Earlier", "Later")},
        }.issubset({row.get("api_id") for row in post_freeze_decisions})
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-time-official-package-multi-layer-gap-001"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-6D1BECE8E512", "IAPI-A29A65B209FA", "IAPI-E91D452E8AA4",
                "IAPI-2016600FA745", "IAPI-859694C9C5C6", "IAPI-60C511FE4116",
                "IAPI-7D6A6B1FC58E",
            )
        )
    )
    p50_time_portable_first_amended = (
        {
            "P50-testing-type:Instant",
            "P50-time-type:TimeUnit",
            *{f"P50-time-ctor:TimeUnit:{name}" for name in ("Seconds", "Milliseconds", "Microseconds", "Nanoseconds")},
        }.issubset({row.get("api_id") for row in post_freeze_decisions})
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-time-portable-std-multi-layer-gap-001"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-6A9DAAB09F7B", "IAPI-523095949909", "IAPI-A271C77C3D27",
                "IAPI-37AD7095AE54", "IAPI-9E0F1EC84C02", "IAPI-656B15484AF7",
                "IAPI-AFB3BFE62C6D", "IAPI-7D2706D6BD9E",
            )
        )
    )
    p50_time_portable_second_amended = (
        any(row.get("api_id") == "P50-time-type:Timer" for row in post_freeze_decisions)
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-time-portable-std-multi-layer-gap-002"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-D9156F08200F", "IAPI-A69F0498DE05", "IAPI-C66799C79861",
                "IAPI-8CC9EC1A7D45", "IAPI-EAE481069A1E", "IAPI-BABA6ED215FA",
                "IAPI-724C1990B13A",
            )
        )
    )
    p50_time_portable_test_third_ids = {
        "IAPI-18517A59A1A5", "IAPI-329F24D8941C", "IAPI-45810FBD1570",
        "IAPI-58CF5745133E", "IAPI-E60CD0DED264", "IAPI-640665573162",
        "IAPI-81B8BF677648", "IAPI-9EC360328D9B",
    }
    p50_time_portable_test_third_amended = (
        p50_time_portable_second_amended
        and {
            row.get("api_id")
            for row in ledger
            if row.get("implementation_status") == "complete"
            and row.get("api_id") in p50_time_portable_test_third_ids
        } == p50_time_portable_test_third_ids
    )
    p50_time_portable_test_first_amended = (
        p50_time_portable_test_third_amended
        and any(
            row.get("api_id") == "IAPI-928BA7076E31"
            and row.get("implementation_status") == "complete"
            for row in ledger
        )
    )
    p50_tools_portable_test_first_ids = {
        "IAPI-A1AE0273E0E8", "IAPI-2E33AAB2C4A5", "IAPI-0F2186FFC863",
        "IAPI-2040F5D7D897", "IAPI-3B8FB5205425", "IAPI-862B55DE3E45",
        "IAPI-2A8080F16249", "IAPI-CF7EA2FAE463",
    }
    p50_tools_portable_test_first_amended = (
        p50_time_portable_test_first_amended
        and {
            row.get("api_id")
            for row in ledger
            if row.get("implementation_status") == "complete"
            and row.get("api_id") in p50_tools_portable_test_first_ids
        } == p50_tools_portable_test_first_ids
    )
    p50_tools_portable_test_second_ids = {
        "IAPI-C5DB0F938B26", "IAPI-98D7CE6E7170", "IAPI-F263375D46DB",
        "IAPI-62D06D4CBCF9", "IAPI-B62083AEFB2D", "IAPI-5F361F6A737A",
        "IAPI-E8A74E141E6A", "IAPI-55DFC3398926",
    }
    p50_tools_portable_test_second_amended = (
        p50_tools_portable_test_first_amended
        and {
            row.get("api_id")
            for row in ledger
            if row.get("implementation_status") == "complete"
            and row.get("api_id") in p50_tools_portable_test_second_ids
        } == p50_tools_portable_test_second_ids
    )
    p50_tools_portable_test_third_ids = {
        "IAPI-5BF8AF8E447D", "IAPI-643ECE75B9DD", "IAPI-F5233BB45C54",
        "IAPI-7D65023CF125", "IAPI-99CF4A9D7EF9", "IAPI-8CC71B2CEDFC",
        "IAPI-2EDED0C14C86", "IAPI-6CD3D38E73B1",
    }
    p50_tools_portable_test_third_amended = (
        p50_tools_portable_test_second_amended
        and {
            row.get("api_id")
            for row in ledger
            if row.get("implementation_status") == "complete"
            and row.get("api_id") in p50_tools_portable_test_third_ids
        } == p50_tools_portable_test_third_ids
    )
    p50_tools_portable_test_sixth_ids = {
        "IAPI-D2DF8673AEF9", "IAPI-5B1B3CB3AB17", "IAPI-06096461A4EE",
        "IAPI-0462E37D0D2B", "IAPI-64139AA02DF1", "IAPI-FB1CB971AD4B",
        "IAPI-86860858EE11", "IAPI-90B6F233069E",
    }
    p50_tools_portable_test_sixth_amended = (
        p50_tools_portable_test_third_amended
        and {
            row.get("api_id")
            for row in ledger
            if row.get("implementation_status") == "complete"
            and row.get("api_id") in p50_tools_portable_test_sixth_ids
        } == p50_tools_portable_test_sixth_ids
    )
    p50_tools_portable_test_fourth_ids = {
        "IAPI-735E94E8EC1D", "IAPI-2BC229B2B8F3", "IAPI-07483FA88ED2",
    }
    p50_tools_portable_test_fourth_amended = (
        p50_tools_portable_test_sixth_amended
        and {
            row.get("api_id")
            for row in ledger
            if row.get("implementation_status") == "complete"
            and row.get("api_id") in p50_tools_portable_test_fourth_ids
        } == p50_tools_portable_test_fourth_ids
    )
    p50_profile_gpu_gui_first_amended = (
        all(
            any(row.get("api_id") == f"P50-profile-{profile}-type:{name}" for row in post_freeze_decisions)
            for profile, name in (
                ("gpu", "GpuDeviceInfo"), ("gpu", "DeviceLimits"),
                ("gpu", "CommandBuffer"), ("gpu", "GpuDevice"),
                ("gpu", "Submission"), ("gpu", "GpuError"),
                ("gpu", "GpuErrorKind"), ("gui", "ApplicationOptions"),
                ("gui", "Application"), ("gui", "Window"),
                ("gui", "Clipboard"), ("gui", "AccessibilityTree"),
                ("gui", "GuiError"), ("gui", "GuiErrorKind"),
            )
        )
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-001"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-04F058DF2FD9", "IAPI-0BB35596AAF0", "IAPI-183C084EB305",
                "IAPI-1AC31CF60048", "IAPI-1ECE4C2945B3", "IAPI-47656D414498",
                "IAPI-881ADA43EB2C", "IAPI-C8E733584891",
            )
        )
    )
    p50_profile_gui_media_second_amended = (
        all(
            any(row.get("api_id") == f"P50-profile-{profile}-type:{name}" for row in post_freeze_decisions)
            for profile, name in (
                ("gui", "WindowOptions"), ("gui", "EventStream"),
                ("gui", "GuiEvent"), ("gui", "Notification"),
                ("media", "MediaFormat"), ("media", "MediaDecoderInfo"),
                ("media", "DecoderOptions"), ("media", "MediaDecoder"),
                ("media", "MediaError"), ("media", "MediaErrorKind"),
                ("media", "MediaFrame"),
            )
        )
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-002"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-2936391AB095", "IAPI-5093D8660521", "IAPI-3AC77625FF6A",
                "IAPI-8B758C8955F2", "IAPI-225E75DB4F50", "IAPI-0602414B6816",
                "IAPI-5CDC1969D970", "IAPI-C0971218432F",
            )
        )
    )
    p50_profile_media_finish_amended = any(
        row.get("apiId") == "IAPI-F068B87DCBC7"
        and row.get("owner") == "P50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-003"
        for row in post_freeze_amendments
    )
    p50_official_math_first_amended = (
        all(
            any(row.get("api_id") == f"P50-official-math-type:{name}" for row in post_freeze_decisions)
            for name in (
                "Array", "ArrayView", "ShapeError", "StatsOptions",
                "StatsError", "QuantileMethod", "Reducer", "VarianceOptions",
            )
        )
        and sum(
            str(row.get("api_id", "")).startswith("P50-official-math-ctor:")
            for row in post_freeze_decisions
        ) >= 17
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-math-official-package-multi-layer-gap-001"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-D1AE1C0D0B45", "IAPI-A8037E401B62", "IAPI-6892F9179F5D",
                "IAPI-24DE2F811A7D", "IAPI-3598DEE20115", "IAPI-D8132295C82D",
                "IAPI-7A462A5661A2",
            )
        )
    )
    p50_official_net_first_amended = (
        all(
            any(
                row.get("api_id") == f"P50-official-net-type:official.net.http:{name}"
                for row in post_freeze_decisions
            )
            for name in ("Body", "BodyReader", "ClientOptions", "HeaderName", "RequestOptions")
        )
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-network-official-package-multi-layer-gap-001"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-5C9499B70397", "IAPI-C9382D6CF202", "IAPI-432CF067EF32",
                "IAPI-C4E62B4F3243", "IAPI-2536811285E5", "IAPI-AF94F8F05859",
                "IAPI-CEBB8D85FFED", "IAPI-BEC23CB082E0",
            )
        )
    )
    p50_official_net_second_amended = p50_official_net_first_amended and (
        all(
            any(
                row.get("api_id") == f"P50-official-net-type:official.net.tls:{name}"
                for row in post_freeze_decisions
            )
            for name in ("TlsClientOptions", "TlsClient", "TlsStream", "TlsError", "CertificateInfo")
        )
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-network-official-package-multi-layer-gap-002"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-0C36354B909D", "IAPI-DD9A7152F5E8", "IAPI-FE64B34347A7", "IAPI-FD6AD642A6EE",
                "IAPI-07B924F068F3", "IAPI-2D54083A16D0", "IAPI-B4B6E5801837", "IAPI-1C6F7D14BE4C",
            )
        )
    )
    p50_official_net_third_amended = p50_official_net_second_amended and (
        all(
            any(
                row.get("api_id") == f"P50-official-net-type:official.net.websocket:{name}"
                for row in post_freeze_decisions
            )
            for name in ("WebSocketOptions", "WebSocket", "WebSocketError", "Message", "CloseCode")
        )
        and sum(
            str(row.get("api_id", "")).startswith("P50-official-net-ctor:Message:")
            for row in post_freeze_decisions
        ) == 2
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-network-official-package-multi-layer-gap-003"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-79504925C169", "IAPI-03E59E734ADB", "IAPI-EAC7829135A2",
                "IAPI-924D6A4DF383", "IAPI-F486225663E2", "IAPI-C9ABFC7CE34F",
            )
        )
    )
    p50_portable_math_first_amended = (
        all(
            any(row.get("api_id") == f"P50-portable-math-type:{name}" for row in post_freeze_decisions)
            for name in ("ArithmeticError", "NumericConversionError", "RoundingMode")
        )
        and sum(
            str(row.get("api_id", "")).startswith("P50-portable-math-ctor:")
            for row in post_freeze_decisions
        ) >= 10
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-math-portable-std-multi-layer-gap-004"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-0491FFD34A95", "IAPI-A34962EECBFA", "IAPI-E91C517D97C3",
                "IAPI-98CBB146E206", "IAPI-2CB53B5DD444", "IAPI-A9ECCB172D09",
                "IAPI-BAFE3AD732D3", "IAPI-ABAB49BEAC71",
            )
        )
    )
    p50_portable_math_second_amended = (
        any(
            row.get("api_id") == "P50-portable-math-type:DomainError"
            for row in post_freeze_decisions
        )
        and sum(
            str(row.get("api_id", "")).startswith("P50-portable-math-ctor:DomainError:")
            for row in post_freeze_decisions
        ) == 3
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-math-portable-std-multi-layer-gap-001"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-E72DA8F17477", "IAPI-41024BCB84EA", "IAPI-13866BBD0677",
                "IAPI-25ED4BF893A3", "IAPI-77038DEC4E3D", "IAPI-0DA54E429815",
                "IAPI-6461F0A52AFD", "IAPI-DAF5BB537919",
            )
        )
    )
    p50_portable_math_third_amended = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-math-portable-std-multi-layer-gap-003"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-32A9A5C2BFD9", "IAPI-5DB62FFABF78",
            "IAPI-F8DD37AF498F", "IAPI-C93B9540E72F",
        )
    )
    p50_portable_math_test_first_amended = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-math-portable-std-test-only-001"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-5782E94B07BE", "IAPI-265C95DF51EC",
            "IAPI-EB465FF592C3", "IAPI-82E842B9AB34",
            "IAPI-6A11B4481A5D", "IAPI-C2202CD10B8A",
            "IAPI-9AF57BF2DA24", "IAPI-B5B4E4DA4784",
        )
    )
    p50_portable_math_test_second_amended = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-math-portable-std-test-only-002"
            for row in post_freeze_amendments
        )
        for api_id in ("IAPI-5569302A7370", "IAPI-AF9DBC56B76A")
    )
    p50_portable_net_test_first_amended = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-net-portable-std-test-only-001"
            for row in post_freeze_amendments
        )
        for api_id in ("IAPI-3B1BA073B320", "IAPI-27D59C8A54D0")
    )
    p50_portable_net_first_amended = (
        all(
            any(row.get("api_id") == f"P50-portable-net-type:{name}" for row in post_freeze_decisions)
            for name in ("IpAddress", "SocketAddress", "AddressError", "ResolveOptions", "ResolveError")
        )
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-network-portable-std-multi-layer-gap-001"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-9A563B312E02", "IAPI-E76B7D78A8F7", "IAPI-FFAF3E5164B9",
                "IAPI-FA04437B2C4E", "IAPI-997C6CCB3291", "IAPI-9A2E0F77AC01",
            )
        )
    )
    p50_portable_net_url_test_amended = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-network-portable-std-test-only-001"
            for row in post_freeze_amendments
        )
        for api_id in ("IAPI-13CB40AE1F7D", "IAPI-DD0CD827D799")
    )
    p50_official_observe_first_amended = (
        all(
            any(row.get("api_id") == f"P50-official-observe-type:{name}" for row in post_freeze_decisions)
            for name in (
                "Bridge", "BridgeHandle", "BridgeError", "DiagnosticLogOptions",
                "LogTraceOptions", "SecurityAuditOptions", "Counter", "MetricValue", "MetricOptions",
            )
        )
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-observability-official-package-multi-layer-gap-001"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-DEFDCFB7BA36", "IAPI-60175CCDE1C1", "IAPI-C35EEECB19BB", "IAPI-992241020349",
                "IAPI-BEF2A666190B", "IAPI-4E09617F2F60", "IAPI-2D6135EED2E3", "IAPI-72192F5D6FC4",
            )
        )
    )
    p50_official_observe_second_amended = (
        all(
            any(row.get("api_id") == f"P50-official-observe-second-type:{name}" for row in post_freeze_decisions)
            for name in (
                "HistogramOptions", "Histogram", "ObserveError", "TraceContext",
                "Span", "HeaderMap", "TraceError",
            )
        )
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-observability-official-package-multi-layer-gap-002"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-7A0BBE8F5C0A", "IAPI-3FD930AA701A", "IAPI-8685697B9CBD", "IAPI-3514BF5D53F9",
                "IAPI-E6CB2F4B808A", "IAPI-AFD9893A9DB2", "IAPI-0DC5E7682ED2", "IAPI-CAF543418C02",
            )
        )
    )
    p50_portable_observe_first_amended = (
        all(
            any(row.get("api_id") == f"P50-portable-observe-type:{name}" for row in post_freeze_decisions)
            for name in ("LogLevel", "LogEvent", "LogError", "LogValue")
        )
        and sum(
            str(row.get("api_id", "")).startswith("P50-portable-observe-ctor:")
            for row in post_freeze_decisions
        ) == 12
        and all(
            any(
                row.get("apiId") == api_id
                and row.get("owner") == "P50-observability-portable-std-multi-layer-gap-001"
                for row in post_freeze_amendments
            )
            for api_id in (
                "IAPI-E9E84E8BCA48", "IAPI-88207DC19641", "IAPI-E5E91BD81E3B", "IAPI-5634F7999956",
                "IAPI-ECF9B42DB193", "IAPI-FBFBD26961EA", "IAPI-5C20C898811E", "IAPI-34AC782721F1",
            )
        )
    )
    p50_parse_portable_first_amended = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") == "P50-parse-portable-std-multi-layer-gap-001"
            for row in post_freeze_amendments
        )
        for api_id in (
            "IAPI-EBCFF7A72B9C", "IAPI-53EAEB5BA375", "IAPI-8F19A0A3D474", "IAPI-A9FD38799540",
            "IAPI-7F5B3ADE9016", "IAPI-00AA00BDB9D1", "IAPI-E8E7D6271FBC", "IAPI-3E094D008173",
        )
    )
    p50_random_crypto_identity_first_amended = (
        sum(
            row.get("owner") == "P50-random-crypto-identity-portable-std-multi-layer-gap-001"
            for row in post_freeze_amendments
        ) == 8
    )
    p50_random_crypto_identity_second_amended = (
        p50_random_crypto_identity_first_amended
        and sum(
            row.get("compatibility_status")
            == "post-freeze-reference-type-closure-p50-random-crypto-identity-002"
            for row in post_freeze_decisions
        ) == 18
        and sum(
            row.get("owner") == "P50-random-crypto-identity-portable-std-multi-layer-gap-002"
            for row in post_freeze_amendments
        ) == 8
    )
    p50_random_crypto_identity_third_amended = (
        p50_random_crypto_identity_second_amended
        and sum(
            row.get("compatibility_status")
            == "post-freeze-reference-type-closure-p50-random-crypto-identity-003"
            for row in post_freeze_decisions
        ) == 11
        and sum(
            row.get("owner") == "P50-random-crypto-identity-portable-std-multi-layer-gap-003"
            for row in post_freeze_amendments
        ) == 6
    )
    p50_profile_service_first_amended = (
        p50_random_crypto_identity_third_amended
        and sum(
            row.get("compatibility_status")
            == "post-freeze-runtime-profile-type-closure-p50-service-001"
            for row in post_freeze_decisions
        ) == 16
        and sum(
            row.get("owner") == "P50-service-lifecycle-runtime-profile-multi-layer-gap-001"
            for row in post_freeze_amendments
        ) == 8
    )
    p50_profile_service_second_amended = (
        p50_profile_service_first_amended
        and sum(
            row.get("compatibility_status")
            == "post-freeze-runtime-profile-type-closure-p50-service-002"
            for row in post_freeze_decisions
        ) == 37
        and sum(
            row.get("owner") == "P50-service-lifecycle-runtime-profile-multi-layer-gap-002"
            for row in post_freeze_amendments
        ) == 8
    )
    p50_system_cli_first_amended = (
        p50_profile_service_second_amended
        and sum(
            row.get("compatibility_status")
            == "post-freeze-referenced-type-correction-p50-system-cli-c1"
            for row in post_freeze_decisions
        ) == 2
        and sum(
            row.get("owner") == "P50-system-process-cli-portable-std-multi-layer-gap-001"
            for row in post_freeze_amendments
        ) == 8
    )
    p50_system_process_third_amended = (
        p50_system_cli_first_amended
        and sum(
            row.get("compatibility_status")
            == "post-freeze-referenced-type-correction-p50-system-process-003"
            for row in post_freeze_decisions
        ) == 4
        and sum(
            row.get("owner") == "P50-system-process-cli-portable-std-multi-layer-gap-003"
            for row in post_freeze_amendments
        ) == 9
    )
    p50_system_process_fourth_amended = (
        p50_system_process_third_amended
        and sum(
            row.get("compatibility_status")
            == "post-freeze-referenced-type-correction-p50-system-process-004"
            for row in post_freeze_decisions
        ) == 6
        and sum(
            row.get("owner") == "P50-system-process-cli-portable-std-multi-layer-gap-004"
            for row in post_freeze_amendments
        ) == 5
    )
    p50_testing_portable_first_amended = (
        p50_system_process_fourth_amended
        and sum(
            row.get("compatibility_status")
            == "post-freeze-reference-type-closure-p50-testing-portable-001"
            for row in post_freeze_decisions
        ) == 9
        and sum(
            row.get("owner") == "P50-testing-tooling-portable-std-multi-layer-gap-001"
            for row in post_freeze_amendments
        ) == 8
    )
    p50_testing_portable_second_amended = (
        p50_testing_portable_first_amended
        and sum(
            row.get("compatibility_status")
            == "post-freeze-reference-type-closure-p50-testing-portable-002"
            for row in post_freeze_decisions
        ) == 8
        and sum(
            row.get("owner") == "P50-testing-tooling-portable-std-multi-layer-gap-002"
            for row in post_freeze_amendments
        ) == 8
    )
    p50_official_text_first_amended = (
        p50_testing_portable_second_amended
        and sum(
            row.get("compatibility_status")
            == "post-freeze-official-package-type-closure-p50-text-001"
            for row in post_freeze_decisions
        ) == 21
        and sum(
            row.get("owner") == "P50-text-official-package-multi-layer-gap-001"
            for row in post_freeze_amendments
        ) == 7
    )
    p50_text_portable_first_ids = {
        "IAPI-246D0D09790C", "IAPI-73BD69440EBA", "IAPI-F2C477C7A814",
        "IAPI-F5B6114CCC48", "IAPI-93E9A40EA85A", "IAPI-6ADC275BB704",
        "IAPI-CEDB464AC79F", "IAPI-2A66AF23E747",
    }
    p50_text_portable_first_amended = (
        p50_official_text_first_amended
        and {
            row["api_id"]
            for row in ledger
            if row.get("implementation_status") == "complete"
            and row.get("api_id") in p50_text_portable_first_ids
        } == p50_text_portable_first_ids
    )
    p50_text_portable_second_ids = {
        "IAPI-320B4DC39BB4", "IAPI-967A4504BD67", "IAPI-57F8B8777369",
        "IAPI-D3CD82B03137", "IAPI-1818F6C7CAE2", "IAPI-E12BD35D6228",
        "IAPI-AF41C27131AD", "IAPI-249E428C956B",
    }
    p50_text_portable_second_amended = (
        p50_text_portable_first_amended
        and {
            row["api_id"]
            for row in ledger
            if row.get("implementation_status") == "complete"
            and row.get("api_id") in p50_text_portable_second_ids
        } == p50_text_portable_second_ids
    )
    p50_text_portable_third_ids = {
        "IAPI-7969FBE63B2E", "IAPI-919DB93AE973", "IAPI-2BB696EA9EBC",
        "IAPI-727BD96851F5", "IAPI-92623B6F3D7B",
    }
    p50_text_portable_third_amended = (
        p50_text_portable_second_amended
        and sum(
            row.get("compatibility_status")
            == "post-freeze-reference-type-closure-p50-text-003"
            for row in post_freeze_decisions
        ) == 2
        and sum(
            row.get("owner") == "P50-text-portable-std-multi-layer-gap-003"
            for row in post_freeze_amendments
        ) == 5
    )
    p50_text_portable_test_first_ids = {
        "IAPI-E8A800EF2913", "IAPI-A67FECC7FDD3", "IAPI-ECB12B29FD48",
        "IAPI-5C2DCC778E2F", "IAPI-D733C723C4CC", "IAPI-63B263F69103",
        "IAPI-F1BC23BD1763", "IAPI-8A7C11658367",
    }
    p50_text_portable_test_first_amended = (
        p50_text_portable_third_amended
        and sum(
            row.get("owner") == "P50-text-portable-std-test-only-001"
            for row in post_freeze_amendments
        ) == 8
    )
    p50_text_portable_test_second_ids = {
        "IAPI-55ED838C04E0", "IAPI-6D6DB5C05933", "IAPI-5A32F4332355",
        "IAPI-405E4AD2EF7E", "IAPI-8F764F80279F", "IAPI-3B5557564A8C",
        "IAPI-E1316F9F2DF2", "IAPI-D89650B3AA1D",
    }
    p50_text_portable_test_second_amended = (
        p50_text_portable_test_first_amended
        and sum(
            row.get("owner") == "P50-text-portable-std-test-only-002"
            for row in post_freeze_amendments
        ) == 8
    )
    p50_text_portable_test_third_ids = {
        "IAPI-1968E5768665", "IAPI-6AEDF627692C", "IAPI-54B26D3054DD",
        "IAPI-A6DB2BD83699", "IAPI-41FDB035A1B1", "IAPI-AC80EB5175E5",
        "IAPI-43C036E21054", "IAPI-46DF870E5095",
    }
    p50_text_portable_test_third_type_ids = {
        "P50-text-type:DocItem", "P50-text-type:DocPage",
        "P50-text-type:DocError", "P50-text-type:DocErrorKind",
        "P50-text-ctor:DocErrorKind:ParseFailed",
        "P50-text-ctor:DocErrorKind:RenderFailed",
        "P50-text-ctor:DocErrorKind:DoctestFailed",
    }
    p50_text_portable_test_third_amended = (
        p50_text_portable_test_second_amended
        and sum(
            row.get("owner") == "P50-text-portable-std-test-only-003"
            for row in post_freeze_amendments
        ) == 8
        and {
            row.get("api_id")
            for row in ledger
            if row.get("api_id") in p50_text_portable_test_third_ids
        } == p50_text_portable_test_third_ids
        and {
            row.get("api_id")
            for row in post_freeze_decisions
            if row.get("api_id") in p50_text_portable_test_third_type_ids
        } == p50_text_portable_test_third_type_ids
    )
    p50_text_portable_test_fourth_ids = {
        "IAPI-8BE7DBF3DF72", "IAPI-C79B3D4A7667", "IAPI-B7E0B7638EED",
        "IAPI-B8F23556C5CC", "IAPI-C523C6642E5D", "IAPI-103831D7E155",
        "IAPI-516C07CF4F65", "IAPI-51CED8D8C2C4",
    }
    p50_text_portable_test_fourth_amended = (
        p50_text_portable_test_third_amended
        and {
            row.get("api_id")
            for row in ledger
            if row.get("implementation_status") == "complete"
            and row.get("api_id") in p50_text_portable_test_fourth_ids
        } == p50_text_portable_test_fourth_ids
    )
    p50_text_portable_test_fifth_ids = {
        "IAPI-A8E2CE0BCF9E", "IAPI-A9268935BF0D", "IAPI-A00E51B10BB1",
        "IAPI-10A61E5E2272", "IAPI-8502C8620274", "IAPI-EA9BCEB8043A",
        "IAPI-3509EEFB03B0", "IAPI-0B8C6EABF329",
    }
    p50_text_portable_test_fifth_amended = (
        p50_text_portable_test_fourth_amended
        and {
            row.get("api_id")
            for row in ledger
            if row.get("implementation_status") == "complete"
            and row.get("api_id") in p50_text_portable_test_fifth_ids
        } == p50_text_portable_test_fifth_ids
    )
    p50_text_portable_test_sixth_ids = {
        "IAPI-93F7F5E5CEA3", "IAPI-1BC49FED196B", "IAPI-894A828BF71D",
        "IAPI-7D167B8D59F0", "IAPI-73D49E9CBF12", "IAPI-2DF409CA29AD",
        "IAPI-5D3B4FCFC9C2", "IAPI-1AB721B5616E",
    }
    p50_text_portable_test_sixth_type_ids = {
        "P50-text-type:RegexHandle", "P50-text-type:RegexMatch",
        "P50-text-type:RegexRunMode",
    }
    p50_text_portable_test_sixth_amended = (
        p50_text_portable_test_fifth_amended
        and {
            row.get("apiId")
            for row in post_freeze_amendments
            if row.get("owner") == "P50-text-portable-std-test-only-006"
            and row.get("apiId") in p50_text_portable_test_sixth_ids
        } == p50_text_portable_test_sixth_ids
        and {
            row.get("api_id")
            for row in post_freeze_decisions
            if row.get("api_id") in p50_text_portable_test_sixth_type_ids
        } == p50_text_portable_test_sixth_type_ids
    )
    p50_text_portable_test_seventh_ids = {
        "IAPI-27C294106C88", "IAPI-9DB2E6409389", "IAPI-3DF7AEB365B5",
        "IAPI-51792D9B626A", "IAPI-3ABEFBE95AEF", "IAPI-DEFAD00AF500",
        "IAPI-5E585B7080BB", "IAPI-759C52D36D81",
    }
    p50_text_portable_test_seventh_type_ids = {
        "P50-text-type:TemplateFilterRegistry",
    }
    p50_text_portable_test_seventh_amended = (
        p50_text_portable_test_sixth_amended
        and {
            row.get("apiId")
            for row in post_freeze_amendments
            if row.get("owner") == "P50-text-portable-std-test-only-007"
            and row.get("apiId") in p50_text_portable_test_seventh_ids
        } == p50_text_portable_test_seventh_ids
        and {
            row.get("api_id")
            for row in post_freeze_decisions
            if row.get("api_id") in p50_text_portable_test_seventh_type_ids
        } == p50_text_portable_test_seventh_type_ids
    )
    p50_text_portable_test_eighth_ids = {
        "IAPI-4B8B79D05BCF", "IAPI-D249428EBA81", "IAPI-EE78BAE8A283",
        "IAPI-9659247FF551", "IAPI-4F1FED8AB5F9", "IAPI-A29224B64207",
        "IAPI-93673EB9B429",
    }
    p50_text_portable_test_eighth_amended = (
        p50_text_portable_test_seventh_amended
        and {
            row.get("apiId")
            for row in post_freeze_amendments
            if row.get("owner") == "P50-text-portable-std-test-only-008"
            and row.get("apiId") in p50_text_portable_test_eighth_ids
        } == p50_text_portable_test_eighth_ids
    )
    p50_encoding_product_corrected = all(
        any(
            row.get("apiId") == api_id
            and row.get("owner") in {
                "P50-encoding-portable-std-multi-layer-gap-003",
                "P50-encoding-official-package-multi-layer-gap-003",
            }
            and row.get("changes", {}).get("availability") == "official-package"
            and row.get("changes", {}).get("package_owner") == "reml-official-encode"
            for row in post_freeze_amendments
        )
        for api_id in ("IAPI-DA3224FC8D9E", "IAPI-7EC1BE7BE20C")
    )
    p13_text_followup_amended = canonical["counts"]["constructors"] >= 183 and (len(edges) == 1276 or p13_time_amended)
    p13_text_amended = p13_collections_amended and len(edges) >= 1273
    p13_errors_amended = canonical["counts"]["types"] >= 290 and canonical["counts"]["constructors"] >= 158
    p12c01_amended = canonical["counts"]["types"] >= 276 and canonical["counts"]["constructors"] >= 117
    # 後続のpost-freeze追補後も、それ以前のlineageを落としてはならない。
    p12b03_amended = canonical["counts"]["types"] >= 275 and canonical["counts"]["constructors"] >= 112
    p12b_amended = canonical["counts"]["types"] >= 274 and canonical["counts"]["constructors"] >= 99
    p12a_amended = canonical["counts"]["types"] >= 273 and canonical["counts"]["constructors"] >= 99
    p10b_amended = canonical["counts"]["types"] >= 270
    if p50_io_filesystem_third_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second-p50-portable-encoding-first-p50-portable-encoding-second-p50-official-encoding-third-p50-portable-encoding-third-p50-errors-first-p50-errors-second-p50-errors-third-p50-interop-platform-first-p50-interop-platform-second-p50-io-filesystem-first-p50-io-filesystem-second-p50-io-filesystem-third"
    elif p50_io_filesystem_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second-p50-portable-encoding-first-p50-portable-encoding-second-p50-official-encoding-third-p50-portable-encoding-third-p50-errors-first-p50-errors-second-p50-errors-third-p50-interop-platform-first-p50-interop-platform-second-p50-io-filesystem-first-p50-io-filesystem-second"
    elif p50_io_filesystem_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second-p50-portable-encoding-first-p50-portable-encoding-second-p50-official-encoding-third-p50-portable-encoding-third-p50-errors-first-p50-errors-second-p50-errors-third-p50-interop-platform-first-p50-interop-platform-second-p50-io-filesystem-first"
    elif p50_interop_platform_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second-p50-portable-encoding-first-p50-portable-encoding-second-p50-official-encoding-third-p50-portable-encoding-third-p50-errors-first-p50-errors-second-p50-errors-third-p50-interop-platform-first-p50-interop-platform-second"
    elif p50_interop_platform_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second-p50-portable-encoding-first-p50-portable-encoding-second-p50-official-encoding-third-p50-portable-encoding-third-p50-errors-first-p50-errors-second-p50-errors-third-p50-interop-platform-first"
    elif p50_errors_third_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second-p50-portable-encoding-first-p50-portable-encoding-second-p50-official-encoding-third-p50-portable-encoding-third-p50-errors-first-p50-errors-second-p50-errors-third"
    elif p50_errors_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second-p50-portable-encoding-first-p50-portable-encoding-second-p50-official-encoding-third-p50-portable-encoding-third-p50-errors-first-p50-errors-second"
    elif p50_errors_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second-p50-portable-encoding-first-p50-portable-encoding-second-p50-official-encoding-third-p50-portable-encoding-third-p50-errors-first"
    elif p50_portable_encoding_third_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second-p50-portable-encoding-first-p50-portable-encoding-second-p50-official-encoding-third-p50-portable-encoding-third"
    elif p50_official_encoding_third_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second-p50-portable-encoding-first-p50-portable-encoding-second-p50-official-encoding-third"
    elif p50_portable_encoding_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second-p50-portable-encoding-first-p50-portable-encoding-second"
    elif p50_portable_encoding_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second-p50-portable-encoding-first"
    elif p50_official_encoding_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first-p50-official-encoding-second"
    elif p50_official_encoding_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth-p50-official-encoding-first"
    elif p50_encode_fifth_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth-p50-encode-fifth"
    elif p50_encode_fourth_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third-p50-encode-fourth"
    elif p50_encode_third_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second-p50-encode-third"
    elif p50_encode_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first-p50-encode-second"
    elif p50_profile_host_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third-p50-profile-host-first"
    elif p50_official_db_third_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second-p50-official-db-third"
    elif p50_official_db_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first-p50-official-db-second"
    elif p50_official_db_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth-p50-official-db-first"
    elif p50_concurrency_fifth_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth-p50-concurrency-fifth"
    elif p50_concurrency_fourth_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third-p50-concurrency-fourth"
    elif p50_concurrency_third_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second-p50-concurrency-third"
    elif p50_concurrency_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first-p50-concurrency-second"
    elif p50_concurrency_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third-p50-concurrency-first"
    elif p50_collections_third_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second-p50-collections-third"
    elif p50_collections_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first-p50-collections-second"
    elif p50_collections_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types-p50-collections-first"
    elif p30_system_cli_types_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools-p30-system-cli-types"
    elif p13_tools_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db-p13-tools"
    elif p13_db_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth-p13-db"
    elif p13_system_sixth_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth-p13-system-sixth"
    elif p13_system_fifth_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth-p13-system-fifth"
    elif p13_system_fourth_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third-p13-system-fourth"
    elif p13_system_third_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second-p13-system-third"
    elif p13_system_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first-p13-system-second"
    elif p13_system_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal-p13-system-first"
    elif p13_platform_signal_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second-p13-platform-signal"
    elif p13_interop_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first-p13-interop-second"
    elif p13_interop_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third-p13-interop-first"
    elif p13_encode_third_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second-p13-encode-third"
    elif p13_encode_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first-p13-encode-second"
    elif p13_encode_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth-p13-encode-first"
    elif p13_parse_fourth_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third-p13-parse-fourth"
    elif p13_parse_third_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second-p13-parse-third"
    elif p13_parse_second_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first-p13-parse-second"
    elif p13_parse_first_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope-p13-parse-first"
    elif p13_concurrency_task_scope_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource-p13-task-scope"
    elif p13_concurrency_plan_resource_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency-p13-plan-resource"
    elif p13_concurrency_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net-p13-concurrency"
    elif p13_net_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path-p13-net"
    elif p13_path_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io-p13-path"
    elif p13_io_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time-p13-io"
    elif p13_time_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup-p13-time"
    elif p13_text_followup_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text-followup"
    elif p13_text_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections-p13-text"
    elif p13_collections_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors-p13-collections"
    elif p13_errors_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c-p13-errors"
    elif p12c01_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b-p12c"
    elif p12b_amended:
        status = "frozen-p06-amended-p10b-p12a-p12b"
    elif p12a_amended:
        status = "frozen-p06-amended-p10b-p12a"
    elif p10b_amended:
        status = "frozen-p06-amended-p10b"
    else:
        status = "frozen-p06" if p06_complete else "provisional-p03"
    if p50_io_filesystem_fourth_amended:
        status += "-p50-io-filesystem-fourth"
    if p50_io_filesystem_fifth_amended:
        status += "-p50-io-filesystem-fifth"
    if p50_official_locale_first_amended:
        status += "-p50-official-locale-first"
    if p50_profile_gpu_gui_first_amended:
        status += "-p50-profile-gpu-gui-first"
    if p50_profile_gui_media_second_amended:
        status += "-p50-profile-gui-media-second"
    if p50_profile_media_finish_amended:
        status += "-p50-profile-media-finish"
    if p50_official_math_first_amended:
        status += "-p50-official-math-first"
    if p50_portable_math_first_amended:
        status += "-p50-portable-math-first"
    if p50_portable_math_second_amended:
        status += "-p50-portable-math-second"
    if p50_portable_math_third_amended:
        status += "-p50-portable-math-third"
    if p50_portable_math_test_first_amended:
        status += "-p50-portable-math-test-first"
    if p50_portable_math_test_second_amended:
        status += "-p50-portable-math-test-second"
    if p50_portable_net_test_first_amended:
        status += "-p50-portable-net-test-first"
    if p50_portable_net_first_amended:
        status += "-p50-portable-net-first"
    if p50_official_net_first_amended:
        status += "-p50-official-net-first"
    if p50_official_net_second_amended:
        status += "-p50-official-net-second"
    if p50_official_net_third_amended:
        status += "-p50-official-net-third"
    if p50_portable_observe_first_amended:
        status += "-p50-portable-observe-first"
    if p50_parse_portable_first_amended:
        status += "-p50-parse-portable-first"
    if p50_random_crypto_identity_first_amended:
        status += "-p50-random-crypto-identity-first"
    if p50_random_crypto_identity_second_amended:
        status += "-p50-random-crypto-identity-second"
    if p50_random_crypto_identity_third_amended:
        status += "-p50-random-crypto-identity-third"
    if p50_profile_service_first_amended:
        status += "-p50-profile-service-first"
    if p50_profile_service_second_amended:
        status += "-p50-profile-service-second"
    if p50_system_cli_first_amended:
        status += "-p50-system-cli-first"
    if p50_system_process_third_amended:
        status += "-p50-system-process-third"
    if p50_system_process_fourth_amended:
        status += "-p50-system-process-fourth"
    if p50_testing_portable_first_amended:
        status += "-p50-testing-portable-first"
    if p50_testing_portable_second_amended:
        status += "-p50-testing-portable-second"
    if p50_official_text_first_amended:
        status += "-p50-official-text-first"
    if p50_text_portable_first_amended:
        status += "-p50-portable-text-first"
    if p50_text_portable_second_amended:
        status += "-p50-portable-text-second"
    if p50_text_portable_third_amended:
        status += "-p50-portable-text-third"
    if p50_text_portable_test_first_amended:
        status += "-p50-portable-text-test-first"
    if p50_text_portable_test_second_amended:
        status += "-p50-portable-text-test-second"
    if p50_text_portable_test_third_amended:
        status += "-p50-portable-text-test-third"
    if p50_text_portable_test_fourth_amended:
        status += "-p50-portable-text-test-fourth"
    if p50_text_portable_test_fifth_amended:
        status += "-p50-portable-text-test-fifth"
    if p50_text_portable_test_sixth_amended:
        status += "-p50-portable-text-test-sixth"
    if p50_text_portable_test_seventh_amended:
        status += "-p50-portable-text-test-seventh"
    if p50_text_portable_test_eighth_amended:
        status += "-p50-portable-text-test-eighth"
    if p50_official_time_first_amended:
        status += "-p50-official-time-first"
    if p50_time_portable_first_amended:
        status += "-p50-time-portable-first"
    if p50_time_portable_second_amended:
        status += "-p50-time-portable-second"
    if p50_time_portable_test_third_amended:
        status += "-p50-time-portable-test-third"
    if p50_time_portable_test_first_amended:
        status += "-p50-time-portable-test-first"
    if p50_tools_portable_test_first_amended:
        status += "-p50-tools-portable-test-first"
    if p50_tools_portable_test_second_amended:
        status += "-p50-tools-portable-test-second"
    if p50_tools_portable_test_third_amended:
        status += "-p50-tools-portable-test-third"
    if p50_tools_portable_test_sixth_amended:
        status += "-p50-tools-portable-test-sixth"
    if p50_tools_portable_test_fourth_amended:
        status += "-p50-tools-portable-test-fourth"
    return {
        "schemaVersion": "reml.stdlib-release-surface-baseline/1",
        "status": status,
        "frozenByWorkPackage": "P06-signature-type-closure" if p06_complete else "P03-product-projection",
        "amendedByWorkPackage": "P50-function-drift" if p50_tools_portable_test_fourth_amended or p50_tools_portable_test_sixth_amended or p50_tools_portable_test_third_amended or p50_tools_portable_test_second_amended or p50_tools_portable_test_first_amended or p50_time_portable_test_first_amended or p50_time_portable_test_third_amended or p50_time_portable_second_amended or p50_official_time_first_amended or p50_text_portable_test_eighth_amended or p50_text_portable_test_seventh_amended or p50_text_portable_test_sixth_amended or p50_text_portable_test_fifth_amended or p50_text_portable_test_fourth_amended or p50_text_portable_test_third_amended or p50_text_portable_test_second_amended or p50_text_portable_test_first_amended or p50_text_portable_third_amended or p50_text_portable_second_amended or p50_text_portable_first_amended or p50_official_text_first_amended or p50_testing_portable_second_amended or p50_testing_portable_first_amended or p50_system_process_fourth_amended or p50_system_process_third_amended or p50_system_cli_first_amended or p50_profile_service_second_amended or p50_profile_service_first_amended or p50_random_crypto_identity_third_amended or p50_random_crypto_identity_second_amended or p50_random_crypto_identity_first_amended or p50_parse_portable_first_amended or p50_portable_observe_first_amended or p50_official_observe_second_amended or p50_official_observe_first_amended or p50_portable_net_url_test_amended or p50_portable_net_first_amended or p50_official_net_third_amended or p50_official_net_second_amended or p50_official_net_first_amended or p50_portable_net_test_first_amended or p50_portable_math_test_second_amended or p50_portable_math_test_first_amended or p50_portable_math_third_amended or p50_portable_math_second_amended or p50_portable_math_first_amended or p50_official_math_first_amended or p50_profile_media_finish_amended or p50_profile_gui_media_second_amended or p50_profile_gpu_gui_first_amended or p50_official_locale_first_amended or p50_io_filesystem_fifth_amended or p50_io_filesystem_fourth_amended or p50_io_filesystem_third_amended or p50_io_filesystem_second_amended or p50_io_filesystem_first_amended or p50_interop_platform_second_amended or p50_interop_platform_first_amended or p50_errors_first_amended or p50_encoding_product_corrected or p50_official_encoding_first_amended or p50_official_encoding_second_amended or p50_official_encoding_third_amended or p50_portable_encoding_first_amended or p50_portable_encoding_second_amended or p50_portable_encoding_third_amended or p50_profile_host_first_amended or p50_official_db_first_amended or p50_concurrency_first_amended or p50_collections_first_amended or p50_collections_second_amended or p50_collections_third_amended else "P30-public-boundaries" if p30_system_cli_types_amended else "P13-existing-types" if p13_errors_amended or p13_collections_amended else "P12c-path-time-types" if p12c01_amended else "P12b-io-types" if p12b_amended else "P12a-platform-types" if p12a_amended else "P10b-tools-types" if p10b_amended else None,
        "refreezeRequiredAfter": None if p06_complete else "P06-signature-type-closure",
        "counts": {
            "candidateDecisionCount": len(ledger),
            "resolvedCanonicalLogicalCount": canonical["counts"]["total"],
            "resolvedFunctionCount": canonical["counts"]["functions"],
            "resolvedTypeCount": canonical["counts"]["types"],
            "resolvedConstructorCount": canonical["counts"]["constructors"],
            "publicCanonicalLogicalCount": summary["publicCanonicalLogicalCount"],
            "internalLogicalCount": summary["internalLogicalCount"],
            "runtimeProfileLogicalCount": runtime_profile["count"],
            "officialPackageLogicalCount": official_package["count"],
            "physicalSurfaceCount": len(edges),
            "physicalConstructorSurfaceCount": summary["physicalConstructorSurfaces"],
            "compatibilityForwarderCandidates": summary["compatibilityForwarderCandidates"],
            "resolvedFunctionSliceCount": resolved_slices["sliceCount"],
            "candidateFunctionCount": candidate_function_count,
            "candidateTypeCount": candidate_type_count,
            "candidateConstructorCount": candidate_constructor_count,
            "candidateFunctionSliceCount": len(candidate_slices),
            "packageRelocations": summary["packageRelocations"],
            "spellingMigrations": summary["spellingMigrations"],
        },
        "sources": [
            "compiler/contracts/data/stdlib/logical/canonical-logical-index.json",
            "compiler/contracts/data/stdlib/logical/projection-summary.json",
            "compiler/contracts/data/stdlib/logical/resolved-function-slices.json",
            f"{history}/data/implementation-ledger.json",
            f"{history}/data/logical-physical-edges.json",
        ],
        "postFreezeCorrections": ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.parse 2 runnerを既存ParseResult carrierへ接続し、6 parser namespace綴りを既存canonical ownerへ収束した",
            "judgment": f"{history}/documents/p50-parse-portable-std-multi-layer-gap-001-architecture-decision.md",
            "addedApiIds": [],
            "amendedApiIds": [
                "IAPI-EBCFF7A72B9C", "IAPI-53EAEB5BA375", "IAPI-8F19A0A3D474", "IAPI-A9FD38799540",
                "IAPI-7F5B3ADE9016", "IAPI-00AA00BDB9D1", "IAPI-E8E7D6271FBC", "IAPI-3E094D008173",
            ],
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 2},
        }] if p50_parse_portable_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.observability.log 8関数をpersistent builder、bounded FIFO、pre-retention redaction、finite flushへ収束し、4型・12 constructor closureを追補した",
            "judgment": f"{history}/documents/p50-observability-portable-std-multi-layer-gap-001-architecture-decision.md",
            "addedApiIds": [
                *[f"P50-portable-observe-type:{name}" for name in ("LogLevel", "LogEvent", "LogError", "LogValue")],
                *[f"P50-portable-observe-ctor:LogLevel:{name}" for name in ("Debug", "Info", "Warn", "Error")],
                *[f"P50-portable-observe-ctor:LogError:{name}" for name in (
                    "InvalidEvent", "InvalidField", "LimitExceeded", "SerializationFailed",
                    "Backpressure", "SinkFailed", "DeadlineExpired", "Internal",
                )],
            ],
            "amendedApiIds": [
                "IAPI-E9E84E8BCA48", "IAPI-88207DC19641", "IAPI-E5E91BD81E3B", "IAPI-5634F7999956",
                "IAPI-ECF9B42DB193", "IAPI-FBFBD26961EA", "IAPI-5C20C898811E", "IAPI-34AC782721F1",
            ],
            "countDelta": {"candidate": 16, "logical": 16, "functions": 0, "types": 4, "constructors": 12, "physical": 24},
        }] if p50_portable_observe_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.net address・naming・URL resolve 6関数の完全署名と5型closure、bounded resolver、target境界を追補した",
            "judgment": f"{history}/documents/p50-network-portable-std-multi-layer-gap-001-architecture-decision.md",
            "addedApiIds": [
                *[f"P50-portable-net-type:{name}" for name in (
                    "IpAddress", "SocketAddress", "AddressError", "ResolveOptions", "ResolveError",
                )],
            ],
            "amendedApiIds": [
                "IAPI-9A563B312E02", "IAPI-E76B7D78A8F7", "IAPI-FFAF3E5164B9",
                "IAPI-FA04437B2C4E", "IAPI-997C6CCB3291", "IAPI-9A2E0F77AC01",
            ],
            "countDelta": {"candidate": 5, "logical": 5, "functions": 0, "types": 5, "constructors": 0, "physical": 0},
        }] if p50_portable_net_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "official.net WebSocket 6関数を既存package artifactへ追加し、5型・2constructor closureとstate/limit/target境界を追補した",
            "judgment": f"{history}/documents/p50-network-official-package-multi-layer-gap-003-architecture-decision.md",
            "addedApiIds": [
                *[f"P50-official-net-type:official.net.websocket:{name}" for name in (
                    "WebSocketOptions", "WebSocket", "WebSocketError", "Message", "CloseCode",
                )],
                "P50-official-net-ctor:Message:Text",
                "P50-official-net-ctor:Message:Binary",
            ],
            "amendedApiIds": [
                "IAPI-79504925C169", "IAPI-03E59E734ADB", "IAPI-EAC7829135A2",
                "IAPI-924D6A4DF383", "IAPI-F486225663E2", "IAPI-C9ABFC7CE34F",
            ],
            "countDelta": {"candidate": 7, "logical": 7, "functions": 0, "types": 5, "constructors": 2, "physical": 0},
        }] if p50_official_net_third_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "official.net HTTP後半・TLS前半8関数を既存package artifactへ追加し、5型closureとresource/limit/target境界を追補した",
            "judgment": f"{history}/documents/p50-network-official-package-multi-layer-gap-002-architecture-decision.md",
            "addedApiIds": [
                *[f"P50-official-net-type:official.net.tls:{name}" for name in (
                    "TlsClientOptions", "TlsClient", "TlsStream", "TlsError", "CertificateInfo",
                )],
            ],
            "amendedApiIds": [
                "IAPI-0C36354B909D", "IAPI-DD9A7152F5E8", "IAPI-FE64B34347A7", "IAPI-FD6AD642A6EE",
                "IAPI-07B924F068F3", "IAPI-2D54083A16D0", "IAPI-B4B6E5801837", "IAPI-1C6F7D14BE4C",
            ],
            "countDelta": {"candidate": 5, "logical": 5, "functions": 0, "types": 5, "constructors": 0, "physical": 0},
        }] if p50_official_net_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "official.net HTTP第1波8関数を独立package artifactへ収束し、既存std.net ABI再利用と5型閉包を追補した",
            "judgment": f"{history}/documents/p50-network-official-package-multi-layer-gap-001-architecture-decision.md",
            "addedApiIds": [
                *[f"P50-official-net-type:official.net.http:{name}" for name in (
                    "Body", "BodyReader", "ClientOptions", "HeaderName", "RequestOptions",
                )],
            ],
            "amendedApiIds": [
                "IAPI-5C9499B70397", "IAPI-C9382D6CF202", "IAPI-432CF067EF32",
                "IAPI-C4E62B4F3243", "IAPI-2536811285E5", "IAPI-AF94F8F05859",
                "IAPI-CEBB8D85FFED", "IAPI-BEC23CB082E0",
            ],
            "countDelta": {"candidate": 5, "logical": 5, "functions": 0, "types": 5, "constructors": 0, "physical": 0},
        }] if p50_official_net_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.net test-first 2関数の既存実行ABI、effect、borrow/owned lifecycle、target境界を正準化した",
            "judgment": f"{history}/documents/p50-net-portable-std-test-only-001-architecture-decision.md",
            "addedApiIds": [],
            "amendedApiIds": ["IAPI-3B1BA073B320", "IAPI-27D59C8A54D0"],
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p50_portable_net_test_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.math test-second 2関数の既存実行ABI、数値境界、target境界を正準化した",
            "judgment": f"{history}/documents/p50-math-portable-std-test-only-002-architecture-decision.md",
            "addedApiIds": [],
            "amendedApiIds": ["IAPI-5569302A7370", "IAPI-AF9DBC56B76A"],
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p50_portable_math_test_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.math test-first 8関数の既存実行ABI、aggregate ownership、target境界を正準化した",
            "judgment": f"{history}/documents/p50-math-portable-std-test-only-001-architecture-decision.md",
            "addedApiIds": [],
            "amendedApiIds": [
                "IAPI-5782E94B07BE", "IAPI-265C95DF51EC",
                "IAPI-EB465FF592C3", "IAPI-82E842B9AB34",
                "IAPI-6A11B4481A5D", "IAPI-C2202CD10B8A",
                "IAPI-9AF57BF2DA24", "IAPI-B5B4E4DA4784",
            ],
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p50_portable_math_test_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.math第3波4関数のgeneric契約と5 concrete ABIを実装した",
            "judgment": f"{history}/documents/p50-math-portable-std-multi-layer-gap-003-architecture-decision.md",
            "addedApiIds": [],
            "amendedApiIds": [
                "IAPI-32A9A5C2BFD9", "IAPI-5DB62FFABF78",
                "IAPI-F8DD37AF498F", "IAPI-C93B9540E72F",
            ],
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 4},
        }] if p50_portable_math_third_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.math第2波8関数のgeneric契約を実装し、DomainErrorと3 constructorを追補した",
            "judgment": f"{history}/documents/p50-math-portable-std-multi-layer-gap-001-architecture-decision.md",
            "addedApiIds": [
                "P50-portable-math-type:DomainError",
                "P50-portable-math-ctor:DomainError:NonPositiveValue",
                "P50-portable-math-ctor:DomainError:InvalidBase",
                "P50-portable-math-ctor:DomainError:NonFinite",
            ],
            "amendedApiIds": [
                "IAPI-E72DA8F17477", "IAPI-41024BCB84EA", "IAPI-13866BBD0677",
                "IAPI-25ED4BF893A3", "IAPI-77038DEC4E3D", "IAPI-0DA54E429815",
                "IAPI-6461F0A52AFD", "IAPI-DAF5BB537919",
            ],
            "countDelta": {"candidate": 4, "logical": 4, "functions": 0, "types": 1, "constructors": 3, "physical": 12},
        }] if p50_portable_math_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.math 8関数のgeneric数値契約を維持し、3 closed sum型・10 constructorの公開論理閉包を追補した",
            "judgment": f"{history}/documents/p50-math-portable-std-multi-layer-gap-004-architecture-decision.md",
            "addedApiIds": [
                *[f"P50-portable-math-type:{name}" for name in (
                    "ArithmeticError", "NumericConversionError", "RoundingMode",
                )],
                *[f"P50-portable-math-ctor:ArithmeticError:{variant}" for variant in (
                    "DivisionByZero", "Overflow",
                )],
                *[f"P50-portable-math-ctor:NumericConversionError:{variant}" for variant in (
                    "NonFinite", "OutOfRange", "Inexact",
                )],
                *[f"P50-portable-math-ctor:RoundingMode:{variant}" for variant in (
                    "NearestEven", "HalfAwayFromZero", "TowardZero", "Floor", "Ceiling",
                )],
            ],
            "amendedApiIds": [
                "IAPI-0491FFD34A95", "IAPI-A34962EECBFA", "IAPI-E91C517D97C3",
                "IAPI-98CBB146E206", "IAPI-2CB53B5DD444", "IAPI-A9ECCB172D09",
                "IAPI-BAFE3AD732D3", "IAPI-ABAB49BEAC71",
            ],
            "countDelta": {"candidate": 13, "logical": 13, "functions": 0, "types": 3, "constructors": 10, "physical": 13},
        }] if p50_portable_math_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "official.math 7関数を独立package artifactへ収束し、8型・17 constructorの公開論理閉包を追補した",
            "judgment": f"{history}/documents/p50-math-official-package-multi-layer-gap-001-architecture-decision.md",
            "addedApiIds": [
                *[f"P50-official-math-type:{name}" for name in (
                    "Array", "ArrayView", "ShapeError", "StatsOptions",
                    "StatsError", "QuantileMethod", "Reducer", "VarianceOptions",
                )],
                *[f"P50-official-math-ctor:ShapeError:{variant}" for variant in (
                    "RankMismatch", "DimensionMismatch", "ElementCountMismatch", "LimitExceeded",
                )],
                *[f"P50-official-math-ctor:StatsError:{variant}" for variant in (
                    "EmptyInput", "InvalidProbability", "NonFiniteInput", "ZeroVariance",
                    "InsufficientData", "CallbackFailure", "LimitExceeded", "InvalidShape",
                )],
                *[f"P50-official-math-ctor:QuantileMethod:{variant}" for variant in (
                    "Lower", "Higher", "Nearest", "Midpoint", "Linear",
                )],
            ],
            "amendedApiIds": [
                "IAPI-D1AE1C0D0B45", "IAPI-A8037E401B62", "IAPI-6892F9179F5D",
                "IAPI-24DE2F811A7D", "IAPI-3598DEE20115", "IAPI-D8132295C82D",
                "IAPI-7A462A5661A2",
            ],
            "countDelta": {"candidate": 25, "logical": 25, "functions": 0, "types": 8, "constructors": 17, "physical": 0},
        }] if p50_official_math_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "profile.media.finishのconsuming最終drainとterminal cleanupを既存media artifactへ加算した",
            "judgment": f"{history}/documents/p50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-003-architecture-decision.md",
            "addedApiIds": [],
            "amendedApiIds": ["IAPI-F068B87DCBC7"],
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p50_profile_media_finish_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "profile.gui後半とprofile.media前半8関数をartifact境界へ収束し、11型・13 constructorの公開論理閉包を追補した",
            "judgment": f"{history}/documents/p50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-002-architecture-decision.md",
            "addedApiIds": [
                *[f"P50-profile-gui-type:{name}" for name in ("WindowOptions", "EventStream", "GuiEvent", "Notification")],
                *[f"P50-profile-media-type:{name}" for name in ("MediaFormat", "MediaDecoderInfo", "DecoderOptions", "MediaDecoder", "MediaError", "MediaErrorKind", "MediaFrame")],
                *[f"P50-profile-gui-ctor:GuiEvent:{variant}" for variant in ("Wake", "CloseRequested", "RedrawRequested")],
                *[f"P50-profile-media-ctor:MediaErrorKind:{variant}" for variant in ("ProviderMissing", "Unsupported", "Unavailable", "Denied", "InvalidFormat", "InvalidOptions", "InvalidInput", "LimitExceeded", "Closed", "ProviderFailure")],
            ],
            "amendedApiIds": [
                "IAPI-2936391AB095", "IAPI-5093D8660521", "IAPI-3AC77625FF6A",
                "IAPI-8B758C8955F2", "IAPI-225E75DB4F50", "IAPI-0602414B6816",
                "IAPI-5CDC1969D970", "IAPI-C0971218432F",
            ],
            "countDelta": {"candidate": 24, "logical": 24, "functions": 0, "types": 11, "constructors": 13, "physical": 0},
        }] if p50_profile_gui_media_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "profile.gpu/profile.gui 8関数を独立runtime-profile artifactへ実装し、14型・20 constructorの公開論理閉包を追補した",
            "judgment": f"{history}/documents/p50-localization-gui-media-gpu-runtime-profile-multi-layer-gap-001-architecture-decision.md",
            "addedApiIds": [
                *[f"P50-profile-gpu-type:{name}" for name in ("GpuDeviceInfo", "DeviceLimits", "CommandBuffer", "GpuDevice", "Submission", "GpuError", "GpuErrorKind")],
                *[f"P50-profile-gui-type:{name}" for name in ("ApplicationOptions", "Application", "Window", "Clipboard", "AccessibilityTree", "GuiError", "GuiErrorKind")],
                *[f"P50-profile-gpu-ctor:GpuErrorKind:{variant}" for variant in ("ProviderMissing", "Unsupported", "Unavailable", "Denied", "InvalidDescriptor", "InvalidLimits", "InvalidCommands", "Busy", "Timeout", "Closed", "ProviderFailure")],
                *[f"P50-profile-gui-ctor:GuiErrorKind:{variant}" for variant in ("ProviderMissing", "Unsupported", "Unavailable", "Denied", "InvalidOptions", "WrongThread", "Closed", "LimitExceeded", "ProviderFailure")],
            ],
            "amendedApiIds": [
                "IAPI-04F058DF2FD9", "IAPI-0BB35596AAF0", "IAPI-183C084EB305",
                "IAPI-1AC31CF60048", "IAPI-1ECE4C2945B3", "IAPI-47656D414498",
                "IAPI-881ADA43EB2C", "IAPI-C8E733584891",
            ],
            "countDelta": {"candidate": 34, "logical": 34, "functions": 0, "types": 14, "constructors": 20, "physical": 0},
        }] if p50_profile_gpu_gui_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "official.locale 7関数を独立package artifactへ実装し、9 package型・23 constructorとcore Ordering 4 surfaceの公開論理閉包を追補した",
            "judgment": f"{history}/documents/p50-localization-gui-media-gpu-official-package-multi-layer-gap-001-architecture-decision.md",
            "addedApiIds": [
                "P50-prelude-type:Ordering",
                *[f"P50-prelude-ctor:Ordering:{variant}" for variant in ("Less", "Equal", "Greater")],
                *[f"P50-official-locale-type:{name}" for name in (
                    "LocaleError", "LocaleErrorKind", "CollationOptions", "Collator",
                    "MessageCatalog", "MessageValue", "Decimal", "PluralKind", "PluralCategory",
                )],
                *[f"P50-official-locale-ctor:LocaleErrorKind:{variant}" for variant in (
                    "InvalidLocale", "UnsupportedLocale", "InvalidOptions", "MissingMessage",
                    "MissingArgument", "InvalidPattern", "InvalidDecimal", "LimitExceeded",
                    "ProviderUnavailable", "CapabilityDenied", "SystemLocaleUnavailable",
                )],
                *[f"P50-official-locale-ctor:MessageValue:{variant}" for variant in ("Text", "Integer", "Decimal", "Boolean")],
                *[f"P50-official-locale-ctor:PluralKind:{variant}" for variant in ("Cardinal", "Ordinal")],
                *[f"P50-official-locale-ctor:PluralCategory:{variant}" for variant in ("Zero", "One", "Two", "Few", "Many", "Other")],
            ],
            "amendedApiIds": [
                "IAPI-754DF0EFF56C", "IAPI-3BC7AAEFC3A1", "IAPI-44C588BCFA18",
                "IAPI-D79CE0364185", "IAPI-215A7E30902E", "IAPI-483892587006",
                "IAPI-BE267F73F24A",
            ],
            "countDelta": {"candidate": 36, "logical": 36, "functions": 0, "types": 10, "constructors": 26, "physical": 4},
        }] if p50_official_locale_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "std.interop.resourceのexclusive lifecycle 5関数、4参照型、1 constructorを物理surfaceへ追補した",
            "judgment": f"{history}/documents/p50-interop-platform-portable-std-multi-layer-gap-002-architecture-decision.md",
            "addedApiIds": [
                "P50-interop-platform-type:std.interop.c.memory:ForeignPtr",
                "P50-interop-platform-type:std.interop.resource:ResourceLimit",
                "P50-interop-platform-type:std.interop.resource:OwnershipTarget",
                "P50-interop-platform-type:std.interop.resource:TransferredHandle",
                "P50-interop-platform-ctor:OwnershipTarget:NativeHost",
            ],
            "amendedApiIds": [
                "IAPI-996C13C139E1", "IAPI-60539FAFCE87", "IAPI-B52FCBD7787F",
                "IAPI-FCD2A30EE731", "IAPI-70ED4859FB0E",
            ],
            "countDelta": {"candidate": 5, "logical": 5, "functions": 0, "types": 4, "constructors": 1, "physical": 10},
        }] if p50_interop_platform_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "高水準std.interop.ffi/resource 8関数の署名参照を閉じる8型1 constructorと物理surfaceを追補した",
            "judgment": f"{history}/documents/p50-interop-platform-portable-std-multi-layer-gap-003-architecture-decision.md",
            "addedApiIds": [
                *[f"P50-interop-platform-type:{namespace}:{name}" for namespace, name in (
                    ("std.interop.ffi", "DynamicLibrary"),
                    ("std.interop.ffi", "ForeignArena"),
                    ("std.interop.ffi", "ForeignFunction"),
                    ("std.interop.ffi", "ForeignLayout"),
                    ("std.interop.ffi", "ForeignValue"),
                    ("std.interop.ffi", "LibraryOptions"),
                    ("std.interop.resource", "BorrowedHandle"),
                    ("std.interop.resource", "OwnedHandle"),
                )],
                "P50-interop-platform-ctor:LibraryOptions:Local",
            ],
            "amendedApiIds": [
                "IAPI-5E8466381E9A", "IAPI-5791FD44AA02", "IAPI-9BE7E34E5D3A",
                "IAPI-6098D5792C3A", "IAPI-4FC84DA8A710", "IAPI-5D54DDB87405",
                "IAPI-FD0078EEDA1D", "IAPI-41B40FA00BD2",
            ],
            "countDelta": {"candidate": 9, "logical": 9, "functions": 0, "types": 8, "constructors": 1, "physical": 17},
        }] if p50_interop_platform_first_amended else []) + ([
            {
                "workPackage": "P10b-tools-types",
                "reason": "公開syntax関数の署名に現れるnamed type surfaceがP06 baselineから欠落していたため、既存関数を変更せず2型を追補した",
                "addedApiIds": ["P10B-tools-type:DeriveModel", "P10B-tools-type:LspCapabilities"],
                "countDelta": {"candidate": 2, "logical": 2, "types": 2, "physical": 2},
            },
        ] if p10b_amended else []) + ([
            {
                "workPackage": "P12a-platform-types",
                "reason": "ProcessErrorの公開recordが参照するProcessErrorKindと5 constructorが仕様・Rust実装に存在する一方でP06 baselineから欠落していたため、既存関数を変更せず追補した",
                "addedApiIds": [
                    "P12A-platform-type:ProcessErrorKind",
                    "P12A-platform-ctor:ProcessErrorKind:SpawnFailed",
                    "P12A-platform-ctor:ProcessErrorKind:PermissionDenied",
                    "P12A-platform-ctor:ProcessErrorKind:TimedOut",
                    "P12A-platform-ctor:ProcessErrorKind:TerminatedBySignal",
                    "P12A-platform-ctor:ProcessErrorKind:Unsupported",
                ],
                "countDelta": {"candidate": 6, "logical": 6, "types": 1, "constructors": 5, "physical": 6},
            },
            {
                "workPackage": "P12a-platform-types",
                "reason": "DaemonErrorとEnvErrorの公開recordが参照する2 error kindと9 constructorが仕様・Rust実装に存在する一方でP06 baselineから欠落していたため、既存関数を変更せず追補した",
                "addedApiIds": [
                    "P12A-platform-type:DaemonErrorKind",
                    "P12A-platform-ctor:DaemonErrorKind:Unsupported",
                    "P12A-platform-ctor:DaemonErrorKind:PermissionDenied",
                    "P12A-platform-ctor:DaemonErrorKind:InvalidConfig",
                    "P12A-platform-ctor:DaemonErrorKind:IoFailure",
                    "P12A-platform-type:EnvErrorKind",
                    "P12A-platform-ctor:EnvErrorKind:NotFound",
                    "P12A-platform-ctor:EnvErrorKind:PermissionDenied",
                    "P12A-platform-ctor:EnvErrorKind:InvalidEncoding",
                    "P12A-platform-ctor:EnvErrorKind:UnsupportedPlatform",
                    "P12A-platform-ctor:EnvErrorKind:IoFailure",
                ],
                "countDelta": {"candidate": 11, "logical": 11, "types": 2, "constructors": 9, "physical": 11},
            },
        ] if p12a_amended else []) + ([
            {
                "workPackage": "P12b-io-types",
                "reason": "FileOptionsとFileMetadataの公開recordが参照するPermissions型が仕様とruntime record graphに存在する一方でP06 baselineから欠落していたため、既存関数を変更せず追補した",
                "addedApiIds": ["P12B-io-type:Permissions"],
                "countDelta": {"candidate": 1, "logical": 1, "types": 1, "physical": 1},
            },
        ] if p12b_amended else []) + ([
            {
                "workPackage": "P12b-io-types",
                "reason": "IoErrorが参照するIoErrorKindと13 constructorの公開surfaceがP06 baselineから欠落し、LimitExceededとClosedを含む閉じた分類とruntime実装を同時に固定する必要があったため追補した",
                "addedApiIds": [
                    "P12B-io-type:IoErrorKind",
                    *[f"P12B-io-ctor:IoErrorKind:{variant}" for variant in [
                        "NotFound", "PermissionDenied", "ConnectionRefused", "InvalidInput",
                        "TimedOut", "WriteZero", "Interrupted", "UnexpectedEof", "OutOfMemory",
                        "LimitExceeded", "SecurityViolation", "UnsupportedPlatform", "Closed",
                    ]],
                ],
                "countDelta": {"candidate": 14, "logical": 14, "types": 1, "constructors": 13, "physical": 14},
            },
        ] if p12b03_amended else []) + ([
            {
                "workPackage": "P12c-path-time-types",
                "reason": "PathSecurityErrorが参照するPathSecurityErrorKindと5 constructorの公開surfaceがP06 baselineから欠落し、既存runtime分類とclosed sum契約を同時に固定する必要があったため追補した",
                "addedApiIds": [
                    "P12C-path-type:PathSecurityErrorKind",
                    *[f"P12C-path-ctor:PathSecurityErrorKind:{variant}" for variant in [
                        "InvalidInput", "SandboxViolation", "SymlinkViolation", "CapabilityDenied", "Io",
                    ]],
                ],
                "countDelta": {"candidate": 6, "logical": 6, "types": 1, "constructors": 5, "physical": 6},
            },
        ] if p12c01_amended else []) + ([
            {
                "workPackage": "P13-existing-types",
                "reason": "共有error recordと23 field Diagnosticが参照する14不足型、およびSeverity・DiagnosticDomainを含む41 constructorが既存closeから欠落し、仕様・contract・JSON wire shapeを同時に補正する必要があったため追補した",
                "addedApiIds": [
                    "P13-errors-type:MemoryErrorKind",
                    *[f"P13-errors-ctor:MemoryErrorKind:{variant}" for variant in [
                        "PermissionDenied", "InvalidArgument", "OutOfMemory", "AlignmentError",
                        "AlreadyExists", "NotFound", "Unsupported", "PolicyViolation",
                    ]],
                    "P13-errors-type:UnsafeErrorKind",
                    *[f"P13-errors-ctor:UnsafeErrorKind:{variant}" for variant in [
                        "NullPointer", "OutOfBounds", "InvalidAlignment", "UseAfterFree",
                        "DoubleFree", "MemoryLeak",
                    ]],
                    "P13-errors-type:CodeLocation",
                    "P13-errors-type:Uuid",
                    "P13-errors-type:SpanLabel",
                    "P13-errors-type:DiagnosticNote",
                    "P13-errors-type:StructuredHint",
                    "P13-errors-type:Location",
                    "P13-errors-type:TraceFrame",
                    "P13-errors-type:ExpectedToken",
                    "P13-errors-type:ExpectationSummary",
                    "P13-errors-type:SeverityHint",
                    *[f"P13-errors-ctor:SeverityHint:{variant}" for variant in [
                        "Rollback", "Retry", "Ignore", "Escalate",
                    ]],
                    "P13-errors-type:FixIt",
                    *[f"P13-errors-ctor:FixIt:{variant}" for variant in [
                        "Insert", "Replace", "Delete",
                    ]],
                    "P13-errors-type:Recoverability",
                    *[f"P13-errors-ctor:Recoverability:{variant}" for variant in [
                        "Recoverable", "Fatal",
                    ]],
                    *[f"P13-errors-ctor:Severity:{variant}" for variant in [
                        "Error", "Warning", "Info", "Hint",
                    ]],
                    *[f"P13-errors-ctor:DiagnosticDomain:{variant}" for variant in [
                        "Parser", "Effect", "Runtime", "Time", "Text", "Template", "Io",
                        "Path", "Net", "Config", "Data", "Type", "Target", "Bridge",
                    ]],
                ],
                "countDelta": {"candidate": 55, "logical": 55, "types": 14, "constructors": 41, "physical": 55},
            },
        ] if p13_errors_amended else []) + ([
            {
                "workPackage": "P13-existing-types",
                "reason": "collection pipelineの公開record・trait・closed sum再整形で、CollectErrorKindとGenerator依存3型、Collector制約が参照するIntoDiagnostic公開trait、およびTryCollectErrorを含む18 constructorが既存closeから欠落していたため追補した",
                "addedApiIds": [
                    "P13-collections-type:CollectErrorKind",
                    *[f"P13-collections-ctor:CollectErrorKind:{variant}" for variant in [
                        "OutOfMemory", "CapacityOverflow", "DuplicateKey", "InvalidEncoding",
                        "IteratorFailure", "UnstableOrder", "CapabilityDenied", "Custom",
                    ]],
                    "P13-collections-type:GeneratorState",
                    *[f"P13-collections-ctor:GeneratorState:{variant}" for variant in [
                        "Yielded", "Complete", "Failed",
                    ]],
                    "P13-collections-type:GeneratorError",
                    "P13-collections-type:GeneratorErrorKind",
                    *[f"P13-collections-ctor:GeneratorErrorKind:{variant}" for variant in [
                        "InvalidResume", "AlreadyCompleted", "RuntimeViolation", "UnsafeGeneratorState",
                    ]],
                    *[f"P13-collections-ctor:TryCollectError:{variant}" for variant in [
                        "Item", "Collector", "Iter",
                    ]],
                    "P13-errors-type:IntoDiagnostic",
                ],
                "countDelta": {"candidate": 23, "logical": 23, "types": 5, "constructors": 18, "physical": 23},
            },
            {
                "workPackage": "P13-existing-types",
                "reason": "Boxの実在しないstd.collections.ref配置とRust layout ownerを、仕様・frontend・native providerに一致するunqualified identityとnative carrier ownerへ補正した",
                "amendedApiIds": ["CURRENT-collections-type:Box"],
                "countDelta": {"candidate": 0, "logical": 0, "types": 0, "constructors": 0, "physical": 0},
            },
        ] if p13_collections_amended else []) + ([
            {
                "workPackage": "P13-existing-types",
                "reason": "NormalizationFormの大文字・bare・dot区切り互換綴り20面が独立constructor/tagとして重複していたため、4正準constructorの名称互換aliasへ縮約した",
                "amendedApiIds": ["CTOR-NFC", "CTOR-NFD", "CTOR-NFKC", "CTOR-NFKD"],
                "countDelta": {"candidate": 0, "logical": 0, "types": 0, "constructors": 0, "physical": -20},
            },
        ] if p13_text_amended else []) + ([
            {
                "workPackage": "P13-existing-types",
                "reason": "TextPatternの4重複物理綴りを2正準constructorのaliasへ縮約し、UnicodeErrorKindのruntime実在7 constructorを追補するとともにTextBuilder・UnicodeErrorの公開形状を再固定した",
                "addedApiIds": [
                    *[f"P13-text-ctor:UnicodeErrorKind:{variant}" for variant in [
                        "InvalidUtf8", "UnsupportedScalar", "UnsupportedLocale", "InvalidIdentifier",
                        "InvalidRange", "DecodeFailure", "EncodeFailure",
                    ]],
                ],
                "amendedApiIds": [
                    "CURRENT-text-type:TextBuilder", "CURRENT-text-type:TextPattern",
                    "CTOR-GraphemeSeq", "CURRENT-text-type:UnicodeError",
                    "CURRENT-text-type:UnicodeErrorKind",
                ],
                "countDelta": {"candidate": 7, "logical": 7, "types": 0, "constructors": 7, "physical": 3},
            },
        ] if p13_text_followup_amended else []) + ([
            {
                "workPackage": "P13-existing-types",
                "reason": "TimeError公開fieldの依存TimeErrorKindと4 constructorを追補し、TimeFormatの6互換表記を3正準constructorのaliasへ縮約した",
                "addedApiIds": ["P13-time-type:TimeErrorKind"] + [
                    f"P13-time-ctor:TimeErrorKind:{name}" for name in [
                        "SystemClockUnavailable", "InvalidTimezone", "TimeOverflow", "InvalidFormat"
                    ]
                ],
                "amendedApiIds": [f"CURRENT-time-type:{name}" for name in ["Duration", "TimeError", "TimeFormat", "Timezone"]],
                "countDelta": {"candidate": 5, "logical": 5, "types": 1, "constructors": 4, "physical": -1},
            },
        ] if p13_time_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "TextDecodeOptions公開fieldが参照するBomHandling/InvalidSequenceStrategyの欠落2型5 constructorをP13-009判断で追補した",
            "judgment": f"{history}/documents/p13-009-io-reopen-judgment.md",
            "addedApiIds": ["P13-io-type:BomHandling", "P13-io-type:InvalidSequenceStrategy"] +
                [f"P13-io-ctor:{owner}:{variant}" for owner, variants in {"BomHandling": ["Auto", "Require", "Ignore"], "InvalidSequenceStrategy": ["Error", "Replace"]}.items() for variant in variants],
            "amendedApiIds": [f"CURRENT-io-type:{name}" for name in ["Reader", "Writer", "BufferedReader", "TextDecodeOptions", "TextEncodeOptions"]],
            "countDelta": {"candidate": 7, "logical": 7, "types": 2, "constructors": 5, "physical": 7},
        }] if p13_io_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "PathErrorKindの6 constructorとPathStyleの3 constructorを追補し、PathError/PathStyleの公開形状をP13-010判断へ同期した",
            "judgment": f"{history}/documents/p13-010-path-reopen-judgment.md",
            "addedApiIds": ["P13-path-type:PathErrorKind"] +
                [f"P13-path-ctor:PathErrorKind:{variant}" for variant in ["Empty", "NullByte", "InvalidEncoding", "InvalidPattern", "UnsupportedPlatform", "Io"]] +
                [f"P13-path-ctor:PathStyle:{variant}" for variant in ["Native", "Posix", "Windows"]],
            "amendedApiIds": ["CURRENT-path-type:PathError", "CURRENT-path-type:PathStyle"],
            "countDelta": {"candidate": 10, "logical": 10, "types": 1, "constructors": 9, "physical": 10},
        }] if p13_path_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "NetErrorKindを仕様/runtimeの9分類へ正準化し、新規6 constructorを追補、旧7 constructorを互換lineageへ解決した",
            "judgment": f"{history}/documents/p13-011-net-reopen-judgment.md",
            "addedApiIds": [f"P13-net-ctor:NetErrorKind:{variant}" for variant in ["DnsFailure", "ConnectionRefused", "ConnectionReset", "NetworkUnreachable", "ProtocolViolation", "Unsupported"]],
            "amendedApiIds": [
                "CURRENT-net-type:NetErrorKind", "CTOR-NetErrorKind-Timeout", "CTOR-InvalidAddress", "CTOR-NetErrorKind-PermissionDenied",
                "CTOR-BindFailed", "CTOR-ConnectionClosed", "CTOR-ConnectionFailed", "CTOR-IoError", "CTOR-ListenFailed", "CTOR-NetErrorKind-TlsRequired", "CTOR-NetErrorKind-UnsupportedProtocol",
            ],
            "countDelta": {"candidate": 6, "logical": -1, "constructors": -1, "physical": -21},
        }] if p13_net_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "AsyncErrorとErrorPropagationPolicyの仕様shapeが参照する4型と12 constructorが公開surfaceから欠落していたため、payloadとownerを保つ署名型closureとして追補した",
            "judgment": f"{history}/documents/p13-014-concurrency-reference-type-judgment.md",
            "addedApiIds": [
                "P13-concurrency-type:AsyncErrorLink",
                "P13-concurrency-type:AsyncErrorOrigin",
                "P13-concurrency-type:RetryPolicy",
                "P13-concurrency-type:BackoffStrategy",
                *[f"P13-concurrency-ctor:AsyncErrorOrigin:{variant}" for variant in ["Task", "Channel", "Actor", "Scheduler", "Timer", "Capability", "Ffi", "Config", "External"]],
                *[f"P13-concurrency-ctor:BackoffStrategy:{variant}" for variant in ["Linear", "Exponential", "Custom"]],
            ],
            "amendedApiIds": [
                "CURRENT-concurrency-type:AsyncError",
                "CURRENT-concurrency-type:ErrorPropagationPolicy",
                "CTOR-ErrorPropagationPolicy-Isolate",
                "CTOR-ErrorPropagationPolicy-Retry",
            ],
            "countDelta": {"candidate": 16, "logical": 16, "types": 4, "constructors": 12, "physical": 16},
        }] if p13_concurrency_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "ExecutionStrategy::ParallelとResourceLimitError 5 variantが現行仕様に存在する一方で公開constructor surfaceから欠落していたため追補した",
            "judgment": f"{history}/documents/p13-015-concurrency-reopen-judgment.md",
            "addedApiIds": [
                "P13-concurrency-ctor:ExecutionStrategy:Parallel",
                *[f"P13-concurrency-ctor:ResourceLimitError:{variant}" for variant in ["ZeroOrNegative", "PercentageOutOfRange", "MissingBaseline", "ExceedsPhysicalMemory", "SchedulingOverflow"]],
            ],
            "amendedApiIds": ["CURRENT-concurrency-type:ExecutionStrategy", "CTOR-ExecutionStrategy-Streaming", "CURRENT-concurrency-type:ResourceLimitError"],
            "countDelta": {"candidate": 6, "logical": 6, "constructors": 6, "physical": 8},
        }] if p13_concurrency_plan_resource_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "SchedulingPolicy::Explicitを登録済みSchedulerHandle payloadへ同期し、raw Int SchedulerHandleをopaque runtime ownerへ正準化した",
            "judgment": f"{history}/documents/p13-016-concurrency-reopen-judgment.md",
            "addedApiIds": [],
            "amendedApiIds": ["CURRENT-concurrency-type:SchedulerHandle", "CURRENT-concurrency-type:SchedulingPolicy", "CTOR-Explicit"],
            "countDelta": {"candidate": 0, "logical": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p13_concurrency_task_scope_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "parse first 8型の構築権限・公開record・opaque ownerを正準化し、EmbeddedModeの3正準constructorと6互換表記をalias metadataへ統合した",
            "judgment": f"{history}/documents/p13-017-parse-reopen-judgment.md",
            "addedApiIds": [],
            "amendedApiIds": [
                "CURRENT-parse-type:BinaryUInt",
                "CURRENT-parse-type:CommentPair",
                "CURRENT-parse-type:ConfigTriviaProfile",
                "CURRENT-parse-type:Continuation",
                "CURRENT-parse-type:DemandHint",
                "CURRENT-parse-type:EmbeddedMode",
                "CURRENT-parse-type:EmbeddedNode",
                "CURRENT-parse-type:Feeder",
                "CTOR-EmbeddedMode-ParallelSafe",
                "CTOR-EmbeddedMode-SequentialOnly",
                "CTOR-EmbeddedMode-Exclusive",
            ],
            "countDelta": {"candidate": 0, "logical": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p13_parse_first_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "parse second 8型のinput view、profile、lexer carrier、diagnostic、Located公開shapeとowner/target境界を正準化した",
            "judgment": f"{history}/documents/p13-018-parse-reopen-judgment.md",
            "addedApiIds": [],
            "amendedApiIds": [
                "CURRENT-parse-type:IdentifierProfile",
                "CURRENT-parse-type:Input",
                "CURRENT-parse-type:InputPosition",
                "CURRENT-parse-type:LexDiagnostic",
                "CURRENT-parse-type:LexProfile",
                "CURRENT-parse-type:LexerOutput",
                "CURRENT-parse-type:LexerSpec",
                "CURRENT-parse-type:Located",
            ],
            "countDelta": {"candidate": 0, "logical": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p13_parse_second_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "parse third 8型のParser identity、result aggregate、diagnostic、profile、persistent builderの公開shapeとowner境界を正準化した",
            "judgment": f"{history}/documents/p13-019-parse-reopen-judgment.md",
            "addedApiIds": [],
            "amendedApiIds": [
                "CURRENT-parse-type:OpBuilder",
                "CURRENT-parse-type:ParseError",
                "CURRENT-parse-type:ParseFixIt",
                "CURRENT-parse-type:ParseResult",
                "CURRENT-parse-type:ParseResultWithRest",
                "CURRENT-parse-type:Parser",
                "CURRENT-parse-type:ParserId",
                "CURRENT-parse-type:ParserProfile",
            ],
            "countDelta": {"candidate": 0, "logical": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p13_parse_third_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "parse fourth 5型のReply payload constructor、opaque config/builder、readonly token viewの公開shapeと構築権限を正準化した",
            "judgment": f"{history}/documents/p13-020-parse-reopen-judgment.md",
            "addedApiIds": [
                "P13-parse-ctor:Reply:Ok",
                "P13-parse-ctor:Reply:Err",
            ],
            "amendedApiIds": [
                "CURRENT-parse-type:Reply",
                "CURRENT-parse-type:RunConfig",
                "CURRENT-parse-type:RunConfigBuilder",
                "CURRENT-parse-type:TokenView",
                "CURRENT-parse-type:TypedToken",
            ],
            "countDelta": {"candidate": 2, "logical": 2, "types": 0, "constructors": 2, "physical": 2},
        }] if p13_parse_fourth_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "encode first 8型の公開shapeを正準化し、そのrecord宣言が参照する4不足型とQualitySeverity 4 constructorを閉包追補した",
            "judgment": f"{history}/documents/p13-021-encode-reopen-judgment.md",
            "addedApiIds": [
                "P13-encode-type:DslCategory",
                "P13-encode-type:DslExportRef",
                "P13-encode-type:QualitySeverity",
                "P13-encode-type:QualityViolation",
                *[f"P13-encode-ctor:QualitySeverity:{variant}" for variant in ["Info", "Warning", "Error", "Critical"]],
            ],
            "amendedApiIds": [
                "CURRENT-encode-type:ChangeSet",
                "CURRENT-encode-type:ColumnStats",
                "CURRENT-encode-type:DataError",
                "CURRENT-encode-type:DataQualityRule",
                "CURRENT-encode-type:DslEntry",
                "CURRENT-encode-type:Field",
                "CURRENT-encode-type:FieldAttribute",
                "CURRENT-encode-type:FieldChange",
            ],
            "countDelta": {"candidate": 8, "logical": 8, "types": 4, "constructors": 4, "physical": 8},
        }] if p13_encode_first_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "SignalError公開fieldが参照するSignalErrorKindと5 constructorを追補し、Signal 4型のalias/record/nominal error shapeをP13-027判断へ同期した",
            "judgment": f"{history}/documents/p13-027-platform-reopen-judgment.md",
            "addedApiIds": [
                "P13-platform-type:SignalErrorKind",
                *[f"P13-platform-ctor:SignalErrorKind:{variant}" for variant in [
                    "Unsupported", "PermissionDenied", "TimedOut", "InvalidSignal", "RuntimeFailure",
                ]],
            ],
            "amendedApiIds": [
                "CURRENT-platform-type:Signal", "CURRENT-platform-type:SignalInfo",
                "CURRENT-platform-type:SignalDetail", "CURRENT-platform-type:SignalError",
            ],
            "countDelta": {"candidate": 6, "logical": 6, "types": 1, "constructors": 5, "physical": 6},
        }] if p13_platform_signal_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "AuditEventの公開15-case sumに必要な15 constructorとCapabilityRegistryの公開fieldが参照する15 opaque capability型を追補し、system capability/stage/auditのshapeとidentityをP13-028判断へ同期した",
            "judgment": f"{history}/documents/p13-028-system-reopen-judgment.md",
            "addedApiIds": [f"P13-system-ctor:AuditEvent:{variant}" for variant in [
                "PipelineStarted", "PipelineCompleted", "PipelineFailed", "CapabilityMismatch",
                "AsyncSupervisorRestarted", "AsyncSupervisorExhausted", "ConfigCompatChanged",
                "EnvMutation", "FiberSpawned", "FiberYielded", "FiberParked", "FiberWoken",
                "FiberCompleted", "FiberDropped", "Custom",
            ]] + [f"P13-system-type:{name}" for name in [
                "GcCapability", "IoCapability", "AsyncCapability", "FiberCapability",
                "ActorRuntimeCapability", "AuditCapability", "MetricsCapability", "PluginCapability",
                "SyscallCapability", "ProcessCapability", "MemoryCapability", "SignalCapability",
                "HardwareCapability", "RealTimeCapability", "SecurityCapability",
            ]],
            "amendedApiIds": [
                "CURRENT-system-type:CapabilityRegistry", "CURRENT-system-type:EffectTag",
                "CURRENT-system-type:SourceSpan", "CURRENT-system-type:Stage",
                "CURRENT-system-type:StageId", "CURRENT-system-type:AuditContext",
                "CURRENT-system-type:AuditEnvelope", "CURRENT-system-type:AuditEvent",
            ],
            "countDelta": {"candidate": 30, "logical": 30, "types": 15, "constructors": 15, "physical": 30},
        }] if p13_system_first_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "AuditPolicy/AuditSinkとconfig compatibility 6型の公開shapeを同期し、不足監査3型とclosed sum 21 constructorを追補した",
            "judgment": f"{history}/documents/p13-029-system-reopen-judgment.md",
            "addedApiIds": [f"P13-system-type:{name}" for name in ["AuditLevel", "AuditError", "AuditErrorKind"]] + [
                f"P13-system-ctor:{owner}:{variant}" for owner, variants in {
                    "AuditLevel": ["Off", "Error", "Warning", "Info", "Debug", "Trace"],
                    "AuditErrorKind": ["Transport", "Encoding", "PolicyViolation"],
                    "ConfigFormat": ["Json", "Toml"], "ConfigSource": ["Cli", "Env", "Manifest", "Default"],
                    "DuplicateKeyPolicy": ["Error", "LastWriteWins", "CollectAll"],
                    "KeyPolicy": ["Forbid", "AllowAlpha", "AllowAlphaNumeric"],
                }.items() for variant in variants
            ],
            "amendedApiIds": [f"CURRENT-system-type:{name}" for name in ["AuditPolicy", "AuditSink", "CompatibilityLayer", "ConfigCompatibility", "ConfigFormat", "ConfigSource", "DuplicateKeyPolicy", "KeyPolicy"]],
            "countDelta": {"candidate": 24, "logical": 24, "types": 3, "constructors": 21, "physical": 24},
        }] if p13_system_second_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "CapabilityErrorKind、CapabilityDescriptor、CapabilityProviderの3型と25 constructorを追補し、CLI/inspect/capability 8型の公開shapeとprovider境界をP13-031判断へ同期した",
            "judgment": f"{history}/documents/p13-031-system-reopen-judgment.md",
            "addedApiIds": ["P13-system-type:CapabilityErrorKind", "P13-system-type:CapabilityDescriptor", "P13-system-type:CapabilityProvider"] + [
                f"P13-system-ctor:CapabilityHandle:{variant}" for variant in [
                    "Gc", "Io", "Async", "Fiber", "Actor", "Audit", "Metrics", "Plugin",
                    "System", "Process", "Memory", "Signal", "Hardware", "RealTime", "Security",
                ]
            ] + [f"P13-system-ctor:CapabilityErrorKind:{variant}" for variant in [
                "NotFound", "AlreadyRegistered", "InvalidHandle", "SecurityViolation",
                "UnsafeViolation", "StageViolation",
            ]] + [f"P13-system-ctor:CapabilityProvider:{variant}" for variant in [
                "Core", "Plugin", "ExternalBridge", "RuntimeComponent",
            ]],
            "amendedApiIds": [f"CURRENT-system-type:{name}" for name in [
                "CliSpec", "CliValues", "ExecutionMetricsScope", "MetricsRegistry",
                "ResourceLimitDigest", "CapabilityError", "CapabilityHandle", "CapabilityId",
            ]],
            "countDelta": {"candidate": 28, "logical": 28, "types": 3, "constructors": 25, "physical": 28},
        }] if p13_system_fourth_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "RuntimeBridgeReloadSpec、RuntimeBridgeAuditSpec、RuntimeBridgeReloadHandleの3型とRuntimeBridgeError 8 constructorを追補し、Conductor/platform/plugin/runtime bridge 8型の公開shapeとprovider境界をP13-032判断へ同期した",
            "judgment": f"{history}/documents/p13-032-system-reopen-judgment.md",
            "addedApiIds": [f"P13-system-type:{name}" for name in [
                "RuntimeBridgeReloadSpec", "RuntimeBridgeAuditSpec", "RuntimeBridgeReloadHandle",
            ]] + [f"P13-system-ctor:RuntimeBridgeError:{variant}" for variant in [
                "RegistryUnavailable", "AlreadyRegistered", "NotFound", "CapabilityViolation",
                "TargetMismatch", "StageViolation", "ReloadUnsupported", "ReloadFailure",
            ]],
            "amendedApiIds": [f"CURRENT-system-type:{name}" for name in [
                "CapabilityRequirementSet", "CapabilityRequirement", "PlatformInfo",
                "PluginInvokeError", "RuntimeBridgeDescriptor", "RuntimeBridgeError",
                "RuntimeBridgeHandle", "RuntimeBridgeId",
            ]],
            "countDelta": {"candidate": 11, "logical": 11, "types": 3, "constructors": 8, "physical": 11},
        }] if p13_system_fifth_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "RuntimeCapabilityとTargetCapabilityをopen Str alias、StageRequirementをExact/AtLeastの2正準constructorへ固定し、runtime-only Alphaとtarget provider未接続境界をP13-033判断へ同期した",
            "judgment": f"{history}/documents/p13-033-system-reopen-judgment.md",
            "addedApiIds": [],
            "amendedApiIds": [
                "CURRENT-system-type:RuntimeCapability",
                "CURRENT-system-type:StageRequirement",
                "CURRENT-system-type:TargetCapability",
                "CTOR-Exact",
                "CTOR-AtLeast",
            ],
            "countDelta": {"candidate": 0, "logical": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p13_system_sixth_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "DB migration 4型をoperation-generated opaque foreign-ownerへ固定し、estimate_migration_costをResult envelopeへ補正した",
            "judgment": f"{history}/documents/p13-034-db-reopen-judgment.md",
            "addedApiIds": [],
            "amendedApiIds": [
                "CURRENT-db-type:BackupHandle",
                "CURRENT-db-type:MigrationCost",
                "CURRENT-db-type:MigrationError",
                "CURRENT-db-type:MigrationPlan",
                "IAPI-3260A3671735",
            ],
            "countDelta": {"candidate": 0, "logical": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p13_db_amended else []) + ([{
            "workPackage": "P13-existing-types",
            "reason": "Tools 8型の意味論、DslStageBounds参照型、ContextBridge::inherit、OutputFormat 3 constructor、DiagnosticSeverity 4 provider valueをP13-035判断へ同期した",
            "judgment": f"{history}/documents/p13-035-tools-reopen-judgment.md",
            "addedApiIds": [
                "P13-tools-type:DslStageBounds",
                "P13-tools-function:ContextBridge::inherit",
            ],
            "amendedApiIds": [f"CURRENT-tools-type:{name}" for name in [
                "ContextBridge", "DslExportSignature", "OutputFormat", "LspDiagnostic",
                "LspDiagnosticSeverity", "LspPosition", "LspRange", "LspServer",
            ]] + ["CTOR-Json", "CTOR-Markdown", "CTOR-Human"] + [
                "IAPI-90484F881D78", "IAPI-2BB2970CCD7A",
                "IAPI-EEE3613899E1", "IAPI-D45CA72878EB",
            ],
            "countDelta": {"candidate": 2, "logical": 2, "types": 1, "functions": 1, "constructors": 0, "physical": 2},
        }] if p13_tools_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "P50 collections先頭sliceの8関数を承認済み正準署名へ再投影し、list.insertが参照するBoundsError、BoundsErrorKind、3 constructorのnamed-type closureを追補した",
            "judgment": f"{history}/documents/p50-collections-portable-std-multi-layer-gap-001-first-judgment.md",
            "addedApiIds": [
                "P50-collections-type:BoundsError",
                "P50-collections-type:BoundsErrorKind",
                "P50-collections-ctor:BoundsErrorKind:NegativeIndex",
                "P50-collections-ctor:BoundsErrorKind:IndexOutOfBounds",
                "P50-collections-ctor:BoundsErrorKind:InvalidRange",
            ],
            "amendedApiIds": [
                "IAPI-AA3C079BBCAB",
                "IAPI-4D889580A65D",
                "IAPI-A5C92F5E8EC2",
                "IAPI-DD67A38C9697",
                "IAPI-E10A09FA825A",
                "IAPI-4406BA7BB414",
                "IAPI-1F8B2BBF2B3A",
                "IAPI-F4AF903A928C",
            ],
            "countDelta": {"candidate": 5, "logical": 5, "functions": 0, "types": 2, "constructors": 3, "physical": 13},
        }] if p50_collections_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "P50 collections第2 sliceのList/Map 8関数を承認済み正準署名へ再投影し、既存persistent carrierへ接続する物理surfaceを追補した",
            "judgment": f"{history}/documents/p50-collections-portable-std-multi-layer-gap-002-first-judgment.md",
            "amendedApiIds": [
                "IAPI-5978DBC7D957",
                "IAPI-0FDCDADE6E37",
                "IAPI-1FD4E7703E28",
                "IAPI-DA8AC3C32B80",
                "IAPI-608712500884",
                "IAPI-1A909C2F550A",
                "IAPI-C48FB764C0A8",
                "IAPI-53FD1F484838",
            ],
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 8},
        }] if p50_collections_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "P50 collections第3 sliceのSet/Vec 4関数をOrd永続演算、可変owner移送、Int/CollectError容量境界へ再投影し、物理surfaceを追補した",
            "judgment": f"{history}/documents/p50-collections-portable-std-multi-layer-gap-003-first-judgment.md",
            "amendedApiIds": [
                "IAPI-753EA9CBAEA2",
                "IAPI-21F4D2B291B0",
                "IAPI-AB3F1CE97222",
                "IAPI-68476FB31259",
            ],
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 4},
        }] if p50_collections_third_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "P50 concurrency先頭sliceのatomic/channel 8関数を正準署名へ再投影し、Atomic/MemoryOrder、endpoint alias、cancellation/errorを含む7型5 constructorのnamed-type closureと物理surfaceを追補した",
            "judgment": f"{history}/documents/p50-concurrency-portable-std-multi-layer-gap-001-first-judgment.md",
            "addedApiIds": [
                "P50-concurrency-type:Atomic",
                "P50-concurrency-type:MemoryOrder",
                "P50-concurrency-type:Sender",
                "P50-concurrency-type:Receiver",
                "P50-concurrency-type:Cancellation",
                "P50-concurrency-type:ReceiveError",
                "P50-concurrency-type:SendError",
                *[f"P50-concurrency-ctor:MemoryOrder:{variant}" for variant in [
                    "Relaxed", "Acquire", "Release", "AcqRel", "SeqCst",
                ]],
            ],
            "amendedApiIds": [
                "IAPI-247A62578990", "IAPI-06D6214F5365",
                "IAPI-ED39455DFECC", "IAPI-2151B5504F1F",
                "IAPI-E3FFEFEC51CB", "IAPI-4E53DCFFA921",
                "IAPI-FE14E8FDFF37", "IAPI-460CA10C017E",
            ],
            "countDelta": {"candidate": 12, "logical": 12, "functions": 0, "types": 7, "constructors": 5, "physical": 20},
        }] if p50_concurrency_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "P50 concurrency第2 sliceのtry channel/stream 8関数を正準署名へ再投影し、5型2 constructorと物理surfaceを追補した",
            "judgment": f"{history}/documents/p50-concurrency-portable-std-multi-layer-gap-002-first-judgment.md",
            "addedApiIds": [
                "P50-concurrency-type:TryReceiveError",
                "P50-concurrency-type:TrySendError",
                "P50-concurrency-type:StreamError",
                "P50-concurrency-type:StreamOrdering",
                "P50-concurrency-type:CancelReason",
                "P50-concurrency-ctor:StreamOrdering:Preserve",
                "P50-concurrency-ctor:StreamOrdering:Unordered",
            ],
            "amendedApiIds": [
                "IAPI-507E969C7D50", "IAPI-761D932DEFC9",
                "IAPI-1F4B9E645047", "IAPI-61A86EE628F6",
                "IAPI-2F7C92D1C788", "IAPI-9A823D22004A",
                "IAPI-FA8FFC57647F", "IAPI-56D23AF5D7ED",
            ],
            "countDelta": {"candidate": 7, "logical": 7, "functions": 0, "types": 5, "constructors": 2, "physical": 15},
        }] if p50_concurrency_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "P50 concurrency第3 sliceのstream/sync 8関数を正準署名へ再投影し、guard/permit/deadlineを含む10型と物理surfaceを追補した",
            "judgment": f"{history}/documents/p50-concurrency-portable-std-multi-layer-gap-005-first-judgment.md",
            "addedApiIds": [
                "P50-concurrency-type:Semaphore", "P50-concurrency-type:Deadline",
                "P50-concurrency-type:Permit", "P50-concurrency-type:LockError",
                "P50-concurrency-type:Barrier", "P50-concurrency-type:Mutex",
                "P50-concurrency-type:MutexGuard", "P50-concurrency-type:Once",
                "P50-concurrency-type:RwLock", "P50-concurrency-type:ReadGuard",
            ],
            "amendedApiIds": [
                "IAPI-10F410E356B7", "IAPI-299D1A6DB525",
                "IAPI-6C00574B4658", "IAPI-E075006BFFDC",
                "IAPI-2AA6184AAB3B", "IAPI-6CBD117F1D8C",
                "IAPI-5899478917B7", "IAPI-48CFC375028A",
            ],
            "countDelta": {"candidate": 10, "logical": 10, "functions": 0, "types": 10, "constructors": 0, "physical": 18},
        }] if p50_concurrency_third_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "reml-official-db先頭8関数が参照する16 package型・traitを公開論理閉包として追補し、core std非混入を維持した",
            "judgment": f"{history}/documents/p50-database-official-package-multi-layer-gap-001-first-judgment.md",
            "addedApiIds": [f"P50-official-db-type:{name}" for name in [
                "Connection", "ConnectOptions", "DbEncode", "DbError", "DbHealth",
                "DbResource", "MigrationError", "MigrationPlan", "MigrationReport",
                "Parameter", "Pool", "PooledConnection", "PoolOptions", "RowStream",
                "SecretText", "Statement",
            ]],
            "amendedApiIds": [
                "IAPI-1056978BE56E", "IAPI-0AD2D7EBB2DF",
                "IAPI-1EEC3DD1577C", "IAPI-4B61443E600E",
                "IAPI-CE4041C16203", "IAPI-D2E125C54235",
                "IAPI-B19E9138D335", "IAPI-3AA94C860139",
            ],
            "countDelta": {"candidate": 16, "logical": 16, "functions": 0, "types": 16, "constructors": 0, "physical": 0},
        }] if p50_official_db_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "P50 embedded-host先頭8関数をartifact-gated runtime profileへ実装し、公開署名を閉じる8型11 constructorを追補した",
            "judgment": f"{history}/documents/p50-embedded-host-runtime-profile-multi-layer-gap-001-first-judgment.md",
            "addedApiIds": [
                *[f"P50-profile-host-type:{name}" for name in [
                    "CapabilityManifest", "Host", "CapabilityGrant", "EventLoop",
                    "CapabilityStatus", "HostErrorKind", "HostError", "EventLoopOptions",
                ]],
                *[f"P50-profile-host-ctor:CapabilityStatus:{variant}" for variant in [
                    "Granted", "Denied", "Unsupported", "Unavailable",
                ]],
                *[f"P50-profile-host-ctor:HostErrorKind:{variant}" for variant in [
                    "Denied", "Unsupported", "Unavailable", "QuotaExceeded", "Timeout",
                    "HostFailure", "CleanupFailed",
                ]],
            ],
            "amendedApiIds": [
                "IAPI-78A4B065BE35", "IAPI-52E56F4E0005", "IAPI-FFA322B61C42",
                "IAPI-A85AE08A7E8A", "IAPI-E03059AC9F57", "IAPI-980B26170CF1",
                "IAPI-252B08D24FF1", "IAPI-BB9F9C2B32CA",
            ],
            "countDelta": {"candidate": 19, "logical": 19, "functions": 0, "types": 8, "constructors": 11, "physical": 0},
        }] if p50_profile_host_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "P50 encode第3 sliceのschema diff/infer/map/stats 8関数を正準署名へ再投影し、FieldMappingとMappingErrorの2型および物理surfaceを追補した",
            "judgment": f"{history}/documents/p50-encode-portable-std-test-only-003-first-judgment.md",
            "addedApiIds": [
                "P50-encode-type:FieldMapping",
                "P50-encode-type:MappingError",
            ],
            "amendedApiIds": [
                "IAPI-D8291518FF32", "IAPI-2015B33A2459", "IAPI-41BB05490415",
                "IAPI-8CD035D44139", "IAPI-3643667D4BC1", "IAPI-DBBD2BC03175",
                "IAPI-F58268CE166C", "IAPI-7219C8B9038C",
            ],
            "countDelta": {"candidate": 2, "logical": 2, "functions": 0, "types": 2, "constructors": 0, "physical": 2},
        }] if p50_encode_third_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "P50 encode第4 sliceのschema build/patch/set/transform/stats 8関数を正準署名へ再投影し、TransformError型および物理surfaceを追補した",
            "judgment": f"{history}/documents/p50-encode-portable-std-test-only-004-first-judgment.md",
            "addedApiIds": ["P50-encode-type:TransformError"],
            "amendedApiIds": [
                "IAPI-8F282DC85EFA", "IAPI-852D859275BB", "IAPI-A50979E441F8",
                "IAPI-0F6CEB5C8011", "IAPI-6A50B0F8F192", "IAPI-AC732870B00B",
                "IAPI-A4698E1F7410", "IAPI-79D7C682D7A4",
            ],
            "countDelta": {"candidate": 1, "logical": 1, "functions": 0, "types": 1, "constructors": 0, "physical": 1},
        }] if p50_encode_fourth_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "P50 encode第5 sliceのvalidate_data_qualityをgeneric callback ABI、pure aggregation、owned QualityReport lifecycleへ正準化した",
            "judgment": f"{history}/documents/p50-encode-portable-std-test-only-005-first-judgment.md",
            "addedApiIds": [],
            "amendedApiIds": ["IAPI-8543A0E7C7E1"],
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p50_encode_fifth_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "official archive 7関数とMIME finishを二つの独立package artifactへ実装し、13 package型の公開論理閉包を追補した",
            "judgment": f"{history}/documents/p50-encoding-official-package-multi-layer-gap-001-first-judgment.md",
            "addedApiIds": [
                *[f"P50-official-encoding-type:official.archive:{name}" for name in [
                    "ArchiveError", "ArchiveFormat", "ArchiveLimits", "ArchiveReader",
                    "ArchiveEntry", "ArchiveEntryInfo", "Compression", "CompressionReport",
                    "CreateOptions", "ExtractPolicy", "ExtractReport",
                ]],
                "P50-official-encoding-type:official.encode:MimeError",
                "P50-official-encoding-type:official.encode:MultipartWriter",
            ],
            "amendedApiIds": [
                "IAPI-D77E5F32D6D1", "IAPI-3EFC984502DF", "IAPI-5496B2A495A0",
                "IAPI-64702913945B", "IAPI-8B09EA3BE8BB", "IAPI-C15E2C755BF5",
                "IAPI-DAE185BC42D7", "IAPI-7F0DF47A4EC8",
            ],
            "countDelta": {"candidate": 13, "logical": 13, "functions": 0, "types": 13, "constructors": 0, "physical": 0},
        }] if p50_official_encoding_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "official MIMEのmedia type正準化とbounded multipart read/write 6関数をpackage artifactへ実装し、6 package型の公開論理閉包を追補した",
            "judgment": f"{history}/documents/p50-encoding-official-package-multi-layer-gap-002-first-judgment.md",
            "addedApiIds": [
                f"P50-official-encoding-type:official.encode:{name}" for name in [
                    "Boundary", "MediaType", "MimePart", "MimePartReader",
                    "MultipartLimits", "MultipartReader",
                ]
            ],
            "amendedApiIds": [
                "IAPI-AC966C22FD67", "IAPI-EAF617E7E6BC", "IAPI-87764B6200EE",
                "IAPI-E24CB3041235", "IAPI-D87FCF1E94A6", "IAPI-F81CEB6EBA98",
            ],
            "countDelta": {"candidate": 6, "logical": 6, "functions": 0, "types": 6, "constructors": 0, "physical": 0},
        }] if p50_official_encoding_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "official TOMLのtyped decode/encode 2関数をpackage artifactへ実装し、2 traitとbounded option recordの公開論理閉包を追補した",
            "judgment": f"{history}/documents/p50-encoding-official-package-multi-layer-gap-003-first-judgment.md",
            "addedApiIds": [
                f"P50-official-encoding-type:official.encode:{name}" for name in [
                    "TomlDecode", "TomlEncode", "TomlOptions",
                ]
            ],
            "amendedApiIds": ["IAPI-DA3224FC8D9E", "IAPI-7EC1BE7BE20C"],
            "countDelta": {"candidate": 3, "logical": 3, "functions": 0, "types": 3, "constructors": 0, "physical": 0},
        }] if p50_official_encoding_third_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable stdのbase64、typed binary pilot、stateful CSV 6関数を実装し、8型2 constructorと物理surfaceを追補した",
            "judgment": f"{history}/documents/p50-encoding-portable-std-multi-layer-gap-001-first-judgment.md",
            "addedApiIds": [
                *[f"P50-encoding-type:{name}" for name in [
                    "Base64Options", "BinaryDecode", "BinaryEncode", "CsvOptions",
                    "CsvReader", "DecodeError", "EncodeError", "Endian",
                ]],
                "P50-encoding-ctor:Endian:Big",
                "P50-encoding-ctor:Endian:Little",
            ],
            "amendedApiIds": [
                "IAPI-118E9F63F532", "IAPI-115F9FF9898A", "IAPI-BF84FC1E58F0",
                "IAPI-0688EBB63A21", "IAPI-C73DF45AE218", "IAPI-4A63C5516D0D",
            ],
            "countDelta": {"candidate": 10, "logical": 10, "functions": 0, "types": 8, "constructors": 2, "physical": 16},
        }] if p50_portable_encoding_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable stdのCSV writer、hex codec、typed JSON adapter 6関数を実装し、6型2 constructorと物理surfaceを追補した",
            "judgment": f"{history}/documents/p50-encoding-portable-std-multi-layer-gap-003-first-judgment.md",
            "addedApiIds": [
                *[f"P50-encoding-type:{name}" for name in [
                    "LetterCase", "JsonDecode", "JsonDecodeOptions", "JsonDecoder",
                    "JsonEncode", "JsonWriteOptions",
                ]],
                "P50-encoding-ctor:LetterCase:Lower",
                "P50-encoding-ctor:LetterCase:Upper",
            ],
            "amendedApiIds": [
                "IAPI-BC4012F38E77", "IAPI-CE1DDCCCA3DB", "IAPI-D721B586AF05",
                "IAPI-E244AC4F41E5", "IAPI-D905BF50B8C9", "IAPI-FC23B33D5BDF",
            ],
            "countDelta": {"candidate": 8, "logical": 8, "functions": 0, "types": 6, "constructors": 2, "physical": 14},
        }] if p50_portable_encoding_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable stdのJSON encoder、parse、stream read/write 4関数を実装し、JsonEncoderとJsonLimitsの公開論理閉包を追補した",
            "judgment": f"{history}/documents/p50-encoding-portable-std-multi-layer-gap-005-first-judgment.md",
            "addedApiIds": [
                "P50-encoding-type:JsonEncoder",
                "P50-encoding-type:JsonLimits",
            ],
            "amendedApiIds": [
                "IAPI-F5F5297CC9D7", "IAPI-68BEAFA8896B",
                "IAPI-156295059BDC", "IAPI-A4813A1C6B43",
            ],
            "countDelta": {"candidate": 2, "logical": 2, "functions": 0, "types": 2, "constructors": 0, "physical": 6},
        }] if p50_portable_encoding_third_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std errors 8関数の署名参照を閉じる7型12 constructorと物理surfaceを追補した",
            "judgment": f"{history}/documents/p50-errors-portable-std-multi-layer-gap-001-first-judgment.md",
            "addedApiIds": [
                *[f"P50-errors-type:{name}" for name in [
                    "AvailabilityError", "CapabilityInfo", "DenialReason", "ProfileId",
                    "UnavailableReason", "RedactionPolicy", "DiagnosticStyle",
                ]],
                *[
                    f"P50-errors-ctor:{owner}:{variant}"
                    for owner, variants in {
                        "DenialReason": ["MissingGrant", "PolicyDenied", "StageMismatch"],
                        "UnavailableReason": ["ProviderMissing", "FeatureDisabled", "TemporarilyUnavailable"],
                        "RedactionPolicy": ["None", "Secrets", "Strict"],
                        "DiagnosticStyle": ["Human", "Compact", "Json"],
                    }.items()
                    for variant in variants
                ],
            ],
            "amendedApiIds": [
                "IAPI-91517CA05597", "IAPI-3A621A123922", "IAPI-A82A55CCD335",
                "IAPI-1D2518FFFF32", "IAPI-903F828942DB", "IAPI-7EBE583636D2",
                "IAPI-7BE11EAC4674", "IAPI-0A13113A7CC3",
            ],
            "countDelta": {"candidate": 19, "logical": 19, "functions": 0, "types": 7, "constructors": 12, "physical": 27},
        }] if p50_errors_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "official.encode.toml 2関数の誤ったportable-std分類をreml-official-encode packageへ修正した",
            "judgment": f"{history}/documents/p50-encoding-portable-std-multi-layer-gap-003-first-judgment.md",
            "addedApiIds": [],
            "amendedApiIds": ["IAPI-DA3224FC8D9E", "IAPI-7EC1BE7BE20C"],
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 0},
            "productDelta": {"portable-std": -2, "official-package": 2},
        }] if p50_encoding_product_corrected else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "std.crypto.digest 7関数とstd.identity.uuid.formatの完全契約、7公開型、11 constructor、8 physical ABIを追加した",
            "judgment": f"{history}/documents/p50-random-crypto-identity-portable-std-multi-layer-gap-001-first-judgment.md",
            "addedApiIds": [
                *[row["api_id"] for row in post_freeze_decisions if row.get("compatibility_status") == "post-freeze-reference-type-closure-p50-random-crypto-identity-001"],
            ],
            "amendedApiIds": [
                "IAPI-CDCACFEF0648", "IAPI-3CC3B4A819EE", "IAPI-F0360A941902", "IAPI-0D955069A838",
                "IAPI-33CF2B77C9CE", "IAPI-EE82213AFF18", "IAPI-6B929974FE33", "IAPI-848BA7532F82",
            ],
            "countDelta": {"candidate": 18, "logical": 18, "functions": 0, "types": 7, "constructors": 11, "physical": 26},
        }] if p50_random_crypto_identity_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "UUID生成/変換5関数とdeterministic random 3関数の完全契約、5公開型、13 constructor、8 physical ABIを追加した",
            "judgment": f"{history}/documents/p50-random-crypto-identity-portable-std-multi-layer-gap-002-first-judgment.md",
            "addedApiIds": [
                *[row["api_id"] for row in post_freeze_decisions if row.get("compatibility_status") == "post-freeze-reference-type-closure-p50-random-crypto-identity-002"],
            ],
            "amendedApiIds": [
                "IAPI-7297F890C712", "IAPI-3E395307C9B8", "IAPI-4E15503DA7C8", "IAPI-FB4FB7D46292",
                "IAPI-5C7D01417DB2", "IAPI-AE188D04D64C", "IAPI-CAFA9484C492", "IAPI-294C1A5F83FA",
            ],
            "countDelta": {"candidate": 18, "logical": 18, "functions": 0, "types": 5, "constructors": 13, "physical": 26},
        }] if p50_random_crypto_identity_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "random sample/shuffle/seed/splitとsecure bytes/token 6関数の完全契約、4公開型、7 constructor、6 physical ABIを追加した",
            "judgment": f"{history}/documents/p50-random-crypto-identity-portable-std-multi-layer-gap-003-first-judgment.md",
            "addedApiIds": [
                *[row["api_id"] for row in post_freeze_decisions if row.get("compatibility_status") == "post-freeze-reference-type-closure-p50-random-crypto-identity-003"],
            ],
            "amendedApiIds": [
                "IAPI-B04CF78684DD", "IAPI-00C14A1A94D8", "IAPI-470F14B173E0",
                "IAPI-3A147A168320", "IAPI-F98BE6E6E7F4", "IAPI-DFB2C096A938",
            ],
            "countDelta": {"candidate": 11, "logical": 11, "functions": 0, "types": 4, "constructors": 7, "physical": 17},
        }] if p50_random_crypto_identity_third_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "profile.service HTTP 8関数を独立runtime-profile artifact、7公開型、9 constructor、8 versioned ABIへ収束した",
            "judgment": f"{history}/documents/p50-service-lifecycle-runtime-profile-multi-layer-gap-001-architecture-decision.md",
            "addedApiIds": [
                *[row["api_id"] for row in post_freeze_decisions if row.get("compatibility_status") == "post-freeze-runtime-profile-type-closure-p50-service-001"],
            ],
            "amendedApiIds": [
                "IAPI-737BA2516B83", "IAPI-B472F6DD4118", "IAPI-6A5C4724EED0", "IAPI-D2252F1B2BB4",
                "IAPI-273946802B33", "IAPI-3DC53B617DAD", "IAPI-69342B5418D9", "IAPI-4E199C9234D8",
            ],
            "countDelta": {"candidate": 16, "logical": 16, "functions": 0, "types": 7, "constructors": 9, "physical": 24},
        }] if p50_profile_service_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "profile.service lifecycle/supervisor前半8関数を14公開型、23 constructor、8 versioned ABI、単調shutdown状態機械へ収束した",
            "judgment": f"{history}/documents/p50-service-lifecycle-runtime-profile-multi-layer-gap-002-architecture-decision.md",
            "addedApiIds": [
                *[row["api_id"] for row in post_freeze_decisions if row.get("compatibility_status") == "post-freeze-runtime-profile-type-closure-p50-service-002"],
            ],
            "amendedApiIds": [
                "IAPI-0B8876E3B060", "IAPI-3A685B812F42", "IAPI-2A613DDD1B1D", "IAPI-7E172A8B7570",
                "IAPI-DC2A97C02A45", "IAPI-22CE570CC394", "IAPI-3C8319A9AECF", "IAPI-8D6AE37D0684",
            ],
            "countDelta": {"candidate": 37, "logical": 37, "functions": 0, "types": 14, "constructors": 23, "physical": 45},
        }] if p50_profile_service_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "std.system.cliの公開署名が参照するExitCodeとValueDecoderを正準論理・物理surfaceへ追補した",
            "judgment": f"{history}/documents/p50-system-process-cli-portable-std-multi-layer-gap-001-architecture-decision.md",
            "addedApiIds": [
                "P50-system-cli-type:ExitCode",
                "P50-system-cli-type:ValueDecoder",
            ],
            "amendedApiIds": [
                "IAPI-79217944A08E", "IAPI-A43ABE8A1C5C", "IAPI-CD4D9AB1C48C", "IAPI-3D740D76C3BD",
                "IAPI-BE8F660BF2A4", "IAPI-BAE6A76B4059", "IAPI-8EF2513948D1", "IAPI-84734B49BB06",
            ],
            "countDelta": {"candidate": 2, "logical": 2, "functions": 0, "types": 2, "constructors": 0, "physical": 2},
        }] if p50_system_cli_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "std.system.processの8関数を4参照型、既存platform identity、persistent Command builder、bounded output、unique Child lifecycleへ収束した",
            "judgment": f"{history}/data/p50-system-process-cli-portable-std-multi-layer-gap-003-architecture-decision.json",
            "addedApiIds": [
                "P50-system-process-type:Child",
                "P50-system-process-type:OutputOptions",
                "P50-system-process-type:ProcessOutput",
                "P50-system-process-type:StdioOptions",
            ],
            "amendedApiIds": [
                "CURRENT-platform-type:Command",
                "IAPI-446804AB964E", "IAPI-38C7C5C071A4", "IAPI-A601E7AF1D0A", "IAPI-09CDD67D8229",
                "IAPI-6041A16D7F29", "IAPI-580C0D3416B2", "IAPI-670D8C56A41A", "IAPI-E575C4D283FB",
            ],
            "countDelta": {"candidate": 4, "logical": 4, "functions": 0, "types": 4, "constructors": 0, "physical": 12},
        }] if p50_system_process_third_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "std.system.process待機とstd.system.terminalの5関数を3参照型、3 constructor、Child状態機械、echo復元契約へ収束した",
            "judgment": f"{history}/data/p50-system-process-cli-portable-std-multi-layer-gap-004-architecture-decision.json",
            "addedApiIds": [
                "P50-system-terminal-type:StandardStream",
                "P50-system-terminal-type:TerminalError",
                "P50-system-terminal-type:TerminalSize",
                "P50-system-terminal-ctor:StandardStream:Stdin",
                "P50-system-terminal-ctor:StandardStream:Stdout",
                "P50-system-terminal-ctor:StandardStream:Stderr",
            ],
            "amendedApiIds": [
                "IAPI-6C151CA5B86A", "IAPI-149A4CC8156C", "IAPI-47CC1DBCE62D",
                "IAPI-BFD39033AE60", "IAPI-3B2F0EECEE5A",
            ],
            "countDelta": {"candidate": 6, "logical": 6, "functions": 0, "types": 3, "constructors": 3, "physical": 11},
        }] if p50_system_process_fourth_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.testingの8関数を9参照型、generic assertion ABI、unique fixture、bounded deterministic providerへ収束した",
            "judgment": f"{history}/data/p50-testing-tooling-portable-std-multi-layer-gap-001-architecture-decision.json",
            "addedApiIds": [f"P50-testing-type:{name}" for name in (
                "TestFailure", "Pattern", "TestContext", "CaptureLimits",
                "Fixture", "CapturedStdio", "FakeClock", "FakeNetwork", "Instant",
            )],
            "amendedApiIds": [
                "IAPI-1B704B265AB7", "IAPI-68A6F263070B", "IAPI-9626E9B67FBE", "IAPI-5FCD215F6317",
                "IAPI-2B007642F88E", "IAPI-CDAF4A4591B3", "IAPI-7283D7E1C2D4", "IAPI-55BE45E1132C",
            ],
            "countDelta": {"candidate": 9, "logical": 9, "functions": 0, "types": 9, "constructors": 0, "physical": 17},
        }] if p50_testing_portable_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.testingの残る8関数を6参照型、2 constructor、fixture use、bounded deterministic runnerへ収束した",
            "judgment": f"{history}/data/p50-testing-tooling-portable-std-multi-layer-gap-002-architecture-decision.json",
            "addedApiIds": [f"P50-testing-type:{name}" for name in (
                "TestCase", "TestGroup", "TestReport", "ReportFormat", "TestOptions", "TestSkip",
            )] + [f"P50-testing-ctor:ReportFormat:{name}" for name in ("Human", "Json")],
            "amendedApiIds": [
                "IAPI-75841F3D4DB2", "IAPI-59EE2B4527B4", "IAPI-826450148841", "IAPI-DB5A40F57F55",
                "IAPI-80D08F46A871", "IAPI-1EED55D51E7B", "IAPI-7C773E5BFC6B", "IAPI-BE078C4D080A",
            ],
            "countDelta": {"candidate": 8, "logical": 8, "functions": 0, "types": 6, "constructors": 2, "physical": 16},
        }] if p50_testing_portable_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "official.textの7関数を独立package、11参照型、10 constructor、bounded regex/template契約へ収束した",
            "judgment": f"{history}/data/p50-text-official-package-multi-layer-gap-001-architecture-decision.json",
            "addedApiIds": [f"P50-official-text-type:{name}" for name in (
                "Regex", "RegexOptions", "RegexError", "Captures", "Match", "Replacement",
                "Template", "TemplateError", "TemplateLimits", "TemplateValue", "RenderOptions",
            )] + [f"P50-official-text-ctor:{owner}:{variant}" for owner, variant in (
                ("Replacement", "Literal"), ("Replacement", "Expand"),
                ("TemplateValue", "Null"), ("TemplateValue", "Bool"),
                ("TemplateValue", "Int"), ("TemplateValue", "UInt"),
                ("TemplateValue", "Float"), ("TemplateValue", "Str"),
                ("TemplateValue", "List"), ("TemplateValue", "Object"),
            )],
            "amendedApiIds": [
                "IAPI-A19C3A449F96", "IAPI-CBC1A7460D1B", "IAPI-9A3967B8DF67",
                "IAPI-E03D9BD890C8", "IAPI-9C9BC93DB2D6", "IAPI-505EC38460D0",
                "IAPI-D5B0C79B661E",
            ],
            "countDelta": {"candidate": 21, "logical": 21, "functions": 0, "types": 11, "constructors": 10, "physical": 0},
        }] if p50_official_text_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.text第1 sliceの8関数を完全署名、strong Rust ABI、LLVM route、Darwin arm64 AOTへ接続した",
            "judgment": f"{history}/data/p50-text-portable-std-multi-layer-gap-001-architecture-decision.json",
            "addedApiIds": [],
            "amendedApiIds": sorted(p50_text_portable_first_ids),
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 8},
        }] if p50_text_portable_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.text第2 sliceの8関数を完全署名、strong Rust ABI、LLVM route、Darwin arm64 AOTへ接続した",
            "judgment": f"{history}/data/p50-text-portable-std-multi-layer-gap-002-architecture-decision.json",
            "addedApiIds": [],
            "amendedApiIds": sorted(p50_text_portable_second_ids),
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 8},
        }] if p50_text_portable_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.text第3 sliceの5関数を2参照型、UnicodeError統合、unique streaming decoder状態機械へ収束した",
            "judgment": f"{history}/data/p50-text-portable-std-multi-layer-gap-003-architecture-decision.json",
            "addedApiIds": ["P50-text-type:DecodeLimits", "P50-text-type:Utf8Decoder"],
            "amendedApiIds": sorted(p50_text_portable_third_ids),
            "countDelta": {"candidate": 2, "logical": 2, "functions": 0, "types": 2, "constructors": 0, "physical": 7},
        }] if p50_text_portable_third_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.text test-only第1 sliceの8関数を完全署名、TextBuilder/Bytes ownership、strong Rust v1 ABIへ収束した",
            "judgment": f"{history}/data/p50-text-portable-std-test-only-001-architecture-decision.json",
            "addedApiIds": [],
            "amendedApiIds": sorted(p50_text_portable_test_first_ids),
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p50_text_portable_test_first_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.text test-only第2 sliceの8関数を完全署名、ICU4X Unicode property、Bytes copy ownership、strong Rust v1 ABIへ収束した",
            "judgment": f"{history}/data/p50-text-portable-std-test-only-002-architecture-decision.json",
            "addedApiIds": [],
            "amendedApiIds": sorted(p50_text_portable_test_second_ids),
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p50_text_portable_test_second_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.text test-only第3 sliceの8関数をXID/scalar/width規則、公開Doc record graph、strong Rust v1 ABIへ収束した",
            "judgment": f"{history}/data/p50-text-portable-std-test-only-003-architecture-decision.json",
            "addedApiIds": sorted(p50_text_portable_test_third_type_ids),
            "amendedApiIds": sorted(p50_text_portable_test_third_ids),
            "countDelta": {"candidate": 7, "logical": 7, "functions": 0, "types": 4, "constructors": 3, "physical": 7},
        }] if p50_text_portable_test_third_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.text test-only第4 sliceの8関数をUTF-8 byte検索、scalar変換、DocPage doctest、GraphemeStats、strong Rust v1 ABIへ収束した",
            "judgment": f"{history}/data/p50-text-portable-std-test-only-004-architecture-decision.json",
            "addedApiIds": [],
            "amendedApiIds": sorted(p50_text_portable_test_fourth_ids),
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p50_text_portable_test_fourth_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.text test-only第5 sliceの8関数をpretty layout、CST変換、borrowed owner、strong Rust v1 ABIへ収束した",
            "judgment": f"{history}/data/p50-text-portable-std-test-only-005-architecture-decision.json",
            "addedApiIds": [],
            "amendedApiIds": sorted(p50_text_portable_test_fifth_ids),
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p50_text_portable_test_fifth_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.text test-only第6 sliceの8関数をUTF-8境界、regex/replace aggregate、predicate短絡、strong Rust v1 ABIへ収束し、3補助型を参照型閉包へ追加した",
            "judgment": f"{history}/data/p50-text-portable-std-test-only-006-architecture-decision.json",
            "addedApiIds": sorted(p50_text_portable_test_sixth_type_ids),
            "amendedApiIds": sorted(p50_text_portable_test_sixth_ids),
            "countDelta": {"candidate": 3, "logical": 3, "functions": 0, "types": 3, "constructors": 0, "physical": 3},
        }] if p50_text_portable_test_sixth_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.text test-only第7 sliceの8関数をscalar index、bounded repeat、Unicode full case mapping、strong Rust v1 ABIへ収束し、TemplateFilterRegistryを参照型閉包へ追加した",
            "judgment": f"{history}/data/p50-text-portable-std-test-only-007-architecture-decision.json",
            "addedApiIds": sorted(p50_text_portable_test_seventh_type_ids),
            "amendedApiIds": sorted(p50_text_portable_test_seventh_ids),
            "countDelta": {"candidate": 1, "logical": 1, "functions": 0, "types": 1, "constructors": 0, "physical": 1},
        }] if p50_text_portable_test_seventh_amended else []) + ([{
            "workPackage": "P50-function-drift",
            "reason": "portable std.text test-only第8 sliceの7関数をUnicode比較、grapheme、正規化、identifier、casefold、strong Rust v1 ABIへ収束した",
            "judgment": f"{history}/data/p50-text-portable-std-test-only-008-architecture-decision.json",
            "addedApiIds": [],
            "amendedApiIds": sorted(p50_text_portable_test_eighth_ids),
            "countDelta": {"candidate": 0, "logical": 0, "functions": 0, "types": 0, "constructors": 0, "physical": 0},
        }] if p50_text_portable_test_eighth_amended else []) + [{
            "workPackage": "structured-concurrency-20261230",
            "reason": "`Future` と `async`・`await` を除き、起動・待合せ・取消しを構文と新しい API に置き換えた",
            "judgment": "libraries/std/api/post-freeze-api-retirements.json",
            "removedApiIds": [row["apiId"] for row in retirements["entries"]],
            "addedApiIds": [],
            "amendedApiIds": sorted(
                row["apiId"] for row in post_freeze_amendments
                if row.get("owner") == "structured-concurrency-20261230"
            ),
            "countDelta": {
                "candidate": -retired_counts["candidate"], "logical": -retired_counts["candidate"],
                "functions": -retired_counts["functions"], "types": -retired_counts["types"],
                "constructors": -retired_counts["constructors"], "physical": -retired_counts["physical"],
            },
        }],
        "refreezeConditions": [
            "Cell、Ref、StatisticsError、StatisticsErrorKindの各判断がfirst judgmentで確定している",
            "candidate、logical、physical、compatibilityの全投影が再生成済みである",
            "旧snapshotから新snapshotへの追加・置換・除外理由が機械可読である",
            "P06完了時にstatusをfrozen-p06へ更新し、後続追補は改訂owner・理由・API ID・件数差分を保存する",
        ],
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--refreeze", action="store_true")
    args = parser.parse_args()
    document = build()
    rendered = json.dumps(document, ensure_ascii=False, indent=2) + "\n"
    if args.check:
        if not OUTPUT.exists() or OUTPUT.read_text(encoding="utf-8") != rendered:
            raise SystemExit("release surface baselineが生成入力と一致しません")
        print(json.dumps({"status": "PASS", "output": str(OUTPUT.relative_to(REPO))}, ensure_ascii=False))
        return
    state = load_json(DATA / "maintenance.json")
    if state.get("active_work_package") not in {"P06-signature-type-closure", "P10b-tools-types"} and "P06-signature-type-closure" not in state.get("completed_work_packages", []):
        raise SystemExit("release surface baselineの再固定はP06実行中または完了時だけ許可されます")
    OUTPUT.write_text(rendered, encoding="utf-8")
    print(json.dumps({"status": "GENERATED", "output": str(OUTPUT.relative_to(REPO))}, ensure_ascii=False))


if __name__ == "__main__":
    main()
