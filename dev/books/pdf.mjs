#!/usr/bin/env node

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "../..");
const book = process.argv[2];
if (!["programming", "compiler"].includes(book)) {
  throw new Error("usage: node dev/books/pdf.mjs programming|compiler --output /absolute/path.pdf [--volume V01]");
}
const outputIndex = process.argv.indexOf("--output");
if (outputIndex < 0 || !process.argv[outputIndex + 1]) throw new Error("--output is required");
const output = path.resolve(process.argv[outputIndex + 1]);
const volumeIndex = process.argv.indexOf("--volume");
const volumeId = volumeIndex >= 0 ? process.argv[volumeIndex + 1] : null;
let input = path.join(repoRoot, "docs", "books", book, "book.md");
if (volumeId) {
  if (!/^V\d{2}$/.test(volumeId)) throw new Error(`invalid volume: ${volumeId}`);
  const dir = path.join(repoRoot, "docs", "books", book, "volumes");
  const matches = fs.readdirSync(dir).filter((name) => name.startsWith(`${volumeId}-`) && name.endsWith(".md"));
  if (matches.length !== 1) throw new Error(`${volumeId}: expected exactly one volume`);
  input = path.join(dir, matches[0]);
}
const label = book === "programming" ? "Remlプログラミング" : "Reml コンパイラ・ソースコード完全解説";
const temporary = fs.mkdtempSync(path.join(os.tmpdir(), "reml-book-pdf-"));
const html = path.join(temporary, "book.html");

function run(command, args) {
  const result = spawnSync(command, args, { stdio: "inherit" });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`${command} exited with ${result.status}`);
}

try {
  if (!volumeId) run(process.execPath, [path.join(scriptDir, "build.mjs"), book]);
  const args = [input, "--standalone", "--toc", `--toc-depth=${volumeId ? 2 : 1}`,
    "--metadata", `pagetitle=${label}${volumeId ? ` ${volumeId}` : ""}`,
    `--css=${path.join(scriptDir, "print.css")}`];
  if (book === "compiler" && !volumeId) args.push(`--css=${path.join(scriptDir, "compiler-collected.css")}`);
  args.push(`--output=${html}`);
  run(process.env.PANDOC ?? "pandoc", args);
  run(process.execPath, [path.join(scriptDir, "print-pdf.mjs"), html, output, label]);
  console.log(JSON.stringify({ input: path.relative(repoRoot, input), output }));
} finally {
  fs.rmSync(temporary, { recursive: true, force: true });
}
