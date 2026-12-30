//! RecCell raw Arc and target ownership, first assignment, recursive placeholders, and rule wiring.
#[cfg(test)]
use super::runtime_plans::primitive_runtime_plan;
use super::runtime_plans::{
    next_rule_id, parser_into_ptr_with_plan, prepare_recursive_rule, recursive_placeholder_plan,
    register_runtime_plan, release_runtime_plan, runtime_plan_from_ptr, unary_runtime_plan,
};
use super::{
    parser_from_ptr, parser_into_ptr, reml_parse_parser_release, reml_parse_parser_t,
    reml_parse_rec_cell_t, reml_string_t, string_from_ptr, FfiParser, ParseValue,
};
use crate::parse::combinator::{self, ParseError, ParseState, Parser, Reply};
use reml_parse_plan::PlanNode;
#[cfg(test)]
use reml_parse_plan::{InputKind, ParserRule, RuleId, ValueKind};
use std::{
    env,
    ffi::c_void,
    sync::{Arc, Mutex, OnceLock},
};
static REC_CELL_LOG_ENABLED: OnceLock<bool> = OnceLock::new();

/// Parser reference stored in the left-recursion cell.
struct RecCell {
    target: Mutex<Option<FfiParser>>,
}
impl RecCell {
    /// Allocates an empty left-recursion cell.
    fn new() -> Arc<Self> {
        Arc::new(RecCell {
            target: Mutex::new(None),
        })
    }
}

/// Reads the environment setting for left-recursion cell logging.
fn rec_cell_log_enabled() -> bool {
    *REC_CELL_LOG_ENABLED.get_or_init(|| {
        let value = env::var("REML_REC_CELL_LOG").unwrap_or_default();
        matches!(
            value.as_str(),
            "1" | "true" | "TRUE" | "yes" | "YES" | "on" | "ON"
        )
    })
}

/// Lazily formats and emits a left-recursion cell log message.
fn rec_cell_log_with<F>(message: F)
where
    F: FnOnce() -> String,
{
    if rec_cell_log_enabled() {
        eprintln!("{}", message());
    }
}

/// Restores the left-recursion cell from the FFI and increments its reference count.
fn rec_cell_from_ptr(ptr: *mut reml_parse_rec_cell_t) -> Option<Arc<RecCell>> {
    if ptr.is_null() {
        return None;
    }
    unsafe {
        Arc::increment_strong_count(ptr as *const RecCell);
        Some(Arc::from_raw(ptr as *const RecCell))
    }
}

/// Converts the left-recursion cell to an FFI handle.
fn rec_cell_into_ptr(cell: Arc<RecCell>) -> *mut reml_parse_rec_cell_t {
    Arc::into_raw(cell) as *mut reml_parse_rec_cell_t
}

/// Creates a left-recursion cell.
///
/// # Notes
///
/// - The caller owns the result.
#[export_name = "reml_std_parse_rec_cell_new"]
pub extern "C" fn reml_parse_rec_cell_new() -> *mut reml_parse_rec_cell_t {
    rec_cell_into_ptr(RecCell::new())
}

/// Creates a parser from a left-recursion cell.
///
/// # Notes
///
/// - Returns null if `_cell` is null.
#[export_name = "reml_std_parse_rec_cell_parser"]
pub extern "C" fn reml_parse_rec_cell_parser(
    _cell: *mut reml_parse_rec_cell_t,
) -> *mut reml_parse_parser_t {
    let cell = match rec_cell_from_ptr(_cell) {
        Some(value) => value,
        None => {
            rec_cell_log_with(|| "[reml][rec_cell][parser] cell is null".to_string());
            return std::ptr::null_mut();
        }
    };
    rec_cell_log_with(|| format!("[reml][rec_cell][parser] cell_ptr={:p}", _cell));
    let parser = Parser::new(move |state| cell.parse(state));
    let rule = next_rule_id();
    let handle = recursive_placeholder_plan(rule);
    parser_into_ptr_with_plan(parser, handle)
}

/// Sets the parser in the left-recursion cell.
///
/// # Notes
///
/// - Does nothing if `_cell` or `_parser` is null.
/// - Keeps an existing parser if the cell is already initialized.
#[export_name = "reml_std_parse_rec_cell_set"]
pub extern "C" fn reml_parse_rec_cell_set(
    _cell: *mut reml_parse_rec_cell_t,
    _parser: *mut reml_parse_parser_t,
) {
    rec_cell_log_with(|| {
        format!(
            "[reml][rec_cell][set] cell_ptr={:p} parser_ptr={:p}",
            _cell, _parser
        )
    });
    let cell = match rec_cell_from_ptr(_cell) {
        Some(value) => value,
        None => {
            rec_cell_log_with(|| "[reml][rec_cell][set] cell is null".to_string());
            return;
        }
    };
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => {
            rec_cell_log_with(|| "[reml][rec_cell][set] parser is null".to_string());
            return;
        }
    };
    let parser_id = parser.id().as_u32();
    rec_cell_log_with(|| format!("[reml][rec_cell][set] target_id={parser_id}"));
    cell.set_target(parser, parser_id);
}

/// Passes a placeholder to the builder to construct a self-recursive parser.
#[export_name = "reml_std_parse_recursive"]
pub extern "C" fn reml_parse_recursive(
    name: reml_string_t,
    build: *mut c_void,
) -> *mut reml_parse_parser_t {
    crate::callback::propagating(|| {
        if build.is_null() {
            return std::ptr::null_mut();
        }
        let cell = reml_parse_rec_cell_new();
        let placeholder = reml_parse_rec_cell_parser(cell);
        if placeholder.is_null() {
            unsafe { Arc::decrement_strong_count(cell as *const RecCell) };
            return std::ptr::null_mut();
        }
        let placeholder_rule =
            runtime_plan_from_ptr(placeholder).and_then(|plan| plan.entry_rule());
        let mut args = [placeholder as *mut c_void];
        let built_ptr =
            unsafe { crate::callback::call(build, &mut args) } as *mut reml_parse_parser_t;
        if !built_ptr.is_null() {
            let shared = runtime_plan_from_ptr(built_ptr);
            let name = string_from_ptr(&name);
            let parser = match parser_from_ptr(built_ptr) {
                Some(parser) => match shared {
                    Some(plan) => match prepare_recursive_rule(plan, &name, placeholder_rule) {
                        Some(plan) => {
                            parser_into_ptr_with_plan(combinator::rule(name, parser), plan)
                        }
                        None => std::ptr::null_mut(),
                    },
                    None => parser_into_ptr(combinator::rule(name, parser)),
                },
                None => std::ptr::null_mut(),
            };
            if !parser.is_null() {
                install_recursive_target(cell, placeholder, parser);
            }
            // The builder returns an owned temporary. Release it after cloning with parser_from_ptr.
            reml_parse_parser_release(built_ptr);
        }
        unsafe { Arc::decrement_strong_count(cell as *const RecCell) };
        if crate::callback::panicked() {
            reml_parse_parser_release(placeholder);
            return std::ptr::null_mut();
        }
        placeholder
    })
}

/// Attaches a rule name to the parser.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_rule"]
pub extern "C" fn reml_parse_rule(
    _name: *const reml_string_t,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    build_named_rule(_name, _parser)
}

/// Attaches a rule name using the alternate argument order.
///
/// # Notes
///
/// - Returns null if `_parser` is null.
#[export_name = "reml_std_parse_rule_with"]
pub extern "C" fn reml_parse_rule_with(
    _parser: *mut reml_parse_parser_t,
    _name: *const reml_string_t,
) -> *mut reml_parse_parser_t {
    build_named_rule(_name, _parser)
}

impl RecCell {
    fn parse(&self, state: &mut ParseState) -> Reply<ParseValue> {
        let start_offset = state.input().byte_offset();
        let parser = {
            let guard = self
                .target
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            guard.as_ref().cloned()
        };
        let Some(parser) = parser else {
            rec_cell_log_with(|| {
                format!("[reml][rec_cell][parse] target missing start={start_offset}")
            });
            return Reply::Err {
                error: ParseError::new("rec parser not initialized", state.input().position()),
                consumed: false,
                committed: false,
            };
        };
        let parser_id = parser.id().as_u32();
        rec_cell_log_with(|| {
            format!("[reml][rec_cell][parse] enter start={start_offset} target_id={parser_id}")
        });
        let reply = parser.parse(state);
        log_rec_reply(&reply, start_offset, parser_id);
        reply
    }
}

fn log_rec_reply(reply: &Reply<ParseValue>, start_offset: usize, parser_id: u32) {
    match reply {
        Reply::Ok {
            rest,
            consumed,
            committed,
            ..
        } => {
            let end_offset = rest.byte_offset();
            rec_cell_log_with(|| {
                format!(
                    "[reml][rec_cell][parse] exit status=ok start={start_offset} end={end_offset} consumed={consumed} committed={committed} target_id={parser_id}"
                )
            });
        }
        Reply::Err {
            consumed,
            committed,
            ..
        } => {
            rec_cell_log_with(|| {
                format!(
                    "[reml][rec_cell][parse] exit status=err start={start_offset} end={start_offset} consumed={consumed} committed={committed} target_id={parser_id}"
                )
            });
        }
    }
}

impl RecCell {
    fn set_target(&self, parser: FfiParser, parser_id: u32) {
        let mut guard = self
            .target
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if guard.is_none() {
            *guard = Some(parser);
            rec_cell_log_with(|| format!("[reml][rec_cell][set] stored target_id={parser_id}"));
        } else {
            rec_cell_log_with(|| {
                format!("[reml][rec_cell][set] already set target_id={parser_id}")
            });
        }
    }
}

fn install_recursive_target(
    cell: *mut reml_parse_rec_cell_t,
    placeholder: *mut reml_parse_parser_t,
    parser: *mut reml_parse_parser_t,
) {
    reml_parse_rec_cell_set(cell, parser);
    if let Some(plan) = runtime_plan_from_ptr(parser) {
        register_runtime_plan(placeholder, plan);
    } else {
        // 優先順位ビルダーなどのネイティブパーサーは計画を持たない。
        // 初期化前の計画を外し、登録済みの再帰先をネイティブ評価器で呼び出す。
        release_runtime_plan(placeholder);
    }
    // rec_cell_set retains a clone of the target Parser. Release the construction temporary.
    reml_parse_parser_release(parser);
}

fn build_named_rule(
    _name: *const reml_string_t,
    _parser: *mut reml_parse_parser_t,
) -> *mut reml_parse_parser_t {
    let shared = runtime_plan_from_ptr(_parser);
    let parser = match parser_from_ptr(_parser) {
        Some(value) => value,
        None => return std::ptr::null_mut(),
    };
    let name = string_from_ptr(_name);
    let legacy_name = name.clone();
    let parser = combinator::rule(legacy_name, parser);
    match shared {
        Some(plan) => parser_into_ptr_with_plan(
            parser,
            unary_runtime_plan(plan, |child| PlanNode::Context { child, name }),
        ),
        None => parser_into_ptr(parser),
    }
}
