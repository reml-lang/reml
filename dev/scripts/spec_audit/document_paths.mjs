import fs from "node:fs";
import path from "node:path";

export const languageSpecDirectory = "spec";
export const referenceDirectory = "docs/reference";

export function schemaPaths(repoRoot) {
  const directory = path.join(repoRoot, "docs/schemas");
  const index = fs.readFileSync(path.join(directory, "README.md"), "utf8");
  const sources = [...index.matchAll(/\]\(([^)\s]+\.schema\.json)\)/g)].map((match) => path.resolve(directory, match[1]));
  if (!sources.length) throw new Error("JSON Schema の目次に定義がありません");
  if (sources.length !== new Set(sources).size) throw new Error("JSON Schema の目次に重複があります");
  return sources;
}

// 公開用の章名を物理パスから独立させ、例の旧 ID との照合にも使う。
export function referenceChapters(repoRoot) {
  const catalog = JSON.parse(fs.readFileSync(path.join(repoRoot, referenceDirectory, "pages.json"), "utf8"));
  const files = new Map();
  for (const [page, file] of Object.entries(catalog)) {
    if (files.has(file)) throw new Error(`同じ原稿が重複しています: ${file}`);
    files.set(file, page);
  }
  for (const source of markdownChapters(path.join(repoRoot, referenceDirectory))) {
    const file = path.relative(repoRoot, source).split(path.sep).join("/");
    if (!files.has(file)) throw new Error(`参照資料の対応表に原稿がありません: ${file}`);
  }
  return new Map([...files].filter(([, page]) => path.basename(page) !== "README.md"));
}

function markdownChapters(directory) {
  return fs.readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const file = path.join(directory, entry.name);
    if (entry.isDirectory()) {
      if (["cases", "decisions"].includes(entry.name) || entry.name.startsWith(".")) return [];
      return markdownChapters(file);
    }
    return entry.isFile() && entry.name.endsWith(".md") && !/^README(?:\.ja)?\.md$/.test(entry.name) ? [file] : [];
  });
}

export function chapterPaths(repoRoot) {
  return [
    ...markdownChapters(path.join(repoRoot, languageSpecDirectory)),
    ...Array.from(referenceChapters(repoRoot).keys(), (file) => path.join(repoRoot, file)),
  ];
}

const legacyChapterPaths = {
  "1-1-syntax": [
    "source-text", "modules", "values-and-types", "expressions", "patterns", "traits",
    "bindings-and-ownership", "failure-and-cleanup", "effects", "suspended-computation",
    "attributes", "native-interop", "tests", "dsl",
    "language-api-context",
  ],
  "1-2-types-Inference": [
    "modules", "values-and-types", "patterns", "type-inference", "traits",
    "failure-and-cleanup", "effects", "suspended-computation", "dsl",
  ],
  "1-3-effects-safety": [
    "patterns", "bindings-and-ownership", "failure-and-cleanup", "effects",
    "suspended-computation", "attributes", "native-interop", "tests", "dsl",
  ],
  "1-4-test-unicode-model": ["source-text", "text-and-unicode"],
  "1-5-formal-grammar-bnf": ["grammar", "expressions", "patterns"],
  "1-9-attribute-contracts": ["attributes", "effects", "native-interop"],
  "1-13-comptime": ["comptime"],
};

export function fixtureChapterPaths(chapters, slug, references) {
  const bySlug = new Map(chapters.map((file) => [path.basename(references.get(file) ?? file, ".md"), file]));
  if (bySlug.has(slug)) return [bySlug.get(slug)];
  if (Object.hasOwn(legacyChapterPaths, slug)) {
    return legacyChapterPaths[slug].map((name) => bySlug.get(name)).filter(Boolean);
  }
  const unnumbered = slug.replace(/^[0-4]-(?:[0-9]+|x)-/, "");
  const reference = bySlug.get(unnumbered);
  return references.has(reference) ? [reference] : [];
}
