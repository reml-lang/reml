use super::*;

#[derive(Clone, Copy)]
#[repr(i32)]
pub enum StreamStateTag {
    NeedMore,
    Complete,
    Failed,
    Cancelled,
    Backpressure,
}

#[derive(Clone, Copy)]
#[repr(i32)]
pub enum StreamAccessErrorTag {
    InvalidHandle,
    WrongGeneration,
    StaleContinuation,
    InputModeMismatch,
    InvalidArgument,
    InvalidState,
    CounterOutOfRange,
    ContinuationUnavailable,
    ContinuationAlreadyTaken,
}

impl StreamAccessErrorTag {
    pub fn from_operation_code(code: &str) -> Self {
        match code {
            "parse.stream.stale_continuation" => Self::StaleContinuation,
            "parse.stream.input_mode_mismatch" => Self::InputModeMismatch,
            "parse.stream.state_invalid" => Self::InvalidState,
            _ => Self::InvalidArgument,
        }
    }

    pub const fn constructor(self) -> &'static str {
        match self {
            Self::InvalidHandle => "StreamAccessError::InvalidHandle",
            Self::WrongGeneration => "StreamAccessError::WrongGeneration",
            Self::StaleContinuation => "StreamAccessError::StaleContinuation",
            Self::InputModeMismatch => "StreamAccessError::InputModeMismatch",
            Self::InvalidArgument => "StreamAccessError::InvalidArgument",
            Self::InvalidState => "StreamAccessError::InvalidState",
            Self::CounterOutOfRange => "StreamAccessError::CounterOutOfRange",
            Self::ContinuationUnavailable => "StreamAccessError::ContinuationUnavailable",
            Self::ContinuationAlreadyTaken => "StreamAccessError::ContinuationAlreadyTaken",
        }
    }
}

fn streaming_state_types(spec: &str) -> Vec<SurfaceCatalogEntry> {
    let parse_result = applied("ParseResult", vec![TypeExpr::variable("T")]);
    let states = [
        (
            "StreamState::NeedMore",
            Vec::new(),
            StreamStateTag::NeedMore,
        ),
        (
            "StreamState::Complete",
            vec![
                parse_result.clone(),
                TypeExpr::primitive(PrimitiveType::Bytes),
            ],
            StreamStateTag::Complete,
        ),
        (
            "StreamState::Failed",
            vec![parse_result],
            StreamStateTag::Failed,
        ),
        (
            "StreamState::Cancelled",
            Vec::new(),
            StreamStateTag::Cancelled,
        ),
        (
            "StreamState::Backpressure",
            Vec::new(),
            StreamStateTag::Backpressure,
        ),
    ]
    .map(|(name, payload, tag)| (name, payload, tag as u32));
    let access_errors = [
        (StreamAccessErrorTag::InvalidHandle, Vec::new()),
        (
            StreamAccessErrorTag::WrongGeneration,
            vec![named("Int"), named("Int")],
        ),
        (StreamAccessErrorTag::StaleContinuation, Vec::new()),
        (StreamAccessErrorTag::InputModeMismatch, Vec::new()),
        (StreamAccessErrorTag::InvalidArgument, Vec::new()),
        (StreamAccessErrorTag::InvalidState, Vec::new()),
        (StreamAccessErrorTag::CounterOutOfRange, Vec::new()),
        (StreamAccessErrorTag::ContinuationUnavailable, Vec::new()),
        (StreamAccessErrorTag::ContinuationAlreadyTaken, Vec::new()),
    ]
    .map(|(tag, payload)| (tag.constructor(), payload, tag as u32));

    [
        (
            "StreamState",
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            states.as_slice(),
        ),
        ("StreamAccessError", Vec::new(), access_errors.as_slice()),
    ]
    .into_iter()
    .flat_map(|(name, type_parameters, variants)| {
        let owner_type = SurfaceKey::from_category_path(StdlibCategory::Type, name);
        let sum = base(
            "parse",
            spec,
            StdlibCategory::Type,
            name,
            SurfaceDeclaration::Type(TypeDeclaration {
                type_parameters,
                declaration: TypeDeclarationKind::Sum {
                    constructors: variants
                        .iter()
                        .map(|(path, _, _)| {
                            SurfaceKey::from_category_path(StdlibCategory::Constructor, path)
                        })
                        .collect(),
                },
            }),
        );
        std::iter::once(sum).chain(variants.iter().map(move |(path, parameters, tag)| {
            base(
                "parse",
                spec,
                StdlibCategory::Constructor,
                path,
                SurfaceDeclaration::Constructor(ConstructorDeclaration {
                    owner_type: owner_type.clone(),
                    parameters: parameters.clone(),
                    tag_policy: ConstructorTagPolicy::Explicit,
                    explicit_tag: Some(*tag),
                }),
            )
        }))
    })
    .collect()
}

pub(super) fn contract() -> StdlibContractV3 {
    let spec = "libraries/std/parse/reference.md";
    let mut surfaces = [
        ("Continuation", &["T"][..]),
        ("CstNode", &[][..]),
        ("DemandHint", &[][..]),
        ("Feeder", &[][..]),
        ("IdentifierProfile", &[][..]),
        ("Input", &[][..]),
        ("LexProfile", &[][..]),
        ("LexerOutput", &[][..]),
        ("LexerSpec", &[][..]),
        ("OpBuilder", &[][..]),
        ("ParseError", &[][..]),
        ("ParseFixIt", &[][..]),
        ("ParseLimits", &[][..]),
        ("Parser", &["T"][..]),
        ("ParserId", &[][..]),
        ("PrecedenceBuilder", &["T"][..]),
        ("RecoveryMode", &[][..]),
        ("RecoveryProfile", &[][..]),
        ("RunConfig", &[][..]),
        ("RunConfigBuilder", &[][..]),
        ("StreamOutcome", &["T"][..]),
        ("StreamingConfig", &[][..]),
    ]
    .into_iter()
    .map(|(path, parameters)| opaque("parse", spec, path, parameters))
    .collect::<Vec<_>>();
    surfaces.extend(streaming_state_types(spec));
    // `Reply<T>` is a closed sum constructed only by the parser or provider. Its public
    // contract covers constructor identity and payload shape. The Rust hot-path layout stays internal.
    let reply_constructors = ["Reply::Ok", "Reply::Err"];
    surfaces.push(base(
        "parse",
        spec,
        StdlibCategory::Type,
        "Reply",
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            declaration: TypeDeclarationKind::Sum {
                constructors: reply_constructors
                    .iter()
                    .map(|path| SurfaceKey::from_category_path(StdlibCategory::Constructor, path))
                    .collect(),
            },
        }),
    ));
    for (path, parameters, tag) in [
        (
            "Reply::Ok",
            vec![
                TypeExpr::Variable { name: "T".into() },
                named("Input"),
                named("Span"),
                named("Bool"),
                named("Bool"),
            ],
            0,
        ),
        (
            "Reply::Err",
            vec![named("ParseError"), named("Bool"), named("Bool")],
            1,
        ),
    ] {
        surfaces.push(base(
            "parse",
            spec,
            StdlibCategory::Constructor,
            path,
            SurfaceDeclaration::Constructor(ConstructorDeclaration {
                owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, "Reply"),
                parameters,
                tag_policy: ConstructorTagPolicy::Explicit,
                explicit_tag: Some(tag),
            }),
        ));
    }
    // Parsers and recovery operations produce `Located<T>`, a read-only record with
    // `value`, `span`, and `synthetic` fields. Type semantics reject literal construction
    // while the contract preserves the public field shape and generic payload.
    surfaces.push(base(
        "parse",
        spec,
        StdlibCategory::Type,
        "Located",
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            declaration: TypeDeclarationKind::Record {
                fields: vec![
                    field("value", TypeExpr::Variable { name: "T".into() }, 2),
                    field("span", named("Span"), 0),
                    field("synthetic", named("Bool"), 1),
                ],
            },
        }),
    ));
    // The runtime returns `CstOutput` as a two-field record, and existing Reml code
    // reads `ast` and `cst` directly. The contract preserves that public shape.
    surfaces.push(base(
        "parse",
        spec,
        StdlibCategory::Type,
        "CstOutput",
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            declaration: TypeDeclarationKind::Record {
                fields: vec![
                    field("ast", TypeExpr::Variable { name: "T".into() }, 0),
                    field("cst", named("CstNode"), 1),
                ],
            },
        }),
    ));
    // Public `Span` fields use the runtime type `InputPosition`. The old spec's
    // `Position` alias is omitted. Both position and span are registered as
    // immutable structural values from the same contract owner.
    surfaces.push(record(
        "parse",
        spec,
        "InputPosition",
        vec![
            field("byte", named("Int"), 0),
            field("line", named("Int"), 1),
            field("column", named("Int"), 2),
        ],
    ));
    // Only `token_decode` produces the read-only `TypedToken<T>` aggregate. The result owns
    // the value and diagnostic, and the frontend rejects raw record literals for it.
    surfaces.push(base(
        "parse",
        spec,
        StdlibCategory::Type,
        "TypedToken",
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            declaration: TypeDeclarationKind::Record {
                fields: vec![
                    field("token", named("TokenView"), 1),
                    field("value", option(TypeExpr::Variable { name: "T".into() }), 2),
                    field("diagnostic", option(named("LexDiagnostic")), 0),
                ],
            },
        }),
    ));
    surfaces.push(record(
        "parse",
        spec,
        "Span",
        vec![
            field("start", named("InputPosition"), 0),
            field("end", named("InputPosition"), 1),
        ],
    ));
    // Existing public functions accept `LayoutProfile` directly and expose no factory.
    // The contract exposes its five fields as an immutable structural record and gives
    // the runtime decoder stable field indices.
    surfaces.push(record(
        "parse",
        spec,
        "LayoutProfile",
        vec![
            field("allow_mixed_tabs", named("Bool"), 0),
            field("dedent_token", named("Str"), 1),
            field("indent_token", named("Str"), 2),
            field("newline_token", named("Str"), 3),
            field("offside", named("Bool"), 4),
        ],
    ));
    surfaces.push(record(
        "parse",
        spec,
        "BinaryUInt",
        vec![
            field("bit_width", named("Int"), 0),
            field("bytes_be", named("Bytes"), 1),
        ],
    ));
    surfaces.push(record(
        "parse",
        spec,
        "CommentPair",
        vec![
            field("start", named("Str"), 0),
            field("end", named("Str"), 1),
            field("nested", named("Bool"), 2),
        ],
    ));
    surfaces.push(record(
        "parse",
        spec,
        "ConfigTriviaProfile",
        vec![
            field("line", applied("List", vec![named("Str")]), 0),
            field("block", applied("List", vec![named("CommentPair")]), 1),
            field("shebang", named("Bool"), 2),
            field("hash_inline", named("Bool"), 3),
            field("doc_comment", option(named("Str")), 4),
        ],
    ));
    surfaces.push(record(
        "parse",
        spec,
        "LexDiagnostic",
        vec![
            field("code", named("Str"), 0),
            field("message", named("Str"), 1),
        ],
    ));
    // Only runners produce the read-only `ParseResult<T>` aggregate.
    // Profiling uses an observation extension, separate from the five public fields and the native sidecar.
    surfaces.push(base(
        "parse",
        spec,
        StdlibCategory::Type,
        "ParseResult",
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            declaration: TypeDeclarationKind::Record {
                fields: vec![
                    field("value", option(TypeExpr::Variable { name: "T".into() }), 4),
                    field("span", option(named("Span")), 3),
                    field("diagnostics", applied("List", vec![named("Diagnostic")]), 0),
                    field("recovered", named("Bool"), 2),
                    field("legacy_error", option(named("ParseError")), 1),
                ],
            },
        }),
    ));
    // `run_partial` keeps the result and the opaque `Input` view under separate owners.
    surfaces.push(base(
        "parse",
        spec,
        StdlibCategory::Type,
        "ParseResultWithRest",
        SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            declaration: TypeDeclarationKind::Record {
                fields: vec![
                    field(
                        "result",
                        applied("ParseResult", vec![TypeExpr::Variable { name: "T".into() }]),
                        1,
                    ),
                    field("rest", option(named("Input")), 0),
                ],
            },
        }),
    ));
    // Only runners produce read-only projections of profile counters. Reml exposes
    // them as nonnegative `Int` values while Rust `u64` and `usize` stay internal.
    surfaces.push(record(
        "parse",
        spec,
        "ParserProfile",
        vec![
            field("packrat_hits", named("Int"), 3),
            field("packrat_misses", named("Int"), 4),
            field("backtracks", named("Int"), 0),
            field("recoveries", named("Int"), 5),
            field("left_recursion_guard_hits", named("Int"), 1),
            field("memo_entries", named("Int"), 2),
        ],
    ));
    surfaces.push(record(
        "parse",
        spec,
        "TokenView",
        vec![
            field("channel", named("Str"), 0),
            field("kind", option(named("Int")), 1),
            field("lexeme", named("Str"), 2),
            field("span", named("Span"), 3),
        ],
    ));
    surfaces.extend(sum_canonical(
        "parse",
        spec,
        "EmbeddedMode",
        &["ParallelSafe", "SequentialOnly", "Exclusive"],
    ));
    surfaces.push(opaque("parse", spec, "EmbeddedNode", &["T"]));
    finalize(surfaces)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record_fields<'a>(contract: &'a StdlibContractV3, path: &str) -> &'a [RecordField] {
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == path)
            .unwrap_or_else(|| panic!("{path} type surface"));
        let SurfaceDeclaration::Type(TypeDeclaration {
            declaration: TypeDeclarationKind::Record { fields },
            ..
        }) = &surface.declaration
        else {
            panic!("{path} must be a record")
        };
        fields
    }

    #[test]
    fn span_and_input_position_have_stable_readonly_public_shapes() {
        let contract = contract();
        let position = record_fields(&contract, "InputPosition");
        assert_eq!(
            position
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            [("byte", 0), ("line", 1), ("column", 2)]
        );
        assert!(position.iter().all(|field| matches!(
            &field.ty,
            TypeExpr::Named { path, arguments } if path == "Int" && arguments.is_empty()
        )));

        let span = record_fields(&contract, "Span");
        assert_eq!(
            span.iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            [("start", 0), ("end", 1)]
        );
        assert!(span.iter().all(|field| matches!(
            &field.ty,
            TypeExpr::Named { path, arguments }
                if path == "InputPosition" && arguments.is_empty()
        )));
        assert!(!contract
            .surfaces
            .iter()
            .any(|surface| surface.canonical_path == "Position"));
    }

    #[test]
    fn located_has_a_stable_generic_readonly_public_shape() {
        let contract = contract();
        let located = record_fields(&contract, "Located");
        assert_eq!(
            located
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            vec![("value", 2), ("span", 0), ("synthetic", 1)]
        );
        assert!(matches!(located[0].ty, TypeExpr::Variable { ref name } if name == "T"));
        assert!(matches!(located[1].ty, TypeExpr::Named { ref path, .. } if path == "Span"));
        assert!(matches!(located[2].ty, TypeExpr::Named { ref path, .. } if path == "Bool"));
    }

    #[test]
    fn parse_result_and_profile_have_stable_readonly_public_shapes() {
        let contract = contract();
        let result = record_fields(&contract, "ParseResult");
        assert_eq!(
            result
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            [
                ("value", 4),
                ("span", 3),
                ("diagnostics", 0),
                ("recovered", 2),
                ("legacy_error", 1),
            ]
        );
        let partial = record_fields(&contract, "ParseResultWithRest");
        assert_eq!(
            partial
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            [("result", 1), ("rest", 0)]
        );
        let profile = record_fields(&contract, "ParserProfile");
        assert_eq!(
            profile
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            [
                ("packrat_hits", 3),
                ("packrat_misses", 4),
                ("backtracks", 0),
                ("recoveries", 5),
                ("left_recursion_guard_hits", 1),
                ("memo_entries", 2),
            ]
        );
    }

    #[test]
    fn cst_output_has_a_stable_public_record_shape() {
        let contract = contract();
        let fields = record_fields(&contract, "CstOutput");
        assert_eq!(
            fields
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            [("ast", 0), ("cst", 1)]
        );
        assert!(matches!(
            &fields[0].ty,
            TypeExpr::Variable { name } if name == "T"
        ));
        assert!(matches!(
            &fields[1].ty,
            TypeExpr::Named { path, arguments } if path == "CstNode" && arguments.is_empty()
        ));
    }

    #[test]
    fn first_parse_types_preserve_records_and_constructor_identity() {
        let contract = contract();
        let comment = record_fields(&contract, "CommentPair");
        assert_eq!(
            comment
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            [("start", 0), ("end", 1), ("nested", 2)]
        );
        let trivia = record_fields(&contract, "ConfigTriviaProfile");
        assert_eq!(
            trivia
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            [
                ("line", 0),
                ("block", 1),
                ("shebang", 2),
                ("hash_inline", 3),
                ("doc_comment", 4),
            ]
        );

        let mode = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "EmbeddedMode")
            .expect("EmbeddedMode type");
        let SurfaceDeclaration::Type(TypeDeclaration {
            declaration: TypeDeclarationKind::Sum { constructors },
            ..
        }) = &mode.declaration
        else {
            panic!("EmbeddedMode must be a sum")
        };
        assert_eq!(
            constructors
                .iter()
                .map(SurfaceKey::as_str)
                .collect::<Vec<_>>(),
            [
                "constructor:EmbeddedMode::ParallelSafe",
                "constructor:EmbeddedMode::SequentialOnly",
                "constructor:EmbeddedMode::Exclusive",
            ]
        );
        for (variant, tag) in [("ParallelSafe", 0), ("SequentialOnly", 1), ("Exclusive", 2)] {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == format!("EmbeddedMode::{variant}"))
                .expect("canonical EmbeddedMode constructor");
            let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
                panic!("EmbeddedMode constructor declaration")
            };
            assert_eq!(declaration.explicit_tag, Some(tag));
            assert!(surface.aliases.is_empty());
        }
    }

    #[test]
    fn layout_profile_has_a_stable_immutable_public_record_shape() {
        let contract = contract();
        let fields = record_fields(&contract, "LayoutProfile");
        assert_eq!(
            fields
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            [
                ("allow_mixed_tabs", 0),
                ("dedent_token", 1),
                ("indent_token", 2),
                ("newline_token", 3),
                ("offside", 4),
            ]
        );
        assert!(matches!(
            &fields[0].ty,
            TypeExpr::Named { path, arguments } if path == "Bool" && arguments.is_empty()
        ));
        assert!(fields[1..4].iter().all(|field| matches!(
            &field.ty,
            TypeExpr::Named { path, arguments } if path == "Str" && arguments.is_empty()
        )));
        assert!(matches!(
            &fields[4].ty,
            TypeExpr::Named { path, arguments } if path == "Bool" && arguments.is_empty()
        ));
    }

    #[test]
    fn fourth_parse_group_preserves_reply_payload_and_token_record_shapes() {
        let contract = contract();
        for (variant, tag, arity) in [("Ok", 0, 5), ("Err", 1, 3)] {
            let surface = contract
                .surfaces
                .iter()
                .find(|surface| surface.canonical_path == format!("Reply::{variant}"))
                .expect("Reply constructor");
            let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
                panic!("Reply constructor declaration")
            };
            assert_eq!(declaration.explicit_tag, Some(tag));
            assert_eq!(declaration.parameters.len(), arity);
        }
        let ok = contract
            .surfaces
            .iter()
            .find(|surface| surface.canonical_path == "Reply::Ok")
            .expect("Reply::Ok");
        let SurfaceDeclaration::Constructor(ok) = &ok.declaration else {
            panic!("Reply::Ok constructor declaration")
        };
        assert!(matches!(ok.parameters[0], TypeExpr::Variable { ref name } if name == "T"));
        assert!(matches!(&ok.parameters[1], TypeExpr::Named { path, .. } if path == "Input"));
        assert!(matches!(&ok.parameters[2], TypeExpr::Named { path, .. } if path == "Span"));

        let token = record_fields(&contract, "TokenView");
        assert_eq!(
            token
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            [("channel", 0), ("kind", 1), ("lexeme", 2), ("span", 3)]
        );
        let typed = record_fields(&contract, "TypedToken");
        assert_eq!(
            typed
                .iter()
                .map(|field| (field.name.as_str(), field.layout_index))
                .collect::<Vec<_>>(),
            [("token", 1), ("value", 2), ("diagnostic", 0)]
        );
    }
}
