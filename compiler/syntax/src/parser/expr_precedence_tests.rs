use super::*;

#[test]
fn power_binds_before_the_leading_minus_of_an_unparenthesized_base() {
    fn erase_spans(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                fields.remove("span");
                fields.values_mut().for_each(erase_spans);
            }
            serde_json::Value::Array(items) => items.iter_mut().for_each(erase_spans),
            _ => {}
        }
    }

    let parse_body = |body| {
        let source = format!("fn probe(value: int) -> int = {body}");
        let parsed = super::super::ParserDriver::parse(&source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}: {:?}",
            parsed.diagnostics
        );
        let module = parsed.value.unwrap();
        let mut body = serde_json::to_value(&module.functions[0].body).unwrap();
        erase_spans(&mut body);
        body
    };
    for (input, grouping) in [
        ("-2 ** 2", "-(2 ** 2)"),
        ("(-2) ** 2", "((-2) ** 2)"),
        ("-(-2) ** 2", "-((-2) ** 2)"),
        ("--2 ** 2", "-(-(2 ** 2))"),
        ("-value ** 2", "-(value ** 2)"),
        ("-2 ** 3 ** 2", "-(2 ** (3 ** 2))"),
        ("2 ** -2 ** 2", "2 ** (-(2 ** 2))"),
        ("2 ** -3", "2 ** (-3)"),
        ("1 + -2 ** 2 * 3", "1 + (-(2 ** 2) * 3)"),
        ("-value as Int ** 2", "((-value) as Int) ** 2"),
        ("-2 ** 2 as Int", "-(2 ** (2 as Int))"),
        ("-2 **\n2", "-(2 ** 2)"),
    ] {
        assert_eq!(parse_body(input), parse_body(grouping), "{input}");
    }
    assert_ne!(parse_body("-2 ** 2"), parse_body("(-2) ** 2"));
}
