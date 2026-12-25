//! Compares array rejection, child order, shared plan coverage, and ownership against the original choice parser.
use super::*;

#[test]
fn reml_array_choice_keeps_parsers_alive_after_releasing_the_elements() {
    extern "C" {
        fn reml_foreign_owner_new(payload: *mut c_void, release: *mut c_void) -> *mut c_void;
    }

    let mut owners = ['a', 'b'].map(|ch| unsafe {
        reml_foreign_owner_new(
            reml_parse_char(ch as u32).cast(),
            reml_parse_parser_release as *mut c_void,
        )
    });
    let mut array = reml_array_t {
        len: owners.len() as i64,
        items: owners.as_mut_ptr(),
    };
    let choice = unsafe { reml_parse_choice_from_array(&mut array) };
    assert!(!choice.is_null());
    for owner in owners {
        unsafe { dec_ref(owner) };
    }
    let mut state = ParseState::new("b", RunConfig::default());
    let Reply::Ok { value, .. } = parser_from_ptr(choice).unwrap().parse(&mut state) else {
        panic!("配列を解放した後も2番目の文字パーサーが成功するはずです");
    };
    unsafe { dec_ref(value.ptr()) };
    reml_parse_parser_release(choice);
}
use super::super::{
    dec_ref, parse_error_ref_from_ptr, reml_parse_char, reml_parse_cut, reml_parse_fail,
    reml_parse_ok, reml_parse_parser_release, reml_parse_result_release, reml_parse_result_t,
    reml_parse_run, reml_string_t,
};
use crate::{
    parse::combinator::{ParseState, Reply},
    run_config::RunConfig,
};
