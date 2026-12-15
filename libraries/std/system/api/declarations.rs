use super::*;

pub(super) fn contract() -> StdlibContractV3 {
    let spec = "libraries/std/system/reference.md";
    let mut surfaces = vec![
        record(
            "system",
            spec,
            "CapabilityRegistry",
            vec![
                field("gc", applied("Option", vec![named("GcCapability")]), 0),
                field("io", named("IoCapability"), 1),
                field(
                    "async_runtime",
                    applied("Option", vec![named("AsyncCapability")]),
                    2,
                ),
                field(
                    "fiber_runtime",
                    applied("Option", vec![named("FiberCapability")]),
                    3,
                ),
                field(
                    "actor",
                    applied("Option", vec![named("ActorRuntimeCapability")]),
                    4,
                ),
                field("audit", named("AuditCapability"), 5),
                field("metrics", named("MetricsCapability"), 6),
                field("plugins", named("PluginCapability"), 7),
                field(
                    "system",
                    applied("Option", vec![named("SyscallCapability")]),
                    8,
                ),
                field(
                    "process",
                    applied("Option", vec![named("ProcessCapability")]),
                    9,
                ),
                field(
                    "memory",
                    applied("Option", vec![named("MemoryCapability")]),
                    10,
                ),
                field(
                    "signal",
                    applied("Option", vec![named("SignalCapability")]),
                    11,
                ),
                field(
                    "hardware",
                    applied("Option", vec![named("HardwareCapability")]),
                    12,
                ),
                field(
                    "realtime",
                    applied("Option", vec![named("RealTimeCapability")]),
                    13,
                ),
                field("security", named("SecurityCapability"), 14),
            ],
        ),
        alias("system", spec, "Stage", named("StageId")),
        record(
            "system",
            spec,
            "SourceSpan",
            vec![
                field("start", named("Int"), 0),
                field("end", named("Int"), 1),
            ],
        ),
        alias("system", spec, "EffectTag", named("Str")),
    ];
    surfaces.extend(sum_canonical(
        "system",
        spec,
        "StageId",
        &["Experimental", "Beta", "Stable"],
    ));
    surfaces.extend(
        [
            ("GcCapability", "runtime/core/src/capability/gc.rs::GcCapability"),
            ("IoCapability", "runtime/core/src/capability/io.rs::IoCapability"),
            (
                "AsyncCapability",
                "runtime/core/src/capability/async_runtime.rs::AsyncCapability",
            ),
            (
                "FiberCapability",
                "runtime/core/src/capability/fiber_runtime.rs::FiberCapability",
            ),
            (
                "ActorRuntimeCapability",
                "runtime/core/src/capability/actor.rs::ActorCapability",
            ),
            (
                "AuditCapability",
                "runtime/core/src/capability/audit.rs::AuditCapability",
            ),
            (
                "MetricsCapability",
                "runtime/core/src/capability/metrics.rs::MetricsCapability",
            ),
            (
                "PluginCapability",
                "runtime/core/src/capability/plugin.rs::PluginCapability",
            ),
            (
                "SyscallCapability",
                "runtime/core/src/capability/system.rs::SystemCapability",
            ),
            (
                "ProcessCapability",
                "runtime/core/src/capability/process.rs::ProcessCapability",
            ),
            (
                "MemoryCapability",
                "runtime/core/src/capability/memory.rs::MemoryCapability",
            ),
            (
                "SignalCapability",
                "runtime/core/src/capability/signal.rs::SignalCapability",
            ),
            (
                "HardwareCapability",
                "runtime/core/src/capability/hardware.rs::HardwareCapability",
            ),
            (
                "RealTimeCapability",
                "runtime/core/src/capability/realtime.rs::RealtimeCapability",
            ),
            (
                "SecurityCapability",
                "runtime/core/src/capability/security.rs::SecurityCapability",
            ),
        ]
        .into_iter()
        .map(|(name, owner)| capability_handle(spec, name, owner)),
    );
    finalize(surfaces)
}

fn capability_handle(spec: &str, name: &str, layout_owner: &str) -> SurfaceCatalogEntry {
    base(
        "system",
        spec,
        StdlibCategory::Type,
        name,
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: layout_owner.into(),
            },
        }),
    )
}
