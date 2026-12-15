//! Borrowed pretty-printing documents and printers, plus canonical and closure ABI entry points.
use crate::text_carrier_abi::{
    runtime_cst_node_clone, runtime_pretty_cst_printer_clone, runtime_pretty_cst_printer_owner,
    runtime_pretty_doc_clone, runtime_pretty_doc_owner,
};
use crate::{
    reml_box_string, reml_unbox_i64, reml_unbox_string, runtime_string_from_abi,
    runtime_string_to_abi,
};
use std::ffi::c_void;

#[no_mangle]
pub extern "C" fn Pretty_u002Etext(value: crate::parse::ffi::reml_string_t) -> *mut c_void {
    let owned = unsafe { runtime_string_from_abi(value) };
    runtime_pretty_doc_owner(crate::text::text(owned))
}

#[export_name = "reml_closure__std_u002Etext_u002Epretty_u002Etext"]
pub extern "C" fn reml_closure_pretty_text(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    let Some(value) = (unsafe { pretty_closure_unary(argc, argv) }) else {
        return std::ptr::null_mut();
    };
    Pretty_u002Etext(unsafe { reml_unbox_string(value) })
}

#[no_mangle]
pub extern "C" fn Pretty_u002Ecst_printer() -> *mut c_void {
    runtime_pretty_cst_printer_owner(crate::text::cst_printer())
}

unsafe fn closure_argv(argv: *mut *mut c_void, argc: i64, index: usize) -> Option<*mut c_void> {
    if argv.is_null() || argc < 0 || index >= argc as usize {
        return None;
    }
    Some(unsafe { *argv.add(index) })
}

#[export_name = "reml_closure__std_u002Etext_u002Epretty_u002Ecst_printer"]
pub extern "C" fn reml_closure_pretty_cst_printer(
    _env: *mut c_void,
    argc: i64,
    _argv: *mut *mut c_void,
) -> *mut c_void {
    if argc != 0 {
        return std::ptr::null_mut();
    }
    Pretty_u002Ecst_printer()
}

#[export_name = "reml_closure__std_u002Etext_u002Epretty_u002Ecst_doc"]
pub extern "C" fn reml_closure_pretty_cst_doc(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    let Some((printer, node)) = (unsafe { pretty_closure_pair(argc, argv) }) else {
        return std::ptr::null_mut();
    };
    Pretty_u002Ecst_doc(printer, node)
}

#[no_mangle]
pub extern "C" fn Pretty_u002Ecst_doc(printer: *mut c_void, node: *mut c_void) -> *mut c_void {
    let Some(printer) = (unsafe { runtime_pretty_cst_printer_clone(printer) }) else {
        return std::ptr::null_mut();
    };
    let Some(node) = (unsafe { runtime_cst_node_clone(node) }) else {
        return std::ptr::null_mut();
    };
    runtime_pretty_doc_owner(crate::text::cst_doc(printer, &node))
}

#[no_mangle]
pub extern "C" fn Pretty_u002Esoftline() -> *mut c_void {
    runtime_pretty_doc_owner(crate::text::softline())
}

#[export_name = "reml_closure__std_u002Etext_u002Epretty_u002Esoftline"]
pub extern "C" fn reml_closure_pretty_softline(
    _env: *mut c_void,
    argc: i64,
    _argv: *mut *mut c_void,
) -> *mut c_void {
    if argc != 0 {
        return std::ptr::null_mut();
    }
    Pretty_u002Esoftline()
}

#[no_mangle]
pub extern "C" fn Pretty_u002Econcat(left: *mut c_void, right: *mut c_void) -> *mut c_void {
    let Some(left_doc) = (unsafe { runtime_pretty_doc_clone(left) }) else {
        return std::ptr::null_mut();
    };
    let Some(right_doc) = (unsafe { runtime_pretty_doc_clone(right) }) else {
        return std::ptr::null_mut();
    };
    runtime_pretty_doc_owner(crate::text::concat(left_doc, right_doc))
}

#[export_name = "reml_closure__std_u002Etext_u002Epretty_u002Econcat"]
pub extern "C" fn reml_closure_pretty_concat(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    let Some((left, right)) = (unsafe { pretty_closure_pair(argc, argv) }) else {
        return std::ptr::null_mut();
    };
    Pretty_u002Econcat(left, right)
}

#[no_mangle]
pub extern "C" fn Pretty_u002Enest(indent: i64, doc: *mut c_void) -> *mut c_void {
    let Some(doc) = (unsafe { runtime_pretty_doc_clone(doc) }) else {
        return std::ptr::null_mut();
    };
    runtime_pretty_doc_owner(crate::text::nest(indent, doc))
}

#[export_name = "reml_closure__std_u002Etext_u002Epretty_u002Enest"]
pub extern "C" fn reml_closure_pretty_nest(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    let Some((indent, doc)) = (unsafe { pretty_closure_pair(argc, argv) }) else {
        return std::ptr::null_mut();
    };
    Pretty_u002Enest(unsafe { reml_unbox_i64(indent) }, doc)
}

#[no_mangle]
pub extern "C" fn Pretty_u002Egroup(doc: *mut c_void) -> *mut c_void {
    let Some(doc) = (unsafe { runtime_pretty_doc_clone(doc) }) else {
        return std::ptr::null_mut();
    };
    runtime_pretty_doc_owner(crate::text::group(doc))
}

#[export_name = "reml_closure__std_u002Etext_u002Epretty_u002Egroup"]
pub extern "C" fn reml_closure_pretty_group(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    let Some(doc) = (unsafe { pretty_closure_unary(argc, argv) }) else {
        return std::ptr::null_mut();
    };
    Pretty_u002Egroup(doc)
}

#[no_mangle]
pub extern "C" fn Pretty_u002Erender(
    doc: *mut c_void,
    width: i64,
) -> crate::parse::ffi::reml_string_t {
    let Some(doc) = (unsafe { runtime_pretty_doc_clone(doc) }) else {
        return crate::parse::ffi::reml_string_t {
            data: std::ptr::null(),
            length: 0,
        };
    };
    let rendered = crate::text::render(doc, width);
    unsafe { runtime_string_to_abi(&rendered) }
}

/// Canonical versioned ABI for `std.text.pretty`.
///
/// Borrows the document, printer, and CST node inputs. The returned owner is independent.
#[export_name = "reml_std_text_pretty_concat_v1"]
pub extern "C" fn reml_runtime_std_text_pretty_concat_v1(
    left: *mut c_void,
    right: *mut c_void,
) -> *mut c_void {
    Pretty_u002Econcat(left, right)
}

#[export_name = "reml_std_text_pretty_cst_doc_v1"]
pub extern "C" fn reml_runtime_std_text_pretty_cst_doc_v1(
    printer: *mut c_void,
    node: *mut c_void,
) -> *mut c_void {
    Pretty_u002Ecst_doc(printer, node)
}

#[export_name = "reml_std_text_pretty_cst_printer_v1"]
pub extern "C" fn reml_runtime_std_text_pretty_cst_printer_v1() -> *mut c_void {
    Pretty_u002Ecst_printer()
}

#[export_name = "reml_std_text_pretty_group_v1"]
pub extern "C" fn reml_runtime_std_text_pretty_group_v1(doc: *mut c_void) -> *mut c_void {
    Pretty_u002Egroup(doc)
}

#[export_name = "reml_std_text_pretty_line_v1"]
pub extern "C" fn reml_runtime_std_text_pretty_line_v1() -> *mut c_void {
    runtime_pretty_doc_owner(crate::text::line())
}

#[export_name = "reml_std_text_pretty_nest_v1"]
pub extern "C" fn reml_runtime_std_text_pretty_nest_v1(
    indent: i64,
    doc: *mut c_void,
) -> *mut c_void {
    Pretty_u002Enest(indent, doc)
}

#[export_name = "reml_std_text_pretty_render_v1"]
pub extern "C" fn reml_runtime_std_text_pretty_render_v1(
    doc: *mut c_void,
    width: i64,
) -> crate::parse::ffi::reml_string_t {
    Pretty_u002Erender(doc, width)
}

#[export_name = "reml_std_text_pretty_softline_v1"]
pub extern "C" fn reml_runtime_std_text_pretty_softline_v1() -> *mut c_void {
    Pretty_u002Esoftline()
}

#[export_name = "reml_std_text_pretty_text_v1"]
pub extern "C" fn reml_runtime_std_text_pretty_text_v1(
    value: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    Pretty_u002Etext(value)
}

#[export_name = "reml_closure__std_u002Etext_u002Epretty_u002Erender"]
pub extern "C" fn reml_closure_pretty_render(
    _env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    let Some((doc, width)) = (unsafe { pretty_closure_pair(argc, argv) }) else {
        return std::ptr::null_mut();
    };
    let width = unsafe { reml_unbox_i64(width) };
    let rendered = Pretty_u002Erender(doc, width);
    unsafe { reml_box_string(rendered) }
}

// Pass a null element as Some(null). The existing callee handles type rejection and panics.
unsafe fn pretty_closure_unary(argc: i64, argv: *mut *mut c_void) -> Option<*mut c_void> {
    if argc != 1 {
        return None;
    }
    unsafe { closure_argv(argv, argc, 0) }
}

unsafe fn pretty_closure_pair(
    argc: i64,
    argv: *mut *mut c_void,
) -> Option<(*mut c_void, *mut c_void)> {
    if argc != 2 {
        return None;
    }
    // Read tuple elements in order, zero then one, before interpreting the Option.
    let (first, second) = (unsafe { closure_argv(argv, argc, 0) }, unsafe {
        closure_argv(argv, argc, 1)
    });
    Some((first?, second?))
}

#[cfg(test)]
mod pretty_closure_boundary_tests {
    use super::*;
    use crate::text_carrier_abi::TEXT_OWNER_TEST_LOCK;
    use crate::{
        dec_ref, reml_box_i64, reml_unbox_string, runtime_box_string, runtime_string_from_abi,
    };
    type Closure = extern "C" fn(*mut c_void, i64, *mut *mut c_void) -> *mut c_void;

    #[test]
    fn arity_precedes_argv_and_null_slots_keep_decoder_semantics() {
        let _guard = TEXT_OWNER_TEST_LOCK.lock().unwrap();
        let providers: [(Closure, i64); 8] = [
            (reml_closure_pretty_text, 1),
            (reml_closure_pretty_cst_printer, 0),
            (reml_closure_pretty_cst_doc, 2),
            (reml_closure_pretty_softline, 0),
            (reml_closure_pretty_concat, 2),
            (reml_closure_pretty_nest, 2),
            (reml_closure_pretty_group, 1),
            (reml_closure_pretty_render, 2),
        ];
        for (provider, expected) in providers {
            for argc in [-1, 0, 1, 2, 3] {
                if argc != expected {
                    assert!(
                        provider(std::ptr::null_mut(), argc, std::ptr::dangling_mut()).is_null()
                    );
                }
            }
            if expected > 0 {
                assert!(provider(std::ptr::null_mut(), expected, std::ptr::null_mut()).is_null());
            }
        }
        let mut nils = [std::ptr::null_mut(); 2];
        assert_eq!(
            unsafe { closure_argv(nils.as_mut_ptr(), 1, 0) },
            Some(std::ptr::null_mut())
        );
        assert!(reml_closure_pretty_group(std::ptr::null_mut(), 1, nils.as_mut_ptr()).is_null());
        assert!(reml_closure_pretty_concat(std::ptr::null_mut(), 2, nils.as_mut_ptr()).is_null());
    }

    #[test]
    fn closure_outputs_survive_all_borrowed_input_owners() {
        let _guard = TEXT_OWNER_TEST_LOCK.lock().unwrap();
        let input = unsafe { runtime_box_string("left") };
        let mut args = [input];
        let left = reml_closure_pretty_text(std::ptr::null_mut(), 1, args.as_mut_ptr());
        unsafe {
            dec_ref(input);
        }
        let right = Pretty_u002Etext(crate::parse::ffi::reml_string_t {
            data: "right".as_ptr(),
            length: 5,
        });
        let mut args = [left];
        let group = reml_closure_pretty_group(std::ptr::null_mut(), 1, args.as_mut_ptr());
        unsafe {
            dec_ref(left);
        }
        let mut args = [group, right];
        let concat = reml_closure_pretty_concat(std::ptr::null_mut(), 2, args.as_mut_ptr());
        unsafe {
            dec_ref(group);
            dec_ref(right);
        }
        let indent = unsafe { reml_box_i64(2) };
        let mut args = [indent, concat];
        let nested = reml_closure_pretty_nest(std::ptr::null_mut(), 2, args.as_mut_ptr());
        unsafe {
            dec_ref(indent);
            dec_ref(concat);
        }
        let width = unsafe { reml_box_i64(64) };
        let mut args = [nested, width];
        let rendered = reml_closure_pretty_render(std::ptr::null_mut(), 2, args.as_mut_ptr());
        unsafe {
            dec_ref(nested);
            dec_ref(width);
        }
        let output = unsafe { runtime_string_from_abi(reml_unbox_string(rendered)) };
        unsafe {
            dec_ref(rendered);
        }
        assert_eq!(output, "leftright");
        let printer =
            reml_closure_pretty_cst_printer(std::ptr::null_mut(), 0, std::ptr::null_mut());
        let softline = reml_closure_pretty_softline(std::ptr::null_mut(), 0, std::ptr::null_mut());
        assert!(!printer.is_null());
        assert!(!softline.is_null());
        unsafe {
            dec_ref(printer);
            dec_ref(softline);
        }
    }
}
