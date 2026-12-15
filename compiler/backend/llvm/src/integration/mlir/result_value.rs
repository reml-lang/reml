//! Result のランタイム表現と、後始末前に確定した戻り値の位置。

use super::*;

pub(super) const RUNTIME_DECLARATIONS: &str = concat!(
    "  llvm.func @reml_result_ok_payload(!llvm.ptr) -> !llvm.ptr\n",
    "  llvm.func @reml_result_err_payload(!llvm.ptr) -> !llvm.ptr\n",
    "  llvm.func @reml_is_ctor_Ok(!llvm.ptr) -> i1\n",
    "  llvm.func @reml_is_ctor_Err(!llvm.ptr) -> i1\n",
    "  llvm.func @reml_ctor_payload_Ok(!llvm.ptr) -> !llvm.ptr\n",
    "  llvm.func @reml_ctor_payload_Err(!llvm.ptr) -> !llvm.ptr\n",
    "  llvm.func @reml_panic_keep_returned_error_v1(!llvm.ptr, i64)\n",
);

pub(super) fn parse_result_type(label: &str, types: &TypeParser<'_>) -> Result<ValueType, String> {
    if let Some(("Result", arguments)) = crate::codegen::split_generic_type_token(label) {
        if let [ok, err] = arguments.as_slice() {
            return Ok(ValueType::Result {
                ok: Box::new(types.parse_payload(ok)?),
                err: Box::new(types.parse_payload(err)?),
            });
        }
    }
    Err(format!(
        "Result の型引数には成功型とエラー型が必要です: {label}"
    ))
}

/// 戻り値を確定するブロックを特定し、後始末の失敗時の診断に使う。
pub(super) fn return_positions(
    function: &Function,
    expressions: &HashMap<usize, &MirWireExpr>,
) -> HashSet<usize> {
    let mut pending = vec![function.body];
    pending.extend(function.exprs.iter().filter_map(|expr| match expr.kind {
        MirWireExprKind::Return { value } => value,
        _ => None,
    }));
    let mut positions = HashSet::new();
    while let Some(id) = pending.pop() {
        if !positions.insert(id) {
            continue;
        }
        match expressions.get(&id).map(|expr| &expr.kind) {
            Some(MirWireExprKind::Block {
                tail: Some(tail), ..
            }) => pending.push(*tail),
            Some(MirWireExprKind::IfElse {
                then_branch,
                else_branch,
                ..
            }) => {
                pending.extend([*then_branch, *else_branch]);
            }
            Some(MirWireExprKind::Match { arms, .. }) => {
                pending.extend(arms.iter().map(|arm| arm.body))
            }
            _ => {}
        }
    }
    positions
}

#[derive(Clone, Copy)]
pub(super) enum Variant {
    Ok,
    Err,
}

impl Variant {
    pub(super) fn from_name(name: &str) -> Option<Self> {
        match name {
            "Ok" => Some(Self::Ok),
            "Err" => Some(Self::Err),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Ok => "Ok",
            Self::Err => "Err",
        }
    }

    fn constructor(self) -> &'static str {
        match self {
            Self::Ok => "reml_result_ok_payload",
            Self::Err => "reml_result_err_payload",
        }
    }

    pub(super) fn payload_type(self, ty: &ValueType) -> Option<&ValueType> {
        let ValueType::Result { ok, err } = ty else {
            return None;
        };
        Some(match self {
            Self::Ok => ok,
            Self::Err => err,
        })
    }
}

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn result_constructor(
        &mut self,
        expr: &MirWireExpr,
        ty: &ValueType,
        variant: Variant,
        args: &[usize],
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let ([argument], Some(payload_type)) = (args, variant.payload_type(ty)) else {
            return Err(self.error(expr, "Result のコンストラクタには要素が一つ必要です"));
        };
        let item = self.constructor_payload(expr, *argument, payload_type, locals)?;
        let (boxed, owns_box) = self.box_runtime_value(&item);
        if !owns_box {
            self.retain_managed(&item);
        }
        self.runtime.result = true;
        let constructor = variant.constructor();
        let result = self.fresh(ty.clone());
        self.line(format_args!(
            "{result} = llvm.call @{constructor}({boxed}) : (!llvm.ptr) -> !llvm.ptr"
        ));
        Ok(self.track_managed(result))
    }

    pub(super) fn result_is(&mut self, result: &Value, variant: Variant) -> Value {
        self.runtime.result = true;
        let value = self.fresh(ValueType::Bool);
        let name = variant.name();
        self.line(format_args!(
            "{value} = llvm.call @reml_is_ctor_{name}({result}) : (!llvm.ptr) -> i1"
        ));
        value
    }

    pub(super) fn result_payload(
        &mut self,
        result: &Value,
        variant: Variant,
        ty: &ValueType,
    ) -> Value {
        self.runtime.result = true;
        let payload = self.fresh(ty.clone());
        let name = variant.name();
        self.line(format_args!(
            "{payload} = llvm.call @reml_ctor_payload_{name}({result}) : (!llvm.ptr) -> !llvm.ptr"
        ));
        self.unbox_runtime_value(payload)
    }
}
