use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

const RECT: &str = "struct Rect { width: int, height: int }\n";

fn codes(source: &str) -> Vec<&'static str> {
    let source = format!("{RECT}{source}");
    let parsed = ParserDriver::parse(&source);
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

fn accepted(source: &str) {
    assert!(codes(source).is_empty(), "{source}: {:?}", codes(source));
}

fn rejected(source: &str, code: &str) {
    assert!(
        codes(source).contains(&code),
        "{source}: {:?}",
        codes(source)
    );
}

#[test]
fn props_resolve_on_inherent_trait_and_generic_receivers() {
    accepted("impl Rect { prop area: int = self.width * self.height\n prop twice: int { self.area * 2 } }\nfn f(r: Rect) -> int !{} = r.twice\n");
    accepted("trait A { prop area: int\n prop double: int = self.area * 2 }\nimpl A for Rect { prop area: int = self.width }\nfn g<T>(x: T) -> int where T: A = x.area\nfn f(r: Rect) -> int = r.double + g(r)\n");
    accepted("type Shape = Circle(int) | Point\nimpl Shape { prop size: int = 1 }\nfn f(s: Shape) -> int = s.size\n");
    accepted("fn f() -> int { let prop = 1; prop }\n");
}

#[test]
fn a_prop_is_read_without_parentheses() {
    rejected(
        "impl Rect { prop area: int = 1 }\nfn f(r: Rect) -> int = r.area()\n",
        "language.prop.called",
    );
}

#[test]
fn a_prop_body_must_be_pure() {
    rejected(
        "impl Rect { prop area: int { let _ = println(\"a\"); 1 } }\n",
        "effects.contract.mismatch",
    );
    rejected(
        "impl Rect { fn say(&self) -> int { let _ = println(\"a\"); 1 }\n prop area: int = self.say() }\n",
        "effects.contract.mismatch",
    );
}

#[test]
fn inherent_method_calls_are_checked_against_their_effects() {
    accepted("impl Rect { fn half(&self) -> int = self.width / 2 }\nfn f(r: Rect) -> int !{} = r.half()\n");
}

#[test]
fn names_cannot_be_shared_with_fields_or_methods() {
    for source in [
        "impl Rect { prop width: int = 1 }\n",
        "impl Rect { prop area: int = 1 }\nimpl Rect { fn area(&self) -> int = 2 }\n",
        "impl Rect { fn area(&self) -> int = 2\n prop area: int = 1 }\n",
        "impl Rect { prop area: int = 1\n prop area: int = 2 }\n",
    ] {
        rejected(source, "language.prop.name_conflict");
    }
}

#[test]
fn trait_items_keep_their_kind() {
    rejected(
        "trait A { prop area: int }\nimpl A for Rect { fn area(&self) -> int = 1 }\n",
        "language.prop.kind_mismatch",
    );
    rejected(
        "trait A { fn area(&self) -> int }\nimpl A for Rect { prop area: int = 1 }\n",
        "language.prop.kind_mismatch",
    );
}

#[test]
fn a_prop_is_not_a_field() {
    rejected(
        "impl Rect { prop area: int = 1 }\nfn f(r: Rect) -> Rect = r.{ area: 2 }\n",
        "type.record.update.unknown_field",
    );
    rejected(
        "impl Rect { prop area: int = 1 }\nfn f(r: Rect) -> int = match r with | { area, .. } -> area\n",
        "type.record.pattern.unknown_field",
    );
}
