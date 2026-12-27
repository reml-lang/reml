import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { japaneseSource, sourceKey } from "../readme.mjs";
import { schemaPaths } from "../spec_audit/document_paths.mjs";

test("README とサイトの入口は日本語版を優先し、公開パスは変えない", () => {
  for (const stem of [
    "README", "spec/README", "./docs/examples/parsing/nested_arrays/README", "docs\\reference\\README",
    "docs/site/README", "./docs/site/home", "docs/site/getting-started", "docs\\site\\status",
  ]) {
    const key = stem + ".md";
    const ja = stem + ".ja.md";
    const exists = (name) => name === ja;
    assert.equal(japaneseSource(key, () => false), key);
    assert.equal(japaneseSource(key, exists), ja);
    assert.equal(japaneseSource(ja, exists), ja);
    assert.equal(sourceKey(ja), key);
    assert.equal(sourceKey(key), key);
  }
  assert.equal(japaneseSource("other-README.md", () => true), "other-README.md");
  assert.equal(japaneseSource("docs/site/generator/guide.md", () => true), "docs/site/generator/guide.md");
  assert.equal(sourceKey("guide.ja.md"), "guide.ja.md");
});

test("参照資料の目次で実装側の原稿、見出し、試験入力を検査する", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "reml-spec-audit-"));
  const write = (file, text) => {
    fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
    fs.writeFileSync(path.join(root, file), text);
  };
  try {
    for (const file of ["readme.mjs", "spec_audit/audit.mjs", "spec_audit/document_paths.mjs", "docs_link_integrity/heading.mjs"]) {
      write("dev/scripts/" + file, fs.readFileSync(path.resolve(import.meta.dirname, "..", file)));
    }
    const run = () => spawnSync(process.execPath, ["dev/scripts/spec_audit/audit.mjs", "--check"], { cwd: root, encoding: "utf8" });
    const input = "libraries/std/text/reference.md";
    write("spec/README.md", "# 仕様\n");
    write("docs/reference/pages.json", JSON.stringify({ "docs/reference/stdlib/std-text.md": input }));
    write(input, "# 文字列\n\n## 型 / `Iter<T>`\n\n## 型 / `Iter<T>`\n");
    write("docs/reference/README.md", "[本文](../../libraries/std/text/reference.md#型--itert-1)\n");
    const success = run();
    assert.equal(success.status, 0, success.stderr || success.stdout);
    assert.equal(JSON.parse(success.stdout).documents, 3);
    write("docs/reference/README.ja.md", "[本文](../../libraries/std/text/reference.md#型--itert-1)\n");
    write("docs/reference/README.md", "# English\n");
    write("spec/README.ja.md", "# 日本語版\n");
    const bilingual = run();
    assert.equal(bilingual.status, 0, bilingual.stderr || bilingual.stdout);
    assert.equal(JSON.parse(bilingual.stdout).documents, 3);
    write("docs/reference/README.ja.md", "[誤記](../../libraries/std/text/reference.md#型-itert)\n");
    const anchor = run();
    assert.equal(anchor.status, 1);
    assert.equal(JSON.parse(anchor.stdout).missingAnchors, 1);
    write("docs/reference/README.ja.md", "# 目次\n");
    write(input, "[入力](cases/missing.reml)\n");
    const omitted = run();
    assert.equal(omitted.status, 1);
    assert.equal(JSON.parse(omitted.stdout).readmeOmissions, 1);
    assert.equal(JSON.parse(omitted.stdout).missingTargets, 1);
    write("docs/reference/project/extra.md", "# 未登録の原稿\n");
    const unregistered = run();
    assert.notEqual(unregistered.status, 0);
    assert.match(unregistered.stderr, /対応表に原稿がありません: docs\/reference\/project\/extra\.md/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("スキーマの識別子は一意で、相対参照は同じ目次の定義に届く", () => {
  const files = new Set(schemaPaths(path.resolve(import.meta.dirname, "../../..")));
  const ids = new Set();
  function checkReferences(source, value) {
    if (!value || typeof value !== "object") return;
    if (typeof value.$ref === "string" && !/^(?:#|[a-z]+:)/i.test(value.$ref)) {
      const target = path.resolve(path.dirname(source), value.$ref.split("#")[0]);
      assert(files.has(target), `${source} → ${target}`);
    }
    for (const child of Object.values(value)) checkReferences(source, child);
  }
  for (const file of files) {
    const schema = JSON.parse(fs.readFileSync(file, "utf8"));
    assert(schema.$id && !ids.has(schema.$id), file);
    ids.add(schema.$id);
    checkReferences(file, schema);
  }
});

test("ラムダの廃止済み構文だけを診断コードとして認める", () => {
  const file = path.resolve(import.meta.dirname, "../../../compiler/frontend/schemas/canonical-language-profile.schema.json");
  const schema = JSON.parse(fs.readFileSync(file, "utf8"));
  const matcher = new RegExp(schema.$defs.alias.properties.diagnosticCode.pattern);
  assert.equal(matcher.test("language.lambda.arrow_retired"), true);
  assert.equal(matcher.test("language.lambda.bar_retired"), true);
  assert.equal(matcher.test("language.lambda.other"), false);
});
