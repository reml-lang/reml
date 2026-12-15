//! Compares raw Arc handling, targets, placeholders, rules, and native temporaries with the original entry points.
use super::super::{box_string_from_str, dec_ref, reml_closure_new};
use super::*;
use crate::run_config::RunConfig;
use std::sync::atomic::{AtomicUsize, Ordering};
extern "C" fn before_reml_parse_rec_cell_new() -> *mut reml_parse_rec_cell_t {
    rec_cell_into_ptr(RecCell::new())
}

extern "C" fn before_reml_parse_rec_cell_parser(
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
    let parser = Parser::new(move |state| {
        let start_offset = state.input().byte_offset();
        let parser = {
            let guard = cell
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
        match &reply {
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
        reply
    });
    let rule = next_rule_id();
    let mut handle = primitive_runtime_plan(PlanNode::RuleRef { rule });
    handle.test_state_mut().rules.push(ParserRule {
        id: rule,
        name: format!("recursive.{}", rule.0),
        input_kind: InputKind::Text,
        root: None,
        output: ValueKind::Any,
        callback: None,
    });
    *handle.test_state_mut().entry_rule = Some(rule);
    parser_into_ptr_with_plan(parser, handle)
}

extern "C" fn before_reml_parse_rec_cell_set(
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
    let mut guard = cell
        .target
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if guard.is_none() {
        *guard = Some(parser);
        rec_cell_log_with(|| format!("[reml][rec_cell][set] stored target_id={parser_id}"));
    } else {
        rec_cell_log_with(|| format!("[reml][rec_cell][set] already set target_id={parser_id}"));
    }
}

extern "C" fn before_reml_parse_recursive(
    name: reml_string_t,
    build: *mut c_void,
) -> *mut reml_parse_parser_t {
    if build.is_null() {
        return std::ptr::null_mut();
    }
    let cell = before_reml_parse_rec_cell_new();
    let placeholder = before_reml_parse_rec_cell_parser(cell);
    if placeholder.is_null() {
        unsafe { Arc::decrement_strong_count(cell as *const RecCell) };
        return std::ptr::null_mut();
    }
    let placeholder_rule = runtime_plan_from_ptr(placeholder).and_then(|plan| plan.entry_rule());
    let mut args = [placeholder as *mut c_void];
    let built_ptr = unsafe { reml_call(build, 1, args.as_mut_ptr()) } as *mut reml_parse_parser_t;
    if !built_ptr.is_null() {
        let shared = runtime_plan_from_ptr(built_ptr);
        let name = string_from_ptr(&name);
        let parser = match parser_from_ptr(built_ptr) {
            Some(parser) => match shared {
                Some(plan) => {
                    let mut plan = unary_runtime_plan(plan, |child| PlanNode::Context {
                        child,
                        name: name.clone(),
                    });
                    let root = plan.plan().root;
                    let current_rule = placeholder_rule.and_then(|id| {
                        plan.rules()
                            .iter()
                            .position(|rule| rule.id == id && rule.root.is_none())
                    });
                    if current_rule.is_none() && plan.rules().is_empty() {
                        parser_into_ptr_with_plan(combinator::rule(name, parser), plan)
                    } else if current_rule.is_none() {
                        std::ptr::null_mut()
                    } else {
                        let rule = &mut plan.test_state_mut().rules[current_rule.expect("checked")];
                        let rule_id = rule.id;
                        rule.name = name.clone();
                        rule.root = Some(root);
                        *plan.test_state_mut().entry_rule = Some(rule_id);
                        parser_into_ptr_with_plan(combinator::rule(name, parser), plan)
                    }
                }
                None => parser_into_ptr(combinator::rule(name, parser)),
            },
            None => std::ptr::null_mut(),
        };
        if !parser.is_null() {
            before_reml_parse_rec_cell_set(cell, parser);
            if let Some(plan) = runtime_plan_from_ptr(parser) {
                register_runtime_plan(placeholder, plan);
            }
            // rec_cell_set retains a clone of the target Parser. Release the construction temporary.
            reml_parse_parser_release(parser);
        }
        // The builder returns an owned temporary. Release it after cloning with parser_from_ptr.
        reml_parse_parser_release(built_ptr);
    }
    unsafe { Arc::decrement_strong_count(cell as *const RecCell) };
    placeholder
}

extern "C" fn before_reml_parse_rule(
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

extern "C" fn before_reml_parse_rule_with(
    _parser: *mut reml_parse_parser_t,
    _name: *const reml_string_t,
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

fn string_arg(text: &str) -> reml_string_t {
    reml_string_t {
        data: text.as_ptr().cast(),
        length: text.len() as i64,
    }
}
fn observe(parser: &FfiParser, input: &str) -> String {
    let mut state = ParseState::new(input, RunConfig::default());
    match parser.parse(&mut state) {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            let output = format!(
                "{:?}:{span:?}:{consumed}:{committed}:{:?}:{:?}",
                value,
                rest.position(),
                state.input().position()
            );
            unsafe {
                dec_ref(value.ptr());
            }
            output
        }
        Reply::Err {
            error,
            consumed,
            committed,
        } => format!(
            "{error:?}:{consumed}:{committed}:{:?}",
            state.input().position()
        ),
    }
}
struct Probe {
    index: usize,
    trace: Arc<Mutex<Vec<usize>>>,
}
impl Drop for Probe {
    fn drop(&mut self) {
        self.trace.lock().unwrap().push(self.index);
    }
}
fn leaf(text: &'static str, probe: Probe) -> FfiParser {
    Parser::new(move |state| {
        let _keep = &probe;
        let start = state.input().clone();
        if !start.remaining().starts_with(text) {
            return Reply::Err {
                error: ParseError::new("fixture: literal", start.position()),
                consumed: false,
                committed: false,
            };
        }
        let rest = start.advance(text.len());
        let span = start.span_to(&rest);
        state.set_input(rest.clone());
        Reply::Ok {
            value: box_string_from_str(text),
            span,
            consumed: true,
            committed: false,
            rest,
        }
    })
}
fn create(before: bool) -> *mut reml_parse_rec_cell_t {
    if before {
        before_reml_parse_rec_cell_new()
    } else {
        reml_parse_rec_cell_new()
    }
}
fn from_cell(before: bool, cell: *mut reml_parse_rec_cell_t) -> *mut reml_parse_parser_t {
    if before {
        before_reml_parse_rec_cell_parser(cell)
    } else {
        reml_parse_rec_cell_parser(cell)
    }
}
fn set_cell(before: bool, cell: *mut reml_parse_rec_cell_t, parser: *mut reml_parse_parser_t) {
    if before {
        before_reml_parse_rec_cell_set(cell, parser)
    } else {
        reml_parse_rec_cell_set(cell, parser)
    }
}
fn cell_case(before: bool, poison: bool) -> (Vec<String>, Vec<usize>) {
    let trace = Arc::new(Mutex::new(Vec::new()));
    let cell = create(before);
    let parser = from_cell(before, cell);
    assert!(from_cell(before, std::ptr::null_mut()).is_null());
    set_cell(before, std::ptr::null_mut(), std::ptr::null_mut());
    set_cell(before, cell, std::ptr::null_mut());
    let p = parser_from_ptr(parser).unwrap();
    let mut observed = vec![observe(&p, "a")];
    if poison {
        let borrowed = rec_cell_from_ptr(cell).unwrap();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = borrowed.target.lock().unwrap();
            panic!("意図したtarget poison");
        }))
        .is_err());
    }
    let first = parser_into_ptr(leaf(
        "a",
        Probe {
            index: 1,
            trace: trace.clone(),
        },
    ));
    let second = parser_into_ptr(leaf(
        "b",
        Probe {
            index: 2,
            trace: trace.clone(),
        },
    ));
    set_cell(before, cell, first);
    set_cell(before, cell, second);
    reml_parse_parser_release(first);
    reml_parse_parser_release(second);
    assert_eq!(*trace.lock().unwrap(), vec![2]);
    observed.push(observe(&p, "a"));
    observed.push(observe(&p, "b"));
    unsafe {
        Arc::decrement_strong_count(cell as *const RecCell);
    }
    observed.push(observe(&p, "a"));
    drop(p);
    reml_parse_parser_release(parser);
    let dropped = trace.lock().unwrap().clone();
    assert_eq!(dropped, vec![2, 1]);
    (observed, dropped)
}
#[test]
fn recursive_targets_match_legacy_unset_replacement_poison_and_last_owner_behavior() {
    for poison in [false, true] {
        assert_eq!(cell_case(true, poison), cell_case(false, poison));
    }
}
static BUILD_MODE: AtomicUsize = AtomicUsize::new(0);
static BUILD_CALLS: AtomicUsize = AtomicUsize::new(0);
unsafe extern "C" fn builder(_env: *mut c_void, argc: i64, _argv: *mut *mut c_void) -> *mut c_void {
    assert_eq!(argc, 1);
    BUILD_CALLS.fetch_add(1, Ordering::SeqCst);
    let mode = BUILD_MODE.load(Ordering::SeqCst);
    if mode == 0 {
        return std::ptr::null_mut();
    }
    let trace = Arc::new(Mutex::new(Vec::new()));
    let parser = leaf("あ", Probe { index: 1, trace });
    if mode == 2 {
        return parser_into_ptr(parser).cast();
    }
    let mut handle = primitive_runtime_plan(PlanNode::Literal { text: "あ".into() });
    if mode == 3 {
        handle.test_state_mut().rules.push(ParserRule {
            id: RuleId(u32::MAX),
            name: "別rule".into(),
            input_kind: InputKind::Text,
            root: None,
            output: ValueKind::Any,
            callback: None,
        });
        *handle.test_state_mut().entry_rule = Some(RuleId(u32::MAX));
    }
    parser_into_ptr_with_plan(parser, handle).cast()
}
#[test]
fn recursive_entries_match_legacy_null_results_rule_mismatch_and_rule_surfaces() {
    let build =
        unsafe { reml_closure_new(std::ptr::null_mut(), builder as *const () as *mut c_void) };
    for mode in 0..4 {
        BUILD_MODE.store(mode, Ordering::SeqCst);
        BUILD_CALLS.store(0, Ordering::SeqCst);
        for name in ["", "expr", "あ😀"] {
            let a = before_reml_parse_recursive(string_arg(name), build);
            let b = reml_parse_recursive(string_arg(name), build);
            assert!(!a.is_null() && !b.is_null());
            let pa = parser_from_ptr(a).unwrap();
            let pb = parser_from_ptr(b).unwrap();
            for input in ["", "a", "あ", "あx"] {
                assert_eq!(
                    observe(&pa, input),
                    observe(&pb, input),
                    "mode={mode}/name={name:?}"
                );
            }
            drop(pa);
            drop(pb);
            reml_parse_parser_release(a);
            reml_parse_parser_release(b);
        }
        assert_eq!(BUILD_CALLS.load(Ordering::SeqCst), 6);
    }
    unsafe {
        dec_ref(build);
    }
    assert!(reml_parse_recursive(string_arg("x"), std::ptr::null_mut()).is_null());
    assert!(before_reml_parse_recursive(string_arg("x"), std::ptr::null_mut()).is_null());
    for shared in [false, true] {
        let trace = Arc::new(Mutex::new(Vec::new()));
        let p = leaf("あ", Probe { index: 1, trace });
        let raw = if shared {
            parser_into_ptr_with_plan(
                p,
                primitive_runtime_plan(PlanNode::Literal { text: "あ".into() }),
            )
        } else {
            parser_into_ptr(p)
        };
        let name = string_arg("primary");
        let pointers = [
            before_reml_parse_rule(&name, raw),
            reml_parse_rule(&name, raw),
            before_reml_parse_rule_with(raw, &name),
            reml_parse_rule_with(raw, &name),
        ];
        let parsers = pointers.map(|p| parser_from_ptr(p).unwrap());
        for input in ["", "あ", "a", "あx"] {
            let expected = observe(&parsers[0], input);
            for p in &parsers[1..] {
                assert_eq!(expected, observe(p, input));
            }
        }
        drop(parsers);
        for p in pointers {
            reml_parse_parser_release(p);
        }
        reml_parse_parser_release(raw);
    }
    let name = string_arg("x");
    assert!(reml_parse_rule(&name, std::ptr::null_mut()).is_null());
    assert!(reml_parse_rule_with(std::ptr::null_mut(), &name).is_null());
}
fn chain(before: bool, depth: usize) -> *mut reml_parse_parser_t {
    let trace = Arc::new(Mutex::new(Vec::new()));
    let mut parser = parser_into_ptr(leaf("あ", Probe { index: 1, trace }));
    for _ in 0..depth {
        let cell = create(before);
        let next = from_cell(before, cell);
        set_cell(before, cell, parser);
        reml_parse_parser_release(parser);
        unsafe {
            Arc::decrement_strong_count(cell as *const RecCell);
        }
        parser = next;
    }
    parser
}
#[test]
fn deep_recursive_target_timing_comparison_matches_legacy_results() {
    use std::{hint::black_box, time::Instant};
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let a = chain(true, 64);
            let b = chain(false, 64);
            let pa = parser_from_ptr(a).unwrap();
            let pb = parser_from_ptr(b).unwrap();
            assert_eq!(observe(&pa, "あx"), observe(&pb, "あx"));
            drop(pa);
            drop(pb);
            reml_parse_parser_release(a);
            reml_parse_parser_release(b);
        })
        .unwrap()
        .join()
        .unwrap();
    let a = chain(true, 1);
    let b = chain(false, 1);
    let pa = parser_from_ptr(a).unwrap();
    let pb = parser_from_ptr(b).unwrap();
    for round in 0..5 {
        let mut times = [0u128; 2];
        let mut sums = [0usize; 2];
        for index in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
            let start = Instant::now();
            let p = if index == 0 { &pa } else { &pb };
            for _ in 0..2000 {
                sums[index] += black_box(observe(p, "あ").len());
            }
            times[index] = start.elapsed().as_nanos();
        }
        assert_eq!(sums[0], sums[1]);
        println!(
            "CMR_REC_CELL_PERF round={round} before_ns={} current_ns={} bytes={}",
            times[0], times[1], sums[0]
        );
    }
    drop(pa);
    drop(pb);
    reml_parse_parser_release(a);
    reml_parse_parser_release(b);
}
