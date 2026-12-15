//! Snapshot tests for the canonical Prelude `Option` and `Result`.
use std::cell::Cell;

use reml_runtime_ffi::prelude::{Option as RemlOption, Result as RemlResult, Try};

fn push_case(cases: &mut Vec<(String, String)>, name: &str, value: String) {
    cases.push((name.to_string(), value));
}

fn normalize_newlines(value: &str) -> String {
    value.replace("\r\n", "\n")
}

#[test]
fn option_result_snapshot() {
    let mut cases = Vec::new();

    let option_is_some = format!(
        "Some({}) | None({})",
        RemlOption::Some(5).is_some(),
        RemlOption::<i32>::None.is_some()
    );
    push_case(&mut cases, "option_is_some", option_is_some);

    let option_is_none = format!(
        "Some({}) | None({})",
        RemlOption::Some(5).is_none(),
        RemlOption::<i32>::None.is_none()
    );
    push_case(&mut cases, "option_is_none", option_is_none);

    let option_map = format!(
        "{:?} | {:?}",
        RemlOption::Some(10).map(|v| v * 2),
        RemlOption::<i32>::None.map(|v| v * 2)
    );
    push_case(&mut cases, "option_map", option_map);

    let option_and_then = format!(
        "{:?} | {:?}",
        RemlOption::Some(3).and_then(|v| RemlOption::Some(v * 3)),
        RemlOption::<i32>::None.and_then(RemlOption::Some)
    );
    push_case(&mut cases, "option_and_then", option_and_then);

    let option_ok_or = format!(
        "{:?} | {:?}",
        RemlOption::Some(7).ok_or(|| "missing user"),
        RemlOption::<i32>::None.ok_or(|| "missing user")
    );
    push_case(&mut cases, "option_ok_or", option_ok_or);

    let option_unwrap_or = format!(
        "{} | {}",
        RemlOption::Some(5).unwrap_or(0),
        RemlOption::<i32>::None.unwrap_or(0)
    );
    push_case(&mut cases, "option_unwrap_or", option_unwrap_or);

    let option_unwrap_or_else = format!(
        "{} | {}",
        RemlOption::Some(5).unwrap_or_else(|| 99),
        RemlOption::<i32>::None.unwrap_or_else(|| 99)
    );
    push_case(&mut cases, "option_unwrap_or_else", option_unwrap_or_else);

    let option_match_some_hits = Cell::new(0);
    let option_match_none_hits = Cell::new(0);
    let option_match_some = RemlOption::Some(11).r#match(
        |v| {
            option_match_some_hits.set(option_match_some_hits.get() + 1);
            format!("some:{v}")
        },
        || {
            option_match_none_hits.set(option_match_none_hits.get() + 1);
            "none".to_string()
        },
    );
    let option_match_none = RemlOption::<i32>::None.r#match(
        |v| {
            option_match_some_hits.set(option_match_some_hits.get() + 1);
            format!("some:{v}")
        },
        || {
            option_match_none_hits.set(option_match_none_hits.get() + 1);
            "none".to_string()
        },
    );
    push_case(
        &mut cases,
        "option_match",
        format!(
            "{option_match_some} | {option_match_none} | some_hits={} none_hits={}",
            option_match_some_hits.get(),
            option_match_none_hits.get()
        ),
    );

    let option_tap_some_hits = Cell::new(0);
    let option_tap_some_seen = Cell::new(0);
    let option_tap_some = RemlOption::Some(13).tap_some(|v| {
        option_tap_some_hits.set(option_tap_some_hits.get() + 1);
        option_tap_some_seen.set(*v);
    });
    let option_tap_none_hits = Cell::new(0);
    let option_tap_none = RemlOption::<i32>::None.tap_some(|_| {
        option_tap_none_hits.set(option_tap_none_hits.get() + 1);
    });
    push_case(
        &mut cases,
        "option_tap_some",
        format!(
            "{:?} | {:?} | some_hits={} some_seen={} none_hits={}",
            option_tap_some,
            option_tap_none,
            option_tap_some_hits.get(),
            option_tap_some_seen.get(),
            option_tap_none_hits.get()
        ),
    );

    push_case(
        &mut cases,
        "option_expect",
        RemlOption::Some(42).expect("value required").to_string(),
    );

    let option_try_branch = format!(
        "{:?} | {:?}",
        RemlOption::Some(3).branch(),
        RemlOption::<i32>::None.branch()
    );
    push_case(&mut cases, "option_try_branch", option_try_branch);

    let option_result_bridge = format!(
        "{:?} | {:?}",
        RemlOption::Some(8).ok_or(|| "missing label").to_option(),
        RemlOption::<i32>::None
            .ok_or(|| "missing label")
            .to_option()
    );
    push_case(&mut cases, "option_result_bridge", option_result_bridge);

    let result_map = format!(
        "{:?} | {:?}",
        RemlResult::<i32, &str>::Ok(5).map(|v| v * 2),
        RemlResult::<i32, &str>::Err("boom").map(|v| v * 2)
    );
    push_case(&mut cases, "result_map", result_map);

    let result_is_ok_err = format!(
        "Ok({}/{}) | Err({}/{})",
        RemlResult::<i32, &str>::Ok(5).is_ok(),
        RemlResult::<i32, &str>::Ok(5).is_err(),
        RemlResult::<i32, &str>::Err("boom").is_ok(),
        RemlResult::<i32, &str>::Err("boom").is_err()
    );
    push_case(&mut cases, "result_is_ok_err", result_is_ok_err);

    let result_map_err = format!(
        "{:?}",
        RemlResult::<i32, &str>::Err("boom").map_err(|e| format!("{e}:converted"))
    );
    push_case(&mut cases, "result_map_err", result_map_err);

    let result_and_then = format!(
        "{:?} | {:?}",
        RemlResult::<i32, &str>::Ok(3).and_then(|v| RemlResult::<i32, &str>::Ok(v * 5)),
        RemlResult::<i32, &str>::Err("boom").and_then(|v| RemlResult::<i32, &str>::Ok(v * 5))
    );
    push_case(&mut cases, "result_and_then", result_and_then);

    let result_or_else = format!(
        "{:?} | {:?}",
        RemlResult::<i32, &str>::Ok(8).or_else(|_| RemlResult::<i32, &str>::Ok(0)),
        RemlResult::<i32, &str>::Err("boom").or_else(|_| RemlResult::<i32, &str>::Ok(64))
    );
    push_case(&mut cases, "result_or_else", result_or_else);

    let result_unwrap_or = format!(
        "{} | {}",
        RemlResult::<i32, &str>::Ok(88).unwrap_or(0),
        RemlResult::<i32, &str>::Err("boom").unwrap_or(0)
    );
    push_case(&mut cases, "result_unwrap_or", result_unwrap_or);

    let result_unwrap_or_else = format!(
        "{} | {}",
        RemlResult::<i32, &str>::Ok(88).unwrap_or_else(|_| 0),
        RemlResult::<i32, &str>::Err("boom").unwrap_or_else(|e| e.len() as i32)
    );
    push_case(&mut cases, "result_unwrap_or_else", result_unwrap_or_else);

    let result_match_ok_hits = Cell::new(0);
    let result_match_err_hits = Cell::new(0);
    let result_match_ok = RemlResult::<i32, &str>::Ok(31).r#match(
        |v| {
            result_match_ok_hits.set(result_match_ok_hits.get() + 1);
            format!("ok:{v}")
        },
        |e| {
            result_match_err_hits.set(result_match_err_hits.get() + 1);
            format!("err:{e}")
        },
    );
    let result_match_err = RemlResult::<i32, &str>::Err("boom").r#match(
        |v| {
            result_match_ok_hits.set(result_match_ok_hits.get() + 1);
            format!("ok:{v}")
        },
        |e| {
            result_match_err_hits.set(result_match_err_hits.get() + 1);
            format!("err:{e}")
        },
    );
    push_case(
        &mut cases,
        "result_match",
        format!(
            "{result_match_ok} | {result_match_err} | ok_hits={} err_hits={}",
            result_match_ok_hits.get(),
            result_match_err_hits.get()
        ),
    );

    let result_tap_ok_hits = Cell::new(0);
    let result_tap_ok_seen = Cell::new(0);
    let result_tap_ok = RemlResult::<i32, &str>::Ok(45).tap_ok(|v| {
        result_tap_ok_hits.set(result_tap_ok_hits.get() + 1);
        result_tap_ok_seen.set(*v);
    });
    let result_tap_ok_ignored_hits = Cell::new(0);
    let result_tap_ok_ignored = RemlResult::<i32, &str>::Err("boom").tap_ok(|_| {
        result_tap_ok_ignored_hits.set(result_tap_ok_ignored_hits.get() + 1);
    });
    push_case(
        &mut cases,
        "result_tap_ok",
        format!(
            "{:?} | {:?} | ok_hits={} ok_seen={} ignored_hits={}",
            result_tap_ok,
            result_tap_ok_ignored,
            result_tap_ok_hits.get(),
            result_tap_ok_seen.get(),
            result_tap_ok_ignored_hits.get()
        ),
    );

    let result_tap_err_hits = Cell::new(0);
    let result_tap_err_seen = Cell::new(0);
    let result_tap_err = RemlResult::<i32, &str>::Err("boom").tap_err(|e| {
        result_tap_err_hits.set(result_tap_err_hits.get() + 1);
        result_tap_err_seen.set(e.len() as i32);
    });
    let result_tap_err_ignored_hits = Cell::new(0);
    let result_tap_err_ignored = RemlResult::<i32, &str>::Ok(45).tap_err(|_| {
        result_tap_err_ignored_hits.set(result_tap_err_ignored_hits.get() + 1);
    });
    push_case(
        &mut cases,
        "result_tap_err",
        format!(
            "{:?} | {:?} | err_hits={} err_seen={} ignored_hits={}",
            result_tap_err,
            result_tap_err_ignored,
            result_tap_err_hits.get(),
            result_tap_err_seen.get(),
            result_tap_err_ignored_hits.get()
        ),
    );

    push_case(
        &mut cases,
        "result_expect",
        RemlResult::<i32, &str>::Ok(13)
            .expect("value expected")
            .to_string(),
    );

    let result_to_option = format!(
        "{:?} | {:?}",
        RemlResult::<i32, &str>::Ok(21).to_option(),
        RemlResult::<i32, &str>::Err("boom").to_option()
    );
    push_case(&mut cases, "result_to_option", result_to_option);

    let result_from_option = format!(
        "{:?} | {:?}",
        RemlResult::from_option(RemlOption::Some(9), "missing id"),
        RemlResult::from_option(RemlOption::<i32>::None, "missing id")
    );
    push_case(&mut cases, "result_from_option", result_from_option);

    let actual = cases
        .into_iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    const SNAPSHOT: &str = include_str!("prelude_option_result.snap");
    let expected = normalize_newlines(SNAPSHOT);
    let expected = expected.trim_end_matches('\n');
    assert_eq!(
        actual, expected,
        "canonical Prelude の Option/Result snapshot が変化しました"
    );
}
