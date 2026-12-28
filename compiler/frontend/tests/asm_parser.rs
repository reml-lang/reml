//! `asm` 式の構文解析を確かめる。

use reml_frontend::parser::ast::{
    AsmExpr, AsmOperandMode, DeclKind, Expr, ExprKind, Module, StmtKind,
};
use reml_frontend::parser::ParserDriver;

fn parse(source: &str) -> Module {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{source}\n{:?}",
        parsed.diagnostics
    );
    parsed.value.expect("module")
}

fn find_asm(expr: &Expr) -> &AsmExpr {
    match &expr.kind {
        ExprKind::Asm(asm) => asm,
        ExprKind::Unsafe { body } => find_asm(body),
        ExprKind::Unary { expr, .. } | ExprKind::AsCast { expr, .. } => find_asm(expr),
        ExprKind::IfElse { condition, .. } | ExprKind::While { condition, .. } => {
            find_asm(condition)
        }
        ExprKind::Match { target, .. } => find_asm(target),
        ExprKind::Binary { left, .. } => find_asm(left),
        ExprKind::Block { statements, .. } => match &statements[0].kind {
            StmtKind::Expr { expr } => find_asm(expr),
            StmtKind::Decl { decl } => match &decl.kind {
                DeclKind::Let { value, .. } | DeclKind::Var { value, .. } => find_asm(value),
                other => panic!("想定外の宣言: {other:?}"),
            },
            other => panic!("想定外の文: {other:?}"),
        },
        other => panic!("asm 式がない: {other:?}"),
    }
}

fn body_asm(body: &str) -> AsmExpr {
    let module = parse(&format!("fn f(x: i64) = {body}\n"));
    find_asm(&module.functions[0].body).clone()
}

#[test]
fn parses_every_part() {
    let asm = body_asm(
        r#"unsafe asm(
    x in x0, var r, k: const 2, cell: mem xs[1], sum: x + 1, slot: var xs[0] in x3,
    out: var mem xs[2], 4 in x16, var mem,
  )
    -> (q: i64, rest: u32 in w1)
    scratch(v: simd in v0, t: u64)
    clobbers(cc, x9)
    options(pure) {
    """
    ld1 {$v.16b}, $cell
    add $q, ${sum:x}, #$k
    """
  }"#,
    );
    let operands = asm
        .operands
        .iter()
        .map(|operand| {
            (
                operand.name.as_ref().map_or("", |name| name.name.as_str()),
                operand.mode,
                operand.register.as_ref().map(|name| name.name.as_str()),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        operands,
        [
            ("x", AsmOperandMode::Value, Some("x0")),
            ("r", AsmOperandMode::Var, None),
            ("k", AsmOperandMode::Const, None),
            ("cell", AsmOperandMode::Mem, None),
            ("sum", AsmOperandMode::Value, None),
            ("slot", AsmOperandMode::Var, Some("x3")),
            ("out", AsmOperandMode::VarMem, None),
            ("", AsmOperandMode::Value, Some("x16")),
            ("mem", AsmOperandMode::Var, None),
        ]
    );
    let registers = |items: &[reml_frontend::parser::ast::AsmRegister]| {
        items
            .iter()
            .map(|item| (item.name.name.clone(), item.register.is_some()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        registers(&asm.results),
        [("q".to_string(), false), ("rest".to_string(), true)]
    );
    assert_eq!(
        registers(&asm.scratch),
        [("v".to_string(), true), ("t".to_string(), false)]
    );
    assert_eq!(asm.clobbers.len(), 2);
    assert_eq!(asm.options.len(), 1);
    assert!(asm.template.text.contains("ld1 {$v.16b}, $cell"));
}

#[test]
fn template_span_covers_the_string() {
    let source = "fn f() = unsafe asm { \"nop\" }\n";
    let module = parse(source);
    let span = find_asm(&module.functions[0].body).template.span;
    assert_eq!(&source[span.start as usize..span.end as usize], "\"nop\"");
}

#[test]
fn accepts_every_string_form() {
    for (template, text) in [
        (r#""a\nb""#, "a\nb"),
        ("\"\"\"a\nb\"\"\"", "a\nb"),
        (r#"r"a\nb""#, r"a\nb"),
        (r#""ld1 {v0.16b}, [$x] $$""#, "ld1 {v0.16b}, [$x] $$"),
    ] {
        assert_eq!(
            body_asm(&format!("unsafe asm {{ {template} }}"))
                .template
                .text,
            text
        );
    }
}

#[test]
fn reads_asm_in_surrounding_syntax() {
    for body in [
        "if unsafe asm(x) -> (r: bool) { \"a\" } { 1 } else { 2 }",
        "{ while unsafe asm -> (r: bool) { \"a\" } { () } }",
        "match unsafe asm -> (r: i64) { \"a\" } with | 0 -> 1 | _ -> 2",
        "(unsafe asm -> (r: i64) { \"a\" }) + 1",
        "unsafe asm -> (r: i64) { \"a\" } + 1",
        "{ let (a, b) = unsafe asm -> (a1: i64, b1: i64) { \"a\" }\n  let g = y => y + 1\n  g(a) + b }",
        "unsafe { asm { \"a\" } }",
        "{ unsafe asm\n    (x)\n    options(nomem)\n  { \"a\" }\n  x }",
    ] {
        body_asm(body);
    }
}

#[test]
fn reads_asm_in_a_match_guard() {
    parse(
        "fn f(x: i64) = match x with | y when unsafe asm(y) -> (r: bool) { \"a\" } -> y | _ -> 0\n",
    );
}

#[test]
fn context_words_stay_usable_as_names() {
    parse(
        "fn f(mem: i64, scratch: i64, clobbers: i64, options: i64, simd: i64) =\n  mem + scratch + clobbers + options + simd\n",
    );
    let asm = body_asm("unsafe asm(mem, scratch in x1) { \"a\" }");
    assert_eq!(asm.operands[0].name.as_ref().unwrap().name, "mem");
    assert_eq!(asm.operands[0].mode, AsmOperandMode::Value);
    let asm = body_asm("unsafe asm(m: mem self.xs[0]) { \"a\" }");
    assert_eq!(asm.operands[0].mode, AsmOperandMode::Mem);
}

#[test]
fn rejects_malformed_asm() {
    for (body, message) in [
        ("unsafe asm(x + 1) { \"a\" }", "名前を付けるか"),
        ("unsafe asm(mem xs[0]) { \"a\" }", "名前を付けるか"),
        (
            "unsafe asm(m: mem xs[0] in x0) { \"a\" }",
            "`in` でレジスタを指定できません",
        ),
        (
            "unsafe asm(k: const 1 in x0) { \"a\" }",
            "`in` でレジスタを指定できません",
        ),
        (
            "unsafe asm options(pure) options(nomem) { \"a\" }",
            "一度ずつ書いて",
        ),
        ("unsafe asm -> () { \"a\" }", ""),
        ("unsafe asm scratch() { \"a\" }", ""),
        ("unsafe asm(x)", ""),
        ("unsafe asm { x }", ""),
        ("unsafe asm { \"a\", \"b\" }", ""),
        ("{ let asm = 1\n asm }", ""),
    ] {
        let parsed = ParserDriver::parse(&format!("fn f(x: i64) = {body}\n"));
        assert!(!parsed.diagnostics.is_empty(), "{body}");
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains(message)),
            "{body}\n{:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn the_retired_form_is_reported_once() {
    for call in [
        r#"inline_asm("nop")"#,
        r#"inline_asm("add $0, $1, $2", outputs("=r": x), inputs("r": (x + 1), "r": f(x)))"#,
    ] {
        let source = format!("fn f(x: i64) = {{\n  unsafe {call}\n  x\n}}\nfn g() = f(1)\n");
        let parsed = ParserDriver::parse(&source);
        let [diagnostic] = parsed.diagnostics.as_slice() else {
            panic!("{call}\n{:?}", parsed.diagnostics);
        };
        assert_eq!(
            diagnostic.code.as_deref(),
            Some("native.asm.retired_syntax")
        );
        let span = diagnostic.primary_span().expect("位置がある");
        let name = &source[span.start as usize..span.end as usize];
        assert_eq!(name, "inline_asm");
    }
    let source = "fn inline_asm(x: i64) -> i64 = x\nfn f() = inline_asm(1)\n";
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
}
