use super::*;
#[test]
fn lambda_grammar_supports_canonical_bodies_and_type_boundaries() {
    for body in [
        "fn(x: int) = x * 2",
        "fn(x: int) { x * 2 }",
        "fn(x: int) -> int { x * 2 }",
        "fn() -> () {}",
        "fn() -> () = {}",
        "fn() -> Unit {}",
        "(x, y) => x + y",
        "(x,) => x",
        "((x, y)) => x + y",
        "() => { 1 }",
    ] {
        let source = format!("fn main() = {body}");
        let parsed = super::super::ParserDriver::parse(source.as_str());
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        assert!(matches!(
            parsed.value.unwrap().functions[0].body.kind,
            ExprKind::Lambda { .. }
        ));
    }
}

#[test]
fn unadopted_lambda_syntax_is_rejected() {
    for body in [
        "fn(x: int = 1) = x",
        "fn(x = 1) => x",
        "|x| x",
        "|| 1",
        "|x = 1| x",
        "|x: int, y: int| x + y",
        "|(x, y): (int, int)| x + y",
        "|x| -> int { x }",
        "|| -> int { 1 }",
        "fn(x: int): int = x",
        "(x = 1) => x",
        "(x: int = 1) => x",
        "x: int => x",
        "x -> int => x",
        "(x) -> => x",
        "(x: int)",
        "(x) -> int",
        "f(x) -> int => x",
        "{ f: (x) -> x + 1 }",
        "{ f: (x: int) -> int }",
        "match v with | x when (q) -> bool => q -> 1",
        "f(x) => x",
        "1 => 2",
        "x =>",
        "(a, b =>",
        "f(_)",
        "f(g: _)",
        "fn(label x: int) = x",
    ] {
        let source = format!("fn main() = {body}");
        let parsed = super::super::ParserDriver::parse(source.as_str());
        assert!(!parsed.diagnostics.is_empty(), "{source}");
    }
}

#[test]
fn retired_arrow_diagnostic_repairs_only_lambda_bodies() {
    let test_expression = r#"test_parser(p) { case "x" => 42 }"#;
    for body in ["x * 2", "{ x * 2 }"] {
        let source =
            format!("fn check(p) = {{ let f = fn(x: int) -> int => {body}; {test_expression} }}");
        let parsed = super::super::ParserDriver::parse(&source);
        assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
        let diagnostic = &parsed.diagnostics[0];
        assert_eq!(
            diagnostic.code.as_deref(),
            Some("language.lambda.arrow_retired")
        );
        let arrow = source.find("=>").unwrap();
        let span = super::super::Span::new(arrow as u32, (arrow + 2) as u32);
        assert_eq!(diagnostic.primary_span(), Some(span));
        assert_eq!(diagnostic.fixits.len(), 1);
        assert_eq!(diagnostic.fixits[0].span(), span);
        assert_eq!(diagnostic.fixits[0].text(), Some("="));
        let repaired = source.replacen("=>", "=", 1);
        let parsed = super::super::ParserDriver::parse(&repaired);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    }
}

/// 本体を最上位の関数に入れ、位置を除いた構文木を返す。
fn body_shape(body: &str) -> String {
    let source = format!("fn main() = {body}");
    let parsed = super::super::ParserDriver::parse(&source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{source}: {:?}",
        parsed.diagnostics
    );
    let tree = format!("{:?}", parsed.value.unwrap().functions[0].body);
    let mut parts = tree.split("Span { start: ");
    let first = parts.next().unwrap().to_owned();
    parts.fold(first, |shape, part| {
        shape + part.split_once('}').map_or("", |(_, rest)| rest)
    })
}

/// 診断に付いた書き換え案をすべて当てはめる。
fn apply_fixits(source: &str, diagnostics: &[crate::diagnostic::FrontendDiagnostic]) -> String {
    let mut edits: Vec<_> = diagnostics
        .iter()
        .flat_map(|diagnostic| &diagnostic.fixits)
        .map(|fixit| (fixit.span(), fixit.text().unwrap_or_default()))
        .collect();
    edits.sort_by_key(|(span, _)| std::cmp::Reverse((span.start, span.end)));
    let mut repaired = source.to_owned();
    for (span, text) in edits {
        repaired.replace_range(span.start as usize..span.end as usize, text);
    }
    repaired
}

#[test]
fn retired_bar_lambdas_are_repaired_to_arrow_lambdas() {
    for (arrow, bar) in [
        ("() => 7", "|| 7"),
        ("x => x + 1", "|x| x + 1"),
        ("(x) => x + 1", "|x| x + 1"),
        ("_ => 1", "|_| 1"),
        ("(a, b,) => a + b", "|a, b,| a + b"),
        ("((a, _), b) => a + b", "|(a, _), b| a + b"),
        ("((a, b)) => a + b", "|(a, b)| a + b"),
        ("(\n  a,\n  b\n) =>\n  a + b", "|a, b| a + b"),
        ("x => y => x + y", "|x| |y| x + y"),
        ("x => { x + 1 }", "|x| { x + 1 }"),
        ("x => x <= 0", "|x| x <= 0"),
        ("x => x >= 0 && x <= 9", "|x| x >= 0 && x <= 9"),
        ("a + x => x", "a + |x| x"),
        (
            "f(_ => 1, g: _ => 2, h: x => x)",
            "f(|_| 1, g: |_| 2, h: |x| x)",
        ),
        ("f(1) <| x => x", "f(1) <| |x| x"),
        ("xs |> map(x => x) |> sum()", "xs |> map(|x| x) |> sum()"),
        ("[for x in xs -> y => x + y]", "[for x in xs -> |y| x + y]"),
        (
            "match v with | x when (x) -> y => y | _ -> z => z",
            "match v with | x when x -> (|y| y) | _ -> (|z| z)",
        ),
    ] {
        // 構文の診断は一度に1件なので、縦棒がなくなるまで書き換え案を当てはめる。
        let mut repaired = format!("fn main() = {bar}");
        while repaired.contains('|') {
            let parsed = super::super::ParserDriver::parse(&repaired);
            let Some(diagnostic) = parsed.diagnostics.first() else {
                break;
            };
            assert_eq!(
                diagnostic.code.as_deref(),
                Some("language.lambda.bar_retired"),
                "{repaired}"
            );
            repaired = apply_fixits(&repaired, &parsed.diagnostics);
        }
        let repaired = repaired.strip_prefix("fn main() = ").unwrap();
        assert_ne!(repaired, bar);
        assert_eq!(body_shape(arrow), body_shape(repaired), "{repaired}");
    }
}

#[test]
fn bar_diagnostic_names_the_form_for_the_parameters() {
    for (body, message, repaired) in [
        ("|| 7", RETIRED_BAR_LAMBDA_EMPTY, "() => 7"),
        ("|x| x", RETIRED_BAR_LAMBDA_NAME, "x => x"),
        ("|_| 1", RETIRED_BAR_LAMBDA_NAME, "_ => 1"),
        ("|a, b| a", RETIRED_BAR_LAMBDA_LIST, "(a, b) => a"),
        ("|(a, b)| a", RETIRED_BAR_LAMBDA_LIST, "((a, b)) => a"),
    ] {
        let source = format!("fn main() = {body}");
        let parsed = super::super::ParserDriver::parse(&source);
        assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
        assert_eq!(parsed.diagnostics[0].message, message);
        assert_eq!(
            apply_fixits(&source, &parsed.diagnostics),
            format!("fn main() = {repaired}")
        );
        // 診断の後も、本体を構文木に残す。
        assert!(matches!(
            parsed.value.unwrap().functions[0].body.kind,
            ExprKind::Lambda { .. }
        ));
    }
}

#[test]
fn typed_arrow_lambdas_match_their_fn_forms() {
    for (arrow, func) in [
        ("(x: int) => x", "fn(x: int) = x"),
        ("(x) -> int => x", "fn(x) -> int = x"),
        ("(x: int) -> int => x + 1", "fn(x: int) -> int = x + 1"),
        ("() -> int => 7", "fn() -> int = 7"),
        ("() -> () => {}", "fn() -> () = {}"),
        ("(x: int) -> int => { x }", "fn(x: int) -> int { x }"),
        ("((a, b): (int, int)) => a", "fn((a, b): (int, int)) = a"),
        (
            "(f: fn(int) -> int) -> fn(int) -> int => f",
            "fn(f: fn(int) -> int) -> fn(int) -> int = f",
        ),
        (
            "(x: int) -> Result<int, List<string>> => g(x)",
            "fn(x: int) -> Result<int, List<string>> = g(x)",
        ),
        (
            "(x: int) -> { a: int, b: string } => g(x)",
            "fn(x: int) -> { a: int, b: string } = g(x)",
        ),
        (
            "(x: int) -> (int, int) => (x, x)",
            "fn(x: int) -> (int, int) = (x, x)",
        ),
        (
            "(x: int) -> [int; 3] => g(x)",
            "fn(x: int) -> [int; 3] = g(x)",
        ),
        (
            "(\n  x: int\n) -> Result<\n  int,\n  string\n> =>\n  g(x)",
            "fn(x: int) -> Result<int, string> = g(x)",
        ),
        (
            "(x: int) -> int => (y: int) -> int => x + y",
            "fn(x: int) -> int = fn(y: int) -> int = x + y",
        ),
        ("x => (y: int) -> int => x", "x => (fn(y: int) -> int = x)"),
        (
            "f((x: int) -> int => x, g: (y) -> int => y)",
            "f(fn(x: int) -> int = x, g: fn(y) -> int = y)",
        ),
        (
            "xs |> map((x: int) -> int => x) |> sum()",
            "xs |> map(fn(x: int) -> int = x) |> sum()",
        ),
        (
            "f(1) <| (x: int) -> int => x",
            "f(1) <| fn(x: int) -> int = x",
        ),
        (
            "{ a: (x: int) -> int => x, b: 1 }",
            "{ a: fn(x: int) -> int = x, b: 1 }",
        ),
        ("{ a: x => x, b: 1 }", "{ a: (fn(x) = x), b: 1 }"),
        ("(x) -> int -> int => g(x)", "fn(x) -> int -> int = g(x)"),
        (
            "match v with | (p) -> (x) -> int => x",
            "match v with | (p) -> fn(x) -> int = x",
        ),
        (
            "[(x: int) -> int => x, (y) -> int => y]",
            "[fn(x: int) -> int = x, fn(y) -> int = y]",
        ),
        // アームの本体
        (
            "match v with | A -> (x) -> int => x | B -> g",
            "match v with | A -> (fn(x) -> int = x) | B -> g",
        ),
        (
            "match v with\n  | (x) -> y => y\n  | z -> (q) -> int => q",
            "match v with\n  | (x) -> (y => y)\n  | z -> fn(q) -> int = q",
        ),
        // ガード: 最初の `->` はアームの区切り
        (
            "match v with | x when (x) -> y => y",
            "match v with | x when x -> (y => y)",
        ),
        (
            "match v with | x when (ok) -> y => y | z -> z",
            "match v with | x when ok -> (y => y) | z -> z",
        ),
        (
            "match v with | x when f(x) -> (y) -> int => y | z -> z",
            "match v with | x when f(x) -> (fn(y) -> int = y) | z -> z",
        ),
        (
            "match v with | x when any((q) -> bool => q) -> y => y | z -> z",
            "match v with | x when any(fn(q) -> bool = q) -> (y => y) | z -> z",
        ),
        (
            "match v with | x when (a) && (b) -> (c) -> int => c",
            "match v with | x when a && b -> (fn(c) -> int = c)",
        ),
        (
            "match v with | x when { let g = (q) -> bool => q; g(x) } -> 1",
            "match v with | x when { let g = fn(q) -> bool = q; g(x) } -> 1",
        ),
        // 生成節: 最初の `->` は値の区切り
        ("[for x in (xs) -> y => y]", "[for x in xs -> (y => y)]"),
        (
            "[for x in f(xs) -> (y) -> int => y]",
            "[for x in f(xs) -> fn(y) -> int = y]",
        ),
        (
            "[for x in map((q) -> int => q) -> x]",
            "[for x in map(fn(q) -> int = q) -> x]",
        ),
        (
            "[when (c) then (x) -> int => x]",
            "[when c then fn(x) -> int = x]",
        ),
        (
            "{ for x in (xs) do g(x); let h = (y) -> int => y; h }",
            "{ for x in xs do g(x); let h = fn(y) -> int = y; h }",
        ),
        (
            "{ for x in (xs) { g(x) }; (y) -> int => y }",
            "{ for x in xs { g(x) }; fn(y) -> int = y }",
        ),
        (
            "if (a) then (x) -> int => x else (y) -> int => y",
            "if a then (fn(x) -> int = x) else (fn(y) -> int = y)",
        ),
    ] {
        // `arrow` は引数が2個以上の `=>` 形式の印で、`fn` 形式には付かない。
        let shape = |body| body_shape(body).replace("arrow: true", "arrow: false");
        assert_eq!(shape(arrow), shape(func), "{arrow}");
    }
}

#[test]
fn match_arms_and_or_patterns_are_not_bar_lambdas() {
    for body in [
        "match v with | A | B -> 1 | x -> x",
        "match v with | A -> a || b | _ -> c",
        "match v with\n  | x -> x\n  | y -> y",
    ] {
        body_shape(body);
    }
}

#[test]
fn arrow_must_follow_parameters_on_the_same_line() {
    for body in [
        "x\n  => x",
        "(a, b)\n  => a",
        "f(x\n  => x)",
        "(x)\n  -> int => x",
        "(x) -> int\n  => x",
    ] {
        let source = format!("fn main() = {body}\nfn next() = 1");
        let parsed = super::super::ParserDriver::parse(&source);
        assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
        assert_eq!(parsed.diagnostics[0].message, ARROW_LINE_BREAK);
        let arrow = source.find("=>").unwrap() as u32;
        assert_eq!(
            parsed.diagnostics[0].primary_span(),
            Some(super::super::Span::new(arrow, arrow + 2))
        );
        // 引数の後を読み続け、次の宣言も構文木に残す。
        assert_eq!(parsed.value.unwrap().functions.len(), 2);
    }
}
