use super::*;

pub(super) fn contract() -> StdlibContractV3 {
    let spec = "libraries/std/math/reference.md";
    let mut surfaces = vec![
        record(
            "math",
            spec,
            crate::float_math::complex::TYPE_NAME,
            vec![
                field("re", named("Float"), 0),
                field("im", named("Float"), 1),
            ],
        ),
        opaque("math", spec, "Histogram", &[]),
        record(
            "math",
            spec,
            "HistogramBucket",
            vec![
                field("label", named("Str"), 0),
                field("min", named("Float"), 1),
                field("max", named("Float"), 2),
            ],
        ),
        record(
            "math",
            spec,
            "HistogramBucketState",
            vec![
                field("bucket", named("HistogramBucket"), 0),
                field("count", named("UInt"), 1),
                field("sum", option(named("Float")), 2),
            ],
        ),
        record(
            "math",
            spec,
            "LinearModel",
            vec![
                field("slope", named("Float"), 0),
                field("intercept", named("Float"), 1),
                field("r_squared", named("Float"), 2),
            ],
        ),
        record(
            "math",
            spec,
            "StatisticsError",
            vec![
                field("kind", named("StatisticsErrorKind"), 0),
                field("message", named("Str"), 1),
            ],
        ),
    ];
    surfaces.extend(sum_canonical(
        "math",
        spec,
        "StatisticsErrorKind",
        &[
            "InsufficientData",
            "InvalidParameter",
            "NumericalInstability",
            "NonFiniteInput",
            "LengthMismatch",
            "ZeroVariance",
        ],
    ));
    surfaces.extend(sum_canonical(
        "math",
        spec,
        "ArithmeticError",
        &[
            "DivisionByZero",
            "Overflow",
            "NegativeExponent",
            "InvalidShiftCount",
        ],
    ));
    surfaces.extend(sum_canonical(
        "math",
        spec,
        "ClampError",
        &["ReversedBounds", "NaNBound"],
    ));
    surfaces.extend(sum_canonical(
        "math",
        spec,
        "NumericConversionError",
        &["NonFinite", "OutOfRange", "Inexact"],
    ));
    surfaces.extend(sum_canonical(
        "math",
        spec,
        "RoundingMode",
        &[
            "NearestEven",
            "HalfAwayFromZero",
            "TowardZero",
            "Floor",
            "Ceiling",
        ],
    ));
    surfaces.extend(sum_canonical(
        "math",
        spec,
        "DomainError",
        &["NonPositiveValue", "InvalidBase", "NonFinite"],
    ));
    finalize(surfaces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_and_linear_model_have_stable_public_shapes() {
        let contract = contract();
        let find_type = |name: &str| {
            contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == name)
                .expect("math type surface")
        };
        assert!(matches!(
            &find_type("Histogram").declaration,
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Opaque { .. },
                ..
            })
        ));
        for (name, expected_fields) in [
            ("HistogramBucket", vec!["label", "min", "max"]),
            ("HistogramBucketState", vec!["bucket", "count", "sum"]),
            ("LinearModel", vec!["slope", "intercept", "r_squared"]),
        ] {
            let SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Record { fields },
                ..
            }) = &find_type(name).declaration
            else {
                panic!("{name} must be a record");
            };
            assert_eq!(
                fields
                    .iter()
                    .map(|field| field.name.as_str())
                    .collect::<Vec<_>>(),
                expected_fields
            );
        }
    }

    #[test]
    fn statistics_error_has_stable_public_shape_and_canonical_kind_tags() {
        let contract = contract();
        let error = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "StatisticsError")
            .expect("StatisticsError type surface");
        let SurfaceDeclaration::Type(TypeDeclaration {
            declaration: TypeDeclarationKind::Record { fields },
            ..
        }) = &error.declaration
        else {
            panic!("StatisticsError must be a record");
        };
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].name, "kind");
        assert!(matches!(
            &fields[0].ty,
            TypeExpr::Named { path, arguments } if path == "StatisticsErrorKind" && arguments.is_empty()
        ));
        assert_eq!(fields[1].name, "message");
        assert!(matches!(
            &fields[1].ty,
            TypeExpr::Named { path, arguments } if path == "Str" && arguments.is_empty()
        ));

        let expected = [
            ("StatisticsErrorKind::InsufficientData", 0),
            ("StatisticsErrorKind::InvalidParameter", 1),
            ("StatisticsErrorKind::NumericalInstability", 2),
            ("StatisticsErrorKind::NonFiniteInput", 3),
            ("StatisticsErrorKind::LengthMismatch", 4),
            ("StatisticsErrorKind::ZeroVariance", 5),
        ];
        for (path, tag) in expected {
            let constructor = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == path)
                .expect("StatisticsErrorKind constructor");
            let SurfaceDeclaration::Constructor(declaration) = &constructor.declaration else {
                panic!("{path} must be a constructor");
            };
            assert_eq!(declaration.explicit_tag, Some(tag));
            assert!(declaration.parameters.is_empty());
        }
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| {
                    surface.category == StdlibCategory::Constructor
                        && surface.canonical_path.starts_with("StatisticsErrorKind")
                })
                .count(),
            expected.len()
        );
    }

    #[test]
    fn portable_scalar_math_has_stable_constructor_tags() {
        let contract = contract();
        let expected = [
            (
                "ArithmeticError",
                vec![
                    "DivisionByZero",
                    "Overflow",
                    "NegativeExponent",
                    "InvalidShiftCount",
                ],
            ),
            ("ClampError", vec!["ReversedBounds", "NaNBound"]),
            (
                "NumericConversionError",
                vec!["NonFinite", "OutOfRange", "Inexact"],
            ),
            (
                "RoundingMode",
                vec![
                    "NearestEven",
                    "HalfAwayFromZero",
                    "TowardZero",
                    "Floor",
                    "Ceiling",
                ],
            ),
            (
                "DomainError",
                vec!["NonPositiveValue", "InvalidBase", "NonFinite"],
            ),
        ];
        for (owner, variants) in expected {
            let ty = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == owner)
                .expect("portable math type");
            let SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Sum { constructors },
                ..
            }) = &ty.declaration
            else {
                panic!("{owner} must be a sum");
            };
            assert_eq!(constructors.len(), variants.len());
            for (tag, variant) in variants.iter().enumerate() {
                let path = format!("{owner}::{variant}");
                let constructor = contract
                    .surfaces
                    .iter()
                    .find(|surface| surface.canonical_path == path)
                    .expect("portable math constructor");
                let SurfaceDeclaration::Constructor(declaration) = &constructor.declaration else {
                    panic!("{path} must be a constructor");
                };
                assert_eq!(declaration.explicit_tag, Some(tag as u32));
                assert!(declaration.parameters.is_empty());
            }
        }
    }
}
