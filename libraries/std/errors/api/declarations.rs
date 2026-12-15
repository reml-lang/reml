use super::*;

pub(super) fn contract() -> StdlibContractV3 {
    let spec = "libraries/std/errors/reference.md";
    let string = || named("Str");
    let mut surfaces = vec![
        record(
            "errors",
            spec,
            "MemoryError",
            vec![
                field("kind", named("MemoryErrorKind"), 0),
                field("message", string(), 1),
                field("os_code", option(named("Int")), 2),
                field("stage", option(named("MemoryReleaseStage")), 3),
            ],
        ),
        record(
            "errors",
            spec,
            "UnsafeError",
            vec![
                field("kind", named("UnsafeErrorKind"), 0),
                field("message", string(), 1),
                field("location", option(named("CodeLocation")), 2),
            ],
        ),
        record(
            "errors",
            spec,
            "CodeLocation",
            vec![
                field("module_name", option(string()), 0),
                field("line", option(named("Int")), 1),
                field("column", option(named("Int")), 2),
            ],
        ),
        record(
            "errors",
            spec,
            "ValidationError",
            vec![field("code", string(), 0), field("message", string(), 1)],
        ),
    ];
    surfaces.extend(sum_canonical(
        "errors",
        spec,
        "MemoryErrorKind",
        &[
            "PermissionDenied",
            "InvalidArgument",
            "OutOfMemory",
            "AlignmentError",
            "AlreadyExists",
            "NotFound",
            "Unsupported",
            "PolicyViolation",
            "SystemFailure",
        ],
    ));
    surfaces.extend(sum_canonical(
        "errors",
        spec,
        "MemoryReleaseStage",
        &["CloseBacking", "Unmap"],
    ));
    surfaces.extend(sum_canonical(
        "errors",
        spec,
        "UnsafeErrorKind",
        &[
            "NullPointer",
            "OutOfBounds",
            "InvalidAlignment",
            "UseAfterFree",
            "DoubleFree",
            "MemoryLeak",
        ],
    ));
    finalize(surfaces)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_declarations_preserve_shared_shapes_and_closed_kinds() {
        let contract = contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 24);
        for owner in ["MemoryErrorKind", "MemoryReleaseStage", "UnsafeErrorKind"] {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.key.as_str() == format!("type:{owner}"))
                .expect("error kind type");
            assert!(matches!(
                &surface.declaration,
                SurfaceDeclaration::Type(TypeDeclaration {
                    declaration: TypeDeclarationKind::Sum { .. },
                    ..
                })
            ));
        }
    }
}
