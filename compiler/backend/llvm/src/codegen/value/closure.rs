//! Builds closures and recursive bindings, borrowing the same SSA values for captures and recursion state.
use super::super::{
    emit_lambda_env_tuple, emit_value_expr, lambda_stub_symbol, typed_closure,
    owned_args_closure_constructor, register_closure_new_decl, register_refcount_decls,
    wrap_rec_cell_parser_with_rule, EmittedValue, LlvmBuilder, LlvmInstr, MirExpr, MirExprId,
    MirLambdaCapture, MirLambdaParam, INTRINSIC_CLOSURE_NEW, INTRINSIC_DEC_REF,
    INTRINSIC_PARSE_REC_CELL_PARSER,
};
use std::collections::HashMap;

pub(in crate::codegen) fn lambda(
    expr_id: MirExprId,
    ty: &str,
    params: &[MirLambdaParam],
    captures: &[MirLambdaCapture],
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    // 効果ハンドラー用の補助関数内でも、ラムダ本体は元のMIR関数の名前で生成する。
    let symbol = lambda_stub_symbol(&ssa.source_function_name, expr_id, !captures.is_empty());
    let has_invocation_parameters = !ssa.callable_layout_types(expr_id).is_empty();
    let has_creator_layouts = ssa.has_creator_layouts();
    let passes_creator_layouts = has_creator_layouts && !has_invocation_parameters;
    let ptr = ssa.pointer_type();
    let accepts_owned_args = !ssa.is_wasm_target()
        && params
            .iter()
            .any(|param| ssa.ctor_registry.owns_language_parameter(&param.ty));
    let typed = typed_closure::Signature::of_lambda(expr_id, ty, params, captures, ssa).map(
        |signature| {
            typed_closure::constructor(&signature, typed_closure::body_symbol(&symbol), ssa)
        },
    );
    let constructor = if let Some((constructor, _)) = &typed {
        constructor
    } else if accepts_owned_args {
        owned_args_closure_constructor(ssa)
    } else if has_invocation_parameters {
        let constructor = "@reml_closure_new_with_layouts_v1";
        ssa.register_decl(format!("declare {ptr} {constructor}({ptr}, {ptr})"));
        constructor
    } else if passes_creator_layouts {
        let constructor = "@reml_closure_new_with_creator_layouts_v1";
        ssa.register_decl(format!("declare {ptr} {constructor}({ptr}, {ptr}, {ptr})"));
        constructor
    } else {
        register_closure_new_decl(ssa);
        INTRINSIC_CLOSURE_NEW
    };
    let mut instrs = vec![LlvmInstr::Comment(format!(
        "lambda expr#{expr_id} -> {symbol}"
    ))];
    let env = emit_lambda_env_tuple(
        captures,
        has_invocation_parameters && has_creator_layouts,
        ssa,
    );
    instrs.extend(env.instrs);
    let env_operand = env.operand;
    let mut args = vec![(ptr.clone(), env_operand.clone()), (ptr.clone(), symbol)];
    if accepts_owned_args {
        args.push((
            "i1".into(),
            (has_invocation_parameters || passes_creator_layouts).to_string(),
        ));
        args.push((
            ptr,
            if passes_creator_layouts {
                "%__reml_layouts"
            } else {
                "null"
            }
            .into(),
        ));
    } else if passes_creator_layouts {
        args.push((ptr, "%__reml_layouts".into()));
    }
    args.extend(typed.into_iter().flat_map(|(_, args)| args));
    let result = ssa.new_tmp("closure");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: constructor.into(),
        args,
    });
    if env_operand != "null" {
        register_refcount_decls(ssa);
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: INTRINSIC_DEC_REF.into(),
            args: vec![(ssa.pointer_type(), env_operand)],
        });
    }
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

pub(in crate::codegen) fn rec(
    target: &MirExprId,
    ident: &Option<String>,
    ty: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if let Some(value) = try_rec_parser(ident, ty, ssa) {
        return value;
    }
    if let Some(value) = try_rec_override(target, ident, expr_map, ssa) {
        return value;
    }

    let value = emit_value_expr(*target, expr_map, ssa);
    append_rec_marker(value, ident.as_deref())
}

fn try_rec_parser(ident: &Option<String>, ty: &str, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    if let Some(name) = ident.as_deref() {
        if let Some(binding) = ssa.rec_binding_name().map(|binding| binding.to_string()) {
            if binding == name && ssa.is_parse_parser(ty) {
                let (cell_operand, mut instrs) = ssa.ensure_rec_cell();
                let decl = format!(
                    "declare {} {}({})",
                    ssa.pointer_type(),
                    INTRINSIC_PARSE_REC_CELL_PARSER,
                    ssa.pointer_type()
                );
                ssa.register_decl(decl);
                let result = ssa.new_tmp("parse_rec");
                instrs.push(LlvmInstr::Call {
                    result: Some(result.clone()),
                    ret_ty: ssa.pointer_type(),
                    callee: INTRINSIC_PARSE_REC_CELL_PARSER.into(),
                    args: vec![(ssa.pointer_type(), cell_operand)],
                });
                let (rule_value, rule_instrs) =
                    wrap_rec_cell_parser_with_rule(result.clone(), ssa, &binding);
                instrs.extend(rule_instrs);
                instrs.push(LlvmInstr::Comment(format!("rec marker: {name}")));
                return Some(EmittedValue {
                    ty: ssa.pointer_type(),
                    operand: rule_value,
                    instrs,
                });
            }
        }
    }
    None
}

fn try_rec_override(
    target: &MirExprId,
    ident: &Option<String>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if let Some(binding) = ssa.rec_binding_name() {
        if ident.as_deref().map(|name| name == binding).unwrap_or(true) {
            let prev_override = ssa.rec_inline_override().map(|value| value.to_string());
            ssa.set_rec_inline_override(Some(binding.to_string()));
            let value = emit_value_expr(*target, expr_map, ssa);
            ssa.set_rec_inline_override(prev_override);
            return Some(append_rec_marker(value, ident.as_deref()));
        }
    }
    None
}

fn append_rec_marker(mut value: EmittedValue, ident: Option<&str>) -> EmittedValue {
    if let Some(name) = ident {
        value
            .instrs
            .push(LlvmInstr::Comment(format!("rec marker: {name}")));
    } else {
        value.instrs.push(LlvmInstr::Comment("rec marker".into()));
    }
    value
}
