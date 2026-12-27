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
