use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn codes(source: &str) -> Vec<&'static str> {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "{source}: {:?}",
        parsed.diagnostics
    );
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
        .violations
        .iter()
        .map(|violation| violation.code)
        .filter(|code| !code.ends_with("must_use"))
        .collect()
}

#[test]
fn unknown_members_of_builtin_containers_are_rejected() {
    for source in [
        "fn f() -> int { let xs = [1, 2]; let _ = xs.no_such_method(1); 0 }\n",
        "fn f(xs: List<int>) -> int { let _ = xs.push_back(3); 0 }\n",
        "fn f(xs: List<int>) -> int { let _ = xs.map(x => x); 0 }\n",
        "fn f(o: Option<int>) -> int { let _ = o.no_such_method(); 0 }\n",
        "fn f(r: Result<int, string>) -> int { let _ = r.no_such_method; 0 }\n",
    ] {
        assert!(
            codes(source).contains(&"language.scope.unresolved_ident"),
            "{source}: {:?}",
            codes(source)
        );
    }
}

#[test]
fn known_members_are_still_accepted() {
    for source in [
        "fn f(xs: List<int>) -> List<int> = xs.push_front(0)\n",
        "fn f(o: Option<int>) -> bool = o.is_some()\n",
        "fn f(r: Result<int, string>) -> bool = r.is_ok()\n",
        "fn f() -> string { let xs = [1, 2]; xs.to_string() }\n",
    ] {
        assert!(codes(source).is_empty(), "{source}: {:?}", codes(source));
    }
}

#[test]
fn unknown_names_after_a_type_name_are_rejected() {
    for source in [
        "fn f(xs: List<int>) -> int { let _ = xs |> List.zzz; 0 }\n",
        "fn f(xs: List<int>) -> int = List.length(xs)\n",
        "struct R { a: int }\nfn f() -> int { let _ = R.zzz(1); 0 }\n",
    ] {
        assert!(
            codes(source).contains(&"language.scope.unresolved_ident"),
            "{source}: {:?}",
            codes(source)
        );
    }
}

#[test]
fn unknown_functions_of_standard_types_are_rejected_at_the_name() {
    // `Buffer` と `Slot` には、型と同じ名前の構築関数もある。
    for owner in [
        "Buffer", "Slot", "Queue", "Table", "Map", "Set", "List", "ReadView", "Iter", "Box",
        "Option", "Result", "Json", "Duration",
    ] {
        for expression in [
            format!("{owner}.zzz([1, 2])"),
            format!("{owner}.zzz"),
            format!("[1, 2] |> {owner}.zzz"),
        ] {
            let source = format!("fn f() -> int {{ let b = {expression}; let _ = b; 0 }}\n");
            let parsed = ParserDriver::parse(&source);
            assert!(parsed.diagnostics.is_empty(), "{source}");
            let report =
                TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
            let member = source.find("zzz").expect("member") as u32;
            assert!(
                report.violations.iter().any(|violation| {
                    violation.code == "language.scope.unresolved_ident"
                        && violation
                            .span
                            .is_some_and(|span| span.start <= member && member < span.end)
                }),
                "{source}: {:?}",
                report.violations
            );
        }
    }
}

#[test]
fn unknown_members_of_function_values_are_rejected_at_the_name() {
    for source in [
        "fn g(x: int) -> int = x\nfn f() -> int { let b = g.zzz(1); let _ = b; 0 }\n",
        "fn g(x: int) -> int = x\nfn f() -> int { let b = g.zzz; let _ = b; 0 }\n",
        "fn f() -> int { let h = (x: int) => x + 1; let b = h.zzz(1); let _ = b; 0 }\n",
        "fn f(h: (int) -> int) -> int { let b = h.zzz(1); let _ = b; 0 }\n",
        "fn f(h: &((int) -> int)) -> int { let b = h.zzz(1); let _ = b; 0 }\n",
        "type R = { h: (int) -> int }\nfn f(r: R) -> int { let b = r.h.zzz(1); let _ = b; 0 }\n",
        "fn f() -> int { let make = Buffer; let b = make.zzz(1); let _ = b; 0 }\n",
        "fn g(x: int) -> int = x\nfn f() -> int { let b = g.to_string(); let _ = b; 0 }\n",
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{source}");
        let report =
            TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
        let member = source
            .find("zzz")
            .or_else(|| source.find("to_string"))
            .expect("member") as u32;
        let found = report
            .violations
            .iter()
            .filter(|violation| {
                violation.code == "language.scope.unresolved_ident"
                    && violation.span.is_some_and(|span| span.start == member)
            })
            .count();
        assert_eq!(found, 1, "{source}: {:?}", report.violations);
    }
}

#[test]
fn function_fields_and_methods_on_function_types_are_still_accepted() {
    for source in [
        "type R = { h: (int) -> int }\nfn f(r: R) -> int = r.h(1)\n",
        "trait Run { fn run(self) -> int }\nimpl Run for (int) -> int { fn run(self) -> int = 1 }\nfn f(h: (int) -> int) -> int = h.run()\n",
    ] {
        assert!(codes(source).is_empty(), "{source}: {:?}", codes(source));
    }
}

#[test]
fn names_shared_by_a_standard_type_and_a_value_are_still_accepted() {
    for source in [
        "fn f() -> int { let b = Buffer([1, 2]); b.len() }\n",
        "fn f() -> int { let make = Buffer; let b = make([1, 2]); b.len() }\n",
        "fn f() -> Result<Buffer<int>, CollectError> = Buffer.generate(3, i => i)\n",
        "fn f() -> int { let s = Slot(1); s.value = 2; s.value }\n",
        "use std.collections.buffer as Buffer\nfn f() -> int { let b = Buffer([1]); Buffer.push(b, 2); Buffer.len(b) }\n",
        "struct P { a: int }\nfn f() -> int { let Buffer = P { a: 1 }; Buffer.a }\n",
        "struct P { a: int }\nimpl P { fn get(&self) -> int = self.a }\nfn f(Slot: P) -> int = Slot.get() + Slot.a\n",
        "struct Buffer { a: int }\nimpl Buffer { fn make(x: int) -> Buffer = Buffer { a: x } }\nfn f() -> int = Buffer.make(3).a\n",
    ] {
        assert!(codes(source).is_empty(), "{source}: {:?}", codes(source));
    }
}

#[test]
fn duplicate_inherent_methods_are_rejected() {
    let code = "language.impl.method_duplicate";
    for source in [
        "struct R { a: int }\nimpl R {\n  fn x(&self) -> int = 1\n  fn x(&self) -> int = 2\n}\n",
        "struct R { a: int }\nimpl R { fn make() -> int = 1 }\nimpl R { fn make() -> int = 2 }\n",
    ] {
        assert_eq!(
            codes(source).iter().filter(|found| *found == &code).count(),
            1,
            "{source}: {:?}",
            codes(source)
        );
    }
    let distinct = "type H<T> = | H(T)\nimpl H<int> { fn get(&self) -> int = 1 }\nimpl H<string> { fn get(&self) -> int = 2 }\n";
    assert!(!codes(distinct).contains(&code), "{:?}", codes(distinct));
}

#[test]
fn duplicate_top_level_functions_are_rejected() {
    let code = "language.function.duplicate";
    for source in [
        "fn x() -> int = 1\nfn x() -> int = 2\n",
        "fn x() -> int = 1\nfn x(a: int) -> int = a\n",
    ] {
        assert_eq!(
            codes(source).iter().filter(|found| *found == &code).count(),
            1,
            "{source}: {:?}",
            codes(source)
        );
    }
    let method = "struct R { a: int }\nimpl R { fn x(&self) -> int = 1 }\nfn x() -> int = 2\n";
    assert!(!codes(method).contains(&code), "{:?}", codes(method));
}

const NAMED: &str = "struct R { a: int }\ntrait Named { fn name(self) -> int }\nimpl Named for R { fn name(self) -> int = self.a }\n";

fn member_violation(source: &str, member: &str) -> String {
    let source = format!("{NAMED}{source}");
    let parsed = ParserDriver::parse(&source);
    assert!(parsed.diagnostics.is_empty(), "{source}");
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    let start = source.rfind(member).expect("member") as u32;
    let found = report
        .violations
        .iter()
        .filter(|violation| {
            violation.code == "language.scope.unresolved_ident"
                && violation.span.is_some_and(|span| span.start == start)
        })
        .collect::<Vec<_>>();
    assert_eq!(found.len(), 1, "{source}: {:?}", report.violations);
    found[0].message.clone()
}

#[test]
fn members_of_type_parameters_need_a_bound() {
    for (source, member) in [
        (
            "fn f<T>(v: T) -> int { let b = v.zzz(1); let _ = b; 0 }\n",
            "zzz",
        ),
        (
            "fn f<T>(v: T) -> int { let b = v.zzz; let _ = b; 0 }\n",
            "zzz",
        ),
        (
            "fn f<T>(v: &T) -> int { let b = v.zzz(1); let _ = b; 0 }\n",
            "zzz",
        ),
        ("fn f<T: Named>(v: T) -> int = v.zzz()\n", "zzz"),
        // 呼び出し側の型に欄やメソッドがあっても、関数の宣言からは分からない。
        ("fn f<T>(v: T) -> int = v.a\n", "a\n"),
        ("fn f<T>(v: T) -> int = v.name()\n", "name"),
    ] {
        let message = member_violation(source, member);
        assert!(message.contains("型 `T` には"), "{message}");
    }
    for source in [
        "fn f<T: Named>(v: T) -> int = v.name()\n",
        "fn f<T>(v: T) -> int where T: Named { let h = () => v.name(); h() }\n",
        "trait Size { prop size: int }\nfn f<T: Size>(v: T) -> int = v.size\n",
    ] {
        let source = format!("{NAMED}{source}");
        assert!(codes(&source).is_empty(), "{source}: {:?}", codes(&source));
    }
}

#[test]
fn members_used_before_the_type_is_known_are_checked_afterwards() {
    for (source, member, expected) in [
        (
            "fn f() -> int { let h = v => v.zzz(1); let _ = h; 0 }\n",
            "zzz",
            "値の型が決まっていません",
        ),
        (
            "fn f() -> int { let h = v => v.zzz(1); let b = h(3); let _ = b; 0 }\n",
            "zzz",
            "型 `int` には",
        ),
        (
            "fn f() -> int { let h = v => v.zzz; let n: int = h(R { a: 1 }); n }\n",
            "zzz",
            "型 `R` には",
        ),
        // メソッドはあるが、呼び出し先を選ぶ時点では型が分からない。
        (
            "fn f() -> int { let h = v => v.name(); let n: int = h(R { a: 1 }); n }\n",
            "name",
            "値の型が決まっていません",
        ),
        ("fn f(v) = v.zzz\n", "zzz", "値の型が決まっていません"),
    ] {
        let message = member_violation(source, member);
        assert!(message.contains(expected), "{source}: {message}");
    }
    for source in [
        "fn f() -> int { let h = v => v.a; let n: int = h(R { a: 1 }); n }\n",
        "type B = { r: R }\nfn f() -> int { let h = v => v.r.a; let n: int = h(B { r: R { a: 1 } }); n }\n",
        "fn f() -> int { let h = (v: R) => v.name(); h(R { a: 1 }) }\n",
        "fn ap<A, B>(g: (A) -> B, x: A) -> B = g(x)\nfn f() -> int = ap(v => v.a, R { a: 1 }) + ap(v => v.name(), R { a: 2 })\n",
        "fn f() -> bool { let h = v => v.starts_with(\"a\"); h(\"abc\") }\n",
    ] {
        let source = format!("{NAMED}{source}");
        assert!(codes(&source).is_empty(), "{source}: {:?}", codes(&source));
    }
    // `Parser` のメソッドが返す値の型は、推論では決まらない。
    let parser = "use std.parse as Parse\nfn f() -> int { let a = Parse.symbol(Parse.whitespace(), \"a\"); let p = a.or(a); let q = p.skip_r(a).or(p); let _ = q; 0 }\n";
    assert!(codes(parser).is_empty(), "{:?}", codes(parser));
    // 欄の型は、値の型が決まった後で使う側と照らし合わせる。
    let wrong = format!(
        "{NAMED}fn f() -> string {{ let h = v => v.a; let s: string = h(R {{ a: 1 }}); s }}\n"
    );
    assert!(
        codes(&wrong).contains(&"type.mismatch"),
        "{:?}",
        codes(&wrong)
    );
}

#[test]
fn function_values_are_lent_to_shared_receivers() {
    let run = "trait Run { fn run(&self) -> int }\nimpl Run for (int) -> int { fn run(&self) -> int = self(2) }\n";
    for source in [
        "fn f(h: (int) -> int) -> int = h.run() + h(1)\n",
        "fn g(x: int) -> int = x\nfn f() -> int = g.run()\n",
        "fn ap<A: Run>(v: A) -> int = v.run()\nfn f(h: (int) -> int) -> int = ap(h)\n",
        "fn f(h: &((int) -> int)) -> int = h(1)\n",
    ] {
        let source = format!("{run}{source}");
        assert!(codes(&source).is_empty(), "{source}: {:?}", codes(&source));
    }
    let wrong = format!("{run}fn f(h: (string) -> int) -> int = h.run()\n");
    assert!(!codes(&wrong).is_empty());
}
