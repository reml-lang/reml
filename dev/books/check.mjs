#!/usr/bin/env node

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const temporary = fs.mkdtempSync(path.join(os.tmpdir(), "reml-books-check-"));
const inheritedCompilerDuplicates = new Set([
  "io-capability-file-contract", "io-reader-writer-copy-buffer", "io-buffered-context-diagnostic",
  "io-text-stream-unicode", "io-scope-env-audit", "io-watcher-thread-audit",
  "path-value-string-glob-security", "time-value-clock-extension", "time-timezone-format-diagnostic",
]);

function run(command, args) {
  const result = spawnSync(command, args, { encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`${command} ${args.join(" ")}: ${result.stderr || result.stdout}`);
  return result.stdout.trim();
}

try {
  for (const book of ["programming", "compiler"]) {
    run(process.execPath, [path.join(scriptDir, "build.mjs"), book]);
    const source = path.join(repoRoot, "docs", "books", book, "book.md");
    const html = path.join(temporary, `${book}.html`);
    run(process.env.PANDOC ?? "pandoc", [source, "--standalone", `--output=${html}`]);
    const rendered = fs.readFileSync(html, "utf8");
    const ids = [...rendered.matchAll(/\sid="([^"]+)"/g)].map((match) => match[1]);
    const duplicateIds = [...new Set(ids.filter((id, index) => ids.indexOf(id) !== index))];
    const idSet = new Set(ids);
    const links = [...rendered.matchAll(/\shref="#([^"]+)"/g)].map((match) => decodeURIComponent(match[1]));
    const missing = [...new Set(links.filter((target) => !idSet.has(target)))];
    const unexpectedDuplicates = duplicateIds.filter((id) => book !== "compiler" || !inheritedCompilerDuplicates.has(id));
    if (missing.length || unexpectedDuplicates.length) {
      throw new Error(`${book}: duplicateIds=${JSON.stringify(duplicateIds)} missing=${JSON.stringify(missing)}`);
    }
    // The compiler baseline already contains nine raw anchors that match
    // Pandoc-generated heading IDs. Preserve them during this relocation.
    console.log(JSON.stringify({ book, ids: ids.length, internalLinks: links.length, missing: 0, duplicateIds }));
  }
} finally {
  fs.rmSync(temporary, { recursive: true, force: true });
}
