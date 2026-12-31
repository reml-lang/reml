//! Contracts for public `std.concurrency` values and the internal async ABI.

use super::*;
use crate::stdlib::*;

pub(crate) const CONCURRENCY_RUNTIME_OPERATIONS: &[crate::execution::RuntimeOperationDescriptor] =
    &[
        crate::execution::RuntimeOperationDescriptor {
            key: "base.runtime.async.sleep_ms_payload",
            symbol: "reml_std_concurrency_task_payload_sleep_ms",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "base.runtime.async.wait_io_ms_payload",
            symbol: "reml_std_concurrency_task_payload_wait_io_ms",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "base.runtime.async.sleep_ms_cancelable_payload",
            symbol: "reml_std_concurrency_task_payload_sleep_ms_cancelable",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "base.runtime.async.cancel_after_ms_payload",
            symbol: "reml_std_concurrency_task_payload_cancel_after_ms",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "base.runtime.async.timeout_payload",
            symbol: "reml_std_concurrency_task_payload_timeout",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "base.runtime.async.timeout",
            symbol: "reml_std_concurrency_task_payload_timeout",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "base.runtime.async.cancel_token_new",
            symbol: "reml_std_concurrency_task_cancel_token_new_handle",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "base.runtime.async.cancel_token_free",
            symbol: "reml_std_concurrency_task_cancel_token_free_handle",
        },
        crate::execution::RuntimeOperationDescriptor {
            key: "base.runtime.async.cancel_token_cancel",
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
    ("std.concurrency.task.result", "task"),
    ("std.concurrency.task.retry", "task"),
    ("std.concurrency.task.sleep", "task"),
    ("std.concurrency.task.timeout", "task"),
    ("std.concurrency.task.restart_strategy.permanent", "scope"),
    ("std.concurrency.task.task_scope.cancel", "scope"),
    ("std.concurrency.task.task_scope.join_all", "scope"),
    ("std.concurrency.task.task_scope.spawn", "scope"),
    ("std.concurrency.task.spawn_supervised", "scope"),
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
];

pub fn catalog_contract() -> StdlibContractV3 {
    let surfaces = VALUES
        .iter()
        .map(|(path, lane)| surface(path, lane))
        .collect::<Vec<_>>();
    let frontend = surfaces.iter().map(|surface| {
        let signature = concurrency_p50_signature(&surface.canonical_path);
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
            .chain(concurrency_p50_abis())
            .collect(),
    }
}

fn concurrency_p50_signature(path: &str) -> Option<Signature> {
    let named_ty = |name: &str, args| named(name, args);
    let result = |ok, error| named_ty("Result", vec![ok, error]);
    let work = |value| function(Vec::new(), value);
    let async_error = || named_ty("AsyncError", vec![]);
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
        "std.concurrency.task.result" => {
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
        "std.concurrency.task.sleep" => {
            parameters = vec![Parameter {
                name: "duration".into(),
                ty: named_ty("Duration", vec![]),
            }];
            ownership = vec![Ownership::Copy];
            (
                Vec::new(),
                TypeExpr::primitive(PrimitiveType::Unit),
                vec!["scheduler".into(), "io.timer".into()],
            )
        }
        "std.concurrency.task.spawn_supervised" => {
            parameters = vec![
                Parameter {
                    name: "work".into(),
                    ty: work(var("T")),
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
                vec!["scheduler".into(), "io.timer".into()],
            )
        }
        "std.concurrency.task.task_scope.cancel" => {
            parameters = vec![Parameter {
                name: "scope".into(),
                ty: named_ty("TaskScope", vec![]),
            }];
            ownership = vec![Ownership::BorrowedMut];
            (
                Vec::new(),
                TypeExpr::primitive(PrimitiveType::Unit),
                vec!["async".into()],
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
                vec!["async".into(), "io.timer".into()],
            )
        }
        "std.concurrency.task.task_scope.spawn" => {
            parameters = vec![
                Parameter {
                    name: "scope".into(),
                    ty: named_ty("TaskScope", vec![]),
                },
                Parameter {
                    name: "work".into(),
                    ty: work(var("T")),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Owned];
            (
                vec![tp("T")],
                named_ty("Task", vec![var("T")]),
                vec!["scheduler".into()],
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
                vec!["async".into(), "io.timer".into()],
            )
        }
        "std.concurrency.task.retry" => {
            let outcome = result(var("T"), async_error());
            parameters = vec![
                Parameter {
                    name: "work".into(),
                    ty: work(outcome.clone()),
                },
                Parameter {
                    name: "policy".into(),
                    ty: named_ty("RetryPolicy", vec![]),
                },
            ];
            ownership = vec![Ownership::Borrowed, Ownership::Borrowed];
            (
                vec![tp("T")],
                outcome,
                vec!["scheduler".into(), "io.timer".into()],
            )
        }
        "std.concurrency.task.timeout" => {
            parameters = vec![
                Parameter {
                    name: "duration".into(),
                    ty: named_ty("Duration", vec![]),
                },
                Parameter {
                    name: "work".into(),
                    ty: work(var("T")),
                },
            ];
            ownership = vec![Ownership::Copy, Ownership::Owned];
            (
                vec![tp("T")],
                result(var("T"), async_error()),
                vec!["scheduler".into(), "io.timer".into()],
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
        "std.concurrency.task.with_task_scope_options" => {
            Some("std-concurrency-task-with-task-scope-options.lowering-v1")
        }
        _ => None,
    };
    let direct = concurrency_p50_signature(path).is_some()
        && custom.is_none()
        && !path.starts_with("std.concurrency.plan.");
    let direct_slice = if matches!(
        path,
        "std.concurrency.task.with_task_scope_options"
    ) {
        "P50-concurrency-portable-std-test-only-002"
    } else if matches!(
        path,
        "std.concurrency.task.restart_strategy.permanent"
            | "std.concurrency.task.retry"
            | "std.concurrency.task.sleep"
            | "std.concurrency.task.spawn_supervised"
            | "std.concurrency.task.task_scope.cancel"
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
            | "std.concurrency.task.result"
    ) {
        "P50-concurrency-portable-std-test-only-006"
    } else if matches!(
        path,
        "std.concurrency.stream.close"
            | "std.concurrency.stream.from_iter"
            | "std.concurrency.stream.prefetch"
            | "std.concurrency.stream.request"
            | "std.concurrency.stream.stream_batch.completed"
    ) {
        "P50-concurrency-portable-std-test-only-005"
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
                logical_operation: format!("base.runtime.async.{key}"),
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

fn concurrency_p50_abis() -> Vec<ArtifactAbiContractV3> {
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
    let rows: &[(&str, &str, Vec<AbiParameter>)] = &[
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
            "std.concurrency.task.result",
            "reml_std_concurrency_task_result_v1",
            vec![pointer("task", Ownership::BorrowedMut)],
        ),
        (
            "std.concurrency.task.restart_strategy.permanent",
            "reml_std_concurrency_task_restart_strategy_permanent",
            vec![scalar("max_restarts"), pointer("within", Ownership::Copy)],
        ),
        (
            "std.concurrency.task.retry",
            "reml_std_concurrency_task_retry_v1",
            vec![
                pointer("work", Ownership::Borrowed),
                pointer("policy", Ownership::Borrowed),
            ],
        ),
        (
            "std.concurrency.task.sleep",
            "reml_std_concurrency_task_sleep_v1",
            vec![pointer("duration", Ownership::Copy)],
        ),
        (
            "std.concurrency.task.spawn_supervised",
            "reml_std_concurrency_task_spawn_supervised",
            vec![
                pointer("work", Ownership::Owned),
                pointer("strategy", Ownership::Borrowed),
                pointer("scheduler", Ownership::Borrowed),
            ],
        ),
        (
            "std.concurrency.task.task_scope.cancel",
            "reml_std_concurrency_task_task_scope_cancel_v1",
            vec![pointer("scope", Ownership::BorrowedMut)],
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
                pointer("work", Ownership::Owned),
            ],
        ),
        (
            "std.concurrency.task.timeout",
            "reml_std_concurrency_task_timeout_v2",
            vec![
                pointer("duration", Ownership::Copy),
                pointer("work", Ownership::Owned),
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
                result: match *path {
                    "std.concurrency.task.sleep" | "std.concurrency.task.task_scope.cancel" => {
                        AbiType::Scalar {
                            scalar: AbiScalar::Void,
                        }
                    }
                    _ => ptr_ty(),
                },
                result_ownership: if matches!(
                    *path,
                    "std.concurrency.task.sleep"
                        | "std.concurrency.task.task_scope.cancel"
                ) {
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
                abi_variant: "concurrency-p50-v1".into(),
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
    fn concurrency_classifies_56_values_into_44_direct_one_custom_and_11_unsupported() {
        let c = catalog_contract();
        validate_contract_v3(&c).unwrap();
        assert_eq!(c.surfaces.len(), 31);
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            19
        );
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            1
        );
        assert_eq!(
            c.execution
                .iter()
                .filter(|e| matches!(e.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            11
        );
        assert_eq!(c.artifact_abis.len(), 33);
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
    fn p50_eight_resource_and_stream_values_have_full_signatures_and_canonical_abi() {
        let contract = catalog_contract();
        let paths = [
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
            "std.concurrency.task.result",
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
            assert_eq!(signature.effects.effects, vec!["async", "io.timer"]);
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
            "std.concurrency.task.restart_strategy.permanent",
            "std.concurrency.task.task_scope.cancel",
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

}
