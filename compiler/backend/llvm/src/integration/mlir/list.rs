//! List の値と for が生成した pop_front の分岐をランタイム ABI に変換する。

use super::*;
use reml_mir::{MirMatchArm, MirPattern};

pub(super) const POP_FRONT: StdApiId =
    StdApiId::from_canonical_path("std.collections.list.pop_front");

pub(super) const RUNTIME_DECLARATIONS: &str = concat!(
    "  llvm.func @List_u002Epush_front(!llvm.ptr, !llvm.ptr) -> !llvm.ptr\n",
    "  llvm.func @std_u002Ecollections_u002Elist_u002Epop_front(!llvm.ptr) -> !llvm.ptr\n",
    "  llvm.func @reml_std_collections_list_len(!llvm.ptr) -> i64\n",
    "  llvm.func @reml_list_index_v1(!llvm.ptr, i64) -> !llvm.ptr\n",
    "  llvm.func @reml_list_slice_v1(!llvm.ptr, i64, i64) -> !llvm.ptr\n",
);

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn list_literal(
        &mut self,
        ty: &ValueType,
        elements: &[usize],
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let ValueType::List(element) = ty else {
            unreachable!("List の型が必要です");
        };
        let mut items = Vec::with_capacity(elements.len());
        for id in elements {
            let item = self.value(*id, locals)?;
            if &item.ty != element.as_ref() {
                return Err(self.error(self.expression(*id)?, "List 要素の型が一致しません"));
            }
            items.push(item);
        }

        self.runtime.list = true;
        let mut head = self.fresh(ty.clone());
        self.line(format_args!("{head} = llvm.mlir.zero : !llvm.ptr"));
        // 要素式をソース順で評価してから、後ろの要素からノードを連結する。
        for item in items.iter().rev() {
            let next = self.fresh(ty.clone());
            let (boxed, owns_box) = self.box_runtime_value(item);
            self.line(format_args!(
                "{next} = llvm.call @List_u002Epush_front({head}, {boxed}) : (!llvm.ptr, !llvm.ptr) -> !llvm.ptr"
            ));
            self.line(format_args!(
                "llvm.call @dec_ref({head}) : (!llvm.ptr) -> ()"
            ));
            if owns_box {
                self.line(format_args!(
                    "llvm.call @dec_ref({boxed}) : (!llvm.ptr) -> ()"
                ));
            }
            head = next;
        }
        Ok(self.track_managed(head))
    }

    pub(super) fn list_step(
        &mut self,
        expr: &'a MirWireExpr,
        target: usize,
        arms: &'a [MirMatchArm],
        locals: &Scope<'a>,
    ) -> Emit<()> {
        let step = self.expression(target)?;
        let unsupported = || self.error(expr, "List の for が生成する pop_front の分岐が必要です");
        let MirWireExprKind::Call {
            callee,
            args,
            extern_binding: None,
        } = &step.kind
        else {
            return Err(unsupported());
        };
        let ([source], [present, empty]) = (args.as_slice(), arms) else {
            return Err(unsupported());
        };
        if step.std_api_id != Some(POP_FRONT)
            || self.expression(*callee)?.std_api_id != Some(POP_FRONT)
            || arms
                .iter()
                .any(|arm| arm.guard.is_some() || arm.alias.is_some())
            || !matches!(
                empty.pattern.kind,
                MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard)
            )
            || !matches!(
                self.expression(empty.body)?.kind,
                MirWireExprKind::LoopControl {
                    action: MirLoopAction::Break
                }
            )
        {
            return Err(unsupported());
        }
        let Some((item_name, tail_name)) = list_item_bindings(&present.pattern) else {
            return Err(unsupported());
        };
        let list = self.value(*source, locals)?;
        let ValueType::List(element) = &list.ty else {
            return Err(self.error(step, "pop_front の反復対象には List が必要です"));
        };
        self.runtime.list = true;
        let present_label = self.new_label();
        let empty_label = self.new_label();
        let join = self.new_label();
        let has_item = self.fresh(ValueType::Bool);
        let tuple = format!("%list_step_{}", has_item.index);
        let nil = self.fresh(list.ty.clone());
        self.line(format_args!("{nil} = llvm.mlir.zero : !llvm.ptr"));
        self.line(format_args!(
            "{tuple} = llvm.call @std_u002Ecollections_u002Elist_u002Epop_front({list}) : (!llvm.ptr) -> !llvm.ptr"
        ));
        // Option<Tuple<...>> の None は null、Some は所有権付きのタプル。
        self.line(format_args!(
            "{has_item} = llvm.icmp \"ne\" {tuple}, {nil} : !llvm.ptr"
        ));
        self.line(format_args!(
            "cf.cond_br {has_item}, {present_label}, {empty_label}"
        ));

        self.line(format_args!("{present_label}:"));
        let present_result = self.in_scope(|emitter| {
            let item = emitter.tuple_item(&tuple, 0, element);
            let tail = emitter.tuple_item(&tuple, 1, &list.ty);
            emitter.line(format_args!(
                "llvm.call @dec_ref({tuple}) : (!llvm.ptr) -> ()"
            ));
            let mut bindings = locals.clone();
            bindings.insert(item_name, Binding::Ssa(item));
            bindings.insert(tail_name, Binding::Ssa(tail));
            emitter.discard(present.body, &bindings)
        });
        let reaches_join = match present_result {
            Ok(()) => {
                self.line(format_args!("cf.br {join}"));
                true
            }
            Err(Exit::Terminated) => false,
            Err(error) => return Err(error),
        };

        self.line(format_args!("{empty_label}:"));
        match self.discard(empty.body, locals) {
            Err(Exit::Terminated) => {}
            Err(error) => return Err(error),
            Ok(()) => return Err(self.error(expr, "空の List でループを終了できません")),
        }
        if !reaches_join {
            return Err(Exit::Terminated);
        }
        self.line(format_args!("{join}:"));
        Ok(())
    }
}

fn list_item_bindings(pattern: &MirPattern) -> Option<(&str, &str)> {
    let MirPatternKind::Tagged(MirTaggedPatternKind::Constructor { name, args }) = &pattern.kind
    else {
        return None;
    };
    let [tuple] = args.as_slice() else {
        return None;
    };
    if name != "Some" {
        return None;
    }
    let MirPatternKind::Tagged(MirTaggedPatternKind::Tuple { elements }) = &tuple.kind else {
        return None;
    };
    let [item, tail] = elements.as_slice() else {
        return None;
    };
    let MirPatternKind::Tagged(MirTaggedPatternKind::Var { name: item }) = &item.kind else {
        return None;
    };
    let MirPatternKind::Tagged(MirTaggedPatternKind::Var { name: tail }) = &tail.kind else {
        return None;
    };
    Some((item, tail))
}
