import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const checker = fileURLToPath(new URL("../docs_link_integrity/check.mjs", import.meta.url));

function prepareChecker(root) {
  const directory = path.join(root, "dev/scripts/docs_link_integrity");
  fs.mkdirSync(directory, { recursive: true });
  for (const name of ["check.mjs", "heading.mjs"]) {
    fs.copyFileSync(path.join(path.dirname(checker), name), path.join(directory, name));
  }
  return path.join(directory, "check.mjs");
}

test("新しい階層の README から、参照先だけの削除と見出しの欠落を検出する", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "reml-deep-links-"));
  try {
    const script = prepareChecker(root);
    const write = (file, text) => {
      fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
      fs.writeFileSync(path.join(root, file), text);
    };
    const check = (status) => {
      const result = spawnSync(process.execPath, [script, "--check", "--output-dir", "reports"], { encoding: "utf8" });
      assert.equal(result.status, status, result.stderr || result.stdout);
      return JSON.parse(fs.readFileSync(path.join(root, "reports/link-integrity.json"), "utf8"));
    };
    const excluded = [
      "docs/books/compiler/volumes/01.md",
      "libraries/native/libraries/sample/README.md",
    ];
    for (const file of excluded) write(file, "[外部](absent.md)\n");
    const directory = "tools/new/feature/fixtures";
    const input = path.join(root, directory, "input.json");
    write(`${directory}/input.json`, "{}\n");
    write("guide.md", "## 実行\n");
    assert.deepEqual(check(0).activeFiles, ["guide.md"]);

    write(`${directory}/README.md`, "[入力](input.json) [手順](../../../../guide.md#実行)\n");
    const report = check(0);
    assert.deepEqual(report.activeFiles, ["guide.md", `${directory}/README.md`]);
    assert.deepEqual(report.excludedFiles.map(({ file }) => file), excluded);
    assert.match(report.excludedFiles[0].reason, /books\/check\.mjs/);
    assert.match(report.excludedFiles[1].reason, /native-sources/);

    fs.unlinkSync(input);
    write("guide.md", "## 操作\n");
    const broken = check(1);
    assert.deepEqual(broken.activeFindings.map(({ status }) => status), ["missing-target", "missing-anchor"]);
    write("guide.md", "[外部資料](../external-docs/README.md)\n");
    assert.equal(check(1).activeFindings[0].status, "outside-repository");
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("現在の作業コピーを指す絶対リンクだけを相対化する", () => {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "reml-links-")));
  try {
    const script = prepareChecker(root);
    const guide = path.join(root, "dev/guide.md");
    const target = path.join(root, "README.md").split(path.sep).join("/");
    fs.writeFileSync(target, "# Guide\n");
    const text = (link) => [
      "[手順](" + link + "#guide)",
      "[参照]: <" + link + ">",
      '<a href="' + link + '">本文</a>',
      "[外部](https://example.org" + target + ")",
      "説明中のパス " + target,
    ].join("\n");
    fs.writeFileSync(guide, text(target));
    const run = (...args) => spawnSync(process.execPath, [script, "--check", ...args], { encoding: "utf8" });
    assert.equal(run().status, 1);
    const result = run("--fix-repo-absolute");
    assert.equal(result.status, 0, result.stderr || result.stdout);
    assert.match(result.stdout, /"rewrittenFiles":1/);
    assert.equal(fs.readFileSync(guide, "utf8"), text("../README.md"));
    assert.match(run("--fix-repo-absolute").stdout, /"rewrittenFiles":0/);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("言語規則の隣の適合例もリンクの検査対象に含める", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "reml-spec-links-"));
  try {
    const script = prepareChecker(root);
    const cases = path.join(root, "spec/control/cases");
    fs.mkdirSync(cases, { recursive: true });
    fs.writeFileSync(path.join(cases, "README.md"), "[伝播](try.reml)\n");
    const check = () => spawnSync(process.execPath, [script, "--check"], { encoding: "utf8" });
    const missing = check();
    assert.equal(missing.status, 1);
    assert.equal(JSON.parse(missing.stdout).activeFindings, 1);
    fs.writeFileSync(path.join(cases, "try.reml"), "fn main() = 0\n");
    for (const dir of ["node_modules", ".astro", "dist"]) {
      const output = path.join(root, "docs/site/generator", dir);
      fs.mkdirSync(output, { recursive: true });
      fs.writeFileSync(path.join(output, "README.md"), "[生成物](missing.md)\n");
    }
    assert.equal(check().status, 0);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("仕様と実装側の判断資料を検査し、生成中の標準 API の比較資料を除外する", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "reml-decisions-links-"));
  try {
    const script = prepareChecker(root);
    const docs = [
      "libraries/std/parse/decisions/contract.md",
      "libraries/std/maintenance.md",
      "runtime/profiles/gui/decisions/rationale.md",
      "compiler/execution/decisions/inline-source.md",
      "compiler/backend/llvm/decisions/mlir-support.md",
      "spec/control/decisions/rationale.md",
    ];
    for (const file of [...docs, "docs/reference/.stdlib-api-reference-test/README.md"]) {
      fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
      fs.writeFileSync(path.join(root, file), "[判断](missing.md)\n");
    }
    const result = spawnSync(process.execPath, [script, "--check"], { encoding: "utf8" });
    assert.equal(result.status, 1);
    assert.equal(JSON.parse(result.stdout).activeFindings, docs.length);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("GitHubの見出しリンクの空白とinline codeを検査できる", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "reml-doc-links-"));
  try {
    const script = prepareChecker(root);
    fs.writeFileSync(path.join(root, "README.md"), [
      "# 見出しリンクの回帰検査",
      "",
      "[配列](#タプル--レコード--配列)",
      "[型引数](#itert-の性質)",
      "[伝播](#伝播演算子-)",
      "[HTML](#日本語の見出し)",
      "",
      "## タプル / レコード / 配列",
      "",
      "## `Iter<T>` の性質",
      "",
      "## 伝播演算子 `?`",
      "",
      "## <span>日本語の見出し</span>",
      "",
    ].join("\n"));
    const result = spawnSync(process.execPath, [script, "--check"], { encoding: "utf8" });
    assert.equal(result.status, 0, result.stderr || result.stdout);
    const summary = JSON.parse(result.stdout);
    assert.equal(summary.activeLinks, 4);
    assert.equal(summary.activeFindings, 0);

    fs.appendFileSync(path.join(root, "README.md"), "\n[欠落](#存在しない見出し)\n");
    const rejected = spawnSync(process.execPath, [script, "--check"], { encoding: "utf8" });
    assert.equal(rejected.status, 1);
    assert.equal(JSON.parse(rejected.stdout).activeFindings, 1);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("本体の引継ぎと再編計画を研究リポジトリなしで検査する", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "reml-plan-links-"));
  try {
    const script = prepareChecker(root);
    const plans = path.join(root, "dev/guide");
    fs.mkdirSync(path.join(plans, "active"), { recursive: true });
    fs.writeFileSync(path.join(plans, "maintenance.md"), "[実行中](active/README.md)\n");
    fs.writeFileSync(path.join(plans, "active/README.md"), "[必要な入力](missing.json)\n");
    const rejected = spawnSync(process.execPath, [script, "--check"], { encoding: "utf8" });
    assert.equal(rejected.status, 1);
    assert.equal(JSON.parse(rejected.stdout).activeFindings, 1);

    fs.writeFileSync(path.join(plans, "active/missing.json"), "{}\n");
    const result = spawnSync(process.execPath, [script, "--check"], { encoding: "utf8" });
    assert.equal(result.status, 0, result.stderr || result.stdout);
    assert.equal(JSON.parse(result.stdout).activeFindings, 0);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
