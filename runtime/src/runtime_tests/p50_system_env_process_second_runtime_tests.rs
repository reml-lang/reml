use super::*;

fn text(value: &'static str) -> crate::parse::ffi::reml_string_t {
    crate::parse::ffi::reml_string_t {
        data: value.as_ptr(),
        length: value.len() as i64,
    }
}

#[test]
fn process_arg_returns_new_record_with_shared_nested_owners_and_preserves_input() {
    let program = unsafe { runtime_box_string("/bin/echo") };
    let initial = unsafe { runtime_box_string("echo") };
    let mut initial_values = [initial];
    let args = unsafe { reml_array_from(1, initial_values.as_mut_ptr()) };
    let absent = std::ptr::null_mut();
    let detach = unsafe { reml_box_bool(0) };
    let mut fields = [program, args, absent, absent, absent, detach];
    let command = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(program);
        dec_ref(initial);
        dec_ref(args);
        dec_ref(detach);
    }

    let next = reml_runtime_system_process_arg(command, text("hello"));
    assert!(!next.is_null());
    assert_eq!(
        unsafe { runtime_collect_ptr_list(p50_record_field(command, 1, 6).expect("args field")) }
            .len(),
        1
    );
    let args = p50_record_field(next, 1, 6).expect("next args");
    let values = unsafe { runtime_collect_ptr_list(args) };
    assert_eq!(values.len(), 2);
    assert_eq!(
        unsafe { runtime_string_from_abi(reml_unbox_string(values[1])) },
        "hello"
    );
    assert_eq!(
        p50_record_field(next, 0, 6),
        p50_record_field(command, 0, 6)
    );

    unsafe {
        dec_ref(command);
        dec_ref(next);
    }
    assert!(reml_runtime_system_process_arg(std::ptr::null_mut(), text("x")).is_null());
}
