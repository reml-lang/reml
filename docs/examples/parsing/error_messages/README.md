# Report parse errors

[日本語](README.ja.md)

Read settings such as `width = 80` one line at a time. For each malformed line, report the line number and the cause. For example, `height 24` needs an `=` before `24`.

When `parse_all` fails, the result's `value` is `None`. Use `diagnostics_first_message` to retrieve the first diagnostic before parsing the next line.

## Source

[main.reml](main.reml)

## Run the example

Follow [Getting started](../../../site/getting-started.md) to set up `reml`, then run this command from the repository root.

```bash
reml run --engine mir docs/examples/parsing/error_messages/main.reml
```

## Output

[expected.stdout](expected.stdout)

Diagnostic wording and position formats vary by engine. The output above comes from `mir`. The range `at 7..8` uses UTF-8 byte offsets from the start of the line.

## Related reading

- [Standard library parsing API](../../../../libraries/std/parse/reference.md)
