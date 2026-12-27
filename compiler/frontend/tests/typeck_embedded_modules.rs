//! Reml のソースで書いた標準モジュールの導入、診断、出力の並びを確かめる。
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

fn codes(source: &str) -> Vec<&'static str> {
    check(source)
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn every_import_form_reaches_the_module() {
    for source in [
        "use std.math.linear\nfn size() -> float !{} = linear.vec3(1, 2, 2).length",
        "use std.math.linear as L\nfn size() -> float !{} = L.Vec3.unit_x().dot(L.vec3(1, 2, 2))",
        "use std.math.linear.vec3\nfn size() -> float = vec3(1, 2, 2).length",
        "use std.math.linear.{Vec3 as V, vec3 as v}\nfn size(at: V) -> V = (at + v(1, 2, 2)) * 2",
        "use std.math.{linear, abs}\nfn size() -> float = abs(linear.Vec3.zero().x)",
        "use std.math.{abs, linear.{Mat4, vec3}}\nfn size() -> float = abs(Mat4.translate(by: vec3(1, 2, 2)).determinant)",
        "module app\nuse std.math.linear.{Quat, vec3}\nfn turn() -> Quat = Quat.rotate(axis: vec3(0, 1, 0), angle: 1)",
    ] {
        let report = check(source);
        assert!(report.violations.is_empty(), "{source}: {:?}", report.violations);
    }
}

#[test]
fn own_types_can_share_the_names_that_were_not_imported() {
    assert_eq!(
        codes("use std.math.linear.vec3\nstruct Vec4 { tag: int }\nfn tag(value: Vec4) -> int = value.tag\nfn x() -> float = vec3(1, 2, 3).x"),
        Vec::<&str>::new()
    );
}

#[test]
fn mistakes_are_reported_in_the_source_that_imports_the_module() {
    for (body, code) in [
        ("fn bad() -> Vec3 = vec3(1, 2)", "type.mismatch"),
        ("fn bad() -> int = vec3(1, 2, 3)", "type.mismatch"),
        ("fn bad() -> Vec3 = vec3(1, 2, 3) * \"a\"", "type.mismatch"),
        (
            "fn bad() -> Vec3 = Vec3.origin()",
            "language.scope.unresolved_ident",
        ),
        (
            "fn bad() -> float = vec3(1, 2, 3).size",
            "language.scope.unresolved_ident",
        ),
    ] {
        let found = codes(&format!("use std.math.linear.{{Vec3, vec3}}\n{body}"));
        assert!(found.contains(&code), "{body}: {found:?}");
    }
    // 公開していない内部の関数と、存在しない項目。
    for item in ["combine", "Nothing"] {
        let found = codes(&format!(
            "use std.math.linear.{{{item}}}\nfn main() -> int {{ let _ = {item}(1); 0 }}"
        ));
        assert!(
            found.contains(&"language.module.item_unresolved"),
            "{item}: {found:?}"
        );
    }
}

#[test]
fn implementations_passed_to_a_module_are_listed_in_the_same_order_every_time() {
    let source = include_str!(
        "../../../tools/reml/tests/fixtures/reliability/modules/encode_data.reml"
    );
    let order = || {
        check(source)
            .mir
            .dict_refs
            .iter()
            .map(|reference| (reference.id, reference.impl_id.clone()))
            .collect::<Vec<_>>()
    };
    let first = order();
    for name in ["Decode<>::Point", "Encode<>::Scene"] {
        assert!(first.iter().any(|(_, id)| id.contains(name)), "{first:?}");
    }
    for _ in 0..4 {
        assert_eq!(order(), first);
    }
}

#[test]
fn derived_conversions_report_problems_at_the_attribute() {
    let import = "use std.encode.data.{Encode, Decode, to_json}\n";
    for (source, code) in [
        ("@derive(Show)\ntype A = | B", "typeclass.derive.unsupported"),
        ("@derive(Encode, Encode)\ntype A = | B", "typeclass.derive.unsupported"),
        ("@derive(Encode)\ntype A = int", "typeclass.derive.unsupported"),
        ("@derive(Encode)\ntype A = new int", "typeclass.derive.unsupported"),
        ("@derive(Encode)\ntype A = | B(fn(int) -> int)", "typeclass.method.missing"),
    ] {
        let report = check(&format!("{import}{source}"));
        let violation = report
            .violations
            .iter()
            .find(|violation| violation.code == code)
            .unwrap_or_else(|| panic!("{source}: {:?}", report.violations));
        assert_eq!(violation.span.unwrap().start as usize, import.len(), "{source}");
    }
    assert_eq!(
        codes("@derive(Encode)\ntype A = | B"),
        ["typeclass.derive.unsupported"]
    );
    // 変換できない欄を持つレコードは、変換を使う場所で報告する。
    assert_eq!(
        codes(&format!(
            "{import}type A = {{ run: fn(int) -> int }}\nfn save(a: A) -> Result<Json, EncodeError> = to_json(a)"
        )),
        ["typeclass.obligation.missing"]
    );
}

#[test]
fn handwritten_conversions_take_precedence_over_derived_ones() {
    assert_eq!(
        codes(
            "use std.encode.data.{Data, Encode, Decode, to_json, from_json}\n\
             type A = { name: string }\n\
             impl Encode for A { fn encode(self: Self) -> Result<Data, EncodeError> = Ok(Data.Text(self.name)) }\n\
             fn save(a: A) -> Result<Json, EncodeError> = to_json(a)\n\
             fn load(json: Json) -> Result<A, DecodeError> = from_json(json)"
        ),
        Vec::<&str>::new()
    );
}
