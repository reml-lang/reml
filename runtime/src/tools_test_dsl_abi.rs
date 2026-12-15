//! Decodes native `std.tools.test` inputs and delegates to the existing parser test.
use crate::tools_test_error_abi::std_tools_test_error_result;
use crate::{
    config_i64_from_value, net_field_ptr, ok_result, reml_adt_payload, reml_get_type_tag,
    reml_is_ctor_tag, reml_source_metadata_adt, reml_tuple_get, reml_unbox_bool,
    runtime_collect_ptr_list, runtime_config_unit_payload, RemlAdt, RemlArray, RemlRecord,
    RemlTuple, REML_TAG_ADT, REML_TAG_ARRAY, REML_TAG_INT, REML_TAG_LIST, REML_TAG_RECORD,
    REML_TAG_STRING, REML_TAG_TUPLE,
};
use std::ffi::c_void;
unsafe fn std_tools_test_dsl_case_values(
    cases_ptr: *mut c_void,
) -> Result<Vec<*mut c_void>, crate::test::TestError> {
    if cases_ptr.is_null() {
        return Ok(Vec::new());
    }
    if unsafe { reml_get_type_tag(cases_ptr) } == REML_TAG_ARRAY {
        let array = unsafe { &*(cases_ptr as *const RemlArray) };
        if array.len < 0 || array.items.is_null() {
            return Err(crate::test::TestError::new(
                crate::test::TestErrorKind::HarnessFailure,
                "test_parser cases array is invalid",
            ));
        }
        let mut values = Vec::with_capacity(array.len as usize);
        for index in 0..array.len as usize {
            values.push(unsafe { *array.items.add(index) });
        }
        return Ok(values);
    }
    if unsafe { reml_get_type_tag(cases_ptr) } == REML_TAG_LIST {
        return Ok(unsafe { runtime_collect_ptr_list(cases_ptr) });
    }
    Err(crate::test::TestError::new(
        crate::test::TestErrorKind::HarnessFailure,
        "test_parser requires a List payload",
    ))
}

pub(super) unsafe fn std_tools_test_at_spec_from_input(
    at_ptr: *mut c_void,
) -> Result<Option<crate::test::dsl::AtSpec>, crate::test::TestError> {
    let raw_test_at =
        !at_ptr.is_null() && unsafe { reml_get_type_tag(at_ptr) } == REML_TAG_ADT && {
            let payload = unsafe { reml_adt_payload(at_ptr) };
            !payload.is_null() && unsafe { reml_get_type_tag(payload) } == REML_TAG_INT
        };
    let at_ptr = if raw_test_at {
        Some(at_ptr)
    } else {
        unsafe { std_tools_test_option_payload(at_ptr) }
    };
    let Some(at_ptr) = at_ptr else {
        return Ok(None);
    };
    if unsafe { reml_get_type_tag(at_ptr) } != REML_TAG_ADT {
        return Err(crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser at must be an ADT payload",
        ));
    }
    let payload = unsafe { reml_adt_payload(at_ptr) };
    let offset = unsafe { config_i64_from_value(payload) }.map_err(|_| {
        crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser offset payload must be Int",
        )
    })?;
    let offset = usize::try_from(offset).map_err(|_| {
        crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser offset must be non-negative",
        )
    })?;
    Ok(Some(crate::test::dsl::AtSpec::Offset(offset)))
}

unsafe fn std_tools_test_option_payload(value: *mut c_void) -> Option<*mut c_void> {
    if value.is_null() {
        return None;
    }
    if unsafe { reml_get_type_tag(value) } != REML_TAG_ADT {
        return Some(value);
    }
    if let Some(name) = unsafe { std_tools_test_constructor_name(value) } {
        return match name.as_str() {
            "None" => None,
            "Some" => Some(unsafe { reml_adt_payload(value) }),
            _ => Some(value),
        };
    }
    let adt = unsafe { &*(value as *const RemlAdt) };
    match (adt.tag, adt.payload.is_null()) {
        (0, true) => None,
        (1, _) => Some(adt.payload),
        _ => Some(value),
    }
}

unsafe fn std_tools_test_constructor_name(value: *mut c_void) -> Option<String> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_ADT {
        return None;
    }
    let mut name = crate::parse::ffi::reml_string_t {
        data: std::ptr::null(),
        length: 0,
    };
    if !unsafe { reml_source_metadata_adt(value, &mut name) }
        || name.data.is_null()
        || name.length < 0
    {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(name.data, name.length as usize) };
    Some(String::from_utf8_lossy(bytes).into_owned())
}

unsafe fn std_tools_test_is_constructor(value: *mut c_void, name: &str, fallback_tag: i32) -> bool {
    match unsafe { std_tools_test_constructor_name(value) } {
        Some(actual) => actual.rsplit('.').next() == Some(name),
        None => unsafe { reml_is_ctor_tag(value, fallback_tag) },
    }
}

unsafe fn std_tools_test_error_expectation_from_input(
    payload: *mut c_void,
) -> Result<crate::test::dsl::ErrorExpectation, crate::test::TestError> {
    if payload.is_null() {
        return Err(crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser error expectation payload is null",
        ));
    }
    let at_ptr = net_field_ptr(payload, 0);
    let code_ptr = net_field_ptr(payload, 1);
    let field_count = if unsafe { reml_get_type_tag(payload) } == REML_TAG_RECORD {
        unsafe { (*(payload as *const RemlRecord)).field_count.max(0) }
    } else {
        0
    };
    let message_ptr = if field_count >= 3 {
        net_field_ptr(payload, 2)
    } else {
        std::ptr::null_mut()
    };
    let code = crate::capability_abi_decode::capability_abi_string_from_ptr(code_ptr).ok_or_else(
        || {
            crate::test::TestError::new(
                crate::test::TestErrorKind::HarnessFailure,
                "test_parser error code must be Str",
            )
        },
    )?;
    Ok(crate::test::dsl::ErrorExpectation {
        code,
        at: unsafe { std_tools_test_at_spec_from_input(at_ptr) }?,
        message: unsafe { std_tools_test_option_payload(message_ptr) }
            .and_then(crate::capability_abi_decode::capability_abi_string_from_ptr),
    })
}

unsafe fn std_tools_test_is_ast_any_payload(payload: *mut c_void) -> bool {
    if payload.is_null() || unsafe { reml_get_type_tag(payload) } != REML_TAG_ADT {
        return false;
    }
    let is_any = unsafe { std_tools_test_is_constructor(payload, "Any", 0) };
    is_any && unsafe { reml_adt_payload(payload).is_null() }
}

unsafe fn std_tools_test_ast_exact_from_payload(
    payload: *mut c_void,
) -> Result<
    Option<crate::test::dsl::AstMatcher<crate::parse::ffi::ParseValue>>,
    crate::test::TestError,
> {
    if payload.is_null()
        || unsafe { reml_get_type_tag(payload) } != REML_TAG_ADT
        || !unsafe { std_tools_test_is_constructor(payload, "Exact", 1) }
    {
        return Ok(None);
    }
    let exact_payload = unsafe { reml_adt_payload(payload) };
    Ok(Some(crate::test::dsl::AstMatcher::Exact(
        crate::parse::ffi::parse_value_from_ptr(exact_payload),
    )))
}

unsafe fn std_tools_test_ast_pattern_from_payload(
    payload: *mut c_void,
) -> Result<
    Option<crate::test::dsl::AstMatcher<crate::parse::ffi::ParseValue>>,
    crate::test::TestError,
> {
    if payload.is_null()
        || unsafe { reml_get_type_tag(payload) } != REML_TAG_ADT
        || !unsafe { std_tools_test_is_constructor(payload, "Pattern", 2) }
    {
        return Ok(None);
    }
    let pattern_payload = unsafe { reml_adt_payload(payload) };
    if pattern_payload.is_null() || unsafe { reml_get_type_tag(pattern_payload) } != REML_TAG_STRING
    {
        return Ok(None);
    }
    let pattern = crate::capability_abi_decode::capability_abi_string_from_ptr(pattern_payload)
        .ok_or_else(|| {
            crate::test::TestError::new(
                crate::test::TestErrorKind::HarnessFailure,
                "test_parser ast pattern payload must be Str",
            )
        })?;
    Ok(Some(crate::test::dsl::AstMatcher::Pattern(pattern)))
}

unsafe fn std_tools_test_ast_list_pattern_from_payload(
    payload: *mut c_void,
) -> Result<
    Option<crate::test::dsl::AstMatcher<crate::parse::ffi::ParseValue>>,
    crate::test::TestError,
> {
    if payload.is_null()
        || unsafe { reml_get_type_tag(payload) } != REML_TAG_ADT
        || !unsafe { std_tools_test_is_constructor(payload, "List", 3) }
    {
        return Ok(None);
    }
    let list_payload = unsafe { reml_adt_payload(payload) };
    let items = unsafe { std_tools_test_dsl_case_values(list_payload) }?;
    let mut nested = Vec::with_capacity(items.len());
    for item in items {
        let Some(pattern) = (unsafe { std_tools_test_ast_pattern_from_payload(item) })? else {
            return Err(crate::test::TestError::new(
                crate::test::TestErrorKind::HarnessFailure,
                "test_parser ast list payload must contain Pattern(Str) only",
            ));
        };
        nested.push(pattern);
    }
    Ok(Some(crate::test::dsl::AstMatcher::List(nested)))
}

unsafe fn std_tools_test_read_string_pattern_pair(
    payload: *mut c_void,
) -> Result<
    Option<(
        String,
        crate::test::dsl::AstMatcher<crate::parse::ffi::ParseValue>,
    )>,
    crate::test::TestError,
> {
    let Some((key_ptr, value_ptr)) = (unsafe { read_dsl_record_matcher_pair_fields(payload) })
    else {
        return Ok(None);
    };
    let key =
        crate::capability_abi_decode::capability_abi_string_from_ptr(key_ptr).ok_or_else(|| {
            crate::test::TestError::new(
                crate::test::TestErrorKind::HarnessFailure,
                "test_parser ast record key must be Str",
            )
        })?;
    let Some(value) = (unsafe { std_tools_test_ast_pattern_from_payload(value_ptr) })? else {
        return Err(crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser ast record payload must contain Pattern(Str) values only",
        ));
    };
    Ok(Some((key, value)))
}

unsafe fn std_tools_test_read_string_pattern_or_list_pair(
    payload: *mut c_void,
) -> Result<
    Option<(
        String,
        crate::test::dsl::AstMatcher<crate::parse::ffi::ParseValue>,
    )>,
    crate::test::TestError,
> {
    let Some((key_ptr, value_ptr)) = (unsafe { read_dsl_record_matcher_pair_fields(payload) })
    else {
        return Ok(None);
    };
    let key =
        crate::capability_abi_decode::capability_abi_string_from_ptr(key_ptr).ok_or_else(|| {
            crate::test::TestError::new(
                crate::test::TestErrorKind::HarnessFailure,
                "test_parser ast record key must be Str",
            )
        })?;
    if let Some(value) = (unsafe { std_tools_test_ast_pattern_from_payload(value_ptr) })? {
        return Ok(Some((key, value)));
    }
    let Some(value) = (unsafe { std_tools_test_ast_list_pattern_from_payload(value_ptr) })? else {
        return Err(crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser ast record payload must contain Pattern(Str) or List([Pattern(Str)]) values only",
        ));
    };
    Ok(Some((key, value)))
}

unsafe fn std_tools_test_ast_record_tag_pattern_from_payload(
    payload: *mut c_void,
) -> Result<
    Option<crate::test::dsl::AstMatcher<crate::parse::ffi::ParseValue>>,
    crate::test::TestError,
> {
    if payload.is_null()
        || unsafe { reml_get_type_tag(payload) } != REML_TAG_ADT
        || !unsafe { std_tools_test_is_constructor(payload, "Record", 4) }
    {
        return Ok(None);
    }
    let record_payload = unsafe { reml_adt_payload(payload) };
    let items = unsafe { std_tools_test_dsl_case_values(record_payload) }?;
    let mut fields = Vec::with_capacity(items.len());
    for item in items {
        let Some((key, value)) = (unsafe { std_tools_test_read_string_pattern_pair(item) })? else {
            return Err(crate::test::TestError::new(
                crate::test::TestErrorKind::HarnessFailure,
                "test_parser ast record payload must be [(Str, Pattern(Str))]",
            ));
        };
        fields.push((key, value));
    }
    Ok(Some(crate::test::dsl::AstMatcher::Record(fields)))
}

unsafe fn std_tools_test_ast_record_pattern_or_list_from_payload(
    payload: *mut c_void,
) -> Result<
    Option<crate::test::dsl::AstMatcher<crate::parse::ffi::ParseValue>>,
    crate::test::TestError,
> {
    if payload.is_null()
        || unsafe { reml_get_type_tag(payload) } != REML_TAG_ADT
        || !unsafe { std_tools_test_is_constructor(payload, "Record", 4) }
    {
        return Ok(None);
    }
    let record_payload = unsafe { reml_adt_payload(payload) };
    let items = unsafe { std_tools_test_dsl_case_values(record_payload) }?;
    let mut fields = Vec::with_capacity(items.len());
    for item in items {
        let Some((key, value)) =
            (unsafe { std_tools_test_read_string_pattern_or_list_pair(item) })?
        else {
            return Err(crate::test::TestError::new(
                crate::test::TestErrorKind::HarnessFailure,
                "test_parser ast record payload must be [(Str, Pattern(Str) | List([Pattern(Str)]))]",
            ));
        };
        fields.push((key, value));
    }
    Ok(Some(crate::test::dsl::AstMatcher::Record(fields)))
}

unsafe fn std_tools_test_matcher_from_payload(
    payload: *mut c_void,
) -> Result<crate::test::dsl::AstMatcher<crate::parse::ffi::ParseValue>, crate::test::TestError> {
    if unsafe { std_tools_test_is_ast_any_payload(payload) } {
        return Ok(crate::test::dsl::AstMatcher::Any);
    }
    if let Some(matcher) = unsafe { std_tools_test_ast_exact_from_payload(payload) }? {
        return Ok(matcher);
    }
    if let Some(matcher) = unsafe { std_tools_test_ast_pattern_from_payload(payload) }? {
        return Ok(matcher);
    }
    if let Some(matcher) =
        unsafe { std_tools_test_ast_record_pattern_or_list_from_payload(payload) }?
    {
        return Ok(matcher);
    }
    if let Some(matcher) = unsafe { std_tools_test_ast_record_tag_pattern_from_payload(payload) }? {
        return Ok(matcher);
    }
    if let Some(matcher) = unsafe { std_tools_test_ast_list_pattern_from_payload(payload) }? {
        return Ok(matcher);
    }
    Err(crate::test::TestError::new(
        crate::test::TestErrorKind::HarnessFailure,
        "test_parser matcher is invalid",
    ))
}

pub(super) unsafe fn std_tools_test_dsl_cases_from_input(
    cases_ptr: *mut c_void,
) -> Result<Vec<crate::test::dsl::DslCase<crate::parse::ffi::ParseValue>>, crate::test::TestError> {
    let values = unsafe { std_tools_test_dsl_case_values(cases_ptr) }?;
    let mut cases = Vec::with_capacity(values.len());
    for (index, value) in values.into_iter().enumerate() {
        cases.push(unsafe { decode_dsl_case(value, index) }?);
    }
    Ok(cases)
}

unsafe fn read_dsl_case_fields(value: *mut c_void) -> (*mut c_void, *mut c_void, *mut c_void) {
    let expect_ptr = net_field_ptr(value, 0);
    let field_count = if unsafe { reml_get_type_tag(value) } == REML_TAG_RECORD {
        unsafe { (*(value as *const RemlRecord)).field_count.max(0) }
    } else {
        0
    };
    let (name_ptr, source_ptr) = if field_count >= 3 {
        (net_field_ptr(value, 1), net_field_ptr(value, 2))
    } else {
        (std::ptr::null_mut(), net_field_ptr(value, 1))
    };
    (expect_ptr, name_ptr, source_ptr)
}

unsafe fn decode_dsl_metrics(
    payload: *mut c_void,
) -> Result<crate::test::dsl::DslExpectation<crate::parse::ffi::ParseValue>, crate::test::TestError>
{
    let matcher = unsafe { std_tools_test_matcher_from_payload(reml_tuple_get(payload, 0)) }?;
    let min = unsafe { config_i64_from_value(reml_tuple_get(payload, 1)) }.map_err(|_| {
        crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser metrics expects Int",
        )
    })?;
    let min = u64::try_from(min).map_err(|_| {
        crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser metrics minimum must be non-negative",
        )
    })?;
    Ok(crate::test::dsl::DslExpectation::Metrics(matcher, min))
}

unsafe fn decode_dsl_recovered(
    payload: *mut c_void,
) -> Result<crate::test::dsl::DslExpectation<crate::parse::ffi::ParseValue>, crate::test::TestError>
{
    let matcher = unsafe { std_tools_test_matcher_from_payload(reml_tuple_get(payload, 0)) }?;
    let recovered = unsafe { reml_unbox_bool(reml_tuple_get(payload, 1)) };
    Ok(crate::test::dsl::DslExpectation::Recovered(
        matcher, recovered,
    ))
}

unsafe fn read_dsl_span_native_bounds(
    payload: *mut c_void,
) -> Result<(i64, i64), crate::test::TestError> {
    let start = unsafe { config_i64_from_value(reml_tuple_get(payload, 1)) }.map_err(|_| {
        crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser ast_span start expects Int",
        )
    })?;
    let end = unsafe { config_i64_from_value(reml_tuple_get(payload, 2)) }.map_err(|_| {
        crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser ast_span end expects Int",
        )
    })?;

    Ok((start, end))
}

fn validate_dsl_span_bounds(
    start: i64,
    end: i64,
) -> Result<(usize, usize), crate::test::TestError> {
    let start = usize::try_from(start).map_err(|_| {
        crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser ast_span start must be non-negative",
        )
    })?;
    let end = usize::try_from(end).map_err(|_| {
        crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser ast_span end must be non-negative",
        )
    })?;
    if start > end {
        return Err(crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser ast_span start must not exceed end",
        ));
    }

    Ok((start, end))
}

unsafe fn decode_dsl_ast_span(
    payload: *mut c_void,
) -> Result<crate::test::dsl::DslExpectation<crate::parse::ffi::ParseValue>, crate::test::TestError>
{
    let matcher = unsafe { std_tools_test_matcher_from_payload(reml_tuple_get(payload, 0)) }?;
    let (start, end) = unsafe { read_dsl_span_native_bounds(payload) }?;
    let (start, end) = validate_dsl_span_bounds(start, end)?;
    Ok(crate::test::dsl::DslExpectation::AstSpan(
        matcher, start, end,
    ))
}

unsafe fn decode_dsl_ast_rest(
    payload: *mut c_void,
) -> Result<crate::test::dsl::DslExpectation<crate::parse::ffi::ParseValue>, crate::test::TestError>
{
    let matcher = unsafe { std_tools_test_matcher_from_payload(reml_tuple_get(payload, 0)) }?;
    let rest = crate::capability_abi_decode::capability_abi_string_from_ptr(unsafe {
        reml_tuple_get(payload, 1)
    })
    .ok_or_else(|| {
        crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser ast_rest expects Str",
        )
    })?;
    Ok(crate::test::dsl::DslExpectation::AstRest(matcher, rest))
}

unsafe fn decode_dsl_golden(
    payload: *mut c_void,
) -> Result<crate::test::dsl::DslExpectation<crate::parse::ffi::ParseValue>, crate::test::TestError>
{
    let read_path = |slot| {
        crate::capability_abi_decode::capability_abi_string_from_ptr(net_field_ptr(payload, slot))
            .ok_or_else(|| {
                crate::test::TestError::new(
                    crate::test::TestErrorKind::HarnessFailure,
                    "test_parser golden path must be Str",
                )
            })
    };
    Ok(crate::test::dsl::DslExpectation::Golden(
        crate::test::dsl::GoldenCase::new(
            read_path(0)?,
            read_path(3)?,
            read_path(1)?,
            read_path(2)?,
        ),
    ))
}

unsafe fn decode_dsl_expectation(
    expect_ptr: *mut c_void,
    payload: *mut c_void,
    index: usize,
) -> Result<crate::test::dsl::DslExpectation<crate::parse::ffi::ParseValue>, crate::test::TestError>
{
    Ok(
        if unsafe { std_tools_test_is_constructor(expect_ptr, "Golden", 6) } {
            unsafe { decode_dsl_golden(payload) }?
        } else if unsafe { std_tools_test_is_constructor(expect_ptr, "AstRest", 2) } {
            unsafe { decode_dsl_ast_rest(payload) }?
        } else if unsafe { std_tools_test_is_constructor(expect_ptr, "AstSpan", 3) } {
            unsafe { decode_dsl_ast_span(payload) }?
        } else if unsafe { std_tools_test_is_constructor(expect_ptr, "Recovered", 4) } {
            unsafe { decode_dsl_recovered(payload) }?
        } else if unsafe { std_tools_test_is_constructor(expect_ptr, "Metrics", 5) } {
            unsafe { decode_dsl_metrics(payload) }?
        } else if !payload.is_null() && unsafe { reml_get_type_tag(payload) } == REML_TAG_RECORD {
            let expectation = unsafe { std_tools_test_error_expectation_from_input(payload) }?;
            crate::test::dsl::DslExpectation::Error(expectation)
        } else {
            crate::test::dsl::DslExpectation::Ast(
                unsafe { std_tools_test_matcher_from_payload(payload) }
                    .map_err(|error| error.with_context("case_index", index.to_string()))?,
            )
        },
    )
}

unsafe fn decode_dsl_case(
    value: *mut c_void,
    index: usize,
) -> Result<crate::test::dsl::DslCase<crate::parse::ffi::ParseValue>, crate::test::TestError> {
    if value.is_null() {
        return Err(crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser case is null",
        )
        .with_context("case_index", index.to_string()));
    }
    let (expect_ptr, name_ptr, source_ptr) = unsafe { read_dsl_case_fields(value) };
    let source = crate::capability_abi_decode::capability_abi_string_from_ptr(source_ptr)
        .ok_or_else(|| {
            crate::test::TestError::new(
                crate::test::TestErrorKind::HarnessFailure,
                "test_parser source must be Str",
            )
            .with_context("case_index", index.to_string())
        })?;
    if expect_ptr.is_null() || unsafe { reml_get_type_tag(expect_ptr) } != REML_TAG_ADT {
        return Err(crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser expect must be an ADT payload",
        )
        .with_context("case_index", index.to_string()));
    }
    let payload = unsafe { reml_adt_payload(expect_ptr) };
    let expect = unsafe { decode_dsl_expectation(expect_ptr, payload, index) }?;
    Ok(crate::test::dsl::DslCase {
        name: crate::capability_abi_decode::capability_abi_string_from_ptr(name_ptr),
        source,
        expect,
    })
}

#[export_name = "Test_u002Etest_parser"]
pub extern "C" fn std_tools_test_test_parser(
    parser: *mut crate::parse::ffi::reml_parse_parser_t,
    cases: *mut c_void,
) -> *mut c_void {
    let Some(parser) = crate::parse::ffi::parser_from_ptr(parser) else {
        return std_tools_test_error_result(crate::test::TestError::new(
            crate::test::TestErrorKind::HarnessFailure,
            "test_parser parser handle is null",
        ));
    };
    let cases = match unsafe { std_tools_test_dsl_cases_from_input(cases) } {
        Ok(cases) => cases,
        Err(error) => return std_tools_test_error_result(error),
    };
    match crate::test::dsl::test_parser(parser, &cases) {
        Ok(()) => ok_result(unsafe { runtime_config_unit_payload() }),
        Err(error) => std_tools_test_error_result(error),
    }
}

unsafe fn read_dsl_record_matcher_pair_fields(
    payload: *mut c_void,
) -> Option<(*mut c_void, *mut c_void)> {
    if payload.is_null() {
        return None;
    }
    let tag = unsafe { reml_get_type_tag(payload) };
    let (key_ptr, value_ptr) = match tag {
        REML_TAG_TUPLE => {
            let tuple = payload as *const RemlTuple;
            if tuple.is_null() || unsafe { (*tuple).len } < 2 || unsafe { (*tuple).items }.is_null()
            {
                return None;
            }
            (unsafe { *(*tuple).items.add(0) }, unsafe {
                *(*tuple).items.add(1)
            })
        }
        REML_TAG_RECORD => {
            let record = payload as *const RemlRecord;
            if record.is_null()
                || unsafe { (*record).field_count } < 2
                || unsafe { (*record).values }.is_null()
            {
                return None;
            }
            (unsafe { *(*record).values.add(0) }, unsafe {
                *(*record).values.add(1)
            })
        }
        _ => return None,
    };
    Some((key_ptr, value_ptr))
}

#[cfg(test)]
mod tools_dsl_boundary_tests {
    use super::*;
    use crate::test::dsl::{AstMatcher, DslExpectation};
    use crate::{
        dec_ref, net_box_string, reml_array_from, reml_box_bool, reml_record_from,
        std_tools_test_case, std_tools_test_error_expectation, std_tools_test_expectation_ast,
        std_tools_test_expectation_ast_rest, std_tools_test_expectation_ast_span,
        std_tools_test_expectation_error, std_tools_test_expectation_golden,
        std_tools_test_expectation_metrics, std_tools_test_expectation_recovered,
        std_tools_test_golden_case, std_tools_test_matcher_any,
    };
    fn text(value: &str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }
    fn decode_expectation(
        expect: *mut c_void,
    ) -> Result<Vec<crate::test::dsl::DslCase<crate::parse::ffi::ParseValue>>, crate::test::TestError>
    {
        let case = std_tools_test_case(text("cmr.dsl"), text("source"), expect);
        let mut items = [case];
        let array = unsafe { reml_array_from(1, items.as_mut_ptr()) };
        let result = unsafe { std_tools_test_dsl_cases_from_input(array) };
        // The fixture returns only the Any matcher and owned strings. It never borrows an Exact matcher.
        unsafe {
            dec_ref(array);
            dec_ref(case);
            dec_ref(expect);
        }
        result
    }
    #[test]
    fn tools_dsl_keeps_seven_expectation_shapes_and_owned_strings() {
        let any = std_tools_test_matcher_any();
        assert!(matches!(
            &decode_expectation(std_tools_test_expectation_ast(any)).unwrap()[0].expect,
            DslExpectation::Ast(AstMatcher::Any)
        ));
        assert!(
            matches!(&decode_expectation(std_tools_test_expectation_ast_rest(any,text("tail"))).unwrap()[0].expect,DslExpectation::AstRest(AstMatcher::Any,s) if s=="tail")
        );
        assert!(matches!(
            &decode_expectation(std_tools_test_expectation_ast_span(any, 1, 3)).unwrap()[0].expect,
            DslExpectation::AstSpan(AstMatcher::Any, 1, 3)
        ));
        assert!(matches!(
            &decode_expectation(std_tools_test_expectation_recovered(any, true)).unwrap()[0].expect,
            DslExpectation::Recovered(AstMatcher::Any, true)
        ));
        assert!(matches!(
            &decode_expectation(std_tools_test_expectation_metrics(any, 7)).unwrap()[0].expect,
            DslExpectation::Metrics(AstMatcher::Any, 7)
        ));
        let record = std_tools_test_error_expectation(
            text("parse.error"),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        let error = decode_expectation(std_tools_test_expectation_error(record)).unwrap();
        assert!(
            matches!(&error[0].expect,DslExpectation::Error(e) if e.code=="parse.error" && e.at.is_none() && e.message.is_none())
        );
        let golden = std_tools_test_golden_case(
            text("gold"),
            text("input.reml"),
            text("ast.snap"),
            text("error.snap"),
        );
        let parsed = decode_expectation(std_tools_test_expectation_golden(golden)).unwrap();
        let DslExpectation::Golden(g) = &parsed[0].expect else {
            panic!("Golden shape")
        };
        assert_eq!(g.case_id, "gold");
        assert_eq!(g.input_path, std::path::PathBuf::from("input.reml"));
        assert_eq!(g.expected_ast_path, std::path::PathBuf::from("ast.snap"));
        assert_eq!(
            g.expected_error_path,
            std::path::PathBuf::from("error.snap")
        );
        assert_eq!(parsed[0].name.as_deref(), Some("cmr.dsl"));
        assert_eq!(parsed[0].source, "source");
        unsafe {
            dec_ref(any);
            dec_ref(record);
            dec_ref(golden);
        }
    }
    #[test]
    fn tools_dsl_keeps_source_before_expect_rejection_and_case_index_scope() {
        assert!(
            unsafe { std_tools_test_dsl_cases_from_input(std::ptr::null_mut()) }
                .unwrap()
                .is_empty()
        );
        let wrong = unsafe { reml_box_bool(1) };
        let mut fields = [std::ptr::null_mut(), std::ptr::null_mut(), wrong];
        let case = unsafe { reml_record_from(3, fields.as_mut_ptr()) };
        let mut items = [case];
        let array = unsafe { reml_array_from(1, items.as_mut_ptr()) };
        let error = unsafe { std_tools_test_dsl_cases_from_input(array) }.unwrap_err();
        assert_eq!(error.message, "test_parser source must be Str");
        assert_eq!(
            error.context.get("case_index").map(String::as_str),
            Some("0")
        );
        unsafe {
            dec_ref(array);
            dec_ref(case);
            dec_ref(wrong);
        }
        let any = std_tools_test_matcher_any();
        let error =
            decode_expectation(std_tools_test_expectation_ast_span(any, -1, 2)).unwrap_err();
        assert_eq!(
            error.message,
            "test_parser ast_span start must be non-negative"
        );
        assert!(!error.context.contains_key("case_index"));
        let null_matcher = std_tools_test_expectation_ast(std::ptr::null_mut());
        let error = decode_expectation(null_matcher).unwrap_err();
        assert_eq!(error.message, "test_parser matcher is invalid");
        assert_eq!(
            error.context.get("case_index").map(String::as_str),
            Some("0")
        );
        unsafe {
            dec_ref(any);
        }
    }
    #[test]
    fn tools_dsl_keeps_end_type_rejection_before_start_range_rejection() {
        let any = std_tools_test_matcher_any();
        let start = unsafe { crate::reml_box_i64(-1) };
        let end = unsafe { net_box_string("invalid") };
        let mut values = [any, start, end];
        let tuple = unsafe { crate::reml_tuple_from(3, values.as_mut_ptr()) };
        let expect = unsafe { crate::reml_adt_new(3, tuple) };
        let error = decode_expectation(expect).unwrap_err();
        assert_eq!(error.message, "test_parser ast_span end expects Int");
        unsafe {
            dec_ref(tuple);
            dec_ref(any);
            dec_ref(start);
            dec_ref(end);
        }
    }
}
