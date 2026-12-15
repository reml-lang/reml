//! Tests math route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn twenty_portable_math_values_resolve_to_generated_custom_hooks() {
    for (path, expected) in [
        ("std.math.abs", BuiltinCallKind::MathAbs),
        ("std.math.checked.add", BuiltinCallKind::MathCheckedAdd),
        ("std.math.checked.div", BuiltinCallKind::MathCheckedDiv),
        ("std.math.checked.mul", BuiltinCallKind::MathCheckedMul),
        ("std.math.checked.sub", BuiltinCallKind::MathCheckedSub),
        (
            "std.math.convert.round_into",
            BuiltinCallKind::MathRoundInto,
        ),
        ("std.math.convert.try_into", BuiltinCallKind::MathTryInto),
        ("std.math.cos", BuiltinCallKind::MathCos),
        ("std.math.exp", BuiltinCallKind::MathExp),
        ("std.math.log", BuiltinCallKind::MathLog),
        ("std.math.max", BuiltinCallKind::MathMax),
        ("std.math.min", BuiltinCallKind::MathMin),
        ("std.math.pow", BuiltinCallKind::MathPow),
        (
            "std.math.saturating.add",
            BuiltinCallKind::MathSaturatingAdd,
        ),
        (
            "std.math.saturating.sub",
            BuiltinCallKind::MathSaturatingSub,
        ),
        ("std.math.sign", BuiltinCallKind::MathSign),
        ("std.math.sin", BuiltinCallKind::MathSin),
        ("std.math.sqrt", BuiltinCallKind::MathSqrt),
        ("std.math.tan", BuiltinCallKind::MathTan),
        ("std.math.wrapping.add", BuiltinCallKind::MathWrappingAdd),
    ] {
        assert_eq!(resolve(StdApiId::from_canonical_path(path)), Some(expected));
    }
}
