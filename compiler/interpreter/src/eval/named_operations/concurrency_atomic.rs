//! MIR で `Atomic<T>` を読み書きする。
//!
//! 実行器は一つのスレッドでタスクを切り替え、操作の途中では切り替えない。どのメモリ順序も同じ動作になる。
use super::*;
use reml_analysis_model::fixed_integer_semantics::FixedIntegerType;

impl Machine<'_> {
    pub(super) fn call_concurrency_atomic_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let operation = name.strip_prefix("base.intrinsics.atomic.").unwrap_or(name);
        if let ("new", [value]) = (operation, args.as_slice()) {
            let integer = self
                .current_types()
                .resolve(&expr.ty)
                .strip_prefix("Atomic<")
                .and_then(|ty| ty.strip_suffix('>'))
                .and_then(FixedIntegerType::from_type_token);
            return self.allocate(MirValue::Atomic(MirAtomic::new(value.clone(), integer)));
        }
        let Some((MirValue::Atomic(cell), operands)) = args.split_first() else {
            return Err(self.atomic_arguments_error(function, expr, name));
        };
        match (operation, operands) {
            ("load", _) => Ok(cell.get()),
            ("store", [value, ..]) => {
                cell.replace(value.clone());
                Ok(MirValue::Unit)
            }
            ("exchange", [value, ..]) => Ok(cell.replace(value.clone())),
            ("compare_exchange", [current, value, ..]) => {
                let before = cell.get();
                if mir_values_equal(&before, current, false) {
                    cell.replace(value.clone());
                }
                Ok(before)
            }
            ("fetch_add" | "fetch_sub", [amount, ..]) => {
                let before = cell.get();
                let ty = self.current_types().resolve(&expr.ty);
                let ty = FixedIntegerType::from_type_token(&ty)
                    .or(cell.integer())
                    .ok_or_else(|| {
                        self.expr_error(
                            function,
                            expr.id,
                            "execution.mir.type_contract_missing",
                            format!("{name} の整数の幅が決まりません"),
                        )
                    })?;
                let after = wrapped_sum(&before, amount, operation == "fetch_sub", ty)
                    .ok_or_else(|| self.atomic_arguments_error(function, expr, name))?;
                cell.replace(after);
                Ok(before)
            }
            _ => Err(self.atomic_arguments_error(function, expr, name)),
        }
    }

    fn atomic_arguments_error(
        &self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
    ) -> MirDiagnostic {
        self.expr_error(
            function,
            expr.id,
            "execution.mir.type_contract_missing",
            format!("{name} の引数が宣言された型と一致しません"),
        )
    }
}

/// 桁あふれを折り返して足すか引く。
fn wrapped_sum(
    left: &MirValue,
    right: &MirValue,
    subtract: bool,
    ty: FixedIntegerType,
) -> Option<MirValue> {
    let shift = 128_u32.checked_sub(u32::from(ty.bits))?;
    match (left, right) {
        (MirValue::Int(left), MirValue::Int(right)) => {
            let sum = if subtract {
                left.wrapping_sub(*right)
            } else {
                left.wrapping_add(*right)
            };
            Some(MirValue::Int((sum << shift) >> shift))
        }
        (MirValue::UInt(left), MirValue::UInt(right)) => {
            let sum = if subtract {
                left.wrapping_sub(*right)
            } else {
                left.wrapping_add(*right)
            };
            Some(MirValue::UInt((sum << shift) >> shift))
        }
        _ => None,
    }
}
