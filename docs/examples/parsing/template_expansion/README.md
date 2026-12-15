# Expand a template

[日本語](README.ja.md)

Replace the two placeholders in `{{user}}さん、未読は {{count}} 件です。` with `花子` and `3`. The message tells Hanako she has three unread messages.

Use `between` to read names enclosed in `{{` and `}}`, and `take_while1` to read plain text. Parsing names and text separately keeps substitution logic out of the parser.

## Source

[main.reml](main.reml)

## Run the example

Follow [Getting started](../../../site/getting-started.md) to set up `reml`, then run this command from the repository root.

```bash
reml run --engine mir docs/examples/parsing/template_expansion/main.reml
```

## Output

[expected.stdout](expected.stdout)

## Related reading

- [Standard library parsing API](../../../../libraries/std/parse/reference.md)
- [Pattern specification](../../../../spec/values/patterns.md)
