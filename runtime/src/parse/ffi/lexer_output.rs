//! Shared lexer output ownership, compilation cache, and ABI projection.
use super::registered_handles::{
    registered_arc_clone, registered_arc_into_ptr, registered_arc_release, registered_arc_retain,
};
use super::{
    box_string_from_str, reml_result_err_payload, reml_result_ok_payload, reml_string_t,
    string_from_ptr_checked, string_from_value, string_value_from_str,
};
use reml_parse_plan::{
    lexer::decode_lexer_spec,
    lexer_engine::{CompiledLexer, LexerOutput},
};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    sync::{Arc, Mutex, OnceLock},
};

const COMPILED_LEXER_CACHE_LIMIT: usize = 256;

static COMPILED_LEXER_CACHE: OnceLock<Mutex<HashMap<String, Arc<CompiledLexer>>>> = OnceLock::new();

static LEXER_OUTPUT_HANDLES: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();

pub(super) struct LexerOutputHandle {
    output: LexerOutput,
}

fn lexer_output_into_ptr(output: LexerOutput) -> *mut c_void {
    registered_arc_into_ptr(LexerOutputHandle { output }, &LEXER_OUTPUT_HANDLES)
}

pub(super) fn lexer_output_from_ptr(ptr: *const c_void) -> Option<Arc<LexerOutputHandle>> {
    unsafe { registered_arc_clone::<LexerOutputHandle>(ptr, &LEXER_OUTPUT_HANDLES) }
}

#[export_name = "reml_std_parse_lexer_spec_decode"]
pub extern "C" fn reml_parse_lexer_spec_decode(specification: reml_string_t) -> *mut c_void {
    let specification = match string_from_ptr_checked(&specification) {
        Ok(specification) => specification,
        Err(()) => {
            let error = box_string_from_str("parse.lexer.invalid_utf8").ptr();
            return unsafe { reml_result_err_payload(error) };
        }
    };
    let spec = match decode_lexer_spec(&specification) {
        Ok(spec) => spec,
        Err(error) => {
            let error = encoded_spec_error(&error);
            return unsafe { reml_result_err_payload(error) };
        }
    };
    match CompiledLexer::compile(spec.clone()) {
        Ok(compiled) => {
            let canonical = serde_json::to_string(&spec).unwrap_or(specification);
            let mut cache = COMPILED_LEXER_CACHE
                .get_or_init(|| Mutex::new(HashMap::new()))
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if cache.len() < COMPILED_LEXER_CACHE_LIMIT {
                cache
                    .entry(canonical.clone())
                    .or_insert_with(|| Arc::new(compiled));
            }
            unsafe { reml_result_ok_payload(box_string_from_str(&canonical).ptr()) }
        }
        Err(diagnostics) => {
            let encoded = serde_json::to_string(&diagnostics)
                .unwrap_or_else(|_| r#"[{"code":"parse.lexer.diagnostic_encode"}]"#.into());
            unsafe { reml_result_err_payload(box_string_from_str(&encoded).ptr()) }
        }
    }
}

#[export_name = "reml_std_parse_tokenize"]
pub extern "C" fn reml_parse_tokenize(
    specification: *const c_void,
    source_id: reml_string_t,
    source: reml_string_t,
) -> *mut c_void {
    if specification.is_null() {
        return std::ptr::null_mut();
    }
    let source_id = match string_from_ptr_checked(&source_id) {
        Ok(source_id) => source_id,
        Err(()) => return std::ptr::null_mut(),
    };
    let source = match string_from_ptr_checked(&source) {
        Ok(source) => source,
        Err(()) => return std::ptr::null_mut(),
    };
    let Some(canonical) = string_from_value(specification.cast_mut()) else {
        return std::ptr::null_mut();
    };
    let cached = cached_lexer(&canonical);
    let compiled = match cached {
        Some(compiled) => compiled,
        None => {
            let Some(compiled) = compile_uncached_lexer(&canonical) else {
                return std::ptr::null_mut();
            };
            compiled
        }
    };
    let output = compiled.tokenize(source_id, &source);
    lexer_output_into_ptr(output)
}

#[export_name = "reml_std_parse_lexer_output_to_json"]
pub extern "C" fn reml_parse_lexer_output_to_json(
    output: *const c_void,
    lossless: bool,
) -> reml_string_t {
    if output.is_null() {
        return string_value_from_str(
            r#"{"complete":false,"diagnostics":[{"code":"parse.lexer.output_invalid"}],"tokens":[]}"#,
        );
    }
    let encoded = lexer_output_from_ptr(output)
        .and_then(|output| output.output.projected_json(lossless).ok())
        .unwrap_or_else(|| {
            r#"{"complete":false,"diagnostics":[{"code":"parse.lexer.output_encode"}],"tokens":[]}"#
                .into()
        });
    string_value_from_str(&encoded)
}

fn lexer_output_observation(output: &LexerOutput) -> Value {
    let (expected_start, token_count, render_identical) = lossless_extent(output);
    let diagnostic = output.diagnostics.first();
    let memory = output.memory_attribution();
    let offset = diagnostic
        .and_then(|diagnostic| diagnostic.span.as_ref())
        .map_or(expected_start, |span| span.start.byte);
    serde_json::json!({
        "schema": "reml.std.parse.lexer-observation/1",
        "status": if output.complete && output.diagnostics.is_empty() { "success" } else { "failure" },
        "offset": offset,
        "consumed": offset > 0,
        "token_count": token_count,
        "render_identical": render_identical,
        "diagnostic_code": diagnostic.map_or("none", |diagnostic| diagnostic.code.as_str()),
        "diagnostic_count": output.diagnostics.len(),
        "memory": memory,
    })
}

#[no_mangle]
pub extern "C" fn reml_parse_lexer_output_observe(output: *const c_void) -> reml_string_t {
    let encoded = lexer_output_from_ptr(output)
        .map(|output| lexer_output_observation(&output.output))
        .and_then(|value| serde_json::to_string(&value).ok())
        .unwrap_or_else(|| {
            r#"{"schema":"reml.std.parse.lexer-observation/1","status":"argument_invalid"}"#.into()
        });
    string_value_from_str(&encoded)
}

#[no_mangle]
pub extern "C" fn reml_parse_lexer_output_release(output: *mut c_void) -> bool {
    unsafe { registered_arc_release::<LexerOutputHandle>(output, &LEXER_OUTPUT_HANDLES) }
}

#[export_name = "reml_std_parse_lexer_output_retain_v1"]
/// Retains one shared ownership reference to the `LexerOutput`.
///
/// # Safety
///
/// `output` must be a live `LexerOutput` handle returned by this runtime or null.
pub unsafe extern "C" fn reml_parse_lexer_output_retain(output: *mut c_void) {
    let _ = unsafe { registered_arc_retain::<LexerOutputHandle>(output, &LEXER_OUTPUT_HANDLES) };
}

#[export_name = "reml_std_parse_lexer_output_drop_v1"]
pub extern "C" fn reml_parse_lexer_output_drop(output: *mut c_void) {
    let _ = reml_parse_lexer_output_release(output);
}
impl LexerOutputHandle {
    pub(super) fn output(&self) -> &LexerOutput {
        &self.output
    }
}

fn encoded_spec_error(error: &serde_json::Error) -> *mut c_void {
    box_string_from_str(
        &serde_json::json!({
            "code": "parse.lexer.spec_decode",
            "message": error.to_string(),
        })
        .to_string(),
    )
    .ptr()
}

fn cached_lexer(canonical: &str) -> Option<Arc<CompiledLexer>> {
    COMPILED_LEXER_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(canonical)
        .cloned()
}

fn compile_uncached_lexer(canonical: &str) -> Option<Arc<CompiledLexer>> {
    let spec = decode_lexer_spec(canonical).ok()?;
    let compiled = CompiledLexer::compile(spec).ok()?;
    Some(Arc::new(compiled))
}

fn lossless_extent(output: &LexerOutput) -> (usize, u64, bool) {
    let mut expected_start = 0_usize;
    let mut token_count = 0_u64;
    let mut render_identical = true;
    for token in output.lossless_tokens() {
        let lexeme_span = token.lexeme_span();
        token_count = token_count.saturating_add(1);
        if lexeme_span.start != expected_start || lexeme_span.end < lexeme_span.start {
            render_identical = false;
        }
        expected_start = lexeme_span.end;
    }
    render_identical &= expected_start == output.source().len();
    (expected_start, token_count, render_identical)
}

#[cfg(test)]
mod tests {
    use super::super::{dec_ref, reml_adt_t, reml_parse_string_release};
    use super::*;

    fn arg(value: &str) -> reml_string_t {
        reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }

    #[test]
    fn cold_cache_lexer_matches_legacy_diagnostics_and_lossless_observation() {
        let specification = r#"{"version":1,"initial_mode":"cmr-output-fixture","modes":["cmr-output-fixture"],"rules":[{"name":"name","token_kind":7,"pattern":{"kind":"literal","text":"name"},"priority":1,"channel":"main","active_modes":["cmr-output-fixture"],"mode_action":{"kind":"stay"}}],"limits":{"max_mode_depth":8,"max_token_bytes":1024,"max_rules":8,"max_pattern_states":128}}"#;
        let canonical = serde_json::to_string(&decode_lexer_spec(specification).unwrap()).unwrap();
        assert!(cached_lexer(&canonical).is_none());
        let carrier = box_string_from_str(&canonical).ptr();
        for source in ["name", "name!", ""] {
            let before = before_reml_parse_tokenize(carrier, arg("same-source"), arg(source));
            let current = reml_parse_tokenize(carrier, arg("same-source"), arg(source));
            assert!(!before.is_null() && !current.is_null());
            let before_view = lexer_output_from_ptr(before).unwrap();
            let current_view = lexer_output_from_ptr(current).unwrap();
            assert_eq!(
                before_lexer_output_observation(&before_view.output),
                lexer_output_observation(&current_view.output)
            );
            for lossless in [false, true] {
                let a = reml_parse_lexer_output_to_json(before, lossless);
                let b = reml_parse_lexer_output_to_json(current, lossless);
                assert_eq!(string_from_ptr_checked(&a), string_from_ptr_checked(&b));
                assert!(reml_parse_string_release(a));
                assert!(reml_parse_string_release(b));
            }
            drop(before_view);
            drop(current_view);
            assert!(reml_parse_lexer_output_release(before));
            assert!(reml_parse_lexer_output_release(current));
            assert!(
                cached_lexer(&canonical).is_none(),
                "cold tokenizeはcacheへ登録しない"
            );
        }
        unsafe { dec_ref(carrier) };
        let invalid = [0xff_u8];
        for input in [
            arg("{}"),
            reml_string_t {
                data: invalid.as_ptr(),
                length: 1,
            },
            arg(specification),
        ] {
            let before = before_reml_parse_lexer_spec_decode(input);
            let current = reml_parse_lexer_spec_decode(input);
            let a = unsafe { &*before.cast::<reml_adt_t>() };
            let b = unsafe { &*current.cast::<reml_adt_t>() };
            assert_eq!(a.tag, b.tag);
            assert_eq!(string_from_value(a.payload), string_from_value(b.payload));
            unsafe {
                dec_ref(before);
                dec_ref(current);
            }
        }
        assert!(cached_lexer(&canonical).is_some());
    }
    fn before_reml_parse_tokenize(
        specification: *const c_void,
        source_id: reml_string_t,
        source: reml_string_t,
    ) -> *mut c_void {
        if specification.is_null() {
            return std::ptr::null_mut();
        }
        let source_id = match string_from_ptr_checked(&source_id) {
            Ok(source_id) => source_id,
            Err(()) => return std::ptr::null_mut(),
        };
        let source = match string_from_ptr_checked(&source) {
            Ok(source) => source,
            Err(()) => return std::ptr::null_mut(),
        };
        let Some(canonical) = string_from_value(specification.cast_mut()) else {
            return std::ptr::null_mut();
        };
        let cached = COMPILED_LEXER_CACHE
            .get_or_init(|| Mutex::new(HashMap::new()))
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&canonical)
            .cloned();
        let compiled = match cached {
            Some(compiled) => compiled,
            None => {
                let Ok(spec) = decode_lexer_spec(&canonical) else {
                    return std::ptr::null_mut();
                };
                let Ok(compiled) = CompiledLexer::compile(spec) else {
                    return std::ptr::null_mut();
                };
                Arc::new(compiled)
            }
        };
        let output = compiled.tokenize(source_id, &source);
        lexer_output_into_ptr(output)
    }

    fn before_reml_parse_lexer_spec_decode(specification: reml_string_t) -> *mut c_void {
        let specification = match string_from_ptr_checked(&specification) {
            Ok(specification) => specification,
            Err(()) => {
                let error = box_string_from_str("parse.lexer.invalid_utf8").ptr();
                return unsafe { reml_result_err_payload(error) };
            }
        };
        let spec = match decode_lexer_spec(&specification) {
            Ok(spec) => spec,
            Err(error) => {
                let error = box_string_from_str(
                    &serde_json::json!({
                        "code": "parse.lexer.spec_decode",
                        "message": error.to_string(),
                    })
                    .to_string(),
                )
                .ptr();
                return unsafe { reml_result_err_payload(error) };
            }
        };
        match CompiledLexer::compile(spec.clone()) {
            Ok(compiled) => {
                let canonical = serde_json::to_string(&spec).unwrap_or(specification);
                let mut cache = COMPILED_LEXER_CACHE
                    .get_or_init(|| Mutex::new(HashMap::new()))
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if cache.len() < COMPILED_LEXER_CACHE_LIMIT {
                    cache
                        .entry(canonical.clone())
                        .or_insert_with(|| Arc::new(compiled));
                }
                unsafe { reml_result_ok_payload(box_string_from_str(&canonical).ptr()) }
            }
            Err(diagnostics) => {
                let encoded = serde_json::to_string(&diagnostics)
                    .unwrap_or_else(|_| r#"[{"code":"parse.lexer.diagnostic_encode"}]"#.into());
                unsafe { reml_result_err_payload(box_string_from_str(&encoded).ptr()) }
            }
        }
    }

    fn before_lexer_output_observation(output: &LexerOutput) -> Value {
        let mut expected_start = 0_usize;
        let mut token_count = 0_u64;
        let mut render_identical = true;
        for token in output.lossless_tokens() {
            let lexeme_span = token.lexeme_span();
            token_count = token_count.saturating_add(1);
            if lexeme_span.start != expected_start || lexeme_span.end < lexeme_span.start {
                render_identical = false;
            }
            expected_start = lexeme_span.end;
        }
        render_identical &= expected_start == output.source().len();
        let diagnostic = output.diagnostics.first();
        let memory = output.memory_attribution();
        let offset = diagnostic
            .and_then(|diagnostic| diagnostic.span.as_ref())
            .map_or(expected_start, |span| span.start.byte);
        serde_json::json!({
            "schema": "reml.std.parse.lexer-observation/1",
            "status": if output.complete && output.diagnostics.is_empty() { "success" } else { "failure" },
            "offset": offset,
            "consumed": offset > 0,
            "token_count": token_count,
            "render_identical": render_identical,
            "diagnostic_code": diagnostic.map_or("none", |diagnostic| diagnostic.code.as_str()),
            "diagnostic_count": output.diagnostics.len(),
            "memory": memory,
        })
    }
}
