//! Shared control and dispatch for named standard operations. Submodules implement each operation family's semantics.
use super::*;

mod context;
pub(super) use context::ValueOperationContext;
mod argv;
mod buffered_io;
mod collections_iter;
mod collections_list;
mod collections_map;
mod collections_set;
mod collections_storage;
mod collections_update;
mod complex;
mod concurrency_actor;
mod concurrency_atomic;
mod concurrency_channel;
mod concurrency_plan;
pub(super) mod concurrency_resource;
mod concurrency_stream;
mod concurrency_sync;
mod concurrency_task;
mod diagnostics;
mod duration;
mod host;
mod io;
pub(crate) mod json;
mod lsp;
mod math;
mod parse_bytes;
mod parse_composition;
mod parse_config;
mod parse_location;
mod parse_numeric;
mod parse_primitives;
mod parse_recovery;
mod parse_recursive;
mod parse_run;
mod parse_stream;
mod parse_tokens;
mod parse_warning;
mod path;
mod random;
mod schema;
mod system;
mod test_execution;
mod test_expectation;
mod test_runner;
mod text;
mod text_position;
mod text_pretty;
mod value_reads;
mod text_regex;
mod text_unicode;
mod text_builder;
mod text_utf8;
mod url;

#[cfg(test)]
mod tests;

impl Machine<'_> {
    pub(super) fn call_named_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let name = match name {
            "reml_std_io_writer_write_v1" => "std.io.Writer.write",
            "reml_std_io_writer_flush_v1" => "std.io.Writer.flush",
            name => name,
        };
        self.usage.operation_count = self.usage.operation_count.saturating_add(1);
        self.operation_events.push(MirOperationEvent {
            sequence: self.usage.operation_count,
            operation_path: name.into(),
            engine: "mir",
            stage: "execute",
            status: "invoked",
            task_id: None,
            scope_id: None,
            phase: None,
            reason: None,
            pending_count: None,
        });
        self.emit(TraceEventKind::HostOperation, Some(expr), Some(name.into()));
        if name == reml_contracts::target_layout::c_struct::VALIDATE_C_STRUCT_LAYOUT {
            let [actual, observed] = args.as_slice() else {
                return Err(at_expr(&self.program.functions[function].wire.name, expr,
                    "execution.mir.control_invalid", "配置の照合には二つの記述が必要です。"));
            };
            let result = if actual == observed {
                crate::operations::adt("Ok", vec![MirValue::Unit])
            } else {
                crate::operations::adt("Err", vec![MirValue::String("C 構造体の配置が一致しません".into())])
            };
            return self.allocate(result);
        }
        if matches!(
            name,
            "std.io.open" | "std.io.create" | "std.io.stream.open_reader" | "std.io.stream.open_writer"
        ) {
            return self.call_handled_file_open(function, expr, name, &args);
        }
        if name == "std.io.log_io" {
            return self.call_io_log(function, expr, args);
        }
        if name == "std.io.format_error" || io::is_stdio_operation(name, &args) {
            return self.call_io_operation(function, expr, name, args);
        }
        if name == "std.io.with_stdin_lines" {
            let [callback] = args.as_slice() else {
                return Err(self.expr_error(
                    function,
                    expr.id,
                    "execution.mir.type_contract_missing",
                    "標準入力にはコールバックが必要です",
                ));
            };
            return self.call_stdin_lines(function, expr, callback.clone());
        }
        if matches!(
            name,
            "std.io.File.read" | "std.io.File.read_exact" | "std.io.File.write" | "std.io.File.flush" | "std.io.stream.close"
        ) {
            return self.call_file_operation(function, expr, name, args);
        }
        if matches!(
            name,
            "std.io.with_reader" | "std.io.with_writer" | "std.io.with_lines"
        ) && self.find_effect_handler("Io", "open", true).is_some()
        {
            return self.call_effect_io_scope(function, expr, name, args);
        }
        if let Some(operation) = self.effect_io_scope_method(name, &args) {
            return self.call_effect_io_scope_method(function, expr, operation, args);
        }
        if name == "std.io.stream.copy" && args.iter().any(Self::is_effect_io_resource) {
            return self.copy_with_standard_io(function, expr, &args);
        }
        if matches!(
            name,
            "std.random.seeded" | "std.random.split" | "std.random.shuffle"
                | "std.random.int" | "std.random.float" | reml_contracts::stdlib::v3::RANDOM_WEIGHTED_INDEX
        ) || (name == "std.random.next_u64"
            && (matches!(args.as_slice(), [MirValue::Rng(_)])
                || expr.std_api_id == Some(StdApiId::from_canonical_path("std.random.next_u64"))))
        {
            return random::call(
                &mut self.value_operation_context(function, expr),
                name,
                &args,
            );
        }
        if name.starts_with("profile.audio.") {
            let (provider, op) = self.program.audio_operation.ok_or_else(|| self.expr_error(
                function, expr.id, "execution.mir.operation_unsupported", "音声提供元がありません",
            ))?;
            if self.options.profile == reml_contracts::execution::ExecutionProfileId::Const {
                return Err(self.expr_error(function, expr.id, "execution.mir.operation_unsupported",
                    "定数式から音声セッションは開けません"));
            }
            let capability = match name {
                "profile.audio.open_track" => "io.fs.read",
                "profile.audio.start_input" => "audio.input",
                "profile.audio.save_take" | "profile.audio.write_chunk" => "io.fs.write",
                "profile.audio.connect_output" => "audio.output",
                _ => "",
            };
            let granted = !capability.is_empty()
                && matches!(self.options.host, HostMode::Normal { .. })
                && self.options.capability_stage(capability)
                    == Some(reml_mir::CapabilityStage::Stable);
            if granted
                && (matches!(
                    name,
                    "profile.audio.open_track"
                        | "profile.audio.save_take"
                        | "profile.audio.write_chunk"
                ) || provider == reml_contracts::stdlib::v3::GraphicsProfileProvider::System)
            {
                self.record_external_effect(name, None);
            }
            return self.allocate(op(name, &args, provider, granted)?);
        }
        let filesystem_operation = name.starts_with("std.io.") || name == "std.path.exists";
        let fixture_file_operation =
            if self.options.host.has_test_io_fixture() && filesystem_operation {
                if !io::fixture_file_operation(name) {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "test.io.operation_unsupported",
                        format!("テスト用I/Oの提供元は操作 `{name}` に対応していません"),
                    )
                    .with_detail("operation_path", name));
                }
                true
            } else {
                false
            };
        let capability = if matches!(
            name,
            "std.io.read_line" | "std.io.stream.read" | "std.io.stream.read_exact"
        ) || fixture_file_operation
            || matches!(
                name,
                "std.time.duration.from_millis" | "std.time.duration.seconds"
            ) {
            None
        } else if matches!(name, "std.io.read_bytes" | "std.io.write_bytes") {
            let id = if name == "std.io.read_bytes" { "io.fs.read" } else { "io.fs.write" };
            if self.options.capability_stage(id) != Some(reml_mir::CapabilityStage::Stable) {
                return Err(at_expr(&self.program.functions[function].wire.name, expr,
                    "execution.capability.denied", format!("バイト列の入出力には {id}@stable が必要です")));
            }
            None
        } else if filesystem_operation {
            Some("filesystem")
        } else if name.starts_with("std.time.") {
            Some("time")
        } else if name.starts_with("std.system.env.") && name != "std.system.env.get" {
            Some("environment")
        } else if name.starts_with("std.random.") {
            Some("random")
        } else {
            None
        };
        if let Some(capability) = capability {
            if !self.options.capabilities.contains(capability) {
                return Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.capability.denied",
                    format!("operation requires capability: {capability}"),
                ));
            }
        }
        match name {
            "argv" => self.call_argv_operation(function, expr, name, args),
            "std.parse.warn_confusable" => {
                self.call_parse_warning_operation(function, expr, name, args)
            }
            "std.parse.location.map" => {
                self.call_parse_location_operation(function, expr, name, args)
            }
            "std.parse.recursive" => {
                self.call_parse_recursive_operation(function, expr, name, args)
            }
            "std.system.cli.flag"
            | "std.system.cli.command"
            | "std.system.cli.parse"
            | "std.system.cli.option"
            | "std.system.cli.positional"
            | "std.system.cli.subcommand"
            | "std.system.cli.subcommands"
            | "std.system.cli.zip"
            | "std.system.cli.map"
            | "std.system.cli.render_help" => self.call_cli_operation(function, expr, name, args),
            "std.system.config.compatibility_profile" => match args.as_slice() {
                [MirValue::String(profile)] => self.allocate(mir_compatibility_profile(profile)),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.system.config.compatibility_profile argument mismatch",
                )),
            },
            "std.net.url.parse" | "std.net.url.build" | "std.net.url.to_text" => url::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.encode.json.null"
            | "std.encode.json.string"
            | "std.encode.json.bool"
            | "std.encode.json.number"
            | "std.encode.json.array"
            | "std.encode.json.object"
            | "std.encode.json.stringify"
            | "std.encode.json.decode"
            | "std.encode.json.encode"
            | "std.encode.json.parse" => json::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.encode.schema.schema" | "std.db.migration.validate_migration" => {
                self.call_schema_operation(function, expr, name, args)
            }
            "std.time.duration.from_millis" | "std.time.duration.seconds" => duration::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.time.deadline.after" => self.call_deadline_operation(function, expr, &args),
            "std.concurrency.atomic.new"
            | "std.concurrency.atomic.load"
            | "std.concurrency.atomic.store"
            | "std.concurrency.atomic.exchange"
            | "std.concurrency.atomic.compare_exchange"
            | "std.concurrency.atomic.fetch_add"
            | "std.concurrency.atomic.fetch_sub" => {
                self.call_concurrency_atomic_operation(function, expr, name, args)
            }
            "std.concurrency.sync.mutex"
            | "std.concurrency.sync.rw_lock"
            | "std.concurrency.sync.semaphore"
            | "std.concurrency.sync.lock"
            | "std.concurrency.sync.read"
            | "std.concurrency.sync.write"
            | "std.concurrency.sync.acquire"
            | "std.concurrency.sync.try_lock"
            | "std.concurrency.sync.try_read"
            | "std.concurrency.sync.try_write"
            | "std.concurrency.sync.try_acquire"
            | "std.concurrency.sync.with_lock"
            | "std.concurrency.sync.with_permit" => {
                self.call_concurrency_sync_operation(function, expr, name, args)
            }
            "std.concurrency.actor.create_channel"
            | "std.concurrency.actor.send"
            | "std.concurrency.actor.receive"
            | "std.concurrency.actor.close_channel"
            | "std.concurrency.actor.channel_metrics"
            | "std.concurrency.actor.snapshot_channel_metrics"
            | "std.concurrency.actor.in_memory_system"
            | "std.concurrency.actor.spawn_actor"
            | "std.concurrency.actor.tell"
            | "std.concurrency.actor.reply"
            | "std.concurrency.actor.stop"
            | "std.concurrency.actor.ask"
            | "std.concurrency.actor.ask_with" => {
                self.call_concurrency_actor_operation(function, expr, name, args)
            }
            "std.concurrency.channel.bounded"
            | "std.concurrency.channel.capacity"
            | "std.concurrency.channel.close"
            | "std.concurrency.channel.is_closed"
            | "std.concurrency.channel.send"
            | "std.concurrency.channel.try_send"
            | "std.concurrency.channel.receive"
            | "std.concurrency.channel.try_receive" => {
                self.call_concurrency_channel_operation(function, expr, name, args)
            }
            "std.concurrency.resource.memory_limit.mebibytes"
            | "std.concurrency.resource.memory_limit.hard"
            | "std.concurrency.resource.memory_limit.relative"
            | "std.concurrency.resource.memory_limit.relative_effective"
            | "std.concurrency.resource.memory_limit.resolve"
            | "std.concurrency.resource.memory_limit.resolve_with_environment"
            | "std.concurrency.resource.cpu_quota.cores"
            | "std.concurrency.resource.cpu_quota.fraction"
            | "std.concurrency.resource.cpu_quota.milli_cores"
            | "std.concurrency.resource.cpu_quota.normalize"
            | "std.concurrency.resource.resource_limit_set.new" => concurrency_resource::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.concurrency.plan.flow"
            | "std.concurrency.plan.then_step"
            | "std.concurrency.plan.fail_on_error"
            | "std.concurrency.plan.validate"
            | "std.concurrency.plan.run"
            | "std.concurrency.plan.builder.create"
            | "std.concurrency.plan.builder.add_source"
            | "std.concurrency.plan.builder.add_step"
            | "std.concurrency.plan.builder.connect"
            | "std.concurrency.plan.builder.order_before"
            | "std.concurrency.plan.builder.finish" => {
                self.call_concurrency_plan_operation(function, expr, name, args)
            }
            "std.concurrency.stream.from_iter"
            | "std.concurrency.stream.with_plan"
            | "std.concurrency.stream.with_resource_limits"
            | "std.concurrency.stream.request"
            | "std.concurrency.stream.prefetch"
            | "std.concurrency.stream.close"
            | "std.concurrency.stream.stream_batch.items"
            | "std.concurrency.stream.stream_batch.dropped"
            | "std.concurrency.stream.stream_batch.pending"
            | "std.concurrency.stream.stream_batch.completed"
            | "std.concurrency.stream.stream_batch.max_buffered"
            | "std.concurrency.stream.StreamBatch.items"
            | "std.concurrency.stream.StreamBatch.dropped"
            | "std.concurrency.stream.StreamBatch.pending"
            | "std.concurrency.stream.StreamBatch.completed"
            | "std.concurrency.stream.StreamBatch.max_buffered" => {
                self.call_concurrency_stream_operation(function, expr, name, args)
            }
            "std.concurrency.task.sleep"
            | "std.concurrency.task.yield_now"
            | "std.concurrency.task.timeout"
            | "std.concurrency.task.retry"
            | "std.concurrency.task.result"
            | "std.concurrency.task.cancel"
            | "std.concurrency.task.cancellation"
            | "std.concurrency.task.race"
            | "std.concurrency.task.race_index"
            | "std.concurrency.task.try_race"
            | "std.concurrency.task.race_cancel_remaining"
            | "std.concurrency.task.first_ok"
            | "std.concurrency.task.first_success"
            | "std.concurrency.task.task_scope.spawn"
            | "std.concurrency.task.TaskScope.spawn"
            | "std.concurrency.task.task_scope.join_all"
            | "std.concurrency.task.TaskScope.join_all"
            | "std.concurrency.task.task_scope.cancel"
            | "std.concurrency.task.TaskScope.cancel"
            | "std.concurrency.task.with_task_scope_options" => {
                self.call_concurrency_task_operation(function, expr, name, args)
            }
            ASSERTION_MISMATCH_KEY
            | "std.testing.assert"
            | "std.testing.assert_equal"
            | "std.testing.assert_error"
            | "std.tools.test.check"
            | "std.tools.test.fail"
            | "std.tools.test.assert_eq"
            | "std.tools.test.assert_eq_case"
            | "std.tools.test.assert_round_trip_case"
            | "std.tools.test.assert_snapshot"
            | "std.tools.test.table_test"
            | "std.tools.test.fuzz_bytes"
            | "std.tools.test.test_parser" => {
                self.call_test_execution_operation(function, expr, name, args)
            }
            "std.testing.test" | "std.testing.test_with_id" | "std.testing.run" | "std.testing.run_with"
            | "std.testing.render" => {
                self.call_test_runner_operation(function, expr, name, args)
            }
            "std.errors.diagnostic.builder"
            | "std.errors.diagnostic.from_error"
            | "std.errors.diagnostic.from_str"
            | "std.errors.diagnostic.hint_text"
            | "std.errors.diagnostic.with_code"
            | "std.errors.diagnostic.with_severity"
            | "std.errors.diagnostic.with_domain"
            | "std.errors.diagnostic.add_hint"
            | "std.errors.diagnostic.attach_audit"
            | "std.errors.diagnostic.finish"
            | "std.system.diagnostics.emit" => {
                self.call_diagnostics_operation(function, expr, name, args)
            }
            name if lsp_severity_constructor(name).is_some() => lsp::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.tools.lsp.position"
            | "std.tools.lsp.utf16_character"
            | "std.tools.lsp.range"
            | "std.tools.lsp.diagnostic"
            | "std.tools.lsp.diagnostic_related"
            | "std.tools.lsp.encode_publish"
            | "std.tools.lsp.encode_publish_versioned" => lsp::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.text.join" => self.join_text(function, expr, args),
            reml_contracts::stdlib::v3::TEXT_GENERATE => self.generate_text(function, expr, args),
            "std.text.byte_len"
            | "std.text.string.char_len"
            | "std.text.bytes.from_list"
            | "std.text.bytes.slice_by_byte"
            | "std.text.append"
            | "std.text.convert.format_float"
            | "std.text.convert.parse_float"
            | "std.text.convert.parse_finite_float"
            | "std.text.char_at"
            | "std.text.string.char_at"
            | "std.text.empty"
            | "std.text.from_char"
            | "std.text.is_empty"
            | "std.text.string.is_empty"
            | "std.text.split"
            | "std.text.string.split"
            | "std.text.trim"
            | "std.text.string.trim"
            | "std.text.string.to_lowercase"
            | "std.text.string.to_uppercase"
            | "std.text.len"
            | "std.text.replace"
            | "std.text.split_whitespace"
            | "std.text.string.slice_by_scalar"
            | "std.text.string.slice_from_scalar"
            | "std.text.starts_with" => text::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.tools.test.matcher.any"
            | "std.tools.test.matcher.exact"
            | "std.tools.test.matcher.pattern"
            | "std.tools.test.matcher.list"
            | "std.tools.test.matcher.record"
            | "std.tools.test.at.offset"
            | "std.tools.test.expectation.ast"
            | "std.tools.test.expectation.ast_rest"
            | "std.tools.test.expectation.ast_span"
            | "std.tools.test.expectation.recovered"
            | "std.tools.test.expectation.metrics"
            | "std.tools.test.expectation.golden"
            | "std.tools.test.expectation.error"
            | "std.tools.test.golden_case"
            | "std.tools.test.error_expectation"
            | "std.tools.test.case" => test_expectation::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "reml_std_io_buffered_with_reader_v1" | "reml_std_io_buffered_with_reader_v2"
            | "std.io.read_line" => {
                self.call_buffered_io(function, expr, name, args)
            }
            name if io::fixture_file_operation(name) => {
                self.call_io_operation(function, expr, name, args)
            }
            "std.text.utf8.decode"
            | "std.text.utf8.decode_lossy"
            | "std.text.utf8.decoder"
            | "std.text.utf8.decoder_lossy"
            | "std.text.utf8.encode"
            | "std.text.utf8.feed"
            | "std.text.utf8.finish" => text_utf8::call(
                &mut self.value_operation_context(function, expr), name, args,
            ),
            "std.text.builder.new" | "std.text.builder.push_str" | "std.text.builder.finish" => {
                text_builder::call(&mut self.value_operation_context(function, expr), name, args)
            }
            name if reml_contracts::stdlib::v3::is_text_position_operation(name) => {
                text_position::call(&mut self.value_operation_context(function, expr), name, args)
            }
            "std.text.char.is_alphanumeric"
            | "std.text.contains"
            | "std.text.ends_with"
            | "std.text.find"
            | "std.text.unicode.eq_bytes"
            | "std.text.unicode.eq_canonical"
            | "std.text.unicode.eq_codepoint"
            | "std.text.unicode.find_canonical"
            | "std.text.unicode.to_casefold"
            | "std.text.unicode.normalize"
            | "std.text.unicode.grapheme.graphemes"
            | "std.text.unicode.grapheme.slice_by_grapheme"
            | "std.text.unicode.Grapheme.graphemes"
            | "std.text.unicode.grapheme.display_width"
            | "std.text.unicode.Grapheme.display_width"
            | "std.text.unicode.chars"
            | "std.text.string.chars" => text_unicode::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.text.regex.options.default"
            | "std.text.regex.compile"
            | "std.text.regex.is_match" => text_regex::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.text.pretty.cst_printer"
            | "std.text.pretty.cst_doc"
            | "std.text.pretty.render" => text_pretty::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.parse.parse_f64"
            | "std.parse.numeric_overflow_error"
            | "std.parse.numeric_parse_error"
            | "std.parse.parse_i64"
            | "std.parse.parse_u64"
            | "std.parse.require_nfc" => parse_numeric::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "internal.std.parse.plan.run_json"
            | "std.parse.run_config.with_lex"
            | "std.parse.run_config.with_recovery"
            | "std.parse.run_config.with_limits"
            | "std.parse.run_config.default"
            | "std.parse.run_config.builder"
            | "std.parse.run"
            | "std.parse.run_partial"
            | "std.parse.parse_all"
            | "std.parse.parse_prefix"
            | "std.parse.run_tokens"
            | "std.parse.run_bytes"
            | "std.parse.observe"
            | "std.parse.observe_bytes"
            | "std.parse.cst.run_with_cst"
            | "std.parse.cst.run_with_cst_shared"
            | "std.parse.diagnostics_first_message" => {
                self.call_parse_run_operation(function, expr, name, args)
            }
            "std.parse.ok"
            | "std.parse.fail"
            | "std.parse.fail_with_expectations"
            | "std.parse.fail_error"
            | "std.parse.attempt"
            | "std.parse.cut"
            | "std.parse.cut_here"
            | "std.parse.label"
            | "std.parse.label_with"
            | "std.parse.trace"
            | "std.parse.eof"
            | "std.parse.bol"
            | "std.parse.eol"
            | "std.parse.line_ending"
            | "std.parse.column"
            | "std.parse.indent_eq"
            | "std.parse.indent_gt"
            | "std.parse.layout"
            | "std.parse.layout_token"
            | "std.parse.peek"
            | "std.parse.space"
            | "std.parse.spaces0"
            | "std.parse.hspace0"
            | "std.parse.hspace1"
            | "std.parse.vspace0"
            | "std.parse.take"
            | "std.parse.take_codepoints"
            | "std.parse.take_while"
            | "std.parse.take_while1"
            | "std.parse.till"
            | "std.parse.grapheme"
            | "std.parse.unicode_category"
            | "std.parse.unicode_script"
            | "std.parse.unicode_property"
            | "std.parse.forbid_bidi_controls"
            | "std.parse.string"
            | "std.parse.string_case_insensitive"
            | "std.parse.char"
            | "std.parse.one_of"
            | "std.parse.none_of"
            | "std.parse.satisfy"
            | "std.parse.char_where"
            | "std.parse.position"
            | "std.parse.lexeme"
            | "std.parse.lexeme_with"
            | "std.parse.padded"
            | "std.parse.leading"
            | "std.parse.trim"
            | "std.parse.trim_with"
            | "std.parse.identifier"
            | "std.parse.int10"
            | "std.parse.int"
            | "std.parse.int_auto"
            | "std.parse.float"
            | "std.parse.string_lit"
            | "std.parse.string_raw"
            | "std.parse.string_raw_hash"
            | "std.parse.string_multiline"
            | "std.parse.char_lit"
            | "std.parse.whitespace"
            | "std.parse.comment_line"
            | "std.parse.comment_block"
            | "std.parse.keyword"
            | "std.parse.expect_keyword"
            | "std.parse.expect_symbol"
            | "std.parse.keyword_with"
            | "std.parse.token"
            | "std.parse.symbol"
            | "std.parse.symbol_with"
            | "std.parse.rule"
            | "std.parse.rule_with" => parse_primitives::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.parse.do_notation"
            | "std.parse.then"
            | "std.parse.then_with"
            | "std.parse.or"
            | "std.parse.or_with"
            | "std.parse.preceded"
            | "std.parse.terminated"
            | "std.parse.between"
            | "std.parse.delimited"
            | "std.parse.choice"
            | "std.parse.opt"
            | "std.parse.lookahead"
            | "std.parse.not_followed_by"
            | "std.parse.repeat"
            | "std.parse.map"
            | "std.parse.map_with"
            | "std.parse.skip_l"
            | "std.parse.skip_l_with"
            | "std.parse.skip_r"
            | "std.parse.skip_r_with"
            | "std.parse.skip_many"
            | "std.parse.many"
            | "std.parse.many1"
            | "std.parse.many_till"
            | "std.parse.chainl1"
            | "std.parse.chainr1"
            | "std.parse.op.precedence"
            | "std.parse.op.op_builder.new"
            | "std.parse.op.OpBuilder.new"
            | "std.parse.sep_by"
            | "std.parse.sep_by1" => parse_composition::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.parse.spanned"
            | "std.parse.config_trivia"
            | "std.parse.config_lexeme"
            | "std.parse.config_symbol"
            | "std.parse.identifier_profile.unicode"
            | "std.parse.identifier_profile.ascii_compat"
            | "std.parse.recovery_mode.fail_fast"
            | "std.parse.recovery_mode.collect"
            | "std.parse.lex_profile.new"
            | "std.parse.recovery_profile.new"
            | "std.parse.recovery_profile.with_sync_token"
            | "std.parse.parse_limits.new"
            | "std.parse.parse_limits.default"
            | "std.parse.span"
            | "std.parse.span.empty"
            | "std.parse.lexer_spec.decode"
            | "std.parse.tokenize"
            | "std.parse.lexer_output.to_json" => parse_config::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.parse.recover"
            | "std.parse.recover_until"
            | "std.parse.recover_with_default"
            | "std.parse.recover_with_insert"
            | "std.parse.recover_with_context"
            | "std.parse.recovery.recover_missing"
            | "std.parse.recovery.panic_until"
            | "std.parse.recovery.panic_block"
            | "std.parse.recovery.sync_to"
            | "std.parse.located"
            | "std.parse.location.merge" => parse_recovery::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.parse.bytes.byte"
            | "std.parse.bytes.byte_range"
            | "std.parse.bytes.any"
            | "std.parse.bytes.take"
            | "std.parse.bytes.u8"
            | "std.parse.bytes.u16_be"
            | "std.parse.bytes.u16_le"
            | "std.parse.bytes.u32_be"
            | "std.parse.bytes.u32_le"
            | "std.parse.bytes.remaining"
            | "std.parse.bytes.signed"
            | "std.parse.bytes.unsigned_wide"
            | "std.parse.bytes.bit_fields"
            | "std.parse.bytes.bit_pattern"
            | "std.parse.bytes.varint"
            | "std.parse.bytes.varint_wide"
            | "std.parse.bytes.zigzag"
            | "std.parse.bytes.magic"
            | "std.parse.bytes.crc32"
            | "std.parse.bytes.length_prefixed_u8"
            | "std.parse.bytes.length_prefixed_u16_be"
            | "std.parse.bytes.length_prefixed_u16_le" => parse_bytes::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.parse.token_any"
            | "std.parse.token_kind"
            | "std.parse.token_lexeme"
            | "std.parse.token_position"
            | "std.parse.token_view_any"
            | "std.parse.token_view_kind"
            | "std.parse.token_view_lexeme"
            | "std.parse.token_decode" => parse_tokens::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.parse.stream.config"
            | "std.parse.stream.config_v2"
            | "std.parse.stream.with_lex"
            | "std.parse.stream.feeder"
            | "std.parse.stream.feeder_bytes"
            | "std.parse.stream.run_stream"
            | "std.parse.stream.run_stream_v2"
            | "std.parse.stream.resume"
            | "std.parse.stream.resume_bytes"
            | "std.parse.stream.finish"
            | "std.parse.stream.cancel"
            | "std.parse.stream.take_continuation"
            | "std.parse.stream.take_continuation_v2"
            | "std.parse.stream.to_result"
            | "std.parse.stream.status"
            | "std.parse.stream.resume_v2"
            | "std.parse.stream.resume_bytes_v2"
            | "std.parse.stream.finish_v2"
            | "std.parse.stream.cancel_v2"
            | "std.parse.stream.feeder_error_v2"
            | "std.parse.stream.to_result_v2"
            | "std.parse.stream.status_v2"
            | "std.parse.stream.state"
            | "std.parse.stream.state_v2"
            | "std.parse.stream.rest_v2"
            | "std.parse.stream.received_bytes_v2"
            | "std.parse.stream.reclaimed_bytes_v2"
            | "std.parse.stream.DemandHint"
            | "std.parse.stream.StreamOutcome" => {
                self.call_parse_stream_operation(function, expr, name, args)
            }
            name if reml_contracts::value_reads::contains(name) => {
                value_reads::call(self, function, expr, name, &args)
            }
            name if reml_contracts::float_math::complex::Operation::from_path(name).is_some() => {
                complex::call(self, function, expr, name, &args)
            }
            name if reml_contracts::float_math::scalar::Operation::from_path(name).is_some() => {
                math::call_scalar(self, function, expr, name, &args)
            }
            "std.math.abs"
            | "std.math.min"
            | "std.math.max"
            | "std.math.div_ceil"
            | "std.math.is_finite"
            | "std.math.sin"
            | "std.math.cos"
            | "std.math.tan"
            | "std.math.exp"
            | "std.math.log"
            | "std.math.pow"
            | "std.math.sign"
            | "std.math.saturating.add"
            | "std.math.saturating.sub"
            | "std.math.wrapping.add"
            | "std.math.sqrt"
            | "std.math.round_to"
            | "std.math.truncate_to"
            | "std.math.clamp"
            | "std.math.checked.add"
            | "std.math.checked.pow"
            | "std.math.checked.shl"
            | "std.math.checked.shr"
            | "std.math.bits.count_ones"
            | "std.math.bits.is_set"
            | "std.math.bits.logical_shift_right"
            | "std.math.bits.lowest_one_mask"
            | "std.math.bits.trailing_zeros"
            | "std.math.modular.mul"
            | "std.math.modular.pow"
            | "std.math.checked.sub"
            | "std.math.checked.mul"
            | "std.math.checked.div"
            | "std.math.checked.clamp"
            | "std.math.convert.try_into"
            | "std.math.convert.round_into"
            | "std.math.histogram"
            | "std.math.linear_regression"
            | "std.math.percentile"
            | "std.math.rolling_average"
            | "std.math.mean"
            | "std.math.variance"
            | "std.math.quantiles"
            | "std.math.correlation"
            | "std.math.z_score" => math::call(self, function, expr, name, args),
            "std.collections.list.empty"
            | "std.collections.list.singleton"
            | "std.collections.list.push_front"
            | "std.collections.list.push_back"
            | "std.collections.list.append"
            | "std.collections.list.fold"
            | "std.collections.list.filter"
            | "std.collections.list.is_empty"
            | "std.collections.list.get"
            | "std.collections.list.length"
            | "std.collections.list.len"
            | "std.collections.list.pop_front"
            | "std.collections.list.to_iter"
            | "std.collections.list.iter" => {
                self.call_collections_list_operation(function, expr, name, args)
            }
            "std.collections.map.empty"
            | "std.collections.map.empty_map"
            | "std.collections.map.insert"
            | "std.collections.map.get"
            | "std.collections.map.contains"
            | "std.collections.map.contains_key"
            | "std.collections.map.to_list"
            | "std.collections.map.from_list"
            | "std.collections.map.from_pairs"
            | "std.collections.map.remove"
            | "std.collections.map.keys"
            | reml_contracts::stdlib::v3::MAP_LEN
            | "std.collections.map.values" => collections_map::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.collections.map.merge" => self.merge_maps(function, expr, args),
            reml_contracts::stdlib::v3::MAP_UPDATE | reml_contracts::stdlib::v3::TABLE_UPDATE => {
                match self.call_collection_update(function, expr, name, &args) {
                    Some(Ok(Flow::Continue(value))) => Ok(value),
                    Some(Ok(Flow::Panic(error)) | Err(error)) => Err(error),
                    _ => Err(self.expr_error(
                        function,
                        expr.id,
                        "execution.mir.type_contract_missing",
                        "update にはコレクション、キー、更新関数が必要です",
                    )),
                }
            }
            reml_contracts::stdlib::v3::BUFFER_GENERATE => self.generate_buffer(function, expr, args, false),
            reml_contracts::stdlib::v3::BUFFER_MAX_BY_KEY => self.buffer_max_by_key(function, expr, args),
            reml_contracts::stdlib::v3::PARALLEL_GENERATE => self.generate_buffer(function, expr, args, true),
            reml_contracts::stdlib::v3::PARALLEL_REDUCE_CHUNKS => self.reduce_chunks(function, expr, args),
            reml_contracts::stdlib::v3::PARALLEL_REDUCE_RANGE => self.reduce_range(function, expr, args),
            reml_contracts::stdlib::v3::ARRAY_MAP => self.map_fixed_array(function, expr, args),
            reml_mir::BUFFER_READ_BORROW_SYMBOL => match args.as_slice() {
                [MirValue::Buffer(buffer)] => buffer.borrow_for_call(false)
                    .map(MirValue::Buffer)
                    .map_err(|error| self.storage_borrow_diagnostic(function, expr.id, error)),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "Buffer の走査には読み取り可能な格納領域が必要です",
                )),
            },
            reml_mir::LIST_FINISH_SYMBOL
            | reml_contracts::stdlib::v3::SLOT_NEW
            | reml_contracts::stdlib::v3::SLOT_BORROW
            | reml_contracts::stdlib::v3::SLOT_GET
            | reml_contracts::stdlib::v3::SLOT_SET
            | reml_contracts::stdlib::v3::SLOT_SHARE
            | reml_contracts::stdlib::v3::SLOT_FREEZE
            | reml_contracts::stdlib::v3::BUFFER_NEW
            | reml_contracts::stdlib::v3::BUFFER_WITH_CAPACITY
            | reml_contracts::stdlib::v3::BUFFER_GET
            | reml_contracts::stdlib::v3::BUFFER_READ_AT
            | reml_contracts::stdlib::v3::BUFFER_BORROW_AT
            | reml_contracts::stdlib::v3::BUFFER_SET
            | reml_contracts::stdlib::v3::BUFFER_SWAP
            | reml_contracts::stdlib::v3::BUFFER_LEN
            | reml_contracts::stdlib::v3::BUFFER_PUSH
            | reml_contracts::stdlib::v3::BUFFER_POP
            | reml_contracts::stdlib::v3::QUEUE_NEW
            | reml_contracts::stdlib::v3::QUEUE_LEN
            | reml_contracts::stdlib::v3::QUEUE_PUSH_BACK
            | reml_contracts::stdlib::v3::QUEUE_POP_FRONT
            | reml_contracts::stdlib::v3::BUFFER_RESERVE
            | reml_contracts::stdlib::v3::BUFFER_SHRINK_TO_FIT
            | reml_contracts::stdlib::v3::BUFFER_SHARE
            | reml_contracts::stdlib::v3::BUFFER_FREEZE
            | reml_contracts::stdlib::v3::BUFFER_VIEW
            | reml_contracts::stdlib::v3::READ_VIEW_GET
            | reml_contracts::stdlib::v3::READ_VIEW_BORROW_AT
            | reml_contracts::stdlib::v3::READ_VIEW_LEN => collections_storage::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.collections.set.empty"
            | "std.collections.set.empty_set"
            | "std.collections.set.insert"
            | "std.collections.set.contains"
            | "std.collections.set.len"
            | "std.collections.set.is_empty"
            | "std.collections.set.to_list"
            | "std.collections.set.from_list"
            | "std.collections.set.difference" => collections_set::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "Generator.from_fn"
            | "std.collections.iter.from_generator"
            | "std.collections.list.from_iter"
            | "std.collections.iter.empty"
            | "std.collections.iter.enumerate"
            | "std.collections.iter.once"
            | "std.collections.iter.range"
            | "std.collections.iter.unfold"
            | "std.collections.iter.try_unfold"
            | "std.collections.iter.map"
            | "std.collections.iter.filter"
            | "std.collections.iter.take"
            | "std.collections.iter.fold"
            | "std.collections.iter.all"
            | "std.collections.iter.find"
            | reml_contracts::stdlib::v3::ITER_MAX_WITH_KEY
            | "std.collections.iter.try_fold"
            | "std.collections.iter.try_collect"
            | "std.collections.iter.collect_list"
            | reml_contracts::stdlib::v3::ITER_COLLECT_BUFFER
            | reml_contracts::stdlib::v3::BUFFER_FROM_ITER
            | "std.collections.iter.collect_set"
            | "std.collections.iter.collect_map"
            | "std.collections.iter.collect_table"
            | "std.collections.table.new_table"
            | "std.collections.table.insert"
            | "std.collections.table.remove"
            | reml_contracts::stdlib::v3::TABLE_GET
            | reml_contracts::stdlib::v3::TABLE_CONTAINS_KEY
            | reml_contracts::stdlib::v3::TABLE_LEN
            | "std.collections.table.iter"
            | "std.collections.table.load_csv"
            | "std.collections.table.load_csv_with_header"
            | "std.collections.table.freeze"
            | "std.collections.table.share" => {
                self.call_collections_iter_operation(function, expr, name, args)
            }
            "std.path.from_string"
            | "std.path.path"
            | "std.path.normalize"
            | "std.path.normalize_lexically"
            | "std.path.is_absolute"
            | "std.path.sandbox_path"
            | "std.path.resolve_under"
            | "std.path.resolve_under_lexically"
            | "std.path.relative_to"
            | "std.path.path_with_style"
            | "std.path.parse"
            | "std.path.parse_with_style"
            | "std.path.is_absolute_str"
            | "std.path.normalize_path_str"
            | "std.path.to_string"
            | "std.path.components"
            | "std.path.filename"
            | "std.path.extension"
            | "std.path.parent"
            | "std.path.join"
            | "std.path.NATIVE"
            | "std.path.POSIX"
            | "std.path.WINDOWS" => path::call(
                &mut self.value_operation_context(function, expr),
                name,
                args,
            ),
            "std.time.now"
            | "std.time.instant_now"
            | "std.time.elapsed"
            | "std.time.sleep"
            | "std.time.sleep_until"
            | "std.system.env.get"
            | "std.random.next_u64" => self.call_host_operation(function, expr, name, args),
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.operation_unresolved",
                format!("operation is unsupported: {name}"),
            )),
        }
    }
}
