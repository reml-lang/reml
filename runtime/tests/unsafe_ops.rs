use reml_runtime::runtime::unsafe_ops::{
    addr_of, addr_of_mut, audited_unsafe_block, bounds_check, cast, cast_mut, check_alignment,
    copy_nonoverlapping, copy_to, debug_repr, fill, from_int, from_option, log_unsafe_operation,
    read_unaligned, require_non_null, span_from_raw_parts, span_split_at, take_unsafe_audit_events,
    write_unaligned, MutPtr, Ptr, UnsafeContext, UnsafeErrorKind, UnsafeOperation,
    UnsafeOperationType,
};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[path = "../src/test_threads.rs"]
mod test_threads;

#[test]
fn require_non_null_rejects_null_pointer() {
    let err = require_non_null::<u8>(Ptr::null()).expect_err("null must fail");
    assert_eq!(err.kind, UnsafeErrorKind::NullPointer);
}

#[test]
fn copying_dropping_and_promoting_null_ptr_tokens_preserve_pointee_ownership() {
    let value = 42_u64;
    let ptr = addr_of(&value);
    let copied_addr = {
        let copied = ptr;
        copied.addr()
    };
    assert_eq!(
        ptr.addr(),
        copied_addr,
        "copy must preserve address identity"
    );
    assert_eq!(ptr.addr(), addr_of(&value).addr(), "drop must be a no-op");

    let promoted = require_non_null(ptr).expect("non-null pointer must promote");
    assert_eq!(from_option(Some(promoted)).addr(), ptr.addr());
    let null = from_option::<u64>(None);
    assert!(null.is_null());
    assert_eq!(
        require_non_null(null)
            .expect_err("null promotion must fail")
            .kind,
        UnsafeErrorKind::NullPointer
    );
}

#[test]
fn span_split_at_reports_out_of_bounds_with_diagnostic() {
    let bytes = [10_u8, 11, 12, 13];
    let span = span_from_raw_parts(addr_of(&bytes[0]), bytes.len()).expect("span should build");
    let err = span_split_at(span, bytes.len() + 1).expect_err("out of bounds must fail");
    assert_eq!(err.kind, UnsafeErrorKind::OutOfBounds);
    assert_eq!(err.diagnostic_code(), Some("unsafe.span.out_of_bounds"));
}

#[test]
fn bounds_check_reports_out_of_bounds() {
    let byte = 1_u8;
    let err = bounds_check(addr_of(&byte), 8, (0, 4)).expect_err("must report bounds error");
    assert_eq!(err.kind, UnsafeErrorKind::OutOfBounds);
    assert_eq!(err.diagnostic_code(), Some("unsafe.span.out_of_bounds"));
}

#[test]
fn alignment_and_debug_repr_are_reachable() {
    let value = 42_u32;
    let ptr = addr_of(&value);
    assert!(check_alignment(ptr));
    let repr = debug_repr(ptr);
    assert!(repr.starts_with("0x"));
}

#[test]
fn misaligned_pointer_is_detected() {
    let value = 100_u32;
    let addr = addr_of(&value).addr();
    // SAFETY: This intentionally constructs a misaligned address for the test.
    let ptr = unsafe { from_int::<u32>(addr + 1) };
    assert!(!check_alignment(ptr));
}

#[test]
fn unaligned_read_and_write_round_trip_copy_values() {
    let mut bytes = [0_u8; 8];
    let byte_ptr = addr_of_mut(&mut bytes[1]);
    // SAFETY: The eight-byte buffer has room for a u32 starting at offset one.
    let write_ptr = unsafe { cast_mut::<u8, u32>(byte_ptr) };
    // SAFETY: The unaligned write uses that same valid byte range.
    unsafe { write_unaligned(write_ptr, 0x1234_5678_u32) }.expect("write");
    // SAFETY: Cast the pointer to the same written range for reading.
    let read_ptr = unsafe { cast::<u8, u32>(addr_of(&bytes[1])) };
    // SAFETY: The unaligned read uses the four bytes just initialized.
    let value = unsafe { read_unaligned(read_ptr) }.expect("read");
    assert_eq!(value, 0x1234_5678);
}

#[test]
fn copy_to_allows_overlap_and_nonoverlapping_copy_and_fill_update_ranges() {
    let mut overlap = [1_u32, 2, 3, 4];
    // SAFETY: The three-element ranges belong to the same array, and copy_to allows overlap.
    unsafe { copy_to(addr_of(&overlap[0]), addr_of_mut(&mut overlap[1]), 3) }
        .expect("overlap copy");
    assert_eq!(overlap, [1, 1, 2, 3]);

    let source = [7_u32, 8, 9];
    let mut destination = [0_u32; 3];
    // SAFETY: Equal-length ranges in separate allocations cannot overlap.
    unsafe {
        copy_nonoverlapping(
            addr_of(&source[0]),
            addr_of_mut(&mut destination[0]),
            source.len(),
        )
    }
    .expect("nonoverlap copy");
    assert_eq!(destination, source);
    // SAFETY: The entire destination range is writable.
    unsafe { fill(addr_of_mut(&mut destination[0]), 5_u32, destination.len()) }.expect("fill");
    assert_eq!(destination, [5, 5, 5]);
}

#[test]
fn raw_memory_failure_prevents_writes_and_drops_consumed_values_once() {
    struct DropProbe(Arc<AtomicUsize>);
    impl Drop for DropProbe {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    let drops = Arc::new(AtomicUsize::new(0));
    // SAFETY: This tests the contract that a null pointer is rejected before dereference.
    let error = unsafe { write_unaligned(MutPtr::null(), DropProbe(drops.clone())) }
        .expect_err("null must fail");
    assert_eq!(error.kind, UnsafeErrorKind::NullPointer);
    assert_eq!(drops.load(Ordering::SeqCst), 1);

    // SAFETY: A null source is rejected before copying.
    let error =
        unsafe { copy_to::<u32>(Ptr::null(), MutPtr::null(), 1) }.expect_err("null copy must fail");
    assert_eq!(error.kind, UnsafeErrorKind::NullPointer);
}

#[test]
fn audited_unsafe_block_records_minimum_metadata() {
    let _ = take_unsafe_audit_events();
    let value = audited_unsafe_block("span.check", || 7_i64);
    assert_eq!(value, 7);

    let events = take_unsafe_audit_events();
    assert!(!events.is_empty(), "audit event should be recorded");
    let matched = events.iter().any(|event| {
        event
            .envelope
            .metadata
            .get("event.kind")
            .and_then(|v| v.as_str())
            == Some("unsafe.operation")
            && event
                .envelope
                .metadata
                .get("operation")
                .and_then(|v| v.as_str())
                == Some("span.check")
            && event
                .envelope
                .metadata
                .get("audit_id")
                .and_then(|v| v.as_str())
                .is_some()
    });
    assert!(matched, "expected unsafe.operation metadata");
}

#[test]
fn log_unsafe_operation_records_context_fields() {
    let _ = take_unsafe_audit_events();
    let operation = UnsafeOperation {
        operation_type: UnsafeOperationType::ForeignCall,
        memory_address: Some(4096),
        size: Some(64),
        stack_trace: Vec::new(),
    };
    let context = UnsafeContext {
        ptr_label: Some("ffi.buffer".to_string()),
        audit_id: Some("unsafe-audit-1".to_string()),
        ..UnsafeContext::default()
    };
    log_unsafe_operation(operation, context);

    let events = take_unsafe_audit_events();
    assert!(!events.is_empty(), "audit event should be recorded");
    let matched = events.iter().any(|event| {
        event
            .envelope
            .metadata
            .get("operation")
            .and_then(|v| v.as_str())
            == Some("foreign_call")
            && event
                .envelope
                .metadata
                .get("ptr_label")
                .and_then(|v| v.as_str())
                == Some("ffi.buffer")
            && event
                .envelope
                .metadata
                .get("audit_id")
                .and_then(|v| v.as_str())
                == Some("unsafe-audit-1")
            && event
                .envelope
                .metadata
                .get("address")
                .and_then(|v| v.as_u64())
                == Some(4096)
            && event.envelope.metadata.get("size").and_then(|v| v.as_u64()) == Some(64)
    });
    assert!(matched, "expected context metadata");
}
