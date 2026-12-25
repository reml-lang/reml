use super::*;
use std::sync::atomic::{AtomicI64, Ordering};

static P50_COLLECT_PUSH_COUNT: AtomicI64 = AtomicI64::new(0);
static P50_COLLECT_FAIL_AT: AtomicI64 = AtomicI64::new(-1);
static P50_MAP_RESOLVE_COUNT: AtomicI64 = AtomicI64::new(0);
static P50_FLAT_MAP_CALL_COUNT: AtomicI64 = AtomicI64::new(0);
static P50_TRY_FOLD_CALL_COUNT: AtomicI64 = AtomicI64::new(0);
static P50_LIST_PREDICATE_CALL_COUNT: AtomicI64 = AtomicI64::new(0);
static P50_LIST_MAP_CALL_COUNT: AtomicI64 = AtomicI64::new(0);
static P50_LIST_EVEN_CALL_COUNT: AtomicI64 = AtomicI64::new(0);
static P50_LIST_FOLD_CALL_COUNT: AtomicI64 = AtomicI64::new(0);
static P50_LIST_FOR_EACH_DIGITS: AtomicI64 = AtomicI64::new(0);
static P50_LIST_SORT_KEY_CALL_COUNT: AtomicI64 = AtomicI64::new(0);

#[repr(C)]
struct RemlListNode {
    head: *mut c_void,
    tail: *mut RemlListNode,
}

unsafe extern "C" {
    fn reml_closure_new(env: *mut c_void, code_ptr: *mut c_void) -> *mut c_void;
    fn reml_ctor_payload_Ok(value: *mut c_void) -> *mut c_void;
    fn reml_ctor_payload_Err(value: *mut c_void) -> *mut c_void;
    fn reml_is_ctor_Err(value: *mut c_void) -> bool;
    fn reml_is_ctor_Ok(value: *mut c_void) -> bool;
    fn List_u002Eappend(left: *mut c_void, right: *mut c_void) -> *mut c_void;
    fn List_u002Eiter(value: *mut c_void) -> *mut c_void;
    fn reml_std_collections_map_insert(
        map_ptr: *mut c_void,
        key: *mut c_void,
        value: *mut c_void,
    ) -> *mut c_void;
    fn reml_std_collections_set_empty() -> *mut c_void;
    fn reml_std_collections_set_len(set_ptr: *mut c_void) -> i64;
}

unsafe extern "C" fn p50_collect_push_callback(
    _env: *mut c_void,
    argc: i64,
    _argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 2);
    let call = P50_COLLECT_PUSH_COUNT.fetch_add(1, Ordering::SeqCst);
    if call == P50_COLLECT_FAIL_AT.load(Ordering::SeqCst) {
        return unsafe { runtime_collect_error(7, "custom collector rejected value") };
    }
    ok_result(std::ptr::null_mut())
}

unsafe extern "C" fn p50_collect_finish_callback(
    _env: *mut c_void,
    argc: i64,
    _argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    let value = unsafe { reml_box_i64(P50_COLLECT_PUSH_COUNT.load(Ordering::SeqCst)) };
    let audit = unsafe { runtime_empty_audit_envelope_record() };
    let mut fields = [value, audit];
    let outcome = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(value);
        dec_ref(audit);
    }
    outcome
}

unsafe extern "C" fn p50_map_resolve_callback(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 2);
    P50_MAP_RESOLVE_COUNT.fetch_add(1, Ordering::SeqCst);
    let base = unsafe { reml_unbox_i64(*argv) };
    let delta = unsafe { reml_unbox_i64(*argv.add(1)) };
    unsafe { reml_box_i64(base + delta) }
}

unsafe extern "C" fn p50_flat_map_callback(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    P50_FLAT_MAP_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
    let value = unsafe { reml_unbox_i64(*argv) };
    runtime_box_iter_values_owned(vec![unsafe { reml_box_i64(value) }, unsafe {
        reml_box_i64(value + 10)
    }])
}

unsafe extern "C" fn p50_try_fold_callback(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 2);
    P50_TRY_FOLD_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
    let acc = unsafe { reml_unbox_i64(*argv) };
    let value = unsafe { reml_unbox_i64(*argv.add(1)) };
    if value == 3 {
        return unsafe { reml_result_err_payload(runtime_box_string("stop")) };
    }
    ok_result(unsafe { reml_box_i64(acc + value) })
}

unsafe extern "C" fn p50_list_predicate_callback(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    P50_LIST_PREDICATE_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
    let value = unsafe { reml_unbox_i64(*argv) };
    unsafe { reml_box_bool((value == 2) as u8) }
}

unsafe extern "C" fn p50_list_map_callback(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    P50_LIST_MAP_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
    let value = unsafe { reml_unbox_i64(*argv) };
    unsafe { reml_box_i64(value * 10) }
}

unsafe extern "C" fn p50_list_even_callback(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    P50_LIST_EVEN_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
    let value = unsafe { reml_unbox_i64(*argv) };
    unsafe { reml_box_bool((value % 2 == 0) as u8) }
}

unsafe extern "C" fn p50_list_fold_callback(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 2);
    P50_LIST_FOLD_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
    let state = unsafe { reml_unbox_i64(*argv) };
    let value = unsafe { reml_unbox_i64(*argv.add(1)) };
    unsafe { reml_box_i64(state + value) }
}

unsafe extern "C" fn p50_list_for_each_callback(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    let value = unsafe { reml_unbox_i64(*argv) };
    let previous = P50_LIST_FOR_EACH_DIGITS.load(Ordering::SeqCst);
    P50_LIST_FOR_EACH_DIGITS.store(previous * 10 + value, Ordering::SeqCst);
    std::ptr::null_mut()
}

unsafe extern "C" fn p50_list_sort_key_callback(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    assert_eq!(argc, 1);
    P50_LIST_SORT_KEY_CALL_COUNT.fetch_add(1, Ordering::SeqCst);
    let value = unsafe { reml_unbox_i64(*argv) };
    unsafe { reml_box_i64(value % 10) }
}

fn reml_test_str(text: &str) -> crate::parse::ffi::reml_string_t {
    crate::parse::ffi::reml_string_t {
        data: text.as_ptr(),
        length: text.len() as i64,
    }
}

unsafe fn collect_i64_list(list: *mut c_void) -> Vec<i64> {
    let mut values = Vec::new();
    let mut node = list as *mut RemlListNode;
    while !node.is_null() {
        values.push(unsafe { reml_unbox_i64((*node).head) });
        node = unsafe { (*node).tail };
    }
    values
}

unsafe fn collect_string_list(list: *mut c_void) -> Vec<String> {
    let mut values = Vec::new();
    for ptr in unsafe { runtime_collect_ptr_list(list) } {
        let value = unsafe { reml_unbox_string(ptr) };
        let bytes = unsafe { std::slice::from_raw_parts(value.data, value.length as usize) };
        values.push(String::from_utf8_lossy(bytes).into_owned());
    }
    values
}

unsafe fn collect_outcome_value(result: *mut c_void) -> *mut c_void {
    let outcome = unsafe { reml_ctor_payload_Ok(result) } as *const RemlRecord;
    assert!(!outcome.is_null());
    assert_eq!(unsafe { (*outcome).field_count }, 2);
    unsafe { *(*outcome).values }
}

#[path = "mini_lisp_facade_tests/collectors.rs"]
mod collectors;
#[path = "mini_lisp_facade_tests/iterator.rs"]
mod iterator;
#[path = "mini_lisp_facade_tests/list.rs"]
mod list;
#[path = "mini_lisp_facade_tests/parse.rs"]
mod parse;
#[path = "mini_lisp_facade_tests/persistent.rs"]
mod persistent;
