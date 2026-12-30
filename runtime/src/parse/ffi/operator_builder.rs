//! Private operator builder snapshots and registry, configuration projection, and native callbacks.
use super::callback_carriers::{OwnedClosurePtr, TernaryBuildPtr};
use super::registered_handles::{
    registered_arc_clone, registered_arc_into_ptr, registered_arc_release, registered_arc_retain,
};
use super::{
    field_ptr, parser_as_unit, parser_from_ptr, parser_into_ptr, record_field_count,
    reml_get_type_tag, reml_op_level_new, reml_parse_parser_t, source_metadata, string_from_value,
    string_list_from_value, unit_value, FfiParser, ParseValue, REML_TAG_RECORD,
};
use crate::parse::combinator::{
    self, BinaryOp, ExprBuilderConfig, ExprCommit, ExprOpLevel, Parser, TernaryOp, UnaryOp,
};
use crate::parse::op_builder::{
    FixitySymbol as LegacyFixity, OpBuilder as LegacyOpBuilder, OperatorSpec,
};
use std::{
    collections::HashSet,
    env,
    ffi::c_void,
    sync::{Arc, Mutex, OnceLock},
};

static LEGACY_OP_BUILDER_HANDLES: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();

static PRECEDENCE_BUILDER_HANDLES: OnceLock<Mutex<HashSet<usize>>> = OnceLock::new();

/// Stores an immutable snapshot for building an operator precedence table.
#[derive(Clone)]
struct PrecedenceBuilder {
    operand: FfiParser,
    levels: Vec<ExprOpLevel<ParseValue>>,
    config: ExprBuilderConfig,
}

/// Stores the operator definitions at one precedence level.
struct LevelBuilder {
    level: ExprOpLevel<ParseValue>,
}

/// Declarative builder retained by the legacy `std.parse.op.OpBuilder` ABI.
type LegacyOpBuilderHandle = LegacyOpBuilder;

/// Checks whether precedence configuration debug logging is enabled.
fn precedence_config_log_enabled() -> bool {
    let value = env::var("REML_DEBUG_PRECEDENCE_CONFIG").unwrap_or_default();
    matches!(
        value.as_str(),
        "1" | "true" | "TRUE" | "yes" | "YES" | "on" | "ON"
    )
}

/// Checks whether operator-level construction logging is enabled.
fn op_level_log_enabled() -> bool {
    let value = env::var("REML_DEBUG_OP_LEVEL").unwrap_or_default();
    matches!(
        value.as_str(),
        "1" | "true" | "TRUE" | "yes" | "YES" | "on" | "ON"
    )
}

/// Borrows the precedence builder from an FFI handle.
unsafe fn precedence_builder_arc_from_ptr(
    ptr: *mut reml_parse_parser_t,
) -> Option<Arc<PrecedenceBuilder>> {
    unsafe { registered_arc_clone(ptr.cast_const().cast(), &PRECEDENCE_BUILDER_HANDLES) }
}

/// Converts a precedence builder into an FFI handle.
fn precedence_builder_into_ptr(builder: PrecedenceBuilder) -> *mut reml_parse_parser_t {
    registered_arc_into_ptr(builder, &PRECEDENCE_BUILDER_HANDLES).cast()
}

unsafe fn legacy_op_builder_arc_from_ptr(
    ptr: *mut reml_parse_parser_t,
) -> Option<Arc<LegacyOpBuilderHandle>> {
    unsafe { registered_arc_clone(ptr.cast_const().cast(), &LEGACY_OP_BUILDER_HANDLES) }
}

fn legacy_op_builder_into_ptr(builder: LegacyOpBuilderHandle) -> *mut reml_parse_parser_t {
    registered_arc_into_ptr(builder, &LEGACY_OP_BUILDER_HANDLES).cast()
}

fn legacy_fixity_from_value(value: *mut c_void) -> Option<LegacyFixity> {
    let raw = string_from_value(value).or_else(|| source_metadata(value, true))?;
    let label = raw
        .rsplit(['.', ':'])
        .find(|part| !part.is_empty())
        .unwrap_or(raw.as_str());
    match label {
        "prefix" => Some(LegacyFixity::Prefix),
        "postfix" => Some(LegacyFixity::Postfix),
        "infix_left" => Some(LegacyFixity::InfixLeft),
        "infix_right" => Some(LegacyFixity::InfixRight),
        "infix_nonassoc" => Some(LegacyFixity::InfixNonassoc),
        "ternary" => Some(LegacyFixity::Ternary),
        _ => None,
    }
}

fn legacy_unit_token(token: &str) -> Parser<()> {
    combinator::symbol(None::<Parser<()>>, token)
}

fn legacy_expr_level(level: &crate::parse::op_builder::OpLevel) -> ExprOpLevel<ParseValue> {
    let mut result = ExprOpLevel::default();
    for operator in &level.operators {
        match (level.fixity, operator) {
            (LegacyFixity::Prefix, OperatorSpec::Token(token)) => {
                result.prefix.push(legacy_unary_token(token));
            }
            (LegacyFixity::Postfix, OperatorSpec::Token(token)) => {
                result.postfix.push(legacy_unary_token(token));
            }
            (LegacyFixity::InfixLeft, OperatorSpec::Token(token)) => {
                result.infixl.push(legacy_binary_token(token));
            }
            (LegacyFixity::InfixRight, OperatorSpec::Token(token)) => {
                result.infixr.push(legacy_binary_token(token));
            }
            (LegacyFixity::InfixNonassoc, OperatorSpec::Token(token)) => {
                result.infixn.push(legacy_binary_token(token));
            }
            (LegacyFixity::Ternary, OperatorSpec::Ternary { head, mid }) => {
                result.ternary.push(legacy_ternary_tokens(head, mid));
            }
            _ => {}
        }
    }
    result
}

/// Borrows the level builder from an FFI handle.
fn level_builder_from_ptr(ptr: *mut c_void) -> Option<&'static mut LevelBuilder> {
    if ptr.is_null() {
        return None;
    }
    unsafe { Some(&mut *(ptr as *mut LevelBuilder)) }
}

/// Returns unit from the default ternary operator builder.
fn ternary_unit(_: ParseValue, _: ParseValue, _: ParseValue) -> ParseValue {
    unit_value()
}

/// Creates a `UnaryOp` from a unary operator callback.
fn unary_call_from(func_ptr: *mut c_void) -> UnaryOp<ParseValue> {
    let callback = (!func_ptr.is_null()).then(|| OwnedClosurePtr::from_borrowed(func_ptr));
    Arc::new(move |value: ParseValue| unsafe {
        let Some(callback) = callback.as_ref() else {
            return unit_value();
        };
        let mut argv = [value.ptr()];
        let result = crate::callback::call(callback.as_ptr(), &mut argv);
        if result.is_null() {
            unit_value()
        } else {
            ParseValue(result)
        }
    })
}

/// Creates a `BinaryOp` from a binary operator callback.
pub(super) fn binary_call_from(func_ptr: *mut c_void) -> BinaryOp<ParseValue> {
    let callback = (!func_ptr.is_null()).then(|| OwnedClosurePtr::from_borrowed(func_ptr));
    Arc::new(move |lhs: ParseValue, rhs: ParseValue| unsafe {
        let Some(callback) = callback.as_ref() else {
            return unit_value();
        };
        let mut argv = [lhs.ptr(), rhs.ptr()];
        let result = crate::callback::call(callback.as_ptr(), &mut argv);
        if result.is_null() {
            unit_value()
        } else {
            ParseValue(result)
        }
    })
}

/// Creates a builder for an operator precedence parser.
///
/// # Notes
///
/// - Returns null if `_operand` is null.
#[export_name = "reml_std_parse_precedence"]
pub extern "C" fn reml_parse_precedence(
    _operand: *mut reml_parse_parser_t,
    _config: *mut c_void,
) -> *mut reml_parse_parser_t {
    let operand = match parser_from_ptr(_operand) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let Some(config) = decode_precedence_config(_config) else {
        return std::ptr::null_mut();
    };
    precedence_builder_into_ptr(PrecedenceBuilder {
        operand,
        levels: Vec::new(),
        config,
    })
}

/// Adds an operator level to the builder.
///
/// # Notes
///
/// - Returns null if `_builder` is null.
///
/// # Safety
///
/// - `_builder` must be a valid precedence builder handle or null.
/// - A non-null `_level` must be a function object.
#[export_name = "reml_std_parse_precedence_level"]
pub unsafe extern "C" fn reml_parse_precedence_level(
    _builder: *mut reml_parse_parser_t,
    _level: *mut c_void,
) -> *mut reml_parse_parser_t {
    crate::callback::propagating(|| {
        let builder = match unsafe { precedence_builder_arc_from_ptr(_builder) } {
            Some(value) => value,
            None => return std::ptr::null_mut(),
        };
        let mut next = (*builder).clone();
        if _level.is_null() {
            next.levels.push(ExprOpLevel::default());
            return precedence_builder_into_ptr(next);
        }
        let level_ptr = Box::into_raw(Box::new(LevelBuilder {
            level: ExprOpLevel::default(),
        }));
        let level = invoke_level_callback(_level, level_ptr);
        next.levels.push(level);
        unsafe {
            drop(Box::from_raw(level_ptr));
        }
        if crate::callback::panicked() {
            return std::ptr::null_mut();
        }
        precedence_builder_into_ptr(next)
    })
}

/// Builds the final parser from a precedence builder snapshot.
///
/// # Notes
///
/// - Returns null if `_builder` is null.
#[export_name = "reml_std_parse_precedence_build"]
pub extern "C" fn reml_parse_precedence_build(
    _builder: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let builder = match unsafe { precedence_builder_arc_from_ptr(_builder) } {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let operand = builder.operand.clone();
    let levels = builder.levels.clone();
    let config = builder.config.clone();
    let parser = combinator::typed_expr_builder(operand, levels, config);
    parser_into_ptr(parser)
}

/// Retains one shared ownership reference to the `PrecedenceBuilder`. A null pointer is a no-op.
///
/// # Safety
///
/// A non-null `builder` must represent an unreleased ownership reference returned
/// by `precedence`, `level`, or `retain_v1`.
#[export_name = "reml_std_parse_precedence_builder_retain_v1"]
pub unsafe extern "C" fn reml_parse_precedence_builder_retain(builder: *mut reml_parse_parser_t) {
    let _ = unsafe {
        registered_arc_retain::<PrecedenceBuilder>(builder.cast(), &PRECEDENCE_BUILDER_HANDLES)
    };
}

/// Releases one shared ownership reference to the `PrecedenceBuilder`. A null pointer is a no-op.
///
/// # Safety
///
/// A non-null `builder` must represent an unreleased ownership reference.
#[export_name = "reml_std_parse_precedence_builder_release_v1"]
pub unsafe extern "C" fn reml_parse_precedence_builder_release(builder: *mut reml_parse_parser_t) {
    let _ = unsafe {
        registered_arc_release::<PrecedenceBuilder>(builder.cast(), &PRECEDENCE_BUILDER_HANDLES)
    };
}

/// Creates a compatibility `std.parse.op.OpBuilder`.
#[export_name = "reml_std_parse_opbuilder_new"]
pub extern "C" fn reml_parse_opbuilder_new() -> *mut reml_parse_parser_t {
    legacy_op_builder_into_ptr(LegacyOpBuilderHandle::new())
}

/// Adds a precedence level to the compatibility `OpBuilder`.
#[export_name = "reml_std_parse_opbuilder_level"]
pub extern "C" fn reml_parse_opbuilder_level(
    builder: *mut reml_parse_parser_t,
    priority: i64,
    fixity: *mut c_void,
    tokens: *mut c_void,
) -> *mut reml_parse_parser_t {
    let Some(builder_ref) = (unsafe { legacy_op_builder_arc_from_ptr(builder) }) else {
        return std::ptr::null_mut();
    };
    let Some(fixity) = legacy_fixity_from_value(fixity) else {
        return std::ptr::null_mut();
    };
    let Ok(tokens) = string_list_from_value(tokens) else {
        return std::ptr::null_mut();
    };
    let mut next = (*builder_ref).clone();
    if next.level(priority, fixity, tokens).is_err() {
        return std::ptr::null_mut();
    }
    legacy_op_builder_into_ptr(next)
}

/// Builds an executable expression parser from a compatibility `OpBuilder` and an atom parser.
#[export_name = "reml_std_parse_opbuilder_build"]
pub extern "C" fn reml_parse_opbuilder_build(
    builder: *mut reml_parse_parser_t,
    atom: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some(atom) = parser_from_ptr(atom) else {
        return std::ptr::null_mut();
    };
    let Some(builder) = (unsafe { legacy_op_builder_arc_from_ptr(builder) }) else {
        return std::ptr::null_mut();
    };
    let Ok(table) = (*builder).clone().build() else {
        return std::ptr::null_mut();
    };
    let levels = table.levels().iter().map(legacy_expr_level).collect();
    parser_into_ptr(combinator::expr_builder(
        atom,
        levels,
        ExprBuilderConfig {
            space: None,
            operand_label: None,
            commit_style: ExprCommit::CommitOperators,
        },
    ))
}

/// Retains one shared ownership reference to the immutable `OpBuilder` snapshot.
///
/// # Safety
/// `builder` must be a live `OpBuilder` handle created by this ABI or null.
#[export_name = "reml_std_parse_opbuilder_retain"]
pub unsafe extern "C" fn reml_parse_opbuilder_retain(builder: *mut reml_parse_parser_t) {
    let _ = unsafe {
        registered_arc_retain::<LegacyOpBuilderHandle>(builder.cast(), &LEGACY_OP_BUILDER_HANDLES)
    };
}

/// Releases one shared ownership reference to the immutable `OpBuilder` snapshot.
///
/// # Safety
/// `builder` must be an `OpBuilder` handle created by this ABI that represents an unreleased ownership reference, or null.
#[export_name = "reml_std_parse_opbuilder_release"]
pub unsafe extern "C" fn reml_parse_opbuilder_release(builder: *mut reml_parse_parser_t) {
    let _ = unsafe {
        registered_arc_release::<LegacyOpBuilderHandle>(builder.cast(), &LEGACY_OP_BUILDER_HANDLES)
    };
}

#[no_mangle]
/// Adds a prefix operator to the level.
///
/// # Notes
///
/// - Does nothing if `_builder` or `_parser` is null.
pub extern "C" fn reml_op_level_add_prefix(
    _builder: *mut c_void,
    _parser: *mut reml_parse_parser_t,
) {
    let builder = match level_builder_from_ptr(_builder) {
        Some(value) => value,
        None => return,
    };
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return,
    };
    builder
        .level
        .prefix
        .push(parser.map(|value| unary_call_from(value.ptr())));
    if op_level_log_enabled() {
        eprintln!(
            "[DEBUG] op_level_add_prefix: level_prefix={}",
            builder.level.prefix.len()
        );
    }
}

#[no_mangle]
/// Adds a postfix operator to the level.
///
/// # Notes
///
/// - Does nothing if `_builder` or `_parser` is null.
pub extern "C" fn reml_op_level_add_postfix(
    _builder: *mut c_void,
    _parser: *mut reml_parse_parser_t,
) {
    let builder = match level_builder_from_ptr(_builder) {
        Some(value) => value,
        None => return,
    };
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return,
    };
    builder
        .level
        .postfix
        .push(parser.map(|value| unary_call_from(value.ptr())));
    if op_level_log_enabled() {
        eprintln!(
            "[DEBUG] op_level_add_postfix: level_postfix={}",
            builder.level.postfix.len()
        );
    }
}

#[no_mangle]
/// Adds a left-associative infix operator to the level.
///
/// # Notes
///
/// - Does nothing if `_builder` or `_parser` is null.
pub extern "C" fn reml_op_level_add_infixl(
    _builder: *mut c_void,
    _parser: *mut reml_parse_parser_t,
) {
    let builder = match level_builder_from_ptr(_builder) {
        Some(value) => value,
        None => return,
    };
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return,
    };
    builder
        .level
        .infixl
        .push(parser.map(|value| binary_call_from(value.ptr())));
    if op_level_log_enabled() {
        eprintln!(
            "[DEBUG] op_level_add_infixl: level_infixl={}",
            builder.level.infixl.len()
        );
    }
}

#[no_mangle]
/// Adds a right-associative infix operator to the level.
///
/// # Notes
///
/// - Does nothing if `_builder` or `_parser` is null.
pub extern "C" fn reml_op_level_add_infixr(
    _builder: *mut c_void,
    _parser: *mut reml_parse_parser_t,
) {
    let builder = match level_builder_from_ptr(_builder) {
        Some(value) => value,
        None => return,
    };
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return,
    };
    builder
        .level
        .infixr
        .push(parser.map(|value| binary_call_from(value.ptr())));
    if op_level_log_enabled() {
        eprintln!(
            "[DEBUG] op_level_add_infixr: level_infixr={}",
            builder.level.infixr.len()
        );
    }
}

#[no_mangle]
/// Adds a non-associative infix operator to the level.
///
/// # Notes
///
/// - Does nothing if `_builder` or `_parser` is null.
pub extern "C" fn reml_op_level_add_infixn(
    _builder: *mut c_void,
    _parser: *mut reml_parse_parser_t,
) {
    let builder = match level_builder_from_ptr(_builder) {
        Some(value) => value,
        None => return,
    };
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return,
    };
    builder
        .level
        .infixn
        .push(parser.map(|value| binary_call_from(value.ptr())));
    if op_level_log_enabled() {
        eprintln!(
            "[DEBUG] op_level_add_infixn: level_infixn={}",
            builder.level.infixn.len()
        );
    }
}

#[no_mangle]
/// Adds a ternary operator to the level.
///
/// # Notes
///
/// - Does nothing if `_builder` or `_record` is null.
pub extern "C" fn reml_op_level_add_ternary(_builder: *mut c_void, _record: *mut c_void) {
    let builder = match level_builder_from_ptr(_builder) {
        Some(value) => value,
        None => return,
    };
    if _record.is_null() {
        return;
    }
    let head = match parser_from_record_field(_record, 1) {
        Some(value) => parser_as_unit(value),
        None => return,
    };
    let mid = match parser_from_record_field(_record, 2) {
        Some(value) => parser_as_unit(value),
        None => return,
    };
    let build_ptr = field_ptr(_record, 0);
    let build = ternary_build_from(build_ptr);
    builder.level.ternary.push(TernaryOp { head, mid, build });
    if op_level_log_enabled() {
        eprintln!(
            "[DEBUG] op_level_add_ternary: level_ternary={}",
            builder.level.ternary.len()
        );
    }
}

fn parser_from_record_field(record: *mut c_void, index: usize) -> Option<FfiParser> {
    let field = field_ptr(record, index);
    let boxed = unsafe {
        crate::reml_foreign_owner_payload_for(
            field,
            super::parser_handles::reml_parse_parser_release as *mut c_void,
        )
    };
    parser_from_ptr(if boxed.is_null() { field } else { boxed }.cast())
}

fn decode_precedence_config(_config: *mut c_void) -> Option<ExprBuilderConfig> {
    let mut config = ExprBuilderConfig {
        space: None,
        operand_label: None,
        commit_style: ExprCommit::CommitOperators,
    };
    if !_config.is_null() {
        if unsafe { reml_get_type_tag(_config) } != REML_TAG_RECORD {
            return None;
        }
        let field_count = record_field_count(_config);
        if precedence_config_log_enabled() {
            eprintln!(
                "[DEBUG] precedence config: ptr={:?} field_count={}",
                _config, field_count
            );
        }
        let schema = source_metadata(_config, false).unwrap_or_default();
        apply_precedence_fields(&mut config, _config, field_count, &schema)?;
    }
    Some(config)
}
fn apply_precedence_fields(
    config: &mut ExprBuilderConfig,
    record: *mut c_void,
    field_count: i64,
    schema: &str,
) -> Option<()> {
    match (field_count, schema) {
        (0, "") => {}
        (1, "operand_label") => {
            let operand_label = string_from_value(field_ptr(record, 0))?;
            if !operand_label.is_empty() {
                config.operand_label = Some(operand_label);
            }
        }
        (1, "space") => {
            let space = parser_from_record_field(record, 0)?;
            config.space = Some(parser_as_unit(space));
        }
        (2, "operand_label\u{1f}space") => {
            let operand_label = string_from_value(field_ptr(record, 0))?;
            let space = parser_from_record_field(record, 1)?;
            if !operand_label.is_empty() {
                config.operand_label = Some(operand_label);
            }
            config.space = Some(parser_as_unit(space));
        }
        _ => return None,
    }
    Some(())
}
fn legacy_unary_token(token: &str) -> Parser<UnaryOp<ParseValue>> {
    legacy_unit_token(token).map(|_| Arc::new(|value: ParseValue| value) as UnaryOp<ParseValue>)
}
fn legacy_binary_token(token: &str) -> Parser<BinaryOp<ParseValue>> {
    legacy_unit_token(token)
        .map(|_| Arc::new(|_: ParseValue, _: ParseValue| unit_value()) as BinaryOp<ParseValue>)
}
fn legacy_ternary_tokens(head: &str, mid: &str) -> TernaryOp<ParseValue> {
    TernaryOp {
        head: legacy_unit_token(head),
        mid: legacy_unit_token(mid),
        build: Arc::new(ternary_unit),
    }
}
fn ternary_build_from(
    build_ptr: *mut c_void,
) -> crate::parse::combinator::TernaryBuild<ParseValue> {
    if build_ptr.is_null() {
        Arc::new(ternary_unit) as crate::parse::combinator::TernaryBuild<ParseValue>
    } else {
        let build_ptr = TernaryBuildPtr::new(OwnedClosurePtr::from_borrowed(build_ptr));
        Arc::new(
            move |cond: ParseValue, t_val: ParseValue, f_val: ParseValue| unsafe {
                let cond_ptr = cond.ptr();
                let t_ptr = t_val.ptr();
                let f_ptr = f_val.ptr();
                let mut argv = [cond_ptr, t_ptr, f_ptr];
                let result = crate::callback::call(build_ptr.as_ptr(), &mut argv);
                log_ternary_result(cond_ptr, t_ptr, f_ptr, result);
                ParseValue(result)
            },
        )
    }
}
fn log_ternary_result(
    cond_ptr: *mut c_void,
    t_ptr: *mut c_void,
    f_ptr: *mut c_void,
    result: *mut c_void,
) {
    if std::env::var("REML_TERNARY_DEBUG_TAG").is_ok() {
        let cond_tag = if cond_ptr.is_null() {
            0
        } else {
            unsafe { reml_get_type_tag(cond_ptr) }
        };
        let t_tag = if t_ptr.is_null() {
            0
        } else {
            unsafe { reml_get_type_tag(t_ptr) }
        };
        let f_tag = if f_ptr.is_null() {
            0
        } else {
            unsafe { reml_get_type_tag(f_ptr) }
        };
        let result_tag = if result.is_null() {
            0
        } else {
            unsafe { reml_get_type_tag(result) }
        };
        eprintln!(
                    "[reml_op_level_add_ternary] cond={:?} t={:?} f={:?} result={:?} cond_tag={} t_tag={} f_tag={} result_tag={}",
                    cond_ptr, t_ptr, f_ptr, result, cond_tag, t_tag, f_tag, result_tag
                );
    }
}

#[cfg(test)]
pub(super) struct PrecedenceInspection {
    owner: Arc<PrecedenceBuilder>,
}
#[cfg(test)]
impl PrecedenceInspection {
    pub(super) fn levels_len(&self) -> usize {
        self.owner.levels.len()
    }
    pub(super) fn operand_label(&self) -> Option<&str> {
        self.owner.config.operand_label.as_deref()
    }
    pub(super) fn has_space(&self) -> bool {
        self.owner.config.space.is_some()
    }
    pub(super) fn strong_count(&self) -> usize {
        Arc::strong_count(&self.owner)
    }
}
#[cfg(test)]
pub(super) unsafe fn inspect_precedence_builder(
    ptr: *mut reml_parse_parser_t,
) -> Option<PrecedenceInspection> {
    unsafe { precedence_builder_arc_from_ptr(ptr) }.map(|owner| PrecedenceInspection { owner })
}
#[cfg(test)]
pub(super) struct LegacyInspection {
    owner: Arc<LegacyOpBuilderHandle>,
}
#[cfg(test)]
impl LegacyInspection {
    pub(super) fn legacy_levels_len(
        &self,
    ) -> Result<usize, crate::parse::op_builder::OpBuilderError> {
        self.owner
            .as_ref()
            .clone()
            .build()
            .map(|table| table.levels().len())
    }
}
#[cfg(test)]
pub(super) unsafe fn inspect_legacy_op_builder(
    ptr: *mut reml_parse_parser_t,
) -> Option<LegacyInspection> {
    unsafe { legacy_op_builder_arc_from_ptr(ptr) }.map(|owner| LegacyInspection { owner })
}

fn invoke_level_callback(
    _level: *mut c_void,
    level_ptr: *mut LevelBuilder,
) -> ExprOpLevel<ParseValue> {
    let op_level = unsafe { reml_op_level_new(level_ptr as *mut c_void) };
    let mut argv = [op_level];
    unsafe {
        crate::callback::call(_level, &mut argv);
    }
    let level = unsafe { &*level_ptr }.level.clone();
    if op_level_log_enabled() {
        eprintln!(
            "[DEBUG] op_level: prefix={} postfix={} infixl={} infixr={} infixn={} ternary={}",
            level.prefix.len(),
            level.postfix.len(),
            level.infixl.len(),
            level.infixr.len(),
            level.infixn.len(),
            level.ternary.len()
        );
    }
    level
}

fn chain_inputs(
    term: *mut reml_parse_parser_t,
    operator: *mut reml_parse_parser_t,
) -> Option<(FfiParser, Parser<BinaryOp<ParseValue>>)> {
    let term = parser_from_ptr(term)?;
    let op = parser_from_ptr(operator)?;
    let op_parser = op.map(|operator| binary_call_from(operator.ptr()));
    Some((term, op_parser))
}
/// Returns a parser for left-associative binary chains.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_chainl1"]
pub extern "C" fn reml_parse_chainl1(
    _term: *mut reml_parse_parser_t,
    _op: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some((term, op_parser)) = chain_inputs(_term, _op) else {
        return std::ptr::null_mut();
    };
    parser_into_ptr(term.chainl1(op_parser))
}

/// Returns a parser for right-associative binary chains.
///
/// # Notes
///
/// - Returns null if either pointer is null.
#[export_name = "reml_std_parse_chainr1"]
pub extern "C" fn reml_parse_chainr1(
    _term: *mut reml_parse_parser_t,
    _op: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let Some((term, op_parser)) = chain_inputs(_term, _op) else {
        return std::ptr::null_mut();
    };
    parser_into_ptr(term.chainr1(op_parser))
}
