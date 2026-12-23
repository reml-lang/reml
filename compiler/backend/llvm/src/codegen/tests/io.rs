//! Tests I/O output, rejected inputs, and boundaries.
use super::*;

#[test]
fn io_reader_and_buffered_reader_bindings_share_nested_owners() {
    for value_type in ["Reader", "BufferedReader<Reader>"] {
        let (_codegen, mut builder) = test_builder();
        let original = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: "reader".into(),
            },
        };
        let copied = MirPattern {
            ty: None,
            kind: MirPatternKind::Var {
                name: "reader_copy".into(),
            },
        };
        let moved = bind_pattern_operand(
            &original,
            "%reader".into(),
            "ptr".into(),
            Some(value_type),
            false,
            &mut builder,
        );
        let retained = bind_pattern_operand(
            &copied,
            "%reader".into(),
            "ptr".into(),
            Some(value_type),
            true,
            &mut builder,
        );
        let released = emit_current_scope_managed_releases(None, &mut builder);

        assert!(!format!("{moved:?}").contains("inc_ref"), "{value_type}");
        assert_eq!(
            format!("{retained:?}").matches("inc_ref").count(),
            1,
            "{value_type}"
        );
        // A Reader is registered with the continuation cleanup, so its scope exit releases each
        // owner slot through the runtime; a BufferedReader still drops its owners directly.
        let released = format!("{released:?}");
        let release_symbol = if value_type == "Reader" {
            "@reml_effect_release_owner_slot_v1"
        } else {
            "@dec_ref"
        };
        assert_eq!(released.matches(release_symbol).count(), 2, "{value_type}");
    }
}

#[test]
fn stream_operations_borrow_continuation_arguments() {
    for symbol in [
        "reml_std_parse_stream_resume",
        "reml_std_parse_stream_finish",
        "reml_std_parse_stream_status",
    ] {
        assert!(is_borrowed_parse_stream_continuation_argument(
            symbol,
            0,
            Some("Continuation<Int>"),
        ));
    }
    assert!(!is_borrowed_parse_stream_continuation_argument(
        "consume_elsewhere",
        0,
        Some("Continuation<Int>"),
    ));
}

#[test]
fn io_option_constructor_tags_match_contracts_independently_of_user_adts() {
    use reml_contracts::stdlib::v3::{io_catalog_contract, SurfaceDeclaration};
    let contract = io_catalog_contract();
    let mut names = BTreeSet::from(["Aardvark".to_string(), "Zebra".to_string()]);
    for surface in &contract.surfaces {
        if surface.canonical_path.starts_with("BomHandling::")
            || surface
                .canonical_path
                .starts_with("InvalidSequenceStrategy::")
        {
            names.insert(surface.canonical_path.clone());
        }
    }
    let registry = super::super::assign_ctor_tags(&names);
    for name in names.iter().filter(|name| name.contains("::")) {
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| &surface.canonical_path == name)
            .unwrap();
        let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
            panic!("constructorが必要")
        };
        assert_eq!(
            registry.tag_for(name),
            declaration.explicit_tag.map(|tag| tag as i32)
        );
    }
    assert_eq!(
        super::super::standard_enum_ctor_tag("std.io.BomHandling", "Require"),
        Some(1)
    );
    assert_eq!(
        super::super::standard_enum_ctor_tag("InvalidSequenceStrategy", "Unknown"),
        None
    );
}

#[test]
fn io_stream_lowers_to_the_static_witness_callback_abi() {
    let cases = [
        (
            BuiltinCallKind::IoStreamFlush,
            vec![
                (1, "LocalWriter", "writer"),
                (2, "(LocalWriter) -> Result<Unit, IoError>", "flush"),
            ],
            "@reml_std_io_stream_flush_v1",
        ),
        (
            BuiltinCallKind::IoStreamRead,
            vec![
                (1, "LocalReader", "reader"),
                (2, "Int", "size"),
                (
                    3,
                    "(LocalReader, &write Buffer<UInt8>) -> Result<Int, IoError>",
                    "read",
                ),
            ],
            "@reml_std_io_stream_read_v2",
        ),
        (
            BuiltinCallKind::IoStreamReadExact,
            vec![
                (1, "LocalReader", "reader"),
                (2, "Int", "size"),
                (
                    3,
                    "(LocalReader, Int) -> Result<Bytes, IoError>",
                    "read_exact",
                ),
            ],
            "@reml_std_io_stream_read_exact_v1",
        ),
        (
            BuiltinCallKind::IoStreamWrite,
            vec![
                (1, "LocalWriter", "writer"),
                (2, "Bytes", "bytes"),
                (3, "(LocalWriter, Bytes) -> Result<Int, IoError>", "write"),
            ],
            "@reml_std_io_stream_write_v1",
        ),
        (
            BuiltinCallKind::IoStreamWriteAll,
            vec![
                (1, "LocalWriter", "writer"),
                (2, "Bytes", "bytes"),
                (3, "(LocalWriter, Bytes) -> Result<Int, IoError>", "write"),
            ],
            "@reml_std_io_stream_write_all_v1",
        ),
    ];
    for (kind, values, symbol) in cases {
        let (_codegen, mut builder) = test_builder();
        let values = values
            .into_iter()
            .map(|(id, ty, summary)| MirExpr {
                id,
                span: None,
                ty: ty.into(),
                std_api_id: None,
                runtime_call_id: None,
                kind: MirExprKind::Identifier {
                    summary: summary.into(),
                },
            })
            .collect::<Vec<_>>();
        let expr_map = values
            .iter()
            .map(|expr| (expr.id, expr))
            .collect::<HashMap<_, _>>();
        let args = values.iter().map(|expr| expr.id).collect::<Vec<_>>();
        let emitted = emit_builtin_call(kind, &args, &expr_map, &mut builder)
            .expect("std.io.stream custom lowering");
        let rendered = format!("{:?}", emitted.instrs);
        assert!(rendered.contains(symbol), "{kind:?}: {rendered}");
        assert!(
            rendered.contains(&format!("callee: \"{symbol}\"")),
            "{kind:?}: {rendered}"
        );
    }
}

#[test]
fn println_resolves_by_typed_id_regardless_of_source_spelling() {
    let callee = MirExpr {
        id: 0,
        span: None,
        ty: "(Str)->Result<Unit,IoError>".to_string(),
        std_api_id: Some(StdApiId::from_canonical_path("std.io.println")),
        runtime_call_id: None,
        kind: MirExprKind::Identifier {
            summary: "source-spelling-is-not-a-route".to_string(),
        },
    };
    let expr_map = HashMap::from([(callee.id, &callee)]);
    assert_eq!(resolve_builtin_call_kind(callee.id, &expr_map), None);
    assert_eq!(
        callee
            .std_api_id
            .and_then(builtin_api_routes::resolve_direct_symbol),
        Some("reml_std_io_println")
    );
}
