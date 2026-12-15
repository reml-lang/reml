//! Borrowed native documentation pages and public ABI for extraction, rendering, and doctests.
use crate::text_carrier_abi::{
    runtime_build_doc_error_payload, runtime_build_doc_page_payload, runtime_doc_page_clone,
};
use crate::{
    ok_result, reml_result_err_payload, reml_result_ok_payload, runtime_config_unit_payload,
    runtime_string_from_abi, runtime_string_to_abi,
};
use std::ffi::c_void;

#[export_name = "reml_std_text_doc_extract_v1"]
pub extern "C" fn reml_runtime_std_text_doc_extract_v1(
    source: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let owned = unsafe { runtime_string_from_abi(source) };
    match crate::doc::extract(&owned) {
        Ok(page) => unsafe { reml_result_ok_payload(runtime_build_doc_page_payload(&page)) },
        Err(error) => unsafe { reml_result_err_payload(runtime_build_doc_error_payload(&error)) },
    }
}

#[export_name = "reml_std_text_doc_render_markdown_v1"]
pub extern "C" fn reml_runtime_std_text_doc_render_markdown_v1(
    page: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    render_native_doc_page(page, crate::doc::render_markdown)
}

#[export_name = "reml_std_text_doc_render_html_v1"]
pub extern "C" fn reml_runtime_std_text_doc_render_html_v1(
    page: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    render_native_doc_page(page, crate::doc::render_html)
}

#[export_name = "reml_std_text_doc_run_doctest_v1"]
pub extern "C" fn reml_runtime_std_text_doc_run_doctest_v1(page: *mut c_void) -> *mut c_void {
    let Some(page) = (unsafe { runtime_doc_page_clone(page) }) else {
        return std::ptr::null_mut();
    };
    match crate::doc::run_doctest(page) {
        Ok(()) => ok_result(unsafe { runtime_config_unit_payload() }),
        Err(error) => unsafe { reml_result_err_payload(runtime_build_doc_error_payload(&error)) },
    }
}

#[no_mangle]
pub extern "C" fn Doc_u002Eextract(source: crate::parse::ffi::reml_string_t) -> *mut c_void {
    reml_runtime_std_text_doc_extract_v1(source)
}

#[no_mangle]
pub extern "C" fn Doc_u002Erender_markdown(page: *mut c_void) -> crate::parse::ffi::reml_string_t {
    reml_runtime_std_text_doc_render_markdown_v1(page)
}

#[no_mangle]
pub extern "C" fn Doc_u002Erender_html(page: *mut c_void) -> crate::parse::ffi::reml_string_t {
    reml_runtime_std_text_doc_render_html_v1(page)
}

#[no_mangle]
pub extern "C" fn Doc_u002Erun_doctest(page: *mut c_void) -> *mut c_void {
    reml_runtime_std_text_doc_run_doctest_v1(page)
}

// Convert the native record to an owned DocPage and pass it to the renderer in the original order.
fn render_native_doc_page(
    page: *mut c_void,
    renderer: impl FnOnce(crate::doc::DocPage) -> String,
) -> crate::parse::ffi::reml_string_t {
    let Some(page) = (unsafe { runtime_doc_page_clone(page) }) else {
        return crate::parse::ffi::reml_string_t {
            data: std::ptr::null(),
            length: 0,
        };
    };
    let rendered = renderer(page);
    unsafe { runtime_string_to_abi(&rendered) }
}

#[cfg(test)]
mod doc_abi_boundary_tests {
    use super::*;
    use crate::text_carrier_abi::runtime_build_doc_page_payload;
    use crate::{
        dec_ref, net_string_from_value, p50_record_field, reml_adt_payload, reml_box_i64,
        reml_is_ctor_tag, reml_unbox_i64, runtime_owned_record, runtime_release_string_abi,
        runtime_string_from_abi, RESULT_TAG_ERR,
    };

    fn read_owned(raw: crate::parse::ffi::reml_string_t) -> String {
        let value = unsafe { runtime_string_from_abi(raw) };
        unsafe {
            runtime_release_string_abi(raw);
        }
        value
    }

    #[test]
    fn page_render_borrows_native_input_and_returns_independent_buffers() {
        let page = crate::doc::DocPage {
            items: vec![crate::doc::DocItem {
                name: "item".to_owned(),
                summary: "見出し<&".to_owned(),
                body: "本文>&".to_owned(),
                examples: vec![],
            }],
        };
        let native = unsafe { runtime_build_doc_page_payload(&page) };
        let markdown = reml_runtime_std_text_doc_render_markdown_v1(native);
        let html = reml_runtime_std_text_doc_render_html_v1(native);
        let legacy_markdown = Doc_u002Erender_markdown(native);
        let legacy_html = Doc_u002Erender_html(native);
        assert_eq!(unsafe { runtime_doc_page_clone(native) }, Some(page));
        unsafe {
            dec_ref(native);
        }
        assert_eq!(read_owned(markdown), "見出し<&\n本文>&");
        assert_eq!(read_owned(legacy_markdown), "見出し<&\n本文>&");
        let expected = "<section><h1>見出し&lt;&amp;</h1><p>本文&gt;&amp;</p></section>";
        assert_eq!(read_owned(html), expected);
        assert_eq!(read_owned(legacy_html), expected);
    }

    #[test]
    fn malformed_page_and_doctest_failure_keep_legacy_results() {
        let malformed = unsafe { runtime_owned_record(vec![reml_box_i64(1)]) };
        for input in [std::ptr::null_mut(), malformed] {
            for renderer in [
                reml_runtime_std_text_doc_render_markdown_v1,
                reml_runtime_std_text_doc_render_html_v1,
            ] {
                let result = renderer(input);
                assert!(result.data.is_null());
                assert_eq!(result.length, 0);
            }
            assert!(reml_runtime_std_text_doc_run_doctest_v1(input).is_null());
        }
        unsafe {
            dec_ref(malformed);
        }
        let page = crate::doc::DocPage {
            items: vec![crate::doc::DocItem {
                name: "item".to_owned(),
                summary: String::new(),
                body: String::new(),
                examples: vec!["doctest:fail".to_owned()],
            }],
        };
        let native = unsafe { runtime_build_doc_page_payload(&page) };
        let result = Doc_u002Erun_doctest(native);
        assert_eq!(unsafe { runtime_doc_page_clone(native) }, Some(page));
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_ERR) });
        let error = unsafe { reml_adt_payload(result) };
        assert_eq!(
            unsafe { reml_unbox_i64(p50_record_field(error, 0, 2).unwrap()) },
            2
        );
        assert_eq!(
            unsafe { net_string_from_value(p50_record_field(error, 1, 2).unwrap()) },
            Some("doctest failed".to_owned())
        );
        // The error is borrowed from the parent Result. Release only the parent.
        unsafe {
            dec_ref(result);
            dec_ref(native);
        }
    }
}
