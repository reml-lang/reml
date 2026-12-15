//! Stack-local bind state, synchronous builders, and result projection for do notation.
use super::callback_carriers::{DoBuildPtr, OwnedClosurePtr};
use super::{
    dec_ref, parser_from_ptr, parser_into_ptr, reml_call, reml_closure_new,
    reml_parse_parser_release, reml_parse_parser_t, ParseValue,
};
use crate::parse::combinator::{Input, ParseError, ParseState, Parser, Reply};
use std::ffi::c_void;
use std::sync::atomic::AtomicU32;

// Native closure environment reference counting reads the eight-byte header immediately before the payload.
// Keep the Rust stack owner as one reference while the closure retains and releases its references.
#[repr(C)]
struct NativeBindHeader {
    refs: AtomicU32,
    type_tag: u32,
}
#[repr(C)]
struct NativeBindEnvironment {
    header: NativeBindHeader,
    state: RuntimeDoBindState,
}
const _: () = assert!(std::mem::size_of::<NativeBindHeader>() == 8);
const _: () = assert!(std::mem::offset_of!(NativeBindEnvironment, state) == 8);

impl NativeBindEnvironment {
    fn new(parse_state: &mut ParseState) -> Self {
        Self {
            header: NativeBindHeader {
                refs: AtomicU32::new(1),
                type_tag: super::REML_TAG_INT,
            },
            state: RuntimeDoBindState {
                parse_state,
                failure: None,
            },
        }
    }

    // Derive the pointer from the entire owner so header access keeps the same allocation provenance.
    fn payload_ptr(&mut self) -> *mut c_void {
        unsafe { (self as *mut Self).cast::<u8>().add(8).cast() }
    }
}

struct RuntimeDoBindState {
    parse_state: *mut ParseState,
    failure: Option<Reply<ParseValue>>,
}

impl RuntimeDoBindState {
    fn parse_bound(&mut self, parser_ptr: *mut reml_parse_parser_t) -> *mut c_void {
        let Some(parser) = parser_from_ptr(parser_ptr) else {
            self.failure = Some(Reply::Err {
                error: ParseError::new("do-notation bind expects Parser", unsafe {
                    (&*self.parse_state).input().position()
                })
                .with_code("parse.do.bind_invalid"),
                consumed: false,
                committed: false,
            });
            return std::ptr::null_mut();
        };
        match parser.parse(unsafe { &mut *self.parse_state }) {
            Reply::Ok { value, .. } => value.ptr(),
            failure @ Reply::Err { .. } => {
                self.failure = Some(failure);
                std::ptr::null_mut()
            }
        }
    }
}
/// Borrows the caller's stack-local bind state through env only during the synchronous builder call.
extern "C" fn reml_parse_do_bind(
    env: *mut c_void,
    argc: i64,
    argv: *mut *mut c_void,
) -> *mut c_void {
    if env.is_null() || argc != 1 || argv.is_null() {
        return std::ptr::null_mut();
    }
    let bind = unsafe { &mut *(env as *mut RuntimeDoBindState) };
    if bind.failure.is_some() || bind.parse_state.is_null() {
        return std::ptr::null_mut();
    }
    let parser_ptr = unsafe { *argv } as *mut reml_parse_parser_t;
    bind.parse_bound(parser_ptr)
}
/// Converts a callback builder into a sequential parser whose steps share runtime bind state.
#[export_name = "reml_std_parse_do_notation"]
pub extern "C" fn reml_parse_do_notation(build: *mut c_void) -> *mut reml_parse_parser_t {
    if build.is_null() {
        return std::ptr::null_mut();
    }
    let build = DoBuildPtr::new(OwnedClosurePtr::from_borrowed(build));
    let parser = Parser::new(move |state| run_builder(&build, state));
    parser_into_ptr(parser)
}
fn run_builder(build: &DoBuildPtr, state: &mut ParseState) -> Reply<ParseValue> {
    let start = state.input().clone();
    let mut bind_state = NativeBindEnvironment::new(state);
    let built_ptr = invoke_builder(build, &mut bind_state);
    if let Some(failure) = bind_state.state.failure {
        // Release the builder's owned temporary exactly once, even if unused.
        reml_parse_parser_release(built_ptr as *mut reml_parse_parser_t);
        return failure;
    }
    let Some(built) = parser_from_ptr(built_ptr as *mut reml_parse_parser_t) else {
        return invalid_builder(state, &start);
    };
    // The builder returns an owned temporary. After cloning into FfiParser,
    // release that temporary exactly once.
    reml_parse_parser_release(built_ptr as *mut reml_parse_parser_t);
    project_builder_reply(built.parse(state), &start)
}
fn invoke_builder(build: &DoBuildPtr, bind_state: &mut NativeBindEnvironment) -> *mut c_void {
    let bind =
        unsafe { reml_closure_new(bind_state.payload_ptr(), reml_parse_do_bind as *mut c_void) };
    let mut argv = [bind];
    let built_ptr = unsafe { reml_call(build.as_ptr(), 1, argv.as_mut_ptr()) };
    unsafe { dec_ref(bind) };
    built_ptr
}
fn invalid_builder(state: &ParseState, start: &Input) -> Reply<ParseValue> {
    Reply::Err {
        error: ParseError::new(
            "std.parse.do_notation builder must return Parser",
            state.input().position(),
        )
        .with_code("parse.do.builder_invalid"),
        consumed: state.input().byte_offset() > start.byte_offset(),
        committed: false,
    }
}
fn project_builder_reply(reply: Reply<ParseValue>, start: &Input) -> Reply<ParseValue> {
    match reply {
        Reply::Ok {
            value,
            committed,
            rest,
            ..
        } => Reply::Ok {
            value,
            span: start.span_to(&rest),
            consumed: rest.byte_offset() > start.byte_offset(),
            committed,
            rest,
        },
        failure @ Reply::Err { .. } => failure,
    }
}
#[cfg(test)]
#[path = "do_notation_tests.rs"]
mod tests;
