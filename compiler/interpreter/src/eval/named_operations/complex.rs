//! 複素数の値を、公開 MIR のレコードと共有演算に接続する。

use super::*;
use reml_contracts::float_math::complex::{Complex, Operation};

pub(super) fn call(
    machine: &mut Machine<'_>,
    function: usize,
    expr: &MirWireExpr,
    name: &str,
    args: &[MirValue],
) -> Result<MirValue, MirDiagnostic> {
    let operation = Operation::from_path(name).expect("登録済みの複素数 API");
    let value = evaluate(operation, args).ok_or_else(|| {
        at_expr(
            &machine.program.functions[function].wire.name,
            expr,
            "execution.mir.type_contract_missing",
            format!("{name} の引数が複素数 API の型と一致しません"),
        )
    })?;
    match value {
        MirValue::Float(_) | MirValue::Bool(_) => Ok(value),
        _ => machine.allocate(value),
    }
}

fn evaluate(operation: Operation, args: &[MirValue]) -> Option<MirValue> {
    use Operation::*;
    Some(match (operation, args) {
        (New, [MirValue::Float(re), MirValue::Float(im)]) => record(Complex::new(*re, *im)),
        (FromPolar, [MirValue::Float(radius), MirValue::Float(angle)]) => {
            record(Complex::from_polar(*radius, *angle))
        }
        (Add, [left, right]) => record(complex(left)?.plus(complex(right)?)),
        (Sub, [left, right]) => record(complex(left)?.minus(complex(right)?)),
        (Mul, [left, right]) => record(complex(left)?.times(complex(right)?)),
        (Conj, [value]) => record(complex(value)?.conj()),
        (Abs, [value]) => MirValue::Float(complex(value)?.abs()),
        (AbsSquared, [value]) => MirValue::Float(complex(value)?.abs_squared()),
        (IsFinite, [value]) => MirValue::Bool(complex(value)?.is_finite()),
        (ToString, [value]) => MirValue::String(complex(value)?.to_string()),
        (CheckedDiv, [left, right]) => match complex(left)?.checked_div(complex(right)?) {
            Ok(value) => adt("Ok", vec![record(value)]),
            Err(error) => adt("Err", vec![adt(error.constructor(), Vec::new())]),
        },
        _ => return None,
    })
}

fn complex(value: &MirValue) -> Option<Complex> {
    let MirValue::Record(fields) = value else {
        return None;
    };
    let (MirValue::Float(re), MirValue::Float(im)) = (fields.get("re")?, fields.get("im")?) else {
        return None;
    };
    Some(Complex::new(*re, *im))
}

fn record(value: Complex) -> MirValue {
    MirValue::Record(BTreeMap::from([
        ("re".into(), MirValue::Float(value.re)),
        ("im".into(), MirValue::Float(value.im)),
    ]))
}
