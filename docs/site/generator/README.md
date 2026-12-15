# Reml website generator (prototype)

[日本語](README.ja.md)

Astro reads the [main pages](../README.md), specification, reference documents, and examples to generate static HTML. The published pages use no JavaScript. Deploy the contents of `docs/site/generator/dist/`.

## Sources and URLs

| Source | Public URL |
| --- | --- |
| `docs/site/home.md` | `/` |
| Other pages in the `docs/site/` index | `/getting-started/`, `/status/`, and similar paths |
| `docs/examples/` | Under `/examples/` |
| `spec/` (also `docs/spec/` during migration) | Under `/spec/` |
| Module documents and indexes in the [reference mapping](../../reference/pages.json) | Under `/reference/` |

The [generator](src/lib/docs.mjs) reads the specification index and the chapters directly inside each subject directory. Only conformance examples listed in the [mapping](../../reference/pages.json) appear in the reference.

Each mapping key is a public path. Its value is the source path relative to the repository root. For example, `docs/reference/stdlib/std-text.md` maps to [libraries/std/text/reference.md](../../../libraries/std/text/reference.md) and appears at `/reference/stdlib/std-text/`. When moving a source, keep the key and update the value and relative links. Link new chapters from the [reference index](../../reference/README.md).

## Translating a README

1. Move the Japanese text to `README.ja.md` in the same directory and put the English version in `README.md`.
2. Keep only the original `README.md` path in the [mapping](../../reference/pages.json). Point links to Japanese headings at `README.ja.md#heading` using the actual Japanese anchor so they also work on GitHub.
3. Run `cargo xtask docs check` and `cargo xtask docs build` to check the links and rendered pages.

The Japanese site and the specification and example checks prefer `README.ja.md` and fall back to `README.md`. Both names resolve to the same public URL. The generator publishes only the Japanese page.

The same rule applies to the main pages in `docs/site/`. For example, `home.ja.md` supplies the Japanese home page at `/`. Place a link to the English file on its own line after the Japanese title, with a blank line on either side. The generator omits this language switch from the published site.

## Rendering rules

- The Japanese README for each section supplies its table of contents. The `##` and `###` headings group pages, bullet links set their order, and text after ` — ` supplies the description.
- On the home page, `###` sections under a `##` heading become tabs if they contain code. Otherwise they appear side by side. The tabs use radio buttons and CSS, with a maximum of five.
- Code examples live in [docs/examples/](../../examples/README.md). A paragraph containing only a link to a `.reml`, `.c`, `.stdout`, or `.txt` file embeds the file. Example pages also embed files of these types after a paragraph that mentions them if they are in the example directory, excluding `compare/`. The build also needs `tests/conformance/documents/` for specification and reference examples.
- At widths up to 1180 px, long documents have a collapsible table of contents above the text and a link back to it. Example pages omit this control.
- The first paragraph supplies the page description. Unknown URLs return `404.html`. The site icon is `public/favicon.svg`.
- Relative links outside the site and links to source files point to the build commit. The default is `reml-lang/reml`. For another repository, set `GITHUB_REPOSITORY` to `owner/repository`. GitHub Actions sets it automatically.
- Untracked examples and reports appear as plain labels. A source distribution without Git can still supply pages and examples. In that case, the site omits update dates and displays source paths. The initial import has no update date. A page first shows a date when a later commit changes its source.

## Build and preview

Install Node.js 24 (see [macOS setup](../../guides/tooling/macos-development-setup.md)). Run the following commands from the repository root.

```bash
npm ci --prefix docs/site/generator
```

The default output directories are `.astro` and `dist` under `docs/site/generator`. If you move them, keep them on the same filesystem and ensure the generator can resolve dependencies from the new location.

Use a checkout with full Git history to obtain page update dates. Build and check the site locally before publishing.

```bash
npm run build --prefix docs/site/generator
```

Preview with `npm run dev --prefix docs/site/generator`. Restart the server after editing the reference mapping, module sources, or embedded examples. The [output checker](scripts/check-dist.mjs) inspects pages, anchors, script elements, and link targets in the Git tree at the build commit. It runs offline.

Before moving sources or the generator, save a copy of `dist/`. After the move, compare pages, anchors, source links, code, embedded examples, and output with the following command.

```bash
node docs/site/generator/scripts/compare-dist.mjs "$before" docs/site/generator/dist
```

## Prototype limitations

The prototype omits search, an English site, release switching, learning materials, pages from `docs/guides/`, and execution tests for examples.
