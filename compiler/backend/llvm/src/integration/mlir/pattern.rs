//! match、while let、Iter の for が共有するパターン束縛と分岐。

use super::*;
use reml_mir::{MirMatchArm, MirPattern, MirScalarLiteral};

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn while_match(
        &mut self,
        expr: &'a MirWireExpr,
        matched: usize,
        locals: &Scope<'a>,
    ) -> Emit<()> {
        let unsupported = || self.error(expr, "while let の条件と終了先を含む MIR が必要です");
        let matched = self.expression(matched)?;
        self.check_expression_contract(matched)?;
        let MirWireExprKind::Match { target, arms, .. } = &matched.kind else {
            return Err(unsupported());
        };
        let [present, fallback] = arms.as_slice() else {
            return Err(unsupported());
        };
        if arms
            .iter()
            .any(|arm| arm.guard.is_some() || arm.alias.is_some())
            || !matches!(
                fallback.pattern.kind,
                MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard)
            )
            || !matches!(
                self.expression(fallback.body)?.kind,
                MirWireExprKind::LoopControl {
                    action: MirLoopAction::Break
                }
            )
        {
            return Err(unsupported());
        }

        self.cf_loop(
            |emitter, targets| {
                let value = emitter.value(*target, locals)?;
                let miss = emitter.new_label();
                let entry = emitter.new_label();
                let mut bindings = locals.clone();
                let can_fail =
                    emitter.bind_pattern(expr, &present.pattern, &value, miss, &mut bindings)?;
                if can_fail {
                    emitter.line(format_args!("cf.br {entry}"));
                } else {
                    // 常に一致する場合も、LLVM への変換まで終了先を CFG 上に残す。
                    let matched = emitter.integer_constant(1, ValueType::Bool);
                    emitter.line(format_args!("cf.cond_br {matched}, {entry}, {miss}"));
                }

                emitter.line(format_args!("{miss}:"));
                emitter.cleanup_scope(targets.scope);
                emitter.line(format_args!("cf.br {}", targets.exit));
                emitter.line(format_args!("{entry}:"));
                Ok(bindings)
            },
            |emitter, bindings| emitter.discard(present.body, &bindings),
        )
    }

    pub(super) fn bind_pattern(
        &mut self,
        expr: &MirWireExpr,
        pattern: &'a MirPattern,
        value: &Value,
        miss: BlockLabel,
        bindings: &mut Scope<'a>,
    ) -> Emit<bool> {
        let MirPatternKind::Tagged(pattern) = &pattern.kind else {
            return Err(self.error(expr, "パターン形式は未対応です"));
        };
        let can_fail = match pattern {
            MirTaggedPatternKind::Wildcard => false,
            MirTaggedPatternKind::Var { name } => {
                bindings.insert(name, Binding::Ssa(value.clone()));
                false
            }
            MirTaggedPatternKind::Binding { name, pattern, .. } => {
                let can_fail = self.bind_pattern(expr, pattern, value, miss, bindings)?;
                bindings.insert(name, Binding::Ssa(value.clone()));
                can_fail
            }
            MirTaggedPatternKind::Literal { value: literal } => {
                let literal = match (literal, &value.ty) {
                    (MirScalarLiteral::Int { value, .. }, ValueType::Int(ty))
                        if ty
                            .bounds()
                            .is_some_and(|(min, max)| (min..=max).contains(value)) =>
                    {
                        *value
                    }
                    (MirScalarLiteral::Bool { value }, ValueType::Bool) => i128::from(*value),
                    (MirScalarLiteral::Unit, ValueType::Unit) => return Ok(false),
                    _ => {
                        return Err(self.error(
                            expr,
                            "パターンでは整数、真偽値、Unit のリテラルを判定できます",
                        ))
                    }
                };
                let literal = self.integer_constant(literal, value.ty.clone());
                let predicate = self.fresh(ValueType::Bool);
                self.line(format_args!(
                    "{predicate} = arith.cmpi eq, {value}, {literal} : {}",
                    value.ty
                ));
                self.branch_on_pattern(&predicate, true, miss);
                true
            }
            MirTaggedPatternKind::Record { fields, .. } => {
                self.record_pattern(expr, fields, value, miss, bindings)?
            }
            MirTaggedPatternKind::Tuple { elements } => {
                self.tuple_pattern(expr, elements, value, miss, bindings)?
            }
            MirTaggedPatternKind::Slice(pattern) => {
                self.slice_pattern(expr, pattern, value, miss, bindings)?
            }
            MirTaggedPatternKind::Constructor { name, args } => {
                match (&value.ty, name.as_str(), args.as_slice()) {
                    (ValueType::AsyncErrorKind, "AsyncErrorKind::Cancelled", []) => {
                        self.runtime.adt = true;
                        let tag = self.integer_constant(1, I32);
                        let cancelled = self.fresh(ValueType::Bool);
                        self.line(format_args!("{cancelled} = llvm.call @reml_is_ctor_tag({value}, {tag}) : (!llvm.ptr, i32) -> i1"));
                        self.branch_on_pattern(&cancelled, true, miss);
                    }
                    (ValueType::Option(element), "Some", [item]) => {
                        let present = self.option_is_some(value);
                        self.branch_on_pattern(&present, true, miss);
                        if !matches!(
                            item.kind,
                            MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard)
                        ) {
                            let payload = self.option_payload(value, element);
                            self.bind_pattern(expr, item, &payload, miss, bindings)?;
                        }
                    }
                    (ValueType::Option(_), "None", []) => {
                        let present = self.option_is_some(value);
                        self.branch_on_pattern(&present, false, miss);
                    }
                    (ValueType::Result { .. }, name, [item]) => {
                        let variant = result_value::Variant::from_name(name).ok_or_else(|| {
                            self.error(expr, "Result のコンストラクタは Ok と Err です")
                        })?;
                        let present = self.result_is(value, variant);
                        self.branch_on_pattern(&present, true, miss);
                        if !matches!(
                            item.kind,
                            MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard)
                        ) {
                            let element = variant.payload_type(&value.ty).expect("Result の要素型");
                            let payload = self.result_payload(value, variant, element);
                            self.bind_pattern(expr, item, &payload, miss, bindings)?;
                        }
                    }
                    (ValueType::Adt { .. }, name, args) => {
                        self.adt_pattern(expr, (name, args), value, miss, bindings)?;
                    }
                    _ => {
                        return Err(
                            self.error(expr, "対象の型とコンストラクタのパターンが一致しません")
                        )
                    }
                }
                true
            }
            _ => return Err(self.error(expr, "パターンは実験経路の対象外です")),
        };
        Ok(can_fail)
    }

    pub(super) fn branch_on_pattern(
        &mut self,
        predicate: &Value,
        matches_when_true: bool,
        miss: BlockLabel,
    ) {
        let pass = self.new_label();
        let (yes, no) = if matches_when_true {
            (pass, miss)
        } else {
            (miss, pass)
        };
        self.line(format_args!("cf.cond_br {predicate}, {yes}, {no}"));
        self.line(format_args!("{pass}:"));
    }

    pub(super) fn match_container(
        &mut self,
        expr: &'a MirWireExpr,
        target: usize,
        arms: &'a [MirMatchArm],
        locals: &Scope<'a>,
        ty: Option<&ValueType>,
    ) -> Emit<Option<Value>> {
        let value = self.in_scope(|emitter| {
            let target = emitter.value(target, locals)?;
            if !matches!(
                target.ty,
                ValueType::AsyncErrorKind
                    | ValueType::Option(_)
                    | ValueType::Result { .. }
                    | ValueType::Adt { .. }
                    | ValueType::Record(_)
                    | ValueType::Tuple(_)
                    | ValueType::Array { .. }
                    | ValueType::OwnedSlice(_)
                    | ValueType::List(_)
            ) {
                return Err(emitter.error(
                    expr,
                    "この照合では代数的データ型、レコード、タプル、配列、List のいずれかが必要です",
                ));
            }
            emitter.match_container_arms(expr, &target, arms, locals, ty)
        })?;
        Ok(value.map(|value| self.track_managed(value)))
    }

    fn match_container_arms(
        &mut self,
        expr: &'a MirWireExpr,
        target: &Value,
        arms: &'a [MirMatchArm],
        locals: &Scope<'a>,
        ty: Option<&ValueType>,
    ) -> Emit<Option<Value>> {
        let result = ty.map(|ty| self.fresh(ty.clone()));
        let join = self.new_label();
        let mut reaches_join = false;
        let mut reaches_next = true;
        for arm in arms {
            let miss = self.new_label();
            let mark = self.scope_mark();
            let mut bindings = locals.clone();
            let mut can_miss =
                self.bind_pattern(expr, &arm.pattern, target, miss, &mut bindings)?;
            if let Some(alias) = &arm.alias {
                bindings.insert(alias.as_str(), Binding::Ssa(target.clone()));
            }
            let mut reaches_body = true;
            if let Some(guard) = arm.guard {
                match self.condition(guard, &bindings) {
                    Ok(predicate) => {
                        self.branch_on_pattern(&predicate, true, miss);
                        can_miss = true;
                    }
                    Err(Exit::Terminated) => reaches_body = false,
                    Err(error) => return Err(error),
                }
            }
            if reaches_body {
                match self.arm(arm.body, &bindings, ty) {
                    Ok(value) => {
                        self.cleanup_scope(mark);
                        if let Some(value) = value {
                            self.line(format_args!("cf.br {join}({value} : {})", value.ty));
                        } else {
                            self.line(format_args!("cf.br {join}"));
                        }
                        reaches_join = true;
                    }
                    Err(Exit::Terminated) => {}
                    Err(error) => return Err(error),
                }
            }
            if can_miss {
                self.line(format_args!("{miss}:"));
                self.close_scope(mark, Ok(()))?;
            } else {
                self.truncate_scope(mark);
                reaches_next = false;
                break;
            }
        }
        if reaches_next {
            // 型検査が網羅性を保証する。すべての候補と不一致になる経路は到達不能。
            self.line(format_args!("llvm.unreachable"));
        }
        if !reaches_join {
            return Err(Exit::Terminated);
        }
        if let Some(value) = &result {
            self.line(format_args!("{join}({value}: {}):", value.ty));
        } else {
            self.line(format_args!("{join}:"));
        }
        Ok(result)
    }
}
