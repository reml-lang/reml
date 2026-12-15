# Website sources

[日本語](README.ja.md)

This directory contains the home page, setup instructions, and current status. Link to the [language specification](../../spec/README.md) and [reference](../reference/README.md) for language and API details. See the [generator guide](generator/README.md) to build and preview the site or translate a README.

## Pages

- [Home](home.md) — meet Reml and choose what to read next
- [Getting started](getting-started.md) — build from source and run your first program
- [Current status](status.md) — check support and experimental features

## Writing pages

Write Markdown that reads well on GitHub. The site renders the following patterns specially.

| Markdown | Website |
| --- | --- |
| A paragraph containing only a link to a `.reml`, `.c`, `.stdout`, or `.txt` file | A code block containing the file |
| Consecutive `###` sections with code on the home page | Up to five tabs labeled with the headings |
| A paragraph of links on the home page | Buttons |
| `###` sections without code under a `##` heading on the home page | Side-by-side sections |

The order of the list under `## ページ` (Pages) in the Japanese README determines the top navigation. Link directly to example files in [`docs/examples/`](../examples/README.md) to keep the code in one place.
