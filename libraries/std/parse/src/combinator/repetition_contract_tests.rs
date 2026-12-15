//! Groups the preserved contract tests by the behavior they cover and retains their bodies, expectations, and shared helpers.

use super::*;

pub(super) fn empty_success_parser() -> Parser<()> {
    Parser::new(|state| {
        let input = state.input().clone();
        Reply::Ok {
            value: (),
            span: empty_span(&input),
            consumed: false,
            committed: false,
            rest: input,
        }
    })
}

#[test]
fn many_parsers_reject_empty_success_instead_of_looping() {
    for parser in [
        empty_success_parser().many(),
        empty_success_parser().many1(),
        empty_success_parser().many_till(symbol(None::<Parser<()>>, "z")),
    ] {
        let result = run(&parser, "x", &RunConfig::default());
        assert!(result.value.is_none());
        assert!(result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("空成功")));
    }
}

#[test]
fn separator_discard_and_space_preserve_progress_values_and_profile_boundaries() {
    let item = symbol(None::<Parser<()>>, "a").map(|_| 7_i64);
    let separator = symbol(None::<Parser<()>>, ",");
    let separated = run(
        &item.clone().sep_by(separator.clone()),
        "a,a",
        &RunConfig::default(),
    );
    assert_eq!(separated.value, Some(vec![7, 7]));

    let empty = run(
        &item.clone().sep_by(separator.clone()),
        "",
        &RunConfig::default(),
    );
    assert_eq!(empty.value, Some(Vec::new()));
    assert!(run(
        &item.clone().sep_by1(separator.clone()),
        "",
        &RunConfig::default(),
    )
    .value
    .is_none());
    assert!(
        run(&item.clone().sep_by(separator), "a,", &RunConfig::default(),)
            .value
            .is_none()
    );
    assert!(run(
        &item.clone().sep_by(empty_success_parser()),
        "a",
        &RunConfig::default(),
    )
    .diagnostics
    .iter()
    .any(|diagnostic| diagnostic.message.contains("空成功")));

    let left = symbol(None::<Parser<()>>, "a").map(|_| 1_i64);
    let right = symbol(None::<Parser<()>>, "b").map(|_| 2_i64);
    assert_eq!(
        run(
            &left.clone().skip_l(right.clone()),
            "ab",
            &RunConfig::default()
        )
        .value,
        Some(2)
    );
    assert_eq!(
        run(&left.skip_r(right), "ab", &RunConfig::default()).value,
        Some(1)
    );

    let unicode_space = run(&space(), "\u{3000}x", &RunConfig::default());
    assert_eq!(
        unicode_space
            .span
            .expect("unicode whitespace span")
            .end
            .byte,
        3
    );
    let ascii_config = RunConfig::default().with_extension("lex", |mut extension| {
        extension.insert(
            "identifier_profile".into(),
            Value::String("ascii-compat".into()),
        );
        extension
    });
    assert!(run(&space(), "\u{3000}x", &ascii_config).value.is_none());
    assert!(run(&space(), " x", &ascii_config).value.is_some());
}
