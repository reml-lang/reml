#!/usr/bin/env node

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";
import { execFileSync } from "node:child_process";
import { documentRoots } from "./document_cases.mjs";
import { chapterPaths, fixtureChapterPaths, referenceChapters } from "../spec_audit/document_paths.mjs";

const repoRoot = path.resolve(import.meta.dirname, "../../..");
const docsExamplesRoot = path.join(repoRoot, "tests/conformance/documents/spec");
const manifestPath = path.join(repoRoot, "tests/conformance/documents/manifest.json");
const check = process.argv.includes("--check");
const natural = (left, right) => left.localeCompare(right, "en", { numeric: true });
const relative = (file) => path.relative(repoRoot, file).split(path.sep).join("/");
const normalize = (source) => source.replace(/\r/g, "").split("\n").map((line) => line.trimEnd()).join("\n").trim();
const hash = (source) => crypto.createHash("sha256").update(source).digest("hex");

function walk(root) {
  if (!fs.existsSync(root)) return [];
  const result = [];
  for (const entry of fs.readdirSync(root, { withFileTypes: true })) {
    const file = path.join(root, entry.name);
    if (entry.isDirectory()) result.push(...walk(file));
    else if (file.endsWith(".reml")) result.push(file);
  }
  return result.sort(natural);
}

function extractRemlBlocks(file) {
  const lines = fs.readFileSync(file, "utf8").split(/\r?\n/);
  const blocks = [];
  let open = null;
  for (let index = 0; index < lines.length; index += 1) {
    const match = lines[index].match(/^\s*(```+|~~~+)\s*([^\s`]*)/);
    if (!match) {
      if (open) open.lines.push(lines[index]);
      continue;
    }
    if (!open) {
      open = { marker: match[1][0], language: match[2].toLowerCase(), startLine: index + 1, lines: [] };
    } else if (open.marker === match[1][0]) {
      if (open.language === "reml") blocks.push({ startLine: open.startLine, endLine: index + 1, code: normalize(open.lines.join("\n")) });
      open = null;
    }
  }
  return blocks;
}

const tracked = execFileSync("git", ["ls-files", "-z", "--cached", "--others", "--exclude-standard"], {
  cwd: repoRoot,
  maxBuffer: 32 * 1024 * 1024,
})
  .toString("utf8").split("\0").filter(Boolean);
const textOwners = [];
for (const file of tracked) {
  if (!/^(?:compiler|dev|tools|libraries|runtime|\.github)\//.test(file)) continue;
  // 文書や監査台帳にパスが載っていても、作例を実行する試験には数えない。
  if (!/\.(?:rs|py|rb|[cm]?js|ts|sh|ps1|ya?ml)$/.test(file)) continue;
  const absolute = path.join(repoRoot, file);
  if (!fs.existsSync(absolute)) continue;
  const buffer = fs.readFileSync(absolute);
  if (buffer.includes(0) || buffer.length > 5_000_000) continue;
  if (Object.values(documentRoots).some((prefix) => buffer.includes(prefix))) {
    textOwners.push({ file, source: buffer.toString("utf8") });
  }
}

const chapters = chapterPaths(repoRoot);
const references = new Map(Array.from(referenceChapters(repoRoot), ([file, page]) => [path.join(repoRoot, file), page]));
const blocksByChapter = new Map();
const entries = [];
// 複数の章で同じコードを使う場合も、章と本文の照合結果はそれぞれ残す。
const shared = JSON.parse(fs.readFileSync(path.join(docsExamplesRoot, "../shared.json"), "utf8"));
const files = new Map();
for (const prefix of Object.values(documentRoots)) {
  const root = path.join(repoRoot, prefix);
  for (const file of walk(root)) {
    const id = path.relative(root, file).split(path.sep).join("/");
    if (files.has(id)) throw new Error(`同じ作例を二重に保持しています ${id}`);
    files.set(id, file);
  }
}
const examples = new Map(files);
for (const [id, target] of Object.entries(shared)) {
  if (!files.has(target) || files.has(id)) throw new Error(`共通作例の対応に誤りがあります ${id} → ${target}`);
  examples.set(id, files.get(target));
}
for (const [id, file] of [...examples].sort(([a], [b]) => natural(a, b))) {
  const rel = relative(file);
  const slug = id.split("/")[0];
  const sources = fixtureChapterPaths(chapters, slug, references);
  const content = normalize(fs.readFileSync(file, "utf8"));
  const testOwners = textOwners.filter((owner) => owner.source.includes(rel)).map((owner) => owner.file).sort(natural);
  const fixtureRelative = id.split("/").slice(1).join("/");
  const structuredFixture = fixtureRelative.includes("/");
  let sourceStatus = "historical_snapshot";
  let block = null;
  if (sources.length > 0) {
    const candidates = sources.flatMap((file) => {
      if (!blocksByChapter.has(file)) {
        blocksByChapter.set(file, extractRemlBlocks(file).map((candidate) => ({ ...candidate, file })));
      }
      return blocksByChapter.get(file);
    });
    block = candidates.find((candidate) => candidate.code === content)
      ?? candidates.find((candidate) => candidate.code.length > 0 && (candidate.code.includes(content) || content.includes(candidate.code)));
    sourceStatus = block ? "current_source_matched" : (testOwners.length > 0 || structuredFixture ? "promoted_test_fixture" : "historical_snapshot");
  } else if (testOwners.length > 0 || structuredFixture) {
    sourceStatus = "promoted_test_fixture";
  }
  const purpose = Object.keys(documentRoots).find((key) => rel.startsWith(documentRoots[key]));
  entries.push({
    id,
    purpose,
    path: rel,
    ...(shared[id] && { original_id: id }),
    source_path: block ? relative(block.file) : sources.length === 1 ? relative(sources[0]) : null,
    source_status: sourceStatus,
    source_block_start: block?.startLine ?? null,
    source_block_end: block?.endLine ?? null,
    content_sha256: hash(content),
    test_owners: testOwners,
    validation_level: testOwners.length > 0 ? "test_owned" : "parse",
  });
}

const count = (status) => entries.filter((entry) => entry.source_status === status).length;
const summary = {
  files: files.size,
  examples: entries.length,
  currentSourceMatched: count("current_source_matched"),
  currentSourceDrift: count("current_source_drift"),
  historicalSnapshots: count("historical_snapshot"),
  compatibility: entries.filter((entry) => entry.purpose === "compatibility").length,
  regression: entries.filter((entry) => entry.purpose === "regression").length,
  promotedTestFixtures: count("promoted_test_fixture"),
};
const manifest = JSON.stringify({ schema_version: 3, summary, entries }, null, 2) + "\n";
if (!check) fs.writeFileSync(manifestPath, manifest);
else if (!fs.existsSync(manifestPath) || fs.readFileSync(manifestPath, "utf8") !== manifest) {
  console.error("本文との対応が変わりました。docs_examples.mjs で作例の索引を更新してください。");
  process.exitCode = 1;
}
process.stdout.write(`${JSON.stringify(summary)}\n`);
if (check && summary.currentSourceDrift > 0) process.exit(1);
