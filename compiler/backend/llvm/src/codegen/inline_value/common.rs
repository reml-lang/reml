//! Selects constructors, handles payloads and ownership, and recovers from common failures in inline composites.
use crate::codegen::{
    emit_array_element_expr, inline_creates_arc_value, inline_time_constructor, release_inline_arc,
    EmittedValue, LlvmBuilder, LlvmInstr,
};

pub(in crate::codegen) fn time_constructor(
    node: &serde_json::Value,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let (tag, arity) = constructor_shape(node)?;
    let args = node
        .get("args")
        .and_then(serde_json::Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if args.len() != arity {
        return None;
    }
    Some(emit_time_constructor(tag, args, ssa))
}

fn constructor_shape(node: &serde_json::Value) -> Option<(i32, usize)> {
    if node.get("kind").and_then(|v| v.as_str()) == Some("call") {
        node.get("callee").and_then(inline_time_constructor)
    } else {
        inline_time_constructor(node).filter(|(_, arity)| *arity == 0)
    }
}

fn time_payload(args: &[serde_json::Value], ssa: &mut LlvmBuilder) -> (String, Vec<LlvmInstr>) {
    let mut instrs = Vec::new();
    let payload = if let Some(arg) = args.first() {
        let value = emit_array_element_expr(arg, ssa);
        instrs.extend(value.instrs);
        value.operand
    } else {
        "null".into()
    };
    (payload, instrs)
}

fn emit_time_constructor(
    tag: i32,
    args: &[serde_json::Value],
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let (payload, mut instrs) = time_payload(args, ssa);
    let result = ssa.new_tmp("time_ctor");
    ssa.register_decl("declare ptr @reml_adt_new(i32, ptr)".into());
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: "@reml_adt_new".into(),
        args: vec![
            ("i32".into(), tag.to_string()),
            (ssa.pointer_type(), payload.clone()),
        ],
    });
    if args
        .first()
        .is_some_and(|arg| inline_creates_arc_value(arg, ssa))
    {
        instrs.push(release_inline_arc(payload, ssa));
    }
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

pub(in crate::codegen) fn unsupported(ssa: &mut LlvmBuilder) -> EmittedValue {
    ssa.record_recovery_error(
        "backend.lowering.unsupported_array_element",
        &ssa.pointer_type(),
        "unsupported expression",
        "array element expression is unsupported; recovered with null",
    );
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: "null".into(),
        instrs: vec![LlvmInstr::Comment(
            "array element unsupported -> null".into(),
        )],
    }
}
