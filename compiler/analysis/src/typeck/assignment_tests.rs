#[test]
fn only_local_mutable_fixed_arrays_accept_element_assignment() {
    use crate::parser::ParserDriver;
    use crate::typeck::{TypecheckConfig, TypecheckDriver};

    for (body, code) in [
        ("var xs = [1, 2]; xs[0] = 9;", None),
        ("var xs = [1.0, 2.0]; xs[1] = 9.0;", None),
        ("var xs = [[1, 2], [3, 4]]; xs[1][0] = 9;", None),
        (
            "let xs = [1, 2]; xs[0] = 9;",
            Some("language.collection.immutable_assignment"),
        ),
        (
            "let xs = [[1, 2], [3, 4]]; xs[1][0] = 9;",
            Some("language.collection.immutable_assignment"),
        ),
        (
            "var xs = [\"a\", \"b\"]; xs[0] = \"c\";",
            Some("language.collection.immutable_assignment"),
        ),
        (
            "var xs = [1, 2]; xs[2] = 9;",
            Some("language.collection.index_out_of_bounds"),
        ),
        ("var xs = [1, 2]; xs[0] = true;", Some("type.mismatch")),
    ] {
        let source = format!("fn probe() {{ {body} () }}");
        let result = ParserDriver::parse(&source);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        let report =
            TypecheckDriver::infer_module(result.value.as_ref(), &TypecheckConfig::default());
        let codes: Vec<_> = report.violations.iter().map(|item| item.code).collect();
        assert_eq!(codes, Vec::from_iter(code), "{source}");
        assert_eq!(report.can_publish_mir(), code.is_none(), "{source}");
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
        "fn probe() -> int {
            let slot = Slot(1)
            let buffer = Buffer([2, 3])
            slot.value = buffer[0]
            buffer[0] = slot.value + 40
            buffer[0]
        }",
    );
    assert!(accepted.can_publish_mir(), "{:?}", accepted.violations);
    for (source, code) in [
        (
            "fn probe() { let slot = Slot(1); slot.value = true; () }",
            "type.mismatch",
        ),
        (
            "fn probe() { let buffer = Buffer([1]); buffer[0] = true; () }",
            "type.mismatch",
        ),
        (
            "fn probe() { var record = { value: 1 }; record.value = 42; () }",
            "language.record.immutable_assignment",
        ),
        (
            "fn probe(slot: Slot<string>) -> string = slot.value",
            "typeclass.obligation.missing",
        ),
        (
            "fn probe(buffer: Buffer<int>) { buffer[false] = 42; () }",
            "type.mismatch",
        ),
    ] {
        let rejected = report(source);
        assert!(!rejected.can_publish_mir(), "{source}");
        assert!(
            rejected.violations.iter().any(|item| item.code == code),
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
        "fn read(slot: &Slot<int>) -> int = slot.value
         fn update(slot: &write Slot<int>) { slot.value = read(slot) + 1 }
         fn probe() -> int {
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
            "fn probe() -> int { let a = Slot(1); let b = a; a.value + b.value }",
            "ownership.unique.use_after_move",
        ),
        (
            "fn consume(b: Buffer<int>) -> int = b[0]
             fn probe() -> int { let b = Buffer([1]); let _ = consume(b); b[0] }",
            "ownership.unique.use_after_move",
        ),
        (
            "fn consume(s: Slot<int>) -> int = s.value
             fn probe() { let s = Slot(1); s.value = consume(s) }",
            "ownership.storage.borrow_conflict",
        ),
        (
            "fn touch(a: &write Slot<int>, b: &Slot<int>) { a.value = b.value }
             fn probe() { let s = Slot(1); touch(s, s) }",
            "ownership.storage.borrow_conflict",
        ),
        (
            "fn read_only(slot: &Slot<int>) { slot.value = 42 }",
            "type.mismatch",
        ),
        (
            "fn escape(slot: &Slot<int>) -> &Slot<int> = slot",
            "ownership.storage.borrow_escape",
        ),
        (
            "fn relay<T>(value: T) -> T = value
             fn escape(slot: &Slot<int>) -> &Slot<int> = relay(slot)",
            "ownership.storage.borrow_escape",
        ),
        (
            "fn suspend(slot: &Slot<int>, pending: Future<int>) -> int {
               let _ = await pending
               slot.value
             }",
            "ownership.storage.borrow_suspends",
        ),
        (
            "fn sharing(slot: &write Slot<int>) -> Slot<int> = std.collections.slot.share(slot)",
            "ownership.storage.share_requires_owner",
        ),
        (
            "fn receive(left: &write Slot<int>, right: &Slot<int>) {}
             @no_panic
             fn forward(left: &write Slot<int>, right: &Slot<int>) { receive(left, right) }",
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
         fn freeze<T>(slot: &Slot<T>) -> T where T: Immutable, T: Shareable = std.collections.slot.freeze(slot)
         fn tree(slot: &Slot<Chain<string>>) -> Chain<string> = freeze(slot)
         fn record(buffer: &Buffer<{ name: string }>) -> List<{ name: string }> =
           std.collections.buffer.freeze(buffer)
         fn read(view: &ReadView<string>) -> string = view[0]
         fn len(view: &ReadView<Slot<int>>) -> int = std.collections.read_view.len(view)",
    );
    assert!(accepted.can_publish_mir(), "{:?}", accepted.violations);

    for (source, code) in [
        (
            "type Chain<T> = Link(T, Chain<T>) | End
             fn freeze(slot: &Slot<Chain<Slot<int>>>) -> Chain<Slot<int>> =
               std.collections.slot.freeze(slot)",
            "typeclass.obligation.missing",
        ),
        (
            "fn read(view: &ReadView<Option<Slot<int>>>) -> Option<Slot<int>> = view[0]",
            "typeclass.obligation.missing",
        ),
        (
            "fn freeze<T>(slot: &Slot<T>) -> T = std.collections.slot.freeze(slot)",
            "typeclass.obligation.missing",
        ),
        (
            "fn freeze(slot: &Slot<Slot<int>>) -> Slot<int> where Slot<int>: Immutable =
               std.collections.slot.freeze(slot)",
            "typeclass.obligation.missing",
        ),
        (
            "type Hidden = Hidden(Slot<int>)
             impl Immutable for Hidden {}",
            "type.immutable.sealed",
        ),
        (
            "fn write(view: ReadView<int>) { view[0] = 42 }",
            "language.collection.immutable_assignment",
        ),
        (
            "fn escaping(buffer: &Buffer<int>) -> ReadView<int> = std.collections.buffer.view(buffer)",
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

/// 標準の一意所有型と同じ名前でも、自作の型は共有できる。標準の型の検査は変わらない。
#[test]
fn program_types_named_like_unique_owners_are_shared() {
    let infer = |source: &str| {
        let parsed = crate::parser::ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        crate::typeck::TypecheckDriver::infer_module(
            parsed.value.as_ref(),
            &crate::typeck::TypecheckConfig::default(),
        )
    };
    for name in [
        "Iter",
        "Generator",
        "Continuation",
        "MutexGuard",
        "ReadGuard",
        "WriteGuard",
        "Buffer",
        "Box",
    ] {
        let report = infer(&format!(
            "type {name}<T> = | {name}(T, string)
             fn read(value: {name}<int>) -> int = match value with | {name}(n, tag) -> n
             fn probe(value: {name}<int>) -> int {{ let other = value; read(value) + read(other) }}"
        ));
        assert!(report.can_publish_mir(), "{name}: {:?}", report.violations);
    }
    for name in [
        "Permit",
        "Client",
        "Child",
        "ProcessHandle",
        "MappedMemory",
        "SharedMemory",
        "File",
    ] {
        let report = infer(&format!(
            "type {name} = | {name}(int)
             fn read(value: {name}) -> int = match value with | {name}(n) -> n
             fn probe(value: {name}) -> int {{ let other = value; read(value) + read(other) }}"
        ));
        assert!(report.can_publish_mir(), "{name}: {:?}", report.violations);
    }
    // 標準の所有型と、それを持つ自作の型は、移動を検査し続ける。
    for source in [
        "fn probe(value: Iter<int>) { let a = value; let b = value; () }",
        "fn probe(value: Permit) { let a = value; let b = value; () }",
        "type Client = | Client(Permit)
         fn probe(value: Client) { let a = value; let b = value; () }",
    ] {
        let report = infer(source);
        assert!(
            report
                .violations
                .iter()
                .any(|item| item.code == "ownership.unique.use_after_move"),
            "{source}: {:?}",
            report.violations
        );
    }
}
