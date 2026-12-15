#!/usr/bin/env node

import fs from "node:fs";
import { inputRoots } from "../examples_audit/roots.mjs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chapterPaths, fixtureChapterPaths, referenceChapters } from "./document_paths.mjs";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "../../..");

function parseArgs(argv) {
  let outputDir = path.join(repoRoot, "reports/spec-consistency-audit/20260721");
  for (let index = 0; index < argv.length; index += 1) {
    if (argv[index] !== "--output-dir" || !argv[index + 1]) {
      console.error("usage: node dev/scripts/spec_audit/examples.mjs [--output-dir <path>]");
      process.exit(2);
    }
    outputDir = path.resolve(repoRoot, argv[index + 1]);
    index += 1;
  }
  return { outputDir };
}

function repoRelative(file) {
  return path.relative(repoRoot, file).split(path.sep).join("/");
}

function walk(root, predicate) {
  if (!fs.existsSync(root)) return [];
  const result = [];
  for (const entry of fs.readdirSync(root, { withFileTypes: true })) {
    const absolute = path.join(root, entry.name);
    if (entry.isDirectory()) result.push(...walk(absolute, predicate));
    else if (predicate(absolute)) result.push(absolute);
  }
  return result;
}

function normalizeCode(code) {
  return code
    .replace(/\r/g, "")
    .split("\n")
    .map((line) => line.trimEnd())
    .join("\n")
    .trim();
}

function normalizeHeading(value) {
  return value
    .toLowerCase()
    .replace(/[`*_#{}()[\]／/・:：\s-]/g, "")
    .replace(/（.*?）|\(.*?\)/g, "");
}

function readLegacyInventory() {
  return JSON.parse(fs.readFileSync(path.join(repoRoot, "tests/conformance/source-blocks.json"), "utf8"));
}

function extractBlocks(file) {
  const lines = fs.readFileSync(file, "utf8").split(/\r?\n/);
  const blocks = [];
  let heading = "";
  let open = null;
  for (let index = 0; index < lines.length; index += 1) {
    const line = lines[index];
    const headingMatch = line.match(/^#{1,6}\s+(.+?)\s*#*$/);
    if (!open && headingMatch) heading = headingMatch[1];
    const fenceMatch = line.match(/^\s*(```+|~~~+)\s*([^\s`]*)/);
    if (!fenceMatch) {
      if (open) open.code.push(line);
      continue;
    }
    if (!open) {
      open = {
        marker: fenceMatch[1][0],
        language: (fenceMatch[2] || "").toLowerCase(),
        startLine: index + 1,
        heading,
        context: lines.slice(Math.max(0, index - 5), index).join("\n"),
        code: [],
      };
    } else if (fenceMatch[1][0] === open.marker) {
      blocks.push({ ...open, endLine: index + 1, code: normalizeCode(open.code.join("\n")) });
      open = null;
    } else {
      open.code.push(line);
    }
  }
  if (open) blocks.push({ ...open, endLine: null, code: normalizeCode(open.code.join("\n")) });
  return blocks;
}

function classify(block) {
  const language = block.language;
  const context = `${block.heading}\n${block.context}`;
  if (language !== "reml") {
    if (["json", "toml", "yaml", "yml", "http", "c", "rust", "bash", "sh", "bnf", "ebnf"].includes(language)) {
      return "structured-contract";
    }
    return "pseudocode";
  }
  if (/期待.*エラー|エラー例|不正な例|失敗例|expected[- ]?error|negative/i.test(block.heading) || /\/\/\s*(?:expected|期待).*(?:error|エラー)/i.test(block.code)) {
    return "expected-error";
  }
  if (/将来|今後|予定|未実装|概念例/.test(context)) return "future";
  if (/\.\.\.|<hex>|<path>|<name>|TODO|擬似/.test(block.code)) return "pseudocode";
  const hasExecutableBody = /\bfn\s+main\b|\b(let|var|if|match|for|while|return|perform|handle|unsafe)\b|\w+(?:\.\w+)*\([^\n;]*\)\s*[;?]?\s*(?:\/\/.*)?$/m.test(block.code);
  const isDeclarationFragment = /\b(pub\s+)?(type|struct|enum|trait)\b|\bfn\s+\w+\([^)]*\)\s*(?:->[^\n{]+)?$/m.test(block.code);
  if (isDeclarationFragment && !hasExecutableBody) return "pseudocode";
  if (/必須|正準|形式|構文|契約|API|型定義|シグネチャ|意味論/.test(context)) {
    return hasExecutableBody ? "normative-example" : "pseudocode";
  }
  return "illustrative";
}

function stableTimestamp() {
  const sourceEpoch = process.env.SOURCE_DATE_EPOCH;
  return sourceEpoch ? new Date(Number(sourceEpoch) * 1000).toISOString() : new Date().toISOString();
}

const { outputDir } = parseArgs(process.argv.slice(2));
const legacyRows = readLegacyInventory();
const catalog = JSON.parse(fs.readFileSync(path.join(repoRoot, "tests/examples/catalog.json"), "utf8"));
const fixtureFiles = inputRoots(catalog).flatMap((root) =>
  walk(path.join(repoRoot, root), (file) => file.endsWith(".reml")),
);
const fixtureIndex = fixtureFiles.map((file) => ({
  file: repoRelative(file),
  code: normalizeCode(fs.readFileSync(file, "utf8")),
}));

const specFiles = chapterPaths(repoRoot)
  .sort((left, right) => left.localeCompare(right, "en", { numeric: true }));
const references = new Map(Array.from(referenceChapters(repoRoot), ([file, page]) => [path.join(repoRoot, file), page]));
const chapterByLegacySource = new Map([...new Set(legacyRows.map((row) => row.source))]
  .map((source) => [source, new Set(fixtureChapterPaths(specFiles, path.basename(source, ".md"), references))]));

const blocks = [];
let sequence = 0;
for (const file of specFiles) {
  for (const block of extractBlocks(file)) {
    sequence += 1;
    let classification = classify(block);
    const exactFixtures = block.language === "reml" && block.code.length >= 12
      ? fixtureIndex.filter((fixture) => fixture.code.includes(block.code)).map((fixture) => fixture.file)
      : [];
    const headingKey = normalizeHeading(block.heading);
    const legacyMatches = block.language === "reml" ? legacyRows.filter((row) => {
      if (!chapterByLegacySource.get(row.source).has(file)) return false;
      const legacyKey = normalizeHeading(row.heading);
      return legacyKey === headingKey || (legacyKey.length >= 5 && (legacyKey.includes(headingKey) || headingKey.includes(legacyKey)));
    }) : [];
    const legacyFixtures = [...new Set(legacyMatches.map((row) => row.fixture).filter((fixture) => fs.existsSync(path.join(repoRoot, fixture))))];
    const legacyDiagnostics = [...new Set(legacyMatches.map((row) => row.diagnostic).filter((diagnostic) => diagnostic && fs.existsSync(path.join(repoRoot, diagnostic))))];
    const linkedFixtures = [...new Set([...exactFixtures, ...legacyFixtures])];
    if (classification === "normative-example" && linkedFixtures.length === 0 && !/\bpackage\b|\bfn\s+main\b/.test(block.code)) {
      classification = "pseudocode";
    }
    const requiresExecution = ["normative-example", "expected-error"].includes(classification);
    blocks.push({
      id: `SPEC-CODE-${String(sequence).padStart(4, "0")}`,
      source: repoRelative(file),
      startLine: block.startLine,
      endLine: block.endLine,
      heading: block.heading,
      language: block.language || "plain",
      classification,
      requiresExecution,
      exactFixtures,
      legacyFixtures,
      legacyDiagnostics,
      evidenceStatus: requiresExecution
        ? (linkedFixtures.length > 0 ? "fixture-linked" : "execution-evidence-missing")
        : "classification-only",
    });
  }
}

const byLanguage = {};
const byClassification = {};
for (const block of blocks) {
  byLanguage[block.language] = (byLanguage[block.language] ?? 0) + 1;
  byClassification[block.classification] = (byClassification[block.classification] ?? 0) + 1;
}
const summary = {
  blocks: blocks.length,
  remlBlocks: blocks.filter((block) => block.language === "reml").length,
  executionRequired: blocks.filter((block) => block.requiresExecution).length,
  fixtureLinked: blocks.filter((block) => block.evidenceStatus === "fixture-linked").length,
  executionEvidenceMissing: blocks.filter((block) => block.evidenceStatus === "execution-evidence-missing").length,
  byLanguage,
  byClassification,
};

fs.mkdirSync(outputDir, { recursive: true });
fs.writeFileSync(path.join(outputDir, "code-block-inventory.json"), `${JSON.stringify({ generatedAt: stableTimestamp(), summary, blocks }, null, 2)}\n`);

const markdown = [
  "# 仕様コードブロック台帳",
  "",
  `生成日時: ${stableTimestamp()}`,
  "",
  `- 全ブロック: ${summary.blocks}`,
  `- Reml: ${summary.remlBlocks}`,
  `- 実行証拠必須: ${summary.executionRequired}`,
  `- fixture完全一致あり: ${summary.fixtureLinked}`,
  `- 実行証拠未接続: ${summary.executionEvidenceMissing}`,
  "",
  "| ID | source | language | classification | evidence | fixture |",
  "| --- | --- | --- | --- | --- | --- |",
  ...blocks.map((block) => {
    const fixture = block.exactFixtures[0] ?? block.legacyFixtures[0];
    return `| ${block.id} | \`${block.source}:${block.startLine}\` | ${block.language} | ${block.classification} | ${block.evidenceStatus} | ${fixture ? `\`${fixture}\`` : "-"} |`;
  }),
  "",
].join("\n");
fs.writeFileSync(path.join(outputDir, "code-block-inventory.md"), markdown);

console.log(JSON.stringify(summary, null, 2));
