//! Concurrency plan operations. The shared entry point handles events and capability checks.
use super::super::*;

impl Machine<'_> {
    fn execute_graph_with_limits(
        &mut self,
        graph_id: &str,
        input: MirValue,
        fail_on_error: bool,
        limits: &reml_contracts::resource_limits::ResourceLimitSet,
    ) -> Result<MirValue, MirDiagnostic> {
        if limits.memory.is_none() && limits.cpu.is_none() {
            return self.execute_execution_graph(graph_id, input, fail_on_error);
        }
        let baselines = self.options.resource_baselines;
        let resolved = limits.resolve(baselines).map_err(|(dimension, error)| {
            let declaration = match dimension {
                "memory" => limits.memory.as_ref().map(|limit| limit.declaration_json()),
                _ => limits.cpu.as_ref().map(|quota| quota.declaration_json()),
            };
            self.resource_audit.push(serde_json::json!({
                "event": "execution.graph.resource_limit_rejected",
                "graph_id": graph_id,
                "dimension": dimension,
                "reason": error.name(),
                "declaration": declaration,
                "baselines": baselines,
            }));
            graph_diagnostic(
                MirDiagnostic::new("execution.graph.resource_denied", error.to_string())
                    .with_detail("resource", dimension)
                    .with_detail("reason", error.name())
                    .with_detail("declaration", serde_json::json!(declaration)),
                graph_id,
                "preflight",
            )
        })?;
        let enclosing_budget = self.options.budget.max_allocation_bytes;
        let allocation_start = self.usage.allocation_bytes;
        let mut audit = resolved.audit();
        audit["consumer"] = serde_json::json!("mir_graph");
        audit["graph_id"] = serde_json::json!(graph_id);
        let local_memory_limit = resolved.memory.map(|memory| {
            memory.hard_bytes.min(enclosing_budget.saturating_sub(allocation_start))
        });
        if let Some(bytes) = local_memory_limit {
            self.options.budget.max_allocation_bytes = allocation_start.saturating_add(bytes);
            audit["applied_allocation_bytes"] = serde_json::json!(bytes);
        }
        if resolved.cpu.is_some() {
            audit["applied_scheduler_slots"] = serde_json::json!(1);
        }
        self.resource_audit.push(audit);
        let result = self.execute_execution_graph(graph_id, input, fail_on_error);
        self.options.budget.max_allocation_bytes = enclosing_budget;
        result.map_err(|mut diagnostic| {
            if let Some(limit) = local_memory_limit.filter(|_| {
                diagnostic.details.get("resource").and_then(serde_json::Value::as_str)
                    == Some("allocation")
            }) {
                if let Some(observed) = diagnostic
                    .details
                    .get("observed")
                    .and_then(serde_json::Value::as_u64)
                {
                    diagnostic = diagnostic
                        .with_detail("observed", observed.saturating_sub(allocation_start));
                }
                diagnostic = diagnostic
                    .with_detail("limit", limit)
                    .with_detail("used", self.usage.allocation_bytes.saturating_sub(allocation_start))
                    .with_detail("unit", "bytes");
            }
            diagnostic
        })
    }

    pub(in crate::eval) fn call_concurrency_plan_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "std.concurrency.plan.flow" => match args.as_slice() {
                [callback] => execution_graph_callback_symbol(callback)
                    .map(|callback| {
                        execution_graph_handle(
                            vec![callback],
                            false,
                            self.execution_graph_id_at_call_site(function, expr),
                        )
                    })
                    .ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.graph.callable_unresolved",
                            "plan.flow requires a resolved function",
                        )
                    }),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "plan.flow expects one callable",
                )),
            },
            "std.concurrency.plan.then_step" => match args.as_slice() {
                [graph, callback] => {
                    let (callables, fail_on_error, graph_id) = execution_graph_handle_parts(graph)
                        .ok_or_else(|| {
                            at_expr(
                                &self.program.functions[function].wire.name,
                                expr,
                                "execution.graph.handle_invalid",
                                "plan.then_step requires an execution graph",
                            )
                        })?;
                    let callback = execution_graph_callback_symbol(callback).ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.graph.callable_unresolved",
                            "plan.then_step requires a resolved function",
                        )
                    })?;
                    let mut callables =
                        callables.into_iter().map(str::to_owned).collect::<Vec<_>>();
                    callables.push(callback);
                    Ok(execution_graph_handle(
                        callables,
                        fail_on_error,
                        self.execution_graph_id_at_call_site(function, expr)
                            .or_else(|| graph_id.map(str::to_owned)),
                    ))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "plan.then_step expects a graph and callable",
                )),
            },
            "std.concurrency.plan.fail_on_error" => match args.as_slice() {
                [graph] => {
                    let (callables, _, graph_id) =
                        execution_graph_handle_parts(graph).ok_or_else(|| {
                            at_expr(
                                &self.program.functions[function].wire.name,
                                expr,
                                "execution.graph.handle_invalid",
                                "plan.fail_on_error requires an execution graph",
                            )
                        })?;
                    Ok(execution_graph_handle(
                        callables.into_iter().map(str::to_owned).collect(),
                        true,
                        graph_id.map(str::to_owned),
                    ))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "plan.fail_on_error expects one graph",
                )),
            },
            "std.concurrency.plan.validate" => match args.as_slice() {
                [graph] if execution_graph_handle_parts(graph).is_some() => {
                    self.resolve_execution_graph_handle(graph)?;
                    self.allocate(adt("Ok", vec![graph.clone()]))
                }
                _ => self.allocate(adt(
                    "Err",
                    vec![MirValue::Constructor {
                        name: "UnsupportedTopology".into(),
                        args: Vec::new(),
                    }],
                )),
            },
            "std.concurrency.plan.run" => match args.as_slice() {
                [graph, input, options] => {
                    let resolved_graph = self.resolve_execution_graph_handle(graph);
                    let limits = validate_plan_run_options(options).map_err(|diagnostic| {
                        if let Ok((graph_id, _)) = &resolved_graph {
                            let diagnostic = graph_diagnostic(diagnostic, graph_id, "preflight");
                            self.audit_graph_diagnostic(&diagnostic);
                            return diagnostic;
                        }
                        diagnostic
                    })?;
                    let (graph_id, fail_on_error) = resolved_graph?;
                    let result = self.execute_graph_with_limits(
                        &graph_id,
                        input.clone(),
                        fail_on_error,
                        &limits,
                    );
                    match result {
                        Ok(value) => self.allocate(adt("Ok", vec![value])),
                        Err(diagnostic) => {
                            self.audit_graph_diagnostic(&diagnostic);
                            self.allocate(adt("Err", vec![execution_graph_error_value(&diagnostic)]))
                        }
                    }
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "plan.run expects graph, input, and PlanRunOptions",
                )),
            },
            "std.concurrency.plan.builder.create" => {
                let input_type =
                    generic_argument(&expr.ty, "PlanBuilder").unwrap_or_else(|| "Unknown".into());
                self.next_execution_graph_builder_id =
                    self.next_execution_graph_builder_id.saturating_add(1);
                let id = self.next_execution_graph_builder_id;
                let graph_id = format!("runtime:builder:{id}");
                let (builder, input) = ExecutionGraphBuilder::create(
                    graph_id,
                    input_type,
                    1,
                    expr.span.unwrap_or_default(),
                );
                self.execution_graph_builders.insert(id, builder);
                self.allocate(MirValue::Tuple(vec![
                    plan_builder_value(id),
                    plan_port_value(&input),
                ]))
            }
            "std.concurrency.plan.builder.add_source" => match args.as_slice() {
                [builder, callback] => {
                    let id = plan_builder_id(builder).ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.graph.handle_invalid",
                            "builder.add_source requires a PlanBuilder",
                        )
                    })?;
                    let builder = self.execution_graph_builders.remove(&id).ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.graph.handle_stale",
                            "PlanBuilder was already consumed",
                        )
                    })?;
                    let symbol = execution_graph_callback_symbol(callback).ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.graph.callable_unresolved",
                            "builder.add_source requires a resolved function",
                        )
                    })?;
                    let function_index = self
                        .program
                        .function_indices
                        .get(&symbol)
                        .copied()
                        .ok_or_else(|| {
                            at_expr(
                                &self.program.functions[function].wire.name,
                                expr,
                                "execution.graph.callable_unresolved",
                                format!("builder source is unresolved: {symbol}"),
                            )
                        })?;
                    let output_type = self.program.functions[function_index]
                        .wire
                        .return_type
                        .clone();
                    let (builder, node, output) =
                        builder.add_source(symbol, output_type, expr.span.unwrap_or_default());
                    self.execution_graph_builders.insert(id, builder);
                    self.allocate(adt(
                        "Ok",
                        vec![MirValue::Tuple(vec![
                            plan_builder_value(id),
                            plan_node_value(&node),
                            plan_port_value(&output),
                        ])],
                    ))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "builder.add_source expects builder and callable",
                )),
            },
            "std.concurrency.plan.builder.add_step" => match args.as_slice() {
                [builder, callback] => {
                    let id = plan_builder_id(builder).ok_or_else(|| {
                        MirDiagnostic::new("execution.graph.handle_invalid", "invalid PlanBuilder")
                    })?;
                    let builder = self.execution_graph_builders.remove(&id).ok_or_else(|| {
                        MirDiagnostic::new(
                            "execution.graph.handle_stale",
                            "PlanBuilder was consumed",
                        )
                    })?;
                    let symbol = execution_graph_callback_symbol(callback).ok_or_else(|| {
                        MirDiagnostic::new(
                            "execution.graph.callable_unresolved",
                            "builder.add_step requires a resolved function",
                        )
                    })?;
                    let function_index = self
                        .program
                        .function_indices
                        .get(&symbol)
                        .copied()
                        .ok_or_else(|| {
                            MirDiagnostic::new(
                                "execution.graph.callable_unresolved",
                                format!("builder step is unresolved: {symbol}"),
                            )
                        })?;
                    let callable = &self.program.functions[function_index].wire;
                    let input_type = callable
                        .params
                        .first()
                        .map(|param| param.ty.clone())
                        .ok_or_else(|| {
                            MirDiagnostic::new(
                                "execution.graph.callable_arity_mismatch",
                                "builder step requires one input",
                            )
                        })?;
                    if callable.params.len() != 1 {
                        return Err(MirDiagnostic::new(
                            "execution.graph.callable_arity_mismatch",
                            "builder step requires exactly one input",
                        ));
                    }
                    let (builder, node, input, output) = builder.add_step(
                        symbol,
                        input_type,
                        callable.return_type.clone(),
                        expr.span.unwrap_or_default(),
                    );
                    self.execution_graph_builders.insert(id, builder);
                    self.allocate(adt(
                        "Ok",
                        vec![MirValue::Tuple(vec![
                            plan_builder_value(id),
                            plan_node_value(&node),
                            plan_port_value(&input),
                            plan_port_value(&output),
                        ])],
                    ))
                }
                _ => Err(MirDiagnostic::new(
                    "execution.mir.type_contract_missing",
                    "builder.add_step expects builder and callable",
                )),
            },
            "std.concurrency.plan.builder.connect" => match args.as_slice() {
                [builder, source, target] | [builder, source, target, MirValue::UInt(1)] => {
                    let id = plan_builder_id(builder).ok_or_else(|| {
                        MirDiagnostic::new("execution.graph.handle_invalid", "invalid PlanBuilder")
                    })?;
                    let builder = self.execution_graph_builders.remove(&id).ok_or_else(|| {
                        MirDiagnostic::new(
                            "execution.graph.handle_stale",
                            "PlanBuilder was consumed",
                        )
                    })?;
                    let source = plan_port_handle(source).ok_or_else(|| {
                        MirDiagnostic::new("execution.graph.handle_invalid", "invalid source port")
                    })?;
                    let target = plan_port_handle(target).ok_or_else(|| {
                        MirDiagnostic::new("execution.graph.handle_invalid", "invalid target port")
                    })?;
                    match builder.connect(&source, &target, 1, expr.span.unwrap_or_default()) {
                        Ok(builder) => {
                            self.execution_graph_builders.insert(id, builder);
                            self.allocate(adt("Ok", vec![plan_builder_value(id)]))
                        }
                        Err(errors) => self
                            .allocate(adt("Err", vec![execution_graph_definition_error(&errors)])),
                    }
                }
                [builder, source, target, MirValue::UInt(capacity)] => {
                    let id = plan_builder_id(builder).ok_or_else(|| {
                        MirDiagnostic::new("execution.graph.handle_invalid", "invalid PlanBuilder")
                    })?;
                    let builder = self.execution_graph_builders.remove(&id).ok_or_else(|| {
                        MirDiagnostic::new(
                            "execution.graph.handle_stale",
                            "PlanBuilder was consumed",
                        )
                    })?;
                    let source = plan_port_handle(source).ok_or_else(|| {
                        MirDiagnostic::new("execution.graph.handle_invalid", "invalid source port")
                    })?;
                    let target = plan_port_handle(target).ok_or_else(|| {
                        MirDiagnostic::new("execution.graph.handle_invalid", "invalid target port")
                    })?;
                    let capacity = u32::try_from(*capacity).unwrap_or(u32::MAX);
                    match builder.connect(&source, &target, capacity, expr.span.unwrap_or_default())
                    {
                        Ok(builder) => {
                            self.execution_graph_builders.insert(id, builder);
                            self.allocate(adt("Ok", vec![plan_builder_value(id)]))
                        }
                        Err(errors) => self
                            .allocate(adt("Err", vec![execution_graph_definition_error(&errors)])),
                    }
                }
                _ => Err(MirDiagnostic::new(
                    "execution.mir.type_contract_missing",
                    "builder.connect expects builder, source, target, and optional capacity",
                )),
            },
            "std.concurrency.plan.builder.order_before" => match args.as_slice() {
                [builder, before, after] => {
                    let id = plan_builder_id(builder).ok_or_else(|| {
                        MirDiagnostic::new("execution.graph.handle_invalid", "invalid PlanBuilder")
                    })?;
                    let builder = self.execution_graph_builders.remove(&id).ok_or_else(|| {
                        MirDiagnostic::new(
                            "execution.graph.handle_stale",
                            "PlanBuilder was consumed",
                        )
                    })?;
                    let before = plan_node_handle(before).ok_or_else(|| {
                        MirDiagnostic::new("execution.graph.handle_invalid", "invalid before node")
                    })?;
                    let after = plan_node_handle(after).ok_or_else(|| {
                        MirDiagnostic::new("execution.graph.handle_invalid", "invalid after node")
                    })?;
                    match builder.order_before(&before, &after, expr.span.unwrap_or_default()) {
                        Ok(builder) => {
                            self.execution_graph_builders.insert(id, builder);
                            self.allocate(adt("Ok", vec![plan_builder_value(id)]))
                        }
                        Err(errors) => self
                            .allocate(adt("Err", vec![execution_graph_definition_error(&errors)])),
                    }
                }
                _ => Err(MirDiagnostic::new(
                    "execution.mir.type_contract_missing",
                    "builder.order_before expects builder and two nodes",
                )),
            },
            "std.concurrency.plan.builder.finish" => match args.as_slice() {
                [builder, output] => {
                    let id = plan_builder_id(builder).ok_or_else(|| {
                        MirDiagnostic::new("execution.graph.handle_invalid", "invalid PlanBuilder")
                    })?;
                    let builder = self.execution_graph_builders.remove(&id).ok_or_else(|| {
                        MirDiagnostic::new(
                            "execution.graph.handle_stale",
                            "PlanBuilder was consumed",
                        )
                    })?;
                    let output = plan_port_handle(output).ok_or_else(|| {
                        MirDiagnostic::new("execution.graph.handle_invalid", "invalid output port")
                    })?;
                    match builder.finish(&output) {
                        Ok(graph) => {
                            validate_execution_graph_callables(
                                &graph,
                                &self.program.function_indices,
                                &self.program.functions,
                            )?;
                            let graph_id = graph.graph().graph_id.clone();
                            let callables = graph
                                .graph()
                                .nodes
                                .iter()
                                .filter_map(|node| {
                                    execution_graph_callable_symbol(&node.callable_id)
                                        .map(str::to_owned)
                                })
                                .collect();
                            self.dynamic_execution_graphs
                                .insert(graph_id.clone(), graph);
                            self.allocate(adt(
                                "Ok",
                                vec![execution_graph_handle(callables, false, Some(graph_id))],
                            ))
                        }
                        Err(errors) => self
                            .allocate(adt("Err", vec![execution_graph_definition_error(&errors)])),
                    }
                }
                _ => Err(MirDiagnostic::new(
                    "execution.mir.type_contract_missing",
                    "builder.finish expects builder and output port",
                )),
            },
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.operation_unresolved",
                format!("operation is unsupported: {name}"),
            )),
        }
    }
}
