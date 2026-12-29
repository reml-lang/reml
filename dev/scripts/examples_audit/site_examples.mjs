#!/usr/bin/env node
// docs/examples/ の例を検査する。
//   --check   索引・README・期待出力がそろっているかを確かめ、実行して出力を照合する
//   --update  実行結果で expected.stdout を書き直す
//   --no-run  実行せず、ファイルの対応だけを確かめる
//   --engine mir|aot（既定は README の実行コマンドに書いたもの）  --reml-bin PATH

import { japaneseSource } from "../readme.mjs";
import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const examplesRoot = join(repoRoot, "docs/examples");
const args = process.argv.slice(2);

function option(name, fallback) {
  const index = args.indexOf(name);
  return index >= 0 ? args[index + 1] : fallback;
}

const update = args.includes("--update");
const noRun = args.includes("--no-run");
if (!update && !args.includes("--check")) {
  console.error("usage: node dev/scripts/examples_audit/site_examples.mjs (--check | --update) [--no-run] [--engine mir|aot] [--reml-bin PATH]");
  process.exit(2);
}
const forced = option("--engine", null);
const remlBin = resolve(repoRoot, option("--reml-bin", "tools/reml/target/debug/reml"));
if (!noRun && !existsSync(remlBin)) {
  console.error(`reml が見つかりません: ${remlBin}`);
  process.exit(2);
}

// main.reml を持つフォルダーを一つの例とする。
function findExamples(directory) {
  const entries = readdirSync(directory, { withFileTypes: true });
  if (entries.some((entry) => entry.name === "main.reml")) return [directory];
  return entries.filter((entry) => entry.isDirectory()).flatMap((entry) => findExamples(join(directory, entry.name)));
}

const index = readFileSync(japaneseSource(join(examplesRoot, "README.md")), "utf8");
const indexed = new Set([...index.matchAll(/^- \[[^\]]+\]\(([^)]+)\/README(?:\.ja)?\.md\)/gm)].map((match) => match[1]));
const examples = findExamples(examplesRoot).sort();
const problems = [];
const skipped = [];

for (const directory of examples) {
  const name = relative(examplesRoot, directory);
  const fail = (message) => problems.push(`${name}: ${message}`);
  if (!indexed.delete(name)) fail("索引 docs/examples/README.md に載っていません");

  const readmePath = japaneseSource(join(directory, "README.md"));
  const expectedPath = join(directory, "expected.stdout");
  if (!existsSync(readmePath)) {
    fail("README.md がありません");
    continue;
  }
  const readme = readFileSync(readmePath, "utf8");
  if (!readme.includes("](main.reml)")) fail("README.md に main.reml へのリンクがありません");
  if (!update && !existsSync(expectedPath)) {
    fail("expected.stdout がありません");
    continue;
  }
  const configPath = join(directory, "run.json");
  const config = existsSync(configPath) ? JSON.parse(readFileSync(configPath, "utf8")) : {};
  const verifier = config.verifier && join(directory, config.verifier);
  if (verifier && !existsSync(verifier)) {
    fail(`検証スクリプトがありません（${config.verifier}）`);
    continue;
  }
  if (noRun) continue;

  const engine = forced ?? config.engine ?? readme.match(/^reml run --engine (\w+)/m)?.[1] ?? "mir";
  if ((config.platform && config.platform !== process.platform) ||
      (config.arch && config.arch !== process.arch) ||
      (config.requiresEnv && !process.env[config.requiresEnv]) ||
      (verifier && engine !== config.engine)) {
    skipped.push(name);
    continue;
  }
  const stdinPath = join(directory, "stdin.txt");
  const inputs = join(directory, "inputs");
  const expectedFiles = join(directory, "expected-files");
  const work = config.filesystem ? mkdtempSync(join(tmpdir(), "reml-site-example-")) : repoRoot;
  try {
    if (config.filesystem && existsSync(inputs)) cpSync(inputs, work, { recursive: true });
    const timeoutMs = config.timeoutMs ?? 30_000;
    const runArgs = ["run", "--engine", engine, "--timeout-ms", String(timeoutMs)];
    if (config.filesystem) runArgs.push("--capability", "filesystem");
    if (config.ffi) runArgs.push("--capability", "ffi", "--capability", "native");
    if (engine === "mir" && config.mirMaxSteps) runArgs.push("--mir-max-steps", String(config.mirMaxSteps));
    runArgs.push(join(directory, "main.reml"));

    const result = spawnSync(verifier ? "python3" : remlBin, verifier ? [verifier, "--stdout"] : runArgs, {
      cwd: work,
      env: verifier ? { ...process.env, REML: remlBin, REML_EXAMPLE_DIR: directory } : process.env,
      input: existsSync(stdinPath) ? readFileSync(stdinPath) : "",
      encoding: "utf8",
      timeout: Math.max(120_000, timeoutMs + 15_000),
    });
    if (result.error || result.status !== 0) {
      fail(`実行に失敗しました（終了コード ${result.status}）\n${result.error?.message ?? result.stderr}`);
      continue;
    }
    if (update) writeFileSync(expectedPath, result.stdout);
    else if (result.stdout !== readFileSync(expectedPath, "utf8")) fail("出力が expected.stdout と違います");
    if (config.filesystem && existsSync(expectedFiles)) {
      for (const file of readdirSync(expectedFiles)) {
        const actual = join(work, file);
        if (!existsSync(actual) || !readFileSync(actual).equals(readFileSync(join(expectedFiles, file)))) {
          fail(`生成した ${file} が expected-files/${file} と違います`);
        }
      }
    }
  } finally {
    if (config.filesystem) rmSync(work, { recursive: true, force: true });
  }
}

for (const name of indexed) problems.push(`${name}: 索引にありますが main.reml がありません`);

for (const problem of problems) console.error(problem);
for (const name of skipped) console.log(`${name}: 実行環境の条件が異なるためスキップ`);
console.log(`例 ${examples.length} 件 / 問題 ${problems.length} 件${noRun ? "（実行なし）" : `（${forced ?? "README の指定"}）`}`);
process.exit(problems.length ? 1 : 0);
