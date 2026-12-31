//! Tests math route outputs, rejected inputs, and boundaries.
use super::*;

#[test]
fn twenty_portable_math_values_resolve_to_generated_custom_hooks() {
    for (path, expected) in [
        ("std.math.abs", BuiltinCallKind::MathAbs),
        (
            "base.intrinsics.checked.add",
            BuiltinCallKind::MathCheckedAdd,
        ),
        (
            "base.intrinsics.checked.div",
            BuiltinCallKind::MathCheckedDiv,
        ),
        (
            "base.intrinsics.checked.mul",
            BuiltinCallKind::MathCheckedMul,
        ),
        (
            "base.intrinsics.checked.sub",
            BuiltinCallKind::MathCheckedSub,
        ),
        (
            "base.intrinsics.convert.round_into",
            BuiltinCallKind::MathRoundInto,
        ),
        (
            "base.intrinsics.convert.try_into",
            BuiltinCallKind::MathTryInto,
        ),
        ("std.math.cos", BuiltinCallKind::MathCos),
        ("std.math.exp", BuiltinCallKind::MathExp),
        ("std.math.log", BuiltinCallKind::MathLog),
        ("std.math.max", BuiltinCallKind::MathMax),
        ("std.math.min", BuiltinCallKind::MathMin),
        ("std.math.pow", BuiltinCallKind::MathPow),
        (
            "base.intrinsics.saturating.add",
            BuiltinCallKind::MathSaturatingAdd,
        ),
        (
            "base.intrinsics.saturating.sub",
            BuiltinCallKind::MathSaturatingSub,
        ),
        ("std.math.sign", BuiltinCallKind::MathSign),
        ("std.math.sin", BuiltinCallKind::MathSin),
        ("std.math.sqrt", BuiltinCallKind::MathSqrt),
        ("std.math.tan", BuiltinCallKind::MathTan),
        (
            "base.intrinsics.wrapping.add",
            BuiltinCallKind::MathWrappingAdd,
        ),
    ] {
        assert_eq!(resolve(StdApiId::from_canonical_path(path)), Some(expected));
    }
}
