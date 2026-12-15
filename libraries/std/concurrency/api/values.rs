//! Contracts for public `std.concurrency` values and the internal async ABI.

use super::*;
use crate::stdlib::*;

pub(crate) const CONCURRENCY_RUNTIME_OPERATIONS: &[crate::execution::RuntimeOperationDescriptor] =
    &[
        crate::execution::RuntimeOperationDescriptor {
            key: "internal.async.sleep_ms_payload",
            symbol: "reml_std_concurrency_task_payload_sleep_ms",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "internal.async.wait_io_ms_payload",
            symbol: "reml_std_concurrency_task_payload_wait_io_ms",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "internal.async.sleep_ms_cancelable_payload",
            symbol: "reml_std_concurrency_task_payload_sleep_ms_cancelable",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "internal.async.cancel_after_ms_payload",
            symbol: "reml_std_concurrency_task_payload_cancel_after_ms",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "internal.async.timeout_payload",
            symbol: "reml_std_concurrency_task_payload_timeout",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "internal.async.timeout",
            symbol: "reml_std_concurrency_task_payload_timeout",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "internal.async.cancel_token_new",
            symbol: "reml_std_concurrency_task_cancel_token_new_handle",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "internal.async.cancel_token_free",
            symbol: "reml_std_concurrency_task_cancel_token_free_handle",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "internal.async.cancel_token_cancel",
            symbol: "reml_std_concurrency_task_cancel_token_cancel_handle",
        },
    ];

const VALUES: &[(&str, &str)] = &[
    ("std.concurrency.plan.flow", "plan"),
    ("std.concurrency.plan.then_step", "plan"),
    ("std.concurrency.plan.fail_on_error", "plan"),
    ("std.concurrency.plan.builder.create", "plan"),
    ("std.concurrency.plan.builder.add_source", "plan"),
    ("std.concurrency.plan.builder.add_step", "plan"),
    ("std.concurrency.plan.builder.connect", "plan"),
    ("std.concurrency.plan.builder.order_before", "plan"),
    ("std.concurrency.plan.builder.finish", "plan"),
    ("std.concurrency.plan.validate", "plan"),
    ("std.concurrency.plan.run", "plan"),
    ("std.concurrency.task.future.map", "task"),
    ("std.concurrency.task.join_task", "task"),
    ("std.concurrency.task.sleep_async", "task"),
    ("std.concurrency.task.spawn", "task"),
    ("std.concurrency.task.timeout", "task"),
    ("std.concurrency.task.restart_strategy.permanent", "scope"),
    ("std.concurrency.task.task_scope.cancel_all", "scope"),
    ("std.concurrency.task.task_scope.join_all", "scope"),
    ("std.concurrency.task.task_scope.spawn", "scope"),
    ("std.concurrency.task.spawn_supervised", "scope"),
    ("std.concurrency.task.with_task_scope", "scope"),
    ("std.concurrency.task.with_task_scope_options", "scope"),
    ("std.concurrency.stream.stream_batch.completed", "stream"),
    ("std.concurrency.stream.stream_batch.dropped", "stream"),
    ("std.concurrency.stream.stream_batch.items", "stream"),
    ("std.concurrency.stream.stream_batch.max_buffered", "stream"),
    ("std.concurrency.stream.stream_batch.pending", "stream"),
    ("std.concurrency.stream.close", "stream"),
    ("std.concurrency.stream.from_iter", "stream"),
    ("std.concurrency.stream.prefetch", "stream"),
    ("std.concurrency.stream.request", "stream"),
    ("std.concurrency.stream.with_plan", "stream"),
    ("std.concurrency.stream.with_resource_limits", "stream"),
    ("std.concurrency.actor.ask", "actor"),
    ("std.concurrency.actor.ask_with", "actor"),
    ("std.concurrency.actor.channel_metrics", "actor"),
    ("std.concurrency.actor.close_channel", "actor"),
    ("std.concurrency.actor.create_channel", "actor"),
    ("std.concurrency.actor.in_memory_system", "actor"),
    ("std.concurrency.actor.receive", "actor"),
    ("std.concurrency.actor.reply", "actor"),
    ("std.concurrency.actor.send", "actor"),
    ("std.concurrency.actor.snapshot_channel_metrics", "actor"),
    ("std.concurrency.actor.spawn_actor", "actor"),
    ("std.concurrency.actor.stop", "actor"),
    ("std.concurrency.actor.tell", "actor"),
    ("std.concurrency.resource.cpu_quota.cores", "resource"),
    ("std.concurrency.resource.cpu_quota.fraction", "resource"),
    ("std.concurrency.resource.cpu_quota.milli_cores", "resource"),
    ("std.concurrency.resource.cpu_quota.normalize", "resource"),
    ("std.concurrency.resource.memory_limit.hard", "resource"),
    (
        "std.concurrency.resource.memory_limit.mebibytes",
        "resource",
    ),
    ("std.concurrency.resource.memory_limit.relative", "resource"),
    (
        "std.concurrency.resource.memory_limit.relative_effective",
        "resource",
    ),
    ("std.concurrency.resource.memory_limit.resolve", "resource"),
    (
        "std.concurrency.resource.memory_limit.resolve_with_environment",
        "resource",
    ),
    (
        "std.concurrency.resource.resource_limit_set.new",
        "resource",
    ),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let surfaces = VALUES
        .iter()
        .map(|(path, lane)| surface(path, lane))
        .collect::<Vec<_>>();
    let frontend = surfaces.iter().map(|surface| {
        let signature = actor_p50_signature(&surface.canonical_path);
        let binding = if surface.canonical_path == "std.concurrency.plan.fail_on_error" {
            FrontendBinding::Custom { id: CustomSchemeId("std.concurrency.plan.fail_on_error.show-scheme-v1".into()) }
        } else if signature.is_some() {
            FrontendBinding::Generated
        } else {
            FrontendBinding::Custom { id: CustomSchemeId(format!("std.concurrency.family-schemes-v1:{}", surface.canonical_path)) }
        };
        let fingerprint_policy = if matches!(binding, FrontendBinding::Generated) {
            FingerprintPolicy::Exact
        } else {
            FingerprintPolicy::CustomScheme
        };
        FrontendSemantics { surface_key: surface.key.clone(), signature,
        binding,
        registration_phase: RegistrationPhase::DependentValue, depends_on: Vec::new(), produces: Vec::new(), aliases: Vec::new(),
        fingerprint_policy, source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_concurrency".into() }
    }).collect();
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES
            .iter()
            .map(|(path, lane)| execution(path, lane))
            .collect(),
        artifact_abis: internal_abis()
            .into_iter()
            .chain(actor_p50_abis())
            .collect(),
    }
}

fn actor_p50_signature(path: &str) -> Option<Signature> {
    let named_ty = |name: &str, args| named(name, args);
    let result = |ok, error| named_ty("Result", vec![ok, error]);
    let future = |value| named_ty("Future", vec![value]);
    let async_error = || named_ty("AsyncError", vec![]);
    let actor_ref = |value| named_ty("ActorRef", vec![value]);
    let sender = |value| named_ty("DslSender", vec![value]);
    let receiver = |value| named_ty("DslReceiver", vec![value]);
    let graph = |input, output| named_ty("ExecutionGraph", vec![input, output]);
    let builder = |input| named_ty("PlanBuilder", vec![input]);
    let input_port = |value| named_ty("InputPort", vec![value]);
    let output_port = |value| named_ty("OutputPort", vec![value]);
    let tuple = |elements| named_ty("Tuple", elements);
    let definition_error = || named_ty("ExecutionGraphDefinitionError", vec![]);
    let mut parameters = Vec::new();
    let mut ownership = Vec::new();
    let (type_parameters, output, effects) = match path {
        "std.concurrency.plan.flow" => {
            parameters = vec![Parameter {
                name: "source".into(),
                ty: function(Vec::new(), var("A")),
            }];
            ownership = vec![Ownership::Borrowed];
            (
                vec![tp("A")],
                graph(TypeExpr::primitive(PrimitiveType::Unit), var("A")),
                Vec::new(),
            )
        }
        "std.concurrency.plan.then_step" => {
            parameters = vec![
                Parameter {
                    name: "graph".into(),
                    ty: graph(var("I"), var("A")),
                },
                Parameter {
                    name: "step".into(),
                    ty: function(vec![var("A")], var("B")),
                },
            ];
            ownership = vec![Ownership::Owned, Ownership::Borrowed];
            (
                vec![tp("I"), tp("A"), tp("B")],
                graph(var("I"), var("B")),
                Vec::new(),
            )
        }
        "std.concurrency.plan.fail_on_error" => {
            parameters = vec![Parameter {
                name: "graph".into(),
                ty: graph(var("I"), result(var("T"), var("E"))),
            }];
            ownership = vec![Ownership::Owned];
            (
                vec![
                    tp("I"),
                    tp("T"),
                    TypeParameter {
                        name: "E".into(),
                        constraints: vec!["Show".into()],
                    },
                ],
                graph(var("I"), var("T")),
                Vec::new(),
            )
        }
        "std.concurrency.plan.builder.create" => (
            vec![tp("I")],
            tuple(vec![builder(var("I")), output_port(var("I"))]),
            Vec::new(),
        ),
        "std.concurrency.plan.builder.add_source" => {
            parameters = vec![
                Parameter {
                    name: "builder".into(),
                    ty: builder(var("I")),
                },
                Parameter {
                    name: "source".into(),
                    ty: function(Vec::new(), var("O")),
                },
            ];
            ownership = vec![Ownership::Owned, Ownership::Borrowed];
            (
                vec![tp("I"), tp("O")],
                result(
                    tuple(vec![
                        builder(var("I")),
                        named_ty("PlanNode", vec![]),
                        output_port(var("O")),
                    ]),
                    definition_error(),
                ),
                Vec::new(),
            )
        }
        "std.concurrency.plan.builder.add_step" => {
            parameters = vec![
                Parameter {
                    name: "builder".into(),
                    ty: builder(var("I")),
                },
                Parameter {
                    name: "step".into(),
                    ty: function(vec![var("A")], var("B")),
                },
            ];
            ownership = vec![Ownership::Owned, Ownership::Borrowed];
            (
                vec![tp("I"), tp("A"), tp("B")],
                result(
                    tuple(vec![
                        builder(var("I")),
                        named_ty("PlanNode", vec![]),
                        input_port(var("A")),
                        output_port(var("B")),
                    ]),
                    definition_error(),
                ),
                Vec::new(),
            )
        }
        "std.concurrency.plan.builder.connect" => {
            parameters = vec![
                Parameter {
                    name: "builder".into(),
                    ty: builder(var("I")),
                },
                Parameter {
                    name: "source".into(),
                    ty: output_port(var("T")),
                },
                Parameter {
                    name: "target".into(),
                    ty: input_port(var("T")),
                },
                Parameter {
                    name: "capacity".into(),
                    ty: named_ty("UInt32", vec![]),
                },
            ];
            ownership = vec![
                Ownership::Owned,
                Ownership::Copy,
                Ownership::Copy,
                Ownership::Copy,
            ];
            (
                vec![tp("I"), tp("T")],
                result(builder(var("I")), definition_error()),
                Vec::new(),
            )
        }
        "std.concurrency.plan.builder.order_before" => {
            parameters = vec![
                Parameter {
                    name: "builder".into(),
                    ty: builder(var("I")),
                },
                Parameter {
                    name: "before".into(),
                    ty: named_ty("PlanNode", vec![]),
                },
                Parameter {
                    name: "after".into(),
                    ty: named_ty("PlanNode", vec![]),
                },
            ];
            ownership = vec![Ownership::Owned, Ownership::Copy, Ownership::Copy];
            (
                vec![tp("I")],
                result(builder(var("I")), definition_error()),
                Vec::new(),
            )
        }
        "std.concurrency.plan.builder.finish" => {
            parameters = vec![
                Parameter {
                    name: "builder".into(),
                    ty: builder(var("I")),
                },
                Parameter {
                    name: "output".into(),
                    ty: output_port(var("O")),
                },
            ];
            ownership = vec![Ownership::Owned, Ownership::Copy];
            (
                vec![tp("I"), tp("O")],
                result(graph(var("I"), var("O")), definition_error()),
                Vec::new(),
            )
        }
        "std.concurrency.plan.validate" => {
            parameters = vec![Parameter {
                name: "graph".into(),
                ty: graph(var("I"), var("O")),
            }];
            ownership = vec![Ownership::Owned];
            (
                vec![tp("I"), tp("O")],
                result(graph(var("I"), var("O")), definition_error()),
                Vec::new(),
            )
        }
        "std.concurrency.plan.run" => {
            parameters = vec![
                Parameter {
                    name: "graph".into(),
                    ty: graph(var("I"), var("O")),
                },
                Parameter {
                    name: "input".into(),
                    ty: var("I"),
                },
                Parameter {
                    name: "options".into(),
                    ty: named_ty("PlanRunOptions", vec![]),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Owned, Ownership::Borrowed];
            (
                vec![tp("I"), tp("O")],
                result(var("O"), named_ty("ExecutionGraphError", vec![])),
                vec!["async".into()],
            )
        }
        "std.concurrency.actor.ask" | "std.concurrency.actor.ask_with" => {
            parameters = vec![
                Parameter {
                    name: "target".into(),
                    ty: actor_ref(var("Message")),
                },
                Parameter {
                    name: "make_message".into(),
                    ty: function(vec![named("ReplyTo", vec![var("Reply")])], var("Message")),
                },
            ];
            ownership = vec![Ownership::Borrowed; 2];
            let mut type_parameters = vec![tp("Message"), tp("Reply")];
            let value = if path.ends_with(".ask_with") {
                parameters.push(Parameter {
                    name: "decode_reply".into(),
                    ty: function(vec![var("Reply")], result(var("Output"), async_error())),
                });
                ownership.push(Ownership::Borrowed);
                type_parameters.push(tp("Output"));
                var("Output")
            } else {
                var("Reply")
            };
            parameters.push(Parameter {
                name: "timeout".into(),
                ty: named_ty("Duration", vec![]),
            });
            ownership.push(Ownership::Copy);
            (
                type_parameters,
                future(result(value, async_error())),
                vec!["async".into(), "timer".into()],
            )
        }
        "std.concurrency.actor.reply" => {
            parameters = vec![
                Parameter {
                    name: "target".into(),
                    ty: named("ReplyTo", vec![var("Reply")]),
                },
                Parameter {
                    name: "value".into(),
                    ty: var("Reply"),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Owned];
            (
                vec![tp("Reply")],
                TypeExpr::primitive(PrimitiveType::Bool),
                vec!["async".into()],
            )
        }
        "std.concurrency.actor.stop" => {
            parameters = vec![Parameter {
                name: "context".into(),
                ty: named_ty("ActorContext", vec![]),
            }];
            ownership = vec![Ownership::Borrowed];
            (
                Vec::new(),
                result(TypeExpr::primitive(PrimitiveType::Unit), async_error()),
                vec!["async".into()],
            )
        }
        "std.concurrency.actor.channel_metrics" => {
            parameters = vec![
                Parameter {
                    name: "receiver".into(),
                    ty: receiver(var("T")),
                },
                Parameter {
                    name: "channel_id".into(),
                    ty: named_ty("ChannelId", vec![]),
                },
                Parameter {
                    name: "options".into(),
                    ty: named_ty("ChannelMetricOptions", vec![]),
                },
            ];
            ownership = vec![Ownership::Borrowed; 3];
            (
                vec![tp("T")],
                result(named_ty("ChannelMetricsHandle", vec![]), async_error()),
                vec!["async".into(), "metrics".into()],
            )
        }
        "std.concurrency.actor.close_channel" => {
            parameters = vec![Parameter {
                name: "sender".into(),
                ty: sender(var("T")),
            }];
            ownership = vec![Ownership::BorrowedMut];
            (
                vec![tp("T")],
                result(TypeExpr::primitive(PrimitiveType::Unit), async_error()),
                vec!["async".into()],
            )
        }
        "std.concurrency.actor.create_channel" => {
            parameters = vec![
                Parameter {
                    name: "capacity".into(),
                    ty: TypeExpr::primitive(PrimitiveType::Int),
                },
                Parameter {
                    name: "codec".into(),
                    ty: named_ty("Codec", vec![var("Send"), var("Receive")]),
                },
            ];
            ownership = vec![Ownership::Copy, Ownership::Borrowed];
            (
                vec![tp("Send"), tp("Receive")],
                result(
                    named_ty("Tuple", vec![sender(var("Send")), receiver(var("Receive"))]),
                    async_error(),
                ),
                vec!["async".into()],
            )
        }
        "std.concurrency.actor.in_memory_system" => (
            Vec::new(),
            named_ty("ActorSystem", vec![]),
            vec!["async".into()],
        ),
        "std.concurrency.actor.receive" => {
            parameters = vec![Parameter {
                name: "receiver".into(),
                ty: receiver(var("T")),
            }];
            ownership = vec![Ownership::BorrowedMut];
            (
                vec![tp("T")],
                future(result(var("T"), async_error())),
                vec!["async".into()],
            )
        }
        "std.concurrency.actor.send" => {
            parameters = vec![
                Parameter {
                    name: "sender".into(),
                    ty: sender(var("T")),
                },
                Parameter {
                    name: "message".into(),
                    ty: var("T"),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Owned];
            (
                vec![tp("T")],
                future(result(
                    TypeExpr::primitive(PrimitiveType::Unit),
                    async_error(),
                )),
                vec!["async".into()],
            )
        }
        "std.concurrency.actor.snapshot_channel_metrics" => {
            parameters = vec![Parameter {
                name: "metrics".into(),
                ty: named_ty("ChannelMetricsHandle", vec![]),
            }];
            ownership = vec![Ownership::Borrowed];
            (
                Vec::new(),
                result(named_ty("ChannelMetricsSample", vec![]), async_error()),
                vec!["async".into(), "metrics".into()],
            )
        }
        "std.concurrency.actor.spawn_actor" => {
            parameters = vec![
                Parameter {
                    name: "system".into(),
                    ty: named_ty("ActorSystem", vec![]),
                },
                Parameter {
                    name: "init".into(),
                    ty: function(Vec::new(), var("State")),
                },
                Parameter {
                    name: "on_message".into(),
                    ty: function(
                        vec![
                            var("Message"),
                            var("State"),
                            named_ty("ActorContext", vec![]),
                        ],
                        future(TypeExpr::primitive(PrimitiveType::Unit)),
                    ),
                },
            ];
            ownership = vec![Ownership::Borrowed; 3];
            (
                vec![tp("Message"), tp("State")],
                result(actor_ref(var("Message")), async_error()),
                vec!["async".into()],
            )
        }
        "std.concurrency.actor.tell" => {
            parameters = vec![
                Parameter {
                    name: "target".into(),
                    ty: actor_ref(var("Message")),
                },
                Parameter {
                    name: "message".into(),
                    ty: var("Message"),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Owned];
            (
                vec![tp("Message")],
                result(TypeExpr::primitive(PrimitiveType::Unit), async_error()),
                vec!["async".into()],
            )
        }
        "std.concurrency.resource.cpu_quota.cores"
        | "std.concurrency.resource.cpu_quota.milli_cores" => {
            parameters = vec![Parameter {
                name: if path.ends_with("cores") && !path.ends_with("milli_cores") {
                    "cores".into()
                } else {
                    "milli_cores".into()
                },
                ty: TypeExpr::primitive(PrimitiveType::Int),
            }];
            ownership = vec![Ownership::Copy];
            (
                Vec::new(),
                result(
                    named_ty("CpuQuota", vec![]),
                    named_ty("ResourceLimitError", vec![]),
                ),
                Vec::new(),
            )
        }
        "std.concurrency.resource.cpu_quota.fraction" => {
            parameters = vec![Parameter {
                name: "share".into(),
                ty: TypeExpr::primitive(PrimitiveType::Float),
            }];
            ownership = vec![Ownership::Copy];
            (
                Vec::new(),
                result(
                    named_ty("CpuQuota", vec![]),
                    named_ty("ResourceLimitError", vec![]),
                ),
                Vec::new(),
            )
        }
        "std.concurrency.resource.cpu_quota.normalize" => {
            parameters = vec![
                Parameter {
                    name: "quota".into(),
                    ty: named_ty("CpuQuota", vec![]),
                },
                Parameter {
                    name: "logical_cores".into(),
                    ty: TypeExpr::primitive(PrimitiveType::Int),
                },
                Parameter {
                    name: "scheduler_parallelism".into(),
                    ty: TypeExpr::primitive(PrimitiveType::Int),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Copy, Ownership::Copy];
            (
                Vec::new(),
                result(
                    named_ty("CpuQuotaNormalized", vec![]),
                    named_ty("ResourceLimitError", vec![]),
                ),
                Vec::new(),
            )
        }
        "std.concurrency.resource.memory_limit.hard" => {
            parameters = vec![Parameter {
                name: "bytes".into(),
                ty: TypeExpr::primitive(PrimitiveType::Int),
            }];
            ownership = vec![Ownership::Copy];
            (
                Vec::new(),
                result(
                    named_ty("MemoryLimit", vec![]),
                    named_ty("ResourceLimitError", vec![]),
                ),
                Vec::new(),
            )
        }
        "std.concurrency.resource.memory_limit.mebibytes" => {
            parameters = vec![Parameter {
                name: "mebibytes".into(),
                ty: TypeExpr::primitive(PrimitiveType::Int),
            }];
            ownership = vec![Ownership::Copy];
            (
                Vec::new(),
                result(
                    named_ty("MemoryLimit", vec![]),
                    named_ty("ResourceLimitError", vec![]),
                ),
                Vec::new(),
            )
        }
        "std.concurrency.resource.memory_limit.relative"
        | "std.concurrency.resource.memory_limit.relative_effective" => {
            parameters = vec![Parameter {
                name: if path.ends_with(".relative_effective") {
                    "percent_of_effective"
                } else {
                    "percent_of_physical"
                }
                .into(),
                ty: TypeExpr::primitive(PrimitiveType::Float),
            }];
            ownership = vec![Ownership::Copy];
            (
                Vec::new(),
                result(
                    named_ty("MemoryLimit", vec![]),
                    named_ty("ResourceLimitError", vec![]),
                ),
                Vec::new(),
            )
        }
        "std.concurrency.resource.memory_limit.resolve"
        | "std.concurrency.resource.memory_limit.resolve_with_environment" => {
            parameters = vec![
                Parameter {
                    name: "limit".into(),
                    ty: named_ty("MemoryLimit", vec![]),
                },
                Parameter {
                    name: "total_physical".into(),
                    ty: named_ty("Option", vec![TypeExpr::primitive(PrimitiveType::Int)]),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Borrowed];
            if path.ends_with(".resolve_with_environment") {
                parameters.push(Parameter {
                    name: "environment_limit".into(),
                    ty: named_ty("Option", vec![TypeExpr::primitive(PrimitiveType::Int)]),
                });
                ownership.push(Ownership::Borrowed);
            }
            (
                Vec::new(),
                result(
                    named_ty("MemoryLimitResolved", vec![]),
                    named_ty("ResourceLimitError", vec![]),
                ),
                Vec::new(),
            )
        }
        "std.concurrency.resource.resource_limit_set.new" => {
            parameters = vec![
                Parameter {
                    name: "memory".into(),
                    ty: named_ty("Option", vec![named_ty("MemoryLimit", vec![])]),
                },
                Parameter {
                    name: "cpu".into(),
                    ty: named_ty("Option", vec![named_ty("CpuQuota", vec![])]),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Borrowed];
            (Vec::new(), named_ty("ResourceLimitSet", vec![]), Vec::new())
        }
        "std.concurrency.stream.from_iter" => {
            parameters = vec![Parameter {
                name: "values".into(),
                ty: named_ty("List", vec![var("T")]),
            }];
            ownership = vec![Ownership::Borrowed];
            (
                vec![TypeParameter {
                    name: "T".into(),
                    constraints: vec!["Shareable".into()],
                }],
                named_ty("AsyncStream", vec![var("T")]),
                vec!["async".into()],
            )
        }
        "std.concurrency.stream.request" => {
            parameters = vec![
                Parameter {
                    name: "stream".into(),
                    ty: named_ty("AsyncStream", vec![var("T")]),
                },
                Parameter {
                    name: "demand".into(),
                    ty: TypeExpr::primitive(PrimitiveType::Int),
                },
                Parameter {
                    name: "capacity".into(),
                    ty: TypeExpr::primitive(PrimitiveType::Int),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Copy, Ownership::Copy];
            (
                vec![tp("T")],
                result(named_ty("StreamBatch", vec![var("T")]), async_error()),
                vec!["async".into()],
            )
        }
        "std.concurrency.stream.prefetch" => {
            parameters = vec![
                Parameter {
                    name: "stream".into(),
                    ty: named_ty("AsyncStream", vec![var("T")]),
                },
                Parameter {
                    name: "capacity".into(),
                    ty: TypeExpr::primitive(PrimitiveType::Int),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Copy];
            (
                vec![tp("T")],
                result(named_ty("StreamBatch", vec![var("T")]), async_error()),
                vec!["async".into()],
            )
        }
        "std.concurrency.stream.close" => {
            parameters = vec![Parameter {
                name: "stream".into(),
                ty: named_ty("AsyncStream", vec![var("T")]),
            }];
            ownership = vec![Ownership::BorrowedMut];
            (
                vec![tp("T")],
                result(TypeExpr::primitive(PrimitiveType::Unit), async_error()),
                vec!["async".into()],
            )
        }
        "std.concurrency.stream.stream_batch.completed" => {
            parameters = vec![Parameter {
                name: "batch".into(),
                ty: named_ty("StreamBatch", vec![var("T")]),
            }];
            ownership = vec![Ownership::Borrowed];
            (
                vec![tp("T")],
                TypeExpr::primitive(PrimitiveType::Bool),
                Vec::new(),
            )
        }
        "std.concurrency.stream.stream_batch.items" => {
            parameters = vec![Parameter {
                name: "batch".into(),
                ty: named_ty("StreamBatch", vec![var("T")]),
            }];
            ownership = vec![Ownership::Borrowed];
            (vec![tp("T")], named_ty("List", vec![var("T")]), Vec::new())
        }
        "std.concurrency.stream.stream_batch.dropped"
        | "std.concurrency.stream.stream_batch.pending"
        | "std.concurrency.stream.stream_batch.max_buffered" => {
            parameters = vec![Parameter {
                name: "batch".into(),
                ty: named_ty("StreamBatch", vec![var("T")]),
            }];
            ownership = vec![Ownership::Borrowed];
            (
                vec![tp("T")],
                TypeExpr::primitive(PrimitiveType::Int),
                Vec::new(),
            )
        }
        "std.concurrency.stream.with_plan" => {
            parameters = vec![
                Parameter {
                    name: "stream".into(),
                    ty: named_ty("AsyncStream", vec![var("T")]),
                },
                Parameter {
                    name: "plan".into(),
                    ty: named_ty("ExecutionPlan", vec![]),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Borrowed];
            (
                vec![tp("T")],
                named_ty("AsyncStream", vec![var("T")]),
                vec!["async".into()],
            )
        }
        "std.concurrency.stream.with_resource_limits" => {
            parameters = vec![
                Parameter {
                    name: "stream".into(),
                    ty: named_ty("AsyncStream", vec![var("T")]),
                },
                Parameter {
                    name: "limits".into(),
                    ty: named_ty("ResourceLimitSet", vec![]),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Borrowed];
            (
                vec![tp("T")],
                named_ty("AsyncStream", vec![var("T")]),
                vec!["async".into()],
            )
        }
        "std.concurrency.task.future.map" => {
            parameters = vec![
                Parameter {
                    name: "future".into(),
                    ty: future(var("T")),
                },
                Parameter {
                    name: "mapper".into(),
                    ty: function(vec![var("T")], var("U")),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Borrowed];
            (vec![tp("T"), tp("U")], future(var("U")), vec!["mem".into()])
        }
        "std.concurrency.task.join_task" => {
            parameters = vec![Parameter {
                name: "task".into(),
                ty: named_ty("Task", vec![var("T")]),
            }];
            ownership = vec![Ownership::BorrowedMut];
            (
                vec![tp("T")],
                result(var("T"), async_error()),
                vec!["scheduler".into()],
            )
        }
        "std.concurrency.task.restart_strategy.permanent" => {
            parameters = vec![
                Parameter {
                    name: "max_restarts".into(),
                    ty: TypeExpr::primitive(PrimitiveType::Int),
                },
                Parameter {
                    name: "within".into(),
                    ty: named_ty("Duration", vec![]),
                },
            ];
            ownership = vec![Ownership::Copy, Ownership::Copy];
            (
                Vec::new(),
                result(named_ty("RestartStrategy", vec![]), async_error()),
                Vec::new(),
            )
        }
        "std.concurrency.task.sleep_async" => {
            parameters = vec![Parameter {
                name: "duration".into(),
                ty: named_ty("Duration", vec![]),
            }];
            ownership = vec![Ownership::Copy];
            (
                Vec::new(),
                future(TypeExpr::primitive(PrimitiveType::Unit)),
                vec!["mem".into()],
            )
        }
        "std.concurrency.task.spawn" => {
            parameters = vec![Parameter {
                name: "future".into(),
                ty: future(var("T")),
            }];
            ownership = vec![Ownership::Owned];
            (
                vec![tp("T")],
                named_ty("Task", vec![var("T")]),
                vec!["scheduler".into()],
            )
        }
        "std.concurrency.task.spawn_supervised" => {
            parameters = vec![
                Parameter {
                    name: "future".into(),
                    ty: future(var("T")),
                },
                Parameter {
                    name: "strategy".into(),
                    ty: named_ty("RestartStrategy", vec![]),
                },
                Parameter {
                    name: "scheduler".into(),
                    ty: named_ty("SchedulerHandle", vec![]),
                },
            ];
            ownership = vec![Ownership::Owned, Ownership::Borrowed, Ownership::Borrowed];
            (
                vec![tp("T")],
                result(named_ty("Task", vec![var("T")]), async_error()),
                vec!["scheduler".into(), "io.timer".into(), "audit".into()],
            )
        }
        "std.concurrency.task.task_scope.cancel_all" => {
            parameters = vec![
                Parameter {
                    name: "scope".into(),
                    ty: named_ty("TaskScope", vec![]),
                },
                Parameter {
                    name: "reason".into(),
                    ty: named_ty("Option", vec![TypeExpr::primitive(PrimitiveType::String)]),
                },
            ];
            ownership = vec![Ownership::BorrowedMut, Ownership::Borrowed];
            (
                Vec::new(),
                result(TypeExpr::primitive(PrimitiveType::Unit), async_error()),
                vec!["async".into(), "audit".into()],
            )
        }
        "std.concurrency.task.task_scope.join_all" => {
            parameters = vec![Parameter {
                name: "scope".into(),
                ty: named_ty("TaskScope", vec![]),
            }];
            ownership = vec![Ownership::BorrowedMut];
            (
                Vec::new(),
                result(TypeExpr::primitive(PrimitiveType::Unit), async_error()),
                vec!["async".into(), "timer".into()],
            )
        }
        "std.concurrency.task.task_scope.spawn" => {
            parameters = vec![
                Parameter {
                    name: "scope".into(),
                    ty: named_ty("TaskScope", vec![]),
                },
                Parameter {
                    name: "future".into(),
                    ty: future(var("T")),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Owned];
            (
                vec![tp("T")],
                named_ty("Task", vec![var("T")]),
                vec!["scheduler".into()],
            )
        }
        "std.concurrency.task.with_task_scope" => {
            parameters = vec![Parameter {
                name: "body".into(),
                ty: function(
                    vec![named_ty("TaskScope", vec![])],
                    result(var("T"), async_error()),
                ),
            }];
            ownership = vec![Ownership::Borrowed];
            (
                vec![tp("T")],
                result(var("T"), async_error()),
                vec!["async".into(), "timer".into(), "audit".into()],
            )
        }
        "std.concurrency.task.with_task_scope_options" => {
            parameters = vec![
                Parameter {
                    name: "options".into(),
                    ty: named_ty("TaskScopeOptions", vec![]),
                },
                Parameter {
                    name: "body".into(),
                    ty: function(
                        vec![named_ty("TaskScope", vec![])],
                        result(var("T"), async_error()),
                    ),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Borrowed];
            (
                vec![tp("T")],
                result(var("T"), async_error()),
                vec!["async".into(), "timer".into(), "audit".into()],
            )
        }
        "std.concurrency.task.timeout" => {
            parameters = vec![
                Parameter {
                    name: "future".into(),
                    ty: future(var("T")),
                },
                Parameter {
                    name: "duration".into(),
                    ty: named_ty("Duration", vec![]),
                },
            ];
            ownership = vec![Ownership::Owned, Ownership::Copy];
            (
                vec![tp("T")],
                future(result(var("T"), async_error())),
                vec!["mem".into()],
            )
        }
        _ => return None,
    };
    Some(Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters,
        parameters,
        result: output,
        effects: EffectSet {
            effects,
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
    })
}
fn surface(path: &str, lane: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path.rsplit_once('.').unwrap().0.into(),
        catalog_family: "concurrency".into(),
        subfamily: Some(lane.into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/concurrency/reference.md".into(),
    }
}

fn evidence(status: Availability, lane: &str) -> AvailabilityEvidence {
    AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "typed LLVM loweringとcanonical runtime ABIを確認".into()
        } else {
            "canonical exact execution routeがないためfail-closed".into()
        },
        owner: format!("SIC2-W14-concurrency-{lane}-FG5"),
        evidence: if status == Availability::Supported {
            vec![
                "compiler/backend/llvm/src/builtin_api_routes.rs".into(),
                "runtime/src/lib.rs".into(),
            ]
        } else {
            Vec::new()
        },
        reopen_condition: "typed providerまたはavailabilityが変化する".into(),
    }
}
fn execution(path: &str, lane: &str) -> ExecutionContractV3 {
    let custom = match path {
        "std.concurrency.task.with_task_scope" => {
            Some("std-concurrency-task-with-task-scope.lowering-v1")
        }
        "std.concurrency.task.with_task_scope_options" => {
            Some("std-concurrency-task-with-task-scope-options.lowering-v1")
        }
        _ => None,
    };
    let direct = actor_p50_signature(path).is_some()
        && custom.is_none()
        && !path.starts_with("std.concurrency.plan.");
    let direct_slice = if matches!(
        path,
        "std.concurrency.task.with_task_scope" | "std.concurrency.task.with_task_scope_options"
    ) {
        "P50-concurrency-portable-std-test-only-002"
    } else if matches!(
        path,
        "std.concurrency.task.restart_strategy.permanent"
            | "std.concurrency.task.sleep_async"
            | "std.concurrency.task.spawn"
            | "std.concurrency.task.spawn_supervised"
            | "std.concurrency.task.task_scope.cancel_all"
            | "std.concurrency.task.task_scope.join_all"
            | "std.concurrency.task.task_scope.spawn"
            | "std.concurrency.task.timeout"
    ) {
        "P50-concurrency-portable-std-test-only-004"
    } else if matches!(
        path,
        "std.concurrency.stream.stream_batch.dropped"
            | "std.concurrency.stream.stream_batch.items"
            | "std.concurrency.stream.stream_batch.max_buffered"
            | "std.concurrency.stream.stream_batch.pending"
            | "std.concurrency.stream.with_plan"
            | "std.concurrency.stream.with_resource_limits"
            | "std.concurrency.task.future.map"
            | "std.concurrency.task.join_task"
    ) {
        "P50-concurrency-portable-std-test-only-006"
    } else if matches!(
        path,
        "std.concurrency.resource.memory_limit.mebibytes"
            | "std.concurrency.resource.memory_limit.relative"
            | "std.concurrency.resource.memory_limit.relative_effective"
            | "std.concurrency.resource.memory_limit.resolve"
            | "std.concurrency.resource.memory_limit.resolve_with_environment"
            | "std.concurrency.resource.resource_limit_set.new"
            | "std.concurrency.stream.close"
            | "std.concurrency.stream.from_iter"
            | "std.concurrency.stream.prefetch"
            | "std.concurrency.stream.request"
            | "std.concurrency.stream.stream_batch.completed"
    ) {
        "P50-concurrency-portable-std-test-only-005"
    } else if matches!(
        path,
        "std.concurrency.actor.snapshot_channel_metrics"
            | "std.concurrency.actor.spawn_actor"
            | "std.concurrency.actor.tell"
            | "std.concurrency.resource.cpu_quota.cores"
            | "std.concurrency.resource.cpu_quota.fraction"
            | "std.concurrency.resource.cpu_quota.milli_cores"
            | "std.concurrency.resource.cpu_quota.normalize"
            | "std.concurrency.resource.memory_limit.hard"
    ) {
        "P50-concurrency-portable-std-test-only-001"
    } else {
        "P50-concurrency-portable-std-test-only-003"
    };
    let status = if custom.is_some() || direct {
        Availability::Supported
    } else {
        Availability::Unsupported
    };
    let route = if direct {
        ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        }
    } else if let Some(id) = custom {
        ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId(id.into()),
            abi_keys: ["scope_run_structural"]
                .into_iter()
                .map(|key| AbiKey::new(format!("abi:internal:concurrency.{key}")))
                .collect(),
        }
    } else {
        ExecutionRouteV3::Unsupported {
            reason: "canonical exact providerがない、または現存exportがstub/different-shape".into(),
            owner: format!("SIC2-W14-concurrency-{lane}-FG3"),
            reopen_condition: "typed providerとsemantics fixtureが追加される".into(),
        }
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
        availability: AvailabilityContract {
            engines: vec![
                EngineAvailability {
                    engine: Engine::Frontend,
                    availability: evidence(Availability::Supported, lane),
                },
                EngineAvailability {
                    engine: Engine::LlvmAot,
                    availability: evidence(status, lane),
                },
                EngineAvailability {
                    engine: Engine::DirectRuntime,
                    availability: evidence(
                        if direct {
                            Availability::Supported
                        } else {
                            Availability::Unsupported
                        },
                        lane,
                    ),
                },
            ],
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: evidence(status, lane),
            }],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![if direct {
                format!(
                    "runtime/native/tests/test_std_concurrency_p50_{}_contract.c",
                    if direct_slice.ends_with("004") {
                        "tenth"
                    } else if direct_slice.ends_with("006") {
                        "ninth"
                    } else if direct_slice.ends_with("005") {
                        "eighth"
                    } else if direct_slice.ends_with("001") {
                        "seventh"
                    } else {
                        "sixth"
                    }
                )
            } else {
                "compiler/backend/llvm/src/codegen/tests/concurrency.rs::concurrency_resolves_internal_runtime_ids_and_public_api_ids".into()
            }],
            required_engines: Vec::new(),
            owner: if direct || custom.is_some() {
                direct_slice.into()
            } else {
                format!("SIC2-W14-concurrency-{lane}-FG5")
            },
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm".into(),
    }
}
fn ptr(name: &str) -> AbiParameter {
    AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership: Ownership::Borrowed,
    }
}
fn u64p(name: &str) -> AbiParameter {
    AbiParameter {
        name: name.into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::U64,
        },
        ownership: Ownership::Copy,
    }
}
fn cstr(name: &str) -> AbiParameter {
    AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "c_string".into(),
        },
        ownership: Ownership::Borrowed,
    }
}
fn internal_abis() -> Vec<ArtifactAbiContractV3> {
    let rows: &[(&str, &str, Vec<AbiParameter>, AbiType, Ownership)] = &[
        (
            "payload_sleep_ms",
            "reml_std_concurrency_task_payload_sleep_ms",
            vec![ptr("ms")],
            ptr_ty(),
            Ownership::Owned,
        ),
        (
            "payload_wait_io_ms",
            "reml_std_concurrency_task_payload_wait_io_ms",
            vec![ptr("ms")],
            ptr_ty(),
            Ownership::Owned,
        ),
        (
            "payload_sleep_ms_cancelable",
            "reml_std_concurrency_task_payload_sleep_ms_cancelable",
            vec![ptr("ms"), ptr("token")],
            ptr_ty(),
            Ownership::Owned,
        ),
        (
            "payload_cancel_after_ms",
            "reml_std_concurrency_task_payload_cancel_after_ms",
            vec![ptr("ms"), ptr("token")],
            ptr_ty(),
            Ownership::Owned,
        ),
        (
            "payload_timeout",
            "reml_std_concurrency_task_payload_timeout",
            vec![ptr("future"), ptr("limit"), ptr("origin")],
            ptr_ty(),
            Ownership::Owned,
        ),
        (
            "cancel_token_new",
            "reml_std_concurrency_task_cancel_token_new_handle",
            vec![],
            ptr_ty(),
            Ownership::Owned,
        ),
        (
            "cancel_token_free",
            "reml_std_concurrency_task_cancel_token_free_handle",
            vec![ptr("token")],
            AbiType::Scalar {
                scalar: AbiScalar::I32,
            },
            Ownership::Copy,
        ),
        (
            "cancel_token_cancel",
            "reml_std_concurrency_task_cancel_token_cancel_handle",
            vec![ptr("token")],
            AbiType::Scalar {
                scalar: AbiScalar::I32,
            },
            Ownership::Copy,
        ),
        (
            "scope_run_with_options",
            "reml_std_concurrency_task_scope_run_with_options",
            vec![ptr("options"), ptr("body"), cstr("origin")],
            ptr_ty(),
            Ownership::Owned,
        ),
        (
            "scope_run_structural",
            "reml_std_concurrency_task_scope_run_structural",
            vec![ptr("options"), ptr("body"), cstr("origin")],
            ptr_ty(),
            Ownership::Owned,
        ),
        (
            "scope_begin_with_options",
            "reml_std_concurrency_task_scope_begin_with_options",
            vec![ptr("options"), cstr("origin")],
            AbiType::Scalar {
                scalar: AbiScalar::U64,
            },
            Ownership::Copy,
        ),
        (
            "scope_enter",
            "reml_std_concurrency_task_scope_enter",
            vec![u64p("scope_id")],
            AbiType::Scalar {
                scalar: AbiScalar::Void,
            },
            Ownership::Copy,
        ),
        (
            "scope_leave",
            "reml_std_concurrency_task_scope_leave",
            vec![u64p("scope_id")],
            AbiType::Scalar {
                scalar: AbiScalar::Void,
            },
            Ownership::Copy,
        ),
        (
            "scope_end",
            "reml_std_concurrency_task_scope_end",
            vec![u64p("scope_id")],
            AbiType::Scalar {
                scalar: AbiScalar::Void,
            },
            Ownership::Copy,
        ),
    ];
    rows.iter()
        .map(
            |(key, symbol, parameters, result, result_ownership)| ArtifactAbiContractV3 {
                abi_key: AbiKey::new(format!("abi:internal:concurrency.{key}")),
                owner: AbiOwnerKey::InternalOperation {
                    key: InternalOperationKey::new(format!("concurrency.{key}")),
                },
                logical_operation: format!("internal.async.{key}"),
                calling_convention: CallingConvention::C,
                shape: AbiShape::Explicit {
                    parameters: parameters.clone(),
                    result: result.clone(),
                    result_ownership: *result_ownership,
                    failure: FailureEnvelope::None,
                },
                providers: vec![ArtifactProvider {
                    artifact: ArtifactKind::NativeArchive,
                    target: "native".into(),
                    feature_condition: Vec::new(),
                    symbol: (*symbol).into(),
                    role: ProviderRole::Internal,
                    strength: ArtifactProviderStrength::StrongC,
                    abi_variant: "concurrency-internal-v1".into(),
                    source_owner: "runtime/native/src/intrinsics.c".into(),
                    implementation_hook: None,
                }],
                runtime_owner: "runtime/src/stdlib/concurrency/abi.rs".into(),
                native_owner: "runtime/native/src/intrinsics.c".into(),
            },
        )
        .collect()
}

fn actor_p50_abis() -> Vec<ArtifactAbiContractV3> {
    let pointer = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: ptr_ty(),
        ownership,
    };
    let scalar = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::I64,
        },
        ownership: Ownership::Copy,
    };
    let float = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Scalar {
            scalar: AbiScalar::F64,
        },
        ownership: Ownership::Copy,
    };
    let rows: &[(&str, &str, Vec<AbiParameter>)] = &[
        (
            "std.concurrency.actor.ask",
            "reml_std_concurrency_actor_ask",
            vec![
                pointer("target", Ownership::Borrowed),
                pointer("make_message", Ownership::Borrowed),
                pointer("timeout", Ownership::Copy),
            ],
        ),
        (
            "std.concurrency.actor.ask_with",
            "reml_std_concurrency_actor_ask_with",
            vec![
                pointer("target", Ownership::Borrowed),
                pointer("make_message", Ownership::Borrowed),
                pointer("decode_reply", Ownership::Borrowed),
                pointer("timeout", Ownership::Copy),
            ],
        ),
        (
            "std.concurrency.actor.channel_metrics",
            "reml_std_concurrency_actor_channel_metrics",
            vec![
                pointer("receiver", Ownership::Borrowed),
                pointer("channel_id", Ownership::Borrowed),
                pointer("options", Ownership::Borrowed),
            ],
        ),
        (
            "std.concurrency.actor.close_channel",
            "reml_std_concurrency_actor_close_channel",
            vec![pointer("sender", Ownership::BorrowedMut)],
        ),
        (
            "std.concurrency.actor.create_channel",
            "reml_std_concurrency_actor_create_channel",
            vec![scalar("capacity"), pointer("codec", Ownership::Borrowed)],
        ),
        (
            "std.concurrency.actor.in_memory_system",
            "reml_std_concurrency_actor_in_memory_system",
            vec![],
        ),
        (
            "std.concurrency.actor.receive",
            "reml_std_concurrency_actor_receive",
            vec![pointer("receiver", Ownership::BorrowedMut)],
        ),
        (
            "std.concurrency.actor.reply",
            "reml_std_concurrency_actor_reply",
            vec![
                pointer("target", Ownership::Borrowed),
                pointer("value", Ownership::Owned),
            ],
        ),
        (
            "std.concurrency.actor.send",
            "reml_std_concurrency_actor_send",
            vec![
                pointer("sender", Ownership::Borrowed),
                pointer("message", Ownership::Owned),
            ],
        ),
        (
            "std.concurrency.actor.snapshot_channel_metrics",
            "reml_std_concurrency_actor_snapshot_channel_metrics",
            vec![pointer("metrics", Ownership::Borrowed)],
        ),
        (
            "std.concurrency.actor.spawn_actor",
            "reml_std_concurrency_actor_spawn_actor",
            vec![
                pointer("system", Ownership::Borrowed),
                pointer("init", Ownership::Borrowed),
                pointer("on_message", Ownership::Borrowed),
            ],
        ),
        (
            "std.concurrency.actor.stop",
            "reml_std_concurrency_actor_stop",
            vec![pointer("context", Ownership::Borrowed)],
        ),
        (
            "std.concurrency.actor.tell",
            "reml_std_concurrency_actor_tell",
            vec![
                pointer("target", Ownership::Borrowed),
                pointer("message", Ownership::Owned),
            ],
        ),
        (
            "std.concurrency.resource.cpu_quota.cores",
            "reml_std_concurrency_resource_cpu_quota_cores",
            vec![scalar("cores")],
        ),
        (
            "std.concurrency.resource.cpu_quota.fraction",
            "reml_std_concurrency_resource_cpu_quota_fraction",
            vec![float("share")],
        ),
        (
            "std.concurrency.resource.cpu_quota.milli_cores",
            "reml_std_concurrency_resource_cpu_quota_milli_cores",
            vec![scalar("milli_cores")],
        ),
        (
            "std.concurrency.resource.cpu_quota.normalize",
            "reml_std_concurrency_resource_cpu_quota_normalize",
            vec![
                pointer("quota", Ownership::Borrowed),
                scalar("logical_cores"),
                scalar("scheduler_parallelism"),
            ],
        ),
        (
            "std.concurrency.resource.memory_limit.hard",
            "reml_std_concurrency_resource_memory_limit_hard",
            vec![scalar("bytes")],
        ),
        (
            "std.concurrency.resource.memory_limit.mebibytes",
            "reml_std_concurrency_resource_memory_limit_mebibytes",
            vec![scalar("mebibytes")],
        ),
        (
            "std.concurrency.resource.memory_limit.relative",
            "reml_std_concurrency_resource_memory_limit_relative",
            vec![float("percent_of_physical")],
        ),
        (
            "std.concurrency.resource.memory_limit.resolve",
            "reml_std_concurrency_resource_memory_limit_resolve",
            vec![
                pointer("limit", Ownership::Borrowed),
                pointer("total_physical", Ownership::Borrowed),
            ],
        ),
        (
            "std.concurrency.resource.memory_limit.relative_effective",
            "reml_std_concurrency_resource_memory_limit_relative_effective",
            vec![float("percent_of_effective")],
        ),
        (
            "std.concurrency.resource.memory_limit.resolve_with_environment",
            "reml_std_concurrency_resource_memory_limit_resolve_with_environment",
            vec![
                pointer("limit", Ownership::Borrowed),
                pointer("total_physical", Ownership::Borrowed),
                pointer("environment_limit", Ownership::Borrowed),
            ],
        ),
        (
            "std.concurrency.resource.resource_limit_set.new",
            "reml_std_concurrency_resource_resource_limit_set_new",
            vec![
                pointer("memory", Ownership::Borrowed),
                pointer("cpu", Ownership::Borrowed),
            ],
        ),
        (
            "std.concurrency.stream.close",
            "reml_std_concurrency_stream_close",
            vec![pointer("stream", Ownership::BorrowedMut)],
        ),
        (
            "std.concurrency.stream.from_iter",
            "reml_std_concurrency_stream_from_iter",
            vec![pointer("values", Ownership::Borrowed)],
        ),
        (
            "std.concurrency.stream.request",
            "reml_std_concurrency_stream_request",
            vec![
                pointer("stream", Ownership::Borrowed),
                scalar("demand"),
                scalar("capacity"),
            ],
        ),
        (
            "std.concurrency.stream.prefetch",
            "reml_std_concurrency_stream_prefetch",
            vec![pointer("stream", Ownership::Borrowed), scalar("capacity")],
        ),
        (
            "std.concurrency.stream.stream_batch.items",
            "reml_std_concurrency_stream_stream_batch_items",
            vec![pointer("batch", Ownership::Borrowed)],
        ),
        (
            "std.concurrency.stream.with_plan",
            "reml_std_concurrency_stream_with_plan",
            vec![
                pointer("stream", Ownership::Borrowed),
                pointer("plan", Ownership::Borrowed),
            ],
        ),
        (
            "std.concurrency.stream.with_resource_limits",
            "reml_std_concurrency_stream_with_resource_limits",
            vec![
                pointer("stream", Ownership::Borrowed),
                pointer("limits", Ownership::Borrowed),
            ],
        ),
        (
            "std.concurrency.task.future.map",
            "reml_std_concurrency_task_future_map",
            vec![
                pointer("future", Ownership::Borrowed),
                pointer("mapper", Ownership::Borrowed),
            ],
        ),
        (
            "std.concurrency.task.join_task",
            "reml_std_concurrency_task_join_task",
            vec![pointer("task", Ownership::BorrowedMut)],
        ),
        (
            "std.concurrency.task.restart_strategy.permanent",
            "reml_std_concurrency_task_restart_strategy_permanent",
            vec![scalar("max_restarts"), pointer("within", Ownership::Copy)],
        ),
        (
            "std.concurrency.task.sleep_async",
            "reml_std_concurrency_task_sleep_async",
            vec![pointer("duration", Ownership::Copy)],
        ),
        (
            "std.concurrency.task.spawn",
            "reml_std_concurrency_task_spawn",
            vec![pointer("future", Ownership::Owned)],
        ),
        (
            "std.concurrency.task.spawn_supervised",
            "reml_std_concurrency_task_spawn_supervised",
            vec![
                pointer("future", Ownership::Owned),
                pointer("strategy", Ownership::Borrowed),
                pointer("scheduler", Ownership::Borrowed),
            ],
        ),
        (
            "std.concurrency.task.task_scope.cancel_all",
            "reml_std_concurrency_task_task_scope_cancel_all",
            vec![
                pointer("scope", Ownership::BorrowedMut),
                pointer("reason", Ownership::Borrowed),
            ],
        ),
        (
            "std.concurrency.task.task_scope.join_all",
            "reml_std_concurrency_task_task_scope_join_all",
            vec![pointer("scope", Ownership::BorrowedMut)],
        ),
        (
            "std.concurrency.task.task_scope.spawn",
            "reml_std_concurrency_task_task_scope_spawn",
            vec![
                pointer("scope", Ownership::Borrowed),
                pointer("future", Ownership::Owned),
            ],
        ),
        (
            "std.concurrency.task.timeout",
            "reml_std_concurrency_task_timeout",
            vec![
                pointer("future", Ownership::Owned),
                pointer("duration", Ownership::Copy),
            ],
        ),
    ];
    let mut abis = rows
        .iter()
        .map(|(path, symbol, parameters)| ArtifactAbiContractV3 {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
            owner: AbiOwnerKey::Surface {
                key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            },
            logical_operation: (*path).into(),
            calling_convention: CallingConvention::C,
            shape: AbiShape::Explicit {
                parameters: parameters.clone(),
                result: if *path == "std.concurrency.actor.reply" {
                    AbiType::Scalar {
                        scalar: AbiScalar::Bool,
                    }
                } else {
                    ptr_ty()
                },
                result_ownership: if *path == "std.concurrency.actor.reply" {
                    Ownership::Copy
                } else {
                    Ownership::Owned
                },
                failure: FailureEnvelope::None,
            },
            providers: vec![ArtifactProvider {
                artifact: ArtifactKind::RustStaticlib,
                target: "native".into(),
                feature_condition: Vec::new(),
                symbol: (*symbol).into(),
                role: ProviderRole::Canonical,
                strength: ArtifactProviderStrength::StrongRust,
                abi_variant: "concurrency-actor-p50-v1".into(),
                source_owner: "runtime/src/lib.rs".into(),
                implementation_hook: None,
            }],
            runtime_owner: "runtime/src/lib.rs".into(),
            native_owner: "runtime/src/lib.rs".into(),
        })
        .collect::<Vec<_>>();
    abis.push(ArtifactAbiContractV3 {
        abi_key: AbiKey::new("abi:value:std.concurrency.stream.stream_batch.completed"),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(
                StdlibCategory::Value,
                "std.concurrency.stream.stream_batch.completed",
            ),
        },
        logical_operation: "std.concurrency.stream.stream_batch.completed".into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters: vec![pointer("batch", Ownership::Borrowed)],
            result: AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            result_ownership: Ownership::Copy,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: "reml_std_concurrency_stream_stream_batch_completed".into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "concurrency-stream-p50-v1".into(),
            source_owner: "runtime/src/lib.rs".into(),
            implementation_hook: None,
        }],
        runtime_owner: "runtime/src/lib.rs".into(),
        native_owner: "runtime/src/lib.rs".into(),
    });
    for path in [
        "std.concurrency.stream.stream_batch.dropped",
        "std.concurrency.stream.stream_batch.pending",
        "std.concurrency.stream.stream_batch.max_buffered",
    ] {
        let member = path.rsplit('.').next().expect("stream batch member");
        abis.push(ArtifactAbiContractV3 {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
            owner: AbiOwnerKey::Surface {
                key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
            },
            logical_operation: path.into(),
            calling_convention: CallingConvention::C,
            shape: AbiShape::Explicit {
                parameters: vec![pointer("batch", Ownership::Borrowed)],
                result: AbiType::Scalar {
                    scalar: AbiScalar::I64,
                },
                result_ownership: Ownership::Copy,
                failure: FailureEnvelope::None,
            },
            providers: vec![ArtifactProvider {
                artifact: ArtifactKind::RustStaticlib,
                target: "native".into(),
                feature_condition: Vec::new(),
                symbol: format!("reml_std_concurrency_stream_stream_batch_{member}"),
                role: ProviderRole::Canonical,
                strength: ArtifactProviderStrength::StrongRust,
                abi_variant: "concurrency-stream-p50-v1".into(),
                source_owner: "runtime/src/lib.rs".into(),
                implementation_hook: None,
            }],
            runtime_owner: "runtime/src/lib.rs".into(),
            native_owner: "runtime/src/lib.rs".into(),
        });
    }
    abis
}
fn ptr_ty() -> AbiType {
    AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    }
}

fn named(path: &str, arguments: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr::named(path, arguments)
}

fn var(name: &str) -> TypeExpr {
    TypeExpr::variable(name)
}

fn function(parameters: Vec<TypeExpr>, result: TypeExpr) -> TypeExpr {
    TypeExpr::Function {
        parameters,
        result: Box::new(result),
        effects: EffectSet::default(),
    }
}

fn tp(name: &str) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn concurrency_classifies_58_values_into_45_direct_two_custom_and_11_unsupported() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(c.surfaces.len(), 58);
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            45
        );
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            2
        );
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            11
        );
        assert_eq!(c.artifact_abis.len(), 59);
    }

    #[test]
    fn plan_authoring_apis_have_full_signatures_stable_ids_and_reject_execution() {
        let contract = catalog_contract();
        let paths = [
            "std.concurrency.plan.flow",
            "std.concurrency.plan.then_step",
            "std.concurrency.plan.fail_on_error",
            "std.concurrency.plan.builder.create",
            "std.concurrency.plan.builder.add_source",
            "std.concurrency.plan.builder.add_step",
            "std.concurrency.plan.builder.connect",
            "std.concurrency.plan.builder.order_before",
            "std.concurrency.plan.builder.finish",
            "std.concurrency.plan.validate",
            "std.concurrency.plan.run",
        ];
        for path in paths {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("{path} frontend contract"));
            assert!(frontend.signature.is_some(), "{path}");
            assert!(
                if path == "std.concurrency.plan.fail_on_error" {
                    matches!(frontend.binding, FrontendBinding::Custom { .. })
                } else {
                    matches!(frontend.binding, FrontendBinding::Generated)
                },
                "{path}"
            );
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .unwrap_or_else(|| panic!("{path} execution contract"));
            assert!(
                matches!(execution.route, ExecutionRouteV3::Unsupported { .. }),
                "{path} must remain fail-closed until P4"
            );
            assert_eq!(
                crate::stdlib_api::canonical_value_path(
                    reml_api_ids::StdApiId::from_canonical_path(path)
                )
                .as_deref(),
                Some(path)
            );
        }
        let run = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == "value:std.concurrency.plan.run")
            .and_then(|entry| entry.signature.as_ref())
            .expect("plan.run signature");
        assert_eq!(run.effects.effects, ["async"]);
    }

    #[test]
    fn p50_eight_actor_values_have_full_signatures() {
        let contract = catalog_contract();
        let paths = [
            "std.concurrency.actor.ask",
            "std.concurrency.actor.ask_with",
            "std.concurrency.actor.channel_metrics",
            "std.concurrency.actor.close_channel",
            "std.concurrency.actor.create_channel",
            "std.concurrency.actor.in_memory_system",
            "std.concurrency.actor.receive",
            "std.concurrency.actor.send",
        ];
        for path in paths {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| {
                    entry.surface_key == SurfaceKey::from_category_path(StdlibCategory::Value, path)
                })
                .expect("actor frontend contract");
            assert!(frontend.signature.is_some(), "{path}");
            assert!(
                matches!(frontend.binding, FrontendBinding::Generated),
                "{path}"
            );
            assert_eq!(
                frontend.fingerprint_policy,
                FingerprintPolicy::Exact,
                "{path}"
            );
        }
    }

    #[test]
    fn p50_eight_resource_and_stream_values_have_full_signatures_and_canonical_abi() {
        let contract = catalog_contract();
        let paths = [
            "std.concurrency.resource.memory_limit.mebibytes",
            "std.concurrency.resource.memory_limit.relative",
            "std.concurrency.resource.memory_limit.resolve",
            "std.concurrency.resource.resource_limit_set.new",
            "std.concurrency.stream.close",
            "std.concurrency.stream.from_iter",
            "std.concurrency.stream.request",
            "std.concurrency.stream.stream_batch.completed",
        ];
        for path in paths {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| {
                    entry.surface_key == SurfaceKey::from_category_path(StdlibCategory::Value, path)
                })
                .expect("active frontend contract");
            assert!(frontend.signature.is_some(), "{path}");
            assert!(
                matches!(frontend.binding, FrontendBinding::Generated),
                "{path}"
            );
            assert!(
                contract
                    .artifact_abis
                    .iter()
                    .any(|abi| { abi.abi_key == AbiKey::new(format!("abi:value:{path}")) }),
                "{path}"
            );
            let execution = contract
                .execution
                .iter()
                .find(|entry| {
                    entry.surface_key == SurfaceKey::from_category_path(StdlibCategory::Value, path)
                })
                .expect("active execution contract");
            assert_eq!(
                execution.evidence_policy.owner,
                "P50-concurrency-portable-std-test-only-005"
            );
        }
    }

    #[test]
    fn p50_eight_stream_and_task_values_have_full_signatures_and_canonical_abi() {
        let contract = catalog_contract();
        let paths = [
            "std.concurrency.stream.stream_batch.dropped",
            "std.concurrency.stream.stream_batch.items",
            "std.concurrency.stream.stream_batch.max_buffered",
            "std.concurrency.stream.stream_batch.pending",
            "std.concurrency.stream.with_plan",
            "std.concurrency.stream.with_resource_limits",
            "std.concurrency.task.future.map",
            "std.concurrency.task.join_task",
        ];
        for path in paths {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| {
                    entry.surface_key == SurfaceKey::from_category_path(StdlibCategory::Value, path)
                })
                .expect("active frontend contract");
            assert!(frontend.signature.is_some(), "{path}");
            assert!(
                matches!(frontend.binding, FrontendBinding::Generated),
                "{path}"
            );
            assert!(
                contract
                    .artifact_abis
                    .iter()
                    .any(|abi| { abi.abi_key == AbiKey::new(format!("abi:value:{path}")) }),
                "{path}"
            );
            let execution = contract
                .execution
                .iter()
                .find(|entry| {
                    entry.surface_key == SurfaceKey::from_category_path(StdlibCategory::Value, path)
                })
                .expect("active execution contract");
            assert_eq!(
                execution.evidence_policy.owner,
                "P50-concurrency-portable-std-test-only-006"
            );
        }
    }

    #[test]
    fn p50_two_task_scope_values_have_full_signatures_and_custom_llvm_abi() {
        let contract = catalog_contract();
        for path in [
            "std.concurrency.task.with_task_scope",
            "std.concurrency.task.with_task_scope_options",
        ] {
            let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("task scope frontend contract");
            let signature = frontend.signature.as_ref().expect("complete signature");
            assert!(matches!(frontend.binding, FrontendBinding::Generated));
            assert_eq!(frontend.fingerprint_policy, FingerprintPolicy::Exact);
            assert_eq!(signature.effects.effects, vec!["async", "timer", "audit"]);
            assert!(signature
                .ownership
                .parameters
                .iter()
                .all(|owner| *owner == Ownership::Borrowed));
            let execution = contract
                .execution
                .iter()
                .find(|entry| entry.surface_key == key)
                .expect("task scope execution contract");
            let ExecutionRouteV3::CustomLlvm { abi_keys, .. } = &execution.route else {
                panic!("{path} must keep custom LLVM lowering");
            };
            assert_eq!(abi_keys.len(), 1);
            assert_eq!(
                abi_keys[0],
                AbiKey::new("abi:internal:concurrency.scope_run_structural")
            );
            assert_eq!(
                execution.evidence_policy.owner,
                "P50-concurrency-portable-std-test-only-002"
            );
        }
    }

    #[test]
    fn p50_eight_actor_and_resource_values_have_full_signatures_and_canonical_abi() {
        let contract = catalog_contract();
        let paths = [
            "std.concurrency.actor.snapshot_channel_metrics",
            "std.concurrency.actor.spawn_actor",
            "std.concurrency.actor.tell",
            "std.concurrency.resource.cpu_quota.cores",
            "std.concurrency.resource.cpu_quota.fraction",
            "std.concurrency.resource.cpu_quota.milli_cores",
            "std.concurrency.resource.cpu_quota.normalize",
            "std.concurrency.resource.memory_limit.hard",
        ];
        for path in paths {
            let frontend = contract
                .frontend
                .iter()
                .find(|entry| {
                    entry.surface_key == SurfaceKey::from_category_path(StdlibCategory::Value, path)
                })
                .expect("active frontend contract");
            assert!(frontend.signature.is_some(), "{path}");
            assert!(
                matches!(frontend.binding, FrontendBinding::Generated),
                "{path}"
            );
            assert!(
                contract
                    .artifact_abis
                    .iter()
                    .any(|abi| { abi.abi_key == AbiKey::new(format!("abi:value:{path}")) }),
                "{path}"
            );
        }
    }

    #[test]
    fn five_canonical_stream_batch_paths_have_no_aliases() {
        let contract = catalog_contract();
        let entries = contract
            .surfaces
            .iter()
            .filter(|surface| {
                surface
                    .canonical_path
                    .starts_with("std.concurrency.stream.stream_batch.")
            })
            .collect::<Vec<_>>();
        assert_eq!(entries.len(), 5);
        for surface in entries {
            assert!(surface.aliases.is_empty());
        }
    }

    #[test]
    fn five_canonical_task_paths_have_no_aliases() {
        let contract = catalog_contract();
        let canonical = [
            "std.concurrency.task.future.map",
            "std.concurrency.task.restart_strategy.permanent",
            "std.concurrency.task.task_scope.cancel_all",
            "std.concurrency.task.task_scope.join_all",
            "std.concurrency.task.task_scope.spawn",
        ];
        for path in canonical {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == path)
                .expect("canonical task name");
            assert!(surface.aliases.is_empty());
        }
    }

    #[test]
    fn only_active_core_actor_values_bind_canonical_providers() {
        let contract = catalog_contract();
        for (member, direct) in [
            ("in_memory_system", true),
            ("spawn_actor", true),
            ("tell", true),
            ("ask", true),
            ("ask_with", true),
        ] {
            let path = format!("std.concurrency.actor.{member}");
            let execution = contract
                .execution
                .iter()
                .find(|execution| {
                    execution.surface_key
                        == SurfaceKey::from_category_path(StdlibCategory::Value, &path)
                })
                .expect("actor core execution declaration");
            assert_eq!(
                matches!(execution.route, ExecutionRouteV3::DirectNative { .. }),
                direct,
                "{path}"
            );
            for engine in [Engine::LlvmAot, Engine::DirectRuntime] {
                let availability = execution
                    .availability
                    .engines
                    .iter()
                    .find(|entry| entry.engine == engine)
                    .expect("actor core engine availability");
                assert_eq!(
                    availability.availability.status,
                    if direct {
                        Availability::Supported
                    } else {
                        Availability::Unsupported
                    }
                );
            }
        }
    }

    #[test]
    fn only_active_channel_metrics_values_bind_the_six_field_carrier() {
        let contract = catalog_contract();
        for (member, direct) in [
            ("channel_metrics", true),
            ("snapshot_channel_metrics", true),
        ] {
            let path = format!("std.concurrency.actor.{member}");
            let execution = contract
                .execution
                .iter()
                .find(|execution| {
                    execution.surface_key
                        == SurfaceKey::from_category_path(StdlibCategory::Value, &path)
                })
                .expect("channel metrics execution declaration");
            assert_eq!(
                matches!(execution.route, ExecutionRouteV3::DirectNative { .. }),
                direct,
                "{path}"
            );
            for engine in [Engine::LlvmAot, Engine::DirectRuntime] {
                let availability = execution
                    .availability
                    .engines
                    .iter()
                    .find(|entry| entry.engine == engine)
                    .expect("channel metrics engine availability");
                assert_eq!(
                    availability.availability.status,
                    if direct {
                        Availability::Supported
                    } else {
                        Availability::Unsupported
                    }
                );
            }
        }
    }

    #[test]
    fn four_channel_endpoint_values_bind_typed_tuple_providers() {
        let contract = catalog_contract();
        for member in ["create_channel", "send", "receive", "close_channel"] {
            let path = format!("std.concurrency.actor.{member}");
            let execution = contract
                .execution
                .iter()
                .find(|execution| {
                    execution.surface_key
                        == SurfaceKey::from_category_path(StdlibCategory::Value, &path)
                })
                .expect("channel endpoint execution declaration");
            assert!(matches!(
                execution.route,
                ExecutionRouteV3::DirectNative { .. }
            ));
            for engine in [Engine::LlvmAot, Engine::DirectRuntime] {
                let availability = execution
                    .availability
                    .engines
                    .iter()
                    .find(|entry| entry.engine == engine)
                    .expect("channel endpoint engine availability");
                assert_eq!(availability.availability.status, Availability::Supported);
            }
        }
    }
}
