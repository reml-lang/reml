#!/usr/bin/env python3
"""direct-native symbolの明示pointer返却とallocation carrierを保守的に棚卸しする。"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
DATA = REPO / "libraries/std/api"
IMPLEMENTATION = REPO / "compiler/contracts/data/stdlib_implementation_inventory.json"
SOURCES = REPO / "compiler/contracts/data/stdlib_source_symbol_inventory.json"
OUTPUT = DATA / "lifecycle-carrier-inventory.json"
# 検査時に偶然残った実行ログの有無で判定を変えない。未収録の証跡は未確認のまま扱う。
EXECUTION = json.loads((DATA / "execution-index.json").read_text(encoding="utf-8"))


def validate_aot_evidence() -> None:
    """AOT 要約の保存先に依存せず、完了記録と実行記録の対応を確認する。"""
    closures = json.loads((DATA / "closure-index.json").read_text(encoding="utf-8"))
    for name, execution in EXECUTION.items():
        if not name.endswith("_AOT_SUMMARY"):
            continue
        summary = execution["nativeAotSummary"]
        closure = closures[summary["closure"]]
        if not (
            execution["scopeId"] == closure["scopeId"]
            and closure["gateResults"]["G2"] == "passed"
            and summary["source"].endswith("/c2-aot-summary.json")
            and summary["check"]
            and all(re.fullmatch("[0-9a-f]{64}", item["sha256"])
                    for item in (execution, summary, closure))
        ):
            raise ValueError(f"AOT 要約と実行・完了記録の対応が不正です: {name}")

P50_ERRORS_REML_ARC_PATHS = {
    "std.errors.availability.denied",
    "std.errors.availability.require",
    "std.errors.availability.unavailable",
    "std.errors.availability.unsupported",
    "std.errors.diagnostic.redact",
    "std.errors.diagnostic.with_cause",
}
P50_ERRORS_C2_COMPLETE = EXECUTION["P50_ERRORS_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_ERRORS_SECOND_REML_ARC_PATHS = {
    "std.errors.diagnostic.with_context",
    "std.errors.diagnostic.with_source",
}
P50_ERRORS_SECOND_C2_COMPLETE = EXECUTION["P50_ERRORS_SECOND_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_ERRORS_THIRD_REML_ARC_PATHS = {
    "std.errors.result.is_err",
    "std.errors.result.is_ok",
    "std.errors.result.map",
    "std.errors.result.map_error",
    "std.errors.result.ok",
    "std.errors.result.unwrap_or",
}
P50_ERRORS_THIRD_C2_COMPLETE = EXECUTION["P50_ERRORS_THIRD_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_SYSTEM_PORTABLE_REML_ARC_PATHS = {
    "std.system.audit.apply_policy",
    "std.system.audit.with_context",
    "std.system.config.compatibility_profile",
    "std.system.config.compatibility_profile_for_stage",
    "std.system.config.config_compatibility.default",
}
P50_SYSTEM_PORTABLE_C2_COMPLETE = EXECUTION["P50_SYSTEM_PORTABLE_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_SYSTEM_PORTABLE_SECOND_REML_ARC_PATHS = {
    "std.system.config.config_compatibility.stable",
    "std.system.config.resolve_compat",
}
P50_SYSTEM_PORTABLE_SECOND_C2_COMPLETE = EXECUTION["P50_SYSTEM_PORTABLE_SECOND_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_SYSTEM_PORTABLE_FOURTH_REML_ARC_PATHS = {
    "std.system.runtime.platform_capabilities",
    "std.system.runtime.platform_features",
    "std.system.runtime.platform_variant",
}
P50_SYSTEM_PORTABLE_FOURTH_C2_COMPLETE = EXECUTION["P50_SYSTEM_PORTABLE_FOURTH_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_SYSTEM_PORTABLE_FIFTH_REML_ARC_PATHS = {
    "std.system.runtime.target_capabilities",
}
P50_SYSTEM_PORTABLE_FIFTH_C2_COMPLETE = EXECUTION["P50_SYSTEM_PORTABLE_FIFTH_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_SYSTEM_CLI_FIRST_TYPED_ARC_PATHS = {
    "std.system.cli.command": (
        "reml_std_system_cli_command_retain_v1",
        "reml_std_system_cli_command_release_v1",
    ),
    "std.system.cli.flag": (
        "reml_std_system_cli_arg_decoder_retain_v1",
        "reml_std_system_cli_arg_decoder_release_v1",
    ),
    "std.system.cli.option": (
        "reml_std_system_cli_arg_decoder_retain_v1",
        "reml_std_system_cli_arg_decoder_release_v1",
    ),
    "std.system.cli.positional": (
        "reml_std_system_cli_arg_decoder_retain_v1",
        "reml_std_system_cli_arg_decoder_release_v1",
    ),
    "std.system.cli.subcommand": (
        "reml_std_system_cli_arg_decoder_retain_v1",
        "reml_std_system_cli_arg_decoder_release_v1",
    ),
}
P50_SYSTEM_CLI_FIRST_REML_ARC_PATHS = {"std.system.cli.parse"}
P50_SYSTEM_CLI_FIRST_C2_COMPLETE = EXECUTION["P50_SYSTEM_CLI_FIRST_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_SYSTEM_ENV_PROCESS_SECOND_REML_ARC_PATHS = {
    "std.system.env.cache_dir",
    "std.system.env.config_dir",
    "std.system.env.current_dir",
    "std.system.env.current_exe",
    "std.system.env.get",
    "std.system.env.home_dir",
    "std.system.env.temp_dir",
    "std.system.process.arg",
}
P50_SYSTEM_ENV_PROCESS_SECOND_C2_COMPLETE = EXECUTION["P50_SYSTEM_ENV_PROCESS_SECOND_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_SYSTEM_PROCESS_THIRD_REML_ARC_PATHS = {
    "std.system.process.args",
    "std.system.process.command",
    "std.system.process.cwd",
    "std.system.process.env",
    "std.system.process.output",
    "std.system.process.stdio",
    "std.system.process.terminate",
}
P50_SYSTEM_PROCESS_THIRD_UNIQUE_RESULT_PATHS = {"std.system.process.spawn"}
P50_SYSTEM_PROCESS_THIRD_C2_COMPLETE = EXECUTION["P50_SYSTEM_PROCESS_THIRD_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_SYSTEM_PROCESS_FOURTH_REML_ARC_PATHS = {
    "std.system.process.try_wait",
    "std.system.process.wait",
    "std.system.terminal.read_secret",
    "std.system.terminal.size",
}
P50_SYSTEM_PROCESS_FOURTH_C2_COMPLETE = EXECUTION["P50_SYSTEM_PROCESS_FOURTH_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_TESTING_PORTABLE_REML_ARC_PATHS = {
    "std.testing.assert",
    "std.testing.assert_equal",
    "std.testing.assert_error",
    "std.testing.assert_match",
    "std.testing.fixture.cleanup",
}
P50_TESTING_PORTABLE_UNIQUE_RESULT_PATHS = {
    "std.testing.fixture.capture_stdio",
}
P50_TESTING_PORTABLE_UNIQUE_PATHS = {
    "std.testing.fixture.fake_clock",
    "std.testing.fixture.fake_network",
}
P50_TESTING_PORTABLE_C2_COMPLETE = EXECUTION["P50_TESTING_PORTABLE_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_TIME_PORTABLE_REML_ARC_PATHS = {
    "std.time.add",
    "std.time.add_timestamp",
    "std.time.compare",
    "std.time.deadline.after",
    "std.time.deadline.has_expired",
    "std.time.deadline.remaining",
    "std.time.duration",
    "std.time.elapsed",
}
P50_TIME_PORTABLE_C2_COMPLETE = EXECUTION["P50_TIME_PORTABLE_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_TIME_PORTABLE_SECOND_REML_ARC_PATHS = {
    "std.time.instant_now",
    "std.time.sleep",
    "std.time.sleep_until",
    "std.time.testing.advance",
    "std.time.timestamp_now",
}
P50_TIME_PORTABLE_SECOND_UNIQUE_RESULT_PATHS = {
    "std.time.testing.fake_clock",
    "std.time.timer",
}
P50_TIME_PORTABLE_SECOND_C2_COMPLETE = EXECUTION["P50_TIME_PORTABLE_SECOND_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_TIME_PORTABLE_TEST_THIRD_REML_ARC_PATHS = {
    "std.time.convert_timezone",
    "std.time.duration.from_millis",
    "std.time.duration.seconds",
    "std.time.format",
    "std.time.local",
    "std.time.monotonic_now",
    "std.time.now",
    "std.time.parse",
}
P50_TIME_PORTABLE_TEST_THIRD_C2_COMPLETE = EXECUTION["P50_TIME_PORTABLE_TEST_THIRD_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_TESTING_PORTABLE_SECOND_REML_ARC_PATHS = {
    "std.testing.fixture.use",
    "std.testing.render",
    "std.testing.run",
    "std.testing.skip",
}
P50_TESTING_PORTABLE_SECOND_UNIQUE_RESULT_PATHS = {
    "std.testing.fixture.temp_dir",
}
P50_TESTING_PORTABLE_SECOND_FIXTURE_PATHS = {
    "std.testing.fixture.seeded_random",
}
P50_TESTING_PORTABLE_SECOND_CASE_PATHS = {"std.testing.test"}
P50_TESTING_PORTABLE_SECOND_GROUP_PATHS = {"std.testing.group"}
P50_TESTING_PORTABLE_SECOND_C2_COMPLETE = EXECUTION["P50_TESTING_PORTABLE_SECOND_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_TEXT_PORTABLE_REML_ARC_PATHS = {
    "std.text.convert.parse_bool",
    "std.text.convert.parse_float",
    "std.text.convert.parse_int",
}
P50_TEXT_PORTABLE_C2_COMPLETE = EXECUTION["P50_TEXT_PORTABLE_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_IO_REML_ARC_PATHS = {
    "std.io.open",
    "std.io.create",
    "std.io.log_io",
}
P50_IO_C2_COMPLETE = EXECUTION["P50_IO_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_IO_SYNC_REML_ARC_PATHS = {
    "std.io.sync_all",
    "std.io.sync_data",
}
P50_IO_SECOND_C2_COMPLETE = EXECUTION["P50_IO_SECOND_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_IO_FILESYSTEM_REML_ARC_PATHS = {
    "std.io.fs.atomic_replace",
    "std.io.fs.copy_file",
    "std.io.fs.create_dir",
    "std.io.fs.metadata",
    "std.io.fs.move_path",
    "std.io.fs.read_dir",
    "std.io.fs.remove",
}
P50_IO_FILESYSTEM_C2_COMPLETE = EXECUTION["P50_IO_FILESYSTEM_AOT_SUMMARY"]["status"] == "PASS"
P50_IO_FILESYSTEM_SECOND_REML_ARC_PATHS = {
    "std.io.fs.temp_dir",
    "std.io.fs.walk",
    "std.io.read_bytes",
    "std.io.read_stdin",
    "std.io.read_text",
    "std.io.stream.close",
}
P50_IO_FILESYSTEM_SECOND_C2_COMPLETE = EXECUTION["P50_IO_FILESYSTEM_SECOND_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_IO_FILESYSTEM_THIRD_REML_ARC_PATHS = {
    "std.io.stream.open_reader",
    "std.io.stream.open_writer",
    "std.io.write_bytes",
}
P50_IO_FILESYSTEM_THIRD_C2_COMPLETE = EXECUTION["P50_IO_FILESYSTEM_THIRD_AOT_SUMMARY"]["status"] == "PASS"
P50_IO_FILESYSTEM_FOURTH_REML_ARC_PATHS = {
    "std.path.components",
    "std.path.extension",
    "std.path.filename",
    "std.path.join",
    "std.path.normalize_lexically",
    "std.path.parent",
}
P50_IO_FILESYSTEM_FOURTH_C2_COMPLETE = EXECUTION["P50_IO_FILESYSTEM_FOURTH_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_IO_FILESYSTEM_FIFTH_REML_ARC_PATHS = {
    "std.path.parse",
    "std.path.resolve_under",
}
P50_IO_FILESYSTEM_FIFTH_C2_COMPLETE = EXECUTION["P50_IO_FILESYSTEM_FIFTH_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_PORTABLE_NET_REML_ARC_PATHS = {
    "std.net.addr.parse_ip",
    "std.net.addr.parse_socket",
    "std.net.naming.resolve",
    "std.net.naming.reverse",
    "std.net.url.resolve",
}
P50_PORTABLE_NET_C2_COMPLETE = EXECUTION["P50_PORTABLE_NET_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_PORTABLE_OBSERVABILITY_REML_ARC_PATHS = {
    "std.observability.log.debug",
    "std.observability.log.emit",
    "std.observability.log.error",
    "std.observability.log.event",
    "std.observability.log.field",
    "std.observability.log.flush",
    "std.observability.log.info",
    "std.observability.log.warn",
}
P50_PORTABLE_OBSERVABILITY_C2_COMPLETE = EXECUTION["P50_PORTABLE_OBSERVABILITY_EXECUTION_EVIDENCE"]["status"] == "PASS"

UNIQUE_HANDLE_PREFIXES: tuple[str, ...] = ()

UNIQUE_HANDLE_PATHS = {
    "std.net.http.client",
    "std.system.runtime.runtime_capabilities",
}

STREAM_TYPED_ARC_LIFECYCLES = {
    "config": (
        "reml_std_parse_stream_config_retain_v1",
        "reml_std_parse_stream_config_drop_v1",
    ),
    "feeder": (
        "reml_std_parse_stream_feeder_retain_v1",
        "reml_std_parse_stream_feeder_drop_v1",
    ),
    "outcome": (
        "reml_std_parse_stream_outcome_retain_v1",
        "reml_std_parse_stream_outcome_drop_v1",
    ),
    "lexer_output": (
        "reml_std_parse_lexer_output_retain_v1",
        "reml_std_parse_lexer_output_drop_v1",
    ),
}

IDENTIFIER_PROFILE_SINGLETON_PATHS = {
    "std.parse.identifier_profile.ascii_compat",
    "std.parse.identifier_profile.unicode",
}

LEX_PROFILE_TYPED_ARC_PATHS = {"std.parse.lex_profile.new"}

RUN_CONFIG_TYPED_ARC_PATHS = {
    "std.parse.run_config.with_lex",
    "std.parse.run_config.with_limits",
    "std.parse.run_config.with_recovery",
    "std.system.config.with_compat",
}

METADATA_TYPED_ARC_PATHS = {
    "std.platform.system.env.platform_info": (
        "reml_std_platform_system_env_platform_info_retain_v1",
        "reml_std_platform_system_env_platform_info_release_v1",
    ),
    "std.system.runtime.runtime_capabilities": (
        "reml_std_collections_set_retain_v1",
        "reml_std_collections_set_release_v1",
    ),
}

FLAGS_TYPED_ARC_PATHS = {
    "std.system.flags.builder": (
        "reml_std_system_flags_cli_builder_retain_v1",
        "reml_std_system_flags_cli_builder_release_v1",
    ),
    "std.system.flags.cli_builder.arg": (
        "reml_std_system_flags_cli_builder_retain_v1",
        "reml_std_system_flags_cli_builder_release_v1",
    ),
    "std.system.flags.cli_builder.flag": (
        "reml_std_system_flags_cli_builder_retain_v1",
        "reml_std_system_flags_cli_builder_release_v1",
    ),
    "std.system.flags.cli_builder.command": (
        "reml_std_system_flags_cli_builder_retain_v1",
        "reml_std_system_flags_cli_builder_release_v1",
    ),
    "std.system.flags.cli_builder.build": (
        "reml_std_system_flags_cli_spec_retain_v1",
        "reml_std_system_flags_cli_spec_release_v1",
    ),
}

TOOLS_TYPED_ARC_PATHS = {
    "std.tools.lsp.position": (
        "reml_std_tools_lsp_position_retain_v1",
        "reml_std_tools_lsp_position_release_v1",
    ),
    "std.tools.lsp.range": (
        "reml_std_tools_lsp_range_retain_v1",
        "reml_std_tools_lsp_range_release_v1",
    ),
    "std.tools.lsp.diagnostic": (
        "reml_std_tools_lsp_diagnostic_retain_v1",
        "reml_std_tools_lsp_diagnostic_release_v1",
    ),
    "std.tools.lsp.diagnostic_related": (
        "reml_std_tools_lsp_diagnostic_retain_v1",
        "reml_std_tools_lsp_diagnostic_release_v1",
    ),
    "std.tools.syntax.collect": (
        "reml_std_tools_syntax_derive_model_retain_v1",
        "reml_std_tools_syntax_derive_model_release_v1",
    ),
    "std.tools.syntax.collect_with_source": (
        "reml_std_tools_syntax_derive_model_retain_v1",
        "reml_std_tools_syntax_derive_model_release_v1",
    ),
    "std.tools.syntax.standard_capabilities": (
        "reml_std_tools_syntax_lsp_capabilities_retain_v1",
        "reml_std_tools_syntax_lsp_capabilities_release_v1",
    ),
    "std.tools.syntax.apply_standard_capabilities": (
        "reml_std_tools_lsp_server_retain_v1",
        "reml_std_tools_lsp_server_release_v1",
    ),
}

ITER_REML_ARC_PATHS = {
    "std.collections.iter.drop",
    "std.collections.iter.filter",
    "std.collections.iter.from_generator",
    "std.collections.iter.map",
    "std.collections.iter.take",
    "std.collections.iter.zip",
}

ITER_COLLECTOR_REML_ARC_PATHS = {
    "std.collections.iter.collect_list",
}

P50_COLLECTIONS_REML_ARC_PATHS = {
    "std.collections.iter.chunks",
    "std.collections.iter.collect_map",
    "std.collections.iter.collect_set",
    "std.collections.iter.collect_table",
    "std.collections.iter.collect_vec",
    "std.collections.iter.find",
    "std.collections.iter.windows",
    "std.collections.list.from_iter",
    "std.collections.list.insert",
}

P50_COLLECTIONS_SECOND_REML_ARC_PATHS = {
    "std.collections.list.remove",
    "std.collections.list.slice",
    "std.collections.list.to_iter",
    "std.collections.map.keys",
    "std.collections.map.merge",
    "std.collections.map.remove",
    "std.collections.map.values",
}

P50_COLLECTIONS_THIRD_REML_ARC_PATHS = {
    "std.collections.set.intersection",
    "std.collections.set.union",
    "std.collections.vec.pop",
    "std.collections.vec.with_capacity",
}

P50_COLLECTIONS_FOURTH_REML_ARC_PATHS = {
    "std.collections.iter.flat_map",
}

P50_COLLECTIONS_FOURTH_C2_COMPLETE = EXECUTION["P50_COLLECTIONS_FOURTH_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_COLLECTIONS_FIFTH_REML_ARC_PATHS = {
    "std.collections.iter.try_fold",
}

P50_COLLECTIONS_FIFTH_C2_COMPLETE = EXECUTION["P50_COLLECTIONS_FIFTH_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_COLLECTIONS_SIXTH_REML_ARC_PATHS = {
    "std.collections.list.map",
    "std.collections.list.pop_back",
    "std.collections.list.singleton",
}

P50_COLLECTIONS_SIXTH_C2_COMPLETE = EXECUTION["P50_COLLECTIONS_SIXTH_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_COLLECTIONS_SEVENTH_REML_ARC_PATHS = {
    "std.collections.list.find_index",
    "std.collections.list.fold",
    "std.collections.list.get",
}
P50_COLLECTIONS_SEVENTH_NULL_UNIT_PATHS = {
    "std.collections.list.for_each",
}
P50_COLLECTIONS_SEVENTH_C2_COMPLETE = EXECUTION["P50_COLLECTIONS_SEVENTH_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_COLLECTIONS_EIGHTH_REML_ARC_PATHS = {
    "std.collections.list.sort_by",
    "std.collections.map.from_pairs",
    "std.collections.map.get",
}
P50_COLLECTIONS_EIGHTH_C2_COMPLETE = EXECUTION["P50_COLLECTIONS_EIGHTH_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_CONCURRENCY_FIRST_REML_ARC_PATHS = {
    "std.concurrency.atomic.compare_exchange",
    "std.concurrency.atomic.load",
    "std.concurrency.channel.bounded",
    "std.concurrency.channel.receive",
    "std.concurrency.channel.send",
}
P50_CONCURRENCY_FIRST_C2_COMPLETE = EXECUTION["P50_CONCURRENCY_FIRST_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_CONCURRENCY_SECOND_REML_ARC_PATHS = {
    "std.concurrency.channel.try_receive",
    "std.concurrency.channel.try_send",
    "std.concurrency.stream.buffer",
    "std.concurrency.stream.collect",
    "std.concurrency.stream.filter",
    "std.concurrency.stream.from_receiver",
    "std.concurrency.stream.map",
}
P50_CONCURRENCY_SECOND_C2_COMPLETE = EXECUTION["P50_CONCURRENCY_SECOND_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_CONCURRENCY_THIRD_REML_ARC_PATHS = {
    "std.concurrency.stream.next",
    "std.concurrency.stream.pipe",
    "std.concurrency.sync.acquire",
    "std.concurrency.sync.barrier",
    "std.concurrency.sync.lock",
    "std.concurrency.sync.mutex",
    "std.concurrency.sync.once",
    "std.concurrency.sync.read",
}
P50_CONCURRENCY_THIRD_C2_COMPLETE = EXECUTION["P50_CONCURRENCY_THIRD_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_CONCURRENCY_FOURTH_REML_ARC_PATHS = {
    "std.concurrency.sync.rw_lock",
    "std.concurrency.sync.semaphore",
    "std.concurrency.sync.wait",
    "std.concurrency.sync.write",
    "std.concurrency.task.cancellation",
    "std.concurrency.task.race",
    "std.concurrency.task.with_deadline",
}
P50_CONCURRENCY_FOURTH_C2_COMPLETE = EXECUTION["P50_CONCURRENCY_FOURTH_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_CONCURRENCY_ACTOR_REML_ARC_PATHS = {
    "std.concurrency.actor.ask",
    "std.concurrency.actor.ask_with",
    "std.concurrency.actor.channel_metrics",
    "std.concurrency.actor.close_channel",
    "std.concurrency.actor.create_channel",
    "std.concurrency.actor.receive",
    "std.concurrency.actor.send",
}
P50_CONCURRENCY_ACTOR_C2_COMPLETE = EXECUTION["P50_CONCURRENCY_ACTOR_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_CONCURRENCY_ACTOR_RESOURCE_REML_ARC_PATHS = {
    "std.concurrency.actor.snapshot_channel_metrics",
    "std.concurrency.actor.spawn_actor",
    "std.concurrency.actor.tell",
    "std.concurrency.resource.cpu_quota.cores",
    "std.concurrency.resource.cpu_quota.fraction",
    "std.concurrency.resource.cpu_quota.milli_cores",
    "std.concurrency.resource.cpu_quota.normalize",
    "std.concurrency.resource.memory_limit.hard",
}
P50_CONCURRENCY_ACTOR_RESOURCE_C2_COMPLETE = EXECUTION["P50_CONCURRENCY_ACTOR_RESOURCE_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_CONCURRENCY_RESOURCE_STREAM_REML_ARC_PATHS = {
    "std.concurrency.resource.memory_limit.mebibytes",
    "std.concurrency.resource.memory_limit.relative",
    "std.concurrency.resource.memory_limit.resolve",
    "std.concurrency.resource.resource_limit_set.new",
    "std.concurrency.stream.close",
    "std.concurrency.stream.from_iter",
    "std.concurrency.stream.request",
    "std.concurrency.stream.stream_batch.completed",
}
P50_CONCURRENCY_RESOURCE_STREAM_C2_COMPLETE = EXECUTION["P50_CONCURRENCY_RESOURCE_STREAM_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_CONCURRENCY_STREAM_TASK_REML_ARC_PATHS = {
    "std.concurrency.stream.stream_batch.items",
    "std.concurrency.stream.with_plan",
    "std.concurrency.stream.with_resource_limits",
    "std.concurrency.task.future.map",
    "std.concurrency.task.join_task",
}
P50_CONCURRENCY_STREAM_TASK_C2_COMPLETE = EXECUTION["P50_CONCURRENCY_STREAM_TASK_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_CONCURRENCY_TASK_LIFECYCLE_REML_ARC_PATHS = {
    "std.concurrency.task.restart_strategy.permanent",
    "std.concurrency.task.sleep_async",
    "std.concurrency.task.spawn",
    "std.concurrency.task.spawn_supervised",
    "std.concurrency.task.task_scope.cancel_all",
    "std.concurrency.task.task_scope.join_all",
    "std.concurrency.task.task_scope.spawn",
    "std.concurrency.task.timeout",
}
P50_CONCURRENCY_TASK_LIFECYCLE_C2_COMPLETE = EXECUTION["P50_CONCURRENCY_TASK_LIFECYCLE_EXECUTION_EVIDENCE"]["status"] == "PASS"

LIST_REML_ARC_PATHS = {
    "std.collections.list.append",
    "std.collections.list.empty",
    "std.collections.list.filter",
    "std.collections.list.head",
    "std.collections.list.iter",
    "std.collections.list.pop_front",
    "std.collections.list.push_back",
    "std.collections.list.push_front",
    "std.collections.list.range",
    "std.collections.list.reverse",
    "std.collections.list.zip",
    "std.text.string.chars",
    "std.text.string.split",
}

MAP_REML_ARC_PATHS = {
    "std.collections.map.from_list",
    "std.collections.map.insert",
    "std.collections.map.to_list",
}

SET_REML_ARC_PATHS = {
    "std.collections.set.difference",
    "std.collections.set.empty_set",
    "std.collections.set.from_list",
    "std.collections.set.insert",
    "std.collections.set.to_list",
}

CELL_REF_REML_ARC_PATHS = {
    "std.collections.cell.new_cell",
    "std.collections.ref.new_ref",
    "std.collections.ref.clone_ref",
}

CELL_REF_BORROWED_VALUE_PATHS = {
    "std.collections.cell.get",
    "std.collections.ref.get",
    "std.collections.ref.borrow",
    "std.collections.ref.borrow_mut",
}

TABLE_REML_ARC_PATHS = {
    "std.collections.table.new_table",
    "std.collections.table.insert",
    "std.collections.table.to_map",
    "std.collections.table.load_csv",
}

VEC_REML_ARC_PATHS = {
    "std.collections.vec.collect_from",
    "std.collections.vec.new",
}

VEC_MUTATED_ALIAS_PATHS = {
    "std.collections.vec.push",
}

RECOVERY_MODE_REML_ARC_PATHS = {
    "std.parse.recovery_mode.collect",
    "std.parse.recovery_mode.fail_fast",
}

RECOVERY_PROFILE_TYPED_ARC_PATHS = {
    "std.parse.recovery_profile.new",
    "std.parse.recovery_profile.with_sync_token",
}

IO_COPY_METADATA_REML_ARC_PATHS = {
    "std.io.stream.copy",
    "std.io.metadata",
}

IO_RESOURCE_HANDLE_REML_ARC_PATHS = {
    "std.io.reader_open",
    "std.io.writer_create",
}

IO_TEXT_OPTIONS_REML_ARC_PATHS = {
    "std.io.decode_options_default",
    "std.io.encode_options_default",
}

IO_BUFFERED_REML_ARC_PATHS = {
    "std.io.buffered",
}

IO_READ_LINE_REML_ARC_PATHS = {
    "std.io.read_line",
}

IO_TEXT_STREAM_REML_ARC_PATHS = {
    "std.io.decode_stream",
    "std.io.encode_stream",
}

IO_SCOPED_RESOURCE_REML_ARC_PATHS = {
    "std.io.with_reader",
    "std.io.with_writer",
}

NET_URL_REML_ARC_PATHS = {
    "std.net.url.parse",
    "std.net.url.build",
}

NET_HTTP_RESPONSE_REML_ARC_PATHS = {
    "std.net.http.request",
}

NET_UDP_REML_ARC_PATHS = {
    "std.net.socket.udp.bind",
    "std.net.socket.udp.send_to",
    "std.net.socket.udp.recv_from",
    "std.net.socket.udp.close",
}

NET_TCP_STREAM_REML_ARC_PATHS = {
    "std.net.socket.tcp.connect",
    "std.net.socket.tcp.read",
    "std.net.socket.tcp.write",
    "std.net.socket.tcp.shutdown",
    "std.net.socket.tcp.close",
}

NET_TCP_LISTENER_REML_ARC_PATHS = {
    "std.net.socket.tcp.listen",
    "std.net.socket.tcp.accept",
    "std.net.socket.tcp.listener.close",
}

PARSE_REML_ARC_PATHS = {
    "std.parse.lexer_spec.decode",
    "std.parse.location.map",
    "std.parse.location.merge",
    "std.parse.parse_f64",
    "std.parse.stream.rest_v2",
}

INTEROP_REML_ARC_PATHS = {
    "std.interop.c.bind_library",
    "std.interop.c.call_ffi",
    "std.interop.c.call_with_capability",
    "std.interop.c.get_function",
    "std.interop.c.dsl.ffi_library.bind_fn",
    "std.interop.c.dsl.bind_library",
    "std.interop.c.dsl.const_ptr",
    "std.interop.c.dsl.fn_sig",
    "std.interop.c.dsl.ptr",
    "std.interop.c.dsl.wrap",
}

DB_MIGRATION_REML_ARC_PATHS = {
    "std.db.migration.backup_before_migration",
    "std.db.migration.diff_to_table",
    "std.db.migration.estimate_migration_cost",
    "std.db.migration.rollback_migration",
    "std.db.migration.validate_migration",
    "std.db.migration.verify_migration",
}

TOOLS_TEST_REML_ARC_PATHS = {
    "std.tools.test.assert_eq",
    "std.tools.test.assert_eq_case",
    "std.tools.test.assert_round_trip_case",
    "std.tools.test.assert_snapshot",
    "std.tools.test.at.offset",
    "std.tools.test.case",
    "std.tools.test.error_expectation",
    "std.tools.test.expectation.ast",
    "std.tools.test.expectation.ast_rest",
    "std.tools.test.expectation.ast_span",
    "std.tools.test.expectation.error",
    "std.tools.test.expectation.golden",
    "std.tools.test.expectation.metrics",
    "std.tools.test.expectation.recovered",
    "std.tools.test.fuzz_bytes",
    "std.tools.test.golden_case",
    "std.tools.test.matcher.any",
    "std.tools.test.matcher.exact",
    "std.tools.test.matcher.list",
    "std.tools.test.matcher.pattern",
    "std.tools.test.matcher.record",
    "std.tools.test.table_test",
    "std.tools.test.test_parser",
}

MATH_REML_ARC_PATHS = {
    "std.math.correlation",
    "std.math.histogram",
    "std.math.linear_regression",
    "std.math.mean",
    "std.math.percentile",
    "std.math.quantiles",
    "std.math.rolling_average",
    "std.math.variance",
    "std.math.z_score",
}

PATH_REML_ARC_PATHS = {
    "std.path.NATIVE",
    "std.path.POSIX",
    "std.path.WINDOWS",
    "std.path.from_string",
    "std.path.is_safe_symlink",
    "std.path.join_paths_str",
    "std.path.normalize_path_str",
    "std.path.path",
    "std.path.sandbox_path",
    "std.path.to_string",
    "std.path.validate_path",
}

SYSTEM_REML_ARC_PATHS = {
    "std.system.environment.get",
    "std.system.flags.get_arg",
    "std.system.flags.parse",
}

TEXT_REML_ARC_PATHS = {
    "std.text.builder.new",
    "std.text.find",
    "std.text.join",
    "std.text.lines",
    "std.text.split",
    "std.text.split_once",
    "std.text.split_whitespace",
    "std.text.unicode.chars",
    "std.text.unicode.graphemes",
    "std.text.utf8.decode",
}

P50_TEXT_THIRD_REML_ARC_PATHS = {
    "std.text.utf8.encode",
    "std.text.utf8.feed",
    "std.text.utf8.finish",
}

P50_TEXT_THIRD_UNIQUE_PATHS = {
    "std.text.utf8.decoder",
}

P50_TEXT_THIRD_C2_COMPLETE = EXECUTION["P50_TEXT_THIRD_AOT_SUMMARY"]["status"] == "PASS"

P50_TEXT_TEST_ONLY_FIRST_REML_ARC_PATHS = {
    "std.text.as_bytes",
    "std.text.bytes.decode_utf8",
    "std.text.bytes.from_list",
}

P50_TEXT_TEST_ONLY_FIRST_UNIT_PATHS = {
    "std.text.builder.push_str",
}

P50_TEXT_TEST_ONLY_FIRST_C2_COMPLETE = EXECUTION["P50_TEXT_TEST_ONLY_FIRST_AOT_SUMMARY"]["status"] == "PASS"

P50_TEXT_TEST_ONLY_SECOND_REML_ARC_PATHS = {
    "std.text.bytes.from_slice",
}

P50_TEXT_TEST_ONLY_SECOND_C2_COMPLETE = EXECUTION["P50_TEXT_TEST_ONLY_SECOND_AOT_SUMMARY"]["status"] == "PASS"

P50_TEXT_TEST_ONLY_THIRD_REML_ARC_PATHS = {
    "std.text.char_at",
    "std.text.doc.extract",
}

P50_TEXT_TEST_ONLY_THIRD_C2_COMPLETE = EXECUTION["P50_TEXT_TEST_ONLY_THIRD_AOT_SUMMARY"]["status"] == "PASS"

P50_TEXT_TEST_ONLY_FOURTH_REML_ARC_PATHS = {
    "std.text.doc.run_doctest",
    "std.text.log_grapheme_stats",
}

P50_TEXT_TEST_ONLY_FOURTH_C2_COMPLETE = EXECUTION["P50_TEXT_TEST_ONLY_FOURTH_AOT_SUMMARY"]["status"] == "PASS"

P50_TEXT_TEST_ONLY_FIFTH_REML_ARC_PATHS = {
    "std.text.pretty.concat",
    "std.text.pretty.cst_doc",
    "std.text.pretty.cst_printer",
    "std.text.pretty.group",
    "std.text.pretty.line",
    "std.text.pretty.nest",
    "std.text.pretty.softline",
}

P50_TEXT_TEST_ONLY_FIFTH_C2_COMPLETE = EXECUTION["P50_TEXT_TEST_ONLY_FIFTH_AOT_SUMMARY"]["status"] == "PASS"

P50_TEXT_TEST_ONLY_SIXTH_REML_ARC_PATHS = {
    "std.text.pretty.text",
    "std.text.regex.run",
    "std.text.replace",
}

P50_TEXT_TEST_ONLY_SIXTH_C2_COMPLETE = EXECUTION["P50_TEXT_TEST_ONLY_SIXTH_AOT_SUMMARY"]["status"] == "PASS"

P50_TEXT_TEST_ONLY_SEVENTH_REML_ARC_PATHS = {
    "std.text.string.char_at",
    "std.text.template.filter_registry.empty",
}

P50_TEXT_TEST_ONLY_SEVENTH_C2_COMPLETE = EXECUTION["P50_TEXT_TEST_ONLY_SEVENTH_AOT_SUMMARY"]["status"] == "PASS"

P50_TEXT_TEST_ONLY_EIGHTH_REML_ARC_PATHS = {
    "std.text.unicode.grapheme.graphemes",
    "std.text.unicode.normalize",
    "std.text.unicode.prepare_identifier",
    "std.text.unicode.to_casefold",
}

P50_TEXT_TEST_ONLY_EIGHTH_C2_COMPLETE = EXECUTION["P50_TEXT_TEST_ONLY_EIGHTH_AOT_SUMMARY"]["status"] == "PASS"

TIME_REML_ARC_PATHS = {
    "std.time.monotonic_now",
    "std.time.now",
}

P50_ENCODE_FIRST_REML_ARC_PATHS = {
    "std.encode.json.array",
    "std.encode.json.bool",
    "std.encode.json.null",
    "std.encode.json.number",
    "std.encode.json.object",
    "std.encode.json.string",
    "std.encode.manifest.declared_effects",
    "std.encode.manifest.iter_dsl",
}

P50_ENCODE_SECOND_REML_ARC_PATHS = {
    "std.encode.manifest.load_manifest",
    "std.encode.manifest.update_dsl_signature",
    "std.encode.manifest.validate_manifest",
    "std.encode.schema.as_metric",
    "std.encode.schema.auto_fix_quality_issues",
}

P50_ENCODE_SECOND_TYPED_ARC_PATHS = {
    "std.encode.schema.apply_patch": "reml_std_encode_schema_release_v1",
    "std.encode.schema.auto_version_schema": "reml_std_encode_schema_version_release_v1",
    "std.encode.schema.check_compatibility": "reml_std_encode_compatibility_result_release_v1",
}

P50_ENCODE_SECOND_C2_COMPLETE = EXECUTION["P50_ENCODE_SECOND_AOT_SUMMARY"]["status"] == "PASS"

P50_ENCODE_THIRD_REML_ARC_PATHS = {
    "std.encode.schema.diff",
    "std.encode.schema.infer_schema",
    "std.encode.schema.map_schema",
    "std.encode.schema.plan",
}

P50_ENCODE_THIRD_TYPED_ARC_PATHS = {
    "std.encode.schema.combine_patches": "reml_std_encode_patch_release_v1",
    "std.encode.schema.identity_patch": "reml_std_encode_patch_release_v1",
    "std.encode.schema.intersect_schemas": "reml_std_encode_schema_release_v1",
    "std.encode.schema.merge_stats": "reml_std_encode_column_stats_release_v1",
}

P50_ENCODE_THIRD_C2_COMPLETE = EXECUTION["P50_ENCODE_THIRD_AOT_SUMMARY"]["status"] == "PASS"

P50_ENCODE_FOURTH_REML_ARC_PATHS = {
    "std.encode.schema.transform_data",
}

P50_ENCODE_FOURTH_TYPED_ARC_PATHS = {
    "std.encode.schema.project_schema": "reml_std_encode_schema_release_v1",
    "std.encode.schema.replace_field_type": "reml_std_encode_patch_release_v1",
    "std.encode.schema.schema": "reml_std_encode_schema_release_v1",
    "std.encode.schema.set_description": "reml_std_encode_patch_release_v1",
    "std.encode.schema.set_required": "reml_std_encode_patch_release_v1",
    "std.encode.schema.union_schemas": "reml_std_encode_schema_release_v1",
    "std.encode.schema.update_stats": "reml_std_encode_column_stats_release_v1",
}

P50_ENCODE_FOURTH_C2_COMPLETE = EXECUTION["P50_ENCODE_FOURTH_AOT_SUMMARY"]["status"] == "PASS"

P50_ENCODE_FIFTH_REML_ARC_PATHS = {
    "std.encode.schema.validate_data_quality",
}

P50_ENCODE_FIFTH_C2_COMPLETE = EXECUTION["P50_ENCODE_FIFTH_AOT_SUMMARY"]["status"] == "PASS"

P50_PORTABLE_ENCODING_REML_ARC_PATHS = {
    "std.encode.base64.decode",
    "std.encode.binary.read",
    "std.encode.binary.write",
    "std.encode.csv.read_record",
}
P50_PORTABLE_ENCODING_HANDLE_PATHS = {
    "std.encode.csv.reader",
}
P50_PORTABLE_ENCODING_C2_COMPLETE = EXECUTION["P50_PORTABLE_ENCODING_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_PORTABLE_ENCODING_SECOND_REML_ARC_PATHS = {
    "std.encode.csv.write_record",
    "std.encode.hex.decode",
    "std.encode.json.decode",
    "std.encode.json.encode",
}
P50_PORTABLE_ENCODING_SECOND_HANDLE_PATHS = {
    "std.encode.json.decoder",
}
P50_PORTABLE_ENCODING_SECOND_C2_COMPLETE = EXECUTION["P50_PORTABLE_ENCODING_SECOND_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_PORTABLE_ENCODING_THIRD_REML_ARC_PATHS = {
    "std.encode.json.parse",
    "std.encode.json.read",
    "std.encode.json.write",
}
P50_PORTABLE_ENCODING_THIRD_HANDLE_PATHS = {
    "std.encode.json.encoder",
}
P50_PORTABLE_ENCODING_THIRD_C2_COMPLETE = EXECUTION["P50_PORTABLE_ENCODING_THIRD_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_INTEROP_PLATFORM_REML_ARC_PATHS = {
    "std.interop.ffi.arena",
    "std.interop.ffi.call",
    "std.interop.ffi.close",
    "std.interop.ffi.load",
    "std.interop.ffi.marshal",
    "std.interop.ffi.symbol",
    "std.interop.ffi.unmarshal",
    "std.interop.resource.borrow",
}
P50_INTEROP_PLATFORM_C2_COMPLETE = EXECUTION["P50_INTEROP_PLATFORM_EXECUTION_EVIDENCE"]["status"] == "PASS"
P50_INTEROP_PLATFORM_SECOND_REML_ARC_PATHS = {
    "std.interop.resource.close",
    "std.interop.resource.is_closed",
    "std.interop.resource.limit",
    "std.interop.resource.owned",
    "std.interop.resource.transfer",
}
P50_INTEROP_PLATFORM_SECOND_C2_COMPLETE = EXECUTION["P50_INTEROP_PLATFORM_SECOND_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_PLATFORM_TEST_ONLY_REML_ARC_PATHS = {
    "std.platform.system.daemon.write_pid_file",
    "std.platform.system.env.remove_env",
}
P50_PLATFORM_TEST_ONLY_C2_COMPLETE = EXECUTION["P50_PLATFORM_TEST_ONLY_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_PLATFORM_TEST_ONLY_SECOND_REML_ARC_PATHS = {
    "std.platform.system.env.set_env",
    "std.platform.system.process.kill",
    "std.platform.system.signal.from_runtime_info",
    "std.platform.system.signal.raise",
    "std.platform.system.signal.send",
    "std.platform.system.signal.wait",
}
P50_PLATFORM_TEST_ONLY_SECOND_C2_COMPLETE = EXECUTION["P50_PLATFORM_TEST_ONLY_SECOND_EXECUTION_EVIDENCE"]["status"] == "PASS"

P50_RANDOM_CRYPTO_IDENTITY_REML_ARC_PATHS = {
    "std.crypto.digest.digest",
    "std.crypto.digest.finish",
    "std.crypto.digest.hasher",
    "std.crypto.digest.parse",
    "std.crypto.digest.update",
}
P50_RANDOM_CRYPTO_IDENTITY_C2_COMPLETE = EXECUTION["P50_RANDOM_CRYPTO_IDENTITY_AOT_SUMMARY"]["status"] == "PASS"
P50_RANDOM_CRYPTO_IDENTITY_SECOND_REML_ARC_PATHS = {
    "std.identity.uuid.from_bytes",
    "std.identity.uuid.parse",
    "std.identity.uuid.to_bytes",
    "std.identity.uuid.v4",
    "std.identity.uuid.v7",
    "std.random.int",
}
P50_RANDOM_CRYPTO_IDENTITY_SECOND_C2_COMPLETE = EXECUTION["P50_RANDOM_CRYPTO_IDENTITY_SECOND_AOT_SUMMARY"]["status"] == "PASS"
P50_RANDOM_CRYPTO_IDENTITY_THIRD_REML_ARC_PATHS = {
    "std.random.sample",
    "std.random.secure.bytes",
    "std.random.secure.token",
    "std.random.seeded",
    "std.random.split",
}
P50_RANDOM_CRYPTO_IDENTITY_THIRD_C2_COMPLETE = EXECUTION["P50_RANDOM_CRYPTO_IDENTITY_THIRD_AOT_SUMMARY"]["status"] == "PASS"


def stream_carrier_kind(source_path: str) -> str | None:
    if not source_path.startswith("std.parse.stream."):
        return None
    if ".config" in source_path:
        return "config"
    if ".continuation" in source_path:
        return "continuation"
    if ".feeder" in source_path and ".feeder_error" not in source_path:
        return "feeder"
    if ".feeder_error" in source_path:
        return "outcome"
    if any(
        marker in source_path
        for marker in (".cancel", ".finish", ".resume", ".run_stream")
    ):
        return "outcome"
    return None


def ownership_judgment(
    source_path: str, detail: dict, definition_source_path: str
) -> dict | None:
    if not detail.get("explicitPointerReturn"):
        return None
    signature = detail.get("returnSignature", "")
    inferred = detail.get("inferredAllocationKind")
    if source_path in P50_PLATFORM_TEST_ONLY_REML_ARC_PATHS:
        verified = P50_PLATFORM_TEST_ONLY_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": (
                "P50 platform test-only 001 C2のDarwin arm64 AOTとnegative fixtureがResult outer ARC、DaemonError/EnvError payload、入力borrow、監査eventを検証した"
                if verified
                else "P50 platform test-only 001 C1でResult outer ARC providerへ接続した。Darwin arm64 AOTでのnested payload収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_INTEROP_PLATFORM_REML_ARC_PATHS:
        verified = P50_INTEROP_PLATFORM_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 interop platform C2のnative C fixture、Rust platform unit、Darwin arm64 static-runtime AOTが、Result outer ARC、loader/function共有lease、arena/ForeignValue予算返却、marshal/unmarshal所有権、およびborrow tokenの全callback出口でのgeneration無効化を検証した"
                if verified
                else "P50 interop platform C1で高水準FFI/resource providerへ接続した。Result outer ARCとnested ownerの収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_INTEROP_PLATFORM_SECOND_REML_ARC_PATHS:
        verified = P50_INTEROP_PLATFORM_SECOND_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": (
                "P50 interop platform第2 slice C2のnative C fixture、Rust platform unit、Darwin arm64 static-runtime AOTが、owner回収型Err、open/transferred/closing/closed、borrow limit、deferred close、release callback exactly-onceを検証した"
                if verified
                else "P50 interop platform第2 sliceの5 providerは接続済みだがC2実行証拠が未固定である"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_ERRORS_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_ERRORS_C2_COMPLETE else "gap-c2-evidence",
            "evidenceBasis": "P50 errors C2: AvailabilityError/Result/Diagnostic providers return owned Reml record/ADT graphs; native relayout transfers owned inputs exactly once, borrowed render releases only its conversion temporary, runtime tests cover success/failure and nested fields, and the Darwin arm64 AOT chain exits zero",
            "judgmentStatus": "verified" if P50_ERRORS_C2_COMPLETE else "provisional",
        }
    if source_path in P50_TEXT_PORTABLE_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": (
                "connected-verified"
                if P50_TEXT_PORTABLE_C2_COMPLETE
                else "gap-c2-evidence"
            ),
            "evidenceBasis": (
                "P50 text portable C2のruntime testsと独立Darwin arm64 C AOT consumerが、"
                "parse ResultのOk boxed scalarおよびErr ParseError recordを再帰的に解放し、"
                "入力Str borrowとouter ARCのlast-dropを検証した"
            ),
            "judgmentStatus": (
                "verified" if P50_TEXT_PORTABLE_C2_COMPLETE else "provisional"
            ),
        }
    if source_path in P50_ERRORS_SECOND_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_ERRORS_SECOND_C2_COMPLETE else "gap-c2-evidence",
            "evidenceBasis": "P50 errors second C2: with_context/with_source preserve the 23-field Diagnostic graph, retain borrowed Json/Span children through record construction, consume the input Diagnostic once, and pass runtime plus Darwin arm64 AOT boundary checks",
            "judgmentStatus": "verified" if P50_ERRORS_SECOND_C2_COMPLETE else "provisional",
        }
    if source_path in P50_ERRORS_THIRD_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_ERRORS_THIRD_C2_COMPLETE else "gap-c2-evidence",
            "evidenceBasis": "P50 errors third C2: Result observers return owned boxed Bool without consuming the borrowed ADT, ok/map/map_error return owned core ADTs, unwrap_or transfers the selected owner and releases the unselected value, and runtime plus Darwin arm64 AOT cover both variants and closure selection",
            "judgmentStatus": "verified" if P50_ERRORS_THIRD_C2_COMPLETE else "provisional",
        }
    if source_path in {"std.time.duration.seconds", "std.time.duration.from_millis", "std.time.timezone", "std.time.local"}:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "P13-008 T3/T4: Durationは正規化seconds/nanos record、Timezoneはname/offsetを所有するResult graph。Rust/native testsで境界値・子のretain・error診断metadataのlast-dropを検証し、macOS DEBUG AOTでduration 6/6、zone 28/28のalloc/free一致を確認。JITと他OSは未監査。",
            "judgmentStatus": "verified",
        }
    if source_path in IO_COPY_METADATA_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "Rust strong and native weak providers return the same owned Result/diagnostic/metadata record graph; nested fields are retained by records, field accessors return a new owner, DEBUG native tests balance allocation/free, and normal plus missing-path Reml AOT fixtures exit zero",
            "judgmentStatus": "verified",
        }
    if source_path in IO_RESOURCE_HANDLE_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "native providers return an owned Result containing a Reml foreign-owner resource; opening consumes the path only during the call, the handle retains no borrowed path data, last-drop closes the FILE exactly once, normal/missing/invalid native tests balance allocation/free, and a Reml AOT alias/drop fixture exits zero",
            "judgmentStatus": "verified",
        }
    if source_path in IO_TEXT_OPTIONS_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "native providers return owned Reml records whose fields retain the complete runtime defaults; decode defaults are buffer_size 16384, BOM auto, invalid-sequence error, encode defaults are buffer_size 16384 and no BOM; DEBUG tests balance recursive last-drop and a Reml AOT copy/move fixture exits zero",
            "judgmentStatus": "verified",
        }
    if source_path in IO_BUFFERED_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "native provider returns an owned Result containing a two-field Reml record; the record retains the borrowed Reader and normalized capacity, rejects negative or over-1MiB capacity without retaining the Reader, keeps the resource alive after the caller Reader owner is dropped, and releases the Reader at buffered last-drop; Result propagation consumes the outer owner and a Reml AOT alias/drop fixture exits zero",
            "judgmentStatus": "verified",
        }
    if source_path in IO_READ_LINE_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "native provider mutably borrows BufferedReader only during the call and returns an independently owned Result with a nullable owned Str payload; sequential CRLF, blank, unterminated, and EOF reads preserve earlier lines, invalid UTF-8 and over-1MiB lines return owned IoError graphs, DEBUG allocation/free balances, Result<Option<Str>> lowering preserves the nullable pointer carrier, and a four-read Reml AOT fixture exits zero",
            "judgmentStatus": "verified",
        }
    if source_path in IO_TEXT_STREAM_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "native codecs borrow Reader/Writer and option records only during the call, return independently owned Result payloads, preserve resource handles after success and error, normalize failures to owned Diagnostic records, balance all temporary buffers in DEBUG tests, and pass a Reml AOT result-alias fixture",
            "judgmentStatus": "verified",
        }
    if source_path in IO_SCOPED_RESOURCE_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "native scoped providers borrow path and closure, pass a foreign-owner Reader/Writer only during the callback, invalidate and close the resource on both Ok and Err exits, preserve the independently owned callback Result, reject escaped handles, balance DEBUG allocation/free, and pass a nested Reml AOT copy fixture; borrowed managed values are retained before Result construction",
            "judgmentStatus": "verified",
        }
    if source_path in P50_SYSTEM_PORTABLE_REML_ARC_PATHS:
        verified = P50_SYSTEM_PORTABLE_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": (
                "P50 system portable C2のruntime testsとDarwin arm64 AOTが、AuditEvent/Option/Result/"
                "ConfigCompatibility/Diagnosticのnested owner、入力borrow、ChangeSet sidecar、"
                "122/122 allocation/free収支、Wasm fail-closeを検証した"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_SYSTEM_PORTABLE_SECOND_REML_ARC_PATHS:
        verified = P50_SYSTEM_PORTABLE_SECOND_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": (
                "P50 system portable 002 C2のruntime testsとDarwin arm64 AOTが、"
                "ConfigCompatibility/ResolvedConfigCompatibilityのnested owner、入力borrow、"
                "copy/last-drop、DEBUG allocation/free収支、Wasm fail-closeを検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_IO_SYNC_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_IO_SECOND_C2_COMPLETE else "gap-c2-evidence",
            "evidenceBasis": "P50 io second C2: sync_all/sync_data mutably borrow an open File without consuming or closing it, flush userspace buffers before Darwin descriptor synchronization, return independently owned Result<Unit, IoError>, fail closed for invalid and closed handles, keep the same File usable after success, balance native DEBUG owners, and pass the Darwin arm64 Reml AOT fixture",
            "judgmentStatus": "verified" if P50_IO_SECOND_C2_COMPLETE else "provisional",
        }
    if source_path in P50_IO_FILESYSTEM_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_IO_FILESYSTEM_C2_COMPLETE else "gap-c2-evidence",
            "evidenceBasis": "P50 IO filesystem C2: all seven providers borrow Path arguments and return independently owned Result carriers; read_dir additionally owns a sorted List<PathBuf> and every nested string, native DEBUG tests cover success and rejected side effects, the Darwin arm64 Reml AOT fixture balances every allocation/free, and filesystem Wasm routes fail closed without an artifact",
            "judgmentStatus": "verified" if P50_IO_FILESYSTEM_C2_COMPLETE else "provisional",
        }
    if source_path in P50_IO_FILESYSTEM_SECOND_REML_ARC_PATHS:
        return {
            "carrierClass": (
                "reml-arc-with-unique-payload"
                if source_path == "std.io.fs.temp_dir"
                else "reml-arc"
            ),
            "returnOwnership": "owned",
            "cloneStrategy": (
                "inc_ref-result-and-path-owner; TempDir cleanup token remains unique"
                if source_path == "std.io.fs.temp_dir"
                else "inc_ref"
            ),
            "dropStrategy": (
                "dec_ref-last-path-owner-runs-tempdir-finalizer"
                if source_path == "std.io.fs.temp_dir"
                else "dec_ref-last-owner"
            ),
            "releaseSymbol": "dec_ref",
            "loweringStatus": (
                "connected-verified"
                if P50_IO_FILESYSTEM_SECOND_C2_COMPLETE
                else "gap-c2-evidence"
            ),
            "evidenceBasis": "P50 IO filesystem second C2: all six providers return independently owned Result carriers; bounded reads own Bytes/Str payloads, walk owns its sorted List<PathBuf> graph, close owns Unit/IoError results after consuming File or TempDir, and TempDir attaches its exactly-once recursive cleanup token to the shared path string owner so nominal Result relayout preserves finalization. Native DEBUG tests and Darwin arm64 Reml AOT balance every owner; WASI availability is promoted only where direct compile/run evidence exists.",
            "judgmentStatus": (
                "verified" if P50_IO_FILESYSTEM_SECOND_C2_COMPLETE else "provisional"
            ),
        }
    if source_path in P50_PLATFORM_TEST_ONLY_SECOND_REML_ARC_PATHS:
        verified = P50_PLATFORM_TEST_ONLY_SECOND_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": (
                "P50 platform test-only 002 C2のDarwin arm64 AOTとnegative fixtureがResult/SignalDetail outer ARC、nested payload、入力borrow、監査またはfail-closeを検証した"
                if verified
                else "P50 platform test-only 002 C1でResult/SignalDetail outer ARC providerへ接続した。Darwin arm64 AOTでのnested payload収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_RANDOM_CRYPTO_IDENTITY_REML_ARC_PATHS:
        verified = P50_RANDOM_CRYPTO_IDENTITY_C2_COMPLETE
        return {
            "carrierClass": "reml-arc-with-unique-payload"
            if source_path == "std.crypto.digest.hasher"
            else "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref-result; Hasher foreign payload remains unique",
            "dropStrategy": "dec_ref-last-owner; Hasher payload release is exactly once",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": (
                "P50 random/crypto/identity C2のprovider testsとDarwin arm64 AOTが、"
                "Result outer ARC、Digest/CryptoError payload、Hasher foreign-ownerの一回終端、"
                "owned string、入力borrow、49/49 allocation/free収支を検証した"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_RANDOM_CRYPTO_IDENTITY_SECOND_REML_ARC_PATHS:
        verified = P50_RANDOM_CRYPTO_IDENTITY_SECOND_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": (
                "P50 random/crypto/identity 002 C2のprovider testsとDarwin arm64 AOTが、"
                "UUID Result/String/Bytesとrandom.int Resultのowned graph、Uuid nominal aliasの"
                "reml_string_t変換、Rng mutable borrow、owner収支、Wasm fail-closeを検証した"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_RANDOM_CRYPTO_IDENTITY_THIRD_REML_ARC_PATHS:
        verified = P50_RANDOM_CRYPTO_IDENTITY_THIRD_C2_COMPLETE
        return {
            "carrierClass": "reml-arc-with-unique-payload"
            if source_path in {"std.random.seeded", "std.random.split"}
            else "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref; Rng foreign payload state remains unique",
            "dropStrategy": "dec_ref-last-owner; Rng registry cleanup and nested payload release are exactly once",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": (
                "P50 random/crypto/identity 003 C2のprovider testsとDarwin arm64 AOTが、"
                "seeded/split Rng、sample List、secure Result/SecretBytes/SecretTextのowned graph、"
                "shuffle mutable borrow、owner収支、境界エラー、Wasm fail-closeを検証した"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_IO_FILESYSTEM_THIRD_REML_ARC_PATHS:
        is_resource_result = source_path in {
            "std.io.stream.open_reader",
            "std.io.stream.open_writer",
        }
        return {
            "carrierClass": (
                "reml-arc-with-unique-payload" if is_resource_result else "reml-arc"
            ),
            "returnOwnership": "owned",
            "cloneStrategy": (
                "inc_ref-result-only; File payload clone forbidden"
                if is_resource_result
                else "inc_ref"
            ),
            "dropStrategy": (
                "dec_ref-result-last-owner-closes-file"
                if is_resource_result
                else "dec_ref-last-owner"
            ),
            "releaseSymbol": "dec_ref",
            "loweringStatus": (
                "connected-verified"
                if P50_IO_FILESYSTEM_THIRD_C2_COMPLETE
                else "gap-c2-evidence"
            ),
            "evidenceBasis": "P50 IO filesystem third C2: open_reader/open_writer return owned Result carriers with a unique File foreign-owner payload; write_bytes returns an independent Result<Unit, IoError>, closes its File on all exits, and gives a write failure precedence over close failure. Native tests cover short/exact/partial/WriteZero behavior, while Darwin arm64 AOT exercises all eight slice APIs with balanced owners and WASI compilation fails closed.",
            "judgmentStatus": (
                "verified" if P50_IO_FILESYSTEM_THIRD_C2_COMPLETE else "provisional"
            ),
        }
    # P50 の 3 引数版は現行の write_text_with_options に対応する。
    # 現行の 2 引数版 write_text に過去の C2 判定を流用しない。
    options_writer = (
        source_path == "std.io.write_text_with_options"
        and definition_source_path == "runtime/native/src/std_io_exports.c"
        and signature == "REML_WEAK void* reml_std_io_write_text(void* path, reml_string_t text, void* options)"
    )
    if source_path in P50_IO_FILESYSTEM_FOURTH_REML_ARC_PATHS or options_writer:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": (
                "connected-verified"
                if P50_IO_FILESYSTEM_FOURTH_C2_COMPLETE
                else "gap-c2-evidence"
            ),
            "evidenceBasis": "P50 IO/filesystem/path fourth C2: write_text returns an independent Result<Unit, IoError> after borrowing Path, Str, and FileOptions; lexical path providers return independent List/Option/Result graphs or nullable owned values. Native negative and owner tests plus the Darwin arm64 Reml AOT fixture cover all eight slice APIs, balance 42/42 allocations, and keep WASI fail-closed.",
            "judgmentStatus": (
                "verified" if P50_IO_FILESYSTEM_FOURTH_C2_COMPLETE else "provisional"
            ),
        }
    if source_path in P50_IO_FILESYSTEM_FIFTH_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": (
                "connected-verified"
                if P50_IO_FILESYSTEM_FIFTH_C2_COMPLETE
                else "gap-c2-evidence"
            ),
            "evidenceBasis": "P50 IO/filesystem/path fifth C2: parse and resolve_under borrow their inputs and return independent Result graphs. Empty/NUL input, absolute child, parent traversal, Darwin arm64 AOT owner balance, and WASI fail-close must be demonstrated before verification.",
            "judgmentStatus": (
                "verified" if P50_IO_FILESYSTEM_FIFTH_C2_COMPLETE else "provisional"
            ),
        }
    if source_path in P50_PORTABLE_NET_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": (
                "connected-verified"
                if P50_PORTABLE_NET_C2_COMPLETE
                else "gap-c2-evidence"
            ),
            "evidenceBasis": "P50 portable net first C2: parse and resolver providers borrow every input for the call and publish independently owned Result graphs; URL resolve also returns an independently owned Url result. Focused native tests cover success, malformed input, cancellation/deadline, localhost bounds, relative URL resolution, and the Darwin arm64 Reml AOT fixture balances owners while WASI resolver routes fail closed.",
            "judgmentStatus": (
                "verified" if P50_PORTABLE_NET_C2_COMPLETE else "provisional"
            ),
        }
    if source_path in P50_PORTABLE_OBSERVABILITY_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": (
                "connected-verified"
                if P50_PORTABLE_OBSERVABILITY_C2_COMPLETE
                else "gap-c2-evidence"
            ),
            "evidenceBasis": "P50 portable observability C2: eight providers return independent Result graphs; persistent LogEvent owners are borrowed by builders and converted into independently owned event results, while emit/flush return owned Unit or LogError results. Focused runtime tests cover redaction, finite limits, FIFO retry and deadline preservation; Darwin arm64 Reml AOT exercises all direct symbols and Wasm availability fails closed.",
            "judgmentStatus": (
                "verified" if P50_PORTABLE_OBSERVABILITY_C2_COMPLETE else "provisional"
            ),
        }
    if source_path in P50_IO_REML_ARC_PATHS:
        is_resource_result = source_path in {"std.io.open", "std.io.create"}
        return {
            "carrierClass": "reml-arc-with-unique-payload" if is_resource_result else "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref-result-only; File payload clone forbidden" if is_resource_result else "inc_ref",
            "dropStrategy": "dec_ref-result-last-owner-closes-file" if is_resource_result else "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_IO_C2_COMPLETE else "gap-c2-evidence",
            "evidenceBasis": "P50 io C2: open/create return an owned Result containing a unique foreign-owner File whose descriptor closes exactly once at last drop; log_io borrows event/path/duration/sink, invokes the sink exactly once, and returns an owned Result<Unit, Diagnostic>; native DEBUG tests balance allocation/free and the Darwin arm64 Reml AOT fixture covers all three values",
            "judgmentStatus": "verified" if P50_IO_C2_COMPLETE else "provisional",
        }
    if source_path in NET_URL_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "parse/build return an owned Result whose Ok payload is a Reml foreign owner; the URL registry entry is removed exactly once at last drop, Err diagnostics recursively release their fields, canonical Url source identity survives alias expansion for generated retain/release, to_text returns an independent reml_string_t value, and the Reml native AOT alias/drop fixture exits zero",
            "judgmentStatus": "verified",
        }
    if source_path in NET_HTTP_RESPONSE_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "request borrows Client and Request only for the call and returns an owned Result; Response recursively owns body, headers, and status, HttpError recursively owns its optional NetError cause and foreign-owner URL, normal and refused-connection tests close nested owners, and the loopback Reml native AOT fixture releases Result aliases, Request, Client, and parsed URL",
            "judgmentStatus": "verified",
        }
    if source_path in NET_UDP_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "bind returns an owned Result containing a Reml foreign-owner UdpSocket; send_to and recv_from borrow all inputs for the call, recv_from returns an owned Datagram graph, close is idempotent while last-drop provides the fallback, invalid paths return owned errors, and the Reml native AOT roundtrip covers all four surfaces",
            "judgmentStatus": "verified",
        }
    if source_path in NET_TCP_STREAM_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "connect returns an owned Result containing a Reml foreign-owner TcpStream; read, write, shutdown, and close borrow their inputs for the call and return independent owned Results; last-drop closes an unclosed stream, explicit close plus owner drop does not double-close, invalid paths return owned errors, ShutdownMode uses fixed ABI tags, and the Reml native AOT roundtrip covers all five surfaces",
            "judgmentStatus": "verified",
        }
    if source_path in NET_TCP_LISTENER_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "listen returns an owned Result containing a Reml foreign-owner TcpListener; accept borrows the listener and returns an owned tuple that recursively owns the accepted foreign-owner TcpStream and SocketAddr; last-drop closes an unclosed listener, explicit close plus owner drop does not double-close, invalid paths return owned errors, and the Reml native AOT fixture covers all three surfaces",
            "judgmentStatus": "verified",
        }
    if source_path == "std.parse.parse_i64":
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "the strong native C provider returns a non-null owned Result whose Ok boxed Int and Err boxed String payloads are recursively released by the outer ADT last-drop; canonical-symbol integration tests cover retained aliases, normal, empty, overflow, embedded-NUL, and invalid text, the explicit ABI contract fixes Copy reml_string_t input and Owned result, and backend generic aggregate drop is verified",
            "judgmentStatus": "verified",
        }
    if source_path == "std.parse.parse_limits.new":
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "reml_std_parse_parse_limits_retain_v1",
            "dropStrategy": "reml_std_parse_parse_limits_release_v1-last-owner",
            "releaseSymbol": "reml_std_parse_parse_limits_release_v1",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "the constructor validates all five non-negative axes before registering an Arc handle; generated ParseLimits lifecycle lowering uses the checked typed retain/release ABI, RunConfig snapshots the limits, and focused tests cover retain, last release, stale and null handles",
            "judgmentStatus": "verified",
        }
    if source_path in PARSE_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "lexer_spec.decode and parse_f64 return independently owned Result graphs; location.map and location.merge borrow their inputs and return owned records whose nested fields are retained exactly once; stream.rest_v2 returns independent owned Bytes; lexer_output.to_json is the sixth slice surface and uses the separate reml_string_t/reml_parse_string_release buffer contract; normal, invalid, alias/drop, and Reml native AOT evidence cover the family",
            "judgmentStatus": "verified",
        }
    if source_path in INTEROP_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "safe and DSL bind_library return owned Result graphs containing a library record whose OS handle is a foreign-owner closed by last-drop; ptr and const_ptr borrow an FfiType descriptor, return a new owned ADT that retains the inner descriptor exactly once, reject invalid inputs before allocation, and release the nested owner at outer last-drop; fn_sig borrows its type array and return type and returns an owned record retaining both; bind_fn borrows library, symbol, and signature and returns an owned Result closure whose environment retains the library record until the raw function is dropped; native unit and Reml AOT cover descriptor construction, success, missing library/symbol, unsupported signature, copy/drop, and call-after-open-result-drop",
            "judgmentStatus": "verified",
        }
    if source_path in DB_MIGRATION_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "the three producer surfaces return owned Result graphs whose Rust MigrationPlan, MigrationCost, and BackupHandle payloads use Reml foreign-owner values; diff_to_table returns an independent owned Table, verify_migration returns an owned Result with ordinary Reml payloads, and rollback_migration borrows BackupHandle while returning an independent owned Result; dedicated feature-enabled runtime and native ABI tests cover normal, retained-input, invalid, and cleanup paths, while backend tests prove generic aggregate drop",
            "judgmentStatus": "verified",
        }
    if source_path in TOOLS_TEST_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "all std.tools.test constructors return owned Reml ADT/tuple/record graphs that retain borrowed nested inputs; assertion, snapshot, table, fuzz, and parser consumers borrow inputs and return independently owned Result graphs; runtime tests cover nested foreign-owner last-drop and normal/error cleanup, while a Reml AOT source-projection fixture proves generic TestMatcher, ParserExpectation, ParserCase, and Result copy/drop lowering",
            "judgmentStatus": "verified",
        }
    if source_path in MATH_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "numeric providers borrow iterator/list inputs, return independently owned Option/Iter/Result graphs, balance temporary record/list/map fields after aggregate retention, release LinearModel float fields at recursive last-drop, preserve inputs across normal/error calls, and pass an all-nine-surface Reml native AOT lifecycle fixture",
            "judgmentStatus": "verified",
        }
    if source_path in PATH_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "from_string returns an independent boxed Path owner; PathStyle constants materialize fresh caller-owned ADTs; normalize_path_str, join_paths_str, path, sandbox_path, and is_safe_symlink return owned graphs on normal and error exits. The Darwin arm64 Reml AOT fixtures prove generic Result, Path, PathBuf, PathStyle, PathError, and PathSecurityError scope release, including ordinary, safe-relative-symlink, and traversal-error branches.",
            "judgmentStatus": "verified",
        }
    if source_path in SYSTEM_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "environment.get copies ambient bytes into an independent owned Option string; flags.parse borrows CliSpec and argv and returns an owned Result whose CliValues payload is a Reml foreign-owner; flags.get_arg borrows that owner and returns an independent owned Some string or null None; native/runtime tests cover environment mutation, parse success/error, lookup hit/miss, and exact last-drop, while a three-surface Reml native AOT fixture proves generic copy/drop lowering",
            "judgmentStatus": "verified",
        }
    if source_path in P50_TEXT_THIRD_UNIQUE_PATHS:
        return {
            "carrierClass": "foreign-unique-owner",
            "returnOwnership": "owned",
            "cloneStrategy": "forbidden",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_TEXT_THIRD_C2_COMPLETE else "contract-projected",
            "evidenceBasis": "decoder returns a unique RuntimeUtf8Decoder owner; focused runtime tests and the independent C AOT consumer cover split chunks, terminal failures, double finish, and final owner release" if P50_TEXT_THIRD_C2_COMPLETE else "decoder returns a unique RuntimeUtf8Decoder owner; C1 fixes the terminal state machine and last-drop release ABI, while independent AOT lifecycle accounting remains a C2 obligation",
            "judgmentStatus": "verified" if P50_TEXT_THIRD_C2_COMPLETE else "provisional",
        }
    if source_path in P50_TEXT_THIRD_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_TEXT_THIRD_C2_COMPLETE else "contract-projected",
            "evidenceBasis": "encode returns owned Bytes and feed/finish return owned Result graphs; runtime tests and the independent C AOT consumer release normal, invalid, limit, stale, and terminal results without leaks" if P50_TEXT_THIRD_C2_COMPLETE else "encode returns owned Bytes and feed/finish return owned Result graphs; C1 fixes provider ownership while independent AOT copy/drop and failure-path accounting remain C2 obligations",
            "judgmentStatus": "verified" if P50_TEXT_THIRD_C2_COMPLETE else "provisional",
        }
    if source_path in P50_TEXT_TEST_ONLY_FIRST_UNIT_PATHS:
        return {
            "carrierClass": "null-unit",
            "returnOwnership": "not-applicable-unit",
            "cloneStrategy": "none",
            "dropStrategy": "none",
            "releaseSymbol": None,
            "loweringStatus": "connected-verified" if P50_TEXT_TEST_ONLY_FIRST_C2_COMPLETE else "contract-projected",
            "evidenceBasis": "push_str mutably borrows the unique TextBuilder, returns physical NULL Unit, and the independent C AOT consumer proves successful mutation, stale no-op behavior, and balanced final owner release" if P50_TEXT_TEST_ONLY_FIRST_C2_COMPLETE else "push_str mutably borrows the unique TextBuilder and returns physical NULL Unit; independent C AOT mutation and stale-state evidence remains a C2 obligation",
            "judgmentStatus": "verified" if P50_TEXT_TEST_ONLY_FIRST_C2_COMPLETE else "provisional",
        }
    if source_path in P50_TEXT_TEST_ONLY_FIRST_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_TEXT_TEST_ONLY_FIRST_C2_COMPLETE else "contract-projected",
            "evidenceBasis": "as_bytes and from_list return independent owned Bytes while decode_utf8 returns an owned Result graph; focused runtime tests and the independent C AOT consumer cover normal, range, invalid UTF-8 offset, and balanced release paths" if P50_TEXT_TEST_ONLY_FIRST_C2_COMPLETE else "as_bytes and from_list return independent owned Bytes while decode_utf8 returns an owned Result graph; independent C AOT copy/drop and failure-path accounting remain C2 obligations",
            "judgmentStatus": "verified" if P50_TEXT_TEST_ONLY_FIRST_C2_COMPLETE else "provisional",
        }
    if source_path in P50_TEXT_TEST_ONLY_SECOND_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_TEXT_TEST_ONLY_SECOND_C2_COMPLETE else "contract-projected",
            "evidenceBasis": "from_slice copies the borrowed UTF-8 range into an independent owned Bytes graph; the independent C AOT consumer mutates the source after the call, observes the original bytes, and releases the owner exactly once" if P50_TEXT_TEST_ONLY_SECOND_C2_COMPLETE else "from_slice copies the borrowed UTF-8 range into an independent owned Bytes graph; independent C AOT copy/drop accounting remains a C2 obligation",
            "judgmentStatus": "verified" if P50_TEXT_TEST_ONLY_SECOND_C2_COMPLETE else "provisional",
        }
    if source_path in P50_TEXT_TEST_ONLY_THIRD_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null" if source_path == "std.text.char_at" else "owned-result",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_TEXT_TEST_ONLY_THIRD_C2_COMPLETE else "contract-projected",
            "evidenceBasis": "char_at returns an owned boxed Char or NULL, while doc.extract returns an owned Result graph containing public DocPage and DocItem records; focused runtime tests and the independent C AOT consumer cover scalar indices, bounds, render borrowing, HTML escaping, recursive nested ownership, and final release" if P50_TEXT_TEST_ONLY_THIRD_C2_COMPLETE else "char_at returns an owned boxed Char or NULL and doc.extract returns an owned Result graph containing public DocPage and DocItem records; independent C AOT lifecycle accounting remains a C2 obligation",
            "judgmentStatus": "verified" if P50_TEXT_TEST_ONLY_THIRD_C2_COMPLETE else "provisional",
        }
    if source_path in P50_TEXT_TEST_ONLY_FOURTH_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-result",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_TEXT_TEST_ONLY_FOURTH_C2_COMPLETE else "contract-projected",
            "evidenceBasis": "run_doctest returns an owned Result<Unit, DocError> graph and log_grapheme_stats returns an owned Result containing the public 15-field GraphemeStats record; focused runtime tests and the independent C AOT consumer cover success, malformed borrowed inputs, nested record inspection, and final recursive release" if P50_TEXT_TEST_ONLY_FOURTH_C2_COMPLETE else "run_doctest and log_grapheme_stats return owned Result graphs; independent C AOT lifecycle accounting remains a C2 obligation",
            "judgmentStatus": "verified" if P50_TEXT_TEST_ONLY_FOURTH_C2_COMPLETE else "provisional",
        }
    if source_path in P50_TEXT_TEST_ONLY_FIFTH_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_TEXT_TEST_ONLY_FIFTH_C2_COMPLETE else "contract-projected",
            "evidenceBasis": "pretty combinators clone borrowed immutable Doc graphs into independently owned foreign owners, cst_printer returns an owned nominal token, and focused runtime plus independent C AOT tests prove input reuse, layout semantics, mismatch fail-close, and final release" if P50_TEXT_TEST_ONLY_FIFTH_C2_COMPLETE else "pretty Doc and CstPrinter providers return owned foreign owners; independent C AOT lifecycle accounting remains a C2 obligation",
            "judgmentStatus": "verified" if P50_TEXT_TEST_ONLY_FIFTH_C2_COMPLETE else "provisional",
        }
    if source_path in P50_TEXT_TEST_ONLY_SIXTH_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_TEXT_TEST_ONLY_SIXTH_C2_COMPLETE else "contract-projected",
            "evidenceBasis": "pretty.text returns an owned Doc owner, regex.run returns an owned RegexMatch record graph, and replace returns an owned Result<Str,UnicodeError> graph; focused runtime and independent C AOT tests prove borrowing, nested cleanup, negative paths, and final release" if P50_TEXT_TEST_ONLY_SIXTH_C2_COMPLETE else "pretty.text, regex.run, and replace return owned Reml graphs; independent C AOT lifecycle accounting remains a C2 obligation",
            "judgmentStatus": "verified" if P50_TEXT_TEST_ONLY_SIXTH_C2_COMPLETE else "provisional",
        }
    if source_path in P50_TEXT_TEST_ONLY_SEVENTH_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null" if source_path.endswith("char_at") else "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_TEXT_TEST_ONLY_SEVENTH_C2_COMPLETE else "contract-projected",
            "evidenceBasis": "string.char_at returns an owned boxed Char or NULL and filter_registry.empty returns an owned opaque foreign owner; focused runtime and independent C AOT tests prove scalar bounds, nominal owner tagging, shared retain/release, and final payload cleanup" if P50_TEXT_TEST_ONLY_SEVENTH_C2_COMPLETE else "string.char_at and filter_registry.empty return owned Reml ARC carriers; independent C AOT lifecycle accounting remains a C2 obligation",
            "judgmentStatus": "verified" if P50_TEXT_TEST_ONLY_SEVENTH_C2_COMPLETE else "provisional",
        }
    if source_path in P50_TEXT_TEST_ONLY_EIGHTH_REML_ARC_PATHS:
        is_grapheme_sequence = source_path == "std.text.unicode.grapheme.graphemes"
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned" if is_grapheme_sequence else "owned-result",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if P50_TEXT_TEST_ONLY_EIGHTH_C2_COMPLETE else "contract-projected",
            "evidenceBasis": "graphemes returns an owned foreign GraphemeSeq owner and normalize, prepare_identifier, and to_casefold return recursively owned Result<Str,UnicodeError> graphs; focused runtime and independent C AOT tests prove retain/release, success and invalid-form/non-NFC/bidi failure cleanup, and final release" if P50_TEXT_TEST_ONLY_EIGHTH_C2_COMPLETE else "graphemes and the three Unicode Result APIs return owned Reml ARC carriers; independent C AOT lifecycle accounting remains a C2 obligation",
            "judgmentStatus": "verified" if P50_TEXT_TEST_ONLY_EIGHTH_C2_COMPLETE else "provisional",
        }
    if source_path in TEXT_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "builder.new returns a Reml foreign-owner whose last-drop releases its boxed text state; finish consumes the shared logical builder state and returns an independent owned string while the handle remains safely droppable; find borrows text and TextPattern and returns an owned boxed ByteIndex or null None; split_whitespace returns an independent owned List retaining every boxed token; native/runtime tests and a three-surface Reml native AOT fixture cover copy/drop, hit/miss, empty input, and nested token cleanup",
            "judgmentStatus": "verified",
        }
    if source_path in TIME_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-result",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "now and monotonic_now return owned Result graphs whose Timestamp record owns normalized boxed nanos/seconds; native DEBUG tests prove copy/drop, exact aggregate cleanup, deterministic distinct wall/monotonic sources, and owned error cleanup; a two-surface Reml native AOT fixture proves generic Result/Timestamp copy and scope release; domain-tagged opaque Timestamp convergence remains explicitly assigned to P12c",
            "judgmentStatus": "verified",
        }
    if source_path in P50_ENCODE_FIRST_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "P50 encode first-values C2のRust unitとmacOS arm64 LLVM AOTが、generic ARC Json/Manifest owner、boxed reml_value ABI、scalar failure、array/object入力独立性と安定順、owned Set、完全なDslEntry nested graph、invalid child cleanupおよびDEBUG carrier allocation/free均衡を検証した",
            "judgmentStatus": "verified",
        }
    if source_path in P50_ENCODE_SECOND_REML_ARC_PATHS:
        verified = P50_ENCODE_SECOND_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 encode second-values C2のRust unitとmacOS arm64 LLVM AOTが、Manifest/Result/Listのgeneric ARC、boxed generic引数、nested graph cleanup、invalid入力、およびDEBUG allocation/free均衡を検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_ENCODE_SECOND_TYPED_ARC_PATHS:
        verified = P50_ENCODE_SECOND_C2_COMPLETE
        release = P50_ENCODE_SECOND_TYPED_ARC_PATHS[source_path]
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": release.replace("release", "retain"),
            "dropStrategy": "last-owner-release",
            "releaseSymbol": release,
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 encode second-values C2のRust unitとmacOS arm64 LLVM AOTが、Schema、SchemaVersion、CompatibilityResultの型別registry ownerと生成された専用retain/release loweringを検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_ENCODE_THIRD_REML_ARC_PATHS:
        verified = P50_ENCODE_THIRD_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 encode third-values C2のRust unitとmacOS arm64 LLVM AOTが、SchemaDiff/ChangeSet/Result aggregate、typed Schema result adapter、入力独立性、typed failure、audit metadata、nested cleanup、DEBUG allocation/free均衡を検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_ENCODE_THIRD_TYPED_ARC_PATHS:
        verified = P50_ENCODE_THIRD_C2_COMPLETE
        release = P50_ENCODE_THIRD_TYPED_ARC_PATHS[source_path]
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": release.replace("release", "retain"),
            "dropStrategy": "last-owner-release",
            "releaseSymbol": release,
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 encode third-values C2のRust unitとmacOS arm64 LLVM AOTが、Patch/Schema/ColumnStatsの型別registry owner、Result/Option内Schema adapter、専用retain/release lowering、stale handle拒否を検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_ENCODE_FOURTH_REML_ARC_PATHS:
        verified = P50_ENCODE_FOURTH_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 encode fourth-values C2のRust unitとmacOS arm64 LLVM AOTが、transform Result/TransformError aggregate、exact schema isomorphism、入力独立性、安定error codeおよびDEBUG allocation/free均衡を検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_ENCODE_FOURTH_TYPED_ARC_PATHS:
        verified = P50_ENCODE_FOURTH_C2_COMPLETE
        release = P50_ENCODE_FOURTH_TYPED_ARC_PATHS[source_path]
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": release.replace("release", "retain"),
            "dropStrategy": "last-owner-release",
            "releaseSymbol": release,
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 encode fourth-values C2のRust unitとmacOS arm64 LLVM AOTが、Patch/Schema/ColumnStatsの型別registry owner、入力owner独立性、nested stats解放、専用retain/release loweringおよびstale handle拒否を検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_ENCODE_FIFTH_REML_ARC_PATHS:
        verified = P50_ENCODE_FIFTH_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 encode fifth-values C2のRust unitとmacOS arm64 LLVM AOTが、QualityReportとQualityViolation/Diagnostic nested graph、data-major/rule-minor callback順序、owned iterator解放、closure temporary解放およびDEBUG allocation/free均衡を検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_PORTABLE_ENCODING_REML_ARC_PATHS:
        verified = P50_PORTABLE_ENCODING_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 portable encoding C2がResult/List/Option/errorのowned aggregate、失敗時の非部分公開、runtime unitおよびDarwin arm64 AOTのgeneric ARC loweringを検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_PORTABLE_ENCODING_HANDLE_PATHS:
        verified = P50_PORTABLE_ENCODING_C2_COMPLETE
        return {
            "carrierClass": "unique-owned-handle",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "forbidden",
            "dropStrategy": "scope-release",
            "releaseSymbol": "reml_std_encode_csv_reader_release_v1",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 portable encoding C2がCsvReaderのchecked handle、cross-kind/stale拒否、terminal stateおよび明示releaseを検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_PORTABLE_ENCODING_SECOND_REML_ARC_PATHS:
        verified = P50_PORTABLE_ENCODING_SECOND_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 portable encoding第2 slice C2がCSV/hex/JSON Result aggregateとtyped Json ownerの失敗時非部分公開、runtime unitおよびDarwin arm64 AOTのgeneric ARC loweringを検証する",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_PORTABLE_ENCODING_SECOND_HANDLE_PATHS:
        verified = P50_PORTABLE_ENCODING_SECOND_C2_COMPLETE
        return {
            "carrierClass": "unique-owned-handle",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "forbidden",
            "dropStrategy": "scope-release",
            "releaseSymbol": "reml_std_encode_json_decoder_release_v1",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 portable encoding第2 slice C2がJsonDecoderのchecked handle、terminal state、stale/cross-kind拒否および明示releaseを検証する",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_PORTABLE_ENCODING_THIRD_REML_ARC_PATHS:
        verified = P50_PORTABLE_ENCODING_THIRD_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 portable encoding第3 slice C2がJSON Result aggregate、typed Json owner、stream read/writeの失敗時非部分公開、runtime unitおよびDarwin arm64 AOTのgeneric ARC loweringを検証する",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_PORTABLE_ENCODING_THIRD_HANDLE_PATHS:
        verified = P50_PORTABLE_ENCODING_THIRD_C2_COMPLETE
        return {
            "carrierClass": "unique-owned-handle",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "forbidden",
            "dropStrategy": "scope-release",
            "releaseSymbol": "reml_std_encode_json_encoder_release_v1",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": "P50 portable encoding第3 slice C2がJsonEncoderのchecked handle、terminal state、stale/cross-kind拒否および明示releaseを検証する",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in ITER_COLLECTOR_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "explicit v3 ABI borrows Iter and returns an owned Result; successful collection builds an independent persistent List that retains every element, invalid input returns an owned stable Err, and native AOT proves Result copy/drop plus source/Iter cleanup",
            "judgmentStatus": "verified",
        }
    if source_path in P50_COLLECTIONS_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "P50 collections C2 Rust and macOS arm64 static-runtime AOT tests cover owned success/error graphs, nested Iter/List/Vec/Map/Set/Table payload cleanup, duplicate-key payload retention, persistent List independence, short-circuit terminals and exactly-once foreign builder release",
            "judgmentStatus": "verified",
        }
    if source_path in P50_CONCURRENCY_FIRST_REML_ARC_PATHS:
        verified = P50_CONCURRENCY_FIRST_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 concurrency先頭slice C2のRust unitとmacOS arm64 static-runtime AOTが、Atomic value owner移送、MemoryOrder拒否、Sender/Receiver共有state、full/empty/closed/cancelledの分離、未送信値保持、nested Result/record/tuple dropおよびDEBUG allocation/free均衡を検証した"
                if verified
                else "P50 concurrency先頭slice C1でAtomic foreign ownerとbounded channel共有stateへ接続した。native AOT収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_CONCURRENCY_SECOND_REML_ARC_PATHS:
        verified = P50_CONCURRENCY_SECOND_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 concurrency第2 slice C2のRust unitとmacOS arm64 static-runtime AOTが、try Result、Receiver/上流stream/callback retain、filter/map/buffer/collectの値移送、cancel/errorの部分List解放、nested Result/List/foreign-owner dropおよびDEBUG allocation/free均衡を検証した"
                if verified
                else "P50 concurrency第2 slice C1でtry ResultとAsyncStream foreign owner graphへ接続した。native AOT収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_CONCURRENCY_THIRD_REML_ARC_PATHS:
        verified = P50_CONCURRENCY_THIRD_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 concurrency第3 slice C2のRust unitとmacOS arm64 static-runtime AOTが、next/pipe値移送、Permitのpermit返却、MutexGuard/ReadGuardのunlock、Deadline分類、Once exactly-once、nested Result/foreign-owner dropおよびDEBUG allocation/free均衡を検証した"
                if verified
                else "P50 concurrency第3 slice C1でstream pull/pipeとsync guard/permit foreign owner graphへ接続した。native AOT収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_CONCURRENCY_FOURTH_REML_ARC_PATHS:
        verified = P50_CONCURRENCY_FOURTH_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 concurrency第4 slice C2のRust unitとmacOS arm64 static-runtime AOTが、RwLock/WriteGuard unlock、Semaphore/Barrier世代、scope-linked cancellation、race result retain、deadline callback Result伝播、nested Result/foreign-owner dropおよびDEBUG allocation/free均衡を検証した"
                if verified
                else "P50 concurrency第4 slice C1でsync producerとtask cancellation/race/deadline foreign owner graphへ接続した。native AOT収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_CONCURRENCY_ACTOR_REML_ARC_PATHS:
        verified = P50_CONCURRENCY_ACTOR_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 actor test-only 003 C2のRust unitとmacOS arm64 static-runtime AOTが、generic message retain/release、decoder exactly-once、typed endpoint tuple、metrics weak subscription、6 field snapshot、nested Result/record/foreign-owner dropおよびDEBUG allocation/free均衡を検証した"
                if verified
                else "P50 actor test-only 003 C1でactor mailbox、typed channel、metrics subscriptionの3 owner graphへ接続した。native AOT収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_CONCURRENCY_ACTOR_RESOURCE_REML_ARC_PATHS:
        verified = P50_CONCURRENCY_ACTOR_RESOURCE_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 actor/resource test-only 001 C2のRust unitとmacOS arm64 static-runtime AOTが、metrics Result snapshot、actor callback/state保持、ActorRef message移送、CpuQuota/MemoryLimit opaque owner、normalized nested quota、ResourceLimitErrorおよびDEBUG allocation/free均衡を検証した"
                if verified
                else "P50 actor/resource test-only 001 C1でmetrics snapshot、actor callback/state、resource opaque/nested owner graphへ接続した。native AOT収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_CONCURRENCY_RESOURCE_STREAM_REML_ARC_PATHS:
        verified = P50_CONCURRENCY_RESOURCE_STREAM_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-scalar",
            "cloneStrategy": "inc_ref-or-copy",
            "dropStrategy": "dec_ref-last-owner-or-none",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 resource/finite-stream test-only 005 C2のRust unitとmacOS arm64 static-runtime AOTが、MemoryLimit opaque owner、resolved/set nested record、slice入力独立性、finite source/buffer/batch owner移送、demand境界、二重close、close後request、scalar completedおよびDEBUG allocation/free均衡を検証した"
                if verified
                else "P50 resource/finite-stream test-only 005 C1でresource Result/recordとfinite stream/batch owner graphへ接続した。native AOT収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_CONCURRENCY_STREAM_TASK_REML_ARC_PATHS:
        verified = P50_CONCURRENCY_STREAM_TASK_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 stream/task test-only 006 C2のRust unitとmacOS arm64 static-runtime AOTが、StreamBatch独立List、plan/resource-limit decorator、mapped Future、single-join Task、nested owner dropおよびDEBUG allocation/free均衡を検証した"
                if verified
                else "P50 stream/task test-only 006 C1でStreamBatch、decorator、Future.map、join_task owner graphへ接続した。native AOT収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_CONCURRENCY_TASK_LIFECYCLE_REML_ARC_PATHS:
        verified = P50_CONCURRENCY_TASK_LIFECYCLE_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 task lifecycle test-only 004 C2のRust unitとmacOS arm64 static-runtime AOTが、Sleep/Timeout Future、single-join Task、supervision metadata、TaskScope child join/cancel、boxed scope ID検証、nested foreign owner dropおよびDEBUG allocation/free均衡を検証した"
                if verified
                else "P50 task lifecycle test-only 004 C1でFuture/Task/TaskScope owner graphへ接続した。native AOT収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path == "std.concurrency.actor.in_memory_system":
        verified = P50_CONCURRENCY_ACTOR_C2_COMPLETE
        return {
            "carrierClass": "unique-owned-handle",
            "returnOwnership": "owned",
            "cloneStrategy": "forbidden",
            "dropStrategy": "scope-release",
            "releaseSymbol": "reml_std_concurrency_actor_system_drop_v1",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 actor test-only 003 C2のnative AOTがActorSystem登録制tokenの生成、明示release、二重解放fail-closedを検証した"
                if verified
                else "P50 actor test-only 003 C1でActorSystem unique registry tokenへ接続した。native AOT lifecycleはC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_COLLECTIONS_SECOND_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "P50 collections第2 slice C2のRust unitとmacOS arm64 static-runtime AOTが、List remove/slice/to_iterのsource drop後の独立owner、Map keys/valuesの安定順序、merge resolver exactly-once、merge/remove後の入力Map不変、nested tuple/List/Iter/Map payloadの個別dropを検証した",
            "judgmentStatus": "verified",
        }
    if source_path in P50_COLLECTIONS_THIRD_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null" if source_path.endswith(".pop") else "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "P50 collections第3 slice C2のRust unitとmacOS arm64 static-runtime AOTが、Set intersection/unionの安定順序と入力drop後の独立owner、Vec popの格納owner移送、with_capacityの成功bufferとCapacityOverflow Err、各resultの個別dropおよびDEBUG allocation/free均衡を検証した",
            "judgmentStatus": "verified",
        }
    if source_path in P50_COLLECTIONS_FOURTH_REML_ARC_PATHS and P50_COLLECTIONS_FOURTH_C2_COMPLETE:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "P50 collections test-only第1 slice C2のRust eager/lazy owner testとmacOS arm64 static-runtime AOTが、外側順序とclosure exactly-once、内側Iter payloadのretain、入力drop後の結果独立性、結果Iter last-dropでの解放およびDEBUG allocation/free均衡を検証した",
            "judgmentStatus": "verified",
        }
    if source_path in P50_COLLECTIONS_FOURTH_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-provisional",
            "evidenceBasis": "P50 collections test-only 001 C1で遅延flat_map providerへ接続した。外側closure、内側Iter payload、返却Iter ownerのnative AOT収支はC2で検証する",
            "judgmentStatus": "provisional",
        }
    if source_path in P50_COLLECTIONS_FIFTH_REML_ARC_PATHS and P50_COLLECTIONS_FIFTH_C2_COMPLETE:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "P50 collections test-only第2 slice C2のRust unitとmacOS arm64 static-runtime AOTが、generic状態ownerの置換、最初のErrでの短絡、closure exactly-once、返却Result payloadの独立ownerおよびDEBUG allocation/free均衡を検証した",
            "judgmentStatus": "verified",
        }
    if source_path in P50_COLLECTIONS_FIFTH_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-provisional",
            "evidenceBasis": "P50 collections test-only 002 C1でgeneric状態をReml ARC pointerとして扱うproviderへ接続した。native AOT収支はC2で検証する",
            "judgmentStatus": "provisional",
        }
    if source_path in P50_COLLECTIONS_SIXTH_REML_ARC_PATHS and P50_COLLECTIONS_SIXTH_C2_COMPLETE:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "P50 collections test-only第3 slice C2のRust unitとnative AOTが、List.map result、pop_back tuple、singleton valueの入力owner独立性とDEBUG allocation/free均衡を検証した",
            "judgmentStatus": "verified",
        }
    if source_path in P50_COLLECTIONS_SIXTH_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-provisional",
            "evidenceBasis": "P50 collections test-only 003 C1でgeneric List/value/closure providerへ接続した。native AOT収支はC2で検証する",
            "judgmentStatus": "provisional",
        }
    if source_path in P50_COLLECTIONS_SEVENTH_REML_ARC_PATHS:
        verified = P50_COLLECTIONS_SEVENTH_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 collections test-only第4 slice C2のRust unitとnative AOTが、find_index boxed index、generic fold state、get payloadの入力owner独立性とDEBUG allocation/free均衡を検証した"
                if verified
                else "P50 collections test-only 004 C1でgeneric List/value/closure providerへ接続した。native AOT収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_COLLECTIONS_SEVENTH_NULL_UNIT_PATHS:
        verified = P50_COLLECTIONS_SEVENTH_C2_COMPLETE
        return {
            "carrierClass": "null-unit",
            "returnOwnership": "not-applicable-unit",
            "cloneStrategy": "none",
            "dropStrategy": "none",
            "releaseSymbol": None,
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 collections test-only第4 slice C2のRust unitとnative AOTが、for_eachの順序・一回評価・callback一時owner解放・物理NULL Unit・DEBUG収支を検証した"
                if verified
                else "P50 collections test-only 004 C1でfor_each providerへ物理NULL Unit ABIを接続した。native AOT収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_COLLECTIONS_EIGHTH_REML_ARC_PATHS:
        verified = P50_COLLECTIONS_EIGHTH_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "connected-provisional",
            "evidenceBasis": (
                "P50 collections test-only第5 slice C2のRust unitとnative AOTが、sort_by List、from_pairs Result/Map、get payloadの入力owner独立性、重複key failure cleanup、DEBUG allocation/free均衡を検証した"
                if verified
                else "P50 collections test-only 005 C1でsort_by、from_pairs、generic get providerへ接続した。native AOT収支はC2で検証する"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in LIST_REML_ARC_PATHS:
        evidence = (
            "List.head accepts the canonical tagged List node and the legacy array carrier; "
            "its nullable Option payload is retained before return so the owned result remains "
            "valid after the input List is released"
            if source_path == "std.collections.list.head"
            else "tagged persistent List nodes retain head/tail; tuple/list results retain nested values; backend List<T> copy/drop uses generic Reml ARC and native lifecycle smoke covers sharing"
        )
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": evidence,
            "judgmentStatus": "verified",
        }
    if source_path in MAP_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "tagged persistent Map retains entry key/value; insert returns an independent sorted map; list conversion transfers tuple/list ownership; backend Map<K,V> copy/drop and erased value boxing are covered by native lifecycle smoke",
            "judgmentStatus": "verified",
        }
    if source_path in SET_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "tagged persistent Set retains sorted unique elements; Rust and native providers share one layout; backend Set<T> copy/drop and erased value boxing are covered by native lifecycle smoke",
            "judgmentStatus": "verified",
        }
    if source_path in CELL_REF_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "tagged Cell/Ref retains its nested value, replacement releases the previous value, Ref.clone_ref adds a shared owner, and backend Cell<T>/Ref<T> copy/drop uses generic Reml ARC",
            "judgmentStatus": "verified",
        }
    if source_path in CELL_REF_BORROWED_VALUE_PATHS:
        return {
            "carrierClass": "borrowed-alias",
            "returnOwnership": "borrowed-mut" if source_path.endswith("borrow_mut") else "borrowed",
            "cloneStrategy": "materialize-scalar-or-retain-shared",
            "dropStrategy": "raw-pointer-nonescape-then-normal-value-lifecycle",
            "releaseSymbol": None,
            "loweringStatus": "connected-verified",
            "evidenceBasis": "the provider returns an owner-bound raw value pointer, but backend materializes it before argument-owner cleanup: scalars are unboxed, shared managed values gain an independent owner, and unique or unclassified pointers fail closed; four-surface Reml AOT plus a unique Continuation negative fixture prove nonescape. Borrow/BorrowMut public token semantics remain a separate P06 signature-type convergence gate",
            "judgmentStatus": "verified",
        }
    if source_path in TABLE_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "tagged mutable Table retains entry key/value, replacement releases the old value, compatibility insert returns an owned mutated alias, to_map retains independent Map entries, load_csv balances success/error temporaries, and backend Table<K,V> copy/drop uses generic Reml ARC",
            "judgmentStatus": "verified",
        }
    if source_path in VEC_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "tagged mutable Vec retains every erased element across internal buffer reallocation, last-drop releases all elements, and backend Vec<T> copy/drop uses generic Reml ARC",
            "judgmentStatus": "verified",
        }
    if source_path in VEC_MUTATED_ALIAS_PATHS:
        return {
            "carrierClass": "borrowed-mutated-reml-arc",
            "returnOwnership": "owned-mutated-alias",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-each-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "the borrowed-mut input and returned owned alias preserve the same outer Vec address; native DEBUG tests keep both owners alive across internal-buffer growth, mutate again through the original binding, verify one refcount increment per result, and balance every element and Vec release; Reml AOT keeps all compatibility owners live and releases them independently; canonical &mut Vec plus Unit convergence remains assigned to P50-collections-portable-std-test-only-008",
            "judgmentStatus": "verified",
        }
    if source_path in ITER_REML_ARC_PATHS:
        if source_path == "std.collections.iter.from_generator":
            evidence = (
                "native C fallback returns a tagged Reml ARC adapter"
                if definition_source_path.endswith("std_collections_iter_exports.c")
                else "Rust embedded provider wraps IterHandle in reml_foreign_owner"
            )
        else:
            evidence = "all Rust materialized/lazy iterator results use reml_foreign_owner"
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": evidence,
            "judgmentStatus": "verified",
        }
    if source_path in RECOVERY_MODE_REML_ARC_PATHS:
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "closed RecoveryMode sum is emitted as a tagged Reml ADT and backend lifecycle uses inc_ref/dec_ref",
            "judgmentStatus": "verified",
        }
    if source_path in RECOVERY_PROFILE_TYPED_ARC_PATHS:
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "reml_std_parse_recovery_profile_retain_v1",
            "dropStrategy": "last-owner-release",
            "releaseSymbol": "reml_std_parse_recovery_profile_release_v1",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "Arc::into_raw provider and generated RecoveryProfile lifecycle ABI are exercised by native AOT lifecycle smoke",
            "judgmentStatus": "verified",
        }
    if source_path in IDENTIFIER_PROFILE_SINGLETON_PATHS:
        return {
            "carrierClass": "borrowed-static",
            "returnOwnership": "borrowed-immortal",
            "cloneStrategy": "identity-copy",
            "dropStrategy": "none",
            "releaseSymbol": None,
            "loweringStatus": "connected-verified",
            "evidenceBasis": "constructor returns one of two immutable static IdentifierProfile enum addresses",
            "judgmentStatus": "verified",
        }
    if source_path in LEX_PROFILE_TYPED_ARC_PATHS:
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "reml_std_parse_lex_profile_retain_v1",
            "dropStrategy": "last-owner-release",
            "releaseSymbol": "reml_std_parse_lex_profile_release_v1",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "Arc::into_raw provider retains nested Parser and supplemental generated lifecycle drives backend copy/drop",
            "judgmentStatus": "verified",
        }
    if source_path in RUN_CONFIG_TYPED_ARC_PATHS:
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "reml_std_parse_run_config_retain_v1",
            "dropStrategy": "last-owner-release",
            "releaseSymbol": "reml_std_parse_run_config_release_v1",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "modifier returns Arc::into_raw and generated RunConfig lifecycle distinguishes owned values from the immortal default singleton",
            "judgmentStatus": "verified",
        }
    if source_path in P50_SYSTEM_PORTABLE_FOURTH_REML_ARC_PATHS:
        verified = P50_SYSTEM_PORTABLE_FOURTH_C2_COMPLETE
        is_set = source_path != "std.system.runtime.platform_variant"
        return {
            "carrierClass": "typed-arc" if is_set else "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "reml_std_collections_set_retain_v1" if is_set else "inc_ref",
            "dropStrategy": "last-owner-release" if is_set else "dec_ref",
            "releaseSymbol": "reml_std_collections_set_release_v1" if is_set else "dec_ref",
            "loweringStatus": "connected-verified" if verified else "pending-c2-aot-lifecycle",
            "evidenceBasis": (
                "P50 system portable 004 native AOT proves Set<Str>/Option<Str> copy, borrowed temporary, empty/None, and last-drop balance"
                if verified
                else "runtime focused tests fix Set<Str>/Option<Str> public carriers; native AOT owner balance remains C2 evidence"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_SYSTEM_PORTABLE_FIFTH_REML_ARC_PATHS:
        verified = P50_SYSTEM_PORTABLE_FIFTH_C2_COMPLETE
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "reml_std_collections_set_retain_v1",
            "dropStrategy": "last-owner-release",
            "releaseSymbol": "reml_std_collections_set_release_v1",
            "loweringStatus": "connected-verified" if verified else "pending-c2-aot-lifecycle",
            "evidenceBasis": (
                "P50 system portable 005 native AOT proves target Set<Str> copy, semantic separation, and last-drop balance"
                if verified
                else "runtime focused test fixes the target Set<Str> carrier; native AOT owner balance remains C2 evidence"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in METADATA_TYPED_ARC_PATHS:
        retain, release = METADATA_TYPED_ARC_PATHS[source_path]
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned",
            "cloneStrategy": retain,
            "dropStrategy": "last-owner-release",
            "releaseSymbol": release,
            "loweringStatus": "connected-verified",
            "evidenceBasis": "metadata value uses an Arc carrier and generated lifecycle; runtime capability aliases use the canonical Set<Str> Arc carrier",
            "judgmentStatus": "verified",
        }
    if source_path in FLAGS_TYPED_ARC_PATHS:
        retain, release = FLAGS_TYPED_ARC_PATHS[source_path]
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned",
            "cloneStrategy": retain,
            "dropStrategy": "last-owner-release",
            "releaseSymbol": release,
            "loweringStatus": "connected-verified",
            "evidenceBasis": "persistent CliBuilder/CliSpec Arc carrier; generated lifecycle covers copy, borrowed temporaries and lexical scope drop",
            "judgmentStatus": "verified",
        }
    if source_path in P50_SYSTEM_CLI_FIRST_TYPED_ARC_PATHS:
        retain, release = P50_SYSTEM_CLI_FIRST_TYPED_ARC_PATHS[source_path]
        verified = P50_SYSTEM_CLI_FIRST_C2_COMPLETE
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": retain,
            "dropStrategy": "last-owner-release",
            "releaseSymbol": release,
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "P50 system CLI C2: generated typed lifecycle, retained decoder/command children, focused runtime tests, and Darwin arm64 AOT owner balance prove last-owner release",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_SYSTEM_CLI_FIRST_REML_ARC_PATHS:
        verified = P50_SYSTEM_CLI_FIRST_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "P50 system CLI C2: parse returns an independent generic Result graph; focused runtime tests and Darwin arm64 AOT prove nested payload cleanup",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_SYSTEM_ENV_PROCESS_SECOND_REML_ARC_PATHS:
        verified = P50_SYSTEM_ENV_PROCESS_SECOND_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": (
                "P50 system env/process第2 slice C2: native providers copy ambient path/text into "
                "independent Result/Option graphs; process.arg borrows Command and creates a new "
                "record with a persistent List/Array args carrier and retained nested fields; focused "
                "runtime negative tests, Darwin arm64 AOT 28/28 allocation balance, and Wasm "
                "fail-close prove recursive last-owner release"
            ),
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_SYSTEM_PROCESS_THIRD_REML_ARC_PATHS:
        verified = P50_SYSTEM_PROCESS_THIRD_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "P50 system process第3 slice C2: persistent Command、bounded ProcessOutput、terminate Resultのnested ownerとscope cleanupをfocused runtime、Darwin arm64 AOT 76/76 owner balance、Wasm fail-closeで検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_SYSTEM_PROCESS_THIRD_UNIQUE_RESULT_PATHS:
        verified = P50_SYSTEM_PROCESS_THIRD_C2_COMPLETE
        return {
            "carrierClass": "reml-arc-with-unique-payload",
            "returnOwnership": "owned",
            "cloneStrategy": "outer-inc_ref; payload-clone-forbidden",
            "dropStrategy": "result-last-owner-releases-unique-payload",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "P50 system process第3 slice C2: spawn ResultのChild foreign-owner payloadをmatch binding時にowner移送し、terminate borrowと専用scope releaseをDarwin arm64 AOT 76/76収支で検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_SYSTEM_PROCESS_FOURTH_REML_ARC_PATHS:
        verified = P50_SYSTEM_PROCESS_FOURTH_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "P50 system process第4 slice C2: try_wait/waitのChild状態遷移、terminal Result graph、PTY secret非echoとtermios復元をDarwin arm64 AOT 74/74 owner balanceとWasm fail-closeで検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_TIME_PORTABLE_REML_ARC_PATHS:
        verified = P50_TIME_PORTABLE_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "portable std.time第1 slice C2: Result、Duration、Instant、Timestamp、Deadline、Orderingのowned graphをruntime edge testと独立Darwin arm64 C AOT 36/36 owner balanceで検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_TIME_PORTABLE_SECOND_REML_ARC_PATHS:
        verified = P50_TIME_PORTABLE_SECOND_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "portable std.time第2 slice C2: clock/sleep/advanceのowned Result graphをruntime edge testと独立Darwin arm64 C AOT owner balanceで検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_TIME_PORTABLE_SECOND_UNIQUE_RESULT_PATHS:
        verified = P50_TIME_PORTABLE_SECOND_C2_COMPLETE
        return {
            "carrierClass": "reml-arc-with-unique-payload",
            "returnOwnership": "owned",
            "cloneStrategy": "outer-inc_ref; payload-clone-forbidden",
            "dropStrategy": "result-last-owner-releases-unique-payload",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "portable std.time第2 slice C2: shared FakeClock fixtureとTimer foreign-ownerを独立Darwin arm64 C AOTで最終ownerまで解放し収支を検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_TIME_PORTABLE_TEST_THIRD_REML_ARC_PATHS:
        verified = P50_TIME_PORTABLE_TEST_THIRD_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "portable std.time test-only第3 slice C2: Duration、clock Result、Diagnostic、String、Timezone、Timestampのowned graphをruntime edge testと独立Darwin arm64 C AOT owner balanceで検証する",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_TESTING_PORTABLE_SECOND_REML_ARC_PATHS:
        verified = P50_TESTING_PORTABLE_SECOND_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "portable std.testing runner C2: generic Result、TestReport、TestSkip、rendered Strのnested ownerとterminal cleanupをruntime testおよび独立Darwin arm64 AOT consumerで検証した",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_TESTING_PORTABLE_SECOND_UNIQUE_RESULT_PATHS:
        verified = P50_TESTING_PORTABLE_SECOND_C2_COMPLETE
        return {
            "carrierClass": "reml-arc-with-unique-payload",
            "returnOwnership": "owned",
            "cloneStrategy": "outer-inc_ref; payload-clone-forbidden",
            "dropStrategy": "result-last-owner-releases-unique-payload",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "temp_dir Resultはunique Fixture<TempDir> payloadを保持し、明示cleanupとlast-dropの双方でconfined directoryを一度だけ削除する",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_TESTING_PORTABLE_SECOND_FIXTURE_PATHS:
        verified = P50_TESTING_PORTABLE_SECOND_C2_COMPLETE
        return {
            "carrierClass": "unique-owned-handle",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "forbidden",
            "dropStrategy": "consume-or-scope-cleanup",
            "releaseSymbol": "reml_std_testing_fixture_release_v1",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "seeded RNG fixtureはunique foreign ownerで、fixture.useまたはscope releaseがpayloadを一度だけ解放する",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_TESTING_PORTABLE_SECOND_CASE_PATHS:
        verified = P50_TESTING_PORTABLE_SECOND_C2_COMPLETE
        return {
            "carrierClass": "unique-owned-handle",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "forbidden",
            "dropStrategy": "consume-or-scope-cleanup",
            "releaseSymbol": "reml_std_testing_case_release_v1",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "TestCaseはcallbackを保持するunique foreign ownerで、run消費またはscope releaseが一度だけ解放する",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_TESTING_PORTABLE_SECOND_GROUP_PATHS:
        verified = P50_TESTING_PORTABLE_SECOND_C2_COMPLETE
        return {
            "carrierClass": "unique-owned-handle",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "forbidden",
            "dropStrategy": "consume-or-scope-cleanup",
            "releaseSymbol": "reml_std_testing_group_release_v1",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "TestGroupは順序付きTestCase listを保持するunique foreign ownerで、group releaseがnested listを一度だけ解放する",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_TESTING_PORTABLE_REML_ARC_PATHS:
        verified = P50_TESTING_PORTABLE_C2_COMPLETE
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref-last-owner",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "portable std.testing の assertion/cleanup は独立した Result graph を返し、C2 native AOT が nested payload と失敗経路の owner 収支を確定する",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_TESTING_PORTABLE_UNIQUE_RESULT_PATHS:
        verified = P50_TESTING_PORTABLE_C2_COMPLETE
        return {
            "carrierClass": "reml-arc-with-unique-payload",
            "returnOwnership": "owned",
            "cloneStrategy": "outer-inc_ref; payload-clone-forbidden",
            "dropStrategy": "result-last-owner-releases-unique-payload",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "capture_stdio は Result の外側を generic Reml owner、Fixture payload を unique foreign owner とし、C2 native AOT が cleanup と scope release の一回性を確定する",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in P50_TESTING_PORTABLE_UNIQUE_PATHS:
        verified = P50_TESTING_PORTABLE_C2_COMPLETE
        return {
            "carrierClass": "unique-owned-handle",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "forbidden",
            "dropStrategy": "consume-or-scope-cleanup",
            "releaseSymbol": "reml_std_testing_fixture_release_v1",
            "loweringStatus": "connected-verified" if verified else "gap-c2-evidence",
            "evidenceBasis": "fake fixture は unique foreign owner であり、生成 lifecycle が release を接続し、C2 native AOT が move/cleanup/lexical drop の一回性を確定する",
            "judgmentStatus": "verified" if verified else "provisional",
        }
    if source_path in TOOLS_TYPED_ARC_PATHS:
        retain, release = TOOLS_TYPED_ARC_PATHS[source_path]
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned",
            "cloneStrategy": retain,
            "dropStrategy": "last-owner-release",
            "releaseSymbol": release,
            "loweringStatus": "connected-verified",
            "evidenceBasis": "persistent Tools DTO Arc graph with generated copy, borrowed temporary and lexical scope lifecycle lowering",
            "judgmentStatus": "verified",
        }
    if inferred == "typed-arc-candidate":
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "retain",
            "dropStrategy": "last-owner-release",
            "releaseSymbol": "reml_std_parse_parse_limits_release_v1",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "direct Arc::into_raw marker and type lifecycle ABI contract",
            "judgmentStatus": "verified",
        }
    if re.search(r"\)\s*->\s*\*mut reml_parse_parser_t\b", signature):
        return {
            "carrierClass": "typed-parser-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "reml_std_parse_parser_retain",
            "dropStrategy": "last-owner-release",
            "releaseSymbol": "reml_std_parse_parser_release",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "typed parser pointer signature, generated retain/release lowering, temporary/capture/tuple/inline/unused fixtures",
            "judgmentStatus": "verified",
        }
    stream_kind = stream_carrier_kind(source_path)
    if stream_kind == "continuation":
        return {
            "carrierClass": "unique-owned-handle",
            "returnOwnership": "owned",
            "cloneStrategy": "forbidden",
            "dropStrategy": "scope-release",
            "releaseSymbol": "reml_std_parse_stream_continuation_drop_v1",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "version-neutral unique continuation wrapper; generated lowering transfers release responsibility without retain and rejects use-after-move",
            "judgmentStatus": "verified",
        }
    if stream_kind in STREAM_TYPED_ARC_LIFECYCLES:
        retain, release = STREAM_TYPED_ARC_LIFECYCLES[stream_kind]
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned",
            "cloneStrategy": retain,
            "dropStrategy": "last-owner-release",
            "releaseSymbol": release,
            "loweringStatus": "connected-verified",
            "evidenceBasis": "version-neutral stream Arc carrier with generated copy/drop lifecycle and native v1/v2 owner fixtures",
            "judgmentStatus": "verified",
        }
    if source_path == "std.parse.tokenize":
        retain, release = STREAM_TYPED_ARC_LIFECYCLES["lexer_output"]
        return {
            "carrierClass": "typed-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": retain,
            "dropStrategy": "last-owner-release",
            "releaseSymbol": release,
            "loweringStatus": "connected-verified",
            "evidenceBasis": "registered LexerOutput Arc carrier with generated copy/drop lifecycle and native copy fixture",
            "judgmentStatus": "verified",
        }
    if source_path == "std.parse.parse_prefix":
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "ParseResultWithRest and nested ParseResult use canonical refcounted record carriers; focused backend identity-boundary test, Reml AOT fixture, runtime unit tests, and independent C consumer prove final dec_ref",
            "judgmentStatus": "verified",
        }
    if source_path == "std.net.http.client":
        return {
            "carrierClass": "unique-owned-handle",
            "returnOwnership": "owned",
            "cloneStrategy": "forbidden",
            "dropStrategy": "scope-release",
            "releaseSymbol": "reml_std_net_http_client_drop_v1",
            "loweringStatus": "connected-verified",
            "evidenceBasis": "registered opaque token with owned header configuration; generated unique-owner lowering, idempotent close and native AOT scope drop are verified",
            "judgmentStatus": "verified",
        }
    if source_path == "std.parse.stream.rest_v2":
        return {
            "carrierClass": "reml-arc",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "inc_ref",
            "dropStrategy": "dec_ref",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "gap-generic-drop-not-proven",
            "evidenceBasis": "rest bytes are returned as a boxed Reml value",
            "judgmentStatus": "provisional",
        }
    if source_path.startswith("std.db.migration.") and inferred == "unmanaged-owned-candidate":
        return {
            "carrierClass": "reml-arc-with-unique-payload",
            "returnOwnership": "owned",
            "cloneStrategy": "inc_ref-outer",
            "dropStrategy": "dec_ref-outer-plus-payload-destructor",
            "releaseSymbol": "dec_ref",
            "loweringStatus": "gap-nested-payload-destructor-not-proven",
            "evidenceBasis": "Result outer carrier contains a Box::into_raw payload",
            "judgmentStatus": "provisional",
        }
    if source_path in UNIQUE_HANDLE_PATHS or source_path.startswith(UNIQUE_HANDLE_PREFIXES):
        release_symbol = (
            "reml_std_parse_lexer_output_release"
            if source_path == "std.parse.tokenize"
            else None
        )
        return {
            "carrierClass": "unique-owned-handle",
            "returnOwnership": "owned-or-null",
            "cloneStrategy": "not-cloneable-unless-promoted",
            "dropStrategy": "typed-release-required",
            "releaseSymbol": release_symbol,
            "loweringStatus": "gap-release-abi-missing-or-unconnected",
            "evidenceBasis": "typed handle family or direct Box::into_raw marker",
            "judgmentStatus": "provisional",
        }
    # Remaining direct-native pointer results are ABI-level Reml values (boxed scalar,
    # record/ADT/list/map/set, Result, or a forwarding wrapper around one).
    return {
        "carrierClass": "reml-arc",
        "returnOwnership": "owned-or-null",
        "cloneStrategy": "inc_ref",
        "dropStrategy": "dec_ref",
        "releaseSymbol": "dec_ref",
        "loweringStatus": "gap-generic-drop-not-proven",
        "evidenceBasis": "runtime Reml-value ABI convention; nested pointers require aggregate audit",
        "judgmentStatus": "provisional",
    }


def extract_braced(text: str, start: int) -> str:
    brace = text.find("{", start)
    if brace < 0:
        return text[start : start + 1000]
    depth = 0
    in_string = False
    escape = False
    for index in range(brace, len(text)):
        char = text[index]
        if in_string:
            if escape:
                escape = False
            elif char == "\\":
                escape = True
            elif char == '"':
                in_string = False
            continue
        if char == '"':
            in_string = True
        elif char == "{":
            depth += 1
        elif char == "}":
            depth -= 1
            if depth == 0:
                return text[start : index + 1]
    return text[start:]


def rust_definition(text: str, symbol: str) -> tuple[str, str] | None:
    escaped = re.escape(symbol)
    patterns = [
        rf'#\[export_name\s*=\s*"{escaped}"\][\s\S]{{0,500}}?\b(?:unsafe\s+)?extern\s+"C"\s+fn\s+\w+',
        rf'\b(?:unsafe\s+)?extern\s+"C"\s+fn\s+{escaped}\b',
    ]
    for pattern in patterns:
        match = re.search(pattern, text)
        if match:
            snippet = extract_braced(text, match.start())
            header = snippet.split("{", 1)[0].strip()
            return header, snippet
    return None


def c_definition(text: str, symbol: str) -> tuple[str, str] | None:
    # prototypeは除き、symbol直後のparameter listから最初の`{`へ到達する定義だけを採る。
    for match in re.finditer(rf"\b{re.escape(symbol)}\s*\(", text):
        cursor = match.end()
        parens = 1
        while cursor < len(text) and parens:
            if text[cursor] == "(":
                parens += 1
            elif text[cursor] == ")":
                parens -= 1
            cursor += 1
        tail = text[cursor : cursor + 300]
        brace_offset = tail.find("{")
        semicolon_offset = tail.find(";")
        if brace_offset < 0 or (0 <= semicolon_offset < brace_offset):
            continue
        line_start = text.rfind("\n", 0, match.start()) + 1
        # multiline return typeを最大3行まで含める。
        for _ in range(2):
            previous = text.rfind("\n", 0, max(0, line_start - 1)) + 1
            if previous == line_start:
                break
            candidate = text[previous:line_start].strip()
            if candidate.startswith(("#", "//", "/*", "*")) or candidate.endswith((";", "}")):
                break
            line_start = previous
        snippet = extract_braced(text, line_start)
        header = snippet.split("{", 1)[0].strip()
        return header, snippet
    return None


def inspect_definition(path: Path, symbol: str) -> dict:
    if not path.exists():
        return {"definitionStatus": "source-missing"}
    text = path.read_text(encoding="utf-8", errors="replace")
    definition = rust_definition(text, symbol) if path.suffix == ".rs" else c_definition(text, symbol)
    if definition is None:
        return {"definitionStatus": "not-found"}
    header, body = definition
    normalized_header = " ".join(header.split())
    if path.suffix == ".rs":
        pointer_return = bool(re.search(r"->\s*\*(?:const|mut)\b", normalized_header))
    else:
        prefix = normalized_header.split(symbol, 1)[0]
        pointer_return = "*" in prefix
    allocation_markers = [
        marker
        for marker in ["Arc::into_raw", "Box::into_raw", "mem_alloc", "malloc", "calloc", "realloc"]
        if marker in body
    ]
    borrowed_markers = [
        marker
        for marker in ["as *const", "static ", "OnceLock", "default_run_config()"]
        if marker in body
    ]
    if not pointer_return:
        classification = "non-pointer-signature"
        review = "not-applicable-explicit-pointer"
    elif "Arc::into_raw" in allocation_markers:
        classification = "typed-arc-candidate"
        review = "needs-backend-retain-release-proof"
    elif "mem_alloc" in allocation_markers:
        classification = "reml-arc-candidate"
        review = "needs-layout-and-lowering-proof"
    elif allocation_markers:
        classification = "unmanaged-owned-candidate"
        review = "needs-release-path"
    elif borrowed_markers:
        classification = "borrowed-candidate"
        review = "needs-lifetime-proof"
    else:
        classification = "unclassified-pointer"
        review = "needs-manual-judgment"
    return {
        "definitionStatus": "observed",
        "returnSignature": normalized_header[-600:],
        "explicitPointerReturn": pointer_return,
        "inferredAllocationKind": classification,
        "allocationMarkers": allocation_markers,
        "borrowedMarkers": borrowed_markers,
        "reviewStatus": review,
    }


def build() -> dict:
    validate_aot_evidence()
    implementation = json.loads(IMPLEMENTATION.read_text())
    sources = json.loads(SOURCES.read_text())
    source_by_symbol: dict[str, list[dict]] = {}
    for item in sources["entries"]:
        source_by_symbol.setdefault(item["rawSymbol"], []).append(item)

    entries = []
    for api in implementation["entries"]:
        backend = api.get("backend", {})
        symbol = backend.get("directSymbol")
        if api.get("category") != "value" or backend.get("route") != "direct_native" or not symbol:
            continue
        definitions = source_by_symbol.get(symbol, [])
        inspected = []
        for source in definitions:
            relative = source["sourcePath"]
            detail = inspect_definition(REPO / relative, symbol)
            judgment = ownership_judgment(api["sourcePath"], detail, relative)
            if judgment is not None:
                detail["ownershipJudgment"] = judgment
            inspected.append({"sourcePath": relative, "sourceKind": source["kind"], **detail})
        if not inspected:
            inspected.append({"definitionStatus": "inventory-source-unresolved"})
        entries.append(
            {
                "sourcePath": api["sourcePath"],
                "stdApiId": api.get("stdApiId"),
                "symbol": symbol,
                "definitions": inspected,
            }
        )
    entries.sort(key=lambda item: (item["sourcePath"], item["symbol"]))
    pointer = [
        item
        for item in entries
        if any(definition.get("explicitPointerReturn") for definition in item["definitions"])
    ]
    unresolved = [
        item
        for item in entries
        if not any(definition.get("definitionStatus") == "observed" for definition in item["definitions"])
    ]
    unmanaged = [
        item
        for item in pointer
        if any(
            definition.get("inferredAllocationKind") == "unmanaged-owned-candidate"
            for definition in item["definitions"]
        )
    ]
    judged = [
        item
        for item in pointer
        if all(
            definition.get("ownershipJudgment") is not None
            for definition in item["definitions"]
            if definition.get("explicitPointerReturn")
        )
    ]
    lifecycle_gaps = [
        item
        for item in pointer
        if any(
            definition.get("ownershipJudgment", {})
            .get("loweringStatus", "")
            .startswith("gap-")
            for definition in item["definitions"]
        )
    ]
    verified = [
        item
        for item in pointer
        if all(
            definition.get("ownershipJudgment", {}).get("judgmentStatus") == "verified"
            for definition in item["definitions"]
            if definition.get("explicitPointerReturn")
        )
    ]
    provider_conflicts = [
        item
        for item in pointer
        if len(
            {
                definition.get("ownershipJudgment", {}).get("carrierClass")
                for definition in item["definitions"]
                if definition.get("explicitPointerReturn")
            }
        )
        > 1
    ]
    return {
        "schemaVersion": "reml.stdlib-lifecycle-carrier-inventory/1",
        "generatedBy": "dev/stdlib_api/build_lifecycle_carrier_inventory.py",
        "scope": "checked physical value surfaces whose backend route is direct_native",
        "inferencePolicy": "source syntaxから明示pointer返却を保守的に抽出し、typed signature、family固有ABI、forward先、既知release symbolを照合したreviewed ownership judgmentを付与する。aggregate内部pointerは後続監査で補う",
        "counts": {
            "directNativeValues": len(entries),
            "explicitPointerReturns": len(pointer),
            "unmanagedOwnedCandidates": len(unmanaged),
            "unresolvedDefinitions": len(unresolved),
            "judgedPointerReturns": len(judged),
            "unclassifiedPointerReturns": len(pointer) - len(judged),
            "verifiedCarrierPointerReturns": len(verified),
            "provisionalCarrierPointerReturns": len(pointer) - len(verified),
            "providerCarrierConflictCandidates": len(provider_conflicts),
            "lifecycleGapPointerReturns": len(lifecycle_gaps),
        },
        "entries": entries,
    }


def main() -> None:
    report = build()
    rendered = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    if "--check" in sys.argv:
        drift = not OUTPUT.exists() or OUTPUT.read_text() != rendered
        unresolved = any(report["counts"][key] for key in (
            "unresolvedDefinitions", "unclassifiedPointerReturns", "provisionalCarrierPointerReturns",
            "providerCarrierConflictCandidates", "lifecycleGapPointerReturns",
        ))
        if drift:
            print(f"lifecycle carrier inventory drift: {OUTPUT.relative_to(REPO)}", file=sys.stderr)
        if unresolved:
            print("ポインタの所有権、解放経路または実装元の未確認項目が残っています", file=sys.stderr)
        if drift or unresolved:
            print(json.dumps(report["counts"], ensure_ascii=False), file=sys.stderr)
            raise SystemExit(1)
        print(json.dumps(report["counts"], ensure_ascii=False))
        return
    OUTPUT.write_text(rendered)
    print(json.dumps(report["counts"], ensure_ascii=False))


if __name__ == "__main__":
    main()
