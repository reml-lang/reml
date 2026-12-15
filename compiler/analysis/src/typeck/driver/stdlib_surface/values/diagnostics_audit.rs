//! Registers value bindings for `std.system.diagnostics` and `std.system.audit`.

use super::*;

pub(in super::super::super) fn apply_std_system_diagnostics_emit(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    registry.register_poly(
        "std.system.diagnostics.emit",
        Vec::new(),
        Type::arrow(
            vec![Type::app("Diagnostic", Vec::new())],
            Type::builtin(BuiltinType::Unit),
        ),
    )
}

pub(in super::super::super) fn apply_std_system_audit(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let event = Type::app("AuditEvent", Vec::new());
    let policy = Type::app("AuditPolicy", Vec::new());
    let context = Type::app("AuditContext", Vec::new());
    let sink = Type::app("AuditSink", Vec::new());
    let error = Type::app("AuditError", Vec::new());
    let text = Type::builtin(BuiltinType::Str);
    let result = |value| Type::app("Result", vec![value, error.clone()]);

    registry.register_poly_with_effects(
        "std.system.audit.emit",
        Vec::new(),
        Type::arrow(
            vec![
                Type::app("Diagnostic", Vec::new()),
                Type::app("AuditSink", Vec::new()),
            ],
            result(unit.clone()),
        ),
        ["audit"],
    )?;
    registry.register_poly(
        "std.system.audit.with_context",
        Vec::new(),
        Type::arrow(
            vec![event.clone(), Type::app("AuditContext", Vec::new())],
            event.clone(),
        ),
    )?;
    registry.register_poly_with_effects(
        "std.system.audit.apply_policy",
        Vec::new(),
        Type::arrow(
            vec![event.clone(), policy.clone()],
            Type::app("Option", vec![event.clone()]),
        ),
        ["audit"],
    )?;
    registry.register_poly_with_effects(
        "std.system.audit.audit_with_policy",
        Vec::new(),
        Type::arrow(
            vec![event.clone(), sink.clone(), policy.clone()],
            result(unit.clone()),
        ),
        ["audit"],
    )?;
    registry.register_poly(
        "std.system.audit.new_context",
        Vec::new(),
        Type::arrow(
            vec![text.clone(), text.clone(), sink],
            result(context.clone()),
        ),
    )?;
    registry.register_poly(
        "std.system.audit.with_metadata",
        Vec::new(),
        Type::arrow(
            vec![
                context.clone(),
                Type::app("Map", vec![text.clone(), Type::app("Json", Vec::new())]),
            ],
            context,
        ),
    )?;
    registry.register_poly_with_effects(
        "std.system.audit.write_file",
        Vec::new(),
        Type::arrow(vec![event, text, policy], result(unit)),
        ["audit", "io"],
    )
}
