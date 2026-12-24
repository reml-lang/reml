import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";
import { compareDocuments, documentRoots } from "../examples_audit/document_cases.mjs";

const read = (file) => JSON.parse(fs.readFileSync(new URL("../../../" + file, import.meta.url), "utf8"));

test("旧 ID の共有は一度の解析で照合し、期待値のない入力は検出する", () => {
  const { entries } = read("tests/conformance/documents/manifest.json");
  const seen = new Set(entries.map(({ id }) => id));
  assert.equal(seen.size, entries.length);
  for (const purpose of ["compatibility", "regression"]) {
    const root = documentRoots[purpose];
    const target = new Set(entries.filter((row) => row.purpose === purpose).map(({ path }) => path));
    const rows = read(root.slice(0, -1) + ".json");
    assert.equal(target.size, rows.length);
    assert.deepEqual(new Set(rows.map((row) => root + row.id)), target);
    // 互換の文書例は別名がなくてもよい。回帰の文書例は別名を持たない。
    assert.ok(rows.every((row) => purpose === "compatibility" || row.aliases.length === 0));
  }
});

test("構文の完了・診断数・互換表記の重複・登録漏れを区別する", () => {
  const root = "inputs/";
  const row = { id: "number.reml", parseComplete: true, diagnosticCount: 0, aliases: ["int", "int"] };
  const file = {
    path: root + row.id, parseComplete: true, diagnosticCount: 0,
    compatibilityOccurrences: [{ aliasId: "int" }, { aliasId: "int" }],
  };
  assert.deepEqual(compareDocuments([row], [file], root), []);
  for (const mismatch of [{ parseComplete: false }, { diagnosticCount: 1 }, { aliases: ["int"] }]) {
    assert.deepEqual(compareDocuments([{ ...row, ...mismatch }], [file], root), [file.path]);
  }
  assert.deepEqual(compareDocuments([row], [], root), [file.path]);
  assert.deepEqual(compareDocuments([row], [file, file], root), [file.path]);
  assert.throws(() => compareDocuments([row, row], [file], root), /重複/);
});
