# Read nested arrays

[日本語](README.ja.md)

Find the maximum nesting depth of `[1, [true, null], [["reml"]], []]`. Counting the outermost array as depth 1 gives a result of 3.

Use `recursive` to allow arrays as elements, and `between` and `sep_by` to handle brackets and commas. Walk the resulting tree to calculate the depth. This parser handles a subset of JSON.

## Source

[main.reml](main.reml)

## Run the example

Follow [Getting started](../../../site/getting-started.md) to set up `reml`, then run this command from the repository root.

```bash
reml run --engine mir docs/examples/parsing/nested_arrays/main.reml
```

## Output

[expected.stdout](expected.stdout)

## Related reading

- [Standard library parsing API](../../../../libraries/std/parse/reference.md)
- [Pattern specification](../../../../spec/values/patterns.md)
