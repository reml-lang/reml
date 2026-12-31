use super::*;
use crate::eval::structured::{JOIN, RACE_ARM, SPAWN_TRY};
use reml_api_ids::ASSERTION_MISMATCH;
use reml_mir::{
    is_canonical_capability_id, CapabilityStage, MIR_CAPABILITY_ATTRIBUTE_PREFIX,
    MIR_CAPABILITY_REQUIREMENT_SCHEMA,
};
use reml_contracts::target_layout::MemoryLayoutQuery;


/// `Atomic` の値を、整数の幅で折り返して更新する操作。
fn updates_integer(operation: StdApiId) -> bool {
    operation == StdApiId::from_canonical_path("std.concurrency.atomic.fetch_add")
        || operation == StdApiId::from_canonical_path("std.concurrency.atomic.fetch_sub")
}

impl ExecutableMirProgram {
    pub(super) fn constructor_identity(&self, ty: &str, name: &str) -> Option<String> {
        let ty = ty.split_once('<').map_or(ty, |(name, _)| name);
        let (owner, leaf) = name.rsplit_once("::").unwrap_or((ty, name));
        if self
            .sum_variants
            .get(owner)
            .is_some_and(|variants| variants.contains(leaf))
        {
            return Some(format!("{owner}::{leaf}"));
        }
        is_constructor(name).then(|| name.to_owned())
    }

    /// Returns the entry function's declared return type.
    pub fn entry_return_type(&self, entry: &str) -> Option<&str> {
        self.function_indices
            .get(entry)
            .and_then(|index| self.functions.get(*index))
            .map(|function| function.wire.return_type.as_str())
    }

    pub fn load_json(bytes: &[u8]) -> Result<Self, MirDiagnostic> {
        Self::load_with_audio(bytes, None)
    }

    pub fn load_with_audio(
        bytes: &[u8],
        audio_operation: Option<MirAudioOperation>,
    ) -> Result<Self, MirDiagnostic> {
        let wire: MirProgramWire = serde_json::from_slice(bytes).map_err(|error| {
            MirDiagnostic::new(
                "execution.mir.control_invalid",
                format!("malformed MIR JSON: {error}"),
            )
        })?;
        wire.header.compatibility().map_err(|error| {
            MirDiagnostic::new("execution.mir.schema_unsupported", error.to_string())
        })?;
        let producer = wire.header.producer.as_ref().ok_or_else(|| {
            MirDiagnostic::new("execution.mir.control_invalid", "MIR producer is missing")
        })?;
        if producer.name != MIR_PRODUCER_NAME {
            return Err(MirDiagnostic::new(
                "execution.mir.control_invalid",
                format!("unsupported MIR producer: {}", producer.name),
            ));
        }
        let target = wire.header.target_contract.as_ref().ok_or_else(|| {
            MirDiagnostic::new(
                "execution.mir.control_invalid",
                "MIR target contract is missing",
            )
        })?;
        validate_target_contract(target)?;
        if ["invariant_enforcements", "loop_contracts"]
            .iter()
            .any(|field| wire.extra.contains_key(*field))
        {
            return Err(MirDiagnostic::new(
                "execution.mir.retired_field",
                "旧証明情報を含むMIRです。必要な実行時検査をソースに記述して、再コンパイルしてください。",
            ));
        }
        reml_contracts::target_layout::c_struct::validate_constructions(
            &wire.c_structs,
            wire.functions.iter().map(|function| function.exprs.as_slice())
                .chain(wire.active_patterns.iter().map(|pattern| pattern.executable.exprs.as_slice())),
        )
        .map_err(|error| MirDiagnostic::new("execution.mir.c_struct.invalid_layout", error.to_string()))?;
        if !wire.externs.is_empty() {
            return Err(MirDiagnostic::new(
                "execution.mir.ffi_unsupported",
                "extern declarations are unsupported by the mir engine",
            ));
        }
        if !wire.plugin_bootstrap.is_empty() {
            return Err(MirDiagnostic::new(
                "execution.mir.variant_unsupported",
                "plugin bootstrap is outside the practical MIR subset",
            ));
        }
        let mut function_indices = HashMap::new();
        let mut functions = Vec::new();
        let mut dict_refs = HashMap::new();
        for reference in &wire.dict_refs {
            if let Some(id) = reference.id {
                if dict_refs.insert(id, reference).is_some() {
                    return Err(MirDiagnostic::new(
                        "execution.mir.type_contract_missing",
                        "MIR witness ID が重複しています",
                    ));
                }
            }
        }
        for mut function in wire.functions {
            function.resolve_call_effects().map_err(|message| {
                MirDiagnostic::new(
                    "execution.mir.effect_row_mismatch",
                    format!("関数 `{}` のMIRを再ビルドしてください。{message}", function.name),
                )
            })?;
            validate_capability_requirements(&function)?;
            function.validate_allocation_contract().map_err(|code| {
                MirDiagnostic::new(
                    format!("execution.mir.{code}"),
                    format!(
                        "function `{}` has an invalid allocation contract",
                        function.name
                    ),
                )
            })?;
            if function.varargs {
                return Err(MirDiagnostic::new(
                    "execution.mir.variadic_unsupported",
                    format!(
                        "variadic function `{}` is unsupported by the mir engine",
                        function.name
                    ),
                ));
            }
            if function_indices.contains_key(&function.name) {
                return Err(MirDiagnostic::new(
                    "execution.mir.control_invalid",
                    format!("duplicate function: {}", function.name),
                ));
            }
            let index = functions.len();
            function_indices.insert(function.name.clone(), index);
            functions.push(prelink_function(function, &dict_refs)?);
        }
        let mut execution_graphs = HashMap::new();
        for graph in wire.execution_graphs {
            let graph_id = graph.graph_id.clone();
            let validated = validate_execution_graph(graph).map_err(|errors| {
                let first = &errors[0];
                MirDiagnostic::new(
                    "execution.graph.validation_failed",
                    format!("{} at {}: {}", first.code, first.path, first.detail),
                )
                .with_detail("graph_id", graph_id.clone())
                .with_detail("validation_code", first.code)
                .with_detail("validation_path", first.path.clone())
            })?;
            validate_execution_graph_callables(&validated, &function_indices, &functions)?;
            if execution_graphs
                .insert(graph_id.clone(), validated)
                .is_some()
            {
                return Err(MirDiagnostic::new(
                    "execution.graph.duplicate",
                    format!("duplicate execution graph: {graph_id}"),
                ));
            }
        }
        if functions.is_empty() {
            return Err(MirDiagnostic::new(
                "execution.mir.function_unresolved",
                "MIR program has no functions",
            ));
        }
        let mut active_pattern_indices = HashMap::new();
        for item in wire.active_patterns {
            let name = item.executable.name.clone();
            let index = functions.len();
            let function = MirFunctionEnvelope {
                definition: None,
                name: reml_mir::active_pattern_symbol(&name),
                is_public: false,
                span: item.executable.span,
                attributes: Vec::new(),
                allocation_summary_schema: None,
                allocation_summary: reml_mir::MirAllocationSummary::Unknown,
                allocation_evidence: Vec::new(),
                allocation_body_sha256: None,
                capability_requirements: Vec::new(),
                declared_effects: Vec::new(),
                effects: None,
             effect_details: None,
                call_effects: None,
                params: item.executable.params.clone(),
                generic_layout_params: Vec::new(),
                varargs: false,
                return_type: "active_pattern_result".into(),
                is_unsafe: false,
                body: item.executable.body,
                exprs: item.executable.exprs.clone(),
                dict_ref_ids: item.executable.dict_ref_ids.clone(),
            };
            functions.push(prelink_function(function, &dict_refs)?);
            if active_pattern_indices
                .insert(name.clone(), (index, item.kind, item.return_carrier))
                .is_some()
            {
                return Err(MirDiagnostic::new(
                    "execution.mir.function_duplicate",
                    format!("duplicate active pattern: {name}"),
                ));
            }
        }
        let needs_type_bindings = functions
            .iter()
            .flat_map(|function: &ExecutableFunction| &function.wire.exprs)
            .any(|expr| expr.ty.starts_with('\'') && expr.std_api_id.is_some_and(updates_integer));
        let program = Self {
            needs_type_bindings,
            audio_operation: wire.graphics_profiles
                .get(reml_contracts::stdlib::v3::PROFILE_AUDIO_ID)
                .copied().zip(audio_operation),
            functions,
            memory_layout_values: HashMap::new(),
            c_struct_layout_values: HashMap::new(),
            c_structs: wire.c_structs,
            function_indices,
            active_pattern_indices,
            module_bindings: wire.module_bindings,
            sum_variants: wire
                .sum_types
                .into_iter()
                .map(|sum| {
                    (
                        sum.name,
                        sum.variants
                            .into_iter()
                            .map(|variant| variant.name)
                            .collect(),
                    )
                })
                .collect(),
            debug: wire.debug,
            run_config: wire.run_config,
            execution_graphs,
            used_single_use_graphs: RefCell::new(HashSet::new()),
        };
        program.preflight_variants()?;
        Ok(program)
    }

    /// 対象のデータレイアウトで問い合わせを解決する。検査済みのMIR本体は保持する。
    pub fn load_json_with_memory_layout(
        bytes: &[u8],
        project: impl FnMut(MemoryLayoutQuery<'_>) -> Option<u64>,
    ) -> Result<Self, MirDiagnostic> {
        Self::load_json(bytes)?.resolve_memory_layout(project)
    }

    pub fn c_structs(&self) -> &[reml_contracts::target_layout::c_struct::CStructDeclaration] {
        &self.c_structs
    }

    pub fn resolve_memory_layout(
        mut self,
        mut project: impl FnMut(MemoryLayoutQuery<'_>) -> Option<u64>,
    ) -> Result<Self, MirDiagnostic> {
        for function in &self.functions {
            for expr in &function.wire.exprs {
                let MirWireExprKind::Identifier { ident } = &expr.kind else {
                    continue;
                };
                let Some(name) = crate::operations::json_name_ref(ident) else {
                    continue;
                };
                let Some(query) = MemoryLayoutQuery::parse(name) else {
                    continue;
                };
                if expr.ty != query.result_type() {
                    return Err(at_expr(
                        &function.wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        format!("レイアウト問い合わせの結果型には {} が必要です。", query.result_type()),
                    ));
                }
                if !self.memory_layout_values.contains_key(name) {
                    let value = project(query).ok_or_else(|| {
                        at_expr(
                            &function.wire.name,
                            expr,
                            "execution.mir.layout_type_unsupported",
                            if query.type_token.contains('\'') {
                                "型引数の大きさは MIR 実行では調べられません。ネイティブの AOT を使ってください。"
                                    .to_owned()
                            } else {
                                format!(
                                    "対象のデータレイアウトには `{}` の情報がありません。",
                                    query.type_token
                                )
                            },
                        )
                        .with_detail("type", query.type_token)
                    })?;
                    self.memory_layout_values.insert(name.to_owned(), value);
                }
            }
        }
        Ok(self)
    }

    /// 選んだ ABI で確定する構造体の記述を、実行前に検査する。
    pub fn resolve_c_struct_layouts(
        mut self,
        project: impl Fn(&str) -> Option<CStructDescription>,
    ) -> Result<Self, MirDiagnostic> {
        use reml_contracts::target_layout::c_struct::description_target;
        for function in &self.functions {
            for expression in &function.wire.exprs {
                let MirWireExprKind::Identifier { ident } = &expression.kind else { continue; };
                let Some(identifier) = crate::operations::json_name_ref(ident) else { continue; };
                let Some(name) = description_target(identifier) else { continue; };
                if self.c_struct_layout_values.contains_key(name) {
                    continue;
                }
                let layout = project(name).ok_or_else(|| at_expr(
                    &function.wire.name,
                    expression,
                    "execution.mir.layout_type_unsupported",
                    format!("対象のデータレイアウトには `{name}` の情報がありません。"),
                ))?;
                self.c_struct_layout_values.insert(name.into(), layout);
            }
        }
        Ok(self)
    }

    /// Registers a versioned execution graph ABI envelope with the current program.
    /// Rejects an invalid ABI, schema, graph, or callable before registration.
    pub fn register_execution_graph_abi(&mut self, bytes: &[u8]) -> Result<(), MirDiagnostic> {
        let text = std::str::from_utf8(bytes).map_err(|error| {
            MirDiagnostic::new("execution.graph.abi.decode_failed", error.to_string())
        })?;
        let envelope = read_execution_graph_abi(text)
            .map_err(|error| MirDiagnostic::new(error.code, error.detail))?;
        let graph_id = envelope.graph.graph_id.clone();
        let validated = validate_execution_graph(envelope.graph).map_err(|errors| {
            let first = &errors[0];
            MirDiagnostic::new(
                "execution.graph.validation_failed",
                format!("{} at {}: {}", first.code, first.path, first.detail),
            )
        })?;
        validate_execution_graph_callables(&validated, &self.function_indices, &self.functions)?;
        if self.execution_graphs.contains_key(&graph_id) {
            return Err(MirDiagnostic::new(
                "execution.graph.duplicate",
                format!("duplicate execution graph: {graph_id}"),
            ));
        }
        self.execution_graphs.insert(graph_id, validated);
        Ok(())
    }

    pub fn run(
        &self,
        entry: &str,
        args: Vec<MirValue>,
        options: InterpreterOptions,
    ) -> InterpreterOutcome {
        Machine::new(self, options).run(entry, args, false)
    }

    /// 値の埋め込みに使う型付き評価結果を返す。実行時のモジュール初期化は行わない。
    pub fn evaluate_const(
        &self,
        entry: &str,
        budget: ResourceBudget,
    ) -> Result<MirValue, MirDiagnostic> {
        let options = InterpreterOptions {
            profile: ExecutionProfileId::Const,
            budget,
            ..InterpreterOptions::default()
        };
        Machine::new(self, options).evaluate_const(entry)
    }

    pub fn run_profiled(
        &self,
        entry: &str,
        args: Vec<MirValue>,
        options: InterpreterOptions,
        profiler: &ProfileRecorder,
    ) -> InterpreterOutcome {
        let timing = profiler.scope();
        let mut machine = Machine::new(self, options);
        machine.profiler = Some(profiler.clone());
        let result = machine.run(entry, args, false);
        profiler.finish(timing);
        result
    }

    /// Executes a test harness whose validated return type is `Unit` or `Result<Unit, TestFailure>`.
    pub fn run_test(&self, entry: &str, options: InterpreterOptions) -> InterpreterOutcome {
        self.run_test_with_child_start(entry, options, &mut |_| {})
    }

    pub fn run_test_with_child_start(
        &self,
        entry: &str,
        options: InterpreterOptions,
        on_child_test_start: &mut dyn FnMut(&str),
    ) -> InterpreterOutcome {
        let mut machine = Machine::new(self, options);
        machine.report_child_cases = true;
        machine.on_child_test_start = Some(on_child_test_start);
        machine.run(entry, Vec::new(), true)
    }

    /// Executes a validated graph directly on the same machine as an ordinary entry point.
    pub fn run_execution_graph(
        &self,
        graph_id: &str,
        input: MirValue,
        options: InterpreterOptions,
    ) -> InterpreterOutcome {
        Machine::new(self, options).run_execution_graph(graph_id, input)
    }

    pub fn execution_graph_ids(&self) -> impl Iterator<Item = &str> {
        self.execution_graphs.keys().map(String::as_str)
    }

    pub fn entry_arity(&self, entry: &str) -> Option<usize> {
        self.function_indices
            .get(entry)
            .map(|index| self.functions[*index].wire.params.len())
    }

    pub fn debug_info(&self) -> Option<&MirDebugInfo> {
        self.debug.as_ref()
    }
    pub fn run_config(&self) -> Option<&JsonValue> {
        self.run_config.as_ref()
    }

    fn preflight_variants(&self) -> Result<(), MirDiagnostic> {
        for function in &self.functions {
            for expr in &function.wire.exprs {
                let invalid_async = match &expr.kind {
                    MirWireExprKind::PerformCall { call } if call.effect_op_id == JOIN => {
                        !function.expr_indices.get(&call.argument)
                            .is_some_and(|index| function.wire.exprs[*index].ty.starts_with("Task<"))
                    }
                    MirWireExprKind::PerformCall { call } if matches!(call.effect_op_id, ASYNC_SPAWN | SPAWN_TRY | RACE_ARM) => {
                        !function.expr_indices.get(&call.argument)
                            .is_some_and(|index| function.wire.exprs[*index].ty.starts_with("()"))
                    }
                    _ => false,
                };
                if invalid_async {
                    return Err(at_expr(
                        &function.wire.name,
                        expr,
                        "execution.mir.variant_unsupported",
                        "タスクの操作には引数なしの関数と正準の呼び出し形式が必要です",
                    )
                    .with_detail("stage", "prelink"));
                }
                if pointer_type(&expr.ty) {
                    return Err(at_expr(
                        &function.wire.name,
                        expr,
                        "execution.mir.pointer_unsupported",
                        "raw pointer values require a target-aware memory model",
                    ));
                }
                if let Some(id) = expr
                    .runtime_call_id
                    .filter(|id| !matches!(*id, GENERATOR_FROM_THUNK | ASSERTION_MISMATCH))
                {
                    let message = if runtime_operation(id).is_some() {
                        "RuntimeCallId belongs to the Experimental async runtime subset"
                    } else {
                        "RuntimeCallId is not present in the shared operation manifest"
                    };
                    let code = if runtime_operation(id).is_some() {
                        "execution.mir.variant_unsupported"
                    } else {
                        "execution.mir.operation_unresolved"
                    };
                    return Err(at_expr(&function.wire.name, expr, code, message));
                }
                if let Some(id) = expr.std_api_id {
                    let operation = match &expr.kind {
                        MirWireExprKind::Identifier { .. }
                        | MirWireExprKind::FieldAccess { .. } => Some(expr),
                        MirWireExprKind::Call { callee, .. } => function
                            .expr_indices
                            .get(callee)
                            .map(|index| &function.wire.exprs[*index]),
                        _ => None,
                    };
                    let name = match operation.map(|operation| &operation.kind) {
                        Some(MirWireExprKind::Identifier { ident }) => json_name(ident),
                        Some(MirWireExprKind::FieldAccess { .. }) => canonical_value_path(id),
                        _ => None,
                    }
                    .ok_or_else(|| {
                        at_expr(
                            &function.wire.name,
                            expr,
                            "execution.mir.operation_unresolved",
                            "StdApiId must be attached to a named operation",
                        )
                    })?;
                    let canonical = canonical_std_operation_name(&name, id);
                    if canonical.is_none() {
                        return Err(at_expr(
                            &function.wire.name,
                            expr,
                            "execution.mir.operation_unresolved",
                            "StdApiId is unknown or does not match the canonical operation name",
                        )
                        .with_detail("operation_path", name.clone())
                        .with_detail("std_api_id", id.0)
                        .with_detail("engine", "mir")
                        .with_detail("stage", "prelink")
                        .with_detail("expected_owner", "stdlib_api_manifest"));
                    }
                    let canonical = canonical.expect("canonical operation was validated above");
                    if (canonical.starts_with("profile.audio.") && self.audio_operation.is_none())
                        || mir_std_operation_availability(&canonical)
                        == MirStdOperationAvailability::Unsupported
                    {
                        let source_path = reml_contracts::stdlib::v3::source_spelling(&canonical);
                        return Err(at_expr(
                            &function.wire.name,
                            expr,
                            "execution.mir.operation_unsupported",
                            format!("MIR engine does not implement operation: {source_path}"),
                        )
                        .with_detail("operation_path", canonical)
                        .with_detail("std_api_id", id.0)
                        .with_detail("engine", "mir")
                        .with_detail("stage", "prelink")
                        .with_detail("expected_owner", "reml_interpreter"));
                    }
                }
                let unsupported = match &expr.kind {
                    MirWireExprKind::ExternAddress { .. }
                    | MirWireExprKind::FunctionAddress { .. } => Some((
                        "execution.mir.ffi_unsupported",
                        "C 関数ポインタは MIR インタプリタで扱えません",
                    )),
                    MirWireExprKind::Asm { .. } | MirWireExprKind::LlvmIr { .. } => Some((
                        "execution.mir.native_unsupported",
                        "native embedding is unsupported by the mir engine",
                    )),
                    MirWireExprKind::Unsafe { .. } => Some((
                        "execution.mir.unsafe_policy_denied",
                        "unsafe MIR is denied by the mir engine",
                    )),
                    MirWireExprKind::Unknown => {
                        Some(("execution.mir.variant_unsupported", "unknown MIR variant"))
                    }
                    _ => None,
                };
                if let Some((code, message)) = unsupported {
                    let mut diagnostic = MirDiagnostic::new(code, message);
                    diagnostic.function = Some(function.wire.name.clone().into_boxed_str());
                    diagnostic.expr_id = Some(expr.id);
                    diagnostic.span = expr.span;
                    return Err(diagnostic);
                }
            }
        }
        Ok(())
    }
}

fn validate_target_contract(target: &MirTargetContract) -> Result<(), MirDiagnostic> {
    if !target.is_current() {
        Err(MirDiagnostic::new(
            "execution.mir.control_invalid",
            format!(
                "unsupported target contract: {} {}",
                target.name, target.version
            ),
        ))
    } else {
        Ok(())
    }
}

fn validate_capability_requirements(
    function: &MirFunctionEnvelope<MirWireExpr>,
) -> Result<(), MirDiagnostic> {
    let mut seen = HashSet::new();
    let invalid = |reason: &str| {
        MirDiagnostic::new(
            "execution.mir.capability_requirement_invalid",
            format!("関数 `{}` の権限要求が不正です。{reason}", function.name),
        )
    };
    for attribute in function
        .attributes
        .iter()
        .filter(|attribute| attribute.starts_with(MIR_CAPABILITY_ATTRIBUTE_PREFIX))
    {
        if !function
            .capability_requirements
            .iter()
            .any(|requirement| requirement.matches_attribute(attribute))
        {
            return Err(invalid("関数属性に対応するIDとStageの要求が記録されていません。"));
        }
    }
    for requirement in &function.capability_requirements {
        if requirement.schema_version != MIR_CAPABILITY_REQUIREMENT_SCHEMA {
            return Err(invalid("権限要求の形式に対応していません。"));
        }
        if requirement.target != function.name {
            return Err(invalid("権限要求の対象が関数名と一致しません。"));
        }
        let id = requirement
            .id
            .as_deref()
            .filter(|id| is_canonical_capability_id(id))
            .ok_or_else(|| invalid("正準の権限 ID が必要です。"))?;
        if !seen.insert(id) {
            return Err(invalid("同じ権限 ID が重複しています。"));
        }
        let required = CapabilityStage::parse(&requirement.stage)
            .ok_or_else(|| invalid("権限要求の Stage に対応していません。"))?;
        if !requirement.has_compile_grant(required) {
            let actual = requirement.compile_grant_stage.as_deref();
            let source = requirement.compile_grant_source.as_deref().unwrap_or("MIR.compile_grant_stage");
            return Err(MirDiagnostic::new(
                "execution.mir.capability_compile_stage_insufficient",
                format!(
                    "関数 `{}` の権限 `{id}` が要求するコンパイル Stage は `{}` です。記録された Stage は `{}`（設定元 `{source}`）です。",
                    function.name, required.as_str(), actual.unwrap_or("未記録"),
                ),
            )
            .with_detail("capability", id)
            .with_detail("required_stage", required.as_str())
            .with_detail("actual_stage", serde_json::json!(actual))
            .with_detail("source", source));
        }
        let Some(actual) = requirement.recorded_runtime_grant_stage(id) else {
            return Err(MirDiagnostic::new(
                "execution.mir.capability_grant_missing",
                format!("関数 `{}` に必要な同一IDの権限 `{id}` が成果物に記録されていません。要求 Stage は `{}` です。", function.name, required.as_str()),
            ).with_detail("capability", id).with_detail("required_stage", required.as_str()));
        };
        if actual < required {
            return Err(MirDiagnostic::new(
                "execution.mir.capability_grant_stage_insufficient",
                format!("関数 `{}` の実行時権限 `{id}` に必要な Stage は `{}` です。成果物に記録された付与 Stage は `{}` です。", function.name, required.as_str(), actual.as_str()),
            ).with_detail("capability", id).with_detail("required_stage", required.as_str()).with_detail("actual_stage", actual.as_str()));
        }
    }
    Ok(())
}

fn prelink_function(
    function: MirFunctionEnvelope<MirWireExpr>,
    dict_refs: &HashMap<usize, &MirDictRef>,
) -> Result<ExecutableFunction, MirDiagnostic> {
    let mut expr_indices = HashMap::new();
    for (index, expr) in function.exprs.iter().enumerate() {
        if expr.ty.trim().is_empty() {
            return Err(at_expr(
                &function.name,
                expr,
                "execution.mir.type_contract_missing",
                "expression type is missing",
            ));
        }
        if expr_indices.insert(expr.id, index).is_some() {
            return Err(at_expr(
                &function.name,
                expr,
                "execution.mir.control_invalid",
                "duplicate expression ID",
            ));
        }
    }
    if !expr_indices.contains_key(&function.body) {
        return Err(MirDiagnostic::new(
            "execution.mir.expr_unresolved",
            format!(
                "function {} body {} is unresolved",
                function.name, function.body
            ),
        ));
    }
    for expr in &function.exprs {
        for reference in expr_references(expr) {
            if !expr_indices.contains_key(&reference) {
                return Err(at_expr(
                    &function.name,
                    expr,
                    "execution.mir.expr_unresolved",
                    format!("expression reference {reference} is unresolved"),
                ));
            }
        }
    }
    detect_expression_cycles(&function, &expr_indices)?;
    validate_defer_control(&function, &expr_indices)?;
    let mut native_io_methods = HashMap::new();
    for call in &function.exprs {
        if let Some(message) = call
            .std_api_id
            .and_then(reml_contracts::stdlib_api::retired_collection_message)
        {
            return Err(at_expr(
                &function.name,
                call,
                "execution.mir.retired_collection_api",
                message,
            ));
        }
        if let Some(message) = call
            .std_api_id
            .and_then(reml_contracts::stdlib_api::retired_utf8_conversion_message)
        {
            return Err(at_expr(
                &function.name,
                call,
                "execution.mir.retired_utf8_conversion",
                message,
            ));
        }
        reml_mir::validate_shuffle_buffer(call, |id| {
            expr_indices.get(&id).map(|&index| &function.exprs[index])
        })
        .map_err(|message| {
            at_expr(
                &function.name,
                call,
                "execution.mir.type_contract_missing",
                message,
            )
        })?;
        reml_mir::validate_storage_projection(call, |id| {
            expr_indices.get(&id).map(|&index| &function.exprs[index])
        })
        .map_err(|message| {
            at_expr(
                &function.name,
                call,
                "execution.mir.type_contract_missing",
                message,
            )
        })?;
        reml_mir::validate_table_receiver(call, |id| {
            expr_indices.get(&id).map(|&index| &function.exprs[index])
        })
        .map_err(|message| {
            at_expr(
                &function.name,
                call,
                "execution.mir.retired_collection_api",
                message,
            )
        })?;
        reml_mir::validate_text_byte_slice(call).map_err(|message| {
            at_expr(
                &function.name,
                call,
                "execution.mir.text_byte_slice_contract",
                message,
            )
        })?;
        let resolved = NativeIoMethod::validate_call(
            call,
            |id| expr_indices.get(&id).map(|&index| &function.exprs[index]),
            |id| dict_refs.get(&id).copied(),
        )
        .map_err(|message| {
            at_expr(
                &function.name,
                call,
                "execution.mir.type_contract_missing",
                message,
            )
        })?;
        if let Some((method, _)) = resolved {
            native_io_methods.insert(call.id, method);
        }
    }
    Ok(ExecutableFunction {
        wire: function,
        expr_indices,
        native_io_methods,
    })
}

fn validate_defer_control(
    function: &MirFunctionEnvelope<MirWireExpr>,
    indices: &HashMap<usize, usize>,
) -> Result<(), MirDiagnostic> {
    let mut pending = Vec::new();
    for expr in &function.exprs {
        if let MirWireExprKind::Block {
            statements,
            defers,
            defer_lifo,
            ..
        } = &expr.kind
        {
            let start = pending.len();
            pending.extend(
                statements
                    .iter()
                    .filter_map(|statement| match &statement.kind {
                        MirWireStmtKind::Defer { expr } => Some(*expr),
                        _ => None,
                    }),
            );
            if pending.len() == start {
                pending.extend(if defer_lifo.is_empty() {
                    defers
                } else {
                    defer_lifo
                });
            }
        }
    }
    let mut visited = HashSet::new();
    while let Some(id) = pending.pop() {
        if !visited.insert(id) {
            continue;
        }
        let expr = &function.exprs[indices[&id]];
        match &expr.kind {
            MirWireExprKind::Return { .. } | MirWireExprKind::Propagate { .. } => {
                return Err(at_expr(
                    &function.name,
                    expr,
                    "execution.mir.defer_control_escape",
                    "return or propagation cannot leave a defer action",
                ));
            }
            // A lambda body has its own function boundary.
            MirWireExprKind::Lambda { .. } => {}
            _ => pending.extend(expr_references(expr)),
        }
    }
    Ok(())
}

fn expr_references(expr: &MirWireExpr) -> Vec<usize> {
    match &expr.kind {
        MirWireExprKind::AsCast { expr, .. }
        | MirWireExprKind::FunctionAddress { function: expr } => vec![*expr],
        MirWireExprKind::FormatCall { args, .. } => args.clone(),
        MirWireExprKind::Block {
            statements,
            tail,
            defers,
            defer_lifo,
        } => {
            let mut result = Vec::new();
            for statement in statements {
                match &statement.kind {
                    MirWireStmtKind::Let { value, .. } => result.push(*value),
                    MirWireStmtKind::Expr { expr } | MirWireStmtKind::Defer { expr } => {
                        result.push(*expr)
                    }
                    MirWireStmtKind::Assign { target, value } => {
                        result.push(*target);
                        result.push(*value);
                    }
                    MirWireStmtKind::Expect { condition }
                    | MirWireStmtKind::Require { condition } => result.push(*condition),
                }
            }
            result.extend(tail.iter().copied());
            result.extend(defers.iter().copied());
            result.extend(defer_lifo.iter().copied());
            result
        }
        MirWireExprKind::Return { value } => value.iter().copied().collect(),
        MirWireExprKind::Propagate { expr } => vec![*expr],
        MirWireExprKind::Panic { argument } => argument.iter().copied().collect(),
        MirWireExprKind::Lambda { body, .. } => vec![*body],
        MirWireExprKind::Rec { target, .. } => vec![*target],
        MirWireExprKind::Match { target, arms, .. } => {
            let mut result = vec![*target];
            for arm in arms {
                result.extend(arm.guard.iter().copied());
                result.push(arm.body);
            }
            result
        }
        MirWireExprKind::Call { callee, args, .. } => {
            let mut result = vec![*callee];
            result.extend(args);
            result
        }
        MirWireExprKind::Binary { left, right, .. } => vec![*left, *right],
        MirWireExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => vec![*condition, *then_branch, *else_branch],
        MirWireExprKind::While { condition, body } => vec![*condition, *body],
        MirWireExprKind::WhileMatch { matched } => vec![*matched],
        MirWireExprKind::Loop { body } => vec![*body],
        MirWireExprKind::BreakValue { value } => vec![*value],
        MirWireExprKind::IterOpen { source } => vec![*source],
        MirWireExprKind::IterNext { cursor } => vec![*cursor],
        MirWireExprKind::For {
            iterator,
            body,
            lowered,
            ..
        } => std::iter::once(*iterator)
            .chain(std::iter::once(*body))
            .chain(lowered.iter().copied())
            .collect(),
        MirWireExprKind::LoopControl { .. } => Vec::new(),
        MirWireExprKind::ArrayLength { target } => vec![*target],
        MirWireExprKind::ArrayRepeat { value, .. } => vec![*value],
        MirWireExprKind::PerformCall { call } => vec![call.argument],
        MirWireExprKind::Handle { target, handler } => {
            let mut result = vec![*target];
            for entry in &handler.entries {
                match entry {
                    reml_mir::MirHandlerEntry::Operation { body, .. }
                    | reml_mir::MirHandlerEntry::Return { body, .. } => {
                        result.push(*body)
                    }
                }
            }
            result
        }
        MirWireExprKind::Resume { value } => vec![*value],
        MirWireExprKind::EffectBlock { body }
        | MirWireExprKind::Unsafe { body } => vec![*body],
        MirWireExprKind::Asm {
            outputs, inputs, ..
        } => outputs
            .iter()
            .map(|item| item.target)
            .chain(inputs.iter().map(|item| item.expr))
            .collect(),
        MirWireExprKind::LlvmIr { inputs, .. } => inputs.clone(),
        MirWireExprKind::Tuple { elements } | MirWireExprKind::Array { elements } => {
            elements.clone()
        }
        MirWireExprKind::Record { fields, .. } => fields.iter().map(|field| field.value).collect(),
        MirWireExprKind::FieldAccess { target, .. }
        | MirWireExprKind::TupleAccess { target, .. } => vec![*target],
        MirWireExprKind::Index { target, index } => vec![*target, *index],
        MirWireExprKind::Identifier { .. }
        | MirWireExprKind::ExternAddress { .. }
        | MirWireExprKind::Literal { .. }
        | MirWireExprKind::Unknown => Vec::new(),
    }
}

fn detect_expression_cycles(
    function: &MirFunctionEnvelope<MirWireExpr>,
    indices: &HashMap<usize, usize>,
) -> Result<(), MirDiagnostic> {
    fn visit(
        id: usize,
        function: &MirFunctionEnvelope<MirWireExpr>,
        indices: &HashMap<usize, usize>,
        visiting: &mut HashSet<usize>,
        done: &mut HashSet<usize>,
    ) -> Result<(), MirDiagnostic> {
        if done.contains(&id) {
            return Ok(());
        }
        if !visiting.insert(id) {
            return Err(MirDiagnostic::new(
                "execution.mir.control_invalid",
                format!("cyclic expression graph in {} at {id}", function.name),
            ));
        }
        let expr = &function.exprs[indices[&id]];
        for child in expr_references(expr) {
            visit(child, function, indices, visiting, done)?;
        }
        visiting.remove(&id);
        done.insert(id);
        Ok(())
    }
    let mut visiting = HashSet::new();
    let mut done = HashSet::new();
    for expr in &function.exprs {
        visit(expr.id, function, indices, &mut visiting, &mut done)?;
    }
    Ok(())
}

pub(super) fn at_expr(
    function: &str,
    expr: &MirWireExpr,
    code: &str,
    message: impl Into<String>,
) -> MirDiagnostic {
    let mut diagnostic = MirDiagnostic::new(code, message.into().into_boxed_str());
    diagnostic.function = Some(function.into());
    diagnostic.expr_id = Some(expr.id);
    diagnostic.span = expr.span;
    diagnostic
}
