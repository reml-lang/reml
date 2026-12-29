use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

#[test]
fn accepts_nested_c_structs_with_scalar_and_fixed_array_aliases() {
    let report = check(
        r#"
pub struct Reading { z: u8, value: u32 }
type alias Samples = [Reading; 2]
type alias Count = u16
struct Packet { count: Count, samples: Samples, ratio: f64 }
type alias Input = Reading

fn offset() -> MemoryOffset = type(MemoryLayout<Input>).offset_of("value")

fn value(reading: Reading) -> u32 {
  let changed = reading.{ value: 42 }
  match changed with | { value, .. } -> value
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let reading = report
        .mir
        .c_structs
        .iter()
        .find(|decl| decl.name == "Reading")
        .unwrap();
    assert_eq!(
        reading
            .fields
            .iter()
            .map(|field| field.name.as_str())
            .collect::<Vec<_>>(),
        ["z", "value"]
    );
    let packet = report
        .mir
        .c_structs
        .iter()
        .find(|decl| decl.name == "Packet")
        .unwrap();
    assert!(matches!(
        &packet.fields[1].ty,
        reml_contracts::target_layout::c_struct::CStructFieldType::Array { element, length: 2 }
            if matches!(element.as_ref(), reml_contracts::target_layout::c_struct::CStructFieldType::Struct { name } if name == "Reading")
    ));
    let offset = report
        .mir
        .functions
        .iter()
        .find(|func| func.name == "offset")
        .unwrap();
    assert!(offset.exprs.iter().any(|expr| matches!(
        &expr.kind,
        reml_frontend::semantics::mir::MirExprKind::Identifier { ident }
            if ident.name == "type(MemoryLayout<Reading>)::offset_of(value)" && expr.ty == "MemoryOffset"
    )));
}

#[test]
fn rejects_invalid_c_struct_declarations_even_when_unused() {
    for (source, code) in [
        ("struct Empty {}", "type.struct.empty"),
        (
            "struct Generic<T> { item: T }",
            "type.struct.generic_unsupported",
        ),
        (
            "struct Defaulted { item: i32 = 1 }",
            "type.struct.field_default_unsupported",
        ),
        (
            "struct Duplicate { item: u8, item: u32 }",
            "type.struct.duplicate_field",
        ),
        (
            "struct EmptyArray { items: [i32; 0] }",
            "type.struct.zero_length_array",
        ),
        (
            "struct Text { item: string }",
            "type.struct.field_type_unsupported",
        ),
        (
            "type Wrapped = new string\nstruct Packet { item: Wrapped }",
            "type.struct.field_type_unsupported",
        ),
        (
            "struct Recursive { item: Recursive }",
            "type.struct.recursive_layout",
        ),
        (
            "type alias Tail = [B; 2]\nstruct A { tail: Tail }\nstruct B { head: A }",
            "type.struct.recursive_layout",
        ),
    ] {
        let report = check(source);
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == code),
            "{source}: {code}: {:?}",
            report.violations,
        );
    }
}

#[test]
fn c_pointer_fields_keep_a_typed_address_and_allow_self_reference() {
    let report = check(
        r#"
use std.interop.c.pointer as C
struct Node { value: i32, next: Option<CMutPtr<Node>> }
type alias Head = Option<CMutPtr<Node>>
extern "C" { fn get_head() -> Head; fn verify_head(head: Option<CPtr<Node>>) -> i32; }
fn empty() -> Node { Node { value: 0, next: C.null_mut() } }
unsafe fn read(head: CMutPtr<Node>) -> i32 { unsafe { C.load_unchecked(head).value } }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert!(matches!(
        &report.mir.c_structs[0].fields[1].ty,
        reml_contracts::target_layout::c_struct::CStructFieldType::Pointer { target, mutable: true, nullable: true }
            if target == "Node"
    ));
    assert_eq!(
        report
            .mir
            .externs
            .iter()
            .find(|item| item.name == "get_head")
            .unwrap()
            .return_type,
        "Option<CMutPtr<Node>>"
    );
}

/// 関数ポインタの欄は、自分の型へのポインタを引数に持てる。
#[test]
fn function_pointer_fields_keep_their_signature() {
    use reml_contracts::target_layout::c_struct::CStructFieldType::FunctionPointer;

    let report = check(
        r#"
use std.interop.c.function.FnPtr
type alias Next = Option<FnPtr<(CMutPtr<Node>,), ()>>
struct Node { visit: FnPtr<(CMutPtr<Node>,), ()>, next: Next }
fn touch(node: CMutPtr<Node>) -> () { () }
fn full() -> Node { Node { visit: touch, next: Some(touch) } }
fn empty() -> Node { full().{ next: None } }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let expected = "std.interop.c.function.FnPtr<Tuple<CMutPtr<Node>>, Unit>";
    for (field, optional) in report.mir.c_structs[0].fields.iter().zip([false, true]) {
        assert!(
            matches!(&field.ty, FunctionPointer { signature, nullable }
                if signature == expected && *nullable == optional),
            "{field:?}"
        );
    }
}

#[test]
fn c_pointer_dereference_checks_permissions_and_pointee_type() {
    for (source, code) in [
        (
            "use std.interop.c.pointer as C\nfn read(p: CPtr<i32>) -> i32 { C.load_unchecked(p) }",
            "native.unsafe_required",
        ),
        (
            "use std.interop.c.pointer as C\nfn read(p: CPtr<i32>) -> i32 { let load = C.load_unchecked; load(p) }",
            "type.c_pointer.operation_requires_direct_call",
        ),
        (
            "unsafe fn write(p: CPtr<i32>) -> () { unsafe { std.interop.c.pointer.store_unchecked(p, 1 as i32) } }",
            "type.mismatch",
        ),
        (
            "unsafe fn read(p: CPtr<string>) -> string { unsafe { std.interop.c.pointer.load_unchecked(p) } }",
            "type.c_pointer.pointee_unsupported",
        ),
        ("struct Node { next: Ptr<Node> }", "type.struct.field_type_unsupported"),
        (
            "use std.interop.c.function.FnPtr\nstruct Hooks { call: Option<Option<FnPtr<(), ()>>> }",
            "type.struct.field_type_unsupported",
        ),
        (
            "use std.interop.c.function.FnPtr\nstruct Hooks { call: FnPtr<(string,), ()> }",
            "ffi.contract.function_pointer_signature",
        ),
    ] {
        let report = check(source);
        assert!(
            report.violations.iter().any(|diagnostic| diagnostic.code == code),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn generic_c_pointer_access_requires_a_c_value() {
    let prefix = "use std.interop.c.pointer as C\nstruct Pair { a: u8, b: u32 }\n\
        type alias Shared = Pair\n\
        unsafe fn read<T: CValue>(p: CPtr<T>) -> T = unsafe C.load_unchecked(p)\n\
        unsafe fn put<T>(p: CMutPtr<T>, value: T) -> () where T: CValue = unsafe C.store_unchecked(p, value)\n";
    for source in [
        "unsafe fn relay<U: CValue>(p: CMutPtr<U>) -> U = unsafe { let value = read(p); put(p, value); value }",
        "unsafe fn probe(p: CPtr<Shared>) -> Pair = unsafe read(p)",
        "unsafe fn probe(p: CPtr<bool>) -> bool = unsafe read(p)",
        "unsafe fn probe(p: CPtr<Option<CPtr<Pair>>>) -> Option<CPtr<Pair>> = unsafe read(p)",
        "unsafe fn probe<T>(p: CPtr<CPtr<T>>) -> CPtr<T> = unsafe C.load_unchecked(p)",
    ] {
        let report = check(&format!("{prefix}{source}"));
        assert!(report.violations.is_empty(), "{source}: {:?}", report.violations);
    }
    for (source, code) in [
        ("unsafe fn probe<T>(p: CPtr<T>) -> T = unsafe C.load_unchecked(p)", "type.c_pointer.pointee_unsupported"),
        ("unsafe fn probe<T: Copy>(p: CPtr<T>) -> T = unsafe read(p)", "type.c_pointer.pointee_unsupported"),
        ("unsafe fn probe(p: CPtr<string>) -> string = unsafe read(p)", "type.c_pointer.pointee_unsupported"),
        ("unsafe fn probe(p: CMutPtr<List<int>>, value: List<int>) -> () = unsafe put(p, value)", "type.c_pointer.pointee_unsupported"),
        ("trait CValue { fn size(self) -> int }", "type.c_value.sealed"),
        ("impl CValue for Pair {}", "type.c_value.sealed"),
    ] {
        let report = check(&format!("{prefix}{source}"));
        assert!(
            report.violations.iter().any(|diagnostic| diagnostic.code == code),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn c_pointer_offset_and_cast_check_permissions_and_target_type() {
    let prefix = "use std.interop.c.pointer as C\nfn take(p: CPtr<u8>) -> () = ()\n";
    for source in [
        "unsafe fn probe<T: CValue>(p: CMutPtr<T>, n: int) -> CMutPtr<T> = unsafe C.offset_mut(p, -n)",
        "unsafe fn probe(p: CMutPtr<i32>) -> CPtr<i32> = unsafe C.offset(p, 1)",
        "fn probe(p: CPtr<i32>) -> () = { let bytes = C.cast(p); take(bytes) }",
        "fn probe<T, U>(p: CMutPtr<T>) -> CMutPtr<U> = C.cast_mut(p)",
        "fn probe() -> (CPtr<i32>) -> CPtr<u8> = p => C.cast(p)",
    ] {
        let report = check(&format!("{prefix}{source}"));
        assert!(report.violations.is_empty(), "{source}: {:?}", report.violations);
    }
    for (source, code) in [
        ("fn probe(p: CPtr<i32>) -> CPtr<i32> = C.offset(p, 1)", "native.unsafe_required"),
        ("fn probe(p: CMutPtr<i32>) -> CMutPtr<i32> = C.offset_mut(p, 1)", "native.unsafe_required"),
        ("fn probe(p: CPtr<i32>) -> CMutPtr<i32> = unsafe C.offset_mut(p, 1)", "type.mismatch"),
        ("fn probe(p: CPtr<i32>) -> CMutPtr<u8> = C.cast_mut(p)", "type.mismatch"),
        ("fn probe<T>(p: CPtr<T>) -> CPtr<T> = unsafe C.offset(p, 1)", "type.c_pointer.pointee_unsupported"),
        ("fn probe(p: CPtr<string>) -> CPtr<string> = unsafe C.offset(p, 1)", "type.c_pointer.pointee_unsupported"),
        ("fn probe(p: CPtr<i32>) -> () = { let q = C.cast(p); () }", "type.c_pointer.cast_target_unresolved"),
        ("fn probe<T>(p: CMutPtr<T>) -> () = { let _ = C.cast_mut(p); () }", "type.c_pointer.cast_target_unresolved"),
        ("fn probe() -> (CPtr<i32>) -> CPtr<u8> = C.cast", "type.c_pointer.operation_requires_direct_call"),
        ("fn probe() -> (CMutPtr<i32>) -> CPtr<i32> = C.as_const", "type.c_pointer.operation_requires_direct_call"),
        ("fn probe() -> (CPtr<i32>, int) -> CPtr<i32> = unsafe C.offset", "type.c_pointer.operation_requires_direct_call"),
    ] {
        let report = check(&format!("{prefix}{source}"));
        assert!(
            report.violations.iter().any(|diagnostic| diagnostic.code == code),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn atomic_c_pointer_operations_check_the_value_type_and_the_order() {
    let prefix = "use std.concurrency.atomic.MemoryOrder\nuse std.concurrency.atomic as A\n\
        use std.interop.c.pointer as C\nstruct Pair { a: u8, b: u32 }\ntype alias Word = i64\n";
    for source in [
        "fn probe(p: CPtr<Word>) -> i64 = unsafe C.atomic_load(p, MemoryOrder.Acquire)",
        "fn probe(p: CMutPtr<u8>) -> u8 = unsafe C.atomic_load(p, A.MemoryOrder.SeqCst)",
        "fn probe(p: CMutPtr<bool>) -> bool = unsafe C.atomic_exchange(p, true, MemoryOrder.AcqRel)",
        "fn probe(p: CMutPtr<Option<CMutPtr<Pair>>>) -> () = unsafe C.atomic_store(p, None, MemoryOrder.Release)",
        "fn probe(p: CMutPtr<FnPtr<(i64,), i64>>, f: FnPtr<(i64,), i64>) -> () = unsafe C.atomic_store(p, f, MemoryOrder.Relaxed)",
        "fn probe<T>(p: CMutPtr<CPtr<T>>) -> CPtr<T> = unsafe C.atomic_load(p, MemoryOrder.Acquire)",
        // 強い制約は、弱い制約を満たす。
        "fn probe<T: AtomicInteger>(p: CMutPtr<T>, v: T) -> T = unsafe { let _ = C.atomic_fetch_add(p, v, MemoryOrder.Relaxed); C.atomic_exchange(p, C.load_unchecked(p), MemoryOrder.Relaxed) }",
        "fn probe<T: AtomicValue>(p: CMutPtr<T>) -> T = unsafe { C.store_unchecked(p, C.atomic_load(p, MemoryOrder.Relaxed)); C.load_unchecked(p) }",
    ] {
        let report = check(&format!("{prefix}{source}"));
        assert!(report.violations.is_empty(), "{source}: {:?}", report.violations);
    }
    let unsupported = "type.atomic.value_unsupported";
    let literal = "type.atomic.memory_order_literal_required";
    let invalid = "type.atomic.memory_order_invalid";
    for (source, code) in [
        ("fn probe(p: CMutPtr<f64>) -> f64 = unsafe C.atomic_load(p, MemoryOrder.SeqCst)", unsupported),
        ("fn probe(p: CMutPtr<Pair>) -> Pair = unsafe C.atomic_load(p, MemoryOrder.SeqCst)", unsupported),
        ("fn probe(p: CMutPtr<string>) -> string = unsafe C.atomic_load(p, MemoryOrder.SeqCst)", unsupported),
        ("fn probe(p: CMutPtr<bool>) -> bool = unsafe C.atomic_fetch_or(p, true, MemoryOrder.SeqCst)", unsupported),
        ("fn probe(p: CMutPtr<CPtr<u8>>, v: CPtr<u8>) -> CPtr<u8> = unsafe C.atomic_fetch_add(p, v, MemoryOrder.SeqCst)", unsupported),
        ("fn probe<T: CValue>(p: CMutPtr<T>) -> T = unsafe C.atomic_load(p, MemoryOrder.SeqCst)", unsupported),
        ("fn probe<T: AtomicValue>(p: CMutPtr<T>, v: T) -> T = unsafe C.atomic_fetch_add(p, v, MemoryOrder.SeqCst)", unsupported),
        ("fn probe(p: CPtr<i64>) -> () = unsafe C.atomic_store(p, 1, MemoryOrder.SeqCst)", "type.mismatch"),
        ("fn probe(p: CMutPtr<i64>) -> i64 = C.atomic_load(p, MemoryOrder.SeqCst)", "native.unsafe_required"),
        ("fn probe() -> (CPtr<i64>, MemoryOrder) -> i64 = unsafe C.atomic_load", "type.c_pointer.operation_requires_direct_call"),
        ("fn probe(p: CMutPtr<i64>, order: MemoryOrder) -> i64 = unsafe C.atomic_load(p, order)", literal),
        ("fn probe(p: CMutPtr<i64>, weak: bool) -> i64 = unsafe C.atomic_load(p, if weak { MemoryOrder.Relaxed } else { MemoryOrder.SeqCst })", literal),
        ("fn probe(p: CMutPtr<i64>) -> i64 = unsafe C.atomic_load(p, MemoryOrder.Release)", invalid),
        ("fn probe(p: CMutPtr<i64>) -> i64 = unsafe C.atomic_load(p, MemoryOrder.AcqRel)", invalid),
        ("fn probe(p: CMutPtr<i64>) -> () = unsafe C.atomic_store(p, 1, MemoryOrder.Acquire)", invalid),
        ("fn probe(p: CMutPtr<i64>) -> () = unsafe C.atomic_store(p, 1, MemoryOrder.AcqRel)", invalid),
        ("fn probe(p: CMutPtr<i64>) -> i64 = unsafe C.atomic_compare_exchange(p, 0, 1, MemoryOrder.SeqCst, MemoryOrder.Release)", invalid),
        ("fn probe(p: CMutPtr<i64>) -> () -> i64 = () => unsafe C.atomic_load(p, MemoryOrder.Release)", invalid),
        ("trait AtomicValue { fn size(self) -> int }", "type.atomic_value.sealed"),
        ("impl AtomicInteger for Pair {}", "type.atomic_integer.sealed"),
    ] {
        let report = check(&format!("{prefix}{source}"));
        assert!(
            report.violations.iter().any(|diagnostic| diagnostic.code == code),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn values_held_for_c_keep_their_ownership_and_effects() {
    let prefix = "use std.interop.c.pointer as C\ntype Work = fn() -> int\n";
    for source in [
        "fn probe(v: Buffer<int>) -> CMutPtr<C.Held<Buffer<int>>> = C.hold(v)",
        "fn probe(p: CPtr<C.Held<Work>>) -> int = (unsafe C.read_held(p))()",
        "fn probe(p: CMutPtr<C.Held<(string, Option<CPtr<u8>>)>>) -> (string, Option<CPtr<u8>>) = unsafe { let _ = C.read_held(p); C.take_held(p) }",
        "fn probe<T>(v: T) -> T = unsafe C.take_held(C.hold(v))",
        // 共有できる値と C の値は、預けたまま読める。
        "fn probe<T: Shareable>(p: CPtr<C.Held<T>>) -> T = unsafe C.read_held(p)",
        "fn probe<T: CValue>(p: CPtr<C.Held<T>>) -> T = unsafe C.read_held(p)",
        "fn probe<T: HeldValue>(p: CPtr<C.Held<List<T>>>) -> T = (unsafe C.read_held(p))[0]",
        "fn probe(n: int) -> () !{mem} = { let _ = C.hold(n) }",
        "fn probe() -> () !{mem, io} = { let _ = C.hold(() => println(\"x\")) }",
    ] {
        let report = check(&format!("{prefix}{source}"));
        assert!(report.violations.is_empty(), "{source}: {:?}", report.violations);
    }
    let moved = "ownership.unique.use_after_move";
    let escaped = "ownership.storage.borrow_escape";
    let unreadable = "type.c_pointer.held_not_shareable";
    let opaque = "type.c_pointer.pointee_unsupported";
    let excess = "effects.contract.mismatch";
    for (source, code) in [
        (
            "fn probe(v: Buffer<int>) -> int = { let _ = C.hold(v); v.len() }",
            moved,
        ),
        (
            "fn probe(v: Buffer<int>) -> int = { let _ = C.hold(() => v.len()); v.len() }",
            moved,
        ),
        (
            "fn probe(v: &Buffer<int>) -> () = { let _ = C.hold(v) }",
            escaped,
        ),
        (
            "fn probe(v: &Buffer<int>) -> () = { let _ = C.hold(() => v.len()) }",
            escaped,
        ),
        (
            "fn probe(p: CPtr<C.Held<Buffer<int>>>) -> Buffer<int> = unsafe C.read_held(p)",
            unreadable,
        ),
        (
            "fn probe<T>(p: CPtr<C.Held<T>>) -> T = unsafe C.read_held(p)",
            unreadable,
        ),
        (
            "fn probe(p: CPtr<C.Held<int>>) -> int = unsafe C.take_held(p)",
            "type.mismatch",
        ),
        (
            "fn probe(p: CPtr<C.Held<int>>) -> int = C.read_held(p)",
            "native.unsafe_required",
        ),
        (
            "fn probe(p: CMutPtr<C.Held<int>>) -> int = C.take_held(p)",
            "native.unsafe_required",
        ),
        (
            "fn probe(p: CPtr<C.Held<int>>) -> () = unsafe { let _ = C.load_unchecked(p) }",
            opaque,
        ),
        (
            "fn probe(p: CPtr<C.Held<int>>) -> () = unsafe { let _ = C.offset(p, 1) }",
            opaque,
        ),
        (
            "fn probe() -> (int) -> CMutPtr<C.Held<int>> = C.hold",
            "type.c_pointer.operation_requires_direct_call",
        ),
        (
            "fn probe() -> () !{mem} = { let _ = C.hold(() => println(\"x\")) }",
            excess,
        ),
        (
            "fn probe() -> () !{mem} = { let f = () => println(\"x\")\n  let _ = C.hold(f) }",
            excess,
        ),
        (
            "trait HeldValue { fn size(self) -> int }",
            "type.held_value.sealed",
        ),
    ] {
        let report = check(&format!("{prefix}{source}"));
        assert!(
            report
                .violations
                .iter()
                .any(|diagnostic| diagnostic.code == code),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn c_pointer_field_access_infers_the_declared_field_type() {
    let report = check(
        r#"
use std.interop.c.pointer as C
struct Reading { code: u32 }
struct Node { value: i32, next: CMutPtr<Node>, nested: Reading }
type alias Head = CMutPtr<Node>
unsafe fn advance(head: Head) -> CMutPtr<Node> {
  unsafe {
    C.store_field_unchecked(head, "value", 42)
    let next = C.load_field_unchecked(C.as_const(head), "next")
    next
  }
}
unsafe fn reading(head: CPtr<Node>) -> Reading {
  unsafe { C.load_field_unchecked(head, "nested") }
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn c_pointer_field_access_rejects_invalid_selectors_and_access() {
    let prefix = r#"
use std.interop.c.pointer as C
struct Node { value: i32, data: i32[2] }
"#;
    for (source, code) in [
        (
            r#"fn probe(p: CPtr<Node>) -> i32 { C.load_field_unchecked(p, "value") }"#,
            "native.unsafe_required",
        ),
        (
            r#"unsafe fn probe(p: CPtr<Node>, name: string) -> i32 { unsafe { C.load_field_unchecked(p, name) } }"#,
            "type.c_pointer.field_literal_required",
        ),
        (
            r#"unsafe fn probe(p: CPtr<Node>) -> i32 { unsafe { C.load_field_unchecked(p, "missing") } }"#,
            "type.c_pointer.field_unknown",
        ),
        (
            r#"unsafe fn probe(p: CPtr<i32>) -> i32 { unsafe { C.load_field_unchecked(p, "value") } }"#,
            "type.c_pointer.struct_required",
        ),
        (
            r#"unsafe fn probe(p: CPtr<Node>) -> i32[2] { unsafe { C.load_field_unchecked(p, "data") } }"#,
            "type.c_pointer.field_type_unsupported",
        ),
        (
            r#"unsafe fn probe(p: CMutPtr<Node>) -> () { unsafe { C.store_field_unchecked(p, "value", false) } }"#,
            "type.mismatch",
        ),
        (
            r#"unsafe fn probe(p: CPtr<Node>) -> () { unsafe { C.store_field_unchecked(p, "value", 1) } }"#,
            "type.mismatch",
        ),
        (
            r#"fn probe(p: CPtr<Node>) -> i32 { let load = C.load_field_unchecked; load(p, "value") }"#,
            "type.c_pointer.operation_requires_direct_call",
        ),
    ] {
        let report = check(&format!("{prefix}\n{source}"));
        assert!(
            report
                .violations
                .iter()
                .any(|diagnostic| diagnostic.code == code),
            "{source}: {:?}",
            report.violations,
        );
    }
}

#[test]
fn c_structs_have_nominal_identity_and_offsets_require_declared_field_names() {
    let report = check(
        r#"
struct A { value: i32 }
struct B { value: i32 }
fn other(value: A) -> B = value
fn structural(value: A) -> { value: i32 } = value
fn missing() -> MemoryOffset = type(MemoryLayout<A>).offset_of("missing")
fn dynamic(field: string) -> MemoryOffset = type(MemoryLayout<A>).offset_of(field)
"#,
    );
    assert_eq!(
        report
            .violations
            .iter()
            .filter(|violation| violation.code == "type.mismatch")
            .count(),
        2,
        "{:?}",
        report.violations
    );
    assert_eq!(
        report
            .violations
            .iter()
            .filter(|violation| violation.code == "type.struct.offset_of_invalid")
            .count(),
        2,
        "{:?}",
        report.violations
    );
}

#[test]
fn c_struct_formatting_and_editor_queries_preserve_named_fields() {
    use reml_lsp::frame::{read_lsp_frame, write_lsp_frame};
    use reml_lsp::server::run_stdio_server;
    use reml_fmt::format_document_text;
    use serde_json::{json, Value};
    use std::io::Cursor;

    let source = "struct Reading {z: u8, value: u32}\nfn read(item: Reading) -> u32 = item.value\n";
    let formatted = format_document_text(source);
    let report = check(&formatted);
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let uri = "file:///workspace/reading.reml";
    let text = "struct Reading { z: u8, value: u32 }\nfn read(item: Reading) -> u32 = item.val\n";
    let mut input = Vec::new();
    for message in [
        json!({"jsonrpc":"2.0","method":"textDocument/didOpen",
               "params":{"textDocument":{"uri":uri,"languageId":"reml","version":1,"text":text}}}),
        json!({"jsonrpc":"2.0","id":1,"method":"textDocument/completion",
               "params":{"textDocument":{"uri":uri},"position":{"line":1,"character":40}}}),
        json!({"jsonrpc":"2.0","id":2,"method":"textDocument/definition",
               "params":{"textDocument":{"uri":uri},"position":{"line":1,"character":16}}}),
        json!({"jsonrpc":"2.0","method":"exit"}),
    ] {
        write_lsp_frame(&mut input, &serde_json::to_vec(&message).unwrap()).unwrap();
    }
    let mut output = Vec::new();
    run_stdio_server(&mut Cursor::new(input), &mut output).unwrap();
    let mut frames = Cursor::new(output);
    let mut responses = std::collections::BTreeMap::new();
    while let Some(bytes) = read_lsp_frame(&mut frames).unwrap() {
        let value: Value = serde_json::from_slice(&bytes).unwrap();
        if let Some(id) = value["id"].as_u64() {
            responses.insert(id, value["result"].clone());
        }
    }
    assert_eq!(responses[&1], json!([{"label":"value","kind":5}]));
    assert_eq!(
        responses[&2][0]["range"]["start"],
        json!({"line":0,"character":7})
    );
}

#[test]
fn public_c_layout_operations_accept_concrete_structs() {
    let report = check(include_str!(
        "../../../spec/boundaries/cases/layout/layout_api.reml"
    ));
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn direct_c_pointer_fields_use_the_same_operations_and_nullable_types() {
    let report = check(
        r#"
struct Node { value: i32, next: Option<CMutPtr<Node>> }
fn bump(slot: CMutPtr<Node>, next: Option<CMutPtr<Node>>) -> () = unsafe {
  let value = slot.value
  slot.value = value + 1
  slot.next = next
}
fn read(head: CMutPtr<Node>) -> CPtr<Node> = head
fn next(node: CPtr<Node>) -> Option<CPtr<Node>> = unsafe node.next
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let mir = serde_json::to_string(&report.mir).unwrap();
    assert!(mir.contains("load_field_unchecked"), "{mir}");
    assert!(mir.contains("store_field_unchecked"), "{mir}");
}

#[test]
fn direct_c_pointer_fields_enforce_safety_and_shallow_readonly_widening() {
    for (body, code) in [
        ("fn probe(p: CPtr<Node>) -> i32 = p.value", "native.unsafe_required"),
        ("fn probe(p: CMutPtr<Node>) -> () { p.value = 1 }", "native.unsafe_required"),
        ("fn probe(p: CPtr<Node>) -> () = unsafe { p.value = 1 }", "type.mismatch"),
        ("fn probe(p: CPtr<Node>) -> i32 = unsafe p.unknown", "type.c_pointer.field_unknown"),
        ("fn probe(p: CPtr<Node>) -> CMutPtr<Node> = p", "type.mismatch"),
        ("fn probe(p: CMutPtr<CMutPtr<Node>>) -> CMutPtr<CPtr<Node>> = p", "type.mismatch"),
        ("fn probe(p: Option<CPtr<Node>>) -> CPtr<Node> = p", "type.mismatch"),
    ] {
        let report = check(&format!("struct Node {{ value: i32 }}\n{body}"));
        assert!(report.violations.iter().any(|entry| entry.code == code), "{body}: {:?}", report.violations);
    }
}

#[test]
fn layout_queries_keep_type_parameters_apart_from_declarations() {
    let report = check(
        r#"
struct T { a: i64, b: i64 }
fn generic<T>(value: T) -> MemorySize = type(MemoryLayout<T>).size
fn nested<T>(value: T) -> MemorySize = type(MemoryLayout<CPtr<T>>).size
fn declared() -> MemorySize = type(MemoryLayout<T>).size
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let mir = serde_json::to_string(&report.mir).unwrap();
    assert_eq!(mir.matches("type(MemoryLayout<'t").count(), 1, "{mir}");
    assert_eq!(mir.matches("type(MemoryLayout<CPtr<'t").count(), 1, "{mir}");
    assert_eq!(
        mir.matches("type(MemoryLayout<T>)::size").count(),
        1,
        "{mir}"
    );
}
