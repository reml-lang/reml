//! Opaque UTF-8 decoder ownership, pending and terminal states, limits, and public ABI.
use crate::text_unicode_error_abi::p50_text_unicode_error_result;
use crate::{
    net_bytes_from_value, net_field_ptr, reml_foreign_owner_new, reml_foreign_owner_payload,
    reml_result_ok_payload, reml_unbox_i64, runtime_box_string, runtime_string_from_abi,
    runtime_string_to_abi,
};
use reml_contracts::stdlib::v3::UTF8_DECODER_MAX_BYTES;
use reml_text_core::utf8::{IncrementalDecoder, InvalidSequence, StreamError};
use std::ffi::c_void;
const P50_UTF8_DECODER_MAGIC: u64 = 0x5554463844454331; // "UTF8DEC1"

struct RuntimeUtf8Decoder {
    magic: u64,
    decoder: IncrementalDecoder,
}

extern "C" fn release_p50_utf8_decoder(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeUtf8Decoder) });
    }
}

unsafe fn p50_utf8_decoder_from_owner(
    owner: *mut c_void,
) -> Option<&'static mut RuntimeUtf8Decoder> {
    if owner.is_null() {
        return None;
    }
    let payload = unsafe { reml_foreign_owner_payload(owner) } as *mut RuntimeUtf8Decoder;
    if payload.is_null() || unsafe { (*payload).magic } != P50_UTF8_DECODER_MAGIC {
        return None;
    }
    Some(unsafe { &mut *payload })
}

#[export_name = "reml_std_text_utf8_decode_lossy_v1"]
pub extern "C" fn reml_runtime_std_text_utf8_decode_lossy_v1(
    bytes: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    let bytes = unsafe { net_bytes_from_value(bytes) }.unwrap_or_default();
    unsafe { runtime_string_to_abi(&String::from_utf8_lossy(&bytes)) }
}

#[export_name = "reml_std_text_utf8_encode_v1"]
pub extern "C" fn reml_runtime_std_text_utf8_encode_v1(
    text: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let text = unsafe { runtime_string_from_abi(text) };
    unsafe { crate::bytes_array_abi::runtime_box_bytes_array(text.as_bytes()) }
}

#[export_name = "reml_std_text_utf8_decoder_v1"]
pub extern "C" fn reml_runtime_std_text_utf8_decoder_v1(limits: *mut c_void) -> *mut c_void {
    utf8_decoder(limits, InvalidSequence::Error)
}

#[export_name = "reml_std_text_utf8_decoder_lossy_v1"]
pub extern "C" fn reml_runtime_std_text_utf8_decoder_lossy_v1(limits: *mut c_void) -> *mut c_void {
    utf8_decoder(limits, InvalidSequence::Replace)
}

fn utf8_decoder(limits: *mut c_void, invalid_sequence: InvalidSequence) -> *mut c_void {
    if limits.is_null() {
        return std::ptr::null_mut();
    }
    let output = unsafe { reml_unbox_i64(net_field_ptr(limits, 0)) };
    let chunk = unsafe { reml_unbox_i64(net_field_ptr(limits, 1)) };
    let allowed = 1..=UTF8_DECODER_MAX_BYTES as i64;
    if !allowed.contains(&output) || !allowed.contains(&chunk) {
        return std::ptr::null_mut();
    }
    let payload = Box::into_raw(Box::new(RuntimeUtf8Decoder {
        magic: P50_UTF8_DECODER_MAGIC,
        decoder: IncrementalDecoder::new(output as usize, chunk as usize, invalid_sequence),
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_p50_utf8_decoder as *mut c_void) }
}

#[export_name = "reml_std_text_utf8_feed_v1"]
pub extern "C" fn reml_runtime_std_text_utf8_feed_v1(
    decoder: *mut c_void,
    bytes: *mut c_void,
) -> *mut c_void {
    let decoder = match require_active_utf8_decoder(decoder, FEED) {
        Ok(decoder) => decoder,
        Err(error) => return error,
    };
    let bytes = match unsafe { net_bytes_from_value(bytes) } {
        Ok(bytes) => bytes,
        Err(message) => return unsafe { p50_text_unicode_error_result(5, &message, None, FEED) },
    };
    utf8_stream_result(decoder.feed(&bytes), FEED)
}

#[export_name = "reml_std_text_utf8_finish_v1"]
pub extern "C" fn reml_runtime_std_text_utf8_finish_v1(decoder: *mut c_void) -> *mut c_void {
    let decoder = match require_active_utf8_decoder(decoder, FINISH) {
        Ok(decoder) => decoder,
        Err(error) => return error,
    };
    utf8_stream_result(decoder.finish(), FINISH)
}

const FEED: &str = "std.text.utf8.feed";
const FINISH: &str = "std.text.utf8.finish";

fn require_active_utf8_decoder(
    owner: *mut c_void,
    operation: &str,
) -> Result<&'static mut IncrementalDecoder, *mut c_void> {
    let Some(owner) = (unsafe { p50_utf8_decoder_from_owner(owner) }) else {
        return Err(unsafe {
            p50_text_unicode_error_result(5, "invalid UTF-8 decoder owner", None, operation)
        });
    };
    if owner.decoder.is_terminal() {
        return Err(unsafe {
            p50_text_unicode_error_result(5, StreamError::Terminal.message(), None, operation)
        });
    }
    Ok(&mut owner.decoder)
}

fn utf8_stream_result(result: Result<String, StreamError>, phase: &str) -> *mut c_void {
    match result {
        Ok(rendered) => unsafe { reml_result_ok_payload(runtime_box_string(&rendered)) },
        Err(error) => {
            let tag = if matches!(error, StreamError::InvalidUtf8(_)) {
                0
            } else {
                5
            };
            unsafe { p50_text_unicode_error_result(tag, error.message(), error.offset(), phase) }
        }
    }
}

#[cfg(test)]
mod utf8_state_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, net_box_bytes, reml_box_bool, reml_box_i64, reml_is_ctor_tag,
        runtime_owned_record, RESULT_TAG_ERR, RESULT_TAG_OK,
    };
    fn decoder(output: i64, chunk: i64) -> *mut c_void {
        let limits =
            unsafe { runtime_owned_record(vec![reml_box_i64(output), reml_box_i64(chunk)]) };
        let owner = reml_runtime_std_text_utf8_decoder_v1(limits);
        unsafe { dec_ref(limits) };
        assert!(!owner.is_null());
        owner
    }
    fn terminal(owner: *mut c_void) -> bool {
        unsafe { p50_utf8_decoder_from_owner(owner) }
            .unwrap()
            .decoder
            .is_terminal()
    }
    fn result(value: *mut c_void, tag: i32) {
        assert!(unsafe { reml_is_ctor_tag(value, tag) });
        unsafe { dec_ref(value) };
    }
    #[test]
    fn utf8_state_invalid_bytes_remain_retryable_and_chunk_limit_fails_before_append() {
        let owner = decoder(8, 2);
        let wrong = unsafe { reml_box_bool(1) };
        result(
            reml_runtime_std_text_utf8_feed_v1(owner, wrong),
            RESULT_TAG_ERR,
        );
        assert!(!terminal(owner));
        let bytes = unsafe { net_box_bytes(b"abc") };
        result(
            reml_runtime_std_text_utf8_feed_v1(owner, bytes),
            RESULT_TAG_ERR,
        );
        assert!(terminal(owner));
        result(reml_runtime_std_text_utf8_finish_v1(owner), RESULT_TAG_ERR);
        unsafe {
            dec_ref(bytes);
            dec_ref(wrong);
            dec_ref(owner);
        }
    }
    #[test]
    fn utf8_state_output_limit_counts_preceding_output_and_ends_decoder() {
        let owner = decoder(1, 8);
        let a = unsafe { net_box_bytes(b"a") };
        result(reml_runtime_std_text_utf8_feed_v1(owner, a), RESULT_TAG_OK);
        let prefix = unsafe { net_box_bytes(&[0xf0, 0x9f]) };
        result(
            reml_runtime_std_text_utf8_feed_v1(owner, prefix),
            RESULT_TAG_OK,
        );
        assert!(!terminal(owner));
        let suffix = unsafe { net_box_bytes(&[0x99, 0x82]) };
        result(
            reml_runtime_std_text_utf8_feed_v1(owner, suffix),
            RESULT_TAG_ERR,
        );
        assert!(terminal(owner));
        result(reml_runtime_std_text_utf8_finish_v1(owner), RESULT_TAG_ERR);
        unsafe {
            for v in [suffix, prefix, a, owner] {
                dec_ref(v);
            }
        }
    }
    #[test]
    fn utf8_state_incomplete_finish_marks_finished_before_rejecting_pending() {
        let owner = decoder(8, 8);
        let prefix = unsafe { net_box_bytes(&[0xf0, 0x9f]) };
        result(
            reml_runtime_std_text_utf8_feed_v1(owner, prefix),
            RESULT_TAG_OK,
        );
        result(reml_runtime_std_text_utf8_finish_v1(owner), RESULT_TAG_ERR);
        assert!(terminal(owner));
        result(
            reml_runtime_std_text_utf8_feed_v1(owner, std::ptr::null_mut()),
            RESULT_TAG_ERR,
        );
        unsafe {
            dec_ref(prefix);
            dec_ref(owner);
        }
    }
}
