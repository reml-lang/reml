//! 仮引数を参照する既定式に、評価済みの引数を渡す。

use super::super::super::{
    make_typed, unify_with_span, BTreeMap, Expr, ExprKind, Ident, InferState, Scheme, Span, Type,
    TypecheckViolation, TypedExprDraft, TypedExprKindDraft,
};
use super::super::operand_bindings::{bind_operand, with_operand_bindings};
use super::arguments;

pub(super) struct DefaultOperands {
    order: Vec<usize>,
    names: Vec<String>,
    default_inputs: BTreeMap<usize, Vec<usize>>,
}

impl DefaultOperands {
    pub(super) fn prepare(
        call_span: Span,
        arguments: &mut [Expr],
        evaluation_order: &mut Vec<usize>,
        default_inputs: &BTreeMap<usize, Vec<usize>>,
        state: &mut InferState<'_, '_>,
    ) -> Result<Option<Self>, TypecheckViolation> {
        if default_inputs.is_empty() {
            return Ok(None);
        }

        let initial_order = if evaluation_order.is_empty() {
            (0..arguments.len()).collect()
        } else {
            std::mem::take(evaluation_order)
        };
        let order = resolve_order(initial_order, default_inputs)
            .ok_or_else(|| TypecheckViolation::default_argument_cycle(call_span))?;
        let names = (0..arguments.len())
            .map(|slot| format!("__reml_arg${}${slot}", state.metrics.call_sites))
            .collect::<Vec<_>>();
        for (&slot, inputs) in default_inputs {
            let argument = &mut arguments[slot];
            argument.span = call_span;
            let ExprKind::Call { callee, args } = &mut argument.kind else {
                unreachable!("仮引数を使う既定式には定義元の呼出しを登録済み")
            };
            callee.span = call_span;
            if let ExprKind::Identifier(ident) = &mut callee.kind {
                ident.span = call_span;
            }
            for &input in inputs {
                args.push(Expr::identifier(Ident {
                    name: names[input].clone(),
                    span: call_span,
                }));
            }
        }
        Ok(Some(Self {
            order,
            names,
            default_inputs: default_inputs.clone(),
        }))
    }

    #[allow(clippy::vec_box)]
    pub(super) fn infer_initial(
        &self,
        arguments: &[Expr],
        mut receiver: Option<Box<TypedExprDraft>>,
        param_types: &[Type],
        state: &mut InferState<'_, '_>,
    ) -> Vec<Box<TypedExprDraft>> {
        arguments
            .iter()
            .enumerate()
            .map(|(slot, argument)| {
                if let Some(receiver) = receiver.take() {
                    return receiver;
                }
                if self.default_inputs.contains_key(&slot) {
                    return Box::new(make_typed(
                        argument,
                        TypedExprKindDraft::Unknown,
                        state.var_gen.fresh_type(),
                        Vec::new(),
                    ));
                }
                arguments::infer_initial_argument(argument, param_types.get(slot), state)
            })
            .collect()
    }

    /// 引数の対応と期待型を確定してから既定式の呼出しを検査する。
    pub(super) fn infer_defaults(
        &self,
        arguments: &[Expr],
        args: &mut [Box<TypedExprDraft>],
        state: &mut InferState<'_, '_>,
    ) {
        let mut env = state.env.enter_scope();
        let mut scoped = InferState {
            env: &mut env,
            var_gen: state.var_gen,
            solver: state.solver,
            constraints: state.constraints,
            stats: state.stats,
            metrics: state.metrics,
            violations: state.violations,
            dict_refs: state.dict_refs,
            context: state.context,
            loop_context: &mut Default::default(),
        };
        for &slot in &self.order {
            let Some(inputs) = self.default_inputs.get(&slot) else {
                continue;
            };
            for &input in inputs {
                let ty = scoped.solver.substitution().apply(&args[input].ty);
                scoped.env.insert(&self.names[input], Scheme::simple(ty));
            }
            let expected = scoped.solver.substitution().apply(&args[slot].ty);
            let default =
                arguments::infer_initial_argument(&arguments[slot], Some(&expected), &mut scoped);
            unify_with_span(
                scoped.env,
                scoped.solver,
                args[slot].ty.clone(),
                default.ty.clone(),
                default.span,
                scoped.violations,
            );
            args[slot] = default;
        }
    }

    pub(super) fn bind_arguments(self, mut call: TypedExprDraft) -> TypedExprDraft {
        let TypedExprKindDraft::Call { callee, args, .. } = &mut call.kind else {
            unreachable!("引数の値を束縛する対象は呼出し式")
        };
        let mut statements = Vec::with_capacity(self.order.len() + 1);
        if !matches!(callee.kind, TypedExprKindDraft::Identifier { .. }) {
            let name = format!("{}$callee", self.names[0]);
            statements.push(bind_operand(&mut *callee, &name));
        }
        for slot in self.order {
            let Some(argument) = args.get_mut(slot) else {
                continue;
            };
            statements.push(bind_operand(argument, &self.names[slot]));
        }
        with_operand_bindings(call, statements)
    }
}

fn resolve_order(
    initial_order: Vec<usize>,
    default_inputs: &BTreeMap<usize, Vec<usize>>,
) -> Option<Vec<usize>> {
    let mut evaluated = vec![false; initial_order.len()];
    let mut pending = Vec::new();
    let mut order = Vec::with_capacity(initial_order.len());
    let ready = |slot, evaluated: &[bool]| {
        default_inputs
            .get(&slot)
            .is_none_or(|inputs| inputs.iter().all(|&input| evaluated[input]))
    };
    for slot in initial_order {
        if !ready(slot, &evaluated) {
            pending.push(slot);
            continue;
        }
        evaluated[slot] = true;
        order.push(slot);
        while let Some(index) = pending.iter().position(|&slot| ready(slot, &evaluated)) {
            let slot = pending.remove(index);
            evaluated[slot] = true;
            order.push(slot);
        }
    }
    pending.is_empty().then_some(order)
}
