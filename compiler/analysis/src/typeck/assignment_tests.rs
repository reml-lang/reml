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
            "fn suspend(slot: &Slot<int>) {
               yield 1
               yield slot.value
             }",
            "ownership.storage.borrow_suspends",
        ),
        (
            "fn sharing(slot: &write Slot<int>) -> Slot<int> = base.builtin.slot.share(slot)",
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
         fn freeze<T>(slot: &Slot<T>) -> T where T: Immutable, T: Shareable = base.builtin.slot.freeze(slot)
         fn tree(slot: &Slot<Chain<string>>) -> Chain<string> = freeze(slot)
         fn record(buffer: &Buffer<{ name: string }>) -> List<{ name: string }> =
           base.builtin.buffer.freeze(buffer)
         fn read(view: &ReadView<string>) -> string = view[0]
         fn len(view: &ReadView<Slot<int>>) -> int = base.builtin.read_view.len(view)",
    );
    assert!(accepted.can_publish_mir(), "{:?}", accepted.violations);

    for (source, code) in [
        (
            "type Chain<T> = Link(T, Chain<T>) | End
             fn freeze(slot: &Slot<Chain<Slot<int>>>) -> Chain<Slot<int>> =
               base.builtin.slot.freeze(slot)",
            "typeclass.obligation.missing",
        ),
        (
            "fn read(view: &ReadView<Option<Slot<int>>>) -> Option<Slot<int>> = view[0]",
            "typeclass.obligation.missing",
        ),
        (
            "fn freeze<T>(slot: &Slot<T>) -> T = base.builtin.slot.freeze(slot)",
            "typeclass.obligation.missing",
        ),
        (
            "fn freeze(slot: &Slot<Slot<int>>) -> Slot<int> where Slot<int>: Immutable =
               base.builtin.slot.freeze(slot)",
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
            "fn escaping(buffer: &Buffer<int>) -> ReadView<int> = base.builtin.buffer.view(buffer)",
            "ownership.storage.share_requires_owner",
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

#[test]
fn files_cannot_be_used_after_they_are_passed_to_a_function() {
    const PRELUDE: &str = "use std.io as IO
        type Handle = File
        type Entry = { file: File, size: int }
        trait Peek { fn peek(self: Self) -> int }
        impl Peek for File { fn peek(self: File) -> int = 1 }
        impl Peek for int { fn peek(self: int) -> int = self }
        fn take(file: File) -> int = 1
        fn take_handle(file: Handle) -> int = 1
        fn first<R: Reader>(reader: R) -> bool = match reader.read_exact(1) with
          | .Ok(_) -> true
          | .Err(_) -> false
        fn same<T>(value: T) -> T = value
        fn sized(entry: Entry) -> int = entry.size
        fn peeks<T: Peek>(value: T) -> int = value.peek() + value.peek()
        fn twice<R: Reader>(reader: R) { let _ = first(reader); let _ = first(reader); () }
        fn held<R: Reader>(reader: Option<R>) { match reader with
          | .Some(inner) -> { let _ = first(inner); let _ = first(inner); () }
          | .None -> () }\n";
    let used_after_move = |source: &str| {
        let parsed = crate::parser::ParserDriver::parse(source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report = crate::typeck::TypecheckDriver::infer_module(
            parsed.value.as_ref(),
            &crate::typeck::TypecheckConfig::default(),
        );
        let codes = report.violations.iter().map(|item| item.code);
        let codes = codes.collect::<Vec<_>>();
        assert!(
            codes
                .iter()
                .all(|code| *code == "ownership.unique.use_after_move"),
            "{source}: {:?}",
            report.violations
        );
        codes.len()
    };
    // 渡した後に使うと拒否する。総称関数の本体は、`File` を渡したときだけ調べる。
    for body in [
        "let _ = first(file); let _ = first(file);",
        "let _ = take(file); let _ = take(file);",
        "let _ = take_handle(file); let _ = take_handle(file);",
        "let _ = first(file); let _ = IO.stream.read_exact(file, 1);",
        "let _ = first(file); let _ = file.read_exact(1);",
        "let other = file; let _ = first(other); let _ = first(file);",
        "let _ = first(same(file)); let _ = first(file);",
        "let _ = IO.stream.close(file); let _ = first(file);",
        "let _ = first(file); let read = () => first(file);",
        "for _ in 0..2 { let _ = first(file); }",
        "if true { let _ = first(file); } else { () }; let _ = first(file);",
        "let entry = { file: file, size: 1 }; let _ = sized(entry); let _ = first(file);",
        "let (inner, _) = (file, 1); let _ = first(inner); let _ = first(inner);",
        "match Some(file) with | .Some(inner) -> { let _ = first(inner); let _ = first(inner); () } | .None -> ();",
        "let _ = file.peek(); let _ = file.peek();",
        "let _ = peeks(file);",
        "twice(file);",
        "held(Some(file));",
    ] {
        let source = format!("{PRELUDE}fn probe(file: File, reader: Reader, data: bytes) {{ {body}\n () }}");
        assert!(used_after_move(&source) > 0, "{source}");
    }
    // 借りる操作、分かれた枝、共有する入れ物、再代入は続けて使える。
    for body in [
        "",
        "let _ = IO.stream.read_exact(file, 1); let _ = file.read_exact(1); let _ = first(file);",
        "let _ = IO.sync_all(file); let _ = IO.sync_data(file); let _ = first(file);",
        "let _ = IO.stream.write_all(file, data); let _ = file.flush(); let _ = take(file);",
        "let _ = IO.json.read(file); let _ = IO.json.read(file); let _ = take(file);",
        "let _ = IO.stream.copy(reader, file); let _ = IO.stream.copy(reader, file); let _ = file.flush();",
        "if true { let _ = first(file); } else { let _ = take(file); };",
        "let read = () => first(file); let _ = read(); let _ = read();",
        "let entry = { file: file, size: 1 }; let _ = sized(entry); let _ = sized(entry);",
        "let _ = peeks(2);",
        "twice(reader);",
    ] {
        let source = format!("{PRELUDE}fn probe(file: File, reader: Reader, data: bytes) {{ {body}\n () }}");
        assert_eq!(used_after_move(&source), 0, "{source}");
    }
    let source = format!(
        "{PRELUDE}fn probe(file: File, next: File) {{
           var current = file; let _ = first(current); current = next; let _ = first(current); () }}"
    );
    assert_eq!(used_after_move(&source), 0, "{source}");
}

#[test]
fn borrowed_streams_can_be_read_but_not_kept() {
    const PRELUDE: &str = "use std.io as IO
        use std.io.binary as Binary
        type Log = File
        type Entry = { file: File, size: int }
        type Counted = new int
        impl Reader for Counted {
          fn read(self: Counted, buf: &write Buffer<u8>) -> Result<int, IoError> !{io, write, panic, read} { Ok(0) }
          fn read_exact(self: Counted, size: int) -> Result<bytes, IoError> !{io, write} { Ok(std.text.utf8.encode(\"a\")) }
        }
        fn pull(file: &write File) -> int { let _ = file.read_exact(1); 1 }
        fn pull_log(file: &write Log) -> int = pull(file)
        fn pull_any<R: Reader>(reader: &write R) -> int { let _ = IO.stream.read_exact(reader, 1); 1 }
        fn pull_counted(reader: &write Counted) -> int = pull_any(reader)
        fn push<W: Writer>(writer: &write W, data: bytes) -> int { let _ = writer.write(data); 1 }
        fn both<R: Reader, W: Writer>(reader: &write R, writer: &write W) -> int = 1
        fn plain<T>(value: &write T) -> int = 1
        fn number(value: &write int) -> int = 1
        fn shared(file: &File) -> int = 1
        fn take(file: File) -> int = 1
        fn take_any<R: Reader>(reader: R) -> int = 1
        fn call(file: &write File, action: (&write File) -> int) -> int = action(file)\n";
    let codes = |parameters: &str, body: &str| {
        let source = format!("{PRELUDE}fn probe{parameters} {{ {body}\n () }}");
        let parsed = crate::parser::ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let report = crate::typeck::TypecheckDriver::infer_module(
            parsed.value.as_ref(),
            &crate::typeck::TypecheckConfig::default(),
        );
        let codes = report.violations.iter().map(|item| item.code);
        codes.collect::<Vec<_>>()
    };
    const OWNED: &str = "(file: File, other: File, counted: Counted, reader: Reader, data: bytes)";
    const BORROWED: &str = "(file: &write File, other: &write File, data: bytes)";
    const GENERIC: &str = "<R: Reader, W: Writer>(reader: &write R, writer: &write W, data: bytes)";
    // 値をそのまま渡して借りる。呼び出しの後は、読み書きも所有権の移動もできる。
    for (parameters, body) in [
        (OWNED, "let _ = pull(file); let _ = pull_any(file); let _ = pull_log(file); let _ = take(file);"),
        (OWNED, "let _ = pull_any(reader); let _ = pull_any(counted); let _ = pull_counted(counted);"),
        (OWNED, "let _ = both(file, other); let _ = push(file, data); let _ = file.flush();"),
        (OWNED, "let _ = call(file, pull); let _ = call(file, pull_any); let _ = call(file, (item) => pull(item));"),
        (OWNED, "let entry = { file: file, size: 1 }; let _ = pull(entry.file); let _ = pull(entry.file);"),
        (OWNED, "for _ in 0..2 { let _ = pull(file); }; let read = () => pull(file); let _ = read();"),
        (BORROWED, "let _ = file.read_exact(1); let _ = file.write(data); let _ = file.flush();"),
        (BORROWED, "let _ = IO.stream.read(file, 1); let _ = IO.stream.write(file, data); let _ = IO.stream.write_all(file, data); let _ = IO.stream.flush(file);"),
        (BORROWED, "let _ = IO.stream.copy(file, other); let _ = IO.stream.copy(other, file);"),
        (BORROWED, "let _ = IO.sync_all(file); let _ = IO.sync_data(file); let _ = IO.json.read(file);"),
        (BORROWED, "let _: Result<u8, DecodeError> = Binary.read(file, Endian.Big); let _ = Binary.write(file, 1 as u8, Endian.Big);"),
        (BORROWED, "let _ = pull(file); let _ = pull_any(file); let _ = both(file, other); let _ = call(file, pull);"),
        (BORROWED, "for _ in 0..2 { let _ = pull(file); }; if true { let _ = pull(file); } else { () };"),
        (GENERIC, "let _ = reader.read_exact(1); let _ = writer.write(data); let _ = writer.flush();"),
        (GENERIC, "let _ = IO.stream.copy(reader, writer); let _ = pull_any(reader); let _ = both(reader, writer);"),
        (GENERIC, "let _: Result<u8, DecodeError> = Binary.read(reader, Endian.Big); let _ = IO.json.read(reader);"),
    ] {
        assert_eq!(codes(parameters, body), [""; 0], "{parameters}: {body}");
    }
    const ESCAPE: &str = "ownership.storage.borrow_escape";
    const CONFLICT: &str = "ownership.storage.borrow_conflict";
    const MOVED: &str = "ownership.unique.use_after_move";
    const MISMATCH: &str = "type.mismatch";
    const MISSING: &str = "typeclass.obligation.missing";
    // 閉じる、所有権を渡す、保存する、捕捉する操作には使えない。
    for (parameters, body, expected) in [
        (BORROWED, "let _ = IO.stream.close(file);", MISSING),
        (BORROWED, "let _ = file.close();", MISSING),
        (BORROWED, "let _ = take(file);", ESCAPE),
        (BORROWED, "let _ = take_any(file);", MISSING),
        (BORROWED, "let _ = IO.buffered(file, 16);", ESCAPE),
        (BORROWED, "let kept = file;", ESCAPE),
        (BORROWED, "let entry = { file: file, size: 1 };", ESCAPE),
        (BORROWED, "let read = () => pull(file);", ESCAPE),
        (BORROWED, "let read = () => file.read_exact(1);", ESCAPE),
        (BORROWED, "let _ = both(file, file);", CONFLICT),
        (GENERIC, "let _ = take_any(reader);", MISSING),
        (GENERIC, "let kept = reader;", ESCAPE),
        (GENERIC, "let read = () => pull_any(reader);", ESCAPE),
        (GENERIC, "let _ = writer.read_exact(1);", ""),
        (OWNED, "let _ = both(file, file);", CONFLICT),
        (OWNED, "let _ = take(file); let _ = pull(file);", MOVED),
        (OWNED, "let _ = take(file); let _ = pull_any(file);", MOVED),
        // 読み書きできない型と、読み取り専用の借用は、これまでどおり渡せない。
        (OWNED, "let _ = plain(file);", MISMATCH),
        (OWNED, "let _ = number(1);", MISMATCH),
        (OWNED, "let _ = pull_any(1);", MISSING),
        (OWNED, "let _ = shared(file);", MISMATCH),
        ("(file: &File)", "let _ = pull(file);", MISMATCH),
        (
            "(file: &File)",
            "let _ = IO.stream.read_exact(file, 1);",
            MISSING,
        ),
    ] {
        let codes = codes(parameters, body);
        assert!(
            codes
                .iter()
                .any(|code| expected.is_empty() || *code == expected),
            "{parameters}: {body}: {codes:?}"
        );
    }
}
