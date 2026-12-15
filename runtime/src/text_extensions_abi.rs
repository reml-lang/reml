//! Typed regex and template carriers, compilation results, and public ABI.
use crate::diagnostic_payload_abi::runtime_build_guard_diagnostic_payload;
use crate::native_value_access::native_typed_payload;
use crate::text_carrier_abi::{
    runtime_build_regex_match_payload, runtime_build_template_error_payload,
    runtime_regex_handle_clone, runtime_regex_options_clone, runtime_regex_run_mode_clone,
    runtime_template_filter_registry_owner, runtime_template_program_clone,
    runtime_template_registry_clone,
};
use crate::{ok_result, reml_result_err_payload, runtime_box_string, runtime_string_from_abi};
use std::ffi::c_void;

mod legacy_template_registry;

#[no_mangle]
pub extern "C" fn RegexOptions_u002Edefault() -> *mut c_void {
    native_typed_payload(crate::text::RegexOptions::default())
}

#[no_mangle]
pub extern "C" fn RegexRunMode_u002Edefault() -> *mut c_void {
    native_typed_payload(crate::text::RegexRunMode::default())
}

#[no_mangle]
pub extern "C" fn Regex_u002Ecompile(
    pattern: crate::parse::ffi::reml_string_t,
    options: *mut c_void,
) -> *mut c_void {
    let pattern = unsafe { runtime_string_from_abi(pattern) };
    let options = unsafe { runtime_regex_options_clone(options) }
        .unwrap_or_else(crate::text::RegexOptions::default);
    legacy_compile_result(
        crate::text::compile(&pattern, &options),
        encode_regex_compile_error,
    )
}

#[no_mangle]
pub extern "C" fn Regex_u002Eis_match(
    handle: *mut c_void,
    text: crate::parse::ffi::reml_string_t,
) -> bool {
    let Some(handle) = (unsafe { runtime_regex_handle_clone(handle) }) else {
        return false;
    };
    let text = unsafe { runtime_string_from_abi(text) };
    crate::text::is_match(&handle, &text)
}

#[no_mangle]
pub extern "C" fn Regex_u002Erun(
    handle: *mut c_void,
    text: crate::parse::ffi::reml_string_t,
    mode: *mut c_void,
) -> *mut c_void {
    let Some(handle) = (unsafe { runtime_regex_handle_clone(handle) }) else {
        return std::ptr::null_mut();
    };
    let text = unsafe { runtime_string_from_abi(text) };
    let mode = unsafe { runtime_regex_run_mode_clone(mode) }
        .unwrap_or_else(crate::text::RegexRunMode::default);
    let result = crate::text::run(&handle, &text, &mode);
    unsafe { runtime_build_regex_match_payload(&result) }
}

#[no_mangle]
pub extern "C" fn Regex_u002Eto_diagnostic(error: *mut c_void) -> *mut c_void {
    if error.is_null() {
        return std::ptr::null_mut();
    }
    let error = unsafe { &*(error as *mut crate::text::RegexError) };
    unsafe { runtime_build_guard_diagnostic_payload(&crate::text::to_diagnostic(error.clone())) }
}

#[no_mangle]
pub extern "C" fn TemplateFilterRegistry_u002Eempty() -> *mut c_void {
    legacy_template_registry::empty()
}

#[no_mangle]
pub extern "C" fn Template_u002Ecompile(
    template: crate::parse::ffi::reml_string_t,
    registry: *mut c_void,
) -> *mut c_void {
    let template = unsafe { runtime_string_from_abi(template) };
    let registry = unsafe { runtime_template_registry_clone(registry) }
        .unwrap_or_else(crate::text::TemplateFilterRegistry::empty);
    legacy_compile_result(
        crate::text::template_compile(&template, &registry),
        encode_template_error,
    )
}

#[no_mangle]
pub extern "C" fn Template_u002Erender_to_string(
    program: *mut c_void,
    _context: *mut c_void,
) -> *mut c_void {
    let Some(program) = (unsafe { runtime_template_program_clone(program) }) else {
        return std::ptr::null_mut();
    };
    let context = crate::prelude::collectors::Map::<String, String>::new();
    match crate::text::template_render_to_string(&program, context) {
        Ok(rendered) => ok_result(unsafe { runtime_box_string(&rendered) }),
        Err(error) => unsafe {
            reml_result_err_payload(runtime_build_template_error_payload(&error))
        },
    }
}

#[no_mangle]
pub extern "C" fn Template_u002Eto_diagnostic(error: *mut c_void) -> *mut c_void {
    if error.is_null() {
        return std::ptr::null_mut();
    }
    let error = unsafe { &*(error as *mut crate::text::TemplateError) };
    unsafe {
        runtime_build_guard_diagnostic_payload(&crate::text::template_to_diagnostic(error.clone()))
    }
}

#[export_name = "reml_std_text_regex_run_v1"]
pub extern "C" fn reml_runtime_std_text_regex_run_v1(
    handle: *mut c_void,
    text: crate::parse::ffi::reml_string_t,
    mode: *mut c_void,
) -> *mut c_void {
    Regex_u002Erun(handle, text, mode)
}

#[export_name = "reml_std_text_template_filter_registry_empty_v1"]
pub extern "C" fn reml_runtime_std_text_template_filter_registry_empty_v1() -> *mut c_void {
    runtime_template_filter_registry_owner(crate::text::TemplateFilterRegistry::empty())
}

// Preserve the success value's layout in a carrier whose final owner can be released by the native Result.
fn legacy_compile_result<T, E>(
    result: Result<T, E>,
    encode_error: impl FnOnce(E) -> *mut c_void,
) -> *mut c_void {
    match result {
        Ok(value) => ok_result(native_typed_payload(value)),
        Err(error) => encode_error(error),
    }
}

fn encode_regex_compile_error(error: crate::text::RegexError) -> *mut c_void {
    let diagnostic = crate::text::to_diagnostic(error);
    unsafe { reml_result_err_payload(runtime_build_guard_diagnostic_payload(&diagnostic)) }
}

fn encode_template_error(error: crate::text::TemplateError) -> *mut c_void {
    unsafe { reml_result_err_payload(runtime_build_template_error_payload(&error)) }
}

#[cfg(test)]
mod text_extension_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, inc_ref, net_string_from_value, p50_record_field, reml_adt_payload,
        reml_is_ctor_tag, reml_unbox_i64, runtime_collect_ptr_list, RESULT_TAG_ERR, RESULT_TAG_OK,
    };

    fn text(value: &str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }

    // Retain an owner for the caller and release the outer Result through normal reference counting.
    unsafe fn retained_payload<T>(result: *mut c_void) -> *mut T {
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
        let payload = unsafe { reml_adt_payload(result) } as *mut T;
        unsafe {
            inc_ref(payload.cast());
            dec_ref(result);
        }
        payload
    }

    #[test]
    fn regex_compile_run_borrows_typed_handles_and_keeps_match_layout() {
        let options = RegexOptions_u002Edefault();
        let result = Regex_u002Ecompile(text("a(b)"), options);
        let handle = unsafe { retained_payload::<crate::text::RegexHandle>(result) };
        unsafe {
            dec_ref(options);
        }
        assert!(Regex_u002Eis_match(handle.cast(), text("xabz")));
        let mode = RegexRunMode_u002Edefault();
        for result in [
            Regex_u002Erun(handle.cast(), text("xabz"), mode),
            reml_runtime_std_text_regex_run_v1(handle.cast(), text("xabz"), std::ptr::null_mut()),
        ] {
            let spans =
                unsafe { runtime_collect_ptr_list(p50_record_field(result, 0, 4).unwrap()) };
            let captures =
                unsafe { runtime_collect_ptr_list(p50_record_field(result, 1, 4).unwrap()) };
            assert_eq!(spans.len(), 2);
            assert_eq!(
                unsafe { reml_unbox_i64(p50_record_field(spans[0], 0, 2).unwrap()) },
                1
            );
            assert_eq!(
                unsafe { reml_unbox_i64(p50_record_field(spans[0], 1, 2).unwrap()) },
                3
            );
            assert_eq!(
                unsafe { net_string_from_value(captures[0]) },
                Some("ab".to_owned())
            );
            assert_eq!(
                unsafe { net_string_from_value(captures[1]) },
                Some("b".to_owned())
            );
            unsafe {
                dec_ref(result);
            }
        }
        assert!(Regex_u002Eis_match(handle.cast(), text("ab")));
        unsafe {
            dec_ref(mode);
            dec_ref(handle.cast());
        }
        assert!(!Regex_u002Eis_match(std::ptr::null_mut(), text("ab")));
        assert!(Regex_u002Erun(std::ptr::null_mut(), text("ab"), std::ptr::null_mut()).is_null());
        assert!(Regex_u002Eto_diagnostic(std::ptr::null_mut()).is_null());
        let rejected = Regex_u002Ecompile(text("["), std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(rejected, RESULT_TAG_ERR) });
        let error = unsafe { reml_adt_payload(rejected) };
        assert_eq!(
            unsafe { net_string_from_value(p50_record_field(error, 7, 23).unwrap()) },
            Some("regex.syntax".to_owned())
        );
        unsafe {
            dec_ref(rejected);
        }
    }

    #[test]
    fn template_literal_and_rejection_keep_box_kinds_and_error_fields() {
        let registry = TemplateFilterRegistry_u002Eempty();
        let result = Template_u002Ecompile(text("hello {{name}}"), registry);
        let program = unsafe { retained_payload::<crate::text::TemplateProgram>(result) };
        unsafe {
            dec_ref(registry);
        }
        let rendered = Template_u002Erender_to_string(program.cast(), std::ptr::dangling_mut());
        assert!(unsafe { reml_is_ctor_tag(rendered, RESULT_TAG_OK) });
        let payload = unsafe { reml_adt_payload(rendered) };
        assert_eq!(
            unsafe { net_string_from_value(payload) },
            Some("hello {{name}}".to_owned())
        );
        unsafe {
            dec_ref(rendered);
            dec_ref(program.cast());
        }
        assert!(
            Template_u002Erender_to_string(std::ptr::null_mut(), std::ptr::null_mut()).is_null()
        );
        assert!(Template_u002Eto_diagnostic(std::ptr::null_mut()).is_null());
        let canonical_registry = reml_runtime_std_text_template_filter_registry_empty_v1();
        assert!(!canonical_registry.is_null());
        unsafe {
            dec_ref(canonical_registry);
        }
        let rejected = Template_u002Ecompile(text("{% unsupported %}"), std::ptr::null_mut());
        assert!(unsafe { reml_is_ctor_tag(rejected, RESULT_TAG_ERR) });
        let error = unsafe { reml_adt_payload(rejected) };
        let kind = p50_record_field(error, 0, 2).unwrap();
        let message = p50_record_field(error, 1, 2).unwrap();
        assert_eq!(unsafe { reml_unbox_i64(kind) }, 0);
        assert_eq!(
            unsafe { net_string_from_value(message) },
            Some("control blocks are not supported in current template lane".to_owned())
        );
        // The fixture also releases the constructor reference that the legacy producer keeps separately from the record.
        unsafe {
            dec_ref(rejected);
            dec_ref(kind);
            dec_ref(message);
        }
    }

    #[test]
    fn typed_error_diagnostics_copy_input_and_keep_canonical_codes() {
        let regex = Box::into_raw(Box::new(crate::text::RegexError {
            kind: crate::text::RegexErrorKind::InvalidRange,
            message: "範囲".to_owned(),
        }));
        let template = Box::into_raw(Box::new(crate::text::TemplateError::RenderFailure(
            "描画".to_owned(),
        )));
        let regex_diagnostic = Regex_u002Eto_diagnostic(regex.cast());
        let template_diagnostic = Template_u002Eto_diagnostic(template.cast());
        unsafe {
            drop(Box::from_raw(regex));
            drop(Box::from_raw(template));
        }
        for (native, code, message) in [
            (regex_diagnostic, "regex.range.invalid", "範囲"),
            (template_diagnostic, "template.render.failure", "描画"),
        ] {
            assert_eq!(
                unsafe { net_string_from_value(p50_record_field(native, 7, 23).unwrap()) }
                    .as_deref(),
                Some(code)
            );
            assert_eq!(
                unsafe { net_string_from_value(p50_record_field(native, 2, 23).unwrap()) }
                    .as_deref(),
                Some(message)
            );
            unsafe {
                dec_ref(native);
            }
        }
    }
    #[test]
    fn compile_success_payload_keeps_typed_layout_and_drops_only_after_last_owner() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };
        struct Probe {
            drops: Arc<AtomicUsize>,
            value: u64,
        }
        impl Drop for Probe {
            fn drop(&mut self) {
                self.drops.fetch_add(1, Ordering::SeqCst);
            }
        }
        for keep_payload in [false, true] {
            for _ in 0..1000 {
                let drops = Arc::new(AtomicUsize::new(0));
                let result = legacy_compile_result::<_, ()>(
                    Ok(Probe {
                        drops: drops.clone(),
                        value: 42,
                    }),
                    |_| unreachable!(),
                );
                let payload = unsafe { reml_adt_payload(result) }.cast::<Probe>();
                assert_eq!(unsafe { crate::reml_get_type_tag(payload.cast()) }, 0);
                assert_eq!(payload as usize % std::mem::align_of::<Probe>(), 0);
                assert_eq!(unsafe { (*payload).value }, 42);
                unsafe {
                    inc_ref(result);
                    dec_ref(result);
                }
                assert_eq!(drops.load(Ordering::SeqCst), 0);
                if keep_payload {
                    unsafe {
                        inc_ref(payload.cast());
                    }
                }
                unsafe {
                    dec_ref(result);
                }
                if keep_payload {
                    assert_eq!(drops.load(Ordering::SeqCst), 0);
                    assert_eq!(unsafe { (*payload).value }, 42);
                    unsafe {
                        dec_ref(payload.cast());
                    }
                }
                assert_eq!(drops.load(Ordering::SeqCst), 1);
            }
        }
    }

    #[test]
    fn inline_and_regular_finalizers_enforce_unique_registration_and_final_release() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        extern "C" {
            fn reml_object_run_finalizer(object: *mut c_void, registered: *mut bool) -> i32;
        }
        struct Probe(Arc<AtomicUsize>);
        impl Drop for Probe {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        extern "C" fn regular(context: *mut c_void) -> i32 {
            unsafe { &*context.cast::<AtomicUsize>() }.fetch_add(1, Ordering::SeqCst);
            23
        }
        let drops = Arc::new(AtomicUsize::new(0));
        let inline = native_typed_payload(Probe(drops.clone()));
        let separate = unsafe { crate::mem_alloc(8) };
        let context = Arc::as_ptr(&drops).cast_mut().cast();
        unsafe {
            assert!(crate::reml_object_register_finalizer(
                separate, context, regular
            ));
            assert!(!crate::reml_object_register_finalizer(
                inline, context, regular
            ));
            assert!(!crate::reml_object_register_finalizer(
                separate, context, regular
            ));
            let mut registered = false;
            assert_eq!(reml_object_run_finalizer(inline, &mut registered), 0);
            assert!(registered);
            assert_eq!(drops.load(Ordering::SeqCst), 1);
            assert_eq!(reml_object_run_finalizer(inline, &mut registered), 0);
            assert!(!registered);
            assert_eq!(reml_object_run_finalizer(separate, &mut registered), 23);
            assert!(registered);
            assert_eq!(drops.load(Ordering::SeqCst), 2);
            dec_ref(inline);
            dec_ref(separate);
            assert_eq!(drops.load(Ordering::SeqCst), 2);
        }
    }

    #[test]
    fn inline_callback_reenters_registry_and_releases_256_levels_with_fixed_stack() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        struct Probe {
            depth: u16,
            drops: Arc<AtomicUsize>,
        }
        impl Drop for Probe {
            fn drop(&mut self) {
                self.drops.fetch_add(1, Ordering::SeqCst);
                if self.depth != 0 {
                    let child = native_typed_payload(Self {
                        depth: self.depth - 1,
                        drops: self.drops.clone(),
                    });
                    unsafe { dec_ref(child) };
                }
            }
        }
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(|| {
                let drops = Arc::new(AtomicUsize::new(0));
                let value = native_typed_payload(Probe {
                    depth: 256,
                    drops: drops.clone(),
                });
                unsafe { dec_ref(value) };
                assert_eq!(drops.load(Ordering::SeqCst), 257);
            })
            .unwrap()
            .join()
            .unwrap();
    }
    #[test]
    fn defaults_keep_typed_values_and_support_normal_native_owner_release() {
        for _ in 0..1000 {
            let options = RegexOptions_u002Edefault();
            let mode = RegexRunMode_u002Edefault();
            let registry = TemplateFilterRegistry_u002Eempty();
            let read_options = unsafe { runtime_regex_options_clone(options) }.unwrap();
            assert!(!read_options.literal);
            assert_eq!(read_options.max_ast_nodes, 4096);
            assert_eq!(
                unsafe { runtime_regex_run_mode_clone(mode) }.unwrap(),
                crate::text::RegexRunMode::default()
            );
            assert!(unsafe { runtime_template_registry_clone(registry) }.is_some());
            for owner in [options, mode, registry] {
                assert_eq!(unsafe { crate::reml_get_type_tag(owner) }, 0);
                unsafe {
                    inc_ref(owner);
                    dec_ref(owner);
                }
            }
            assert!(unsafe { runtime_regex_options_clone(options) }.is_some());
            assert!(unsafe { runtime_regex_run_mode_clone(mode) }.is_some());
            assert!(unsafe { runtime_template_registry_clone(registry) }.is_some());
            unsafe {
                dec_ref(options);
                dec_ref(mode);
                dec_ref(registry);
            }
        }
    }
    #[test]
    fn typed_decoders_still_borrow_external_rust_values_without_native_headers() {
        let options = Box::new(crate::text::RegexOptions {
            literal: true,
            max_ast_nodes: 4096,
        });
        let mode = Box::new(crate::text::RegexRunMode {
            start_at: Some(2),
            end_at: Some(4),
            find_all: true,
        });
        let registry = Box::new(crate::text::TemplateFilterRegistry::empty());
        let option_ptr = (&*options as *const crate::text::RegexOptions)
            .cast_mut()
            .cast();
        let mode_ptr = (&*mode as *const crate::text::RegexRunMode)
            .cast_mut()
            .cast();
        let registry_ptr = (&*registry as *const crate::text::TemplateFilterRegistry)
            .cast_mut()
            .cast();
        assert!(
            unsafe { runtime_regex_options_clone(option_ptr) }
                .unwrap()
                .literal
        );
        assert_eq!(
            unsafe { runtime_regex_run_mode_clone(mode_ptr) }.unwrap(),
            *mode
        );
        assert!(unsafe { runtime_template_registry_clone(registry_ptr) }.is_some());
        let compiled = Regex_u002Ecompile(text("[a]"), option_ptr);
        let handle = unsafe { reml_adt_payload(compiled) };
        assert!(Regex_u002Eis_match(handle, text("[a]")));
        assert!(!Regex_u002Eis_match(handle, text("a")));
        let template = Template_u002Ecompile(text("借用"), registry_ptr);
        assert!(unsafe { reml_is_ctor_tag(template, RESULT_TAG_OK) });
        unsafe {
            dec_ref(compiled);
            dec_ref(template);
        }
        // The caller keeps the foreign Box. Exclude it from native release.
        drop(options);
        drop(mode);
        drop(registry);
    }
}
