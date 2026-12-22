use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};
use reml_frontend::{diagnostic::DiagnosticSeverity, parser::ParserDriver};
use sha2::{Digest, Sha256};

fn typecheck(source: &str) -> reml_frontend::typeck::TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.severity == Some(DiagnosticSeverity::Warning)),
        "parser diagnostics: {:?}",
        parsed.diagnostics
    );
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

const MULTI_IMPL_SOURCE: &str = r#"
trait Show<T> { fn show(value: T) -> Int64; }

impl Show<Int64> for Int64 {
  fn show(value: Int64) -> Int64 = value
}

impl Show<Bool> for Bool {
  fn show(value: Bool) -> Int64 = if value then 1 else 0
}

fn use_show<T>(value: T) -> Int64 where Show<T> {
  Show.show(value)
}

fn main() -> Int64 {
  use_show(41) + use_show(true)
}
"#;

const SAME_TRAIT_TWO_TARGETS_SOURCE: &str = r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
impl Show<Bool> for Bool { fn show(value: Bool) -> Int64 = if value then 1 else 0 }
fn show_pair<T, U>(left: T, right: U) -> Int64 where Show<T>, Show<U> {
  Show.show(left) + Show.show(right)
}
fn main() -> Int64 { show_pair(41, true) }
"#;

const PRACTICAL_TRAIT_ORACLE_SOURCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/examples/practical/std_iter/traits/canonical.reml"
));

const UNRESOLVED_IMPL_REQUIREMENT_SOURCE: &str = r#"
trait Marker<T> { fn mark(value: T) -> Int64; }
trait Show<T> { fn show(value: T) -> Int64; }
impl<T> Show<Int64> for Int64 where Marker<T> {
  fn show(value: Int64) -> Int64 = value
}
fn main() -> Int64 { Show.show(42) }
"#;

const AMBIGUOUS_IMPL_SOURCE: &str = r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value + 1 }
fn main() -> Int64 { Show.show(42) }
"#;

const EMPTY_MARKER_IMPL_SOURCE: &str = r#"
trait Marker<T> {}
impl Marker<Int64> for Int64 {}
fn accept<T>(value: T) -> T where Marker<T> { value }
fn main() -> Int64 { accept(42) }
"#;

#[test]
fn empty_marker_impl_parses_typechecks_and_publishes_mir() {
    let report = typecheck(EMPTY_MARKER_IMPL_SOURCE);
    assert!(
        report.is_success(),
        "typecheck violations: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        report
            .mir
            .impls
            .values()
            .filter(|implementation| implementation.trait_name.as_deref() == Some("Marker"))
            .count(),
        1
    );
    assert!(report
        .mir
        .impls
        .values()
        .find(|implementation| implementation.trait_name.as_deref() == Some("Marker"))
        .expect("marker impl")
        .methods
        .is_empty());
}

#[test]
fn empty_marker_impl_accepts_a_structural_tuple_target() {
    let report = typecheck(
        r#"
trait Marker<T> {}
impl Marker<(Int64, Int64)> for (Int64, Int64) {}
fn main() -> Int64 { 42 }
"#,
    );
    assert!(
        report.is_success(),
        "typecheck violations: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        report
            .mir
            .impls
            .values()
            .filter(|implementation| implementation.trait_name.as_deref() == Some("Marker"))
            .count(),
        1
    );
}

#[test]
fn local_inherent_receiver_call_resolves_to_impl_function() {
    let report = typecheck(
        r#"
type Counter = new Int64
impl Counter { fn value(counter: Counter) -> Int64 = 42 }
fn read(counter: Counter) -> Int64 { counter.value() }
fn main() -> Int64 { read(Counter(1)) }
"#,
    );
    assert!(
        report.is_success(),
        "typecheck violations: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(serialized.contains("impl__Counter__value"));
    assert!(serialized.contains("type_method"));
}

#[test]
fn callable_field_and_inherent_method_collision_fails_closed() {
    let report = typecheck(
        r#"
type Counter = new { value: () -> Int64 }
impl Counter { fn value(counter: Counter) -> Int64 = 42 }
fn read(counter: Counter) -> Int64 { counter.value() }
"#,
    );
    assert!(!report.is_success());
    assert!(!report.can_publish_mir());
    assert!(report
        .violations
        .iter()
        .any(|violation| { violation.code == "language.member.field_method_ambiguous" }));
}

#[test]
fn local_inherent_associated_function_resolves_to_impl_function() {
    let report = typecheck(
        r#"
type Counter = new Int64
impl Counter { fn make() -> Int64 = 42 }
fn main() -> Int64 { Counter.make() }
"#,
    );
    assert!(
        report.is_success(),
        "typecheck violations: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(serialized.contains("impl__Counter__make"));
}

#[test]
fn explicit_type_selection_bypasses_value_shadowing_and_preserves_call_arguments() {
    use reml_frontend::semantics::mir::MirQualifiedCallKind::{TypeAssoc, TypeMethod};

    let report = typecheck(
        r#"
type lower = new Int64
type alias Alias = lower
impl lower {
  fn make(amount: Int64) -> Int64 = amount
  fn value(self) -> Int64 = 22
}
fn main() -> Int64 {
  let original = lower(1)
  let lower = false
  type(Alias).make(20) + type ( lower ) /* keep */ . value(original)
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let calls = &report.mir.qualified_calls;
    for (name, kind) in [("make", TypeAssoc), ("value", TypeMethod)] {
        assert!(
            calls.values().any(|call| {
                call.owner.as_deref() == Some("lower")
                    && call.name.as_deref() == Some(name)
                    && call.kind == kind
            }),
            "{name}: {calls:?}"
        );
    }
}

#[test]
fn explicit_type_selection_requires_an_item_declared_on_the_type() {
    let report = typecheck(
        r#"
type lower = new Int64
impl lower { fn make() -> Int64 = 42 }
fn impl__lower__missing() -> Int64 = 99
fn main() -> Int64 { type(lower).missing() }
"#,
    );
    assert!(!report.can_publish_mir());
    let [violation] = report.violations.as_slice() else {
        panic!("{:?}", report.violations);
    };
    assert_eq!(violation.code, "language.scope.unresolved_ident");
    assert!(violation.message.contains("type(lower).missing"));
}

#[test]
fn explicit_type_selection_checks_the_owner_path() {
    let report = typecheck(
        r#"
type lower = new Int64
impl lower { fn make() -> Int64 = 42 }
fn main() -> Int64 { type(other.lower).make() }
"#,
    );
    assert!(!report.can_publish_mir());
    let [violation] = report.violations.as_slice() else {
        panic!("{:?}", report.violations);
    };
    assert_eq!(violation.code, "type.unresolved_ident");
}

#[test]
fn explicit_via_witness_resolves_to_the_same_impl_as_trait_shorthand() {
    let shorthand = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
fn main() -> Int64 { Show.show(42) }
"#,
    );
    let explicit = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
fn main() -> Int64 { via(Show<Int64> for Int64)::show(42) }
"#,
    );
    assert!(shorthand.is_success(), "{:?}", shorthand.violations);
    assert!(explicit.is_success(), "{:?}", explicit.violations);
    let shorthand_call = shorthand
        .mir
        .qualified_calls
        .values()
        .find(|call| call.name.as_deref() == Some("show"))
        .expect("shorthand qualified call");
    let explicit_call = explicit
        .mir
        .qualified_calls
        .values()
        .find(|call| call.name.as_deref() == Some("show"))
        .expect("explicit qualified call");
    assert_eq!(shorthand_call.impl_id, explicit_call.impl_id);
    assert!(!shorthand_call.witness_explicit);
    assert!(explicit_call.witness_explicit);
    assert_eq!(explicit_call.explicit_self_type.as_deref(), Some("Int64"));
    assert_eq!(explicit_call.trait_arguments, ["Int64"]);
}

#[test]
fn explicit_via_witness_never_falls_back_to_the_argument_type() {
    let report = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
fn main() -> Int64 { via(Show<Int64> for Bool)::show(42) }
"#,
    );
    assert!(!report.is_success());
    assert!(!report.can_publish_mir());
    assert!(report
        .violations
        .iter()
        .any(|violation| { matches!(violation.code, "type.mismatch" | "typeclass.impl.missing") }));
}

#[test]
fn explicit_via_witness_selects_associated_const_by_self_and_trait_arguments() {
    let report = typecheck(
        r#"
trait Limits<T> { const MAX: T; }
impl Limits<Int64> for Int64 { const MAX: Int64 = 42 }
impl Limits<Bool> for Bool { const MAX: Bool = true }
fn main() -> Int64 { via(Limits<Int64> for Int64)::MAX }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    assert!(report.can_publish_mir());
    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(
        serialized.contains("Limits") && serialized.contains("MAX"),
        "{serialized}"
    );
}

#[test]
fn canonical_via_projection_and_legacy_projection_share_type_identity() {
    let declarations = r#"
trait Iterator<T> { type Item; fn next(value: T) -> T; }
impl Iterator<Int64> for Int64 {
  type Item = Int64;
  fn next(value: Int64) -> Int64 = value
}
"#;
    let canonical = typecheck(&format!(
        "{declarations}\nfn project(value: Int64) -> via(Iterator<Int64> for Int64)::Item = value"
    ));
    let legacy = typecheck(&format!(
        "{declarations}\nfn project(value: Int64) -> <Int64 as Iterator<Int64>>::Item = value"
    ));
    assert!(canonical.is_success(), "{:?}", canonical.violations);
    assert!(legacy.is_success(), "{:?}", legacy.violations);
    let canonical_function = canonical
        .mir
        .functions
        .iter()
        .find(|function| function.name == "project")
        .expect("canonical project MIR");
    let legacy_function = legacy
        .mir
        .functions
        .iter()
        .find(|function| function.name == "project")
        .expect("legacy project MIR");
    assert_eq!(canonical_function.return_type, legacy_function.return_type);
}

#[test]
fn foreign_primitive_inherent_impl_is_rejected_at_ownership_check() {
    let report = typecheck(
        r#"
impl Int64 { fn identity(value: Int64) -> Int64 = value }
fn main() -> Int64 { 42.identity() }
"#,
    );
    assert!(!report.is_success());
    assert!(!report.can_publish_mir());
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.inherent.owner_not_local"));
}

#[test]
fn local_alias_is_not_an_inherent_impl_owner() {
    let report = typecheck(
        r#"
type Counter = new Int64
type CounterAlias = Counter
impl CounterAlias { fn value(value: CounterAlias) -> Int64 = 42 }
fn main() -> Int64 { 0 }
"#,
    );
    assert!(!report.is_success());
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.inherent.owner_not_local"));
}

#[test]
fn receiverless_associated_function_uses_expected_return_type() {
    let report = typecheck(
        r#"
trait Make<T> { fn make() -> T; }
impl Make<Int64> for Int64 { fn make() -> Int64 = 42 }
impl Make<Bool> for Bool { fn make() -> Bool = true }
fn main() -> Int64 { Make.make() }
"#,
    );
    assert!(
        report.is_success(),
        "typecheck violations: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(serialized.contains("impl__Int64__make"));
}

#[test]
fn receiverless_associated_function_without_concrete_expected_type_is_ambiguous() {
    let report = typecheck(
        r#"
trait Make<T> { fn make() -> T; }
impl Make<Int64> for Int64 { fn make() -> Int64 = 42 }
impl Make<Bool> for Bool { fn make() -> Bool = true }
fn unresolved<T>() -> T { Make.make() }
fn main() -> Int64 { 0 }
"#,
    );
    assert!(!report.is_success());
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.impl.ambiguous"));
}

#[test]
fn associated_function_keeps_an_ordinary_argument_distinct_from_a_receiver() {
    let report = typecheck(
        r#"
trait Make<T> { fn make(seed: Int64) -> T; }
impl Make<Bool> for Bool { fn make(seed: Int64) -> Bool = seed > 0 }
impl Make<Str> for Str { fn make(seed: Int64) -> Str = "fallback" }
fn main() -> Bool { Make.make(1) }
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(serialized.contains("impl__Bool__make"));
    assert!(
        report.typed_module.dict_refs.iter().any(|dict_ref| {
            dict_ref.witness.as_ref().is_some_and(|witness| {
                witness.trait_declaration_name == "Make" && witness.self_type == "Bool"
            })
        }),
        "dict refs: {}",
        serde_json::to_string(&report.typed_module.dict_refs).expect("serialize dict refs")
    );
}

#[test]
fn checks_required_default_and_overridden_associated_constants_in_mir() {
    for (source, expected_binding) in [
        (
            r#"
trait Limits<T> { const MAX: Int64; }
impl Limits<Int64> for Int64 { const MAX: Int64 = 42 }
fn main() -> Int64 { Limits.MAX }
"#,
            "impl__Int64__MAX",
        ),
        (
            r#"
trait Limits<T> { const MAX: Int64 = 7; }
impl Limits<Int64> for Int64 {}
fn main() -> Int64 { Limits.MAX }
"#,
            "impl__Int64__MAX",
        ),
        (
            r#"
trait Limits<T> { const MAX: Int64 = 7; }
impl Limits<Int64> for Int64 { const MAX: Int64 = 9 }
fn main() -> Int64 { Limits.MAX }
"#,
            "impl__Int64__MAX",
        ),
    ] {
        let report = typecheck(source);
        assert!(report.is_success(), "violations: {:?}", report.violations);
        let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
        assert!(serialized.contains(expected_binding));
        assert!(serialized.contains("associated_consts"));
    }
}

#[test]
fn lowers_unqualified_associated_constants_to_canonical_references() {
    let report = typecheck(
        r#"
trait Limit<T> { const MAX: Int64; fn limit(value: T) -> Int64; }
impl Limit<Int64> for Int64 {
  const MAX: Int64 = 42;
  fn limit(value: Int64) -> Int64 = MAX;
}
fn main() -> Int64 { Limit.limit(0) }
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert!(report.can_publish_mir());
}

#[test]
fn lexical_bindings_shadow_unqualified_associated_constants() {
    let report = typecheck(
        r#"
trait Limit<T> { const MAX: Int64; fn limit(MAX: T) -> Int64; }
impl Limit<Int64> for Int64 {
  const MAX: Int64 = 42;
  fn limit(MAX: Int64) -> Int64 = MAX;
}
fn main() -> Int64 { Limit.limit(7) }
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert!(report.can_publish_mir());
}

#[test]
fn rejects_missing_extra_and_mistyped_associated_constants() {
    let cases = [
        (
            r#"
trait Limits<T> { const MAX: Int64; }
impl Limits<Int64> for Int64 {}
fn main() -> Int64 { 0 }
"#,
            "typeclass.impl.associated_const_missing",
        ),
        (
            r#"
trait Limits<T> {}
impl Limits<Int64> for Int64 { const MAX: Int64 = 1 }
fn main() -> Int64 { 0 }
"#,
            "typeclass.impl.associated_const_extra",
        ),
        (
            r#"
trait Limits<T> { const MAX: Int64; }
impl Limits<Int64> for Int64 { const MAX: Bool = true }
fn main() -> Int64 { 0 }
"#,
            "typeclass.impl.associated_const_type_mismatch",
        ),
    ];
    for (source, code) in cases {
        let report = typecheck(source);
        assert!(!report.is_success());
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == code),
            "expected {code}: {:?}",
            report.violations
        );
        assert!(!report.can_publish_mir());
    }
}

#[test]
fn supertraits_require_transitive_parent_witnesses() {
    let report = typecheck(
        r#"
trait Parent<T> { fn parent(value: T) -> Int64; }
trait Child<T>: Parent<T> { fn child(value: T) -> Int64; }
impl Parent<Int64> for Int64 { fn parent(value: Int64) -> Int64 = value }
impl Child<Int64> for Int64 { fn child(value: Int64) -> Int64 = Parent.parent(value) }
fn main() -> Int64 { Child.child(42) }
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    let child = report
        .typed_module
        .dict_refs
        .iter()
        .filter_map(|dict_ref| dict_ref.witness.as_ref())
        .find(|witness| witness.trait_declaration_name == "Child")
        .expect("Child witness");
    assert!(child
        .nested_witnesses
        .iter()
        .any(|witness| witness.trait_declaration_name == "Parent"));
}

#[test]
fn rejects_a_missing_parent_supertrait_impl() {
    let report = typecheck(
        r#"
trait Parent<T> { fn parent(value: T) -> Int64; }
trait Child<T>: Parent<T> { fn child(value: T) -> Int64; }
impl Child<Int64> for Int64 { fn child(value: Int64) -> Int64 = value }
fn main() -> Int64 { Child.child(42) }
"#,
    );
    assert!(!report.is_success());
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.impl.missing"));
    assert!(!report.can_publish_mir());
}

#[test]
fn rejects_an_unused_concrete_impl_with_missing_supertraits_before_publication() {
    let report = typecheck(
        r#"
trait Parent<T> {}
trait Child<T>: Parent<T> {}
impl Child<Int64> for Int64 {}
fn main() -> Int64 { 42 }
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.impl.missing"));
    assert!(!report.can_publish_mir());
}

#[test]
fn rejects_supertrait_cycles_at_declaration_time() {
    let report = typecheck(
        r#"
trait Left<T>: Right<T> {}
trait Right<T>: Left<T> {}
fn main() -> Int64 { 42 }
"#,
    );
    assert!(!report.is_success());
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.supertrait.cycle"));
    assert!(!report.can_publish_mir());
}

#[test]
fn normalizes_associated_type_projections_into_witness_slots() {
    let report = typecheck(
        r#"
trait Iterator<T> { type Item; fn next(value: T) -> Item; }
impl Iterator<Int64> for Int64 {
  type Item = Int64;
  fn next(value: Int64) -> Int64 = value
}

fn take(value: <Int64 as Iterator<Int64>>::Item) -> Int64 { value }
fn main() -> Int64 { take(Iterator.next(42)) }
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert!(report
        .typed_module
        .dict_refs
        .iter()
        .filter_map(|dict_ref| dict_ref.witness.as_ref())
        .any(|witness| witness
            .associated_type_slots
            .iter()
            .any(|slot| { slot.name == "Item" && slot.implementation == "Int64" })));
}

#[test]
fn structurally_normalizes_associated_type_projections_for_generic_impls() {
    let report = typecheck(
        r#"
trait Iterator<T> { type Item; fn next(value: T) -> Item; }
impl<T> Iterator<T> for T {
  type Item = T;
  fn next(value: T) -> T = value
}
fn project<U>(value: <U as Iterator<U>>::Item) -> U { value }
fn main() -> Int64 { project(Iterator.next(42)) }
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert!(report.can_publish_mir());
    assert!(report.metrics.trait_solver_fuel >= 8);
    let witness = report
        .typed_module
        .dict_refs
        .iter()
        .filter_map(|dict_ref| dict_ref.witness.as_ref())
        .find(|witness| witness.trait_declaration_name == "Iterator")
        .expect("Iterator witness");
    assert!(witness
        .associated_type_slots
        .iter()
        .any(|slot| slot.name == "Item" && slot.implementation == "Int"));
}

#[test]
fn practical_trait_example_preserves_its_canonical_witness() {
    let report = typecheck(PRACTICAL_TRAIT_ORACLE_SOURCE);
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert!(report.metrics.trait_solver_goals > 0);
    assert!(report.metrics.trait_solver_candidates > 0);
    assert!(report.metrics.trait_solver_fuel > 0);
    assert!(report.metrics.trait_solver_max_depth > 0);
    assert!(report.metrics.trait_solver_cache_hits > 0);
    let witnesses = report
        .mir
        .dict_refs
        .iter()
        .map(|dict_ref| dict_ref.witness.as_ref().expect("canonical witness"))
        .collect::<Vec<_>>();
    assert_eq!(witnesses.len(), 5);
    assert!(witnesses
        .iter()
        .all(|witness| witness.schema == "reml.trait-witness/1"));

    let eq = witnesses
        .iter()
        .find(|witness| witness.trait_declaration_name == "Eq")
        .expect("Eq witness");
    assert_eq!(eq.impl_identity, "Eq::Wrap<$g0>");
    assert_eq!(eq.nested_witnesses[0].impl_identity, "Eq::Int64");

    let iterator = witnesses
        .iter()
        .find(|witness| witness.trait_declaration_name == "Iterator")
        .expect("Iterator witness");
    assert!(iterator
        .associated_type_slots
        .iter()
        .any(|slot| slot.name == "Item" && slot.implementation == "Int"));

    let into_iterator = witnesses
        .iter()
        .find(|witness| witness.trait_declaration_name == "IntoIterator")
        .expect("IntoIterator witness");
    assert_eq!(
        into_iterator.nested_witnesses[0].trait_declaration_name,
        "Iterator"
    );

    let collector = witnesses
        .iter()
        .find(|witness| witness.trait_declaration_name == "Collector")
        .expect("Collector witness");
    assert_eq!(collector.nested_witnesses[0].impl_identity, "Show::Int64");

    let canonical = serde_json::to_vec(&witnesses).expect("serialize canonical witnesses");
    assert_eq!(
        format!("{:x}", Sha256::digest(canonical)),
        "c21032f2a8b2661107a753c7233d112756833a6c3e08253a1c84a4073133add3"
    );
}

#[test]
fn rejects_associated_type_projections_without_a_matching_impl() {
    let report = typecheck(
        r#"
trait Iterator<T> { type Item; }
fn project<U>(value: <U as Iterator<U>>::Item) -> U { value }
fn main() -> Int64 { project(42) }
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| { violation.code == "typeclass.associated_type.projection_missing" }));
    assert!(!report.can_publish_mir());
}

#[test]
fn resolves_where_clause_associated_types_for_each_selected_impl() {
    let definitions = r#"
trait Produce<T> { type Value; }
impl Produce<Int> for Bool { type Value = Str; }
impl Produce<Int> for Int { type Value = Int; }
fn pass<C>(
  owner: C,
  value: via(Produce<Int> for C)::Value,
) -> via(Produce<Int> for C)::Value
where C: Produce<Int> { value }
"#;
    let good = typecheck(&format!(
        "{definitions}
fn main() -> Int {{
  let _: Str = pass(true, \"value\")
  pass(0, 42)
}}"
    ));
    assert!(good.is_success(), "{:?}", good.violations);

    let wrong_impl = typecheck(&format!(
        "{definitions}
fn main() -> Int {{ pass(true, 42) }}"
    ));
    assert!(wrong_impl
        .violations
        .iter()
        .any(|item| item.code == "type.mismatch"));

    let assigned = typecheck(&format!(
        "{definitions}
fn bad<C>(owner: C) -> via(Produce<Int> for C)::Value
where C: Produce<Int> {{ 42 }}
fn main() -> Int {{ 42 }}"
    ));
    assert!(assigned
        .violations
        .iter()
        .any(|item| item.code == "type.mismatch"));
}

#[test]
fn rejects_ambiguous_associated_type_projections_during_normalization() {
    let report = typecheck(
        r#"
trait Iterator<T> { type Item; }
impl Iterator<Int64> for Int64 { type Item = Int64; }
impl Iterator<Int64> for Int64 { type Item = Bool; }
fn project(value: <Int64 as Iterator<Int64>>::Item) -> Int64 { value }
fn main() -> Int64 { project(42) }
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.associated_type.ambiguous"));
    assert!(!report.can_publish_mir());
}

#[test]
fn normalizes_nested_associated_type_projections_from_the_inside_out() {
    let report = typecheck(
        r#"
trait Project<T> { type Inner; type Output; }
impl Project<Int64> for Int64 {
  type Inner = Int64;
  type Output = <Int64 as Project<Int64>>::Inner;
}
fn project(value: <Int64 as Project<Int64>>::Output) -> Int64 { value }
fn main() -> Int64 { project(42) }
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert!(report.can_publish_mir());
}

#[test]
fn rejects_missing_extra_and_duplicate_associated_types() {
    let cases = [
        (
            r#"
trait Iterator<T> { type Item; }
impl Iterator<Int64> for Int64 {}
fn main() -> Int64 { 0 }
"#,
            "typeclass.impl.associated_type_missing",
        ),
        (
            r#"
trait Iterator<T> {}
impl Iterator<Int64> for Int64 { type Item = Int64; }
fn main() -> Int64 { 0 }
"#,
            "typeclass.impl.associated_type_extra",
        ),
        (
            r#"
trait Iterator<T> { type Item; }
impl Iterator<Int64> for Int64 { type Item = Int64; type Item = Bool; }
fn main() -> Int64 { 0 }
"#,
            "typeclass.impl.associated_type_duplicate",
        ),
    ];
    for (source, code) in cases {
        let report = typecheck(source);
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == code),
            "expected {code}: {:?}",
            report.violations
        );
        assert!(!report.can_publish_mir());
    }
}

#[test]
fn checks_associated_type_defaults_and_bounds_as_nested_goals() {
    let success = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
trait Boxed<T> { type Item: Show<Item> = T; fn value(input: T) -> Item; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
impl Boxed<Int64> for Int64 { fn value(input: Int64) -> Int64 = input }
fn main() -> Int64 { Boxed.value(42) }
"#,
    );
    assert!(success.is_success(), "violations: {:?}", success.violations);
    let boxed = success
        .typed_module
        .dict_refs
        .iter()
        .filter_map(|dict_ref| dict_ref.witness.as_ref())
        .find(|witness| witness.trait_declaration_name == "Boxed")
        .expect("Boxed witness");
    assert!(boxed
        .nested_witnesses
        .iter()
        .any(|witness| witness.trait_declaration_name == "Show"));

    let missing = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
trait Boxed<T> { type Item: Show<Item> = T; fn value(input: T) -> Item; }
impl Boxed<Int64> for Int64 { fn value(input: Int64) -> Int64 = input }
fn main() -> Int64 { Boxed.value(42) }
"#,
    );
    assert!(missing
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.impl.missing"));
    assert!(!missing.can_publish_mir());
}

#[test]
fn rejects_an_unused_concrete_impl_with_missing_associated_type_bounds() {
    let report = typecheck(
        r#"
trait Show<T> {}
trait Boxed<T> { type Item: Show<Item>; }
impl Boxed<Int64> for Int64 { type Item = Int64; }
fn main() -> Int64 { 42 }
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.impl.missing"));
    assert!(!report.can_publish_mir());
}

#[test]
fn rejects_associated_type_projection_cycles() {
    let report = typecheck(
        r#"
trait Cycle<T> { type Item; fn value(input: T) -> Item; }
impl Cycle<Int64> for Int64 {
  type Item = <Int64 as Cycle<Int64>>::Item;
  fn value(input: Int64) -> Int64 = input
}
fn main() -> Int64 { 0 }
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.associated_type.cycle"));
    assert!(!report.can_publish_mir());
}

#[test]
fn generic_impl_head_is_unified_with_the_call_goal() {
    let report = typecheck(
        r#"
trait Identity<T> { fn identity(value: T) -> T; }
impl<T> Identity<T> for T { fn identity(value: T) -> T = value }
fn main() -> Int64 { Identity.identity(42) }
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(serialized.contains("Identity::$g0"));
    let witness = report.mir.dict_refs[0]
        .witness
        .as_ref()
        .expect("canonical witness");
    assert_eq!(witness.schema, "reml.trait-witness/1");
    assert_eq!(witness.impl_identity, "Identity::$g0");
    assert_eq!(witness.substitution[0].parameter, "$g0");
    assert_eq!(witness.substitution[0].ty, "Int");
    assert_eq!(witness.method_slots[0].name, "identity");
}

#[test]
fn conditional_generic_impl_substitutes_nested_requirement() {
    let report = typecheck(
        r#"
type Box<T> = new { value: T }
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
impl<T> Show<Box<T>> for Box<T> where Show<T> {
  fn show(value: Box<T>) -> Int64 = 42
}
fn main() -> Int64 { Show.show(Box({ value: 42 })) }
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    let witness = report.mir.dict_refs[0]
        .witness
        .as_ref()
        .expect("conditional witness");
    assert_eq!(witness.substitution[0].ty, "Int");
    assert_eq!(witness.nested_witnesses.len(), 1);
    assert_eq!(witness.nested_witnesses[0].impl_identity, "Show::Int64");
}

#[test]
fn conditional_trait_impl_proves_immutable_without_a_runtime_dictionary() {
    let declarations = r#"
type Box<T> = new { value: T }
trait Score<T> { fn score(value: T) -> Int; }
impl<T> Score<Box<T>> for Box<T> where T: Immutable {
  fn score(value: Box<T>) -> Int = 42
}
"#;
    let accepted = typecheck(&format!(
        r#"{declarations}
fn concrete() -> Int = Score.score(Box({{ value: "値" }}))
fn bounded<T>(value: Box<T>) -> Int where T: Immutable = Score.score(value)
fn by_dictionary<T>(value: T) -> Int where T: Score<T> = Score.score(value)
fn main() -> Int = by_dictionary(Box({{ value: "値" }}))
"#
    ));
    assert!(accepted.is_success(), "{:?}", accepted.violations);
    let witnesses = accepted
        .mir
        .dict_refs
        .iter()
        .filter_map(|reference| reference.witness.as_ref())
        .collect::<Vec<_>>();
    assert!(!witnesses.is_empty());
    assert!(witnesses
        .iter()
        .all(|witness| witness.nested_witnesses.is_empty()));

    let rejected = typecheck(&format!(
        r#"{declarations}
fn bounded<T>(value: Box<T>) -> Int where T: Immutable = Score.score(value)
fn unbounded<T>(value: Box<T>) -> Int = Score.score(value)
fn main() -> Int = Score.score(Box({{ value: Slot(1) }}))
"#
    ));
    assert_eq!(
        rejected
            .violations
            .iter()
            .filter(|violation| violation.code == "typeclass.impl.missing")
            .count(),
        2,
        "{:?}",
        rejected.violations
    );
}

#[test]
fn generic_solver_witness_is_alpha_and_declaration_order_invariant() {
    let left = typecheck(
        r#"
type Box<T> = new { value: T }
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
impl<T> Show<Box<T>> for Box<T> where Show<T> {
  fn show(value: Box<T>) -> Int64 = 42
}
fn main() -> Int64 { Show.show(Box({ value: 42 })) }
"#,
    );
    let right = typecheck(
        r#"
type Box<A> = new { value: A }
trait Show<A> { fn show(value: A) -> Int64; }
impl<U> Show<Box<U>> for Box<U> where Show<U> {
  fn show(value: Box<U>) -> Int64 = 42
}
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
fn main() -> Int64 { Show.show(Box({ value: 42 })) }
"#,
    );
    assert!(left.is_success(), "left: {:?}", left.violations);
    assert!(right.is_success(), "right: {:?}", right.violations);
    let left_witness = serde_json::to_value(
        left.mir.dict_refs[0]
            .witness
            .as_ref()
            .expect("left witness"),
    )
    .expect("left witness json");
    let right_witness = serde_json::to_value(
        right.mir.dict_refs[0]
            .witness
            .as_ref()
            .expect("right witness"),
    )
    .expect("right witness json");
    assert_eq!(left_witness, right_witness);
}

#[test]
fn concrete_and_generic_impl_overlap_is_rejected() {
    let report = typecheck(
        r#"
trait Identity<T> { fn identity(value: T) -> T; }
impl<T> Identity<T> for T { fn identity(value: T) -> T = value }
impl Identity<Int64> for Int64 { fn identity(value: Int64) -> Int64 = value }
fn main() -> Int64 { 0 }
"#,
    );
    assert!(!report.is_success());
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.impl.overlap"));
}

#[test]
fn growing_generic_requirement_reports_solver_overflow() {
    let report = typecheck(
        r#"
type Box<T> = new { value: T }
trait Grow<T> { fn grow(value: T) -> Int64; }
impl<T> Grow<T> for T where Grow<Box<T>> {
  fn grow(value: T) -> Int64 = 0
}
fn main() -> Int64 { Grow.grow(42) }
"#,
    );
    assert!(!report.is_success());
    assert!(!report.can_publish_mir());
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.solver.overflow"));
    assert!(!report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.impl.missing"));
    let diagnostic = serde_json::to_string(&report.violations).expect("serialize diagnostics");
    assert!(diagnostic.contains("reml.trait-solver/1"));
    assert!(diagnostic.contains("\"reason\":\"overflow\""));
}

#[test]
fn unconstrained_impl_generic_is_rejected() {
    let report = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl<T> Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = 42 }
fn main() -> Int64 { 0 }
"#,
    );
    assert!(!report.is_success());
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.impl.unconstrained_generic"));
}

#[test]
fn generic_trait_call_preserves_dictionary_parameter_without_generated_name_error() {
    let report = typecheck(MULTI_IMPL_SOURCE);
    assert!(
        report.is_success(),
        "typecheck violations: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );

    let typed = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "use_show")
        .expect("typed use_show");
    assert_eq!(typed.dict_params.len(), 1);
    assert_eq!(typed.dict_params[0].trait_name, "Show");
    assert_eq!(typed.dict_params[0].impl_candidates.len(), 2);
    assert_eq!(typed.dict_params[0].impl_candidates[0].tag, 0);
    assert_eq!(typed.dict_params[0].impl_candidates[1].tag, 1);
    assert!(typed.dict_params[0]
        .impl_candidates
        .iter()
        .all(|candidate| !candidate.methods.is_empty()));

    let mir = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "use_show")
        .expect("MIR use_show");
    assert!(mir.params.iter().any(|param| param.name == "__dict__Show"));

    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(serialized.contains("impl__Int64__show"));
    assert!(serialized.contains("impl__Bool__show"));
    assert!(!serialized.contains("Show__show"));
    assert!(!serialized.contains("\"kind\":\"unknown\""));
}

#[test]
fn concrete_qualified_and_receiver_trait_calls_typecheck() {
    for call in ["Show.show(42)", "42.show()"] {
        let source = format!(
            r#"
trait Show<T> {{ fn show(value: T) -> Int64; }}
impl Show<Int64> for Int64 {{ fn show(value: Int64) -> Int64 = value }}
fn main() -> Int64 {{ {call} }}
"#
        );
        let report = typecheck(&source);
        assert!(
            report.is_success(),
            "{call}: {:?}",
            report
                .violations
                .iter()
                .map(|violation| (&violation.code, &violation.message))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn impl_declarations_are_checked_against_the_trait_contract() {
    let cases = [
        (
            r#"
type Local = new Int64
impl Ghost<Local> for Local { fn haunt(value: Local) -> Int64 = 0 }
fn main() -> Int64 { 0 }
"#,
            "typeclass.trait.unknown",
        ),
        (
            r#"
trait Pair<T> { fn first(value: T) -> Int64; fn second(value: T) -> Int64; }
impl Pair<Int64> for Int64 { fn first(value: Int64) -> Int64 = value }
fn main() -> Int64 { 0 }
"#,
            "typeclass.impl.method_missing",
        ),
        (
            r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Bool) -> Bool = value }
fn main() -> Int64 { 0 }
"#,
            "typeclass.impl.signature_mismatch",
        ),
        (
            r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64, Bool> for Int64 { fn show(value: Int64) -> Int64 = value }
fn main() -> Int64 { 0 }
"#,
            "typeclass.trait.generic_arity_mismatch",
        ),
    ];

    for (source, expected) in cases {
        let report = typecheck(source);
        let codes = report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>();
        assert!(codes.contains(&expected), "expected {expected}: {codes:?}");
        assert!(!report.can_publish_mir(), "{expected} must fail closed");
    }
}

#[test]
fn impl_method_generic_names_are_alpha_equivalent() {
    let report = typecheck(
        r#"
trait Mapper<T> { fn choose<U>(value: T, other: U) -> U; }
impl Mapper<Int64> for Int64 {
  fn choose<V>(value: Int64, other: V) -> V = other
}
fn main() -> Int64 { Mapper.choose(1, 42) }
"#,
    );
    assert!(
        report.is_success(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn impl_method_effect_is_part_of_the_contract() {
    let report = typecheck(
        r#"
trait Emit<T> { fn emit(value: T) -> Int64 !{io}; }
impl Emit<Int64> for Int64 { fn emit(value: Int64) -> Int64 = value }
fn main() -> Int64 { 0 }
"#,
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "typeclass.impl.signature_mismatch"));
    assert!(!report.can_publish_mir());
}

#[test]
fn associated_type_default_override_is_supported() {
    let report = typecheck(
        r#"
trait Boxed<T> { type Item = T; fn value(input: T) -> T; }
impl Boxed<Int64> for Int64 { type Item = Int64; fn value(input: Int64) -> Int64 = input }
fn main() -> Int64 { 0 }
"#,
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert!(report
        .mir
        .impls
        .values()
        .any(|implementation| implementation
            .associated_types
            .iter()
            .any(|associated| associated.name == "Item" && associated.ty == "Int64")));
}

#[test]
fn default_method_satisfies_the_impl_method_set() {
    let report = typecheck(
        r#"
trait Label<T> {
  fn base(value: T) -> Int64;
  fn label(value: T) -> Int64 { base(value) }
}
impl Label<Int64> for Int64 { fn base(value: Int64) -> Int64 = value }
fn main() -> Int64 { Label.label(42) }
"#,
    );
    assert!(
        report.is_success(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    assert!(report
        .mir
        .functions
        .iter()
        .any(|function| function.name == "impl__Int64__label"));
}

#[test]
fn unused_where_obligation_is_checked_at_the_call_site() {
    let report = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
fn accept<T>(value: T) -> T where Show<T> { value }
fn main() -> Bool { accept(true) }
"#,
    );
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert_eq!(
        codes,
        vec!["typeclass.obligation.missing"],
        "{:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    assert!(!report.can_publish_mir());

    let accept = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "accept")
        .expect("typed accept");
    let scheme = &report.typed_module.schemes[accept.scheme_id.expect("scheme id")];
    assert_eq!(scheme.trait_obligations.len(), 1);
    assert_eq!(scheme.trait_obligations[0].trait_name, "Show");
}

#[test]
fn trait_diagnostic_json_contains_structured_requirement_cause() {
    let report = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
fn require_show<T>(value: T) -> Int64 where Show<T> { 42 }
fn main() -> Int64 { require_show(true) }
"#,
    );
    let value = serde_json::to_value(&report.violations).expect("serialize violations");
    let note = &value[0]["notes"][0];
    assert_eq!(note["trait_requirement"]["schema_version"], 1);
    assert_eq!(note["trait_requirement"]["trait_name"], "Show");
    assert_eq!(note["trait_requirement"]["target"], "Bool");
    assert_eq!(note["trait_cause"], "missing_witness");
    assert!(note["trait_candidates"].as_array().is_some());
}

#[test]
fn trait_level_where_is_an_impl_requirement() {
    let report = typecheck(
        r#"
trait Marker<T> { fn mark(value: T) -> Int64; }
trait Fold<T> where Marker<T> { fn fold(value: T) -> Int64; }
impl Fold<Int64> for Int64 { fn fold(value: Int64) -> Int64 = value }
fn main() -> Int64 { Fold.fold(42) }
"#,
    );
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert_eq!(codes, vec!["typeclass.impl.missing"]);
    assert!(!report.can_publish_mir());
}

#[test]
fn recursive_impl_requirements_accept_a_concrete_nested_witness() {
    let report = typecheck(
        r#"
trait Marker<T> { fn mark(value: T) -> Int64; }
trait Show<T> { fn show(value: T) -> Int64; }
impl Marker<Int64> for Int64 { fn mark(value: Int64) -> Int64 = value }
impl Show<Int64> for Int64 where Marker<Int64> {
  fn show(value: Int64) -> Int64 = value
}
fn main() -> Int64 { Show.show(42) }
"#,
    );
    assert!(
        report.is_success(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn recursive_impl_requirements_fail_closed_when_nested_witness_is_missing() {
    let report = typecheck(
        r#"
trait Marker<T> { fn mark(value: T) -> Int64; }
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 where Marker<Bool> {
  fn show(value: Int64) -> Int64 = value
}
fn main() -> Int64 { Show.show(42) }
"#,
    );
    assert_eq!(
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>(),
        vec!["typeclass.impl.missing"]
    );
    assert!(!report.can_publish_mir());
}

#[test]
fn recursive_impl_requirement_cycle_fails_closed() {
    let report = typecheck(
        r#"
trait Marker<T> { fn mark(value: T) -> Int64; }
trait Show<T> { fn show(value: T) -> Int64; }
impl Marker<Int64> for Int64 where Show<Int64> {
  fn mark(value: Int64) -> Int64 = value
}
impl Show<Int64> for Int64 where Marker<Int64> {
  fn show(value: Int64) -> Int64 = value
}
fn main() -> Int64 { Show.show(42) }
"#,
    );
    assert_eq!(
        report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>(),
        vec!["typeclass.solver.cycle"]
    );
    assert!(!report.can_publish_mir());
}

#[test]
fn constrained_function_value_is_eta_expanded_with_a_dictionary() {
    let report = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
impl Show<Bool> for Bool { fn show(value: Bool) -> Int64 = if value then 1 else 0 }
fn use_show<T>(value: T) -> Int64 where Show<T> { Show.show(value) }
fn apply<T, U>(f: fn(T) -> U, value: T) -> U { f(value) }
fn main() -> Int64 { apply(use_show, 42) }
"#,
    );
    assert!(
        report.is_success(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(serialized.contains("__trait_value_0"));
    assert!(
        !serialized.contains("\"value\":-1"),
        "canonical proof must select a valid dictionary tag: {serialized}"
    );
    assert!(!serialized.contains("expects 2 arguments"));
}

#[test]
fn constrained_function_value_missing_dictionary_fails_before_mir() {
    let report = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
fn use_show<T>(value: T) -> Int64 where Show<T> { Show.show(value) }
fn apply<T, U>(f: fn(T) -> U, value: T) -> U { f(value) }
fn main() -> Int64 { apply(use_show, true) }
"#,
    );
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert_eq!(codes, vec!["typeclass.obligation.missing"]);
    assert!(!report.can_publish_mir());
}

#[test]
fn constrained_function_alias_preserves_obligation_and_dictionary() {
    for (value, expected_success) in [("42", true), ("\"no\"", false)] {
        let source = format!(
            r#"
trait Show<T> {{ fn show(value: T) -> Int64; }}
impl Show<Int64> for Int64 {{ fn show(value: Int64) -> Int64 = value }}
impl Show<Bool> for Bool {{ fn show(value: Bool) -> Int64 = if value then 1 else 0 }}
fn use_show<T>(value: T) -> Int64 where Show<T> {{ Show.show(value) }}
fn apply<T, U>(f: fn(T) -> U, value: T) -> U {{ f(value) }}
fn main() -> Int64 {{ let f = use_show; apply(f, {value}) }}
"#
        );
        let report = typecheck(&source);
        if expected_success {
            assert!(
                report.is_success(),
                "{:?}",
                report
                    .violations
                    .iter()
                    .map(|violation| (&violation.code, &violation.message))
                    .collect::<Vec<_>>()
            );
            let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
            assert!(serialized.contains("__trait_value_0"));
        } else {
            assert!(report
                .violations
                .iter()
                .any(|violation| violation.code == "typeclass.obligation.missing"));
            assert!(!report.can_publish_mir());
        }
    }
}

#[test]
fn constrained_function_return_is_eta_expanded_with_a_dictionary() {
    let report = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
impl Show<Bool> for Bool { fn show(value: Bool) -> Int64 = if value then 1 else 0 }
fn use_show<T>(value: T) -> Int64 where Show<T> { Show.show(value) }
fn get() -> fn(Int64) -> Int64 { use_show }
fn main() -> Int64 { get()(42) }
"#,
    );
    assert!(
        report.is_success(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(serialized.contains("__trait_value_0"));
    assert!(
        !serialized.contains("\"value\":-1"),
        "returned constrained function must capture a proof-derived tag: {serialized}"
    );
}

#[test]
fn constrained_function_return_missing_dictionary_fails_before_mir() {
    let report = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
fn use_show<T>(value: T) -> Int64 where Show<T> { Show.show(value) }
fn get() -> fn(Bool) -> Int64 { use_show }
fn main() -> Int64 { get()(true) }
"#,
    );
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert_eq!(codes, vec!["typeclass.obligation.missing"]);
    assert!(!report.can_publish_mir());
}

#[test]
fn constrained_function_alias_can_be_captured_by_a_closure() {
    let report = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
impl Show<Bool> for Bool { fn show(value: Bool) -> Int64 = if value then 1 else 0 }
fn use_show<T>(value: T) -> Int64 where Show<T> { Show.show(value) }
fn main() -> Int64 {
  let f = use_show;
  let g = |value: Int64| -> Int64 { f(value) };
  g(42)
}
"#,
    );
    assert!(
        report.is_success(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(serialized.contains("__dict__Show"));
}

#[test]
fn constrained_recursive_call_forwards_the_dictionary() {
    let report = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
fn repeat_show<T>(value: T, count: Int64) -> Int64 where Show<T> {
  if count <= 1 then Show.show(value)
  else Show.show(value) + repeat_show(value, count - 1)
}
fn main() -> Int64 { repeat_show(14, 3) }
"#,
    );
    assert!(
        report.is_success(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(serialized.contains("__dict__Show"));
    assert!(!serialized.contains("expects 3 arguments, got 2"));
}

#[test]
fn constrained_mutual_calls_forward_the_dictionary() {
    let report = typecheck(
        r#"
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
fn even_show<T>(value: T, count: Int64) -> Int64 where Show<T> {
  if count <= 0 then Show.show(value) else odd_show(value, count - 1)
}
fn odd_show<T>(value: T, count: Int64) -> Int64 where Show<T> {
  if count <= 0 then Show.show(value) else even_show(value, count - 1)
}
fn main() -> Int64 { even_show(42, 2) }
"#,
    );
    assert!(
        report.is_success(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(serialized.contains("__dict__Show"));
    assert!(!serialized.contains("expects 3 arguments, got 2"));
}

#[test]
fn full_trait_arguments_distinguish_impl_identity() {
    let report = typecheck(
        r#"
trait Convert<A, B> { fn convert(value: A) -> B; }
impl Convert<Int64, Int64> for Int64 { fn convert(value: Int64) -> Int64 = value }
impl Convert<Int64, Bool> for Int64 { fn convert(value: Int64) -> Bool = true }
fn main() -> Int64 { Convert.convert(42) }
"#,
    );
    assert!(
        report.is_success(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    let names = report
        .mir
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .filter(|name| name.contains("convert"))
        .collect::<Vec<_>>();
    assert_eq!(names.len(), 2);
    assert_ne!(names[0], names[1]);
    let witness = report
        .typed_module
        .dict_refs
        .iter()
        .find_map(|dict_ref| dict_ref.witness.as_ref())
        .expect("selected Convert witness");
    assert_eq!(witness.self_type, "Int");
    assert_eq!(witness.explicit_args, vec!["Int", "Int"]);
    assert!(witness.trait_identity.contains("Convert"));
}

#[test]
fn missing_qualified_and_receiver_impls_fail_with_trait_diagnostics_only() {
    for (call, expected) in [
        ("Show.show(42)", "typeclass.impl.missing"),
        ("42.show()", "typeclass.method.missing"),
    ] {
        let source = format!(
            r#"
trait Show<T> {{ fn show(value: T) -> Int64; }}
fn main() -> Int64 {{ {call} }}
"#
        );
        let report = typecheck(&source);
        let codes = report
            .violations
            .iter()
            .map(|violation| violation.code)
            .collect::<Vec<_>>();
        assert_eq!(codes, vec![expected], "{call}: {codes:?}");
        let messages = report
            .violations
            .iter()
            .map(|violation| violation.message.as_str())
            .collect::<Vec<_>>();
        assert!(messages.iter().all(|message| !message.contains("__")));
    }
}

#[test]
fn same_trait_constraints_for_two_targets_keep_two_dictionary_parameters() {
    let report = typecheck(SAME_TRAIT_TWO_TARGETS_SOURCE);
    assert!(
        report.is_success(),
        "typecheck violations: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
    let function = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "show_pair")
        .expect("typed show_pair");
    assert_eq!(function.dict_params.len(), 2);
    assert_ne!(function.dict_params[0].name, function.dict_params[1].name);
    assert_eq!(
        function
            .dict_params
            .iter()
            .map(|param| param.param_index)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    let serialized = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(!serialized.contains("\"kind\":\"unknown\""));
}

#[test]
fn unresolved_impl_requirement_is_not_accepted_as_a_dispatch_candidate() {
    let report = typecheck(UNRESOLVED_IMPL_REQUIREMENT_SOURCE);
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert_eq!(
        codes,
        vec![
            "typeclass.impl.unconstrained_generic",
            "typeclass.impl.missing"
        ]
    );
    assert!(!report.can_publish_mir());
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.message.contains("Show")));
}

#[test]
fn ambiguous_impl_does_not_continue_with_the_first_candidate() {
    let report = typecheck(AMBIGUOUS_IMPL_SOURCE);
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert_eq!(
        codes,
        vec!["typeclass.impl.duplicate", "typeclass.impl.ambiguous"]
    );
    assert!(!report.can_publish_mir());
    assert!(report
        .violations
        .iter()
        .all(|violation| !violation.message.contains("impl__")));
}

#[test]
fn alias_equivalent_impl_targets_are_duplicate_and_ambiguous() {
    let report = typecheck(
        r#"
type alias Count = Int64
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
impl Show<Count> for Count { fn show(value: Count) -> Int64 = value + 1 }
fn main() -> Int64 { Show.show(42) }
"#,
    );
    let codes = report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect::<Vec<_>>();
    assert_eq!(
        codes,
        vec!["typeclass.impl.duplicate", "typeclass.impl.ambiguous"]
    );
    assert!(!report.can_publish_mir());
}

#[test]
fn newtype_target_has_distinct_trait_identity_from_wrapped_type() {
    let report = typecheck(
        r#"
type UserId = new Int64
trait Show<T> { fn show(value: T) -> Int64; }
impl Show<Int64> for Int64 { fn show(value: Int64) -> Int64 = value }
impl Show<UserId> for UserId { fn show(value: UserId) -> Int64 = 7 }
fn show_user(value: UserId) -> Int64 { Show.show(value) }
fn main() -> Int64 { Show.show(42) }
"#,
    );
    assert!(
        report.is_success(),
        "newtypeはラップ元と別のimplを持てる: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn impl_method_may_spell_self_and_self_items_like_the_trait() {
    let sources = [
        // `&self` expands to `self: &Self` on both sides.
        r#"
type N = | N(Int64)
trait P { fn show(&self) -> Int64; }
impl P for N { fn show(&self) -> Int64 = 7 }
fn main() -> Int64 { N(1).show() }
"#,
        r#"
type R = {v: Int64}
trait P { fn show(&self) -> Int64; }
impl P for R { fn show(&self) -> Int64 = self.v }
fn read(r: R) -> Int64 = r.show()
fn main() -> Int64 { read({v: 7}) }
"#,
        r#"
trait P { fn show(&self) -> Int64; }
impl P for int { fn show(&self) -> Int64 = 7 }
impl P for string { fn show(&self) -> Int64 = 7 }
fn main() -> Int64 { 0 }
"#,
        r#"
type N = | N(Int64)
trait P { fn pick(a: Self, b: Self) -> Self; }
impl P for N { fn pick(a: Self, b: Self) -> Self = b }
fn main() -> Int64 { match P.pick(N(1), N(7)) with | N(v) -> v }
"#,
        r#"
type N = | N(Int64)
trait P { type Item; fn put(a: Self, x: Self.Item) -> Self.Item; }
impl P for N { type Item = Int64; fn put(a: Self, x: Self.Item) -> Self.Item = x }
fn main() -> Int64 { P.put(N(1), 7) }
"#,
        // The impl may also write out the types that `Self` and `Self.Item` stand for.
        r#"
type N = | N(Int64)
trait P { type Item; fn put(a: Self, x: Self.Item) -> Self.Item; }
impl P for N { type Item = Int64; fn put(a: N, x: Int64) -> Int64 = x }
fn main() -> Int64 { P.put(N(1), 7) }
"#,
    ];

    for source in sources {
        let report = typecheck(source);
        assert!(
            report.violations.is_empty() && report.can_publish_mir(),
            "{source}: {:?}",
            report
                .violations
                .iter()
                .map(|violation| (&violation.code, &violation.message))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn impl_method_types_differing_from_self_are_rejected_without_printing_the_body() {
    let cases = [
        r#"
type N = | N(Int64)
trait P { fn put(a: Self, b: Self) -> Int64; }
impl P for N { fn put(a: N, b: Int64) -> Int64 = 4242 }
"#,
        r#"
type N = | N(Int64)
trait P { fn show(&self) -> Int64; }
impl P for N { fn show(self: Self) -> Int64 = 4242 }
"#,
        r#"
type N = | N(Int64)
trait P { fn show(&self) -> Int64; }
impl P for N { fn show(self: &Int64) -> Int64 = 4242 }
"#,
        r#"
type N = | N(Int64)
trait P { type Item; fn get(a: Self) -> Self.Item; }
impl P for N { type Item = Int64; fn get(a: Self) -> Bool = 4242 }
"#,
    ];

    for case in cases {
        let source = format!("{case}fn main() -> Int64 {{ 0 }}\n");
        let report = typecheck(&source);
        let mismatch = report
            .violations
            .iter()
            .find(|violation| violation.code == "typeclass.impl.signature_mismatch")
            .unwrap_or_else(|| panic!("{source}: expected a signature mismatch"));
        assert!(!mismatch.message.contains("4242"), "{}", mismatch.message);
        assert!(!report.can_publish_mir(), "{source} must fail closed");
    }
}

#[test]
fn ref_self_methods_accept_owned_receivers_in_both_call_forms() {
    let sources = [
        r#"
trait P { fn show(&self) -> Int64; }
impl P for int { fn show(&self) -> Int64 = 7 }
impl P for string { fn show(&self) -> Int64 = self.len() }
fn read(x: int, s: string) -> Int64 = x.show() + P.show(x) + s.show() + P.show(s)
fn main() -> Int64 { read(1, "a") + 1.show() + P.show("a") }
"#,
        r#"
type N = | N(Int64)
trait P { fn show(&self) -> Int64; }
impl P for N { fn show(&self) -> Int64 = 7 }
fn main() -> Int64 { let n = N(1); n.show() + P.show(n) + P.show(N(2)) }
"#,
        r#"
type Box<T> = | Box(T)
trait P { fn show(&self) -> Int64; }
impl<T> P for Box<T> { fn show(&self) -> Int64 = 7 }
fn main() -> Int64 { Box(1).show() + P.show(Box(true)) }
"#,
        r#"
type Box<T> = | Box(T)
impl<T> Box<T> { fn show(&self) -> Int64 = 7 }
fn main() -> Int64 { Box(1).show() }
"#,
        r#"
type R = {v: Int64}
trait P { fn show(&self) -> Int64; fn get(self: Self) -> Int64; }
impl P for R { fn show(&self) -> Int64 = self.v fn get(self: Self) -> Int64 = self.v }
fn main() -> Int64 { let r = {v: 7}; r.show() + P.show({v: 7}) + {v: 7}.show() + P.get({v: 7}) }
"#,
        r#"
trait P<T> { fn show(&self) -> Int64; }
impl P<int> for int { fn show(&self) -> Int64 = 7 }
fn use_p<T>(x: T) -> Int64 where P<T> { x.show() + P.show(x) }
fn main() -> Int64 { use_p(1) }
"#,
        r#"
type N = | N(Int64)
trait P { type Item; fn put(a: Self, x: Item) -> Item; }
impl P for N { type Item = Int64; fn put(a: Self, x: Item) -> Item = x }
fn main() -> Int64 { P.put(N(1), 7) }
"#,
    ];

    for source in sources {
        let report = typecheck(source);
        assert!(
            report.violations.is_empty() && report.can_publish_mir(),
            "{source}: {:?}",
            report
                .violations
                .iter()
                .map(|violation| (&violation.code, &violation.message))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn ref_self_methods_still_require_an_implementation_for_the_receiver() {
    for call in ["P.show(true)", "true.show()", "P.show({w: 1})"] {
        let source = format!(
            r#"
type R = {{v: Int64}}
trait P {{ fn show(&self) -> Int64; }}
impl P for int {{ fn show(&self) -> Int64 = 7 }}
impl P for R {{ fn show(&self) -> Int64 = self.v }}
fn main() -> Int64 {{ {call} }}
"#
        );
        let report = typecheck(&source);
        assert!(!report.can_publish_mir(), "{call} must fail closed");
    }
}
