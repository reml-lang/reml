use super::*;

#[test]
fn canonical_type_parentheses_preserve_arrow_parameters_and_union_scope() {
    use crate::parser::ParserDriver;

    for (input, expected) in [
        ("(int)", "int"),
        ("(int,)", "(int,)"),
        ("(count: int)", "(count: int,)"),
        ("(int, bool) -> string", "fn(int, bool) -> string"),
        ("((int, bool)) -> string", "fn((int, bool)) -> string"),
        ("((int,)) -> string", "fn((int,)) -> string"),
        ("() -> int", "fn() -> int"),
        ("(()) -> int", "fn(()) -> int"),
        ("int -> (bool -> string)", "fn(int) -> fn(bool) -> string"),
        ("int -> bool | string", "fn(int) -> bool | string"),
        ("int | bool -> string", "int | (fn(bool) -> string)"),
        ("(int -> bool) | string", "(fn(int) -> bool) | string"),
        ("(int | bool) -> string", "fn(int | bool) -> string"),
        ("&(int | bool)", "&(int | bool)"),
    ] {
        let parse = |annotation: &str| {
            let result = ParserDriver::parse(&format!("fn sample(value: {annotation}) = value"));
            assert!(
                result.diagnostics.is_empty(),
                "{annotation}: {:?}",
                result.diagnostics
            );
            result.value.unwrap().functions[0].params[0]
                .type_annotation
                .as_ref()
                .unwrap()
                .render()
        };
        assert_eq!(parse(input), expected);
        assert_eq!(parse(expected), expected);
    }
}

#[test]
fn published_type_annotations_keep_their_original_parentheses_meaning() {
    use crate::parser::ParserDriver;

    let source = "fn exported(value: (int)) -> (int) = value";
    for (syntax, expected) in [
        (TypeSyntaxVersion::LegacyTuple, "(int,)"),
        (TypeSyntaxVersion::Grouped, "int"),
    ] {
        let result = ParserDriver::parse_with_type_syntax(source, syntax);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        let module = result.value.unwrap();
        let function = &module.functions[0];
        assert_eq!(
            function.params[0]
                .type_annotation
                .as_ref()
                .unwrap()
                .render(),
            expected
        );
        assert_eq!(function.ret_type.as_ref().unwrap().render(), expected);
    }
}
