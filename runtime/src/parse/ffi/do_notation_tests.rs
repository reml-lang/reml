//! Compares synchronous bind entry points, failure priority, returned parser ownership, state, and timing with the original.
use super::super::reml_call;
use super::super::{
    parse_error_ref_from_ptr, reml_box_i64, reml_parse_char, reml_parse_cut, reml_parse_ok,
    reml_parse_parser_retain, reml_parse_result_release, reml_parse_run, reml_std_parse_string_v1,
    reml_string_t, reml_unbox_i64, unit_value,
};
use super::*;
use crate::parse::combinator::InputPosition;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};
fn observe(reply: Reply<ParseValue>) -> String {
    match reply {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            let rendered = if value.ptr() == unit_value().ptr() {
                "unit".into()
            } else {
                format!("{value:?}")
            };
            let shown = format!(
                "{rendered}:{span:?}:{consumed}:{committed}:{:?}:{:?}",
                rest.position(),
                rest.remaining()
            );
            if !value.ptr().is_null() && value.ptr() != unit_value().ptr() {
                unsafe { dec_ref(value.ptr()) };
            }
            shown
        }
        failure @ Reply::Err { .. } => format!("{failure:?}"),
    }
}

#[test]
fn native_stack_header_layout_and_synchronous_rc_are_exact() {
    use std::sync::atomic::Ordering;
    assert_eq!(std::mem::size_of::<NativeBindHeader>(), 8);
    assert_eq!(std::mem::offset_of!(NativeBindEnvironment, state), 8);
    for _ in 0..10_000 {
        let mut state = ParseState::new("あ😀", Default::default());
        let mut env = NativeBindEnvironment::new(&mut state);
        let base = (&mut env as *mut NativeBindEnvironment).cast::<u8>();
        let payload = env.payload_ptr();
        assert_eq!(payload.cast::<u8>(), unsafe { base.add(8) });
        assert_eq!(env.header.refs.load(Ordering::Relaxed), 1);
        assert_eq!(
            unsafe { super::super::reml_get_type_tag(payload) },
            super::super::REML_TAG_INT
        );
        let closure = unsafe { reml_closure_new(payload, reml_parse_do_bind as *mut c_void) };
        assert_eq!(env.header.refs.load(Ordering::Relaxed), 2);
        let mut argv = [std::ptr::null_mut()];
        assert!(unsafe { reml_call(closure, 1, argv.as_mut_ptr()) }.is_null());
        let before = observe(env.state.failure.clone().unwrap());
        assert!(before.contains("parse.do.bind_invalid"));
        assert!(unsafe { reml_call(closure, 1, argv.as_mut_ptr()) }.is_null());
        assert_eq!(observe(env.state.failure.clone().unwrap()), before);
        unsafe { dec_ref(closure) };
        assert_eq!(env.header.refs.load(Ordering::Relaxed), 1);
        assert_eq!(env.state.parse_state, &mut state as *mut ParseState);
        assert_eq!(state.input().remaining(), "あ😀");
    }
}
