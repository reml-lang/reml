use super::*;

pub(super) fn contract() -> StdlibContractV3 {
    let spec = "spec/values/values-and-types.md";
    let string = builtin(
        "prelude",
        spec,
        "Str",
        &[],
        "runtime/native/include/reml_runtime.h::reml_string_t",
    );
    let ordering_variants = ["Less", "Equal", "Greater"];
    let ordering_type = base(
        "prelude",
        spec,
        StdlibCategory::Type,
        "Ordering",
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: Vec::new(),
            declaration: TypeDeclarationKind::Sum {
                constructors: ordering_variants
                    .iter()
                    .map(|variant| {
                        SurfaceKey::from_category_path(
                            StdlibCategory::Constructor,
                            &format!("Ordering::{variant}"),
                        )
                    })
                    .collect(),
            },
        }),
    );
    let ordering_constructors = ordering_variants
        .into_iter()
        .enumerate()
        .map(|(tag, variant)| {
            base(
                "prelude",
                spec,
                StdlibCategory::Constructor,
                &format!("Ordering::{variant}"),
                SurfaceDeclaration::Constructor(ConstructorDeclaration {
                    owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, "Ordering"),
                    parameters: Vec::new(),
                    tag_policy: ConstructorTagPolicy::Explicit,
                    explicit_tag: Some(tag as u32),
                }),
            )
        });
    let mut surfaces = vec![
        builtin("prelude", spec, "Never", &[], "uninhabited"),
        builtin(
            "prelude",
            spec,
            "Option",
            &["T"],
            "runtime/native/src/intrinsics.c::reml_adt_t",
        ),
        builtin(
            "prelude",
            spec,
            "Range",
            &["T"],
            "runtime/native/include/reml_runtime.h::reml_tuple_t[start,end]",
        ),
        builtin(
            "prelude",
            spec,
            "RangeInclusive",
            &["T"],
            "runtime/native/include/reml_runtime.h::reml_tuple_t[start,end]",
        ),
        builtin(
            "prelude",
            spec,
            "Record",
            &[],
            "runtime/native/include/reml_runtime.h::reml_record_t[row]",
        ),
        builtin(
            "prelude",
            spec,
            "Result",
            &["T", "E"],
            "runtime/native/src/intrinsics.c::reml_adt_t",
        ),
        string,
        ordering_type,
        builtin(
            "prelude",
            spec,
            "Tuple",
            &[],
            "runtime/native/include/reml_runtime.h::reml_tuple_t[variadic]",
        ),
    ];
    surfaces.extend(ordering_constructors);
    finalize(surfaces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prelude_core_type_shapes_are_explicit() {
        let contract = contract();
        assert_eq!(contract.surfaces.len(), 12);
        let by_path = contract
            .surfaces
            .iter()
            .map(|surface| (surface.canonical_path.as_str(), surface))
            .collect::<std::collections::HashMap<_, _>>();

        for (path, arity, layout) in [
            ("Never", 0, "uninhabited"),
            ("Option", 1, "runtime/native/src/intrinsics.c::reml_adt_t"),
            (
                "Range",
                1,
                "runtime/native/include/reml_runtime.h::reml_tuple_t[start,end]",
            ),
            (
                "RangeInclusive",
                1,
                "runtime/native/include/reml_runtime.h::reml_tuple_t[start,end]",
            ),
            (
                "Record",
                0,
                "runtime/native/include/reml_runtime.h::reml_record_t[row]",
            ),
            ("Result", 2, "runtime/native/src/intrinsics.c::reml_adt_t"),
            (
                "Str",
                0,
                "runtime/native/include/reml_runtime.h::reml_string_t",
            ),
            (
                "Tuple",
                0,
                "runtime/native/include/reml_runtime.h::reml_tuple_t[variadic]",
            ),
        ] {
            let surface = by_path.get(path).expect("Prelude 型が存在すること");
            assert_eq!(
                surface.specification_owner,
                "spec/values/values-and-types.md"
            );
            let SurfaceDeclaration::Type(declaration) = &surface.declaration else {
                panic!("{path} は型宣言であること");
            };
            assert_eq!(declaration.type_parameters.len(), arity, "{path}");
            assert!(
                matches!(
                    &declaration.declaration,
                    TypeDeclarationKind::Builtin { runtime_layout } if runtime_layout == layout
                ),
                "{path} の builtin layout が一致すること"
            );
        }

        assert!(by_path
            .get("Str")
            .expect("Str が存在すること")
            .aliases
            .is_empty());
        assert!(!by_path.contains_key("String"));
        assert!(!by_path.contains_key("Text"));
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == StdlibCategory::Constructor)
                .count(),
            3
        );
        let ordering = by_path.get("Ordering").expect("Ordering が存在すること");
        assert!(matches!(
            &ordering.declaration,
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Sum { constructors },
                ..
            }) if constructors.len() == 3
        ));
    }
}
