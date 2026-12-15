# Contributing to Reml

[日本語](CONTRIBUTING.ja.md)

**We are not accepting external contributions or bug reports at this time.** GitHub Issues is disabled. Only collaborators with Write, Maintain, or Admin access can open pull requests.

See the [security policy](SECURITY.md) for the status of private reporting.

## Working on Reml

The following guidance is for repository collaborators. You can discuss changes and review pull requests in Japanese or English. For changes to language behavior, cite the relevant section of the [Japanese specification](spec/README.ja.md) and include a short example of the expected behavior.

## Commit messages

Write the subject and body in English by default, even for changes to Japanese documentation. For example, `Clarify the Japanese installation guide`. Keep quotations and diagnostics in their original language when needed. When squashing a pull request, check the final message before merging.

## Before submitting a change

Use relative links within the repository. When you change a rule, check the corresponding examples, such as the [control flow, ownership, and effects cases](spec/control/cases/README.md).

Add Pandoc to your [development environment](README.md#rust-workspace) and run these checks from the repository root. You can set `PANDOC` to the executable path.

```sh
cargo xtask docs check
git diff --check
```

If you change effect rules or inputs, build `reml_frontend` and `reml` and run `cargo xtask test spec/effects`. Derive expectations from the specification. Check acceptance or rejection, diagnostic codes, and execution results separately.

## Checks by area

| Change | Source of truth | Additional checks |
| --- | --- | --- |
| Syntax | [Lexer and parser](compiler/syntax/README.md) | `cargo test --locked -p reml_syntax` |
| Inference, effects, ownership | [Semantic analysis](compiler/analysis/README.md) | `cargo xtask test compiler/analysis` |
| Standard APIs | [Sources and maintenance criteria](libraries/std/README.md) | `cargo xtask stdlib-contract check`, `cargo xtask test libraries/std/parse` |
| Formatting and completion | [Formatter](tools/fmt/README.md) and [LSP](tools/lsp/README.md) | `cargo xtask test tools/fmt`, `cargo xtask test tools/lsp` |
| Website | [Documentation and sources](docs/README.md) | `npm ci --prefix docs/site/generator`, `cargo xtask docs build` |

To change generated files, edit their sources and regenerate them. For implementation changes, also run `cargo xtask check`. See [developer commands](dev/xtask/README.md) and [local checks](dev/ci/README.md) for area-specific instructions.

## Pull requests

Keep each pull request focused on one goal. Describe why the change is needed, how it affects users, which checks you ran, and the results. Explain any checks you could not run.

Record user-visible changes in the [changelog](CHANGELOG.md). Make sure you can contribute your code and materials under the [project licenses](LICENSE) and retain third-party notices.
