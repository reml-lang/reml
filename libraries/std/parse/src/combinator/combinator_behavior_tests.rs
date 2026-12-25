//! Tests expressions, metadata, scoped whitespace, and profile output with explicit expected values.
use super::*;

fn tag(expected: &'static str) -> Parser<&'static str> {
    Parser::new(move |state| {
        let input = state.input().clone();
        if input.remaining().starts_with(expected) {
            let rest = input.advance(expected.len());
            Reply::Ok {
                value: expected,
                span: input.span_to(&rest),
                consumed: true,
                committed: false,
                rest,
            }
        } else {
            Reply::Err {
                error: ParseError::new("tag", input.position()),
                consumed: false,
                committed: false,
            }
        }
    })
}

fn digit() -> Parser<String> {
    Parser::new(|state| {
        let input = state.input().clone();
        match input.remaining().chars().next() {
            Some(ch) if ch.is_ascii_digit() => {
                let rest = input.advance(1);
                Reply::Ok {
                    value: ch.to_string(),
                    span: input.span_to(&rest),
                    consumed: true,
                    committed: false,
                    rest,
                }
            }
            _ => Reply::Err {
                error: ParseError::new("digit", input.position()),
                consumed: false,
                committed: false,
            },
        }
    })
}

fn infix(op: &'static str) -> Parser<BinaryOp<String>> {
    tag(op).map(move |_| Arc::new(move |a, b| format!("({a}{op}{b})")) as BinaryOp<String>)
}

#[test]
fn expression_builder_applies_every_fixity_and_right_associative_ternary() {
    let unary = |op: &'static str, prefix: bool| {
        tag(op).map(move |_| {
            Arc::new(move |a| {
                if prefix {
                    format!("({op}{a})")
                } else {
                    format!("({a}{op})")
                }
            }) as Arc<dyn Fn(String) -> String + Send + Sync>
        })
    };
    let levels = vec![
        ExprOpLevel {
            prefix: vec![unary("-", true)],
            postfix: vec![unary("!", false)],
            ..ExprOpLevel::default()
        },
        ExprOpLevel {
            infixr: vec![infix("^")],
            ..ExprOpLevel::default()
        },
        ExprOpLevel {
            infixl: vec![infix("+")],
            ..ExprOpLevel::default()
        },
        ExprOpLevel {
            infixn: vec![infix("<")],
            ..ExprOpLevel::default()
        },
        ExprOpLevel {
            ternary: vec![TernaryOp {
                head: tag("?").map(|_| ()),
                mid: tag(":").map(|_| ()),
                build: Arc::new(|a, b, c| format!("[{a}?{b}:{c}]")),
            }],
            ..ExprOpLevel::default()
        },
    ];
    let parser = expr_builder(digit(), levels, ExprBuilderConfig::default()).skip_r(eof());
    for (source, expected) in [
        ("1+2+3", "((1+2)+3)"),
        ("1^2^3", "(1^(2^3))"),
        ("-1+2!", "((-1)+(2!))"),
        ("1+2^3<4", "((1+(2^3))<4)"),
        ("1?2:3?4:5", "[1?2:[3?4:5]]"),
        ("7", "7"),
    ] {
        let result = run_with_default(&parser, source);
        assert_eq!(result.value.as_deref(), Some(expected), "{source}");
    }
    for source in ["1<2<3", "1?2", "1+", ""] {
        let result = run_with_default(&parser, source);
        assert!(result.value.is_none(), "{source}");
        assert!(!result.guard_diagnostics().is_empty(), "{source}");
    }
}

#[test]
fn run_config_operator_table_changes_precedence() {
    let levels = vec![
        ExprOpLevel {
            infixl: vec![infix("+")],
            ..ExprOpLevel::default()
        },
        ExprOpLevel {
            infixr: vec![infix("^")],
            ..ExprOpLevel::default()
        },
    ];
    let parser = expr_builder(digit(), levels, ExprBuilderConfig::default());
    let with_table = |first: &str, second: &str| {
        RunConfig::default().with_extension("parse", |mut ext| {
            ext.insert(
                "operator_table".into(),
                serde_json::json!([{ "fixity": first }, { "fixity": second }]),
            );
            ext
        })
    };
    for (config, expected) in [
        (RunConfig::default(), "((1+2)^3)"),
        (with_table("infix_left", "infix_right"), "((1+2)^3)"),
        (with_table("infix_right", "infix_left"), "(1+(2^3))"),
    ] {
        let result = run(&parser, "1+2^3", &config);
        assert_eq!(result.value.as_deref(), Some(expected));
    }
}

#[test]
fn token_and_documentation_metadata_are_recorded_during_a_run() {
    let documented = with_doc(token("greeting", tag("hi")), "Says hello.");
    let id = documented.id();
    let mut state = ParseState::new("hi!", RunConfig::default());
    let Reply::Ok { value, rest, .. } = documented.parse(&mut state) else {
        panic!("token");
    };
    assert_eq!((value, rest.remaining()), ("hi", "!"));
    let meta = state.meta_registry().get(id).expect("registered metadata");
    assert_eq!(meta.doc.as_deref(), Some("Says hello."));
    let tokens = state.take_observed_tokens();
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].kind, "greeting");
    assert_eq!((tokens[0].span.start.byte, tokens[0].span.end.byte), (0, 2));
    assert!(state.observed_tokens().is_empty());

    let config = RunConfig::default().with_extension("parse", |mut ext| {
        ext.insert("cst".into(), Value::Bool(true));
        ext
    });
    let result = run_with_cst(&token("greeting", tag("hi")), "hi", &config);
    assert!(format!("{result:?}").contains("greeting"));
}

#[test]
fn scoped_whitespace_applies_only_inside_the_wrapped_parser() {
    let spaces = || tag(" ").many().map(|_| ());
    let words = || symbol(None, "a").then(symbol(None, "b")).map(|_| ());
    let force = AutoWhitespaceConfig {
        profile: Some(spaces()),
        layout: None,
        strategy: AutoWhitespaceStrategy::ForceProfile,
    };
    let bridge_off = AutoWhitespaceConfig {
        strategy: AutoWhitespaceStrategy::NoLexBridge,
        ..force.clone()
    };
    let prefer = AutoWhitespaceConfig {
        strategy: AutoWhitespaceStrategy::PreferRunConfig,
        ..force.clone()
    };
    for (parser, accepted) in [
        (words(), false),
        (words().with_space(spaces()), true),
        (auto_whitespace(words(), force), true),
        (auto_whitespace(words(), prefer), true),
        (auto_whitespace(words(), bridge_off), false),
    ] {
        let mut state = ParseState::new("a   b", RunConfig::default());
        let reply = parser.parse(&mut state);
        assert_eq!(matches!(reply, Reply::Ok { .. }), accepted, "{reply:?}");
        assert!(state.space().is_none());
    }
}

#[test]
fn profile_report_is_written_as_json() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("nested/profile.json");
    let config = RunConfig {
        profile: true,
        ..RunConfig::default()
    }
    .with_extension("parse", |mut ext| {
        ext.insert(
            "profile_output".into(),
            Value::String(path.display().to_string()),
        );
        ext
    });
    assert_eq!(run(&tag("a"), "a", &config).value, Some("a"));
    let report: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert!(report.is_object());
}
