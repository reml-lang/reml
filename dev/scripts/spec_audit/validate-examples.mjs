#!/usr/bin/env node

import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(scriptDir, "../../..");
const inventoryPath = path.join(repoRoot, "reports/spec-consistency-audit/20260721/code-block-inventory.json");
const frontend = path.join(repoRoot, "compiler/frontend/target/debug/reml_frontend");
const outputPath = path.join(repoRoot, "reports/spec-consistency-audit/20260721/validation/code-block-results.json");

if (!fs.existsSync(inventoryPath) || !fs.existsSync(frontend)) {
  console.error("code block inventoryまたはbuild済みfrontendがありません");
  process.exit(2);
}

const inventory = JSON.parse(fs.readFileSync(inventoryPath, "utf8"));
const results = [];
for (const block of inventory.blocks.filter((entry) => entry.requiresExecution)) {
  const fixtures = [...new Set([...block.exactFixtures, ...block.legacyFixtures])];
  if (fixtures.length === 0) {
    results.push({ id: block.id, status: "missing-fixture", fixtures: [] });
    continue;
  }
  const fixtureResults = fixtures.map((fixture) => {
    const result = spawnSync(frontend, ["--output", "json", path.join(repoRoot, fixture)], {
      cwd: repoRoot,
      encoding: "utf8",
    });
    let payload = null;
    try {
      payload = JSON.parse(result.stdout);
    } catch {
      // JSON parse failure is represented below.
    }
    const expectFailure = block.classification === "expected-error";
    const syntaxDiagnostics = (payload?.diagnostics ?? []).filter((diagnostic) =>
      diagnostic.code?.startsWith("parser.syntax.") || diagnostic.code?.startsWith("lex."),
    );
    const passed = payload !== null && (expectFailure ? result.status !== 0 : syntaxDiagnostics.length === 0);
    return {
      fixture,
      exitCode: result.status,
      diagnosticCount: payload?.diagnostics?.length ?? null,
      syntaxDiagnosticCodes: syntaxDiagnostics.map((diagnostic) => diagnostic.code),
      passed,
      stderr: result.stderr.trim(),
    };
  });
  results.push({
    id: block.id,
    source: block.source,
    startLine: block.startLine,
    classification: block.classification,
    status: fixtureResults.every((result) => result.passed) ? "passed" : "failed",
    fixtures: fixtureResults,
  });
}

const summary = {
  blocks: results.length,
  passed: results.filter((result) => result.status === "passed").length,
  failed: results.filter((result) => result.status === "failed").length,
  missingFixture: results.filter((result) => result.status === "missing-fixture").length,
};
fs.writeFileSync(outputPath, `${JSON.stringify({ summary, results }, null, 2)}\n`);
console.log(JSON.stringify(summary, null, 2));
if (summary.failed > 0 || summary.missingFixture > 0) process.exit(1);
