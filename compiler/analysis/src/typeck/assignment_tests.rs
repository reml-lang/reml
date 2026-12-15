#[test]
fn array_elements_do_not_become_assignable_through_mutable_bindings() {
    use crate::parser::ParserDriver;
    use crate::typeck::{TypecheckConfig, TypecheckDriver};

    for declaration in ["let", "var"] {
        let source = format!("fn probe() {{ {declaration} xs = [1, 2]; xs[0] = 9; () }}");
        let result = ParserDriver::parse(&source);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        let report =
            TypecheckDriver::infer_module(result.value.as_ref(), &TypecheckConfig::default());
        assert!(!report.can_publish_mir());
        assert!(
            report
                .violations
                .iter()
                .any(|violation| { violation.code == "language.collection.immutable_assignment" }),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn mutable_storage_uses_the_receiver_type_instead_of_binding_mutability() {
    use crate::parser::ParserDriver;
    use crate::typeck::{TypecheckConfig, TypecheckDriver};

    let report = |source: &str| {
        let result = ParserDriver::parse(source);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        TypecheckDriver::infer_module(result.value.as_ref(), &TypecheckConfig::default())
    };
    let accepted = report(
        "fn probe() -> Int {
            let slot = Slot(1)
            let buffer = Buffer([2, 3])
            slot.value = buffer[0]
            buffer[0] = slot.value + 40
            buffer[0]
        }",
    );
    assert!(accepted.can_publish_mir(), "{:?}", accepted.violations);
    for source in [
        "fn probe() { let slot = Slot(1); slot.value = true; () }",
        "fn probe() { let buffer = Buffer([1]); buffer[0] = true; () }",
        "fn probe() { var record = { value: 1 }; record.value = 42; () }",
        "fn probe(slot: Slot<Str>) -> Str = slot.value",
        "fn probe(buffer: Buffer<Int>) { buffer[false] = 42; () }",
    ] {
        let rejected = report(source);
        assert!(
            !rejected.can_publish_mir(),
            "{source}: {:?}",
            rejected.violations
        );
    }
}

#[test]
fn mutable_storage_distinguishes_moves_and_call_borrows() {
    use crate::parser::ParserDriver;
    use crate::typeck::{TypecheckConfig, TypecheckDriver};

    let report = |source: &str| {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
    };
    let accepted = report(
        "fn read(slot: &Slot<Int>) -> Int = slot.value
         fn update(slot: &mut Slot<Int>) { slot.value = read(slot) + 1 }
         fn probe() -> Int {
           let slot = Slot(40)
           let record = { slot: slot }
           update(record.slot)
           update(record.slot)
           record.slot.value
         }",
    );
    assert!(accepted.can_publish_mir(), "{:?}", accepted.violations);

    for (source, code) in [
        (
            "fn probe() -> Int { let a = Slot(1); let b = a; a.value + b.value }",
            "ownership.unique.use_after_move",
        ),
        (
            "fn consume(b: Buffer<Int>) -> Int = b[0]
             fn probe() -> Int { let b = Buffer([1]); let _ = consume(b); b[0] }",
            "ownership.unique.use_after_move",
        ),
        (
            "fn consume(s: Slot<Int>) -> Int = s.value
             fn probe() { let s = Slot(1); s.value = consume(s) }",
            "ownership.storage.borrow_conflict",
        ),
        (
            "fn touch(a: &mut Slot<Int>, b: &Slot<Int>) { a.value = b.value }
             fn probe() { let s = Slot(1); touch(s, s) }",
            "ownership.storage.borrow_conflict",
        ),
        (
            "fn read_only(slot: &Slot<Int>) { slot.value = 42 }",
            "type.mismatch",
        ),
        (
            "fn escape(slot: &Slot<Int>) -> &Slot<Int> = slot",
            "ownership.storage.borrow_escape",
        ),
        (
            "fn relay<T>(value: T) -> T = value
             fn escape(slot: &Slot<Int>) -> &Slot<Int> = relay(slot)",
            "ownership.storage.borrow_escape",
        ),
        (
            "fn suspend(slot: &Slot<Int>, pending: Future<Int>) -> Int {
               let _ = await pending
               slot.value
             }",
            "ownership.storage.borrow_suspends",
        ),
        (
            "fn sharing(slot: &mut Slot<Int>) -> Slot<Int> = std.collections.slot.share(slot)",
            "ownership.storage.share_requires_owner",
        ),
        (
            "fn receive(left: &mut Slot<Int>, right: &Slot<Int>) {}
             @no_panic
             fn forward(left: &mut Slot<Int>, right: &Slot<Int>) { receive(left, right) }",
            "effects.contract.no_panic",
        ),
    ] {
        let rejected = report(source);
        assert!(!rejected.can_publish_mir(), "{source}");
        assert!(
            rejected
                .violations
                .iter()
                .any(|violation| violation.code == code),
            "{source}: {:?}",
            rejected.violations
        );
    }
}

#[test]
fn snapshots_require_structurally_immutable_values() {
    use crate::parser::ParserDriver;
    use crate::typeck::{TypecheckConfig, TypecheckDriver};

    let report = |source: &str| {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
    };
    let accepted = report(
        "type Chain<T> = Link(T, Chain<T>) | End
         fn freeze<T>(slot: &Slot<T>) -> T where T: Immutable = std.collections.slot.freeze(slot)
         fn tree(slot: &Slot<Chain<Str>>) -> Chain<Str> = freeze(slot)
         fn record(buffer: &Buffer<{ name: Str }>) -> List<{ name: Str }> =
           std.collections.buffer.freeze(buffer)
         fn read(view: &ReadView<Str>) -> Str = view[0]
         fn len(view: &ReadView<Slot<Int>>) -> Int = std.collections.read_view.len(view)",
    );
    assert!(accepted.can_publish_mir(), "{:?}", accepted.violations);

    for (source, code) in [
        (
            "type Chain<T> = Link(T, Chain<T>) | End
             fn freeze(slot: &Slot<Chain<Slot<Int>>>) -> Chain<Slot<Int>> =
               std.collections.slot.freeze(slot)",
            "typeclass.obligation.missing",
        ),
        (
            "fn read(view: &ReadView<Option<Slot<Int>>>) -> Option<Slot<Int>> = view[0]",
            "typeclass.obligation.missing",
        ),
        (
            "fn freeze<T>(slot: &Slot<T>) -> T = std.collections.slot.freeze(slot)",
            "typeclass.obligation.missing",
        ),
        (
            "fn freeze(slot: &Slot<Bytes>) -> Bytes = std.collections.slot.freeze(slot)",
            "typeclass.obligation.missing",
        ),
        (
            "fn freeze(slot: &Slot<Slot<Int>>) -> Slot<Int> where Slot<Int>: Immutable =
               std.collections.slot.freeze(slot)",
            "typeclass.obligation.missing",
        ),
        (
            "type Hidden = Hidden(Slot<Int>)
             impl Immutable for Hidden {}",
            "type.immutable.sealed",
        ),
        (
            "fn write(view: ReadView<Int>) { view[0] = 42 }",
            "language.collection.immutable_assignment",
        ),
        (
            "fn escaping(buffer: &Buffer<Int>) -> ReadView<Int> = std.collections.buffer.view(buffer)",
            "ownership.storage.share_requires_owner",
        ),
    ] {
        let rejected = report(source);
        assert!(!rejected.can_publish_mir(), "{source}");
        assert!(
            rejected.violations.iter().any(|violation| violation.code == code),
            "{source}: {:?}",
            rejected.violations
        );
    }
}
