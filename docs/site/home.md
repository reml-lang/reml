# Reml

[日本語](home.ja.md)

Reml (Readable & Expressive Meta Language) is a statically typed, expression-oriented, general-purpose programming language. The compiler infers most types and checks effects, such as I/O, and resource ownership at compile time. The standard library covers files, networking, and parallel processing, and includes parsing tools for reading your own grammars.

[Get started](getting-started.md) · [Read the language specification](../../spec/README.md)

## Code examples

Use `std.parse` from the standard library to read text, settings, and nested data.

### Templates

Use separate parsers for placeholders such as `{{user}}` and plain text, then substitute the value for each name.

[Expand a template](../examples/parsing/template_expansion/main.reml)

[Output](../examples/parsing/template_expansion/expected.stdout)

[Explanation and instructions](../examples/parsing/template_expansion/README.md)

### Error reporting

Read settings in the form `name = integer`. For each malformed line, show what the parser expected and where.

[Report parse errors](../examples/parsing/error_messages/main.reml)

[Output](../examples/parsing/error_messages/expected.stdout)

[Explanation and instructions](../examples/parsing/error_messages/README.md)

### Nested arrays

Use `recursive` to read arrays inside arrays and find the nesting depth.

[Read nested arrays](../examples/parsing/nested_arrays/main.reml)

[Output](../examples/parsing/nested_arrays/expected.stdout)

[Explanation and instructions](../examples/parsing/nested_arrays/README.md)

## Features

### Compose parsers as values

Combine small parsers to recognize your own grammar. See the [`std.parse` contract](../../libraries/std/parse/reference.md).

### Track function effects

Track how functions interact with the outside world, including I/O. See [effects and capabilities](../../spec/control/effects.md).

### Infer types

Omit type annotations where the compiler can infer the type from how you use an expression. See [type inference](../../spec/values/type-inference.md).

## Next steps

- [Code examples](../examples/README.md) — find a program to read and run
- [Current status](status.md) — check supported features
- [Reference](../reference/README.md) — explore the standard library and execution environments
