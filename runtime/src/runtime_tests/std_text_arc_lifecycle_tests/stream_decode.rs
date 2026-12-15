//! Tests stream decoding results, rejection behavior, and ownership.
use super::*;

pub(super) fn portable_text_third_preserves_chunk_and_terminal_boundaries() {
    let invalid = unsafe { net_box_bytes(&[b'a', 0xff, b'b']) };
    let lossy = reml_runtime_std_text_utf8_decode_lossy_v1(invalid);
    assert_eq!(unsafe { runtime_string_from_abi(lossy) }, "a�b");
    unsafe {
        reml_string_release(lossy);
        dec_ref(invalid);
    }

    let encoded = reml_runtime_std_text_utf8_encode_v1(crate::parse::ffi::reml_string_t {
        data: "A🙂".as_ptr(),
        length: "A🙂".len() as i64,
    });
    assert_eq!(
        unsafe { net_bytes_from_value(encoded) }.unwrap(),
        "A🙂".as_bytes()
    );
    unsafe { dec_ref(encoded) };

    let output_limit = unsafe { reml_box_i64(32) };
    let chunk_limit = unsafe { reml_box_i64(8) };
    let mut fields = [output_limit, chunk_limit];
    let limits = unsafe { reml_record_from(2, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(output_limit);
        dec_ref(chunk_limit);
    }
    let decoder = reml_runtime_std_text_utf8_decoder_v1(limits);
    assert!(!decoder.is_null());

    let first_bytes = unsafe { net_box_bytes(&[0xf0, 0x9f]) };
    let first = reml_runtime_std_text_utf8_feed_v1(decoder, first_bytes);
    assert!(unsafe { reml_is_ctor_tag(first, RESULT_TAG_OK) });
    assert_eq!(
        unsafe { net_string_from_value(reml_adt_payload(first)) }.as_deref(),
        Some("")
    );

    let second_bytes = unsafe { net_box_bytes(&[0x99, 0x82]) };
    let second = reml_runtime_std_text_utf8_feed_v1(decoder, second_bytes);
    assert!(unsafe { reml_is_ctor_tag(second, RESULT_TAG_OK) });
    assert_eq!(
        unsafe { net_string_from_value(reml_adt_payload(second)) }.as_deref(),
        Some("🙂")
    );

    let finish = reml_runtime_std_text_utf8_finish_v1(decoder);
    assert!(unsafe { reml_is_ctor_tag(finish, RESULT_TAG_OK) });
    let stale = reml_runtime_std_text_utf8_feed_v1(decoder, std::ptr::null_mut());
    assert!(unsafe { reml_is_ctor_tag(stale, RESULT_TAG_ERR) });

    unsafe {
        dec_ref(stale);
        dec_ref(finish);
        dec_ref(second);
        dec_ref(second_bytes);
        dec_ref(first);
        dec_ref(first_bytes);
        dec_ref(decoder);
        dec_ref(limits);
    }
}

pub(super) fn portable_text_third_treats_invalid_sequences_and_limit_errors_as_terminal() {
    unsafe fn decoder(output: i64, chunk: i64) -> (*mut c_void, *mut c_void) {
        let output_limit = unsafe { reml_box_i64(output) };
        let chunk_limit = unsafe { reml_box_i64(chunk) };
        let mut fields = [output_limit, chunk_limit];
        let limits = unsafe { reml_record_from(2, fields.as_mut_ptr()) };
        unsafe {
            dec_ref(output_limit);
            dec_ref(chunk_limit);
        }
        (reml_runtime_std_text_utf8_decoder_v1(limits), limits)
    }

    let (invalid_decoder, invalid_limits) = unsafe { decoder(32, 8) };
    let invalid_bytes = unsafe { net_box_bytes(&[b'a', 0xff]) };
    let invalid = reml_runtime_std_text_utf8_feed_v1(invalid_decoder, invalid_bytes);
    assert!(unsafe { reml_is_ctor_tag(invalid, RESULT_TAG_ERR) });
    let error = unsafe { reml_adt_payload(invalid) as *mut RemlRecord };
    assert_eq!(unsafe { reml_unbox_i64((*error).values.add(2).read()) }, 1);
    let stale = reml_runtime_std_text_utf8_finish_v1(invalid_decoder);
    assert!(unsafe { reml_is_ctor_tag(stale, RESULT_TAG_ERR) });

    let (incomplete_decoder, incomplete_limits) = unsafe { decoder(32, 8) };
    let incomplete_bytes = unsafe { net_box_bytes(&[0xf0, 0x9f]) };
    let prefix = reml_runtime_std_text_utf8_feed_v1(incomplete_decoder, incomplete_bytes);
    assert!(unsafe { reml_is_ctor_tag(prefix, RESULT_TAG_OK) });
    let incomplete = reml_runtime_std_text_utf8_finish_v1(incomplete_decoder);
    assert!(unsafe { reml_is_ctor_tag(incomplete, RESULT_TAG_ERR) });

    let (limited_decoder, limited_limits) = unsafe { decoder(2, 2) };
    let oversized_bytes = unsafe { net_box_bytes(b"abc") };
    let limited = reml_runtime_std_text_utf8_feed_v1(limited_decoder, oversized_bytes);
    assert!(unsafe { reml_is_ctor_tag(limited, RESULT_TAG_ERR) });
    let limited_stale = reml_runtime_std_text_utf8_finish_v1(limited_decoder);
    assert!(unsafe { reml_is_ctor_tag(limited_stale, RESULT_TAG_ERR) });

    unsafe {
        for owner in [
            limited_stale,
            limited,
            oversized_bytes,
            limited_decoder,
            limited_limits,
            incomplete,
            prefix,
            incomplete_bytes,
            incomplete_decoder,
            incomplete_limits,
            stale,
            invalid,
            invalid_bytes,
            invalid_decoder,
            invalid_limits,
        ] {
            dec_ref(owner);
        }
    }
}
